//! UI-agnostic shared operations for `kuku-remote-backend`.
//! Used identically by `kuku-remote-app` (Tauri 2 Full) and `kuku-remote-lite` (`cpui` Lite).

use std::path::Path;
use std::sync::Arc;

use kuku_proto::{
    CloudLoginRequest, CloudRegisterRequest, DEFAULT_OFFICIAL_CLOUD_URL, EntitlementPolicy,
    MeshDeviceRegistration, MeshNodeSummary, OfficialRelayNodeCert, RemoteNodeKind,
    RemoteTargetSummary, SelfHostedRelayNode,
};
#[cfg(feature = "role-agent")]
use kuku_remote::RemoteHostBackend;
use kuku_remote::{
    CloudClient, OFFICIAL_RELAY_OVERRIDE_ID, PersistedCloudSession, StandbySelfHostedConfig,
    clear_cloud_session, clear_standby_self_hosted, decode_relay_bundle_code,
    encode_relay_bundle_code, load_relay_sync_passphrase, normalize_relay_connection_mode,
    normalize_relay_link_mode, normalize_self_hosted_relay_node, probe_private_node_connection,
    save_cloud_session, save_relay_sync_passphrase, save_self_hosted_relays,
    save_standby_self_hosted, spawn_cloud_mesh_agent,
};

use crate::{
    AccountSessionView, AgentHostStatusView, RemoteAppState, active_apk_flavor, current_os_label,
    save_account,
};

type HostRegistrationTuple = (
    u16,
    Vec<String>,
    Vec<RemoteTargetSummary>,
    Option<Arc<dyn kuku_remote::RemoteHostBackend>>,
);

/// Persists `AccountSessionView` while enforcing zero-disk-footprint rules for temporary sessions:
/// - When `session.signed_in && session.trust_mode == "temporary"`, wipes `cloud_session.json` and
///   writes a blank `AccountSessionView::default()` to `account.json`, then restores `session.lease`
///   into process RAM (`set_active_cloud_lease`) so outbound KRP handshakes carry `account_lease`.
/// - Otherwise delegates to `save_account`, persisting `account.json` and updating `active_cloud_lease`.
pub fn persist_account_respecting_trust_mode(
    data_dir: &Path,
    session: &AccountSessionView,
) {
    if kuku_remote::portable::is_portable_mode()
        || (session.signed_in
            && (session.trust_mode == "temporary" || session.trust_mode == "piv_portable"))
    {
        if !kuku_remote::portable::is_read_only_portable() {
            clear_cloud_session(data_dir);
        }
        if !kuku_remote::portable::is_portable_mode() {
            save_account(data_dir, &AccountSessionView::default());
        }
        kuku_remote::set_active_cloud_lease(session.lease.clone());
    } else {
        save_account(data_dir, session);
    }
}

/// Defensively restores `kuku_remote::active_cloud_lease()` from `state.account` when empty so
/// in-memory-only temporary sessions never drift before an outbound KRP handshake.
pub fn ensure_active_cloud_lease_synced(state: &RemoteAppState) {
    if kuku_remote::active_cloud_lease().is_none()
        && let Ok(acc) = state.account.read()
        && acc.signed_in
        && let Some(ref lease) = acc.lease
    {
        kuku_remote::set_active_cloud_lease(Some(lease.clone()));
    }
}

pub fn sync_account_from_cloud_handle(state: &RemoteAppState) -> Option<AccountSessionView> {
    let (latest_prof, latest_prefs, latest_policy) = {
        let ch = state.cloud_handle.lock().ok()?;
        let handle = ch.as_ref()?;
        (
            handle.latest_profile(),
            handle.latest_client_prefs_json(),
            handle.current_policy(),
        )
    };
    let mut updated = state.account.read().ok()?.clone();
    if !updated.signed_in {
        return None;
    }
    let mut changed = false;
    if let Some((_, disp_name, avatar)) = latest_prof {
        let next_name = disp_name.trim().to_owned();
        if !next_name.is_empty() && updated.display_name.as_deref() != Some(next_name.as_str()) {
            updated.display_name = Some(next_name);
            changed = true;
        }
        let next_avatar = if avatar.trim().is_empty() {
            None
        } else {
            Some(avatar.trim().to_owned())
        };
        if updated.avatar != next_avatar {
            updated.avatar = next_avatar;
            changed = true;
        }
    }
    if let Some(cp) = latest_prefs.filter(|s| !s.is_empty())
        && updated.client_prefs_json.as_deref() != Some(cp.as_str())
    {
        updated.client_prefs_json = Some(cp);
        changed = true;
    }
    if updated.policy != latest_policy {
        updated.policy = latest_policy;
        changed = true;
    }
    if !changed {
        return None;
    }
    if let Ok(mut g) = state.account.write() {
        *g = updated.clone();
    }
    persist_account_respecting_trust_mode(&state.data_dir, &updated);
    Some(updated)
}

pub fn get_account_session(state: &RemoteAppState) -> AccountSessionView {
    let _ = sync_account_from_cloud_handle(state);
    let mut view = state
        .account
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();
    if let Ok(ch) = state.cloud_handle.lock() {
        if let Some(ref handle) = *ch {
            view.cloud_online = handle.is_online();
            view.cloud_error = handle.last_error();
        } else {
            view.cloud_online = false;
            view.cloud_error = None;
        }
    }
    view
}

/// Pioneer Early-Access account registration / sign-in (`docs/08` §8.1):
/// - Defaults to `DEFAULT_OFFICIAL_CLOUD_URL` (`https://api.kukuvm.com`) unless `mode == "lan"`.
/// - Authenticates or registers against `KuKu Cloud`, persists a 7-day `DeviceMeshLease`,
///   and maintains live `/v1/signal` device mesh sync so VMs & phones connect with zero IP setup.
pub fn current_node_kind() -> RemoteNodeKind {
    if cfg!(target_os = "android") || cfg!(target_os = "ios") {
        RemoteNodeKind::AndroidDevice
    } else if cfg!(target_os = "macos") {
        RemoteNodeKind::MacOsDesktop
    } else if cfg!(target_os = "linux") {
        RemoteNodeKind::LinuxDesktop
    } else {
        RemoteNodeKind::WindowsDesktop
    }
}

pub async fn sign_in_pioneer_account(
    email: String,
    password: Option<String>,
    display_name: Option<String>,
    mode: Option<String>,
    cloud_url: Option<String>,
    state: &RemoteAppState,
) -> Result<AccountSessionView, String> {
    Box::pin(sign_in_pioneer_account_inner(
        email,
        password,
        display_name,
        mode,
        cloud_url,
        state,
    ))
    .await
}

async fn sign_in_pioneer_account_inner(
    email: String,
    password: Option<String>,
    display_name: Option<String>,
    mode: Option<String>,
    cloud_url: Option<String>,
    state: &RemoteAppState,
) -> Result<AccountSessionView, String> {
    let clean = email.trim().to_owned();
    if !clean.contains('@') || clean.len() < 5 {
        return Err("please enter a valid email address".into());
    }
    let clean_mode = mode
        .as_deref()
        .unwrap_or("login")
        .trim()
        .to_ascii_lowercase();
    let clean_password = password.unwrap_or_default();
    let clean_display_name = display_name
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    let clean_cloud = if clean_mode == "lan" {
        None
    } else {
        Some(
            cloud_url
                .map(|s| s.trim().trim_end_matches('/').to_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| DEFAULT_OFFICIAL_CLOUD_URL.to_owned()),
        )
    };

    let node_kind = current_node_kind();

    let session = if let Some(ref url) = clean_cloud {
        if clean_mode == "register" && clean_password.chars().count() < 6 {
            return Err("password must be at least 6 characters".into());
        }
        if clean_password.is_empty() {
            return Err("password is required to sign in to KuKu Cloud".into());
        }

        let cli = CloudClient::new(url);
        let device_name = crate::resolve_local_device_name(&state.data_dir);
        let pk_hex = state.device_pubkey_hex.clone();
        let res = if clean_mode == "register" {
            cli.register(&CloudRegisterRequest {
                email: clean.clone(),
                password: clean_password,
                display_name: clean_display_name.unwrap_or_default(),
                device_id: state.device_id.clone(),
                device_name,
                os_platform: current_os_label().to_owned(),
                node_kind,
                apk_flavor: Some(active_apk_flavor()),
                public_key_hex: pk_hex,
            })
            .await?
        } else {
            cli.login(&CloudLoginRequest {
                email: clean.clone(),
                password: clean_password,
                device_id: state.device_id.clone(),
                device_name,
                os_platform: current_os_label().to_owned(),
                node_kind,
                apk_flavor: Some(active_apk_flavor()),
                public_key_hex: pk_hex,
            })
            .await?
        };

        if kuku_remote::portable::is_portable_mode() {
            clear_cloud_session(&state.data_dir);
        } else {
            let _ = save_cloud_session(
                &state.data_dir,
                &PersistedCloudSession {
                    cloud_base_url: url.clone(),
                    access_token: res.access_token.clone(),
                    refresh_token: res.refresh_token.clone(),
                    lease: res.lease.clone(),
                },
            );
        }

        #[cfg(all(
            feature = "role-agent",
            any(
                target_os = "android",
                target_os = "macos",
                target_os = "windows",
                target_os = "linux"
            )
        ))]
        let (krp_port, lan_addrs, targets, host_backend): HostRegistrationTuple = {
            state
                .agent_backend
                .set_bound_user_id(Some(res.lease.user_id.clone()));
            if !state.agent_backend.is_shield_paused() {
                if state.agent_backend.krp_port() == 0 {
                    state
                        .agent_backend
                        .start_lan_listener(state.agent_backend.preferred_krp_port());
                }
                (
                    state.agent_backend.krp_port(),
                    state.agent_backend.lan_addrs_if_listening(),
                    state.agent_backend.list_targets(),
                    Some(Arc::clone(&state.agent_backend) as Arc<dyn kuku_remote::RemoteHostBackend>),
                )
            } else {
                (0, Vec::new(), Vec::new(), None)
            }
        };
        #[cfg(not(all(
            feature = "role-agent",
            any(
                target_os = "android",
                target_os = "macos",
                target_os = "windows",
                target_os = "linux"
            )
        )))]
        let (krp_port, lan_addrs, targets, host_backend): HostRegistrationTuple = (0, Vec::new(), Vec::new(), None);

        let (wol_enabled, wol_macs, wol_broadcast_addrs) = {
            #[cfg(feature = "role-agent")]
            {
                state.agent_backend.wol_registration_tuple()
            }
            #[cfg(not(feature = "role-agent"))]
            {
                (false, Vec::new(), Vec::new())
            }
        };

        let reg = MeshDeviceRegistration {
            device_id: state.device_id.clone(),
            display_name: crate::resolve_local_device_name(&state.data_dir),
            os_platform: current_os_label().to_owned(),
            node_kind,
            apk_flavor: Some(active_apk_flavor()),
            public_key_hex: state.device_pubkey_hex.clone(),
            krp_port,
            lan_addrs,
            wan_addrs: Vec::new(),
            wol_enabled,
            wol_macs,
            wol_broadcast_addrs,
            requires_pin: {
                #[cfg(all(
                    feature = "role-agent",
                    any(
                        target_os = "android",
                        target_os = "macos",
                        target_os = "windows",
                        target_os = "linux"
                    )
                ))]
                {
                    state.agent_backend.requires_pin()
                }
                #[cfg(not(all(
                    feature = "role-agent",
                    any(
                        target_os = "android",
                        target_os = "macos",
                        target_os = "windows",
                        target_os = "linux"
                    )
                )))]
                {
                    false
                }
            },
            targets,
            ext: kuku_proto::KrpExtBag::new(),
        };
        let handle = spawn_cloud_mesh_agent(
            url.clone(),
            res.access_token.clone(),
            reg,
            res.policy.clone(),
            host_backend,
        );
        let initial_online = handle.is_online();
        let initial_err = handle.last_error();
        state.replace_cloud_handle(Some(handle));

        AccountSessionView {
            signed_in: true,
            email: Some(res.email),
            display_name: Some(res.display_name),
            avatar: Some(res.avatar).filter(|s| !s.is_empty()),
            client_prefs_json: None,
            cloud_url: Some(url.clone()),
            device_id: state.device_id.clone(),
            access_token: Some(res.access_token),
            refresh_token: Some(res.refresh_token),
            lease: Some(res.lease),
            policy: res.policy,
            cloud_online: initial_online,
            cloud_error: initial_err,
            trust_mode: "trusted".into(),
            temp_idle_timeout_mins: 30,
        }
    } else {
        #[cfg(feature = "role-agent")]
        state.agent_backend.set_bound_user_id(Some(clean.clone()));

        let name = clean.split('@').next().unwrap_or("KuKu User").to_owned();
        AccountSessionView {
            signed_in: true,
            email: Some(clean),
            display_name: Some(name),
            avatar: None,
            client_prefs_json: None,
            cloud_url: None,
            device_id: state.device_id.clone(),
            access_token: None,
            refresh_token: None,
            lease: None,
            policy: EntitlementPolicy::pioneer_free(),
            cloud_online: false,
            cloud_error: None,
            trust_mode: "trusted".into(),
            temp_idle_timeout_mins: 30,
        }
    };

    if let Ok(mut g) = state.account.write() {
        *g = session.clone();
    }
    apply_effective_cloud_base_url(state);
    persist_account_respecting_trust_mode(&state.data_dir, &session);
    if kuku_remote::trusted_cloud_authority_pubkey().is_none()
        && let Some(ref url) = session.cloud_url
    {
        let url_for_pk = url.clone();
        crate::spawn_bg(async move {
            if let Ok(pk) = CloudClient::new(&url_for_pk).fetch_authority_pubkey().await {
                kuku_remote::set_trusted_cloud_authority_pubkey(Some(&pk));
            }
        });
    }
    Ok(session)
}

pub fn activate_logged_in_session(
    state: &RemoteAppState,
    res: kuku_proto::CloudLoginResponse,
    cloud_url: Option<String>,
    trust_mode: kuku_proto::DeviceTrustMode,
    idle_timeout_mins: u32,
) -> AccountSessionView {
    let is_ephemeral = matches!(
        trust_mode,
        kuku_proto::DeviceTrustMode::Temporary | kuku_proto::DeviceTrustMode::PivPortable
    ) || kuku_remote::portable::is_portable_mode();
    let tm_str = match trust_mode {
        kuku_proto::DeviceTrustMode::Temporary => "temporary",
        kuku_proto::DeviceTrustMode::PivPortable => "piv_portable",
        kuku_proto::DeviceTrustMode::Trusted => "trusted",
    }
    .to_owned();
    let clamped_idle = idle_timeout_mins.clamp(5, 720);
    let node_kind = current_node_kind();

    let mut cloud_online = false;
    let mut cloud_err = None;

    if let Some(ref url) = cloud_url {
        if !is_ephemeral {
            let _ = save_cloud_session(
                &state.data_dir,
                &PersistedCloudSession {
                    cloud_base_url: url.clone(),
                    access_token: res.access_token.clone(),
                    refresh_token: res.refresh_token.clone(),
                    lease: res.lease.clone(),
                },
            );
        } else {
            clear_cloud_session(&state.data_dir);
            kuku_remote::set_active_cloud_lease(Some(res.lease.clone()));
        }
        if kuku_remote::trusted_cloud_authority_pubkey().is_none() {
            let url_for_pk = url.clone();
            crate::spawn_bg(async move {
                if let Ok(pk) = CloudClient::new(&url_for_pk).fetch_authority_pubkey().await {
                    kuku_remote::set_trusted_cloud_authority_pubkey(Some(&pk));
                }
            });
        }

        #[cfg(all(
            feature = "role-agent",
            any(
                target_os = "android",
                target_os = "ios",
                target_os = "macos",
                target_os = "windows",
                target_os = "linux"
            )
        ))]
        let (krp_port, lan_addrs, targets, host_backend): HostRegistrationTuple = {
            state
                .agent_backend
                .set_bound_user_id(Some(res.lease.user_id.clone()));
            if !state.agent_backend.is_shield_paused() {
                if state.agent_backend.krp_port() == 0 {
                    state
                        .agent_backend
                        .start_lan_listener(state.agent_backend.preferred_krp_port());
                }
                (
                    state.agent_backend.krp_port(),
                    state.agent_backend.lan_addrs_if_listening(),
                    state.agent_backend.list_targets(),
                    Some(Arc::clone(&state.agent_backend) as Arc<dyn kuku_remote::RemoteHostBackend>),
                )
            } else {
                (0, Vec::new(), Vec::new(), None)
            }
        };
        #[cfg(not(all(
            feature = "role-agent",
            any(
                target_os = "android",
                target_os = "ios",
                target_os = "macos",
                target_os = "windows",
                target_os = "linux"
            )
        )))]
        let (krp_port, lan_addrs, targets, host_backend): HostRegistrationTuple = (0, Vec::new(), Vec::new(), None);

        if !res.access_token.is_empty() {
            let (wol_enabled, wol_macs, wol_broadcast_addrs) = {
                #[cfg(feature = "role-agent")]
                {
                    state.agent_backend.wol_registration_tuple()
                }
                #[cfg(not(feature = "role-agent"))]
                {
                    (false, Vec::new(), Vec::new())
                }
            };
            let reg = MeshDeviceRegistration {
                device_id: state.device_id.clone(),
                display_name: crate::resolve_local_device_name(&state.data_dir),
                os_platform: current_os_label().to_owned(),
                node_kind,
                apk_flavor: Some(active_apk_flavor()),
                public_key_hex: state.device_pubkey_hex.clone(),
                krp_port,
                lan_addrs,
                wan_addrs: Vec::new(),
                wol_enabled,
                wol_macs,
                wol_broadcast_addrs,
                requires_pin: {
                    #[cfg(feature = "role-agent")]
                    {
                        state.agent_backend.requires_pin()
                    }
                    #[cfg(not(feature = "role-agent"))]
                    {
                        false
                    }
                },
                targets,
                ext: kuku_proto::KrpExtBag::new(),
            };
            let handle = spawn_cloud_mesh_agent(
                url.clone(),
                res.access_token.clone(),
                reg,
                res.policy.clone(),
                host_backend,
            );
            cloud_online = handle.is_online();
            cloud_err = handle.last_error();
            state.replace_cloud_handle(Some(handle));
        }
    } else {
        #[cfg(feature = "role-agent")]
        state.agent_backend.set_bound_user_id(Some(res.user_id.clone()));
    }

    let session = AccountSessionView {
        signed_in: true,
        email: Some(res.email),
        display_name: Some(res.display_name),
        avatar: Some(res.avatar).filter(|s| !s.is_empty()),
        client_prefs_json: None,
        cloud_url,
        device_id: state.device_id.clone(),
        access_token: Some(res.access_token).filter(|s| !s.is_empty()),
        refresh_token: if is_ephemeral {
            None
        } else {
            Some(res.refresh_token).filter(|s| !s.is_empty())
        },
        lease: Some(res.lease),
        policy: res.policy,
        cloud_online,
        cloud_error: cloud_err,
        trust_mode: tm_str,
        temp_idle_timeout_mins: clamped_idle,
    };

    if let Ok(mut g) = state.account.write() {
        *g = session.clone();
    }
    apply_effective_cloud_base_url(state);
    persist_account_respecting_trust_mode(&state.data_dir, &session);
    session
}

pub fn force_sign_out_state(state: &RemoteAppState, reason: &str) -> AccountSessionView {
    state.replace_cloud_handle(None);
    #[cfg(feature = "role-agent")]
    {
        state.agent_backend.set_bound_user_id(None);
        state.agent_backend.emergency_stop(reason);
    }
    #[cfg(not(feature = "role-agent"))]
    let _ = reason;
    if let Ok(mut map) = state.clients.lock() {
        for (_, cli) in map.drain() {
            cli.disconnect();
        }
    }
    state.port_mapping.on_all_hosts_disconnected();
    if let Ok(mut ws) = state.active_window_streams.lock() {
        ws.clear();
    }
    if let Ok(mut backoff) = state.silent_upgrade_backoff.lock() {
        backoff.clear();
    }
    if let Ok(guard) = state.mcp_engine.lock()
        && let Some(ref eng) = *guard
    {
        eng.reset_all_sessions();
    }
    state.clear_authorized_session_leases();
    state.clear_all_handoff_grace();
    #[cfg(target_os = "windows")]
    crate::win_service::clear_system_host_cloud_session(&state.data_dir);
    let _ = std::fs::remove_file(state.data_dir.join("mesh_peers_cache.json"));
    clear_cloud_session(&state.data_dir);
    let fresh = AccountSessionView::default();
    if let Ok(mut g) = state.account.write() {
        *g = fresh.clone();
    }
    save_account(&state.data_dir, &fresh);
    reconfigure_private_cloud_standby(state);
    fresh
}

fn snapshot_logout_credentials(
    state: &RemoteAppState,
) -> Option<(String, String, Option<String>, String)> {
    let (url_opt, tok_opt, rtok_opt) = state
        .account
        .read()
        .map(|a| {
            (
                a.cloud_url.clone(),
                a.access_token.clone(),
                a.refresh_token.clone(),
            )
        })
        .unwrap_or((None, None, None));
    let (Some(url), Some(tok)) = (
        url_opt.filter(|s| !s.trim().is_empty()),
        tok_opt.filter(|s| !s.trim().is_empty()),
    ) else {
        return None;
    };
    let rtok = rtok_opt.or_else(|| {
        kuku_remote::load_cloud_session(&state.data_dir)
            .map(|s| s.refresh_token)
            .filter(|s| !s.trim().is_empty())
    });
    Some((url, tok, rtok, state.device_id.clone()))
}

pub async fn sign_out_account(
    state: &RemoteAppState,
) -> Result<AccountSessionView, String> {
    let creds = snapshot_logout_credentials(state);
    let signed_out = force_sign_out_state(state, "account_signed_out");
    state.ui_port().emit_json(
        "account-remotely-signed-out",
        serde_json::json!({ "by": "local_user" }),
    );
    if let Some((url, tok, rtok, did)) = creds {
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            CloudClient::new(&url).logout(&tok, rtok.as_deref(), Some(&did)),
        )
        .await;
    }
    Ok(signed_out)
}

pub fn expire_temporary_session(state: &RemoteAppState) -> AccountSessionView {
    let is_temp = state
        .account
        .read()
        .map(|a| a.trust_mode == "temporary")
        .unwrap_or(false);
    if is_temp {
        let creds = snapshot_logout_credentials(state);
        let reset = force_sign_out_state(state, "temporary_session_expired");
        if let Some((url, tok, rtok, did)) = creds {
            crate::spawn_bg(async move {
                let _ = tokio::time::timeout(
                    std::time::Duration::from_secs(3),
                    CloudClient::new(&url).logout(&tok, rtok.as_deref(), Some(&did)),
                )
                .await;
            });
        }
        reset
    } else {
        get_account_session(state)
    }
}

pub async fn start_desktop_qr_login(
    cloud_url: Option<String>,
    state: &RemoteAppState,
) -> Result<crate::qr_login::DesktopQrLoginChallengeView, String> {
    crate::qr_login::start_desktop_qr_challenge(state, cloud_url).await
}

pub async fn list_control_oauth_providers(
    cloud_url: Option<String>,
    state: &RemoteAppState,
) -> Result<Vec<kuku_proto::PublicOAuthProviderBrief>, String> {
    crate::app_sso::list_oauth_providers(state, cloud_url).await
}

pub async fn start_control_app_sso_login(
    provider_hint: Option<String>,
    cloud_url: Option<String>,
    auth_scope: Option<String>,
    state: &RemoteAppState,
) -> Result<crate::app_sso::AppSsoChallengeView, String> {
    Box::pin(crate::app_sso::start_app_sso_flow(
        state,
        provider_hint,
        cloud_url,
        auth_scope,
    ))
    .await
}

pub async fn poll_control_app_sso_login(
    ticket_id: String,
    state: &RemoteAppState,
) -> Result<crate::app_sso::AppSsoChallengeView, String> {
    Box::pin(crate::app_sso::poll_app_sso_flow(state, &ticket_id)).await
}

pub fn cancel_control_app_sso_login() {
    crate::app_sso::cancel_app_sso_flow();
}

pub async fn poll_desktop_qr_login(
    qr_id: String,
    state: &RemoteAppState,
) -> Result<crate::qr_login::DesktopQrLoginChallengeView, String> {
    crate::qr_login::poll_desktop_qr_challenge(&qr_id, state).await
}

pub fn live_cloud_mesh_nodes_snapshot(state: &RemoteAppState) -> Option<Vec<MeshNodeSummary>> {
    let guard = state.cloud_handle.lock().ok()?;
    let handle = guard.as_ref()?;
    let (cur_rev, nodes) = handle.latest_nodes();
    (cur_rev > 0).then_some(nodes)
}

pub async fn list_cloud_mesh_nodes(state: &RemoteAppState) -> Result<Vec<MeshNodeSummary>, String> {
    let (url_opt, token_opt) = state
        .account
        .read()
        .map(|a| (a.cloud_url.clone(), a.access_token.clone()))
        .unwrap_or((None, None));
    let (Some(url), Some(tok)) = (url_opt, token_opt) else {
        return Ok(Vec::new());
    };
    let nodes = match CloudClient::new(&url).list_nodes(&tok).await {
        Ok(nodes) => nodes,
        Err(err) => {
            if let Some(live_nodes) = live_cloud_mesh_nodes_snapshot(state) {
                kuku_proto::record_diag(
                    kuku_proto::DiagLevel::Warn,
                    "cloud.nodes",
                    &format!(
                        "list_nodes failed transiently ({err}); falling back to {} live snapshot nodes",
                        live_nodes.len()
                    ),
                );
                return Ok(live_nodes);
            }
            kuku_proto::record_diag(
                kuku_proto::DiagLevel::Warn,
                "cloud.nodes",
                &format!("list_nodes failed ({err}) with no live cloud_handle snapshot"),
            );
            return Err(err);
        }
    };
    if !kuku_remote::portable::is_portable_mode()
        && !kuku_remote::portable::is_read_only_portable()
        && let Ok(bytes) = serde_json::to_vec(&nodes)
    {
        let _ = std::fs::write(state.data_dir.join("mesh_peers_cache.json"), bytes);
    }
    Ok(nodes)
}

pub async fn refresh_cloud_policy(state: &RemoteAppState) -> Result<AccountSessionView, String> {
    Box::pin(refresh_cloud_policy_inner(state)).await
}

async fn refresh_cloud_policy_inner(
    state: &RemoteAppState,
) -> Result<AccountSessionView, String> {
    let (url_opt, token_opt, cur_dev) = state
        .account
        .read()
        .map(|a| (a.cloud_url.clone(), a.access_token.clone(), a.device_id.clone()))
        .unwrap_or((None, None, String::new()));
    let (Some(url), Some(tok)) = (url_opt, token_opt) else {
        return Err("not signed in to a KuKu Cloud server".into());
    };
    let dev = if cur_dev.is_empty() {
        state.device_id.clone()
    } else {
        cur_dev
    };
    let refreshed = CloudClient::new(&url).refresh_policy(&tok, &dev).await?;
    let mut updated = state.account.read().map(|g| g.clone()).unwrap_or_default();
    updated.policy = refreshed.policy.clone();
    updated.lease = Some(refreshed.lease.clone());
    if !refreshed.display_name.trim().is_empty() {
        updated.display_name = Some(refreshed.display_name.clone());
    }
    updated.avatar = Some(refreshed.avatar.clone()).filter(|s| !s.is_empty());
    if let Ok(mut g) = state.account.write() {
        *g = updated.clone();
    }
    let is_ephemeral = updated.trust_mode == "temporary"
        || updated.trust_mode == "piv_portable"
        || kuku_remote::portable::is_portable_mode();
    if !is_ephemeral {
        let _ = save_cloud_session(
            &state.data_dir,
            &PersistedCloudSession {
                cloud_base_url: url,
                access_token: tok,
                refresh_token: updated.refresh_token.clone().unwrap_or_default(),
                lease: refreshed.lease,
            },
        );
    } else if !kuku_remote::portable::is_read_only_portable() {
        clear_cloud_session(&state.data_dir);
    }
    persist_account_respecting_trust_mode(&state.data_dir, &updated);
    Ok(updated)
}

pub async fn refresh_cloud_session(
    state: &RemoteAppState,
) -> Result<AccountSessionView, String> {
    Box::pin(refresh_cloud_session_inner(state)).await
}

async fn refresh_cloud_session_inner(
    state: &RemoteAppState,
) -> Result<AccountSessionView, String> {
    let (url_opt, refresh_opt) = state
        .account
        .read()
        .map(|a| (a.cloud_url.clone(), a.refresh_token.clone()))
        .unwrap_or((None, None));
    let (Some(url), Some(refresh_tok)) = (url_opt, refresh_opt.filter(|s| !s.is_empty())) else {
        return Err("no cloud refresh token available".into());
    };
    let res = CloudClient::new(&url)
        .refresh_session(&refresh_tok, &state.device_id)
        .await?;
    let next_refresh = if res.refresh_token.is_empty() {
        refresh_tok
    } else {
        res.refresh_token.clone()
    };
    let (cur_trust, cur_idle) = state
        .account
        .read()
        .map(|a| (a.trust_mode.clone(), a.temp_idle_timeout_mins))
        .unwrap_or_else(|_| ("trusted".into(), 30));
    let is_ephemeral = cur_trust == "temporary"
        || cur_trust == "piv_portable"
        || kuku_remote::portable::is_portable_mode();
    if !is_ephemeral {
        let _ = save_cloud_session(
            &state.data_dir,
            &PersistedCloudSession {
                cloud_base_url: url.clone(),
                access_token: res.access_token.clone(),
                refresh_token: next_refresh.clone(),
                lease: res.lease.clone(),
            },
        );
    } else if !kuku_remote::portable::is_read_only_portable() {
        clear_cloud_session(&state.data_dir);
    }
    let view = AccountSessionView {
        signed_in: true,
        email: Some(res.email),
        display_name: Some(res.display_name),
        avatar: Some(res.avatar).filter(|s| !s.is_empty()),
        client_prefs_json: state
            .account
            .read()
            .ok()
            .and_then(|g| g.client_prefs_json.clone()),
        cloud_url: Some(url),
        device_id: state.device_id.clone(),
        access_token: Some(res.access_token),
        refresh_token: if is_ephemeral { None } else { Some(next_refresh) },
        lease: Some(res.lease),
        policy: res.policy,
        cloud_online: false,
        cloud_error: None,
        trust_mode: cur_trust,
        temp_idle_timeout_mins: cur_idle,
    };
    if let Ok(mut g) = state.account.write() {
        *g = view.clone();
    }
    persist_account_respecting_trust_mode(&state.data_dir, &view);
    try_auto_restore_agent_hosting(state);
    sync_cloud_mesh_registration_inner(state);
    Ok(view)
}


/// Concurrently probes relay endpoints `(id, ws_url)` via `kuku_remote::measure_relay_rtt_ms`
/// and returns `(id, Option<rtt_ms>)` pairs with bounded concurrency.
pub async fn probe_relay_nodes_rtt(endpoints: Vec<(String, String)>) -> Vec<(String, Option<u32>)> {
    use std::collections::HashSet;

    let mut seen = HashSet::new();
    let mut unique = Vec::new();
    for (id, ws_url) in endpoints {
        let key = id.trim().to_owned();
        let url = ws_url.trim().to_owned();
        if key.is_empty() || url.is_empty() || !seen.insert(key.clone()) {
            continue;
        }
        unique.push((key, url));
    }

    let mut set = tokio::task::JoinSet::new();
    let mut results = Vec::with_capacity(unique.len());
    let mut iter = unique.into_iter();
    const MAX_CONCURRENT_PROBES: usize = 8;

    for _ in 0..MAX_CONCURRENT_PROBES {
        if let Some((key, url)) = iter.next() {
            set.spawn(async move {
                let rtt = kuku_remote::measure_relay_rtt_ms(&url).await;
                (key, rtt)
            });
        }
    }
    while let Some(joined) = set.join_next().await {
        if let Ok(item) = joined {
            results.push(item);
        }
        if let Some((key, url)) = iter.next() {
            set.spawn(async move {
                let rtt = kuku_remote::measure_relay_rtt_ms(&url).await;
                (key, rtt)
            });
        }
    }
    results
}

pub async fn list_official_relay_nodes(
    state: &RemoteAppState,
) -> Result<Vec<OfficialRelayNodeCert>, String> {
    let (url_opt, token_opt) = state
        .account
        .read()
        .map(|a| (a.cloud_url.clone(), a.access_token.clone()))
        .unwrap_or((None, None));
    let (Some(url), Some(tok)) = (url_opt, token_opt) else {
        return Ok(Vec::new());
    };
    let (_, verified) = CloudClient::new(&url).list_official_relay_nodes(&tok).await?;
    let warm_url = url.clone();
    let warm_certs = verified.clone();
    crate::spawn_bg(async move {
        kuku_remote::warmup_nearest_official_relay_nodes(&warm_url, warm_certs).await;
    });
    Ok(verified)
}

fn persist_self_hosted_relays_in_state(
    state: &RemoteAppState,
    list: &[SelfHostedRelayNode],
) -> Result<(), String> {
    if kuku_remote::portable::is_portable_mode() {
        crate::piv_auth::persist_portable_vault_if_writable(state)
    } else {
        save_self_hosted_relays(&state.data_dir, list)
    }
}

pub fn list_bookmarks(state: &RemoteAppState) -> Vec<crate::SavedHostBookmark> {
    state
        .bookmarks
        .read()
        .map(|g| g.clone())
        .unwrap_or_default()
}

pub fn upsert_bookmark(
    mut bookmark: crate::SavedHostBookmark,
    state: &RemoteAppState,
) -> Result<Vec<crate::SavedHostBookmark>, String> {
    let now_ms = kuku_remote::now_epoch_ms();
    kuku_remote::vault::backfill_saved_host_bookmark_peer_code(&mut bookmark);
    bookmark.updated_at_ms = now_ms;
    let hid = bookmark.host_id.clone();
    let list = {
        let mut g = state
            .bookmarks
            .write()
            .map_err(|_| "bookmarks lock poisoned".to_owned())?;
        if let Some(existing) = g.iter_mut().find(|b| b.host_id == bookmark.host_id) {
            *existing = bookmark;
        } else {
            g.push(bookmark);
        }
        g.clone()
    };
    crate::piv_auth::record_bookmark_timestamp(state, &hid, now_ms);
    crate::persist_bookmarks_in_state(state)?;
    Ok(list)
}

/// Records or updates a saved bookmark upon a successful connection, deduplicating ONLY by
/// `host_id` (never evicting unrelated hosts when DHCP `addr` collides), preserving existing
/// non-empty `security_pin`, `host_identity_pubkey_hex`, and `peer_code` when omitted, and
/// persisting `updated_at_ms` + `peer_code` to disk.
pub fn record_connected_host_bookmark(
    state: &RemoteAppState,
    host_id: &str,
    host_name: &str,
    addr: &str,
    peer_code: Option<&str>,
    security_pin: Option<&str>,
    host_identity_pubkey_hex: Option<&str>,
) -> Vec<crate::SavedHostBookmark> {
    let clean_hid = host_id.trim();
    if clean_hid.is_empty() {
        return list_bookmarks(state);
    }
    let clean_addr = addr.trim().to_owned();
    let clean_name = host_name.trim().to_owned();
    let incoming_pin = security_pin
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let incoming_pk = host_identity_pubkey_hex
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let incoming_code = peer_code
        .map(kuku_proto::normalize_peer_code)
        .filter(|s| !s.is_empty());
    let now_ms = kuku_remote::now_epoch_ms().max(2);

    let list = match state.bookmarks.write() {
        Ok(mut g) => {
            let existing = g
                .iter()
                .find(|b| b.host_id == clean_hid)
                .cloned();
            let resolved_name = if !clean_name.is_empty() {
                clean_name
            } else if let Some(ref ex) = existing
                && !ex.host_name.trim().is_empty()
            {
                ex.host_name.clone()
            } else if !clean_addr.is_empty() {
                clean_addr.clone()
            } else {
                clean_hid.to_owned()
            };
            let resolved_addr = if !clean_addr.is_empty() {
                clean_addr
            } else {
                existing.as_ref().map(|b| b.addr.clone()).unwrap_or_default()
            };
            let resolved_pin = incoming_pin.or_else(|| {
                existing
                    .as_ref()
                    .and_then(|b| b.security_pin.clone())
                    .filter(|s| !s.trim().is_empty())
            });
            let resolved_pk = incoming_pk.or_else(|| {
                existing
                    .as_ref()
                    .and_then(|b| b.host_identity_pubkey_hex.clone())
                    .filter(|s| !s.trim().is_empty())
            });
            let resolved_code = incoming_code.or_else(|| {
                existing
                    .as_ref()
                    .and_then(|b| b.peer_code.clone())
                    .map(|c| kuku_proto::normalize_peer_code(&c))
                    .filter(|c| !c.is_empty())
            });
            let mut updated = crate::SavedHostBookmark {
                host_id: clean_hid.to_owned(),
                host_name: resolved_name,
                addr: resolved_addr,
                security_pin: resolved_pin,
                host_identity_pubkey_hex: resolved_pk,
                peer_code: resolved_code,
                updated_at_ms: now_ms,
            };
            kuku_remote::vault::backfill_saved_host_bookmark_peer_code(&mut updated);

            g.retain(|b| b.host_id != clean_hid);
            g.push(updated);
            g.clone()
        }
        Err(_) => return list_bookmarks(state),
    };

    crate::piv_auth::record_bookmark_timestamp(state, clean_hid, now_ms);
    if let Err(err) = crate::persist_bookmarks_in_state(state) {
        tracing::warn!(
            host_id = %clean_hid,
            error = %err,
            "failed to persist connected host bookmark"
        );
    }
    list
}

pub fn remove_bookmark(
    host_id: &str,
    state: &RemoteAppState,
) -> Result<Vec<crate::SavedHostBookmark>, String> {
    let clean = host_id.trim();
    let list = {
        let mut g = state
            .bookmarks
            .write()
            .map_err(|_| "bookmarks lock poisoned".to_owned())?;
        g.retain(|b| b.host_id != clean);
        g.clone()
    };
    crate::piv_auth::record_bookmark_tombstone(state, clean);
    crate::persist_bookmarks_in_state(state)?;
    Ok(list)
}

fn refresh_agent_self_hosted_enforced(state: &RemoteAppState, list: &[SelfHostedRelayNode]) {
    #[cfg(feature = "role-agent")]
    {
        let has_standby = state
            .standby_sh_config
            .read()
            .ok()
            .and_then(|g| g.clone())
            .is_some();
        state
            .agent_backend
            .set_self_hosted_enforced(has_standby || !list.is_empty());
    }
    #[cfg(not(feature = "role-agent"))]
    {
        let _ = (state, list);
    }
}

pub fn standby_cfg_to_relay_node(cfg: StandbySelfHostedConfig) -> SelfHostedRelayNode {
    SelfHostedRelayNode {
        id: "private-cloud".to_owned(),
        name: "Private Cloud".to_owned(),
        ws_url: cfg.ws_url,
        access_token: cfg.access_token,
        server_pubkey_hex: None,
        connection_mode: None,
        link_mode: None,
        updated_at_ms: 0,
    }
}

/// Resolves the active Self-Hosted Relay node according to strict user priority:
/// - Explicit `Some("__official__")` -> `None` (user explicitly chose Official Relay on this device).
/// - Else:
///   1) matching `explicit_relay_id` in `sh_list` (or `"private-cloud"` -> `standby_sh`), OR
///   2) saved `ui_preferences.preferred_self_hosted_relay_id` (`"__official__"` -> `None`; else matching `id`), OR
///   3) first node in `sh_list` with a non-empty `access_token` (or `sh_list.first().cloned()`), OR
///   4) `standby_sh`.
pub fn resolve_preferred_self_hosted_relay_from_parts(
    sh_list: &[SelfHostedRelayNode],
    standby_sh: Option<SelfHostedRelayNode>,
    pref_relay_id: Option<&str>,
    explicit_relay_id: Option<&str>,
) -> Option<SelfHostedRelayNode> {
    let explicit_clean = explicit_relay_id.map(str::trim).filter(|s| !s.is_empty());
    if explicit_clean == Some(OFFICIAL_RELAY_OVERRIDE_ID) {
        return None;
    }
    if let Some(req_id) = explicit_clean {
        if req_id == "private-cloud" && standby_sh.is_some() {
            return standby_sh;
        }
        if let Some(found) = sh_list.iter().find(|n| n.id == req_id).cloned() {
            return Some(found);
        }
    }
    let pref_clean = pref_relay_id.map(str::trim).filter(|s| !s.is_empty());
    if pref_clean == Some(OFFICIAL_RELAY_OVERRIDE_ID) {
        return None;
    }
    if let Some(pid) = pref_clean {
        if pid == "private-cloud" && standby_sh.is_some() {
            return standby_sh;
        }
        if let Some(found) = sh_list.iter().find(|n| n.id == pid).cloned() {
            return Some(found);
        }
    }
    sh_list
        .iter()
        .find(|n| {
            n.access_token
                .as_deref()
                .is_some_and(|t| !t.trim().is_empty())
        })
        .cloned()
        .or_else(|| sh_list.first().cloned())
        .or(standby_sh)
}

pub fn resolve_preferred_self_hosted_relay(
    state: &RemoteAppState,
    explicit_relay_id: Option<&str>,
) -> Option<SelfHostedRelayNode> {
    let sh_list = state
        .self_hosted_relays
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();
    let standby_sh = state
        .standby_sh_config
        .read()
        .ok()
        .and_then(|g| g.clone())
        .map(standby_cfg_to_relay_node);
    let pref_relay_id = state
        .ui_preferences
        .read()
        .ok()
        .and_then(|g| g.preferred_self_hosted_relay_id.clone());
    resolve_preferred_self_hosted_relay_from_parts(
        &sh_list,
        standby_sh,
        pref_relay_id.as_deref(),
        explicit_relay_id,
    )
}

fn upsert_self_hosted_relay_nodes_into(
    list: &mut Vec<SelfHostedRelayNode>,
    incoming: Vec<SelfHostedRelayNode>,
    now_ms: u64,
) {
    for mut item in incoming {
        if item.updated_at_ms == 0 {
            item.updated_at_ms = now_ms;
        }
        if let Some(existing) = list
            .iter_mut()
            .find(|e| e.id == item.id || e.ws_url == item.ws_url)
        {
            if !item.name.trim().is_empty() && item.name != item.ws_url {
                existing.name = item.name;
            } else if existing.name.trim().is_empty() {
                existing.name = item.ws_url.clone();
            }
            existing.ws_url = item.ws_url;
            if item.access_token.is_some() {
                existing.access_token = item.access_token;
            }
            if item.server_pubkey_hex.is_some() {
                existing.server_pubkey_hex = item.server_pubkey_hex;
            }
            if item.connection_mode.is_some() {
                existing.connection_mode = item.connection_mode;
            }
            if item.link_mode.is_some() {
                existing.link_mode = item.link_mode;
            }
            existing.updated_at_ms = now_ms.max(item.updated_at_ms);
        } else {
            list.push(item);
        }
    }
}

pub fn list_self_hosted_relays(state: &RemoteAppState) -> Vec<SelfHostedRelayNode> {
    state
        .self_hosted_relays
        .read()
        .map(|g| g.clone())
        .unwrap_or_default()
}

pub fn add_self_hosted_relay(
    name: String,
    ws_url: String,
    access_token: Option<String>,
    server_pubkey_hex: Option<String>,
    connection_mode: Option<String>,
    link_mode: Option<String>,
    state: &RemoteAppState,
) -> Result<Vec<SelfHostedRelayNode>, String> {
    let now_ms = kuku_remote::now_epoch_ms();
    let trimmed_ws = ws_url.trim();
    if trimmed_ws
        .get(..13)
        .is_some_and(|p| p.eq_ignore_ascii_case("kuku-relay://"))
    {
        let mut decoded = decode_relay_bundle_code(trimmed_ws, access_token.as_deref())?;
        if decoded.len() == 1
            && let Some(first) = decoded.first_mut()
        {
            if !name.trim().is_empty() {
                first.name = name.trim().to_owned();
            }
            if let Some(pk_raw) = server_pubkey_hex
                .as_deref()
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
            {
                if pk_raw.len() != 64 || !pk_raw.chars().all(|c| c.is_ascii_hexdigit()) {
                    return Err(
                        "server_pubkey_hex must be 64 hex chars (Ed25519 public key)".into(),
                    );
                }
                first.server_pubkey_hex = Some(pk_raw);
            }
            if let Some(cm) = normalize_relay_connection_mode(connection_mode.as_deref()) {
                first.connection_mode = Some(cm);
            }
            if let Some(lm) = normalize_relay_link_mode(link_mode.as_deref()) {
                first.link_mode = Some(lm);
            }
            first.updated_at_ms = now_ms;
        }
        let mut list = list_self_hosted_relays(state);
        upsert_self_hosted_relay_nodes_into(&mut list, decoded, now_ms);
        for item in &list {
            crate::piv_auth::record_relay_timestamp(state, &item.id, item.updated_at_ms.max(now_ms));
        }
        if let Ok(mut g) = state.self_hosted_relays.write() {
            *g = list.clone();
        }
        persist_self_hosted_relays_in_state(state, &list)?;
        refresh_agent_self_hosted_enforced(state, &list);
        return Ok(list);
    }

    let clean_ws = kuku_proto::normalize_private_node_ws_url(&ws_url)?;
    let clean_key = kuku_proto::validate_self_hosted_access_key(access_token.as_deref())?;
    let clean_pk = server_pubkey_hex
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    if let Some(ref pk) = clean_pk
        && (pk.len() != 64 || !pk.chars().all(|c| c.is_ascii_hexdigit()))
    {
        return Err("server_pubkey_hex must be 64 hex chars (Ed25519 public key)".into());
    }
    let label = if name.trim().is_empty() {
        clean_ws.clone()
    } else {
        name.trim().to_owned()
    };
    let mut list = list_self_hosted_relays(state);
    let node_id = format!("sh-{}", uuid::Uuid::new_v4().simple());
    let node = SelfHostedRelayNode {
        id: node_id.clone(),
        name: label,
        ws_url: clean_ws,
        access_token: Some(clean_key),
        server_pubkey_hex: clean_pk,
        connection_mode: normalize_relay_connection_mode(connection_mode.as_deref()),
        link_mode: normalize_relay_link_mode(link_mode.as_deref()),
        updated_at_ms: now_ms,
    };
    list.push(node);
    crate::piv_auth::record_relay_timestamp(state, &node_id, now_ms);
    if let Ok(mut g) = state.self_hosted_relays.write() {
        *g = list.clone();
    }
    persist_self_hosted_relays_in_state(state, &list)?;
    refresh_agent_self_hosted_enforced(state, &list);
    Ok(list)
}

#[allow(clippy::too_many_arguments)]
pub fn update_self_hosted_relay(
    id: String,
    name: Option<String>,
    ws_url: Option<String>,
    access_token: Option<String>,
    clear_access_token: Option<bool>,
    server_pubkey_hex: Option<String>,
    connection_mode: Option<String>,
    link_mode: Option<String>,
    state: &RemoteAppState,
) -> Result<Vec<SelfHostedRelayNode>, String> {
    let clean_id = id.trim();
    if clean_id.is_empty() {
        return Err("自建节点 ID 不能为空".into());
    }
    let mut list = list_self_hosted_relays(state);
    let Some(target) = list.iter_mut().find(|n| n.id == clean_id) else {
        return Err(format!("未找到指定的自建节点 ({clean_id})"));
    };
    if let Some(raw_ws) = ws_url.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        target.ws_url = kuku_proto::normalize_private_node_ws_url(raw_ws)?;
    }
    if let Some(raw_name) = name.as_deref() {
        let trimmed = raw_name.trim();
        target.name = if trimmed.is_empty() {
            target.ws_url.clone()
        } else {
            trimmed.to_owned()
        };
    }
    if clear_access_token == Some(true) {
        target.access_token = None;
    } else if let Some(raw_tok) = access_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let clean_key = kuku_proto::validate_self_hosted_access_key(Some(raw_tok))?;
        target.access_token = Some(clean_key);
    }
    if let Some(raw_pk) = server_pubkey_hex.as_deref() {
        let trimmed = raw_pk.trim().to_ascii_lowercase();
        if trimmed.is_empty() {
            target.server_pubkey_hex = None;
        } else if trimmed.len() != 64 || !trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("server_pubkey_hex must be 64 hex chars (Ed25519 public key)".into());
        } else {
            target.server_pubkey_hex = Some(trimmed);
        }
    }
    if let Some(raw_cm) = connection_mode.as_deref() {
        target.connection_mode = normalize_relay_connection_mode(Some(raw_cm));
    }
    if let Some(raw_lm) = link_mode.as_deref() {
        target.link_mode = normalize_relay_link_mode(Some(raw_lm));
    }
    let now_ms = kuku_remote::now_epoch_ms();
    target.updated_at_ms = now_ms;
    crate::piv_auth::record_relay_timestamp(state, clean_id, now_ms);
    if let Ok(mut g) = state.self_hosted_relays.write() {
        *g = list.clone();
    }
    persist_self_hosted_relays_in_state(state, &list)?;
    refresh_agent_self_hosted_enforced(state, &list);
    Ok(list)
}

pub fn update_self_hosted_relay_link_mode(
    id: String,
    link_mode: String,
    state: &RemoteAppState,
) -> Result<Vec<SelfHostedRelayNode>, String> {
    update_self_hosted_relay(
        id,
        None,
        None,
        None,
        None,
        None,
        None,
        Some(link_mode),
        state,
    )
}

pub fn replace_self_hosted_relays(
    nodes: Vec<SelfHostedRelayNode>,
    state: &RemoteAppState,
) -> Result<Vec<SelfHostedRelayNode>, String> {
    let existing_list = list_self_hosted_relays(state);
    let now_ms = kuku_remote::now_epoch_ms();
    let mut next_list: Vec<SelfHostedRelayNode> = Vec::with_capacity(nodes.len());
    for raw_node in nodes {
        let mut norm = normalize_self_hosted_relay_node(raw_node)?;
        if norm.access_token.is_none()
            && let Some(local_tok) = existing_list
                .iter()
                .find(|e| e.id == norm.id || e.ws_url == norm.ws_url)
                .and_then(|e| e.access_token.clone())
                .filter(|t| !t.trim().is_empty())
        {
            norm.access_token = Some(local_tok);
        }
        if let Some(dup) = next_list
            .iter_mut()
            .find(|e| e.id == norm.id || e.ws_url == norm.ws_url)
        {
            if norm.updated_at_ms >= dup.updated_at_ms {
                let fallback_tok = dup.access_token.take();
                *dup = norm;
                if dup.access_token.is_none() {
                    dup.access_token = fallback_tok;
                }
            } else if dup.access_token.is_none() && norm.access_token.is_some() {
                dup.access_token = norm.access_token;
            }
        } else {
            next_list.push(norm);
        }
    }
    for old in &existing_list {
        if !next_list.iter().any(|n| n.id == old.id) {
            crate::piv_auth::record_relay_tombstone(state, &old.id);
        }
    }
    for n in &next_list {
        crate::piv_auth::record_relay_timestamp(state, &n.id, n.updated_at_ms.max(now_ms));
    }
    if let Ok(mut g) = state.self_hosted_relays.write() {
        *g = next_list.clone();
    }
    persist_self_hosted_relays_in_state(state, &next_list)?;
    refresh_agent_self_hosted_enforced(state, &next_list);
    Ok(next_list)
}

pub fn export_self_hosted_relay_code(
    ids: Option<Vec<String>>,
    passphrase: Option<String>,
    state: &RemoteAppState,
) -> Result<String, String> {
    let list = list_self_hosted_relays(state);
    let selected: Vec<SelfHostedRelayNode> = match ids.filter(|v| !v.is_empty()) {
        Some(filter_ids) => list
            .into_iter()
            .filter(|n| filter_ids.iter().any(|fid| fid.trim() == n.id))
            .collect(),
        None => list,
    };
    if selected.is_empty() {
        return Err("未找到可导出的自建节点".into());
    }
    encode_relay_bundle_code(&selected, passphrase.as_deref())
}

pub fn import_self_hosted_relay_code(
    code: String,
    passphrase: Option<String>,
    state: &RemoteAppState,
) -> Result<Vec<SelfHostedRelayNode>, String> {
    let decoded = decode_relay_bundle_code(&code, passphrase.as_deref())?;
    let now_ms = kuku_remote::now_epoch_ms();
    let mut list = list_self_hosted_relays(state);
    upsert_self_hosted_relay_nodes_into(&mut list, decoded, now_ms);
    for item in &list {
        crate::piv_auth::record_relay_timestamp(state, &item.id, item.updated_at_ms.max(now_ms));
    }
    if let Ok(mut g) = state.self_hosted_relays.write() {
        *g = list.clone();
    }
    persist_self_hosted_relays_in_state(state, &list)?;
    refresh_agent_self_hosted_enforced(state, &list);
    Ok(list)
}

pub fn get_relay_sync_passphrase(state: &RemoteAppState) -> Option<String> {
    if kuku_remote::portable::is_portable_mode() {
        return None;
    }
    load_relay_sync_passphrase(&state.data_dir)
}

pub fn set_relay_sync_passphrase(
    passphrase: Option<String>,
    state: &RemoteAppState,
) -> Result<(), String> {
    if kuku_remote::portable::is_portable_mode() {
        return if passphrase.as_deref().is_none_or(|s| s.trim().is_empty()) {
            Ok(())
        } else {
            Err("便携模式下请使用加密安全库同步口令".into())
        };
    }
    save_relay_sync_passphrase(&state.data_dir, passphrase.as_deref())
}

pub fn remove_self_hosted_relay(
    id: String,
    state: &RemoteAppState,
) -> Result<Vec<SelfHostedRelayNode>, String> {
    let mut list = list_self_hosted_relays(state);
    list.retain(|n| n.id != id);
    crate::piv_auth::record_relay_tombstone(state, &id);
    if let Ok(mut g) = state.self_hosted_relays.write() {
        *g = list.clone();
    }
    persist_self_hosted_relays_in_state(state, &list)?;
    refresh_agent_self_hosted_enforced(state, &list);
    Ok(list)
}


#[derive(Debug, Clone, serde::Serialize)]
pub struct PrivateCloudStatusView {
    pub enabled: bool,
    pub ws_url: String,
    pub has_key: bool,
    pub peer_code: String,
    pub device_id: String,
}

fn current_private_cloud_status(state: &RemoteAppState) -> PrivateCloudStatusView {
    let cfg = state
        .standby_sh_config
        .read()
        .ok()
        .and_then(|g| g.clone());
    PrivateCloudStatusView {
        enabled: cfg.is_some(),
        ws_url: cfg.as_ref().map(|c| c.ws_url.clone()).unwrap_or_default(),
        has_key: cfg
            .as_ref()
            .and_then(|c| c.access_token.as_deref())
            .is_some_and(|s| !s.trim().is_empty()),
        peer_code: kuku_proto::derive_peer_code(&state.device_id),
        device_id: state.device_id.clone(),
    }
}

pub fn reconfigure_private_cloud_standby(state: &RemoteAppState) {
    if let Ok(mut guard) = state.standby_sh_shutdown.lock()
        && let Some(prev) = guard.take() {
            let _ = prev.send(true);
        }
    #[cfg(feature = "role-agent")]
    {
        if state.agent_backend.is_lan_only_mode() {
            return;
        }
        let cfg_opt = state
            .standby_sh_config
            .read()
            .ok()
            .and_then(|g| g.clone());
        let standby_active = cfg_opt.is_some();
        let any_sh = standby_active
            || !state
                .self_hosted_relays
                .read()
                .map(|g| g.is_empty())
                .unwrap_or(true);
        state.agent_backend.set_self_hosted_enforced(any_sh);

        let has_cloud_lease = state
            .account
            .read()
            .ok()
            .is_some_and(|a| a.lease.is_some());
        if !has_cloud_lease {
            if let Some(ref cfg) = cfg_opt {
                let key = cfg.access_token.as_deref().map(str::trim).unwrap_or("");
                state.agent_backend.set_bound_user_id(if key.is_empty() {
                    None
                } else {
                    Some(kuku_proto::private_node_scope_id(Some(key)))
                });
            } else {
                state.agent_backend.set_bound_user_id(None);
            }
        }
        #[cfg(any(
            target_os = "android",
            target_os = "macos",
            target_os = "windows",
            target_os = "linux"
        ))]
        if !state.agent_backend.is_shield_paused()
            && let Some(cfg) = cfg_opt
        {
            let port = if state.agent_backend.krp_port() > 0 {
                state.agent_backend.krp_port()
            } else {
                state
                    .agent_backend
                    .start_lan_listener(state.agent_backend.preferred_krp_port())
            };
            let tx = kuku_remote::spawn_private_node_standby_worker(
                cfg,
                kuku_remote::PrivateNodeAnnounceMeta {
                    node_kind: current_node_kind(),
                    apk_flavor: Some(active_apk_flavor()),
                    krp_port: port,
                },
                Arc::clone(&state.agent_backend) as Arc<dyn RemoteHostBackend>,
            );
            if let Ok(mut guard) = state.standby_sh_shutdown.lock() {
                *guard = Some(tx);
            }
        }
    }
}

pub fn get_private_cloud_config(state: &RemoteAppState) -> PrivateCloudStatusView {
    current_private_cloud_status(state)
}

pub async fn set_private_cloud_config(
    node_addr: String,
    access_key: Option<String>,
    state: &RemoteAppState,
) -> Result<PrivateCloudStatusView, String> {
    Box::pin(set_private_cloud_config_inner(node_addr, access_key, state)).await
}

async fn set_private_cloud_config_inner(
    node_addr: String,
    access_key: Option<String>,
    state: &RemoteAppState,
) -> Result<PrivateCloudStatusView, String> {
    let (effective_addr, effective_key_opt) = if node_addr
        .trim()
        .get(..16)
        .is_some_and(|p| p.eq_ignore_ascii_case("kuku-relay://v1/"))
    {
        let decoded = decode_relay_bundle_code(&node_addr, None)?;
        let first = decoded
            .into_iter()
            .next()
            .ok_or_else(|| "导入编码中未包含自建节点".to_owned())?;
        let merged_key = access_key
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .or(first.access_token);
        (first.ws_url, merged_key)
    } else {
        (node_addr, access_key)
    };
    let clean_ws = kuku_proto::normalize_private_node_ws_url(&effective_addr)?;
    let clean_key = kuku_proto::validate_self_hosted_access_key(effective_key_opt.as_deref())?;
    probe_private_node_connection(&clean_ws, Some(&clean_key)).await?;

    let cfg = StandbySelfHostedConfig {
        ws_url: clean_ws,
        room_id: kuku_proto::derive_peer_code(&state.device_id),
        access_token: Some(clean_key),
    };
    if let Ok(mut g) = state.standby_sh_config.write() {
        *g = Some(cfg.clone());
    }
    crate::piv_auth::record_standby_updated_now(state);
    if kuku_remote::portable::is_portable_mode() {
        crate::piv_auth::persist_portable_vault_if_writable(state)?;
    } else {
        save_standby_self_hosted(&state.data_dir, &cfg)?;
    }
    reconfigure_private_cloud_standby(state);
    Ok(current_private_cloud_status(state))
}

pub fn clear_private_cloud_config(state: &RemoteAppState) -> PrivateCloudStatusView {
    if let Ok(mut g) = state.standby_sh_config.write() {
        *g = None;
    }
    crate::piv_auth::record_standby_updated_now(state);
    if kuku_remote::portable::is_portable_mode() {
        let _ = crate::piv_auth::persist_portable_vault_if_writable(state);
    } else {
        clear_standby_self_hosted(&state.data_dir);
    }
    reconfigure_private_cloud_standby(state);
    current_private_cloud_status(state)
}

pub async fn list_private_cloud_peers(
    state: &RemoteAppState,
) -> Result<Vec<MeshNodeSummary>, String> {
    let cfg_opt = state
        .standby_sh_config
        .read()
        .ok()
        .and_then(|g| g.clone());
    let Some(cfg) = cfg_opt else {
        return Ok(Vec::new());
    };
    kuku_remote::list_private_node_peers(&cfg.ws_url, cfg.access_token.as_deref()).await
}

fn nic_hash_cache() -> &'static std::sync::Mutex<(std::time::Instant, u64)> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<(std::time::Instant, u64)>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| {
        std::sync::Mutex::new((
            std::time::Instant::now() - std::time::Duration::from_secs(10),
            0,
        ))
    })
}

pub fn compute_local_nic_hash_uncached() -> u64 {
    use std::hash::{Hash, Hasher};
    let mut ips = kuku_remote::detect_local_lan_ips(0);
    ips.sort();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    ips.hash(&mut h);
    let val = h.finish().max(1);
    if let Ok(mut g) = nic_hash_cache().lock() {
        *g = (std::time::Instant::now(), val);
    }
    val
}

pub fn compute_local_nic_hash_cached() -> u64 {
    if let Ok(g) = nic_hash_cache().lock()
        && g.0.elapsed() < std::time::Duration::from_millis(10_000)
        && g.1 != 0
    {
        return g.1;
    }
    compute_local_nic_hash_uncached()
}

pub fn get_agent_host_status_inner(state: &RemoteAppState) -> AgentHostStatusView {
    #[cfg(feature = "role-agent")]
    {
        state.agent_backend.status_view()
    }
    #[cfg(not(feature = "role-agent"))]
    {
        AgentHostStatusView {
            supported: false,
            host_id: state.device_id.clone(),
            host_name: crate::resolve_local_device_name(&state.data_dir),
            listening: false,
            shield_paused: true,
            krp_port: 0,
            hosting_remembered: false,
            remember_hosting_state: true,
            launch_at_login: false,
            close_to_tray: true,
            silent_autostart: true,
            headless_virtual_display: true,
            active_controllers: Vec::new(),
            bound_account_user_id: None,
            blackout_enabled: false,
            emergency_revoked_count: 0,
            requires_pin: false,
            has_static_pin: false,
            has_custom_password: false,
            dynamic_token_enabled: false,
            dynamic_token: None,
            dynamic_token_expires_at_ms: 0,
            manual_approval_enabled: false,
            require_verify_for_same_account: false,
            self_hosted_security_enforced: false,
            pending_approval: None,
            restricted_settings_likely: false,
            harmony_os_compat: false,
            harmony_os_version: None,
            screen_capture_granted: false,
            input_control_granted: false,
            last_disconnect_reason: None,
            input_events_received: 0,
            launched_packages: Vec::new(),
            allow_remote_terminal: false,
            allow_guest_power_control: false,
            mcp_allowed: false,
            mcp_allow_terminal_exec: false,
            mcp_allow_file_read: false,
            mcp_allow_file_write: false,
            mcp_allow_screen_capture: false,
            mcp_allow_gui_input: false,
            active_pty_sessions: 0,
            host_identity_pubkey_hex: None,
            trusted_controller_count: 0,
            lan_only_mode: false,
            guard_banner_mode: "lan_silent".to_owned(),
            local_lan_ips: Vec::new(),
            allow_port_mapping: false,
            port_mapping_scope: "disabled".to_owned(),
            active_port_mapping_streams: 0,
            custom_p2p_port: 0,
            external_wan_host: None,
            external_wan_port: 0,
            enable_local_upnp: false,
            upnp_mapped_addr: None,
            wol_enabled: false,
            wol_selected_macs: Vec::new(),
            wol_broadcast_addrs: Vec::new(),
            wol_bios_confirmed: false,
            wol_verified_at_ms: 0,
            wol_verified_macs: Vec::new(),
            wol_verified_os_ready: false,
            require_piv_hardware_controller: false,
        }
    }
}

pub async fn get_agent_host_status(
    state: &RemoteAppState,
) -> Result<AgentHostStatusView, String> {
    Ok(get_agent_host_status_inner(state))
}

pub async fn set_agent_security_pin(
    pin: Option<String>,
    state: &RemoteAppState,
) -> Result<AgentHostStatusView, String> {
    #[cfg(not(feature = "role-agent"))]
    {
        let _ = (pin, state);
        Err("agent host role is not enabled in this edition".into())
    }
    #[cfg(feature = "role-agent")]
    {
        let cleaned = pin.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
        if let Some(ref p) = cleaned {
            kuku_proto::validate_strong_security_pin(p)?;
        }
        state.agent_backend.set_security_pin(cleaned);
        if state.agent_backend.bound_account_user_id().is_none()
            && !state.agent_backend.has_any_active_verification()
        {
            state.agent_backend.stop_lan_listener();
        } else if cfg!(target_os = "android")
            && !state.agent_backend.is_shield_paused()
            && state.agent_backend.krp_port() == 0
        {
            state
                .agent_backend
                .start_lan_listener(state.agent_backend.preferred_krp_port());
        }
        Ok(state.agent_backend.status_view())
    }
}

#[cfg(feature = "role-agent")]
fn apply_lan_only_transition(state: &RemoteAppState, prev_lan_only: bool, next_lan_only: bool) {
    if next_lan_only {
        reconfigure_private_cloud_standby(state);
        sync_cloud_mesh_registration_inner(state);
        let _ = state
            .agent_backend
            .disconnect_non_lan_controllers("lan_only_mode_enabled");
        state.agent_backend.notify_guard_ui_changed();
    } else if prev_lan_only {
        reconfigure_private_cloud_standby(state);
        sync_cloud_mesh_registration_inner(state);
        state.agent_backend.notify_guard_ui_changed();
    }
}

pub async fn set_agent_security_options(
    dynamic_token_enabled: Option<bool>,
    manual_approval_enabled: Option<bool>,
    require_verify_for_same_account: Option<bool>,
    lan_only_mode: Option<bool>,
    guard_banner_mode: Option<String>,
    require_piv_hardware_controller: Option<bool>,
    state: &RemoteAppState,
) -> Result<AgentHostStatusView, String> {
    Box::pin(async move {
        #[cfg(not(feature = "role-agent"))]
        {
            let _ = (
                dynamic_token_enabled,
                manual_approval_enabled,
                require_verify_for_same_account,
                lan_only_mode,
                guard_banner_mode,
                require_piv_hardware_controller,
                state,
            );
            Err("agent host role is not enabled in this edition".into())
        }
        #[cfg(feature = "role-agent")]
        {
            state.agent_backend.set_security_options(
                dynamic_token_enabled,
                manual_approval_enabled,
                require_verify_for_same_account,
            );
            if let Some(req_piv) = require_piv_hardware_controller {
                state
                    .agent_backend
                    .set_require_piv_hardware_controller(req_piv);
            }
            if lan_only_mode.is_some() || guard_banner_mode.is_some() {
                let (prev_lan, next_lan) = state
                    .agent_backend
                    .set_lan_only_and_guard_banner_options(
                        lan_only_mode,
                        guard_banner_mode.as_deref(),
                    );
                apply_lan_only_transition(state, prev_lan, next_lan);
            }
            Ok(state.agent_backend.status_view())
        }
    })
    .await
}

pub async fn rotate_agent_dynamic_token(
    state: &RemoteAppState,
) -> Result<AgentHostStatusView, String> {
    #[cfg(not(feature = "role-agent"))]
    {
        let _ = state;
        Err("agent host role is not enabled in this edition".into())
    }
    #[cfg(feature = "role-agent")]
    {
        state.agent_backend.rotate_dynamic_token_now();
        Ok(state.agent_backend.status_view())
    }
}

pub async fn resolve_incoming_control_approval(
    request_id: String,
    approved: bool,
    state: &RemoteAppState,
) -> Result<AgentHostStatusView, String> {
    #[cfg(not(feature = "role-agent"))]
    {
        let _ = (request_id, approved, state);
        Err("agent host role is not enabled in this edition".into())
    }
    #[cfg(feature = "role-agent")]
    {
        #[cfg(target_os = "windows")]
        if approved {
            let now_ms = kuku_remote::now_epoch_ms();
            if now_ms.saturating_sub(crate::desktop_host::platform::last_remote_pointer_inject_ms())
                < 140
            {
                return Err(
                    "已拦截远端模拟鼠标点击授权，请使用被控端本地物理鼠标点击同意".into(),
                );
            }
        }
        let _ = state
            .agent_backend
            .resolve_manual_approval(&request_id, approved);
        Ok(state.agent_backend.status_view())
    }
}

pub fn list_trusted_controllers(
    state: &RemoteAppState,
) -> Vec<kuku_proto::TrustedControllerEntry> {
    #[cfg(not(feature = "role-agent"))]
    {
        let _ = state;
        Vec::new()
    }
    #[cfg(feature = "role-agent")]
    {
        state.agent_backend.list_trusted_controllers()
    }
}

pub fn revoke_trusted_controller(
    id_or_pubkey: String,
    state: &RemoteAppState,
) -> Result<Vec<kuku_proto::TrustedControllerEntry>, String> {
    #[cfg(not(feature = "role-agent"))]
    {
        let _ = (id_or_pubkey, state);
        Err("agent host role is not enabled in this edition".into())
    }
    #[cfg(feature = "role-agent")]
    {
        let _ = state.agent_backend.revoke_trusted_controller(&id_or_pubkey);
        Ok(state.agent_backend.list_trusted_controllers())
    }
}

pub fn clear_trusted_controllers(
    state: &RemoteAppState,
) -> Result<usize, String> {
    #[cfg(not(feature = "role-agent"))]
    {
        let _ = state;
        Err("agent host role is not enabled in this edition".into())
    }
    #[cfg(feature = "role-agent")]
    {
        Ok(state.agent_backend.clear_trusted_controllers())
    }
}

pub fn list_security_audit_logs(
    limit: Option<usize>,
    state: &RemoteAppState,
) -> Vec<kuku_proto::SecurityAuditRecord> {
    let capped = limit.unwrap_or(80).clamp(1, 300);
    #[cfg(not(feature = "role-agent"))]
    {
        kuku_remote::read_recent_security_audit_records(&state.data_dir, capped)
    }
    #[cfg(feature = "role-agent")]
    {
        state.agent_backend.list_security_audit_logs(capped)
    }
}

pub fn apply_effective_cloud_base_url(state: &RemoteAppState) {
    let base = official_update_cloud_base_url(state);
    #[cfg(feature = "role-agent")]
    state.agent_backend.set_cloud_base_url(&base);
    #[cfg(not(feature = "role-agent"))]
    let _ = base;
}

pub fn sync_cloud_mesh_registration_inner(state: &RemoteAppState) {
    apply_effective_cloud_base_url(state);
    #[cfg(feature = "role-agent")]
    if state.agent_backend.is_lan_only_mode() {
        state.replace_cloud_handle(None);
        return;
    }
    let acc = state.account.read().map(|g| g.clone()).unwrap_or_default();
    let (Some(url), Some(tok), Some(lease)) = (acc.cloud_url, acc.access_token, acc.lease) else {
        return;
    };
    #[cfg(feature = "role-agent")]
    state
        .agent_backend
        .set_bound_user_id(Some(lease.user_id.clone()));
    #[cfg(not(feature = "role-agent"))]
    let _ = lease;

    #[cfg(all(
        feature = "role-agent",
        any(
            target_os = "android",
            target_os = "ios",
            target_os = "macos",
            target_os = "windows",
            target_os = "linux"
        )
    ))]
    let (krp_port, lan_addrs, targets, host_backend): HostRegistrationTuple = if !state.agent_backend.is_shield_paused() {
        (
            state.agent_backend.krp_port(),
            state.agent_backend.lan_addrs_if_listening(),
            state.agent_backend.list_targets(),
            Some(Arc::clone(&state.agent_backend) as Arc<dyn RemoteHostBackend>),
        )
    } else {
        (0, Vec::new(), Vec::new(), None)
    };
    #[cfg(not(all(
        feature = "role-agent",
        any(
            target_os = "android",
            target_os = "ios",
            target_os = "macos",
            target_os = "windows",
            target_os = "linux"
        )
    )))]
    let (krp_port, lan_addrs, targets, host_backend): HostRegistrationTuple = (0, Vec::new(), Vec::new(), None);

    let resolved_name = crate::resolve_local_device_name(&state.data_dir);
    let requires_pin = {
        #[cfg(feature = "role-agent")]
        {
            state.agent_backend.requires_pin()
        }
        #[cfg(not(feature = "role-agent"))]
        {
            false
        }
    };

    let (wol_enabled, wol_macs, wol_broadcast_addrs) = {
        #[cfg(feature = "role-agent")]
        {
            state.agent_backend.wol_registration_tuple()
        }
        #[cfg(not(feature = "role-agent"))]
        {
            (false, Vec::new(), Vec::new())
        }
    };

    if let Ok(ch) = state.cloud_handle.lock()
        && let Some(ref existing_handle) = *ch
        && existing_handle.matches_session(&url, &tok)
        && existing_handle.matches_registration_endpoint(krp_port, host_backend.is_some())
    {
        existing_handle.update_live_wol_registration(
            wol_enabled,
            wol_macs,
            wol_broadcast_addrs,
        );
        let _ = existing_handle.push_live_registration(
            &resolved_name,
            Some(requires_pin),
            Some(targets),
        );
        return;
    }

    let reg = MeshDeviceRegistration {
        device_id: state.device_id.clone(),
        display_name: resolved_name,
        os_platform: current_os_label().to_owned(),
        node_kind: current_node_kind(),
        apk_flavor: Some(active_apk_flavor()),
        public_key_hex: state.device_pubkey_hex.clone(),
        krp_port,
        lan_addrs,
        wan_addrs: Vec::new(),
        wol_enabled,
        wol_macs,
        wol_broadcast_addrs,
        requires_pin,
        targets,
        ext: kuku_proto::KrpExtBag::new(),
    };
    let fast_initial_register = state
        .startup_handoff_armed
        .load(std::sync::atomic::Ordering::SeqCst);
    if let Ok(handle) = kuku_remote::cloud::spawn_cloud_mesh_agent_with_options(
        url,
        tok,
        reg,
        host_backend,
        fast_initial_register,
    ) {
        state.replace_cloud_handle(Some(handle));
    }
}

/// Automatically restores local controlled hosting on startup / session refresh when the user had
/// previously enabled hosting (`hosting_remembered && remember_hosting_state`) and OS permissions
/// are granted.
pub fn try_auto_restore_agent_hosting(state: &RemoteAppState) {
    if kuku_remote::portable::is_portable_mode()
        && !kuku_remote::portable::portable_allow_host_mode()
    {
        return;
    }
    #[cfg(all(
        feature = "role-agent",
        any(
            target_os = "android",
            target_os = "ios",
            target_os = "macos",
            target_os = "windows",
            target_os = "linux"
        )
    ))]
    {
        let handoff_armed = state
            .startup_handoff_armed
            .load(std::sync::atomic::Ordering::SeqCst);
        let should_restore = handoff_armed || state.agent_backend.should_auto_restore_hosting();
        if should_restore
            && (state.agent_backend.is_shield_paused() || state.agent_backend.krp_port() == 0)
        {
            let _ = resume_agent_hosting_inner(state);
        }
    }
    let needs_cloud_sync = state
        .cloud_handle
        .lock()
        .ok()
        .is_some_and(|ch| ch.is_none());
    if needs_cloud_sync {
        sync_cloud_mesh_registration_inner(state);
    }
}

/// Starts KRP LAN listener + Private Cloud / Official Cloud mesh registration unconditionally
/// when launched as the macOS `LoginWindow` or Windows `Winlogon` pre-login daemon (`--loginwindow-agent`),
/// before any user logs into the desktop session.
pub fn force_start_loginwindow_hosting(state: &RemoteAppState) {
    #[cfg(all(feature = "role-agent", any(target_os = "macos", target_os = "windows")))]
    {
        let has_account_uid = state
            .account
            .read()
            .ok()
            .and_then(|a| a.lease.as_ref().map(|l| l.user_id.clone()));
        if let Some(uid) = has_account_uid {
            state.agent_backend.set_bound_user_id(Some(uid));
        }
        let _ = state
            .agent_backend
            .start_lan_listener(state.agent_backend.preferred_krp_port());
        state.agent_backend.mark_hosting_remembered(true);
        reconfigure_private_cloud_standby(state);
        sync_cloud_mesh_registration_inner(state);
    }
    #[cfg(not(all(feature = "role-agent", any(target_os = "macos", target_os = "windows"))))]
    let _ = state;
}

pub fn stop_all_agent_sessions_inner(
    state: &RemoteAppState,
    reason: &str,
) -> AgentHostStatusView {
    state.replace_cloud_handle(None);
    if let Ok(mut sh) = state.standby_sh_shutdown.lock()
        && let Some(prev) = sh.take() {
            let _ = prev.send(true);
        }
    #[cfg(feature = "role-agent")]
    {
        state.agent_backend.mark_hosting_remembered(false);
        state.agent_backend.emergency_stop(reason);
        sync_cloud_mesh_registration_inner(state);
        state.agent_backend.status_view()
    }
    #[cfg(not(feature = "role-agent"))]
    {
        let _ = reason;
        AgentHostStatusView {
            supported: false,
            host_id: state.device_id.clone(),
            host_name: crate::resolve_local_device_name(&state.data_dir),
            listening: false,
            shield_paused: true,
            krp_port: 0,
            hosting_remembered: false,
            remember_hosting_state: true,
            launch_at_login: false,
            close_to_tray: true,
            silent_autostart: true,
            headless_virtual_display: true,
            active_controllers: Vec::new(),
            bound_account_user_id: None,
            blackout_enabled: false,
            emergency_revoked_count: 0,
            requires_pin: false,
            has_static_pin: false,
            has_custom_password: false,
            dynamic_token_enabled: false,
            dynamic_token: None,
            dynamic_token_expires_at_ms: 0,
            manual_approval_enabled: false,
            require_verify_for_same_account: false,
            self_hosted_security_enforced: false,
            pending_approval: None,
            restricted_settings_likely: false,
            harmony_os_compat: false,
            harmony_os_version: None,
            screen_capture_granted: false,
            input_control_granted: false,
            last_disconnect_reason: None,
            input_events_received: 0,
            launched_packages: Vec::new(),
            allow_remote_terminal: false,
            allow_guest_power_control: false,
            mcp_allowed: false,
            mcp_allow_terminal_exec: false,
            mcp_allow_file_read: false,
            mcp_allow_file_write: false,
            mcp_allow_screen_capture: false,
            mcp_allow_gui_input: false,
            active_pty_sessions: 0,
            host_identity_pubkey_hex: None,
            trusted_controller_count: 0,
            lan_only_mode: false,
            guard_banner_mode: "lan_silent".to_owned(),
            local_lan_ips: Vec::new(),
            allow_port_mapping: false,
            port_mapping_scope: "disabled".to_owned(),
            active_port_mapping_streams: 0,
            custom_p2p_port: 0,
            external_wan_host: None,
            external_wan_port: 0,
            enable_local_upnp: false,
            upnp_mapped_addr: None,
            wol_enabled: false,
            wol_selected_macs: Vec::new(),
            wol_broadcast_addrs: Vec::new(),
            wol_bios_confirmed: false,
            wol_verified_at_ms: 0,
            wol_verified_macs: Vec::new(),
            wol_verified_os_ready: false,
            require_piv_hardware_controller: false,
        }
    }
}

/// Disconnects all currently active remote controllers immediately via `SessionKicked`
/// while keeping LAN & Cloud standby online so manual reconnection succeeds at any time.
pub fn disconnect_active_agent_sessions_inner(
    state: &RemoteAppState,
    reason: &str,
) -> AgentHostStatusView {
    #[cfg(feature = "role-agent")]
    {
        let was_listening = !state.agent_backend.is_shield_paused();
        state.agent_backend.disconnect_active_controllers(reason);
        if was_listening && state.agent_backend.krp_port() == 0 {
            let _ = state
                .agent_backend
                .start_lan_listener(state.agent_backend.preferred_krp_port());
        }
        state.agent_backend.notify_guard_ui_changed();
        state.agent_backend.status_view()
    }
    #[cfg(not(feature = "role-agent"))]
    {
        let _ = reason;
        stop_all_agent_sessions_inner(state, "unsupported")
    }
}

pub fn resume_agent_hosting_inner(
    state: &RemoteAppState,
) -> Result<AgentHostStatusView, String> {
    if !kuku_remote::portable::portable_allow_host_mode() {
        return Err(
            "便携模式下默认禁止开启宿主机被控端 (portable_allow_host_mode = false)".into(),
        );
    }
    #[cfg(not(feature = "role-agent"))]
    {
        let _ = state;
        Err("agent host role is not enabled in this edition".into())
    }
    #[cfg(all(
        feature = "role-agent",
        any(
            target_os = "android",
            target_os = "ios",
            target_os = "macos",
            target_os = "windows",
            target_os = "linux"
        )
    ))]
    {
        let (screen_ok, input_ok) = state.agent_backend.permission_grants();
        let os_lbl = current_os_label();
        let desktop_terminal_ready = matches!(os_lbl, "macos" | "windows" | "linux")
            && state.agent_backend.status_view().allow_remote_terminal;
        if !desktop_terminal_ready {
            crate::agent_host::validate_host_permissions(os_lbl, screen_ok, input_ok)?;
        }

        let has_standby_cfg = state
            .standby_sh_config
            .read()
            .ok()
            .and_then(|g| g.clone())
            .is_some();
        let has_account_uid = state
            .account
            .read()
            .ok()
            .and_then(|a| a.lease.as_ref().map(|l| l.user_id.clone()));
        if let Some(uid) = has_account_uid {
            state.agent_backend.set_bound_user_id(Some(uid));
        }
        if state.agent_backend.bound_account_user_id().is_none()
            && !state.agent_backend.has_any_active_verification()
            && !has_standby_cfg
        {
            return Err("请先登录账号，或开启安全码 / 5分钟安全令牌 / 手动接收申请".into());
        }
        let _port = state
            .agent_backend
            .start_lan_listener(state.agent_backend.preferred_krp_port());
        if state.agent_backend.status_view().remember_hosting_state {
            state.agent_backend.mark_hosting_remembered(true);
        } else {
            state.agent_backend.notify_guard_ui_changed();
        }
        reconfigure_private_cloud_standby(state);
        sync_cloud_mesh_registration_inner(state);
        Ok(state.agent_backend.status_view())
    }
    #[cfg(all(
        feature = "role-agent",
        not(any(
            target_os = "android",
            target_os = "ios",
            target_os = "macos",
            target_os = "windows",
            target_os = "linux"
        ))
    ))]
    {
        let _ = state;
        Err("agent host role is only active on Android, iOS, macOS, and Windows devices".into())
    }
}

/// Immediately cuts off all active KRP host listeners, Cloud relay tunnels, and AMOLED blackout
/// (`docs/08` anti-spy kill switch). If signed into KuKu Cloud, keeps the session online in
/// controller-only mode (`targets = []`, `host_backend = None`) so remote hosting is revoked while
/// outbound device browsing remains functional.
pub async fn stop_all_agent_sessions(
    reason: Option<String>,
    state: &RemoteAppState,
) -> Result<AgentHostStatusView, String> {
    let why = reason
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("manual_emergency_stop");
    Ok(stop_all_agent_sessions_inner(state, why))
}

pub async fn disconnect_active_agent_sessions(
    reason: Option<String>,
    state: &RemoteAppState,
) -> Result<AgentHostStatusView, String> {
    let why = reason
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("host_user_disconnect_session");
    Ok(disconnect_active_agent_sessions_inner(state, why))
}

/// Enables (or re-arms) the local Agent KRP listener and re-syncs Cloud / Private Cloud presence
/// ONLY after verifying that all required OS permissions are granted.
pub async fn resume_agent_hosting(
    state: &RemoteAppState,
) -> Result<AgentHostStatusView, String> {
    resume_agent_hosting_inner(state)
}

pub async fn set_local_device_name(
    device_name: Option<String>,
    state: &RemoteAppState,
) -> Result<AgentHostStatusView, String> {
    let custom_clean = crate::sanitize_custom_device_name(device_name.as_deref());
    let resolved = crate::persist_local_device_name(&state.data_dir, custom_clean.as_deref());
    #[cfg(feature = "role-agent")]
    {
        state
            .agent_backend
            .set_host_name(resolved.clone(), custom_clean.is_some());
    }

    reconfigure_private_cloud_standby(state);
    sync_cloud_mesh_registration_inner(state);

    let cloud_commit = {
        let acc = state.account.read().map(|g| g.clone()).unwrap_or_default();
        match (acc.signed_in, acc.cloud_url, acc.access_token) {
            (true, Some(url), Some(tok)) if !tok.trim().is_empty() => {
                let reg_snapshot = state.cloud_handle.lock().ok().and_then(|ch| {
                    ch.as_ref()
                        .map(|h| h.push_live_registration(&resolved, None, None))
                });
                reg_snapshot.map(|reg| (url, tok, reg))
            }
            _ => None,
        }
    };
    if let Some((url, tok, reg)) = cloud_commit {
        let _ = tokio::time::timeout(
            std::time::Duration::from_millis(1800),
            CloudClient::new(&url).register_device(&tok, &reg),
        )
        .await;
    }

    #[cfg(not(mobile))]
    state.ui_port().refresh_tray_and_guard();
    Ok(get_agent_host_status_inner(state))
}

#[allow(clippy::too_many_arguments)]
pub async fn set_agent_host_preferences(
    remember_hosting_state: Option<bool>,
    launch_at_login: Option<bool>,
    close_to_tray: Option<bool>,
    silent_autostart: Option<bool>,
    lan_only_mode: Option<bool>,
    guard_banner_mode: Option<String>,
    state: &RemoteAppState,
) -> Result<AgentHostStatusView, String> {
    Box::pin(async move {
        if let Some(autostart) = launch_at_login {
            let _ = crate::autostart::set_autostart_enabled(autostart)?;
        }
        #[cfg(feature = "role-agent")]
        {
            state.agent_backend.set_host_preferences(
                remember_hosting_state,
                close_to_tray,
                silent_autostart,
            );
            if lan_only_mode.is_some() || guard_banner_mode.is_some() {
                let (prev_lan, next_lan) = state
                    .agent_backend
                    .set_lan_only_and_guard_banner_options(
                        lan_only_mode,
                        guard_banner_mode.as_deref(),
                    );
                apply_lan_only_transition(state, prev_lan, next_lan);
            }
            state.ui_port().refresh_tray_and_guard();
            Ok(state.agent_backend.status_view())
        }
        #[cfg(not(feature = "role-agent"))]
        {
            let _ = (
                remember_hosting_state,
                close_to_tray,
                silent_autostart,
                lan_only_mode,
                guard_banner_mode,
            );
            Ok(get_agent_host_status_inner(state))
        }
    })
    .await
}

pub async fn get_desktop_permissions() -> Result<crate::desktop_host::DesktopPermissionStatus, String> {
    tokio::task::spawn_blocking(crate::desktop_host::permission_status)
        .await
        .map_err(|e| e.to_string())
}

pub async fn get_macos_prelogin_status() -> Result<crate::autostart::MacosPreloginStatus, String> {
    tokio::task::spawn_blocking(crate::autostart::get_macos_prelogin_status)
        .await
        .map_err(|e| e.to_string())
}

pub async fn install_macos_prelogin_service(
    state: &RemoteAppState,
) -> Result<crate::autostart::MacosPreloginStatus, String> {
    let data_dir = state.data_dir.clone();
    tokio::task::spawn_blocking(move || crate::autostart::install_macos_prelogin_service(&data_dir))
        .await
        .map_err(|e| e.to_string())?
}

pub async fn uninstall_macos_prelogin_service() -> Result<crate::autostart::MacosPreloginStatus, String> {
    tokio::task::spawn_blocking(crate::autostart::uninstall_macos_prelogin_service)
        .await
        .map_err(|e| e.to_string())?
}

pub async fn trigger_macos_filevault_authrestart() -> Result<(), String> {
    tokio::task::spawn_blocking(crate::autostart::trigger_macos_filevault_authrestart)
        .await
        .map_err(|e| e.to_string())?
}

pub async fn get_windows_prelogin_status() -> Result<crate::win_service::WindowsPreloginStatus, String> {
    tokio::task::spawn_blocking(crate::win_service::get_windows_prelogin_status)
        .await
        .map_err(|e| e.to_string())
}

pub async fn install_windows_prelogin_service(
    state: &RemoteAppState,
) -> Result<crate::win_service::WindowsPreloginStatus, String> {
    let data_dir = state.data_dir.clone();
    tokio::task::spawn_blocking(move || crate::win_service::install_windows_prelogin_service(&data_dir))
        .await
        .map_err(|e| e.to_string())?
}

pub async fn uninstall_windows_prelogin_service() -> Result<crate::win_service::WindowsPreloginStatus, String> {
    tokio::task::spawn_blocking(crate::win_service::uninstall_windows_prelogin_service)
        .await
        .map_err(|e| e.to_string())?
}

pub async fn get_virtual_display_host_status() -> Result<crate::desktop_host::VirtualDisplayHostStatus, String> {
    tokio::task::spawn_blocking(crate::desktop_host::virtual_display_host_status)
        .await
        .map_err(|e| e.to_string())
}

pub async fn set_headless_virtual_display_pref(
    enabled: bool,
    state: &RemoteAppState,
) -> Result<crate::desktop_host::VirtualDisplayHostStatus, String> {
    #[cfg(feature = "role-agent")]
    {
        state.agent_backend.set_headless_virtual_display(enabled);
    }
    #[cfg(not(feature = "role-agent"))]
    {
        let _ = state;
        crate::desktop_host::set_headless_virtual_display_enabled(enabled);
    }
    tokio::task::spawn_blocking(crate::desktop_host::virtual_display_host_status)
        .await
        .map_err(|e| e.to_string())
}

pub async fn prepare_local_virtual_display_driver(
    activate_now: Option<bool>,
) -> Result<crate::desktop_host::VirtualDisplayHostStatus, String> {
    let activate = activate_now.unwrap_or(false);
    tokio::task::spawn_blocking(move || crate::desktop_host::prepare_virtual_display_driver(activate))
        .await
        .map_err(|e| e.to_string())?
}

pub async fn set_local_virtual_display_active(
    active: bool,
) -> Result<crate::desktop_host::VirtualDisplayHostStatus, String> {
    tokio::task::spawn_blocking(move || {
        if active {
            crate::desktop_host::prepare_virtual_display_driver(true)
        } else {
            let _ = crate::desktop_host::remove_virtual_display("all");
            Ok(crate::desktop_host::virtual_display_host_status())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

pub async fn request_desktop_permission(
    kind: String,
    state: &RemoteAppState,
) -> Result<crate::desktop_host::DesktopPermissionStatus, String> {
    let k = kind.clone();
    let ok = tokio::task::spawn_blocking(move || crate::desktop_host::request_permission(&k))
        .await
        .unwrap_or(false);
    if kind == "admin" && ok {
        #[cfg(target_os = "windows")]
        {
            crate::desktop_host::release_single_instance_mutex();
            #[cfg(feature = "role-agent")]
            state.agent_backend.stop_lan_listener();
            let ui = state.ui_port();
            crate::spawn_bg(async move {
                tokio::time::sleep(std::time::Duration::from_millis(80)).await;
                ui.mark_quitting();
                ui.close_or_destroy_all_windows();
                ui.request_exit(0);
            });
        }
        #[cfg(not(target_os = "windows"))]
        let _ = state;
    } else {
        let _ = state;
    }
    tokio::task::spawn_blocking(crate::desktop_host::permission_status)
        .await
        .map_err(|e| e.to_string())
}

static LITE_EDITION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Marks the running process as `KuKu Remote Lite` (`cpui`) so update slots,
/// split-OTA checks, and in-place installer logic follow Lite rules at runtime.
pub fn mark_lite_edition() {
    LITE_EDITION.store(true, std::sync::atomic::Ordering::Release);
}

/// Returns `true` when the current process runs as `KuKu Remote Lite`.
pub fn is_lite_edition() -> bool {
    LITE_EDITION.load(std::sync::atomic::Ordering::Acquire)
}

pub const fn macos_update_platform_slot_for_arch(arch: &str) -> &'static str {
    if arch.len() == 6 {
        let b = arch.as_bytes();
        if b[0] == b'x'
            && b[1] == b'8'
            && b[2] == b'6'
            && b[3] == b'_'
            && b[4] == b'6'
            && b[5] == b'4'
        {
            return "darwin-x64";
        }
    }
    "darwin-arm64"
}

pub fn linux_update_platform_slot_for_arch(arch: &str) -> &'static str {
    match arch {
        "aarch64" => "linux-arm64",
        _ => "linux-x64",
    }
}

pub fn lite_platform_slot_for_base(base_slot: &str) -> &'static str {
    match base_slot {
        "win-x64" => "win-x64-lite",
        "darwin-arm64" => "darwin-arm64-lite",
        "darwin-x64" => "darwin-x64-lite",
        "linux-x64" => "linux-x64-lite",
        "linux-arm64" => "linux-arm64-lite",
        "ios" => "ios",
        "android-controller" => "android-controller",
        "android-agent" => "android-agent",
        "android-full" => "android-full",
        _ => "darwin-arm64-lite",
    }
}

pub fn update_platform_slot_for(os: &str, arch: &str, is_lite: bool) -> &'static str {
    let base = match os {
        "windows" => "win-x64",
        "linux" => linux_update_platform_slot_for_arch(arch),
        _ => macos_update_platform_slot_for_arch(arch),
    };
    if is_lite {
        lite_platform_slot_for_base(base)
    } else {
        base
    }
}

pub fn current_update_platform_slot() -> &'static str {
    #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
    {
        update_platform_slot_for(std::env::consts::OS, std::env::consts::ARCH, is_lite_edition())
    }
    #[cfg(target_os = "ios")]
    {
        "ios"
    }
    #[cfg(target_os = "android")]
    {
        match crate::active_apk_flavor() {
            kuku_proto::AndroidApkFlavor::Controller => "android-controller",
            kuku_proto::AndroidApkFlavor::Agent => "android-agent",
            kuku_proto::AndroidApkFlavor::Full => "android-full",
        }
    }
    #[cfg(not(any(
        target_os = "windows",
        target_os = "macos",
        target_os = "linux",
        target_os = "ios",
        target_os = "android"
    )))]
    {
        if is_lite_edition() {
            "darwin-arm64-lite"
        } else {
            "darwin-arm64"
        }
    }
}

pub fn active_cloud_base_url(state: &RemoteAppState) -> String {
    state
        .account
        .read()
        .ok()
        .and_then(|a| a.cloud_url.clone())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_OFFICIAL_CLOUD_URL.to_owned())
}

pub fn get_hot_ui_boot_descriptor(
    state: &RemoteAppState,
) -> crate::ota_updater::HotUiBootDescriptor {
    crate::ota_updater::get_hot_ui_boot_descriptor_inner(&state.data_dir)
}

pub fn confirm_hot_ui_healthy(version: String, state: &RemoteAppState) {
    crate::ota_updater::confirm_hot_ui_healthy_inner(&state.data_dir, &version);
}

pub fn report_hot_ui_boot_failure(
    version: String,
    reason: String,
    state: &RemoteAppState,
) {
    crate::ota_updater::report_hot_ui_boot_failure_inner(&state.data_dir, &version, &reason);
}

pub fn confirm_app_boot_healthy(state: &RemoteAppState) {
    crate::ota_rollback::confirm_app_boot_healthy(&state.data_dir);
}

pub fn get_ota_rollback_status(
    state: &RemoteAppState,
) -> crate::ota_rollback::OtaRollbackStatusView {
    crate::ota_rollback::get_ota_rollback_status(&state.data_dir)
}

pub fn dismiss_auto_rollback_notice(state: &RemoteAppState) {
    crate::ota_rollback::dismiss_auto_rollback_notice(&state.data_dir);
}

#[cfg(not(any(
    target_os = "ios",
    all(target_os = "android", not(feature = "role-agent"))
)))]
struct RollbackFeedbackBuildArgs<'a> {
    from_version: &'a str,
    to_version: &'a str,
    track: &'a str,
    trigger: &'a str,
    reasons: &'a [String],
    user_note: &'a str,
    include_diag_log: bool,
    anonymous: bool,
    diag_log_excerpt: Option<String>,
    crash_summary: Option<String>,
}

#[cfg(not(any(
    target_os = "ios",
    all(target_os = "android", not(feature = "role-agent"))
)))]
fn build_rollback_feedback_request(
    args: RollbackFeedbackBuildArgs<'_>,
) -> kuku_proto::CloudFeedbackSubmitRequest {
    let RollbackFeedbackBuildArgs {
        from_version,
        to_version,
        track,
        trigger,
        reasons,
        user_note,
        include_diag_log,
        anonymous,
        diag_log_excerpt,
        crash_summary,
    } = args;
    let reason_label = |code: &str| -> &'static str {
        match code.trim() {
            "crash" => "启动/运行闪退",
            "display_glitch" => "画面黑屏/花屏/卡顿",
            "connection" => "无法连接/频繁断连",
            "input_ime" => "键鼠/输入法异常",
            "ui_broken" => "界面错乱/功能失效",
            "other" => "其他问题",
            _ => "版本异常",
        }
    };
    let readable_reasons: Vec<&str> = reasons.iter().map(|r| reason_label(r)).collect();
    let summary_part = if readable_reasons.is_empty() {
        if trigger == "manual" {
            "用户主动回退".to_owned()
        } else {
            "启动异常自动回退".to_owned()
        }
    } else {
        readable_reasons.join("、")
    };

    let category = if reasons.len() == 1 && reasons[0] == "connection" {
        "connection".to_owned()
    } else if reasons.len() == 1 && reasons[0] == "display_glitch" {
        "performance".to_owned()
    } else {
        "bug".to_owned()
    };

    let title = format!("[OTA回退 v{to_version} → v{from_version}] {summary_part}");
    let mut desc_lines = vec![
        format!("触发方式: {trigger} (轨道: {track})"),
        format!("问题版本: v{to_version} → 回退至: v{from_version}"),
    ];
    if !readable_reasons.is_empty() {
        desc_lines.push(format!("回退原因: {}", readable_reasons.join("、")));
    }
    if let Some(ref crash) = crash_summary
        && !crash.trim().is_empty()
    {
        desc_lines.push(format!("异常摘要: {}", crash.trim()));
    }
    if !user_note.trim().is_empty() {
        desc_lines.push(format!("用户补充说明:\n{}", user_note.trim()));
    } else {
        desc_lines.push("用户补充说明: （未填写）".to_owned());
    }

    let mut consented_fields = vec!["app_version".to_owned()];
    let system_info = if include_diag_log {
        consented_fields.push("system_info".to_owned());
        let env = kuku_proto::collect_local_environment_preview();
        Some(kuku_proto::FeedbackSystemDiagnostics {
            os_platform: env.os_platform,
            os_version: env.os_version,
            cpu_arch: env.cpu_arch,
            memory_gb: env.memory_gb,
            screen_info: None,
            extra_summary: Some(format!(
                "rollback_from={from_version} rollback_to={to_version} track={track} trigger={trigger} reasons={}",
                reasons.join(",")
            )),
        })
    } else {
        None
    };

    let diag_log = if include_diag_log {
        if let Some(txt) = diag_log_excerpt.filter(|s| !s.trim().is_empty()) {
            consented_fields.push("diagnostic_log".to_owned());
            Some(txt)
        } else {
            None
        }
    } else {
        None
    };

    if !anonymous {
        consented_fields.push("account_identity".to_owned());
    }

    kuku_proto::CloudFeedbackSubmitRequest {
        product: "kuku-remote".to_owned(),
        category,
        title,
        description: desc_lines.join("\n"),
        app_version: Some(to_version.to_owned()),
        system_info,
        contact_email: None,
        screenshots: Vec::new(),
        diagnostic_log: diag_log,
        consented_fields,
        bind_account: Some(!anonymous),
    }
}

pub async fn rollback_last_hot_update(
    feedback: Option<crate::ota_rollback::RollbackFeedbackInput>,
    state: &RemoteAppState,
) -> Result<String, String> {
    Box::pin(rollback_last_hot_update_inner(feedback, state)).await
}

async fn rollback_last_hot_update_inner(
    feedback: Option<crate::ota_rollback::RollbackFeedbackInput>,
    state: &RemoteAppState,
) -> Result<String, String> {
    #[cfg(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    ))]
    {
        let _ = (feedback, state);
        Err("当前商店/iOS 版本不支持热更新回退".into())
    }

    #[cfg(not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    )))]
    {
        if !crate::ota_updater::split_ota_enabled() {
            return Err("当前版本或运行模式不支持热更新回退".into());
        }
        let status = crate::ota_rollback::get_ota_rollback_status(&state.data_dir);
        if !status.can_rollback {
            return Err("当前没有可回退的上一级热更新版本".into());
        }
        let track = status.track.unwrap_or_default();
        let from_ver = status.from_version.unwrap_or_default();
        let to_ver = status.to_version.unwrap_or_default();
        if from_ver.is_empty() || to_ver.is_empty() {
            return Err("回退版本元数据不完整".into());
        }

        if let Some(ref fb) = feedback
            && fb.submit_feedback
        {
            crate::ota_rollback::save_pending_rollback_feedback(
                &state.data_dir,
                &from_ver,
                &to_ver,
                &track,
                "manual",
                fb,
                None,
            )?;
        }

        if track == "ui_hot" {
            let restored = crate::ota_updater::rollback_hot_ui_to_previous_or_factory(
                &state.data_dir,
                &to_ver,
            )?;
            let _ = crate::ota_rollback::consume_ui_rollback_tx(&state.data_dir, "manual_rollback");
            kuku_proto::record_diag(
                kuku_proto::DiagLevel::Info,
                "ota.manual_rollback",
                &format!("rolled back UI OTA v{to_ver} -> v{restored}"),
            );
            return Ok(format!("ui_rolled_back:{restored}"));
        }

        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if track == "core_silent" {
            let Some(tx) = crate::ota_rollback::read_active_core_tx(&state.data_dir) else {
                return Err("未找到有效核心热更事务".into());
            };
            let data_dir = state.data_dir.clone();
            let ui = state.ui_port();
            let tx_clone = tx.clone();
            tokio::task::spawn_blocking(move || -> Result<(), String> {
                crate::ota_rollback::restore_core_backup_for_tx(&data_dir, &tx_clone)?;
                let _ = crate::ota_rollback::consume_core_rollback_tx(&data_dir, "manual_rollback");
                kuku_proto::record_diag(
                    kuku_proto::DiagLevel::Info,
                    "ota.manual_rollback",
                    &format!("rolled back Core OTA v{} -> v{}", tx_clone.to_version, tx_clone.from_version),
                );
                let _ = crate::ota_updater::prepare_core_patch_handoff_before_spawn(
                    ui.as_ref(),
                    &tx_clone.from_version,
                    1200,
                );
                crate::thread_guard::execute_global_ordered_shutdown(400);
                ui.mark_quitting();
                kuku_proto::mark_clean_process_exit(&data_dir);
                crate::desktop_host::release_single_instance_mutex();
                ui.close_or_destroy_all_windows();
                crate::ota_rollback::relaunch_restored_core_binary(&tx_clone, true);
                ui.request_exit(0);
                Ok(())
            })
            .await
            .map_err(|e| format!("核心回退任务异常: {e}"))??;
            return Ok(format!("core_rolling_back:{}", tx.from_version));
        }

        Err("未知的热更新回退轨道".into())
    }
}

pub async fn flush_pending_rollback_feedback(
    state: &RemoteAppState,
) -> Result<Option<kuku_proto::CloudFeedbackSubmitResponse>, String> {
    Box::pin(flush_pending_rollback_feedback_inner(state)).await
}

async fn flush_pending_rollback_feedback_inner(
    state: &RemoteAppState,
) -> Result<Option<kuku_proto::CloudFeedbackSubmitResponse>, String> {
    #[cfg(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    ))]
    {
        let _ = state;
        Ok(None)
    }

    #[cfg(not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    )))]
    {
        let Some(draft) = crate::ota_rollback::load_pending_rollback_feedback(&state.data_dir)
        else {
            return Ok(None);
        };
        let payload = build_rollback_feedback_request(RollbackFeedbackBuildArgs {
            from_version: &draft.from_version,
            to_version: &draft.to_version,
            track: &draft.track,
            trigger: &draft.trigger,
            reasons: &draft.reasons,
            user_note: &draft.user_note,
            include_diag_log: draft.include_diag_log,
            anonymous: draft.anonymous,
            diag_log_excerpt: draft.diag_log_excerpt.clone(),
            crash_summary: draft.crash_summary.clone(),
        });
        let base_url = official_update_cloud_base_url(state);
        let tok_opt = state
            .account
            .read()
            .ok()
            .and_then(|a| a.access_token.clone());
        let effective_tok = if draft.anonymous {
            None
        } else {
            tok_opt.as_deref()
        };
        match CloudClient::new(&base_url)
            .submit_feedback(effective_tok, &payload)
            .await
        {
            Ok(resp) => {
                crate::ota_rollback::increment_or_clear_pending_rollback_feedback(
                    &state.data_dir,
                    true,
                );
                Ok(Some(resp))
            }
            Err(err) => {
                crate::ota_rollback::increment_or_clear_pending_rollback_feedback(
                    &state.data_dir,
                    false,
                );
                Err(err)
            }
        }
    }
}

pub async fn submit_auto_rollback_feedback(
    input: crate::ota_rollback::RollbackFeedbackInput,
    state: &RemoteAppState,
) -> Result<kuku_proto::CloudFeedbackSubmitResponse, String> {
    Box::pin(submit_auto_rollback_feedback_inner(input, state)).await
}

async fn submit_auto_rollback_feedback_inner(
    input: crate::ota_rollback::RollbackFeedbackInput,
    state: &RemoteAppState,
) -> Result<kuku_proto::CloudFeedbackSubmitResponse, String> {
    #[cfg(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    ))]
    {
        let _ = (input, state);
        Err("当前版本不支持回退反馈".into())
    }

    #[cfg(not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    )))]
    {
        let Some(notice) = crate::ota_rollback::load_auto_rollback_notice(&state.data_dir) else {
            return Err("未找到自动回退记录".into());
        };
        let payload = build_rollback_feedback_request(RollbackFeedbackBuildArgs {
            from_version: &notice.from_version,
            to_version: &notice.to_version,
            track: &notice.track,
            trigger: &notice.trigger,
            reasons: &input.reasons,
            user_note: &input.user_note,
            include_diag_log: input.include_diag_log,
            anonymous: input.anonymous,
            diag_log_excerpt: if input.include_diag_log {
                notice.diag_log_excerpt.clone()
            } else {
                None
            },
            crash_summary: Some(notice.crash_summary.clone()),
        });
        let base_url = official_update_cloud_base_url(state);
        let tok_opt = state
            .account
            .read()
            .ok()
            .and_then(|a| a.access_token.clone());
        let effective_tok = if input.anonymous {
            None
        } else {
            tok_opt.as_deref()
        };
        let resp = CloudClient::new(&base_url)
            .submit_feedback(effective_tok, &payload)
            .await?;
        crate::ota_rollback::dismiss_auto_rollback_notice(&state.data_dir);
        Ok(resp)
    }
}

pub fn official_update_cloud_base_url(state: &RemoteAppState) -> String {
    let raw = active_cloud_base_url(state);
    let clean = raw.trim().trim_end_matches('/').to_ascii_lowercase();
    if matches!(
        clean.as_str(),
        "https://api.kukuvm.com"
            | "https://cloud.kukuvm.com"
            | "https://control-remote.kukuvm.com"
    ) {
        return raw;
    }
    if cfg!(any(test, debug_assertions))
        && (clean.starts_with("http://127.0.0.1") || clean.starts_with("http://localhost"))
    {
        return raw;
    }
    DEFAULT_OFFICIAL_CLOUD_URL.to_owned()
}

pub async fn check_app_update(
    state: &RemoteAppState,
) -> Result<kuku_remote::AppUpdateCheckView, String> {
    Box::pin(check_app_update_inner(state)).await
}

pub fn is_pure_self_hosted_or_community_mode(state: &RemoteAppState) -> bool {
    if crate::ota_updater::is_community_build() {
        return true;
    }
    let signed_in = state.account.read().map(|a| a.signed_in).unwrap_or(false);
    !signed_in
        && !state
            .self_hosted_relays
            .read()
            .map(|g| g.is_empty())
            .unwrap_or(true)
}

async fn check_app_update_inner(
    state: &RemoteAppState,
) -> Result<kuku_remote::AppUpdateCheckView, String> {
    let slot = current_update_platform_slot();
    let native_ver = kuku_proto::native_build_version();
    let effective_ver = kuku_proto::app_display_version();
    if crate::ota_updater::is_community_build() {
        return Ok(kuku_remote::AppUpdateCheckView {
            current_version: effective_ver.clone(),
            latest_version: effective_ver,
            has_update: false,
            product: "kuku-remote".to_owned(),
            platform_slot: slot.to_owned(),
            file_name: String::new(),
            file_size_bytes: 0,
            sha256: String::new(),
            download_url: "https://github.com/kukuvm/kuku-remote/releases/latest".to_owned(),
            published_at: String::new(),
            update_mode: "none".to_owned(),
            is_major_baseline_update: false,
            native_version: native_ver,
            active_ui_version: None,
            authority_pubkey_hex: String::new(),
            ota_ui_bundle: None,
            ota_core_patch: None,
            target_changelog: None,
        });
    }
    let base = official_update_cloud_base_url(state);
    let view = CloudClient::new(&base)
        .check_smart_app_update(
            "kuku-remote",
            slot,
            &native_ver,
            &effective_ver,
            kuku_proto::KUKU_REMOTE_IPC_ABI,
            crate::ota_updater::split_ota_enabled(),
        )
        .await?;
    if let Ok(mut guard) = state.cached_update_check.write() {
        *guard = Some((base, effective_ver, view.clone(), std::time::Instant::now()));
    }
    Ok(view)
}

pub fn open_platform_external_url(ui: &dyn crate::ui_port::UiPort, clean: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let _ = ui;
        let _ = std::process::Command::new("/usr/bin/open")
            .arg(clean)
            .spawn()
            .map_err(|e| format!("无法打开浏览器: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        let _ = ui;
        let _ = std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", clean])
            .spawn()
            .map_err(|e| format!("无法打开浏览器: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        let _ = ui;
        let _ = std::process::Command::new("xdg-open")
            .arg(clean)
            .spawn()
            .map_err(|e| format!("无法打开浏览器: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "android")]
    {
        ui.android_open_external_url(clean)
    }
    #[cfg(target_os = "ios")]
    {
        let _ = ui;
        unsafe extern "C" {
            fn kuku_ios_open_external_url(url_utf8: *const std::ffi::c_char) -> i32;
        }
        let cstr = std::ffi::CString::new(clean).map_err(|e| e.to_string())?;
        if unsafe { kuku_ios_open_external_url(cstr.as_ptr()) } != 0 {
            Ok(())
        } else {
            Err("无法拉起 iOS Safari 浏览器".into())
        }
    }
}

pub fn open_external_url(ui: &dyn crate::ui_port::UiPort, url: String) -> Result<(), String> {
    let clean = url.trim();
    if !clean.starts_with("https://") && !clean.starts_with("http://") {
        return Err("仅支持打开 http/https 链接".into());
    }
    open_platform_external_url(ui, clean)
}

pub async fn download_and_install_app_update(
    state: &RemoteAppState,
) -> Result<String, String> {
    Box::pin(download_and_install_app_update_outer(state)).await
}

pub(crate) fn check_lite_inplace_update_supported(is_lite: bool) -> Result<(), String> {
    if is_lite {
        return Err(
            "KuKu Remote Lite does not support in-place installer replacement; open the release URL in your browser to download the new Lite version."
                .to_owned(),
        );
    }
    Ok(())
}

async fn download_and_install_app_update_outer(
    state: &RemoteAppState,
) -> Result<String, String> {
    check_lite_inplace_update_supported(is_lite_edition())?;
    let ui = state.ui_port();
    let base = official_update_cloud_base_url(state);
    let data_dir = state.data_dir.clone();
    let effective_ver = kuku_proto::app_display_version();
    let cached_fresh = state
        .cached_update_check
        .read()
        .ok()
        .and_then(|g| {
            let (ref c_base, ref c_ver, ref view, ts) = *g.as_ref()?;
            if c_base == &base
                && c_ver == &effective_ver
                && view.has_update
                && ts.elapsed() < std::time::Duration::from_secs(90)
            {
                Some(view.clone())
            } else {
                None
            }
        });
    let fallback_ver = cached_fresh
        .as_ref()
        .map(|v| v.latest_version.clone())
        .unwrap_or_default();

    // Run inside `tokio::spawn` so even an unexpected panic in an HTTP/TLS/IO worker is caught
    // cleanly by `JoinHandle` instead of dropping caller IPC resolvers at 0%.
    let ui_for_task = Arc::clone(&ui);
    let base_for_task = base.clone();
    let join_res = crate::spawn_bg(async move {
        Box::pin(download_and_install_app_update_inner(
            ui_for_task,
            base_for_task,
            data_dir,
            cached_fresh,
        ))
        .await
    })
    .await;

    match join_res {
        Ok((res, next_cache)) => {
            if let Ok(mut guard) = state.cached_update_check.write() {
                *guard = next_cache.map(|v| (base, effective_ver, v, std::time::Instant::now()));
            }
            res
        }
        Err(join_err) => {
            let msg = format!("更新任务异常中断，请重试或前往官网下载新版本 ({join_err})");
            crate::ota_updater::emit_app_update_progress(
                Some(ui.as_ref()),
                "error",
                &fallback_ver,
                0,
                0,
                0,
                &msg,
            );
            Err(msg)
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn is_non_recoverable_ota_security_error(err: &str) -> bool {
    crate::ota_updater::is_non_recoverable_ota_security_error(err)
}

async fn download_and_install_app_update_inner(
    ui: Arc<dyn crate::ui_port::UiPort>,
    base: String,
    data_dir: std::path::PathBuf,
    cached_fresh: Option<kuku_remote::AppUpdateCheckView>,
) -> (Result<String, String>, Option<kuku_remote::AppUpdateCheckView>) {
    let slot = current_update_platform_slot();
    let native_ver = kuku_proto::native_build_version();
    let effective_ver = kuku_proto::app_display_version();
    let (info, updated_cache) = match cached_fresh {
        Some(cached) => {
            let c = cached.clone();
            (cached, Some(c))
        }
        None => match CloudClient::new(&base)
            .check_smart_app_update(
                "kuku-remote",
                slot,
                &native_ver,
                &effective_ver,
                kuku_proto::KUKU_REMOTE_IPC_ABI,
                crate::ota_updater::split_ota_enabled(),
            )
            .await
        {
            Ok(fetched) => {
                let c = fetched.clone();
                (fetched, Some(c))
            }
            Err(e) => return (Err(e), None),
        },
    };

    // 1. Tier 1: Sub-second `UI OTA` hot-update (Desktop + Website Android `full`/`agent`, 0 installer!)
    #[cfg(not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    )))]
    if info.update_mode == "ui_hot"
        && let Some(ref bundle) = info.ota_ui_bundle
    {
        return match crate::ota_updater::download_and_stage_ui_bundle(
            Some(&ui),
            &data_dir,
            &base,
            bundle,
            &info.authority_pubkey_hex,
        )
        .await
        {
            Ok(ver) => (Ok(format!("ui_hot_applied:{ver}")), None),
            Err(e) => (Err(e), updated_cache),
        };
    }

    // 2. Tier 2: Desktop `Core Silent OTA` (~2s atomic self-swap, 0 NSIS/DMG wizard!)
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let info = if info.update_mode == "core_silent"
        && let Some(ref patch) = info.ota_core_patch
    {
        match crate::ota_updater::download_and_apply_desktop_core_patch(
            &ui,
            &data_dir,
            &base,
            patch,
            &info.authority_pubkey_hex,
        )
        .await
        {
            Ok(applied) => return (Ok(applied), None),
            Err(core_err) => {
                // Never bypass cryptographic/signature/downgrade/checksum rejections via Tier 3 fallback.
                if is_non_recoverable_ota_security_error(&core_err) {
                    return (Err(core_err), updated_cache);
                }
                // Gracefully fall back to full installer if local dir is read-only (e.g. Linux /usr/bin .deb)
                if let Ok(full_fallback) = CloudClient::new(&base)
                    .check_latest_release("kuku-remote", slot, &native_ver)
                    .await
                    && full_fallback.has_update
                    && !full_fallback.download_url.trim().is_empty()
                {
                    full_fallback
                } else {
                    return (Err(core_err), updated_cache);
                }
            }
        }
    } else {
        info
    };

    // 3. Tier 3: Full Baseline Installer (`0.1.9.xxxx` major update, Store Android `controller`, or merged `iOS` `.ipa`)
    if info.download_url.trim().is_empty() {
        return (Err("暂无当前平台的更新包下载地址".into()), updated_cache);
    }

    #[cfg(target_os = "ios")]
    {
        let _ = &data_dir;
        let res = open_platform_external_url(ui.as_ref(), info.download_url.trim())
            .map(|()| format!("external_opened:{}", info.download_url.trim()));
        (res, updated_cache)
    }

    #[cfg(all(target_os = "android", not(feature = "role-agent")))]
    {
        let _ = &data_dir;
        let res = open_platform_external_url(ui.as_ref(), info.download_url.trim())
            .map(|()| format!("external_opened:{}", info.download_url.trim()));
        (res, updated_cache)
    }

    #[cfg(not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    )))]
    {
        let safe_name: String = if info.file_name.trim().is_empty() {
            #[cfg(target_os = "android")]
            {
                format!("kuku-remote-update-{}.apk", info.latest_version)
            }
            #[cfg(not(target_os = "android"))]
            {
                format!("kuku-remote-update-{}", info.latest_version)
            }
        } else {
            std::path::Path::new(info.file_name.trim())
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("kuku-remote-update.apk")
                .to_owned()
        };
        let expected_sha = info.sha256.trim();
        let dl_lower = info.download_url.trim().to_ascii_lowercase();
        let is_loopback =
            dl_lower.starts_with("http://127.0.0.1") || dl_lower.starts_with("http://localhost");
        if !is_loopback
            && (expected_sha.len() != 64 || !expected_sha.chars().all(|c| c.is_ascii_hexdigit()))
        {
            let msg = "更新元数据缺少有效的 64 位 SHA-256 校验值，已拒绝下载未校验安装包".to_owned();
            crate::ota_updater::emit_app_update_progress(
                Some(ui.as_ref()),
                "error",
                &info.latest_version,
                0,
                0,
                0,
                &msg,
            );
            return (Err(msg), updated_cache);
        }
        let dest = data_dir.join("updates").join(&safe_name);
        let ver_for_prog = info.latest_version.clone();
        let ui_for_prog = Arc::clone(&ui);
        let saved = match crate::ota_updater::download_verified_ota_artifact_with_progress(
            &info.download_url,
            &info.sha256,
            &dest,
            move |dl, tot, bps| {
                crate::ota_updater::emit_app_update_progress(
                    Some(ui_for_prog.as_ref()),
                    "downloading",
                    &ver_for_prog,
                    dl,
                    tot,
                    bps,
                    "正在高速下载完整更新安装包...",
                );
            },
        )
        .await
        {
            Ok(p) => p,
            Err(e) => {
                crate::ota_updater::emit_app_update_progress(
                    Some(ui.as_ref()),
                    "error",
                    &info.latest_version,
                    0,
                    0,
                    0,
                    &e,
                );
                return (Err(e), updated_cache);
            }
        };
        let saved_len = std::fs::metadata(&saved).map(|m| m.len()).unwrap_or(0);
        crate::ota_updater::emit_app_update_progress(
            Some(ui.as_ref()),
            "applying",
            &info.latest_version,
            saved_len,
            saved_len,
            0,
            "已完成校验，正在启动系统安装程序...",
        );

        #[cfg(target_os = "macos")]
        {
            let _ = &ui;
            let res = std::process::Command::new("/usr/bin/open")
                .arg(&saved)
                .spawn()
                .map(|_| saved.to_string_lossy().into_owned())
                .map_err(|e| format!("无法打开更新镜像: {e}"));
            (res, updated_cache)
        }
        #[cfg(target_os = "windows")]
        {
            let lower_name = saved.to_string_lossy().to_ascii_lowercase();
            // Elevate NSIS `/S` via `runas` when running un-elevated (perMachine installers fail
            // direct `CreateProcess` with ERROR_ELEVATION_REQUIRED=740); `hooks.nsh` relaunches the
            // user-session GUI via `explorer.exe` automatically right after silent installation.
            if lower_name.ends_with(".exe") {
                crate::ota_updater::prepare_pre_installer_handoff(
                    ui.as_ref(),
                    &info.latest_version,
                    4500,
                )
                .await;
                if crate::ota_updater::launch_windows_installer_elevated_or_direct(&saved, "/S") {
                    ui.mark_quitting();
                    kuku_proto::mark_clean_process_exit(&data_dir);
                    crate::desktop_host::release_single_instance_mutex();
                    ui.request_exit(0);
                    return (
                        Ok(format!("installer_silent:{}", saved.to_string_lossy())),
                        None,
                    );
                }
                let msg = "已取消管理员授权或无法启动静默安装程序，请允许 UAC 权限后重试".to_owned();
                crate::ota_updater::emit_app_update_progress(
                    Some(ui.as_ref()),
                    "error",
                    &info.latest_version,
                    0,
                    0,
                    0,
                    &msg,
                );
                return (Err(msg), updated_cache);
            }
            if lower_name.ends_with(".msi") {
                crate::ota_updater::prepare_pre_installer_handoff(
                    ui.as_ref(),
                    &info.latest_version,
                    4500,
                )
                .await;
                let cur_exe_str = std::env::current_exe()
                    .ok()
                    .map(|p| p.to_string_lossy().replace('"', ""))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| {
                        r"%ProgramFiles%\KuKu Remote\kuku-remote-app.exe".to_owned()
                    });
                let msi_quoted = saved.to_string_lossy().replace('"', "");
                let chain = format!(
                    "/C msiexec.exe /i \"{msi_quoted}\" /passive /norestart && \"%WINDIR%\\explorer.exe\" \"{cur_exe_str}\" --ota-relaunch --handoff"
                );
                if crate::ota_updater::launch_windows_installer_elevated_or_direct(
                    std::path::Path::new("cmd.exe"),
                    &chain,
                ) {
                    ui.mark_quitting();
                    kuku_proto::mark_clean_process_exit(&data_dir);
                    crate::desktop_host::release_single_instance_mutex();
                    ui.request_exit(0);
                    return (
                        Ok(format!("installer_silent:{}", saved.to_string_lossy())),
                        None,
                    );
                }
                let msg = "已取消管理员授权或无法启动 MSI 静默安装程序，请允许 UAC 权限后重试".to_owned();
                crate::ota_updater::emit_app_update_progress(
                    Some(ui.as_ref()),
                    "error",
                    &info.latest_version,
                    0,
                    0,
                    0,
                    &msg,
                );
                return (Err(msg), updated_cache);
            }
            let res = std::process::Command::new("cmd")
                .args(["/C", "start", "", &saved.to_string_lossy()])
                .spawn()
                .map(|_| saved.to_string_lossy().into_owned())
                .map_err(|e| format!("无法启动安装向导: {e}"));
            (res, updated_cache)
        }
        #[cfg(target_os = "linux")]
        {
            let _ = &ui;
            #[cfg(unix)]
            if safe_name.to_ascii_lowercase().ends_with(".appimage") {
                use std::os::unix::fs::PermissionsExt;
                if let Ok(meta) = std::fs::metadata(&saved) {
                    let mut perms = meta.permissions();
                    perms.set_mode(0o755);
                    let _ = std::fs::set_permissions(&saved, perms);
                }
            }
            let _ = std::process::Command::new("xdg-open").arg(&saved).spawn();
            (Ok(saved.to_string_lossy().into_owned()), updated_cache)
        }
        #[cfg(all(target_os = "android", feature = "role-agent"))]
        {
            let res = match ui.android_install_apk(&saved.to_string_lossy()) {
                Ok(()) => Ok(saved.to_string_lossy().into_owned()),
                Err(msg) => {
                    if msg.contains("UNKNOWN_SOURCES_REQUIRED") {
                        Err("请先开启「允许来自此来源的应用」权限后再次点击立刻安装".into())
                    } else if open_platform_external_url(ui.as_ref(), info.download_url.trim()).is_ok() {
                        Ok(format!("external_opened:{}", info.download_url.trim()))
                    } else {
                        Err(format!("拉起安卓安装器失败: {msg}"))
                    }
                }
            };
            (res, updated_cache)
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn set_agent_terminal_and_mcp_options(
    allow_remote_terminal: Option<bool>,
    allow_guest_power_control: Option<bool>,
    mcp_allowed: Option<bool>,
    mcp_allow_terminal_exec: Option<bool>,
    mcp_allow_file_read: Option<bool>,
    mcp_allow_file_write: Option<bool>,
    mcp_allow_screen_capture: Option<bool>,
    mcp_allow_gui_input: Option<bool>,
    state: &RemoteAppState,
) -> Result<AgentHostStatusView, String> {
    #[cfg(not(feature = "role-agent"))]
    {
        let _ = (
            allow_remote_terminal,
            allow_guest_power_control,
            mcp_allowed,
            mcp_allow_terminal_exec,
            mcp_allow_file_read,
            mcp_allow_file_write,
            mcp_allow_screen_capture,
            mcp_allow_gui_input,
            state,
        );
        Err("agent host role is not enabled in this edition".into())
    }
    #[cfg(feature = "role-agent")]
    {
        state.agent_backend.set_terminal_and_mcp_options(
            allow_remote_terminal,
            allow_guest_power_control,
            mcp_allowed,
            mcp_allow_terminal_exec,
            mcp_allow_file_read,
            mcp_allow_file_write,
            mcp_allow_screen_capture,
            mcp_allow_gui_input,
        );
        sync_cloud_mesh_registration_inner(state);
        Ok(state.agent_backend.status_view())
    }
}

pub fn update_p2p_port_settings_inner(
    custom_p2p_port: u16,
    external_wan_host: Option<String>,
    external_wan_port: u16,
    enable_local_upnp: bool,
    state: &RemoteAppState,
) -> Result<AgentHostStatusView, String> {
    #[cfg(not(feature = "role-agent"))]
    {
        let _ = (
            custom_p2p_port,
            external_wan_host,
            external_wan_port,
            enable_local_upnp,
            state,
        );
        Err("agent host role is not enabled in this edition".into())
    }
    #[cfg(feature = "role-agent")]
    {
        let port_changed = state.agent_backend.set_p2p_port_settings(
            custom_p2p_port,
            external_wan_host,
            external_wan_port,
            enable_local_upnp,
        )?;
        let st = state.agent_backend.status_view();
        if port_changed && st.listening && !st.shield_paused {
            let _ = state
                .agent_backend
                .start_lan_listener(state.agent_backend.preferred_krp_port());
        }
        if enable_local_upnp {
            kuku_remote::portmap::trigger_portmap_refresh_now();
        }
        sync_cloud_mesh_registration_inner(state);
        Ok(state.agent_backend.status_view())
    }
}

pub fn get_diagnostic_log_snapshot(
    max_lines: Option<usize>,
    warn_only: Option<bool>,
) -> kuku_proto::DiagnosticLogSnapshot {
    kuku_proto::get_diagnostic_log_snapshot(
        max_lines.unwrap_or(250),
        warn_only.unwrap_or(false),
        true,
    )
}

pub fn record_diagnostic_event(level: String, category: String, message: String) {
    kuku_proto::record_diag(kuku_proto::DiagLevel::parse_str(&level), &category, &message);
}

pub fn clear_diagnostic_logs() {
    kuku_proto::clear_diagnostic_logs();
}

pub fn get_ui_preferences(state: &RemoteAppState) -> crate::UiPreferencesView {
    state
        .ui_preferences
        .read()
        .map(|g| g.clone())
        .unwrap_or_else(|_| crate::load_ui_preferences(&state.data_dir))
}

fn sync_ui_patch_to_prefs_v2_ram(
    state: &RemoteAppState,
    patch: &crate::UiPreferencesPatch<'_>,
    saved: &crate::UiPreferencesView,
) {
    if patch.language.is_some()
        && let Some(ref lang) = saved.language
    {
        crate::piv_auth::set_sync_pref_field_in_ram(
            state,
            "language",
            serde_json::json!(lang),
        );
    }
    if patch.theme.is_some()
        && let Some(ref th) = saved.theme
    {
        crate::piv_auth::set_sync_pref_field_in_ram(state, "theme", serde_json::json!(th));
    }
    if patch.prefer_official_relay_only.is_some() {
        crate::piv_auth::set_sync_pref_field_in_ram(
            state,
            "prefer_official_relay_only",
            serde_json::json!(saved.prefer_official_relay_only),
        );
    }
    if patch.keep_connection_on_stage_exit.is_some() {
        crate::piv_auth::set_sync_pref_field_in_ram(
            state,
            "keep_connection_on_stage_exit",
            serde_json::json!(saved.keep_connection_on_stage_exit),
        );
    }
    if patch.mobile_auto_pip_on_background.is_some() {
        crate::piv_auth::set_sync_pref_field_in_ram(
            state,
            "mobile_auto_pip_on_background",
            serde_json::json!(saved.mobile_auto_pip_on_background),
        );
    }
    if patch.preferred_self_hosted_relay_id.is_some() {
        crate::piv_auth::set_sync_pref_field_in_ram(
            state,
            "preferred_self_hosted_relay_id",
            serde_json::json!(saved.preferred_self_hosted_relay_id),
        );
    }
    if patch.preferred_official_relay_id.is_some() {
        crate::piv_auth::set_sync_pref_field_in_ram(
            state,
            "preferred_official_relay_id",
            serde_json::json!(saved.preferred_official_relay_id),
        );
    }
    if patch.relay_sync_enabled.is_some() {
        crate::piv_auth::set_sync_pref_field_in_ram(
            state,
            "relay_sync_enabled",
            serde_json::json!(saved.relay_sync_enabled),
        );
    }
    if patch.relay_sync_include_keys.is_some() {
        crate::piv_auth::set_sync_pref_field_in_ram(
            state,
            "relay_sync_include_keys",
            serde_json::json!(saved.relay_sync_include_keys),
        );
    }
    if patch.boss_key_enabled.is_some() {
        crate::piv_auth::set_sync_pref_field_in_ram(
            state,
            "boss_key_enabled",
            serde_json::json!(saved.boss_key_enabled),
        );
    }
    if patch.boss_key_shortcut.is_some() {
        crate::piv_auth::set_sync_pref_field_in_ram(
            state,
            "boss_key_shortcut",
            serde_json::json!(saved.boss_key_shortcut),
        );
    }
    if patch.boss_key_mute_audio.is_some() {
        crate::piv_auth::set_sync_pref_field_in_ram(
            state,
            "boss_key_mute_audio",
            serde_json::json!(saved.boss_key_mute_audio),
        );
    }
    if patch.boss_key_hide_tray.is_some() {
        crate::piv_auth::set_sync_pref_field_in_ram(
            state,
            "boss_key_hide_tray",
            serde_json::json!(saved.boss_key_hide_tray),
        );
    }
    if patch.connection_route_mode.is_some() {
        crate::piv_auth::set_sync_pref_field_in_ram(
            state,
            "connection_route_mode",
            serde_json::json!(saved.connection_route_mode),
        );
    }
    if patch.relay_transport_mode.is_some() {
        crate::piv_auth::set_sync_pref_field_in_ram(
            state,
            "relay_transport_mode",
            serde_json::json!(saved.relay_transport_mode),
        );
    }
    if patch.relay_disable_dscp.is_some() {
        crate::piv_auth::set_sync_pref_field_in_ram(
            state,
            "relay_disable_dscp",
            serde_json::json!(saved.relay_disable_dscp),
        );
    }
    if patch.direct_encryption_mode.is_some() {
        crate::piv_auth::set_sync_pref_field_in_ram(
            state,
            "direct_encryption_mode",
            serde_json::json!(saved.direct_encryption_mode),
        );
    }
    if patch.allow_wan_p2p_unencrypted.is_some() {
        crate::piv_auth::set_sync_pref_field_in_ram(
            state,
            "allow_wan_p2p_unencrypted",
            serde_json::json!(saved.allow_wan_p2p_unencrypted),
        );
    }
    if patch.host_min_direct_encryption_mode.is_some() {
        crate::piv_auth::set_sync_pref_field_in_ram(
            state,
            "host_min_direct_encryption_mode",
            serde_json::json!(saved.host_min_direct_encryption_mode),
        );
    }
}

pub fn sync_ui_preferences_patch(
    patch: crate::UiPreferencesPatch<'_>,
    state: &RemoteAppState,
) -> crate::UiPreferencesView {
    let saved = if let Ok(mut guard) = state.ui_preferences.write() {
        crate::apply_ui_preferences_patch(&mut guard, &patch);
        guard.clone()
    } else {
        crate::save_ui_preferences_patch(&state.data_dir, &patch)
    };
    sync_ui_patch_to_prefs_v2_ram(state, &patch, &saved);
    if kuku_remote::portable::is_portable_mode() {
        if !kuku_remote::portable::is_read_only_portable() {
            crate::persist_portable_public_ui_prefs(&state.data_dir, &saved);
            let _ = crate::piv_auth::persist_portable_vault_if_writable(state);
        }
    } else {
        let _ = crate::save_ui_preferences_patch(&state.data_dir, &patch);
    }
    state.ui_port().emit_json(
        "kuku-ui-preferences-updated",
        serde_json::to_value(&saved).unwrap_or_default(),
    );
    saved
}

#[allow(clippy::too_many_arguments)]
pub fn sync_ui_preferences(
    language: Option<String>,
    theme: Option<String>,
    prefer_official_relay_only: Option<bool>,
    keep_connection_on_stage_exit: Option<bool>,
    mobile_auto_pip_on_background: Option<bool>,
    preferred_self_hosted_relay_id: Option<String>,
    relay_sync_enabled: Option<bool>,
    relay_sync_include_keys: Option<bool>,
    state: &RemoteAppState,
) -> crate::UiPreferencesView {
    sync_ui_preferences_patch(
        crate::UiPreferencesPatch {
            language: language.as_deref(),
            theme: theme.as_deref(),
            prefer_official_relay_only,
            keep_connection_on_stage_exit,
            mobile_auto_pip_on_background,
            preferred_self_hosted_relay_id: preferred_self_hosted_relay_id.as_deref(),
            relay_sync_enabled,
            relay_sync_include_keys,
            ..Default::default()
        },
        state,
    )
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkProxySettingsView {
    pub mode: kuku_remote::system_proxy::NetworkProxyMode,
    pub custom_url: String,
    pub control_plane_only: bool,
    pub bypass_hosts: String,
    pub detected_system_proxy: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkProxyTestResult {
    pub ok: bool,
    pub latency_ms: u64,
    pub http_status: Option<u16>,
    pub connect_tunnel_ok: Option<bool>,
    pub effective_proxy_display: Option<String>,
    pub error: Option<String>,
}

pub(crate) fn format_detected_proxy_display(
    cfg: &kuku_remote::system_proxy::OsHttpProxyConfig,
) -> Option<String> {
    let raw = cfg.https_proxy.as_deref().or(cfg.http_proxy.as_deref())?;
    let redacted = kuku_remote::system_proxy::redact_proxy_url(raw);
    (!redacted.is_empty()).then_some(redacted)
}

fn sanitize_proxy_error(raw_err: &str, custom_url: &str) -> String {
    let mut out = raw_err.to_owned();
    let trimmed = custom_url.trim();
    if !trimmed.is_empty() {
        let redacted = kuku_remote::system_proxy::redact_proxy_url(trimmed);
        if redacted != trimmed {
            out = out.replace(trimmed, &redacted);
        }
        if let Ok(parsed) = reqwest::Url::parse(trimmed) {
            if let Some(pass) = parsed.password()
                && !pass.is_empty()
            {
                out = out.replace(pass, "***");
            }
            let user = parsed.username();
            if !user.is_empty() {
                let user_prefix = format!("{user}:");
                if out.contains(&user_prefix) {
                    out = out.replace(&user_prefix, "***:");
                }
            }
        }
    }
    out
}

pub fn get_network_proxy_settings(state: &RemoteAppState) -> NetworkProxySettingsView {
    let settings = state
        .network_proxy
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();
    let os_snapshot = kuku_remote::system_proxy::detect_os_http_proxy_snapshot();
    NetworkProxySettingsView {
        mode: settings.mode,
        custom_url: settings.custom_url,
        control_plane_only: settings.control_plane_only,
        bypass_hosts: settings.bypass_hosts,
        detected_system_proxy: format_detected_proxy_display(&os_snapshot),
    }
}

pub fn set_network_proxy_settings(
    mode: kuku_remote::system_proxy::NetworkProxyMode,
    custom_url: String,
    control_plane_only: bool,
    bypass_hosts: String,
    state: &RemoteAppState,
) -> Result<NetworkProxySettingsView, String> {
    let trimmed_custom = custom_url.trim().to_owned();
    let normalized_custom = match mode {
        kuku_remote::system_proxy::NetworkProxyMode::Custom => {
            kuku_remote::system_proxy::validate_custom_proxy_url(&trimmed_custom)?
        }
        kuku_remote::system_proxy::NetworkProxyMode::System
        | kuku_remote::system_proxy::NetworkProxyMode::Direct => {
            if trimmed_custom.is_empty() {
                String::new()
            } else {
                kuku_remote::system_proxy::normalize_http_proxy_url(&trimmed_custom)
                    .unwrap_or(trimmed_custom)
            }
        }
    };
    let settings = kuku_remote::system_proxy::NetworkProxySettings {
        mode,
        custom_url: normalized_custom,
        control_plane_only,
        bypass_hosts: bypass_hosts.trim().to_owned(),
    };

    if let Ok(mut g) = state.network_proxy.write() {
        *g = settings.clone();
    }
    crate::piv_auth::record_network_proxy_updated_now(state);
    if kuku_remote::portable::is_portable_mode() {
        crate::piv_auth::persist_portable_vault_if_writable(state)?;
    } else {
        kuku_remote::vault::save_network_proxy_settings(&state.data_dir, &settings)?;
    }
    kuku_remote::system_proxy::set_user_proxy_override(settings.clone());
    kuku_remote::reset_network_transports();
    if let Ok(g) = state.cloud_handle.lock()
        && let Some(h) = g.as_ref()
    {
        h.reconnect_now();
    }

    let redacted_custom = kuku_remote::system_proxy::redact_proxy_url(&settings.custom_url);
    tracing::info!(
        mode = ?settings.mode,
        custom_proxy = %redacted_custom,
        control_plane_only = settings.control_plane_only,
        bypass_hosts_len = settings.bypass_hosts.len(),
        "updated in-app network proxy settings"
    );

    let os_snapshot = kuku_remote::system_proxy::detect_os_http_proxy_snapshot();
    let view = NetworkProxySettingsView {
        mode: settings.mode,
        custom_url: settings.custom_url,
        control_plane_only: settings.control_plane_only,
        bypass_hosts: settings.bypass_hosts,
        detected_system_proxy: format_detected_proxy_display(&os_snapshot),
    };
    state.ui_port().emit_json(
        "kuku-network-proxy-updated",
        serde_json::to_value(&view).unwrap_or_default(),
    );
    Ok(view)
}

pub async fn test_network_proxy(
    mode: kuku_remote::system_proxy::NetworkProxyMode,
    custom_url: String,
    control_plane_only: bool,
    bypass_hosts: String,
    state: &RemoteAppState,
) -> Result<NetworkProxyTestResult, String> {
    let cloud_base = active_cloud_base_url(state);
    Box::pin(test_network_proxy_inner(
        mode,
        custom_url,
        control_plane_only,
        bypass_hosts,
        cloud_base,
    ))
    .await
}

async fn test_network_proxy_inner(
    mode: kuku_remote::system_proxy::NetworkProxyMode,
    custom_url: String,
    control_plane_only: bool,
    bypass_hosts: String,
    cloud_base: String,
) -> Result<NetworkProxyTestResult, String> {
    let draft = kuku_remote::system_proxy::NetworkProxySettings {
        mode,
        custom_url: custom_url.trim().to_owned(),
        control_plane_only,
        bypass_hosts: bypass_hosts.trim().to_owned(),
    };
    let proxy_cfg = match kuku_remote::system_proxy::build_http_proxy_config_from_settings(&draft) {
        Ok(cfg) => cfg,
        Err(err) => {
            return Ok(NetworkProxyTestResult {
                ok: false,
                latency_ms: 0,
                http_status: None,
                connect_tunnel_ok: None,
                effective_proxy_display: None,
                error: Some(err),
            });
        }
    };

    let effective_proxy_display = format_detected_proxy_display(&proxy_cfg);
    let clean_base = cloud_base.trim().trim_end_matches('/');
    let health_url = format!("{clean_base}/healthz");
    let parsed_health = reqwest::Url::parse(&health_url)
        .map_err(|e| format!("invalid cloud base URL for proxy test: {e}"))?;

    let tls = kuku_remote::rustls_http_client_config()
        .map_err(|e| format!("failed to initialize TLS root certs: {e}"))?;
    let proxy_cfg_for_client = proxy_cfg.clone();
    let mut builder = reqwest::Client::builder()
        .tls_backend_preconfigured(tls)
        .connect_timeout(std::time::Duration::from_secs(6))
        .timeout(std::time::Duration::from_secs(8))
        .tcp_nodelay(true)
        .user_agent(concat!("KuKuRemote/", env!("CARGO_PKG_VERSION")));
    if proxy_cfg.is_empty() {
        builder = builder.no_proxy();
    } else {
        builder = builder.proxy(reqwest::Proxy::custom(move |url| {
            kuku_remote::system_proxy::resolve_http_proxy_for_url_with_config(
                &proxy_cfg_for_client,
                url,
            )
        }));
    }
    let client = builder
        .build()
        .map_err(|e| format!("failed to build proxy test HTTP client: {e}"))?;

    let started = std::time::Instant::now();
    let http_res = client.get(&health_url).send().await;
    let latency_ms = started.elapsed().as_millis() as u64;

    let (http_status, http_ok, mut err_msg) = match http_res {
        Ok(resp) => {
            let code = resp.status().as_u16();
            if resp.status().is_success() {
                (Some(code), true, None)
            } else {
                (Some(code), false, Some(format!("Cloud /healthz returned HTTP {code}")))
            }
        }
        Err(err) => {
            let formatted = kuku_remote::cloud::format_reqwest_error(&err);
            let sanitized = sanitize_proxy_error(&formatted, &draft.custom_url);
            (None, false, Some(sanitized))
        }
    };

    let mut connect_tunnel_ok: Option<bool> = None;
    if !proxy_cfg.is_empty()
        && let Some(cloud_host) = parsed_health.host_str()
    {
        let is_tls = parsed_health.scheme().eq_ignore_ascii_case("https");
        let cloud_port = parsed_health
            .port_or_known_default()
            .unwrap_or(if is_tls { 443 } else { 80 });
        if let Some((proxy_host, proxy_port, proxy_auth)) =
            kuku_remote::system_proxy::resolve_connect_proxy_for_host_with_config(
                &proxy_cfg,
                cloud_host,
                cloud_port,
                is_tls,
            )
        {
            match kuku_remote::ws::connect_via_http_proxy(
                &proxy_host,
                proxy_port,
                proxy_auth.as_deref(),
                cloud_host,
                cloud_port,
                std::time::Duration::from_secs(6),
            )
            .await
            {
                Ok(_) => {
                    connect_tunnel_ok = Some(true);
                }
                Err(ce) => {
                    connect_tunnel_ok = Some(false);
                    if err_msg.is_none() {
                        err_msg = Some(format!(
                            "HTTP CONNECT tunnel failed: {}",
                            sanitize_proxy_error(&ce.to_string(), &draft.custom_url)
                        ));
                    }
                }
            }
        }
    }

    let ok = http_ok && connect_tunnel_ok.unwrap_or(true);
    Ok(NetworkProxyTestResult {
        ok,
        latency_ms,
        http_status,
        connect_tunnel_ok,
        effective_proxy_display,
        error: err_msg,
    })
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct WakeRemoteDeviceResult {
    pub target_device_id: String,
    pub normalized_macs: Vec<String>,
    pub local_packets_sent: usize,
    pub peer_forwarded_count: usize,
    pub dispatched_peer_ids: Vec<String>,
    pub cloud_error: Option<String>,
}

pub async fn wake_remote_device(
    state: &RemoteAppState,
    device_id: String,
    macs: Option<Vec<String>>,
    broadcast_addrs: Option<Vec<String>>,
) -> Result<WakeRemoteDeviceResult, String> {
    let clean_device_id = device_id.trim().to_owned();
    if clean_device_id.is_empty() {
        return Err("target device_id is required".into());
    }

    let mut target_node = live_cloud_mesh_nodes_snapshot(state)
        .and_then(|nodes| nodes.into_iter().find(|n| n.device_id == clean_device_id));
    if target_node.is_none()
        && let Some(nodes) = list_cloud_mesh_nodes(state).await.ok()
    {
        target_node = nodes.into_iter().find(|n| n.device_id == clean_device_id);
    }

    let custom_macs = kuku_proto::cloud::normalize_wol_mac_list(&macs.unwrap_or_default());
    let custom_bcasts =
        kuku_proto::cloud::normalize_wol_broadcast_addrs(&broadcast_addrs.unwrap_or_default());

    let mut merged_raw_macs = custom_macs.clone();
    let mut merged_raw_bcasts = custom_bcasts.clone();
    let mut hint_lan_addrs = Vec::new();
    if let Some(node) = target_node {
        if node.wol_enabled {
            merged_raw_macs.extend(node.wol_macs);
            merged_raw_bcasts.extend(node.wol_broadcast_addrs);
        }
        hint_lan_addrs = node.lan_addrs;
    }

    let mut normalized_macs = kuku_proto::cloud::normalize_wol_mac_list(&merged_raw_macs);
    let merged_bcasts = kuku_proto::cloud::normalize_wol_broadcast_addrs(&merged_raw_bcasts);

    let local_packets_sent = if !normalized_macs.is_empty() {
        let macs_for_local = normalized_macs.clone();
        let bcasts_for_local = merged_bcasts.clone();
        let lan_for_local = hint_lan_addrs.clone();
        tokio::task::spawn_blocking(move || {
            kuku_remote::discovery::send_wol_magic_packets(
                &macs_for_local,
                &bcasts_for_local,
                &lan_for_local,
            )
        })
        .await
        .map(|r| r.packets_sent)
        .unwrap_or(0)
    } else {
        0
    };

    let (acc_url_opt, acc_tok_opt, acc_dev_id) = state
        .account
        .read()
        .map(|a| (a.cloud_url.clone(), a.access_token.clone(), a.device_id.clone()))
        .unwrap_or((None, None, String::new()));
    let cloud_creds = match (
        acc_url_opt.filter(|s| !s.trim().is_empty()),
        acc_tok_opt.filter(|s| !s.trim().is_empty()),
    ) {
        (Some(url), Some(tok)) => {
            let did = if acc_dev_id.trim().is_empty() {
                state.device_id.clone()
            } else {
                acc_dev_id
            };
            Some((url, tok, did))
        }
        _ => kuku_remote::load_cloud_session(&state.data_dir)
            .filter(|s| !s.cloud_base_url.trim().is_empty() && !s.access_token.trim().is_empty())
            .map(|s| (s.cloud_base_url, s.access_token, state.device_id.clone())),
    };

    let mut peer_forwarded_count = 0usize;
    let mut dispatched_peer_ids = Vec::new();
    let mut cloud_error = None;

    if let Some((cloud_url, access_token, controller_did)) = cloud_creds {
        let req = kuku_proto::cloud::WakeOnLanHttpRequest {
            macs: custom_macs,
            broadcast_addrs: custom_bcasts,
            controller_device_id: Some(controller_did),
        };
        match CloudClient::new(&cloud_url)
            .wake_mesh_node(&access_token, &clean_device_id, &req)
            .await
        {
            Ok(resp) => {
                peer_forwarded_count = resp.dispatched_peer_count;
                dispatched_peer_ids = resp.dispatched_peer_ids;
                if !resp.normalized_macs.is_empty() {
                    let mut combined = normalized_macs;
                    combined.extend(resp.normalized_macs);
                    normalized_macs = kuku_proto::cloud::normalize_wol_mac_list(&combined);
                }
            }
            Err(err) => {
                cloud_error = Some(err);
            }
        }
    }

    if local_packets_sent == 0
        && peer_forwarded_count == 0
        && normalized_macs.is_empty()
        && let Some(err) = cloud_error
    {
        return Err(err);
    }

    Ok(WakeRemoteDeviceResult {
        target_device_id: clean_device_id,
        normalized_macs,
        local_packets_sent,
        peer_forwarded_count,
        dispatched_peer_ids,
        cloud_error,
    })
}

pub async fn inspect_local_wol_readiness(
    selected_macs: Option<Vec<String>>,
    state: &RemoteAppState,
) -> Result<kuku_remote::wol::LocalWolReadinessReport, String> {
    #[cfg(not(feature = "role-agent"))]
    {
        let _ = (selected_macs, state);
        Err("agent host role is not enabled in this edition".into())
    }
    #[cfg(feature = "role-agent")]
    {
        let effective_selected = match selected_macs {
            Some(v) => v,
            None => state.agent_backend.status_view().wol_selected_macs,
        };
        tokio::task::spawn_blocking(move || {
            kuku_remote::wol::inspect_local_wol_readiness(&effective_selected)
        })
        .await
        .map_err(|e| format!("failed to inspect local WoL readiness: {e}"))
    }
}

pub async fn apply_local_wol_os_setup(
    adapter_ids: Vec<String>,
    disable_fast_startup: bool,
    state: &RemoteAppState,
) -> Result<kuku_remote::wol::LocalWolOsSetupResult, String> {
    #[cfg(not(feature = "role-agent"))]
    {
        let _ = (adapter_ids, disable_fast_startup, state);
        Err("agent host role is not enabled in this edition".into())
    }
    #[cfg(feature = "role-agent")]
    {
        let _ = state;
        tokio::task::spawn_blocking(move || {
            kuku_remote::wol::apply_local_wol_os_setup(&adapter_ids, disable_fast_startup)
        })
        .await
        .map_err(|e| format!("failed to apply local WoL OS setup: {e}"))
    }
}

pub async fn verify_local_wol_availability(
    selected_macs: Vec<String>,
    broadcast_addrs: Option<Vec<String>>,
    state: &RemoteAppState,
) -> Result<kuku_remote::wol::LocalWolVerifyResult, String> {
    #[cfg(not(feature = "role-agent"))]
    {
        let _ = (selected_macs, broadcast_addrs, state);
        Err("agent host role is not enabled in this edition".into())
    }
    #[cfg(feature = "role-agent")]
    {
        let self_id = state.device_id.clone();
        let online_lan_peer_count = live_cloud_mesh_nodes_snapshot(state)
            .map(|nodes| {
                nodes
                    .into_iter()
                    .filter(|n| {
                        n.online
                            && n.device_id != self_id
                            && !n.lan_addrs.is_empty()
                    })
                    .count()
            })
            .unwrap_or(0);
        let custom_bcasts = broadcast_addrs.unwrap_or_default();
        let res = tokio::task::spawn_blocking(move || {
            kuku_remote::wol::verify_local_wol_availability(
                &selected_macs,
                &custom_bcasts,
                online_lan_peer_count,
            )
        })
        .await
        .map_err(|e| format!("failed to verify local WoL availability: {e}"))?;

        if res.ok {
            state.agent_backend.record_wol_verification(
                res.verified_at_ms,
                res.verified_macs.clone(),
                res.broadcast_addrs.clone(),
                res.readiness.os_ready,
            );
        } else {
            state.agent_backend.record_wol_verification(
                0,
                Vec::new(),
                Vec::new(),
                false,
            );
            sync_cloud_mesh_registration_inner(state);
        }
        Ok(res)
    }
}

pub async fn set_agent_wol_config(
    enabled: bool,
    selected_macs: Vec<String>,
    broadcast_addrs: Vec<String>,
    bios_confirmed: bool,
    state: &RemoteAppState,
) -> Result<AgentHostStatusView, String> {
    #[cfg(not(feature = "role-agent"))]
    {
        let _ = (enabled, selected_macs, broadcast_addrs, bios_confirmed, state);
        Err("agent host role is not enabled in this edition".into())
    }
    #[cfg(feature = "role-agent")]
    {
        state.agent_backend.set_wol_config(
            enabled,
            selected_macs,
            broadcast_addrs,
            bios_confirmed,
        )?;
        sync_cloud_mesh_registration_inner(state);
        Ok(state.agent_backend.status_view())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        check_lite_inplace_update_supported, lite_platform_slot_for_base,
        update_platform_slot_for,
    };

    #[test]
    fn desktop_update_platform_slots_map_full_and_lite_editions() {
        assert_eq!(update_platform_slot_for("windows", "x86_64", false), "win-x64");
        assert_eq!(update_platform_slot_for("windows", "x86_64", true), "win-x64-lite");

        assert_eq!(update_platform_slot_for("macos", "aarch64", false), "darwin-arm64");
        assert_eq!(update_platform_slot_for("macos", "aarch64", true), "darwin-arm64-lite");
        assert_eq!(update_platform_slot_for("macos", "x86_64", false), "darwin-x64");
        assert_eq!(update_platform_slot_for("macos", "x86_64", true), "darwin-x64-lite");

        assert_eq!(update_platform_slot_for("linux", "x86_64", false), "linux-x64");
        assert_eq!(update_platform_slot_for("linux", "x86_64", true), "linux-x64-lite");
        assert_eq!(update_platform_slot_for("linux", "aarch64", false), "linux-arm64");
        assert_eq!(update_platform_slot_for("linux", "aarch64", true), "linux-arm64-lite");

        assert_eq!(lite_platform_slot_for_base("ios"), "ios");
        assert_eq!(lite_platform_slot_for_base("android-full"), "android-full");

        assert!(check_lite_inplace_update_supported(false).is_ok());
        assert!(check_lite_inplace_update_supported(true).is_err());
    }

    #[tokio::test]
    async fn probe_relay_nodes_rtt_handles_dedup_and_unreachable_endpoints() {
        let out = super::probe_relay_nodes_rtt(vec![
            ("dead-1".to_owned(), "ws://127.0.0.1:9".to_owned()),
            ("dead-1".to_owned(), "ws://127.0.0.1:9".to_owned()),
            ("".to_owned(), "ws://127.0.0.1:9".to_owned()),
            ("empty-url".to_owned(), "  ".to_owned()),
        ])
        .await;
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].0, "dead-1");
        assert_eq!(out[0].1, None);
    }

    #[test]
    fn record_connected_host_bookmark_preserves_distinct_hosts_on_dhcp_addr_collision() {
        let dir = std::env::temp_dir().join(format!(
            "kuku-ops-bm-test-{}-{}",
            std::process::id(),
            kuku_remote::now_epoch_ms()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let state = crate::RemoteAppState::with_data_dir_headless_mcp(dir.clone());

        super::record_connected_host_bookmark(
            &state,
            "host-alpha",
            "Alpha PC",
            "192.168.1.50:17580",
            Some("111 222 333"),
            Some("pin-alpha"),
            Some("pk-alpha"),
        );
        // Second distinct host happens to get the same DHCP IP 192.168.1.50:17580 later:
        super::record_connected_host_bookmark(
            &state,
            "host-beta",
            "Beta Mac",
            "192.168.1.50:17580",
            None,
            None,
            None,
        );

        let bms = super::list_bookmarks(&state);
        assert_eq!(bms.len(), 2, "DHCP address collision must NEVER evict another host_id");
        let alpha = bms.iter().find(|b| b.host_id == "host-alpha").unwrap();
        assert_eq!(alpha.peer_code.as_deref(), Some("111222333"));
        assert_eq!(alpha.security_pin.as_deref(), Some("pin-alpha"));
        assert_eq!(alpha.host_identity_pubkey_hex.as_deref(), Some("pk-alpha"));
        assert!(alpha.updated_at_ms >= 2);

        // Reconnecting host-alpha without re-passing PIN/pubkey preserves stored credentials:
        super::record_connected_host_bookmark(
            &state,
            "host-alpha",
            "Alpha PC Renamed",
            "peer:111222333",
            None,
            None,
            None,
        );
        let bms2 = super::list_bookmarks(&state);
        assert_eq!(bms2.len(), 2);
        let alpha2 = bms2.iter().find(|b| b.host_id == "host-alpha").unwrap();
        assert_eq!(alpha2.host_name, "Alpha PC Renamed");
        assert_eq!(alpha2.addr, "peer:111222333");
        assert_eq!(alpha2.peer_code.as_deref(), Some("111222333"));
        assert_eq!(alpha2.security_pin.as_deref(), Some("pin-alpha"));
        assert_eq!(alpha2.host_identity_pubkey_hex.as_deref(), Some("pk-alpha"));

        let beta = bms2.iter().find(|b| b.host_id == "host-beta").unwrap();
        assert_eq!(
            beta.peer_code.as_deref(),
            Some(kuku_proto::derive_peer_code("host-beta").as_str())
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
