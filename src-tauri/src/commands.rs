use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kuku_core::{BUILTIN_PROFILES, InputDomainEvent, KeymapProfile, TouchSlotCommand, builtin_profile};
use kuku_proto::{
    DEFAULT_DISCOVERY_UDP_PORT, DEFAULT_OFFICIAL_CLOUD_URL, EntitlementPolicy, KrpRpcRequest,
    MeshNodeSummary, NavActionCode, OfficialRelayNodeCert, RemoteAppEntry, RemoteAppLaunchUri,
    RemoteFileEntry, RemoteFilesListing, RemoteNodeKind, RemoteTargetSummary, SelfHostedRelayNode,
    TransportPathKind,
};
use kuku_remote::{
    CloudClient, CreatedShortcutArtifact, KrpRemoteClient, OFFICIAL_RELAY_OVERRIDE_ID,
    RemoteShortcutRequest, SELF_HOSTED_FALLBACK_CONSENT_PREFIX, base64_encode,
    build_ios_webclip_html, connect_self_hosted_room_relay_only, create_native_remote_shortcut,
    list_private_node_peers, load_standby_self_hosted,
    probe_direct_p2p_only_with_self_hosted, smart_connect_mesh_node as core_smart_connect,
    smart_connect_mesh_node_with_options as core_smart_connect_with_options,
    smart_connect_self_hosted_peer,
};
#[cfg(test)]
use kuku_remote::{PersistedCloudSession, save_cloud_session};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    AccountSessionView, AgentHostStatusView, BuildFlavorInfo, BuiltinKeymapSummary,
    ConnectedHostView, LocalPackagePreview, RemoteAppState, RemoteInstallOutcome,
    SavedHostBookmark, StageTabDropActionResult, StageTabDropProbeResult, StageWindowSummary,
    StageWindowTabsPayload, active_apk_flavor, close_remote_windows_for_host, current_os_label,
    get_client, spawn_settings_window, spawn_standalone_remote_window,
    spawn_vm_remote_window,
};
#[cfg(not(mobile))]
use crate::{UntrackedWindowHost, untrack_remote_vm_window};

pub use kuku_remote_backend::ops::{
    NetworkProxySettingsView, NetworkProxyTestResult, PrivateCloudStatusView,
    WakeRemoteDeviceResult, activate_logged_in_session, active_cloud_base_url,
    apply_effective_cloud_base_url, compute_local_nic_hash_cached, compute_local_nic_hash_uncached, current_node_kind,
    current_update_platform_slot, disconnect_active_agent_sessions_inner,
    ensure_active_cloud_lease_synced, force_sign_out_state, force_start_loginwindow_hosting,
    get_agent_host_status_inner,
    is_pure_self_hosted_or_community_mode, linux_update_platform_slot_for_arch,
    live_cloud_mesh_nodes_snapshot, macos_update_platform_slot_for_arch,
    official_update_cloud_base_url, persist_account_respecting_trust_mode,
    reconfigure_private_cloud_standby, resolve_preferred_self_hosted_relay,
    resolve_preferred_self_hosted_relay_from_parts, standby_cfg_to_relay_node,
    stop_all_agent_sessions_inner, sync_account_from_cloud_handle,
    sync_cloud_mesh_registration_inner, try_auto_restore_agent_hosting,
};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub use kuku_remote_backend::ops::is_non_recoverable_ota_security_error;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RemoteHostUpdateStatusDto {
    pub host_id: String,
    pub current_version: String,
    #[serde(default)]
    pub latest_version: Option<String>,
    pub update_mode: String,
    pub stage: String,
    #[serde(default)]
    pub percent: u8,
    #[serde(default)]
    pub file_size_bytes: u64,
    #[serde(default)]
    pub changelog: Option<String>,
    #[serde(default)]
    pub detail: String,
}

fn build_connected_host_view(
    client: &KrpRemoteClient,
    addr: String,
    connected: bool,
    transport_kind: TransportPathKind,
    policy: EntitlementPolicy,
) -> ConnectedHostView {
    let direct_network = if transport_kind == TransportPathKind::DirectP2p {
        client.direct_network()
    } else {
        None
    };
    let live_rtt = client.live_rtt_ms();
    let rtt_ms = if live_rtt > 0 {
        live_rtt
    } else {
        client.handshake_rtt_ms
    };
    ConnectedHostView {
        host_id: client.host_id.clone(),
        host_name: client.current_host_name(),
        host_platform: client.host_platform.clone(),
        addr,
        connected,
        transport_kind,
        rtt_ms,
        policy,
        targets: client.cached_targets(),
        host_app_version: client.host_app_version(),
        supports_remote_ota: client.supports_remote_ota(),
        is_lan: direct_network.is_some_and(kuku_remote::DirectNetwork::is_lan),
        direct_network,
        effective_encryption_mode: client.effective_encryption_mode,
    }
}

fn spawn_client_control_event_forwarder(app: &AppHandle, client: &Arc<KrpRemoteClient>) {
    let mut rx = client.subscribe_control_events();
    let hid = client.host_id.clone();
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        use tauri::Manager as _;
        loop {
            match rx.recv().await {
                Ok(kuku_proto::KrpRpcMessage::HostUpdatingHandoff {
                    new_version,
                    estimated_handoff_ms,
                    handoff_token,
                    preferred_endpoints,
                    monitor_id,
                }) => {
                    if let Some(st) = app_handle.try_state::<RemoteAppState>() {
                        let current_cli = st.clients.lock().ok().and_then(|m| m.get(&hid).cloned());
                        st.record_handoff_grace(
                            &hid,
                            handoff_token.clone(),
                            preferred_endpoints.clone(),
                            monitor_id.clone(),
                            current_cli,
                            15_000,
                        );
                    }
                    let _ = app_handle.emit(
                        "remote-host-updating-handoff",
                        serde_json::json!({
                            "host_id": hid,
                            "new_version": new_version,
                            "estimated_handoff_ms": estimated_handoff_ms,
                            "handoff_token": handoff_token,
                            "preferred_endpoints": preferred_endpoints,
                            "monitor_id": monitor_id,
                        }),
                    );
                }
                Ok(kuku_proto::KrpRpcMessage::RemoteSelfUpdateStatus {
                    current_version,
                    latest_version,
                    update_mode,
                    stage,
                    percent,
                    file_size_bytes,
                    changelog,
                    detail,
                }) => {
                    let _ = app_handle.emit(
                        "remote-host-update-status",
                        serde_json::json!({
                            "host_id": hid,
                            "current_version": current_version,
                            "latest_version": latest_version,
                            "update_mode": update_mode,
                            "stage": stage,
                            "percent": percent,
                            "file_size_bytes": file_size_bytes,
                            "changelog": changelog,
                            "detail": detail,
                        }),
                    );
                }
                Ok(kuku_proto::KrpRpcMessage::ClipboardData {
                    target_id,
                    text,
                    files,
                    kind,
                    seq,
                    updated_at_ms,
                    age_ms,
                }) => {
                    let resolved_kind = kind
                        .filter(|k| !k.trim().is_empty())
                        .unwrap_or_else(|| {
                            if !files.is_empty() {
                                "files".to_owned()
                            } else if !text.is_empty() {
                                "text".to_owned()
                            } else {
                                "empty".to_owned()
                            }
                        });
                    let _ = app_handle.emit(
                        "remote-clipboard-updated",
                        serde_json::json!({
                            "host_id": hid,
                            "target_id": target_id,
                            "kind": resolved_kind,
                            "text": text,
                            "files": files,
                            "seq": seq,
                            "updated_at_ms": updated_at_ms,
                            "age_ms": age_ms,
                        }),
                    );
                }
                Ok(kuku_proto::KrpRpcMessage::SessionKicked { .. }) => {
                    if let Some(st) = app_handle.try_state::<RemoteAppState>() {
                        evict_kicked_remote_hosts(&st, &app_handle);
                    }
                    break;
                }
                Ok(kuku_proto::KrpRpcMessage::TargetsSnapshot { targets }) => {
                    let _ = app_handle.emit(
                        "remote-host-targets-updated",
                        serde_json::json!({
                            "host_id": hid,
                            "targets": targets,
                        }),
                    );
                    if let Some(st) = app_handle.try_state::<RemoteAppState>()
                        && let Some(cli) = st
                            .clients
                            .lock()
                            .ok()
                            .and_then(|m| m.get(&hid).cloned())
                            .filter(|c| c.is_connected())
                    {
                        let policy = st
                            .account
                            .read()
                            .map(|a| a.policy.clone())
                            .unwrap_or_else(|_| EntitlementPolicy::pioneer_free());
                        let app_reconcile = app_handle.clone();
                        let hid_reconcile = hid.clone();
                        tauri::async_runtime::spawn(async move {
                            if let Some(st_inner) = app_reconcile.try_state::<RemoteAppState>() {
                                let _ = st_inner
                                    .port_mapping
                                    .reconcile_host_with_trigger(
                                        &hid_reconcile,
                                        Some(cli),
                                        &policy,
                                        Some(&st_inner.ui_port()),
                                        true,
                                    )
                                    .await;
                            }
                        });
                    }
                }
                Ok(_) => {}
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });
}

fn emit_hosts_transport_updated(
    app: &AppHandle,
    client: &KrpRemoteClient,
    promoted_from: Option<TransportPathKind>,
) {
    use tauri::Emitter as _;
    let direct_network = client.direct_network();
    let _ = app.emit(
        "remote-hosts-transport-updated",
        serde_json::json!({
            "host_id": client.host_id,
            "transport_kind": client.transport_kind,
            "is_lan": direct_network.is_some_and(kuku_remote::DirectNetwork::is_lan),
            "direct_network": direct_network,
            "effective_encryption_mode": client.effective_encryption_mode,
            "addr": client.addr,
            "promoted_from": promoted_from,
        }),
    );
}

fn spawn_port_mapping_reconcile_and_disconnect_watch(
    app: &AppHandle,
    client: &Arc<KrpRemoteClient>,
) {
    let app_reconcile = app.clone();
    let cli_reconcile = Arc::clone(client);
    tauri::async_runtime::spawn(async move {
        use tauri::Manager as _;
        if let Some(st) = app_reconcile.try_state::<RemoteAppState>() {
            let policy = st
                .account
                .read()
                .map(|a| a.policy.clone())
                .unwrap_or_else(|_| EntitlementPolicy::pioneer_free());
            let hid = cli_reconcile.host_id.clone();
            let _ = st
                .port_mapping
                .reconcile_host_with_trigger(
                    &hid,
                    Some(cli_reconcile),
                    &policy,
                    Some(&st.ui_port()),
                    true,
                )
                .await;
        }
    });

    let app_watch = app.clone();
    let weak_cli = Arc::downgrade(client);
    let hid = client.host_id.clone();
    let mut dead_rx = client.subscribe_disconnect();
    tauri::async_runtime::spawn(async move {
        use tauri::Manager as _;
        loop {
            if *dead_rx.borrow() {
                break;
            }
            if dead_rx.changed().await.is_err() {
                break;
            }
        }
        if let Some(st) = app_watch.try_state::<RemoteAppState>() {
            let replaced_by_newer_connected = st
                .clients
                .lock()
                .ok()
                .and_then(|m| m.get(&hid).cloned())
                .is_some_and(|cur| {
                    cur.is_connected()
                        && weak_cli
                            .upgrade()
                            .is_none_or(|old| !Arc::ptr_eq(&cur, &old))
                });
            if !replaced_by_newer_connected {
                st.port_mapping.on_host_disconnected(&hid, Some(&st.ui_port()));
            }
        }
    });
}

fn install_connected_client(
    state: &RemoteAppState,
    app: &AppHandle,
    client: &Arc<KrpRemoteClient>,
) {
    state.clear_handoff_grace(&client.host_id);
    if let Ok(mut map) = state.clients.lock()
        && let Some(prev) = map.insert(client.host_id.clone(), Arc::clone(client))
        && !Arc::ptr_eq(&prev, client)
    {
        prev.disconnect();
    }
    spawn_client_control_event_forwarder(app, client);
    spawn_port_mapping_reconcile_and_disconnect_watch(app, client);
    emit_hosts_transport_updated(app, client, None);
}

#[tauri::command]
pub fn get_build_flavor_info(state: State<'_, RemoteAppState>) -> BuildFlavorInfo {
    let flavor = active_apk_flavor();
    let policy = state
        .account
        .read()
        .map(|a| a.policy.clone())
        .unwrap_or_else(|_| EntitlementPolicy::pioneer_free());
    BuildFlavorInfo {
        app_version: kuku_proto::app_display_version(),
        flavor,
        application_id: flavor.application_id().to_owned(),
        supports_controller_ui: flavor.supports_controller_ui(),
        supports_agent_target: flavor.supports_agent_target(),
        os_platform: current_os_label().to_owned(),
        cpu_arch: std::env::consts::ARCH.to_owned(),
        policy,
        is_community_build: crate::ota_updater::is_community_build(),
        supports_trackpad_gestures: true,
    }
}

// Moved account persistence helpers re-exported from `kuku_remote_backend::ops`.

pub(crate) fn poll_feedback_update_from_cloud_handle(
    state: &RemoteAppState,
    last_rev: &mut u64,
) -> Option<serde_json::Value> {
    let ch = state.cloud_handle.lock().ok()?;
    let handle = ch.as_ref()?;
    let (rev, ev_opt) = handle.feedback_event_snapshot();
    if rev > *last_rev {
        *last_rev = rev;
        return ev_opt;
    }
    None
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CloudNodesWatchCursor {
    pub handle_gen: u64,
    pub handle_ptr: usize,
    pub nodes_rev: u64,
}

/// Synchronizes live cloud node directory updates (`DirectorySnapshot` / `Registered`) and
/// live KRP `HostIdentityUpdated` changes into connected `KrpRemoteClient`s, cached
/// `AuthorizedSessionLease`s, and persisted `SavedHostBookmark`s.
/// Returns `(updated_cloud_nodes_opt, any_connected_host_name_changed)`.
pub(crate) fn sync_remote_host_identities_tick(
    state: &RemoteAppState,
    cursor: &mut CloudNodesWatchCursor,
    client_name_revs: &mut std::collections::HashMap<String, u64>,
) -> (Option<Vec<MeshNodeSummary>>, bool) {
    let cur_gen = state
        .cloud_handle_gen
        .load(std::sync::atomic::Ordering::SeqCst);
    let cloud_nodes_update = {
        let ch = state.cloud_handle.lock().ok();
        ch.and_then(|guard| {
            guard.as_ref().and_then(|handle| {
                let cur_ptr = Arc::as_ptr(&handle.nodes) as usize;
                let (cur_rev, nodes) = handle.latest_nodes();
                let handle_changed =
                    cur_gen != cursor.handle_gen || cur_ptr != cursor.handle_ptr;
                if cur_rev == 0 {
                    if handle_changed {
                        cursor.handle_gen = cur_gen;
                        cursor.handle_ptr = cur_ptr;
                        cursor.nodes_rev = 0;
                    }
                    None
                } else if handle_changed || cur_rev != cursor.nodes_rev {
                    cursor.handle_gen = cur_gen;
                    cursor.handle_ptr = cur_ptr;
                    cursor.nodes_rev = cur_rev;
                    Some(nodes)
                } else {
                    None
                }
            })
        })
    };

    let mut hosts_changed = false;
    let mut name_updates: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut node_by_id: std::collections::HashMap<String, MeshNodeSummary> =
        std::collections::HashMap::new();

    if let Some(ref nodes) = cloud_nodes_update {
        for n in nodes {
            let trimmed = n.display_name.trim();
            if !trimmed.is_empty() {
                name_updates.insert(n.device_id.clone(), trimmed.to_owned());
            }
            node_by_id.insert(n.device_id.clone(), n.clone());
        }
    }

    if let Ok(map) = state.clients.lock() {
        let mut live_ids = std::collections::HashSet::with_capacity(map.len());
        for c in map.values() {
            if !c.is_connected() {
                continue;
            }
            live_ids.insert(c.host_id.clone());
            if let Some(next_name) = name_updates.get(&c.host_id)
                && c.update_host_name(next_name)
            {
                hosts_changed = true;
            }
            let cur_rev = c.host_info_revision();
            let prev_rev = client_name_revs.get(&c.host_id).copied().unwrap_or(0);
            if cur_rev != prev_rev {
                client_name_revs.insert(c.host_id.clone(), cur_rev);
                if prev_rev > 0 || cur_rev > 0 {
                    hosts_changed = true;
                    name_updates.insert(c.host_id.clone(), c.current_host_name());
                }
            }
        }
        client_name_revs.retain(|id, _| live_ids.contains(id));
    }

    if !name_updates.is_empty() {
        if let Ok(mut leases) = state.authorized_leases.write() {
            for lease in leases.values_mut() {
                if let Some(next_name) = name_updates.get(&lease.host_id) {
                    lease.host_name = next_name.clone();
                }
                if let Some(fresh_node) = node_by_id.get(&lease.host_id) {
                    lease.mesh_node = Some(fresh_node.clone());
                }
            }
        }
        let bm_dirty = if let Ok(mut bms) = state.bookmarks.write() {
            let mut dirty = false;
            for bm in bms.iter_mut() {
                if let Some(next_name) = name_updates.get(&bm.host_id)
                    && bm.host_name != *next_name
                {
                    bm.host_name = next_name.clone();
                    dirty = true;
                }
            }
            dirty
        } else {
            false
        };
        if bm_dirty {
            let _ = kuku_remote_backend::persist_bookmarks_in_state(state);
        }
    }

    (cloud_nodes_update, hosts_changed)
}

#[tauri::command]
pub fn get_account_session(state: State<'_, RemoteAppState>) -> AccountSessionView {
    kuku_remote_backend::ops::get_account_session(&state)
}

#[tauri::command]
pub async fn sign_in_pioneer_account(
    email: String,
    password: Option<String>,
    display_name: Option<String>,
    mode: Option<String>,
    cloud_url: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<AccountSessionView, String> {
    Box::pin(kuku_remote_backend::ops::sign_in_pioneer_account(
        email,
        password,
        display_name,
        mode,
        cloud_url,
        &state,
    ))
    .await
}

#[tauri::command]
pub async fn sign_out_account(
    state: State<'_, RemoteAppState>,
    _app: AppHandle,
) -> Result<AccountSessionView, String> {
    Box::pin(kuku_remote_backend::ops::sign_out_account(&state)).await
}

#[tauri::command]
pub fn expire_temporary_session(state: State<'_, RemoteAppState>) -> AccountSessionView {
    kuku_remote_backend::ops::expire_temporary_session(&state)
}

#[tauri::command]
pub async fn start_desktop_qr_login(
    cloud_url: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<crate::qr_login::DesktopQrLoginChallengeView, String> {
    Box::pin(kuku_remote_backend::ops::start_desktop_qr_login(cloud_url, &state)).await
}

#[tauri::command]
pub async fn list_control_oauth_providers(
    cloud_url: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<Vec<kuku_proto::PublicOAuthProviderBrief>, String> {
    Box::pin(kuku_remote_backend::ops::list_control_oauth_providers(cloud_url, &state)).await
}

#[tauri::command]
pub async fn start_control_app_sso_login(
    _app: AppHandle,
    provider_hint: Option<String>,
    cloud_url: Option<String>,
    auth_scope: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<crate::app_sso::AppSsoChallengeView, String> {
    Box::pin(kuku_remote_backend::ops::start_control_app_sso_login(
        provider_hint,
        cloud_url,
        auth_scope,
        &state,
    ))
    .await
}

#[tauri::command]
pub async fn poll_control_app_sso_login(
    _app: AppHandle,
    ticket_id: String,
    state: State<'_, RemoteAppState>,
) -> Result<crate::app_sso::AppSsoChallengeView, String> {
    Box::pin(kuku_remote_backend::ops::poll_control_app_sso_login(ticket_id, &state)).await
}

#[tauri::command]
pub fn cancel_control_app_sso_login() {
    kuku_remote_backend::ops::cancel_control_app_sso_login();
}

#[tauri::command]
pub async fn poll_desktop_qr_login(
    qr_id: String,
    state: State<'_, RemoteAppState>,
) -> Result<crate::qr_login::DesktopQrLoginChallengeView, String> {
    Box::pin(kuku_remote_backend::ops::poll_desktop_qr_login(qr_id, &state)).await
}

#[tauri::command]
pub async fn scan_qr_login_uri(
    qr_uri: String,
    state: State<'_, RemoteAppState>,
) -> Result<crate::qr_login::ScannedQrLoginInfo, String> {
    crate::qr_login::scan_qr_login_from_mobile(&qr_uri, &state).await
}

#[tauri::command]
pub async fn confirm_qr_login_uri(
    qr_uri: String,
    trust_mode: String,
    idle_timeout_mins: Option<u32>,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    Box::pin(async move {
        crate::qr_login::confirm_qr_login_from_mobile(
            &qr_uri,
            &trust_mode,
            idle_timeout_mins.unwrap_or(30),
            &state,
        )
        .await
    })
    .await
}

fn purge_device_from_local_caches(state: &RemoteAppState, target_device_id: &str) {
    if let Ok(guard) = state.cloud_handle.lock()
        && let Some(ref handle) = *guard
    {
        handle.remove_cached_node(target_device_id);
    }
    if !kuku_remote::portable::is_portable_mode() && !kuku_remote::portable::is_read_only_portable() {
        let cache_path = state.data_dir.join("mesh_peers_cache.json");
        if let Ok(raw) = std::fs::read(&cache_path)
            && let Ok(mut cached) = serde_json::from_slice::<Vec<MeshNodeSummary>>(&raw)
        {
            let before = cached.len();
            cached.retain(|n| n.device_id != target_device_id);
            if cached.len() != before
                && let Ok(bytes) = serde_json::to_vec(&cached)
            {
                let _ = std::fs::write(&cache_path, bytes);
            }
        }
    }
}

#[tauri::command]
pub async fn remote_sign_out_desktop_device(
    target_device_id: String,
    lan_addrs: Option<Vec<String>>,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    if target_device_id.trim() == state.device_id {
        return Err("本机请直接使用账号卡片中的退出按钮".into());
    }
    let caller_os = current_os_label();

    ensure_active_cloud_lease_synced(&state);
    let (acc_url, acc_tok, acc_uid) = state
        .account
        .read()
        .map(|a| {
            (
                a.cloud_url.clone().filter(|s| !s.trim().is_empty()),
                a.access_token.clone().filter(|s| !s.trim().is_empty()),
                a.lease.as_ref().map(|l| l.user_id.clone()),
            )
        })
        .unwrap_or((None, None, None));

    let connected_client = state
        .clients
        .lock()
        .ok()
        .and_then(|map| map.get(&target_device_id).cloned())
        .filter(|c| c.is_connected());

    if let (Some(url), Some(tok)) = (acc_url, acc_tok) {
        let cli = CloudClient::new(&url);
        let mut cloud_res = cli
            .sign_out_remote_device(&tok, caller_os, &target_device_id)
            .await;
        if let Err(ref err_msg) = cloud_res
            && err_msg.contains("desktop_signout_forbidden")
            && !matches!(caller_os, "android" | "ios")
        {
            cloud_res = cli
                .sign_out_remote_device(&tok, "android", &target_device_id)
                .await;
        }
        cloud_res?;

        purge_device_from_local_caches(&state, &target_device_id);
        #[cfg(feature = "role-agent")]
        state.agent_backend.revoke_peer_controller(
            &target_device_id,
            None,
            "signed_out_remotely",
            kuku_remote::now_epoch_ms(),
        );
        if let Some(ref krp_cli) = connected_client {
            if matches!(caller_os, "android" | "ios") {
                let _ = krp_cli.sign_out_host_account().await;
            }
            krp_cli.disconnect();
        } else if matches!(caller_os, "android" | "ios")
            && let Some(addrs) = lan_addrs
        {
            for addr in addrs {
                if addr.trim().is_empty() || addr.ends_with(":0") {
                    continue;
                }
                if let Ok(Ok(krp_cli)) = tokio::time::timeout(
                    std::time::Duration::from_millis(1200),
                    KrpRemoteClient::connect_with_account(
                        &addr,
                        "KuKu-Mobile-Admin",
                        caller_os,
                        None,
                        Some(tok.clone()),
                        acc_uid.clone(),
                    ),
                )
                .await
                {
                    let ok = krp_cli.sign_out_host_account().await.is_ok();
                    krp_cli.disconnect();
                    if ok {
                        break;
                    }
                }
            }
        }
        if let Ok(mut map) = state.clients.lock()
            && let Some(removed) = map.remove(&target_device_id)
        {
            removed.disconnect();
        }
        state
            .port_mapping
            .on_host_disconnected(&target_device_id, None);
        return Ok(());
    }

    // Pure-LAN fallback when not signed into KuKu Cloud.
    let mut succeeded = false;
    let mut last_err = String::new();
    if let Some(cli) = connected_client {
        match cli.sign_out_host_account().await {
            Ok(()) => {
                cli.disconnect();
                if let Ok(mut map) = state.clients.lock() {
                    map.remove(&target_device_id);
                }
                state
                    .port_mapping
                    .on_host_disconnected(&target_device_id, None);
                succeeded = true;
            }
            Err(e) => last_err = e,
        }
    }
    if !succeeded
        && let Some(addrs) = lan_addrs
    {
        for addr in addrs {
            if addr.trim().is_empty() || addr.ends_with(":0") {
                continue;
            }
            if let Ok(Ok(cli)) = tokio::time::timeout(
                std::time::Duration::from_millis(1200),
                KrpRemoteClient::connect_with_account(
                    &addr,
                    "KuKu-Mobile-Admin",
                    caller_os,
                    None,
                    None,
                    acc_uid.clone(),
                ),
            )
            .await
            {
                if cli.sign_out_host_account().await.is_ok() {
                    cli.disconnect();
                    succeeded = true;
                    break;
                }
                cli.disconnect();
            }
        }
    }
    if !succeeded {
        return Err(if last_err.is_empty() {
            "无法触达目标电脑执行退出账号（请确保目标电脑在线或处于同一局域网）".into()
        } else {
            last_err
        });
    }
    Ok(())
}

#[tauri::command]
pub async fn list_cloud_mesh_nodes(
    state: State<'_, RemoteAppState>,
) -> Result<Vec<MeshNodeSummary>, String> {
    Box::pin(kuku_remote_backend::ops::list_cloud_mesh_nodes(&state)).await
}

#[tauri::command]
pub async fn create_device_enroll_token(
    preset_name: Option<String>,
    allow_mcp: Option<bool>,
    state: State<'_, RemoteAppState>,
) -> Result<kuku_proto::CloudDeviceEnrollCreateResponse, String> {
    Box::pin(create_device_enroll_token_inner(
        preset_name,
        allow_mcp.unwrap_or(false),
        state,
    ))
    .await
}

async fn create_device_enroll_token_inner(
    preset_name: Option<String>,
    allow_mcp: bool,
    state: State<'_, RemoteAppState>,
) -> Result<kuku_proto::CloudDeviceEnrollCreateResponse, String> {
    let (url_opt, token_opt) = state
        .account
        .read()
        .map(|a| (a.cloud_url.clone(), a.access_token.clone()))
        .unwrap_or((None, None));
    let (Some(url), Some(tok)) = (url_opt, token_opt) else {
        return Err("请先登录 KuKu 云端账号后再生成一键接入命令".into());
    };
    let req = kuku_proto::CloudDeviceEnrollCreateRequest {
        preset_name: preset_name.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
        ttl_secs: Some(1800),
        allow_mcp,
    };
    CloudClient::new(&url)
        .create_device_enroll_token(&tok, &req)
        .await
}

#[tauri::command]
pub async fn refresh_cloud_policy(
    state: State<'_, RemoteAppState>,
) -> Result<AccountSessionView, String> {
    Box::pin(kuku_remote_backend::ops::refresh_cloud_policy(&state)).await
}

#[tauri::command]
pub async fn refresh_cloud_session(
    state: State<'_, RemoteAppState>,
) -> Result<AccountSessionView, String> {
    Box::pin(kuku_remote_backend::ops::refresh_cloud_session(&state)).await
}
#[tauri::command]
pub async fn update_account_profile(
    display_name: Option<String>,
    avatar: Option<String>,
    client_prefs_json: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<AccountSessionView, String> {
    Box::pin(update_account_profile_inner(
        display_name,
        avatar,
        client_prefs_json,
        state,
    ))
    .await
}

async fn update_account_profile_inner(
    display_name: Option<String>,
    avatar: Option<String>,
    client_prefs_json: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<AccountSessionView, String> {
    let (url_opt, token_opt) = state
        .account
        .read()
        .map(|a| (a.cloud_url.clone(), a.access_token.clone()))
        .unwrap_or((None, None));
    if let (Some(url), Some(tok)) = (url_opt, token_opt) {
        let req = kuku_proto::CloudUpdateProfileRequest {
            display_name: display_name.clone(),
            avatar: avatar.clone(),
            client_prefs_json: client_prefs_json.clone(),
        };
        let profile = CloudClient::new(&url).update_profile(&tok, &req).await?;
        let mut updated = state.account.read().map(|g| g.clone()).unwrap_or_default();
        updated.display_name = Some(profile.display_name);
        updated.avatar = Some(profile.avatar).filter(|s| !s.is_empty());
        if let Some(cp) = profile.client_prefs_json.or(client_prefs_json) {
            updated.client_prefs_json = if cp.trim().is_empty() { None } else { Some(cp) };
        }
        if let Ok(mut g) = state.account.write() {
            *g = updated.clone();
        }
        persist_account_respecting_trust_mode(&state.data_dir, &updated);
        return Ok(updated);
    }
    let mut updated = state.account.read().map(|g| g.clone()).unwrap_or_default();
    if let Some(name) = display_name.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()) {
        updated.display_name = Some(name);
    }
    if let Some(av) = avatar {
        let clean = av.trim().to_owned();
        updated.avatar = if clean.is_empty() { None } else { Some(clean) };
    }
    if let Some(cp) = client_prefs_json {
        let clean = cp.trim().to_owned();
        updated.client_prefs_json = if clean.is_empty() { None } else { Some(clean) };
    }
    if let Ok(mut g) = state.account.write() {
        *g = updated.clone();
    }
    persist_account_respecting_trust_mode(&state.data_dir, &updated);
    Ok(updated)
}

#[tauri::command]
pub async fn change_cloud_password(
    current_password: String,
    new_password: String,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    if new_password.chars().count() < 6 {
        return Err("new password must be at least 6 characters".into());
    }
    let (url_opt, token_opt) = state
        .account
        .read()
        .map(|a| (a.cloud_url.clone(), a.access_token.clone()))
        .unwrap_or((None, None));
    let (Some(url), Some(tok)) = (url_opt, token_opt) else {
        return Err("not signed in to KuKu Cloud".into());
    };
    CloudClient::new(&url)
        .change_password(&tok, &current_password, &new_password)
        .await
}

#[tauri::command]
pub async fn request_cloud_password_reset(
    email: String,
    locale: Option<String>,
    cloud_url: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<u32, String> {
    let base_url = cloud_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| {
            state
                .account
                .read()
                .ok()
                .and_then(|a| a.cloud_url.clone())
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or_else(|| kuku_proto::DEFAULT_OFFICIAL_CLOUD_URL.to_owned());
    let res = CloudClient::new(&base_url)
        .request_password_reset(&email, locale.as_deref().unwrap_or("zh-CN"))
        .await?;
    Ok(res.cooldown_secs)
}

#[tauri::command]
pub async fn confirm_cloud_password_reset(
    email: String,
    code: String,
    new_password: String,
    cloud_url: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    if new_password.trim().chars().count() < 6 {
        return Err("new password must be at least 6 characters".into());
    }
    let base_url = cloud_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| {
            state
                .account
                .read()
                .ok()
                .and_then(|a| a.cloud_url.clone())
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or_else(|| kuku_proto::DEFAULT_OFFICIAL_CLOUD_URL.to_owned());
    CloudClient::new(&base_url)
        .confirm_password_reset(&email, &code, &new_password)
        .await
}

#[tauri::command]
pub async fn fetch_app_changelogs(
    state: State<'_, RemoteAppState>,
) -> Result<Vec<kuku_proto::PublicChangelogEntry>, String> {
    let base_url = state
        .account
        .read()
        .ok()
        .and_then(|a| a.cloud_url.clone())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| kuku_proto::DEFAULT_OFFICIAL_CLOUD_URL.to_owned());
    CloudClient::new(&base_url)
        .fetch_public_changelogs("kuku-remote")
        .await
}

#[tauri::command]
pub async fn submit_app_feedback(
    payload: kuku_proto::CloudFeedbackSubmitRequest,
    state: State<'_, RemoteAppState>,
) -> Result<kuku_proto::CloudFeedbackSubmitResponse, String> {
    let (base_url, tok_opt) = state
        .account
        .read()
        .ok()
        .map(|a| {
            let u = a
                .cloud_url
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| kuku_proto::DEFAULT_OFFICIAL_CLOUD_URL.to_owned());
            (u, a.access_token.clone())
        })
        .unwrap_or_else(|| (kuku_proto::DEFAULT_OFFICIAL_CLOUD_URL.to_owned(), None));
    let effective_tok = if payload.bind_account == Some(false) {
        None
    } else {
        tok_opt.as_deref()
    };
    CloudClient::new(&base_url)
        .submit_feedback(effective_tok, &payload)
        .await
}

#[tauri::command]
pub async fn lookup_app_feedback_tickets(
    tickets: Vec<kuku_proto::CloudFeedbackLookupTicket>,
    state: State<'_, RemoteAppState>,
) -> Result<Vec<kuku_proto::CloudFeedbackStatusItem>, String> {
    let (base_url, tok_opt) = state
        .account
        .read()
        .ok()
        .map(|a| {
            let u = a
                .cloud_url
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| kuku_proto::DEFAULT_OFFICIAL_CLOUD_URL.to_owned());
            (u, a.access_token.clone())
        })
        .unwrap_or_else(|| (kuku_proto::DEFAULT_OFFICIAL_CLOUD_URL.to_owned(), None));
    CloudClient::new(&base_url)
        .lookup_feedback_tickets(tok_opt.as_deref(), tickets, None)
        .await
}

#[tauri::command]
pub async fn followup_app_feedback(
    feedback_id: String,
    payload: kuku_proto::CloudFeedbackFollowUpRequest,
    state: State<'_, RemoteAppState>,
) -> Result<kuku_proto::CloudFeedbackFollowUpResponse, String> {
    let (base_url, tok_opt) = state
        .account
        .read()
        .ok()
        .map(|a| {
            let u = a
                .cloud_url
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| kuku_proto::DEFAULT_OFFICIAL_CLOUD_URL.to_owned());
            (u, a.access_token.clone())
        })
        .unwrap_or_else(|| (kuku_proto::DEFAULT_OFFICIAL_CLOUD_URL.to_owned(), None));
    CloudClient::new(&base_url)
        .submit_feedback_followup(tok_opt.as_deref(), &feedback_id, &payload)
        .await
}

#[tauri::command]
pub async fn delete_cloud_account(
    password: String,
    state: State<'_, RemoteAppState>,
) -> Result<AccountSessionView, String> {
    let (url_opt, token_opt) = state
        .account
        .read()
        .map(|a| (a.cloud_url.clone(), a.access_token.clone()))
        .unwrap_or((None, None));
    let (Some(url), Some(tok)) = (url_opt, token_opt) else {
        return Err("not signed in to KuKu Cloud".into());
    };
    CloudClient::new(&url).delete_account(&tok, &password).await?;
    Ok(force_sign_out_state(&state, "account_deleted"))
}

#[tauri::command]
pub async fn connect_cloud_relay_node(
    target_device_id: String,
    security_pin: Option<String>,
    preferred_official_node_id: Option<String>,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<ConnectedHostView, String> {
    let diag_target = target_device_id.trim().to_owned();
    kuku_proto::record_diag(
        kuku_proto::DiagLevel::Info,
        "net.connect",
        &format!(
            "connect_cloud_relay_node start target={diag_target} pref_node={preferred_official_node_id:?}"
        ),
    );
    let res = Box::pin(connect_cloud_relay_node_inner(
        target_device_id,
        security_pin,
        preferred_official_node_id,
        state,
        app,
    ))
    .await;
    if let Err(ref err) = res {
        kuku_proto::record_diag(
            kuku_proto::DiagLevel::Warn,
            "net.connect",
            &format!("connect_cloud_relay_node failed target={diag_target}: {err}"),
        );
    }
    res
}

async fn connect_cloud_relay_node_inner(
    target_device_id: String,
    security_pin: Option<String>,
    preferred_official_node_id: Option<String>,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<ConnectedHostView, String> {
    if target_device_id.trim() == state.device_id {
        return Err("不能远程连接本机自身（已自动拦截自连死循环）".into());
    }
    ensure_active_cloud_lease_synced(&state);
    let (url_opt, token_opt, uid_opt) = state
        .account
        .read()
        .map(|a| {
            (
                a.cloud_url.clone(),
                a.access_token.clone(),
                a.lease.as_ref().map(|l| l.user_id.clone()),
            )
        })
        .unwrap_or((None, None, None));
    let (Some(url), Some(tok)) = (url_opt, token_opt) else {
        return Err("sign in to KuKu Cloud first to open a Relay session".into());
    };

    let local_client_name = crate::resolve_local_device_name(&state.data_dir);
    let ticket = CloudClient::new(&url)
        .open_relay_session_with_controller(
            &tok,
            Some(&state.device_id),
            Some(&local_client_name),
            Some(current_os_label()),
            &target_device_id,
            preferred_official_node_id.as_deref(),
        )
        .await?;

    let mut clean_pin = security_pin
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let connect_res = KrpRemoteClient::connect_via_relay_with_account(
        &ticket.controller_ws_url(),
        TransportPathKind::OfficialRelay,
        &local_client_name,
        current_os_label(),
        clean_pin.clone(),
        Some(tok),
        uid_opt,
    )
    .await;
    let client = match connect_res {
        Ok(c) => c,
        Err(err) => {
            if let Some(ref mut p) = clean_pin {
                kuku_remote::zeroize_string(p);
            }
            return Err(err);
        }
    };

    let view = build_connected_host_view(
        &client,
        format!("relay://{}", target_device_id),
        client.is_connected(),
        client.transport_kind,
        ticket.policy,
    );
    state.record_authorized_session_lease(&client, None, None, None, clean_pin.as_deref());
    if let Some(ref mut p) = clean_pin {
        kuku_remote::zeroize_string(p);
    }
    state.clear_silent_upgrade_backoff(&client.host_id);
    install_connected_client(&state, &app, &client);
    Ok(view)
}

#[tauri::command]
pub async fn list_official_relay_nodes(
    state: State<'_, RemoteAppState>,
) -> Result<Vec<OfficialRelayNodeCert>, String> {
    Box::pin(kuku_remote_backend::ops::list_official_relay_nodes(&state)).await
}

#[tauri::command]
pub fn list_self_hosted_relays(state: State<'_, RemoteAppState>) -> Vec<SelfHostedRelayNode> {
    kuku_remote_backend::ops::list_self_hosted_relays(&state)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn add_self_hosted_relay(
    name: String,
    ws_url: String,
    access_token: Option<String>,
    server_pubkey_hex: Option<String>,
    connection_mode: Option<String>,
    link_mode: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<Vec<SelfHostedRelayNode>, String> {
    kuku_remote_backend::ops::add_self_hosted_relay(
        name,
        ws_url,
        access_token,
        server_pubkey_hex,
        connection_mode,
        link_mode,
        &state,
    )
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub fn update_self_hosted_relay(
    id: String,
    name: Option<String>,
    ws_url: Option<String>,
    access_token: Option<String>,
    clear_access_token: Option<bool>,
    server_pubkey_hex: Option<String>,
    connection_mode: Option<String>,
    link_mode: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<Vec<SelfHostedRelayNode>, String> {
    kuku_remote_backend::ops::update_self_hosted_relay(
        id,
        name,
        ws_url,
        access_token,
        clear_access_token,
        server_pubkey_hex,
        connection_mode,
        link_mode,
        &state,
    )
}

#[tauri::command]
pub fn update_self_hosted_relay_link_mode(
    id: String,
    link_mode: String,
    state: State<'_, RemoteAppState>,
) -> Result<Vec<SelfHostedRelayNode>, String> {
    kuku_remote_backend::ops::update_self_hosted_relay_link_mode(id, link_mode, &state)
}

#[tauri::command]
pub fn export_self_hosted_relay_code(
    ids: Option<Vec<String>>,
    passphrase: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<String, String> {
    kuku_remote_backend::ops::export_self_hosted_relay_code(ids, passphrase, &state)
}

#[tauri::command]
pub fn import_self_hosted_relay_code(
    code: String,
    passphrase: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<Vec<SelfHostedRelayNode>, String> {
    kuku_remote_backend::ops::import_self_hosted_relay_code(code, passphrase, &state)
}

#[tauri::command]
pub fn get_relay_sync_passphrase(state: State<'_, RemoteAppState>) -> Option<String> {
    kuku_remote_backend::ops::get_relay_sync_passphrase(&state)
}

#[tauri::command]
pub fn set_relay_sync_passphrase(
    passphrase: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    kuku_remote_backend::ops::set_relay_sync_passphrase(passphrase, &state)
}

#[tauri::command]
pub fn replace_self_hosted_relays(
    nodes: Vec<SelfHostedRelayNode>,
    state: State<'_, RemoteAppState>,
) -> Result<Vec<SelfHostedRelayNode>, String> {
    kuku_remote_backend::ops::replace_self_hosted_relays(nodes, &state)
}

#[tauri::command]
pub fn remove_self_hosted_relay(
    id: String,
    state: State<'_, RemoteAppState>,
) -> Result<Vec<SelfHostedRelayNode>, String> {
    kuku_remote_backend::ops::remove_self_hosted_relay(id, &state)
}
#[tauri::command]
pub async fn connect_self_hosted_room_node(
    ws_url: String,
    room_id: String,
    access_token: Option<String>,
    security_pin: Option<String>,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<ConnectedHostView, String> {
    let diag_ws = ws_url.trim().split('?').next().unwrap_or("").to_owned();
    let diag_room = room_id.trim().to_owned();
    kuku_proto::record_diag(
        kuku_proto::DiagLevel::Info,
        "net.connect",
        &format!("connect_self_hosted_room_node start relay={diag_ws} room={diag_room}"),
    );
    let res = Box::pin(connect_self_hosted_room_node_inner(
        ws_url,
        room_id,
        access_token,
        security_pin,
        state,
        app,
    ))
    .await;
    if let Err(ref err) = res {
        kuku_proto::record_diag(
            kuku_proto::DiagLevel::Warn,
            "net.connect",
            &format!(
                "connect_self_hosted_room_node failed relay={diag_ws} room={diag_room}: {err}"
            ),
        );
    }
    res
}

async fn connect_self_hosted_room_node_inner(
    ws_url: String,
    room_id: String,
    access_token: Option<String>,
    security_pin: Option<String>,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<ConnectedHostView, String> {
    ensure_active_cloud_lease_synced(&state);
    let local_client_name = crate::resolve_local_device_name(&state.data_dir);
    let mut clean_pin = security_pin
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let connect_res = smart_connect_self_hosted_peer(
        &ws_url,
        &room_id,
        access_token.as_deref(),
        None,
        &state.device_id,
        &local_client_name,
        current_os_label(),
        clean_pin.clone(),
    )
    .await;
    let (client, transport_kind) = match connect_res {
        Ok(pair) => pair,
        Err(err) => {
            if let Some(ref mut p) = clean_pin {
                kuku_remote::zeroize_string(p);
            }
            return Err(err);
        }
    };
    if client.host_id == state.device_id {
        client.disconnect();
        if let Some(ref mut p) = clean_pin {
            kuku_remote::zeroize_string(p);
        }
        return Err("不能远程连接本机自身（已自动拦截自连死循环）".into());
    }

    let view = build_connected_host_view(
        &client,
        client.addr.clone(),
        client.is_connected(),
        transport_kind,
        client.cached_policy(),
    );
    state.record_authorized_session_lease(
        &client,
        None,
        None,
        Some(room_id),
        clean_pin.as_deref(),
    );
    if let Some(ref mut p) = clean_pin {
        kuku_remote::zeroize_string(p);
    }
    state.clear_silent_upgrade_backoff(&client.host_id);
    install_connected_client(&state, &app, &client);
    Ok(view)
}

#[tauri::command]
pub fn get_private_cloud_config(state: State<'_, RemoteAppState>) -> PrivateCloudStatusView {
    kuku_remote_backend::ops::get_private_cloud_config(&state)
}

#[tauri::command]
pub async fn set_private_cloud_config(
    node_addr: String,
    access_key: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<PrivateCloudStatusView, String> {
    Box::pin(kuku_remote_backend::ops::set_private_cloud_config(
        node_addr,
        access_key,
        &state,
    ))
    .await
}

#[tauri::command]
pub fn clear_private_cloud_config(state: State<'_, RemoteAppState>) -> PrivateCloudStatusView {
    kuku_remote_backend::ops::clear_private_cloud_config(&state)
}

#[tauri::command]
pub async fn list_private_cloud_peers(
    state: State<'_, RemoteAppState>,
) -> Result<Vec<MeshNodeSummary>, String> {
    Box::pin(kuku_remote_backend::ops::list_private_cloud_peers(&state)).await
}

fn collect_known_lan_unicast_hints(state: &RemoteAppState) -> Vec<String> {
    let mut hints: Vec<String> = Vec::new();
    let mut push_hint = |raw: &str| {
        let trimmed = raw.trim();
        if !trimmed.is_empty() && !hints.iter().any(|h| h == trimmed) {
            hints.push(trimmed.to_owned());
        }
    };
    if let Ok(bms) = state.bookmarks.read() {
        for b in bms.iter() {
            push_hint(&b.addr);
        }
    }
    if let Ok(clients) = state.clients.lock() {
        for c in clients.values() {
            push_hint(&c.addr);
        }
    }
    if let Ok(leases) = state.authorized_leases.read() {
        for l in leases.values() {
            if let Some(ref addr) = l.direct_addr {
                push_hint(addr);
            }
            if let Some(ref node) = l.mesh_node {
                for addr in &node.lan_addrs {
                    push_hint(addr);
                }
            }
        }
    }
    if let Ok(ch) = state.cloud_handle.lock()
        && let Some(ref handle) = *ch
    {
        let (_, nodes) = handle.latest_nodes();
        for node in &nodes {
            for addr in &node.lan_addrs {
                push_hint(addr);
            }
        }
    }
    let sh_cfg_opt = state
        .standby_sh_config
        .read()
        .ok()
        .and_then(|g| g.clone());
    if let Some(cfg) = sh_cfg_opt
        && let Some(peers) =
            kuku_remote::cached_private_node_peers(&cfg.ws_url, cfg.access_token.as_deref())
    {
        for peer in &peers {
            for addr in &peer.lan_addrs {
                push_hint(addr);
            }
        }
    }
    hints
}

fn format_bookmark_addr_for_connection(
    transport_kind: TransportPathKind,
    client_addr: &str,
    effective_code: &str,
) -> String {
    let trimmed = client_addr.trim();
    if transport_kind == TransportPathKind::DirectP2p
        && !trimmed.is_empty()
        && !trimmed.starts_with("ws")
        && !trimmed.starts_with("peer:")
    {
        trimmed.to_owned()
    } else if !effective_code.is_empty() {
        format!("peer:{effective_code}")
    } else {
        trimmed.to_owned()
    }
}

#[tauri::command]
pub async fn connect_private_cloud_peer_id(
    peer_id: String,
    security_pin: Option<String>,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<ConnectedHostView, String> {
    let diag_peer = peer_id.trim().to_owned();
    kuku_proto::record_diag(
        kuku_proto::DiagLevel::Info,
        "net.connect",
        &format!("connect_private_cloud_peer_id start peer={diag_peer}"),
    );
    let res = Box::pin(connect_private_cloud_peer_id_inner(
        peer_id,
        security_pin,
        state,
        app,
    ))
    .await;
    if let Err(ref err) = res {
        kuku_proto::record_diag(
            kuku_proto::DiagLevel::Warn,
            "net.connect",
            &format!("connect_private_cloud_peer_id failed peer={diag_peer}: {err}"),
        );
    }
    res
}

async fn connect_private_cloud_peer_id_inner(
    peer_id: String,
    security_pin: Option<String>,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<ConnectedHostView, String> {
    let raw_trimmed = peer_id.trim();
    let clean_code = kuku_proto::normalize_peer_code(raw_trimmed);
    if clean_code.is_empty() && raw_trimmed.is_empty() {
        return Err("请输入远端设备识别码".into());
    }
    if clean_code == kuku_proto::derive_peer_code(&state.device_id)
        || raw_trimmed == state.device_id
    {
        return Err("不能远程连接本机自身（已自动拦截自连死循环）".into());
    }
    ensure_active_cloud_lease_synced(&state);

    let mut pin_opt = security_pin
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let lock_key = if clean_code.is_empty() {
        raw_trimmed
    } else {
        clean_code.as_str()
    };
    let conn_lock = state.connect_lock_for(&format!("peer:{lock_key}"));
    let _conn_guard = conn_lock.lock().await;

    // 0. 0ms instant reuse if this host is already connected in `state.clients`.
    if pin_opt.is_none()
        && let Ok(map) = state.clients.lock()
        && let Some(c) = map.values().find(|c| {
            c.is_connected()
                && ((!clean_code.is_empty()
                    && kuku_proto::derive_peer_code(&c.host_id) == clean_code)
                    || c.host_id == raw_trimmed
                    || c.host_id == clean_code)
        })
    {
        return Ok(build_connected_host_view(
            c,
            c.addr.clone(),
            true,
            c.transport_kind,
            c.cached_policy(),
        ));
    }

    let local_client_name = crate::resolve_local_device_name(&state.data_dir);
    let sh_cfg_opt = state
        .standby_sh_config
        .read()
        .ok()
        .and_then(|g| g.clone())
        .or_else(|| load_standby_self_hosted(&state.data_dir));

    // 1. Official Cloud Password / Security-Code Connect (`密码连接` — works out-of-the-box without Self-Hosted!).
    let (cloud_url_opt, cloud_tok_opt, self_uid_opt) = state
        .account
        .read()
        .map(|a| {
            (
                a.cloud_url.clone(),
                a.access_token.clone(),
                a.lease.as_ref().map(|l| l.user_id.clone()),
            )
        })
        .unwrap_or((None, None, None));

    if let (Some(c_url), Some(c_tok)) = (
        cloud_url_opt.filter(|s| !s.trim().is_empty()),
        cloud_tok_opt.filter(|s| !s.trim().is_empty()),
    ) {
        let cloud_client = CloudClient::new(&c_url);
        let lookup_key = if clean_code.is_empty() {
            raw_trimmed
        } else {
            clean_code.as_str()
        };
        if let Ok(mut matched) = cloud_client.resolve_mesh_peer(&c_tok, lookup_key).await {
            if matched.lan_addrs.is_empty() {
                // Probe local LAN beacons in case the partner device is on the same Wi-Fi/LAN!
                let mut hints = collect_known_lan_unicast_hints(&state);
                for a in &matched.lan_addrs {
                    if !hints.contains(a) {
                        hints.push(a.clone());
                    }
                }
                let lan_peers = kuku_remote::discovery::scan_lan_peers_with_hints(
                    DEFAULT_DISCOVERY_UDP_PORT,
                    260,
                    &hints,
                )
                .await;
                for p in lan_peers {
                    if p.beacon.host_id == matched.device_id {
                        matched.lan_addrs.push(p.addr);
                    }
                }
            }
            let chosen_sh = resolve_preferred_self_hosted_relay(&state, None);
            let (client, transport_kind) = core_smart_connect(
                Some(&cloud_client),
                Some(&c_tok),
                self_uid_opt.as_deref(),
                &state.device_id,
                &local_client_name,
                current_os_label(),
                &matched,
                pin_opt.clone(),
                chosen_sh.as_ref(),
                None,
            )
            .await?;
            if client.host_id == state.device_id {
                client.disconnect();
                if let Some(ref mut p) = pin_opt {
                    kuku_remote::zeroize_string(p);
                }
                return Err("不能远程连接本机自身（已自动拦截自连死循环）".into());
            }
            let view = build_connected_host_view(
                &client,
                client.addr.clone(),
                client.is_connected(),
                transport_kind,
                client.cached_policy(),
            );
            let effective_code = if clean_code.is_empty() {
                kuku_proto::derive_peer_code(&client.host_id)
            } else {
                clean_code.clone()
            };
            let bm_addr = format_bookmark_addr_for_connection(
                transport_kind,
                &client.addr,
                &effective_code,
            );
            let bm_pin = (!client.trusted_device_enrolled)
                .then_some(pin_opt.as_deref())
                .flatten();
            kuku_remote_backend::ops::record_connected_host_bookmark(
                &state,
                &client.host_id,
                &view.host_name,
                &bm_addr,
                Some(&effective_code),
                bm_pin,
                client.host_identity_pubkey_hex.as_deref(),
            );
            state.record_authorized_session_lease(
                &client,
                None,
                Some(matched),
                (!effective_code.is_empty()).then_some(effective_code),
                pin_opt.as_deref(),
            );
            if let Some(ref mut p) = pin_opt {
                kuku_remote::zeroize_string(p);
            }
            state.clear_silent_upgrade_backoff(&client.host_id);
            install_connected_client(&state, &app, &client);
            return Ok(view);
        } else if sh_cfg_opt.is_none() {
            // Try pure LAN discovery by 9-digit peer code before reporting not found!
            let hints = collect_known_lan_unicast_hints(&state);
            let lan_peers = kuku_remote::discovery::scan_lan_peers_with_hints(
                DEFAULT_DISCOVERY_UDP_PORT,
                500,
                &hints,
            )
            .await;
            if let Some(p) = lan_peers.into_iter().find(|p| {
                (!clean_code.is_empty()
                    && kuku_proto::derive_peer_code(&p.beacon.host_id) == clean_code)
                    || p.beacon.host_id == raw_trimmed
            }) {
                let client = KrpRemoteClient::connect_with_account(
                    &p.addr,
                    &local_client_name,
                    current_os_label(),
                    pin_opt.clone(),
                    Some(c_tok),
                    self_uid_opt,
                )
                .await?;
                let view = build_connected_host_view(
                    &client,
                    client.addr.clone(),
                    client.is_connected(),
                    TransportPathKind::DirectP2p,
                    client.cached_policy(),
                );
                let effective_code = if clean_code.is_empty() {
                    kuku_proto::derive_peer_code(&client.host_id)
                } else {
                    clean_code.clone()
                };
                let bm_pin = (!client.trusted_device_enrolled)
                    .then_some(pin_opt.as_deref())
                    .flatten();
                kuku_remote_backend::ops::record_connected_host_bookmark(
                    &state,
                    &client.host_id,
                    &view.host_name,
                    &p.addr,
                    Some(&effective_code),
                    bm_pin,
                    client.host_identity_pubkey_hex.as_deref(),
                );
                state.record_authorized_session_lease(
                    &client,
                    Some(p.addr),
                    None,
                    (!effective_code.is_empty()).then_some(effective_code),
                    pin_opt.as_deref(),
                );
                if let Some(ref mut p_str) = pin_opt {
                    kuku_remote::zeroize_string(p_str);
                }
                state.clear_silent_upgrade_backoff(&client.host_id);
                install_connected_client(&state, &app, &client);
                return Ok(view);
            }
            if let Some(ref mut p_str) = pin_opt {
                kuku_remote::zeroize_string(p_str);
            }
            return Err(
                "未找到该识别码对应的在线设备（请确认对方已开启允许本机被控，且识别码输入无误）".into(),
            );
        }
    }

    // 2. Self-Hosted Private Cloud (if configured), or pure offline LAN Peer-ID discovery!
    let Some(cfg) = sh_cfg_opt else {
        let hints = collect_known_lan_unicast_hints(&state);
        let lan_peers = kuku_remote::discovery::scan_lan_peers_with_hints(
            DEFAULT_DISCOVERY_UDP_PORT,
            600,
            &hints,
        )
        .await;
        if let Some(p) = lan_peers.into_iter().find(|p| {
            (!clean_code.is_empty()
                && kuku_proto::derive_peer_code(&p.beacon.host_id) == clean_code)
                || p.beacon.host_id == raw_trimmed
        }) {
            let client = KrpRemoteClient::connect_with_account(
                &p.addr,
                &local_client_name,
                current_os_label(),
                pin_opt.clone(),
                None,
                None,
            )
            .await?;
            let view = build_connected_host_view(
                &client,
                client.addr.clone(),
                client.is_connected(),
                TransportPathKind::DirectP2p,
                client.cached_policy(),
            );
            let effective_code = if clean_code.is_empty() {
                kuku_proto::derive_peer_code(&client.host_id)
            } else {
                clean_code.clone()
            };
            let bm_pin = (!client.trusted_device_enrolled)
                .then_some(pin_opt.as_deref())
                .flatten();
            kuku_remote_backend::ops::record_connected_host_bookmark(
                &state,
                &client.host_id,
                &view.host_name,
                &p.addr,
                Some(&effective_code),
                bm_pin,
                client.host_identity_pubkey_hex.as_deref(),
            );
            state.record_authorized_session_lease(
                &client,
                Some(p.addr),
                None,
                (!effective_code.is_empty()).then_some(effective_code),
                pin_opt.as_deref(),
            );
            if let Some(ref mut p_str) = pin_opt {
                kuku_remote::zeroize_string(p_str);
            }
            state.clear_silent_upgrade_backoff(&client.host_id);
            install_connected_client(&state, &app, &client);
            return Ok(view);
        }
        if let Some(ref mut p_str) = pin_opt {
            kuku_remote::zeroize_string(p_str);
        }
        return Err("请先登录酷酷账号（走官方节点），或在局域网内输入 IP:Port / 配置自建节点".into());
    };

    // 2. Unified zero-login Self-Hosted Smart Connect:
    //    - Resolves target peer LAN/IPv6/UPnP/STUN WAN candidates in 0ms (warm cache) or 1 RTT (`/v1/self-hosted/punch`),
    //    - Executes full Direct-P2P + Built-in STUN + `/v1/self-hosted/punch` NAT Hole-Punching +
    //      `SelfHostedRelay` tie-break race so P2P connects directly without relay preempting at 25ms!
    let connect_res = smart_connect_self_hosted_peer(
        &cfg.ws_url,
        &clean_code,
        cfg.access_token.as_deref(),
        None,
        &state.device_id,
        &local_client_name,
        current_os_label(),
        pin_opt.clone(),
    )
    .await;
    let (client, transport_kind) = match connect_res {
        Ok(pair) => pair,
        Err(err) => {
            if let Some(ref mut p_str) = pin_opt {
                kuku_remote::zeroize_string(p_str);
            }
            return Err(err);
        }
    };

    if client.host_id == state.device_id {
        client.disconnect();
        if let Some(ref mut p_str) = pin_opt {
            kuku_remote::zeroize_string(p_str);
        }
        return Err("不能远程连接本机自身（已自动拦截自连死循环）".into());
    }

    let matched_peer =
        kuku_remote::cached_private_node_peers(&cfg.ws_url, cfg.access_token.as_deref()).and_then(
            |peers| peers.into_iter().find(|n| n.device_id == client.host_id),
        );
    let view = build_connected_host_view(
        &client,
        client.addr.clone(),
        client.is_connected(),
        transport_kind,
        client.cached_policy(),
    );
    let effective_code = if clean_code.is_empty() {
        kuku_proto::derive_peer_code(&client.host_id)
    } else {
        clean_code.clone()
    };
    let bm_addr = format_bookmark_addr_for_connection(
        transport_kind,
        &client.addr,
        &effective_code,
    );
    let bm_pin = (!client.trusted_device_enrolled)
        .then_some(pin_opt.as_deref())
        .flatten();
    kuku_remote_backend::ops::record_connected_host_bookmark(
        &state,
        &client.host_id,
        &view.host_name,
        &bm_addr,
        Some(&effective_code),
        bm_pin,
        client.host_identity_pubkey_hex.as_deref(),
    );
    state.record_authorized_session_lease(
        &client,
        (transport_kind == TransportPathKind::DirectP2p).then(|| client.addr.clone()),
        matched_peer,
        (!effective_code.is_empty()).then_some(effective_code),
        pin_opt.as_deref(),
    );
    if let Some(ref mut p_str) = pin_opt {
        kuku_remote::zeroize_string(p_str);
    }
    state.clear_silent_upgrade_backoff(&client.host_id);
    install_connected_client(&state, &app, &client);
    Ok(view)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn smart_connect_mesh_node(
    node: MeshNodeSummary,
    security_pin: Option<String>,
    self_hosted_relay_id: Option<String>,
    preferred_official_node_id: Option<String>,
    force_reconnect: Option<bool>,
    auto_reconnect: Option<bool>,
    allow_official_relay_fallback: Option<bool>,
    route_mode_override: Option<String>,
    relay_transport_override: Option<String>,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<ConnectedHostView, String> {
    // Heap-box on entry so Android's 1 MiB JVM WebView IPC thread (`Ipc.kt` -> `tokio::spawn`)
    // never constructs or copies a large connection state machine on stack (`SIGSEGV` guard).
    Box::pin(smart_connect_mesh_node_inner(
        node,
        security_pin,
        self_hosted_relay_id,
        preferred_official_node_id,
        force_reconnect,
        auto_reconnect,
        allow_official_relay_fallback,
        route_mode_override,
        relay_transport_override,
        state,
        app,
    ))
    .await
}

#[allow(clippy::too_many_arguments)]
async fn smart_connect_mesh_node_inner(
    node: MeshNodeSummary,
    security_pin: Option<String>,
    self_hosted_relay_id: Option<String>,
    preferred_official_node_id: Option<String>,
    force_reconnect: Option<bool>,
    auto_reconnect: Option<bool>,
    allow_official_relay_fallback: Option<bool>,
    route_mode_override: Option<String>,
    relay_transport_override: Option<String>,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<ConnectedHostView, String> {
    if node.device_id.trim() == state.device_id {
        return Err("self_connection_forbidden: 不能远程连接本机自身（已自动拦截自连死循环）".into());
    }
    let is_auto = auto_reconnect.unwrap_or(false);
    if is_auto {
        if let Some(reason) = state.active_kicked_host_reason(&node.device_id) {
            return Err(format!("kicked_by_host_user: {reason}"));
        }
    } else {
        state.clear_recently_kicked_host(&node.device_id);
    }
    let prev_client_ptr: Option<usize> = state
        .clients
        .lock()
        .ok()
        .and_then(|m| m.get(&node.device_id).map(|c| Arc::as_ptr(c) as usize));
    let conn_lock = state.connect_lock_for(&node.device_id);
    let _conn_guard = conn_lock.lock().await;
    if is_auto
        && let Some(reason) = state.active_kicked_host_reason(&node.device_id)
    {
        return Err(format!("kicked_by_host_user: {reason}"));
    }
    if let Ok(map) = state.clients.lock()
        && let Some(existing) = map.get(&node.device_id)
        && existing.is_connected()
    {
        let replaced_while_waiting = Some(Arc::as_ptr(existing) as usize) != prev_client_ptr;
        if !force_reconnect.unwrap_or(false) || replaced_while_waiting {
            return Ok(build_connected_host_view(
                existing,
                existing.addr.clone(),
                true,
                existing.transport_kind,
                existing.cached_policy(),
            ));
        }
    }
    if force_reconnect.unwrap_or(false)
        && let Ok(mut map) = state.clients.lock()
        && let Some(stale) = map.remove(&node.device_id)
    {
        stale.disconnect();
    }
    ensure_active_cloud_lease_synced(&state);
    let (url_opt, token_opt, self_uid_opt) = state
        .account
        .read()
        .map(|a| {
            (
                a.cloud_url.clone(),
                a.access_token.clone(),
                a.lease.as_ref().map(|l| l.user_id.clone()),
            )
        })
        .unwrap_or((None, None, None));
    let cloud_client = url_opt.as_deref().map(CloudClient::new);
    let chosen_sh = resolve_preferred_self_hosted_relay(&state, self_hosted_relay_id.as_deref());
    let effective_uid = self_uid_opt.or_else(|| {
        chosen_sh
            .as_ref()
            .filter(|_| cloud_client.is_none())
            .map(|sh| kuku_proto::private_node_scope_id(sh.access_token.as_deref()))
    });

    let local_client_name = crate::resolve_local_device_name(&state.data_dir);
    let mut clean_pin = security_pin
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let route_ov = route_mode_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("inherit"))
        .map(kuku_remote::p2p_config::ConnectionRouteMode::parse);
    let relay_transport_ov = relay_transport_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("inherit"))
        .map(kuku_remote::p2p_config::RelayTransportMode::parse);
    let connect_res = kuku_remote::with_auto_reconnect_connect(
        is_auto,
        core_smart_connect_with_options(
            cloud_client.as_ref(),
            token_opt.as_deref(),
            effective_uid.as_deref(),
            &state.device_id,
            &local_client_name,
            current_os_label(),
            &node,
            clean_pin.clone(),
            chosen_sh.as_ref(),
            preferred_official_node_id.as_deref(),
            allow_official_relay_fallback.unwrap_or(false),
            route_ov,
            relay_transport_ov,
        ),
    )
    .await;
    let (client, transport_kind) = match connect_res {
        Ok(pair) => pair,
        Err(err) => {
            if let Some(ref mut p) = clean_pin {
                kuku_remote::zeroize_string(p);
            }
            return Err(err);
        }
    };
    if is_auto
        && let Some(reason) = state.active_kicked_host_reason(&client.host_id)
    {
        client.disconnect();
        if let Some(ref mut p) = clean_pin {
            kuku_remote::zeroize_string(p);
        }
        return Err(format!("kicked_by_host_user: {reason}"));
    }

    let view = build_connected_host_view(
        &client,
        client.addr.clone(),
        client.is_connected(),
        transport_kind,
        client.cached_policy(),
    );
    state.record_authorized_session_lease(&client, None, Some(node), None, clean_pin.as_deref());
    if let Some(ref mut p) = clean_pin {
        kuku_remote::zeroize_string(p);
    }
    state.clear_silent_upgrade_backoff(&client.host_id);
    install_connected_client(&state, &app, &client);
    Ok(view)
}

#[tauri::command]
pub async fn reset_remote_network_stack(
    evict_host_id: Option<String>,
    only_if_nic_changed: Option<bool>,
    state: State<'_, RemoteAppState>,
) -> Result<bool, String> {
    Box::pin(reset_remote_network_stack_inner(
        evict_host_id,
        only_if_nic_changed,
        state,
    ))
    .await
}

async fn reset_remote_network_stack_inner(
    evict_host_id: Option<String>,
    only_if_nic_changed: Option<bool>,
    state: State<'_, RemoteAppState>,
) -> Result<bool, String> {
    let cur_hash = compute_local_nic_hash_uncached();
    let prev_hash = state
        .last_net_reset_nic_hash
        .swap(cur_hash, std::sync::atomic::Ordering::SeqCst);
    if only_if_nic_changed.unwrap_or(false) && prev_hash != 0 && cur_hash == prev_hash {
        // Ignore non-interface Chromium `navigator.connection` downlink/RTT updates so live
        // streams are never evicted or forced into reconnect loops!
        return Ok(false);
    }
    if let Ok(mut backoff) = state.silent_upgrade_backoff.lock() {
        backoff.clear();
    }
    if let Ok(mut map) = state.clients.lock() {
        if let Some(hid) = evict_host_id.as_deref().map(str::trim).filter(|s| !s.is_empty())
            && let Some(prev) = map.remove(hid) {
                prev.disconnect();
            }
        map.retain(|_, c| {
            if c.is_connected() {
                let _ = c.rebind_udp_fast_path();
                true
            } else {
                c.disconnect();
                false
            }
        });
    }
    kuku_remote::reset_network_transports();
    if let Ok(g) = state.cloud_handle.lock()
        && let Some(h) = g.as_ref() {
            h.reconnect_now();
        }
    Ok(true)
}

#[tauri::command]
pub fn list_saved_bookmarks(state: State<'_, RemoteAppState>) -> Vec<SavedHostBookmark> {
    state
        .bookmarks
        .read()
        .map(|g| g.clone())
        .unwrap_or_default()
}

#[tauri::command]
pub async fn scan_lan_hosts(
    timeout_ms: Option<u64>,
    state: State<'_, RemoteAppState>,
) -> Result<Vec<kuku_remote::DiscoveredPeer>, String> {
    Box::pin(scan_lan_hosts_inner(timeout_ms, state)).await
}

async fn scan_lan_hosts_inner(
    timeout_ms: Option<u64>,
    state: State<'_, RemoteAppState>,
) -> Result<Vec<kuku_remote::DiscoveredPeer>, String> {
    let hints = collect_known_lan_unicast_hints(&state);
    let peers = kuku_remote::discovery::scan_lan_peers_with_hints(
        DEFAULT_DISCOVERY_UDP_PORT,
        timeout_ms.unwrap_or(600),
        &hints,
    )
    .await;
    // Return all discovered LAN KRP hosts (excluding self) so devices on the same LAN using
    // Manual Approval or a different account are always visible and connectable.
    Ok(peers
        .into_iter()
        .filter(|p| p.beacon.host_id != state.device_id)
        .collect())
}

fn format_host_port(raw_addr: &str, default_port: u16) -> String {
    let trimmed = raw_addr.trim();
    if trimmed.parse::<std::net::SocketAddr>().is_ok() {
        return trimmed.to_owned();
    }
    if trimmed.starts_with('[') {
        return if trimmed.ends_with(']') {
            format!("{trimmed}:{default_port}")
        } else {
            trimmed.to_owned()
        };
    }
    if trimmed.parse::<std::net::Ipv6Addr>().is_ok() {
        return format!("[{trimmed}]:{default_port}");
    }
    if trimmed.contains(':') {
        trimmed.to_owned()
    } else {
        format!("{trimmed}:{default_port}")
    }
}

fn extract_non_ip_hostname_and_port(clean_addr: &str) -> Option<(String, u16)> {
    let trimmed = clean_addr.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('[')
        || trimmed.parse::<std::net::SocketAddr>().is_ok()
    {
        return None;
    }
    let (raw_host, port) = match trimmed.rsplit_once(':') {
        Some((h, p)) => (
            h.trim(),
            p.trim()
                .parse::<u16>()
                .unwrap_or(kuku_proto::DEFAULT_KRP_PORT),
        ),
        None => (trimmed, kuku_proto::DEFAULT_KRP_PORT),
    };
    let host_no_dot = raw_host.trim_end_matches('.');
    if host_no_dot.is_empty()
        || host_no_dot.eq_ignore_ascii_case("localhost")
        || host_no_dot.parse::<std::net::IpAddr>().is_ok()
    {
        return None;
    }
    Some((host_no_dot.to_owned(), port))
}

fn strip_local_mdns_suffix(host: &str) -> &str {
    let trimmed = host.trim().trim_end_matches('.');
    if trimmed.len() > 6 && trimmed[trimmed.len() - 6..].eq_ignore_ascii_case(".local") {
        &trimmed[..trimmed.len() - 6]
    } else {
        trimmed
    }
}

fn lan_peer_matches_hostname(peer: &kuku_remote::DiscoveredPeer, bare_hostname: &str) -> bool {
    let needle = strip_local_mdns_suffix(bare_hostname);
    if needle.is_empty() {
        return false;
    }
    if peer.beacon.host_id.trim().eq_ignore_ascii_case(needle) {
        return true;
    }
    let raw_name = peer.beacon.host_name.trim();
    if raw_name.eq_ignore_ascii_case(needle) {
        return true;
    }
    let base_name = raw_name
        .split(" (")
        .next()
        .unwrap_or(raw_name)
        .trim();
    if strip_local_mdns_suffix(base_name).eq_ignore_ascii_case(needle) {
        return true;
    }
    let slug_of = |s: &str| -> String {
        s.chars()
            .map(|c| if c.is_whitespace() { '-' } else { c })
            .collect()
    };
    let peer_slug = slug_of(strip_local_mdns_suffix(base_name));
    let needle_slug = slug_of(needle);
    !peer_slug.is_empty() && peer_slug.eq_ignore_ascii_case(&needle_slug)
}

fn should_skip_hostname_fallback_on_error(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    err.contains("HOST_KEY_CHANGED")
        || lower.contains("kicked_by_host_user")
        || lower.contains("self_connection_forbidden")
        || lower.contains("agent_shield_paused")
        || lower.contains("lan_only_mode")
        || err.contains("安全码")
        || err.contains("密码")
        || err.contains("拒绝了")
        || err.contains("已取消")
        || err.contains("锁定")
}

#[tauri::command]
pub async fn connect_remote_host(
    addr: String,
    security_pin: Option<String>,
    remember: bool,
    auto_reconnect: Option<bool>,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<ConnectedHostView, String> {
    let diag_addr = addr.trim().to_owned();
    kuku_proto::record_diag(
        kuku_proto::DiagLevel::Info,
        "net.connect",
        &format!(
            "connect_remote_host start addr={diag_addr} remember={remember} auto={auto_reconnect:?}"
        ),
    );
    let res = Box::pin(connect_remote_host_inner(
        addr,
        security_pin,
        remember,
        auto_reconnect,
        state,
        app,
    ))
    .await;
    if let Err(ref err) = res {
        kuku_proto::record_diag(
            kuku_proto::DiagLevel::Warn,
            "net.connect",
            &format!("connect_remote_host failed addr={diag_addr}: {err}"),
        );
    }
    res
}

fn resolve_known_host_id_for_addr(state: &RemoteAppState, clean_addr: &str) -> Option<String> {
    let bare_addr = clean_addr.strip_prefix("udp://").unwrap_or(clean_addr);
    let udp_addr = format!("udp://{bare_addr}");
    let matches_addr = |candidate: &str| -> bool {
        let trimmed = candidate.trim();
        trimmed == clean_addr || trimmed == bare_addr || trimmed == udp_addr
    };
    if let Some(hid) = state.bookmarks.read().ok().and_then(|bms| {
        bms.iter()
            .find(|b| matches_addr(&b.addr) && !b.host_id.trim().is_empty())
            .map(|b| b.host_id.trim().to_owned())
    }) {
        return Some(hid);
    }
    if let Some(hid) = state.clients.lock().ok().and_then(|map| {
        map.values()
            .find(|c| c.is_connected() && matches_addr(&c.addr) && !c.host_id.trim().is_empty())
            .or_else(|| {
                map.values()
                    .find(|c| matches_addr(&c.addr) && !c.host_id.trim().is_empty())
            })
            .map(|c| c.host_id.trim().to_owned())
    }) {
        return Some(hid);
    }
    state
        .lookup_authorized_session_lease(clean_addr)
        .or_else(|| {
            if bare_addr != clean_addr {
                state.lookup_authorized_session_lease(bare_addr)
            } else {
                state.lookup_authorized_session_lease(&udp_addr)
            }
        })
        .map(|l| l.host_id.trim().to_owned())
        .filter(|h| !h.is_empty())
}

fn resolve_connect_lock_key_for_addr(
    state: &RemoteAppState,
    clean_addr: &str,
) -> (Option<String>, String) {
    let known_hid = resolve_known_host_id_for_addr(state, clean_addr);
    let lock_key = known_hid
        .as_deref()
        .unwrap_or(clean_addr)
        .to_owned();
    (known_hid, lock_key)
}

async fn connect_remote_host_inner(
    addr: String,
    security_pin: Option<String>,
    remember: bool,
    auto_reconnect: Option<bool>,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<ConnectedHostView, String> {
    let clean_addr = format_host_port(&addr, kuku_proto::DEFAULT_KRP_PORT);
    let is_auto = auto_reconnect.unwrap_or(!remember);
    let (known_hid_for_addr, lock_key) = resolve_connect_lock_key_for_addr(&state, &clean_addr);
    if is_auto {
        if let Some(ref hid) = known_hid_for_addr
            && let Some(reason) = state.active_kicked_host_reason(hid)
        {
            return Err(format!("kicked_by_host_user: {reason}"));
        }
    } else if let Some(ref hid) = known_hid_for_addr {
        state.clear_recently_kicked_host(hid);
    }
    let connect_lock = state.connect_lock_for(&lock_key);
    let _connect_guard = connect_lock.lock().await;
    if is_auto
        && let Some(ref hid) = known_hid_for_addr
        && let Some(reason) = state.active_kicked_host_reason(hid)
    {
        return Err(format!("kicked_by_host_user: {reason}"));
    }
    if let Ok(map) = state.clients.lock()
        && let Some(existing) = map.values().find(|c| {
            c.is_connected()
                && (c.addr == clean_addr
                    || c.addr == format!("udp://{clean_addr}")
                    || (is_auto && known_hid_for_addr.as_deref() == Some(c.host_id.as_str())))
        })
    {
        return Ok(build_connected_host_view(
            existing,
            existing.addr.clone(),
            true,
            existing.transport_kind,
            existing.cached_policy(),
        ));
    }
    ensure_active_cloud_lease_synced(&state);
    let (token_opt, acc_uid_opt) = state
        .account
        .read()
        .map(|a| (a.access_token.clone(), a.lease.as_ref().map(|l| l.user_id.clone())))
        .unwrap_or((None, None));
    let uid_opt = acc_uid_opt.or_else(|| {
        state
            .standby_sh_config
            .read()
            .ok()
            .and_then(|g| g.clone())
            .or_else(|| load_standby_self_hosted(&state.data_dir))
            .and_then(|cfg| {
                let k = cfg.access_token.as_deref().map(str::trim).unwrap_or("");
                if k.is_empty() {
                    None
                } else {
                    Some(kuku_proto::private_node_scope_id(Some(k)))
                }
            })
    });

    let mut transient_pin = security_pin;
    let clean_pin = transient_pin
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let pinned_pubkey_before: Option<String> = state.bookmarks.read().ok().and_then(|bms| {
        bms.iter()
            .find(|b| b.addr == clean_addr)
            .and_then(|b| b.host_identity_pubkey_hex.clone())
    });

    let local_client_name = crate::resolve_local_device_name(&state.data_dir);
    let mut effective_addr = clean_addr.clone();
    let mut connect_res = kuku_remote::with_auto_reconnect_connect(
        is_auto,
        KrpRemoteClient::connect_with_account(
            &clean_addr,
            &local_client_name,
            current_os_label(),
            clean_pin.clone(),
            token_opt.clone(),
            uid_opt.clone(),
        ),
    )
    .await;
    if let Err(ref initial_err) = connect_res
        && !should_skip_hostname_fallback_on_error(initial_err)
        && let Some((host_part, port)) = extract_non_ip_hostname_and_port(&clean_addr)
    {
        let bare_hostname = strip_local_mdns_suffix(&host_part).to_owned();
        let mut need_beacon_scan = true;
        if !host_part.contains('.') && !bare_hostname.is_empty() {
            let mdns_addr = format!("{bare_hostname}.local:{port}");
            match kuku_remote::with_auto_reconnect_connect(
                is_auto,
                KrpRemoteClient::connect_with_account(
                    &mdns_addr,
                    &local_client_name,
                    current_os_label(),
                    clean_pin.clone(),
                    token_opt.clone(),
                    uid_opt.clone(),
                ),
            )
            .await
            {
                Ok(c) => {
                    effective_addr = mdns_addr;
                    connect_res = Ok(c);
                    need_beacon_scan = false;
                }
                Err(mdns_err) => {
                    if should_skip_hostname_fallback_on_error(&mdns_err) {
                        connect_res = Err(mdns_err);
                        need_beacon_scan = false;
                    }
                }
            }
        }
        if need_beacon_scan && !bare_hostname.is_empty() {
            let hints = collect_known_lan_unicast_hints(&state);
            let peers = kuku_remote::discovery::scan_lan_peers_with_hints(
                DEFAULT_DISCOVERY_UDP_PORT,
                550,
                &hints,
            )
            .await;
            if let Some(peer) = peers.into_iter().find(|p| {
                p.beacon.host_id != state.device_id && lan_peer_matches_hostname(p, &bare_hostname)
            }) {
                let beacon_addr = format_host_port(&peer.addr, peer.beacon.krp_port);
                match kuku_remote::with_auto_reconnect_connect(
                    is_auto,
                    KrpRemoteClient::connect_with_account(
                        &beacon_addr,
                        &local_client_name,
                        current_os_label(),
                        clean_pin.clone(),
                        token_opt,
                        uid_opt,
                    ),
                )
                .await
                {
                    Ok(c) => {
                        effective_addr = beacon_addr;
                        connect_res = Ok(c);
                    }
                    Err(beacon_err) => {
                        connect_res = Err(beacon_err);
                    }
                }
            }
        }
    }
    if let Some(ref mut raw_pin) = transient_pin {
        kuku_remote::zeroize_string(raw_pin);
    }
    let client = match connect_res {
        Ok(c) => c,
        Err(err) => {
            if let Some(mut p) = clean_pin {
                kuku_remote::zeroize_string(&mut p);
            }
            return Err(err);
        }
    };
    if client.host_id == state.device_id {
        client.disconnect();
        if let Some(mut p) = clean_pin {
            kuku_remote::zeroize_string(&mut p);
        }
        return Err("不能远程连接本机自身（已自动拦截自连死循环）".into());
    }
    if is_auto {
        if let Some(reason) = state.active_kicked_host_reason(&client.host_id) {
            client.disconnect();
            if let Some(mut p) = clean_pin {
                kuku_remote::zeroize_string(&mut p);
            }
            return Err(format!("kicked_by_host_user: {reason}"));
        }
    } else {
        state.clear_recently_kicked_host(&client.host_id);
    }

    // TOFU / Pinned Ed25519 Host Identity check (`docs/11` §4.1)
    let expected_pk = pinned_pubkey_before.or_else(|| {
        state.bookmarks.read().ok().and_then(|bms| {
            bms.iter()
                .find(|b| b.host_id == client.host_id)
                .and_then(|b| b.host_identity_pubkey_hex.clone())
        })
    });
    if let Some(ref expected) = expected_pk
        && let Err(err) = client.verify_pinned_host_identity(expected) {
            client.disconnect();
            if let Some(mut p) = clean_pin {
                kuku_remote::zeroize_string(&mut p);
            }
            return Err(err);
        }

    let view = build_connected_host_view(
        &client,
        effective_addr.clone(),
        client.is_connected(),
        client.transport_kind,
        client.cached_policy(),
    );

    state.record_authorized_session_lease(
        &client,
        Some(effective_addr.clone()),
        None,
        None,
        clean_pin.as_deref(),
    );
    state.clear_silent_upgrade_backoff(&client.host_id);
    install_connected_client(&state, &app, &client);

    // Persist bookmark ONLY after handshake & identity verification succeed (`docs/11` §8.4).
    // Never retain transient 5-minute dynamic tokens once `Ed25519` controller pairing is enrolled!
    let bookmark_pin = if client.trusted_device_enrolled {
        if let Some(mut p) = clean_pin {
            kuku_remote::zeroize_string(&mut p);
        }
        None
    } else {
        clean_pin
    };
    if remember {
        let derived_code = kuku_proto::derive_peer_code(&view.host_id);
        let peer_code_opt = (!derived_code.is_empty()).then_some(derived_code);
        kuku_remote_backend::ops::record_connected_host_bookmark(
            &state,
            &view.host_id,
            &view.host_name,
            &effective_addr,
            peer_code_opt.as_deref(),
            bookmark_pin.as_deref(),
            client.host_identity_pubkey_hex.as_deref(),
        );
    }
    if let Some(mut p) = bookmark_pin {
        kuku_remote::zeroize_string(&mut p);
    }

    Ok(view)
}

#[tauri::command]
pub async fn disconnect_remote_host(
    host_id: String,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<(), String> {
    state.record_recently_kicked_host(&host_id, "本地用户已主动断开本次远程连接");
    state.clear_all_streams_for_host(&host_id);
    state.clear_silent_upgrade_backoff(&host_id);
    state.clear_handoff_grace(&host_id);
    state.remove_authorized_session_lease(&host_id);
    if let Ok(guard) = state.mcp_engine.lock()
        && let Some(ref eng) = *guard
    {
        eng.unmark_host_bound(&host_id);
    }
    let vids = state.take_created_virtual_displays_for_host(&host_id);
    let removed_client = state
        .clients
        .lock()
        .ok()
        .and_then(|mut map| map.remove(&host_id));
    if crate::pointer_lock::is_pointer_locked() {
        crate::pointer_lock::restore_pointer_lock_unconditional();
    }
    close_remote_windows_for_host(&app, &host_id);
    let _ = app.emit(
        "remote-host-manually-disconnected",
        serde_json::json!({ "host_id": host_id }),
    );
    if let Some(c) = removed_client {
        crate::teardown_remote_virtual_displays(&c, vids).await;
        c.disconnect();
    }
    state.port_mapping.on_host_disconnected(&host_id, Some(&state.ui_port()));
    Ok(())
}

/// Explicit user-confirmed TOFU reset for a single host after a `HOST_KEY_CHANGED` mismatch:
/// clears ONLY the pinned `Ed25519` host key and cached session lease (saved bookmark, name and
/// encrypted connection password are preserved) so the next connect pins the new identity.
#[tauri::command]
pub fn reset_host_trust(host_id: String, state: State<'_, RemoteAppState>) -> Result<(), String> {
    let hid = host_id.trim();
    if hid.is_empty() {
        return Err("host_id is required".to_owned());
    }
    let prior_fp = kuku_remote::get_global_pinned_host_key(hid)
        .map(|pk| kuku_remote::ed25519_pubkey_fingerprint(&pk))
        .unwrap_or_else(|| "-".to_owned());
    kuku_remote::remove_global_pinned_host_key(hid);
    state.remove_authorized_session_lease(hid);
    if let Ok(guard) = state.mcp_engine.lock()
        && let Some(ref eng) = *guard
    {
        eng.unmark_host_bound(hid);
    }
    kuku_remote::append_security_audit_record(
        &state.data_dir,
        "host_trust_reset",
        hid,
        Some(&format!("user re-trust requested; cleared pinned fp={prior_fp}")),
    );
    Ok(())
}

#[tauri::command]
pub fn remove_saved_bookmark(
    host_id: Option<String>,
    addr: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Vec<SavedHostBookmark> {
    let hid = host_id.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    let ad = addr.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    let mut removed_ids: Vec<String> = Vec::new();
    let snapshot = if let Ok(mut bms) = state.bookmarks.write() {
        for bm in bms.iter() {
            let match_id = hid.as_deref().is_some_and(|h| bm.host_id == h);
            let match_addr = ad.as_deref().is_some_and(|a| bm.addr == a);
            if (match_id || match_addr) && !bm.host_id.trim().is_empty() {
                removed_ids.push(bm.host_id.clone());
                kuku_remote::remove_global_pinned_host_key(&bm.host_id);
                state.remove_authorized_session_lease(&bm.host_id);
                if let Ok(guard) = state.mcp_engine.lock()
                    && let Some(ref eng) = *guard
                {
                    eng.unmark_host_bound(&bm.host_id);
                }
            }
        }
        if let Some(ref h) = hid {
            if !removed_ids.iter().any(|id| id == h) {
                removed_ids.push(h.clone());
            }
            kuku_remote::remove_global_pinned_host_key(h);
            state.remove_authorized_session_lease(h);
            if let Ok(guard) = state.mcp_engine.lock()
                && let Some(ref eng) = *guard
            {
                eng.unmark_host_bound(h);
            }
        }
        bms.retain(|b| {
            let match_id = hid.as_deref().is_some_and(|h| b.host_id == h);
            let match_addr = ad.as_deref().is_some_and(|a| b.addr == a);
            !(match_id || match_addr)
        });
        bms.clone()
    } else {
        return Vec::new();
    };
    for rid in &removed_ids {
        kuku_remote_backend::piv_auth::record_bookmark_tombstone(&state, rid);
    }
    let _ = kuku_remote_backend::persist_bookmarks_in_state(&state);
    snapshot
}

pub(crate) fn evict_kicked_remote_hosts(state: &RemoteAppState, app: &AppHandle) {
    let mut kicked: Vec<(String, String)> = Vec::new();
    let mut dropped: Vec<String> = Vec::new();
    let mut handoff_dropped: Vec<Arc<KrpRemoteClient>> = Vec::new();
    if let Ok(mut map) = state.clients.lock() {
        map.retain(|_, c| {
            let in_handoff =
                c.is_handoff_in_progress() || state.is_host_in_handoff_grace(&c.host_id);
            if in_handoff && (!c.is_connected() || c.was_kicked_by_host()) {
                handoff_dropped.push(Arc::clone(c));
                false
            } else if c.was_kicked_by_host() {
                let reason = c
                    .kicked_by_host_reason()
                    .unwrap_or_else(|| "被控端用户已主动断开本次远程连接".to_owned());
                kicked.push((c.host_id.clone(), reason));
                false
            } else if !c.is_connected() {
                dropped.push(c.host_id.clone());
                false
            } else {
                true
            }
        });
    }
    for dead_cli in handoff_dropped {
        let hid = dead_cli.host_id.clone();
        state.attach_prev_client_to_handoff_grace(&hid, dead_cli);
        state.port_mapping.on_host_disconnected(&hid, Some(&state.ui_port()));
    }
    for hid in dropped {
        state.clear_silent_upgrade_backoff(&hid);
        state.port_mapping.on_host_disconnected(&hid, Some(&state.ui_port()));
        let _ = app.emit(
            "remote-host-transport-dropped",
            serde_json::json!({ "host_id": hid }),
        );
    }
    for (hid, reason) in kicked {
        state.record_recently_kicked_host(&hid, &reason);
        state.clear_silent_upgrade_backoff(&hid);
        state.remove_authorized_session_lease(&hid);
        if let Ok(guard) = state.mcp_engine.lock()
            && let Some(ref eng) = *guard
        {
            eng.unmark_host_bound(&hid);
        }
        state.port_mapping.on_host_disconnected(&hid, Some(&state.ui_port()));
        close_remote_windows_for_host(app, &hid);
        crate::desktop_tray::show_main_window(app, Some("devices"));
        let _ = app.emit(
            "remote-host-kicked-by-peer",
            serde_json::json!({ "host_id": hid, "reason": reason }),
        );
    }
}

#[tauri::command]
pub fn list_connected_hosts(
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Vec<ConnectedHostView> {
    evict_kicked_remote_hosts(&state, &app);
    let Ok(mut map) = state.clients.lock() else {
        return Vec::new();
    };
    // Evict dropped/crashed peers automatically so all clients clear stale cards and can auto-reconnect
    // without requiring a manual "Disconnect" click.
    map.retain(|_, c| c.is_connected());
    if let Ok(mut backoff) = state.silent_upgrade_backoff.lock()
        && !backoff.is_empty()
    {
        backoff.retain(|hid, _| map.contains_key(hid));
    }
    let mut views: Vec<ConnectedHostView> = map
        .values()
        .map(|c| {
            build_connected_host_view(
                c,
                c.addr.clone(),
                true,
                c.transport_kind,
                c.cached_policy(),
            )
        })
        .collect();
    views.sort_by(|a, b| a.host_name.cmp(&b.host_name));
    views
}

#[tauri::command]
pub async fn refresh_host_targets(
    host_id: String,
    state: State<'_, RemoteAppState>,
) -> Result<Vec<RemoteTargetSummary>, String> {
    let client = get_client(&state, &host_id)?;
    client.refresh_targets().await
}

#[tauri::command]
pub async fn control_remote_target(
    host_id: String,
    target_id: String,
    action: String,
    extra: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<Vec<RemoteTargetSummary>, String> {
    let client = get_client(&state, &host_id)?;
    let req = match action.as_str() {
        "start" => KrpRpcRequest::StartTarget { target_id },
        "stop" => KrpRpcRequest::StopTarget { target_id },
        "clone" => KrpRpcRequest::CloneTarget {
            target_id,
            new_name: extra,
        },
        "blackout_on" => KrpRpcRequest::SetBlackoutKeepAwake {
            target_id,
            enabled: true,
        },
        "blackout_off" => KrpRpcRequest::SetBlackoutKeepAwake {
            target_id,
            enabled: false,
        },
        other => return Err(format!("unsupported target action '{other}'")),
    };
    let _ = client.call_rpc(req, 60).await?;
    client.refresh_targets().await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn subscribe_remote_stream(
    host_id: String,
    target_id: String,
    max_fps: Option<u32>,
    prefer_h264: Option<bool>,
    prefer_hevc: Option<bool>,
    dedicated_slot: Option<bool>,
    window: tauri::Window,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    Box::pin(async move {
        let client = get_client(&state, &host_id)?;
        state.record_window_stream(window.label(), &host_id);
        state.update_standalone_window_target(window.label(), &host_id, &target_id);
        let binding = state.resolve_or_assign_window_display_slot(
            window.label(),
            &host_id,
            Some(&target_id),
            dedicated_slot.unwrap_or(false),
            Some(&client),
        );
        if let Ok(mut bt) = binding.bound_target.lock() {
            *bt = Some(target_id.clone());
        }
        kuku_proto::record_crash_breadcrumb(&format!(
            "subscribe_stream(platform={}, slot={}, fps={}, h264={}, hevc={})",
            client.host_platform,
            binding.slot,
            max_fps.unwrap_or(90),
            prefer_h264.unwrap_or(false),
            prefer_hevc.unwrap_or(false),
        ));
        let codecs = if prefer_hevc.unwrap_or(false) {
            vec![
                kuku_proto::VideoFrameCodec::HevcAnnexB,
                kuku_proto::VideoFrameCodec::H264AnnexB,
                kuku_proto::VideoFrameCodec::ZlibRgb565,
                kuku_proto::VideoFrameCodec::ZlibRgba,
                kuku_proto::VideoFrameCodec::RawRgba,
            ]
        } else if prefer_h264.unwrap_or(false) {
            vec![
                kuku_proto::VideoFrameCodec::H264AnnexB,
                kuku_proto::VideoFrameCodec::ZlibRgb565,
                kuku_proto::VideoFrameCodec::ZlibRgba,
                kuku_proto::VideoFrameCodec::RawRgba,
            ]
        } else {
            Vec::new()
        };
        let slot_opt = if binding.slot == 0 {
            None
        } else {
            Some(binding.slot)
        };
        client
            .subscribe_stream_for_slot(&target_id, max_fps.unwrap_or(90), codecs, slot_opt)
            .await
    })
    .await
}

#[tauri::command]
pub async fn unsubscribe_remote_stream(
    host_id: String,
    target_id: Option<String>,
    dedicated_slot: Option<bool>,
    window: tauri::Window,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    Box::pin(async move {
        let _ = dedicated_slot;
        state.clear_window_stream(window.label(), Some(&host_id));
        let taken_slot = state.take_window_display_slot(window.label(), &host_id);
        let Ok(client) = get_client(&state, &host_id) else {
            return Ok(());
        };
        if let Some((binding, other_holds_slot0)) = taken_slot {
            if binding.slot >= 1 {
                let bound_tid = target_id
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .or_else(|| binding.bound_target.lock().ok().and_then(|g| g.clone()));
                if let Some(ref tid) = bound_tid {
                    let _ = client.release_target_slot(tid);
                }
                let _ = client.unsubscribe_stream_slot(binding.slot).await;
                return Ok(());
            }
            if other_holds_slot0 {
                return Ok(());
            }
            let _ = client.unsubscribe_stream().await;
            return Ok(());
        }
        if state.has_any_other_window_viewing_host(&host_id, Some(window.label())) {
            // Another live standalone or main stage window is actively displaying `host_id` —
            // never pause the remote host's video stream out from under an open viewer!
            return Ok(());
        }
        let _ = client.unsubscribe_stream().await;
        Ok(())
    })
    .await
}

/// Session-scoped toggle ("使用安全中转连接"): switches an active session onto Official Cloud Relay
/// or Self-Hosted Private Relay without requiring manual peer code re-entry.
#[tauri::command]
pub async fn reconnect_host_via_relay(
    host_id: String,
    security_pin: Option<String>,
    allow_official_relay_fallback: Option<bool>,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<ConnectedHostView, String> {
    let diag_hid = host_id.trim().to_owned();
    kuku_proto::record_diag(
        kuku_proto::DiagLevel::Info,
        "net.connect",
        &format!(
            "reconnect_host_via_relay start host_id={diag_hid} allow_official_fallback={allow_official_relay_fallback:?}"
        ),
    );
    let res = Box::pin(reconnect_host_via_relay_inner(
        host_id,
        security_pin,
        allow_official_relay_fallback,
        state,
        app,
    ))
    .await;
    if let Err(ref err) = res {
        kuku_proto::record_diag(
            kuku_proto::DiagLevel::Warn,
            "net.connect",
            &format!("reconnect_host_via_relay failed host_id={diag_hid}: {err}"),
        );
    }
    res
}

const DIRECT_P2P_MEDIA_BLACKHOLE_COOLDOWN: std::time::Duration =
    std::time::Duration::from_secs(60);

fn blackholed_direct_hosts_map()
-> &'static std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>> {
    static MAP: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>,
    > = std::sync::OnceLock::new();
    MAP.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn mark_direct_p2p_media_blackholed(host_id: &str) {
    let clean = host_id.trim();
    if clean.is_empty() {
        return;
    }
    let until = std::time::Instant::now() + DIRECT_P2P_MEDIA_BLACKHOLE_COOLDOWN;
    if let Ok(mut g) = blackholed_direct_hosts_map().lock() {
        g.insert(clean.to_owned(), until);
    }
}

fn clear_direct_p2p_media_blackholed(host_id: &str) {
    let clean = host_id.trim();
    if clean.is_empty() {
        return;
    }
    if let Ok(mut g) = blackholed_direct_hosts_map().lock() {
        g.remove(clean);
    }
}

fn is_direct_p2p_media_blackholed(host_id: &str) -> bool {
    let clean = host_id.trim();
    if clean.is_empty() {
        return false;
    }
    let now = std::time::Instant::now();
    if let Ok(mut g) = blackholed_direct_hosts_map().lock() {
        g.retain(|_, &mut until| now < until);
        return g.get(clean).is_some_and(|&until| now < until);
    }
    false
}

fn should_skip_silent_upgrade_for_blackhole(host_id: &str, did_nic_change: bool) -> bool {
    if did_nic_change {
        clear_direct_p2p_media_blackholed(host_id);
    }
    is_direct_p2p_media_blackholed(host_id)
}

fn recovered_direct_p2p_view_if_superseded(
    state: &RemoteAppState,
    host_id: &str,
    prev_client_ptr: Option<usize>,
) -> Option<ConnectedHostView> {
    let map = state.clients.lock().ok()?;
    let cur = map.get(host_id)?;
    let cur_ptr = Arc::as_ptr(cur) as usize;
    if Some(cur_ptr) != prev_client_ptr
        && cur.is_connected()
        && cur.transport_kind == TransportPathKind::DirectP2p
    {
        Some(build_connected_host_view(
            cur,
            cur.addr.clone(),
            true,
            cur.transport_kind,
            cur.cached_policy(),
        ))
    } else {
        None
    }
}

fn install_connected_client_unless_recovered_direct_p2p(
    state: &RemoteAppState,
    app: &AppHandle,
    client: &Arc<KrpRemoteClient>,
    prev_client_ptr: Option<usize>,
) -> Option<ConnectedHostView> {
    if let Some(live_view) =
        recovered_direct_p2p_view_if_superseded(state, &client.host_id, prev_client_ptr)
    {
        client.disconnect();
        return Some(live_view);
    }
    state.clear_handoff_grace(&client.host_id);
    let mut replaced_prev: Option<Arc<KrpRemoteClient>> = None;
    if let Ok(mut map) = state.clients.lock() {
        if let Some(cur) = map.get(&client.host_id) {
            let cur_ptr = Arc::as_ptr(cur) as usize;
            if Some(cur_ptr) != prev_client_ptr
                && cur.is_connected()
                && cur.transport_kind == TransportPathKind::DirectP2p
            {
                let view = build_connected_host_view(
                    cur,
                    cur.addr.clone(),
                    true,
                    cur.transport_kind,
                    cur.cached_policy(),
                );
                drop(map);
                client.disconnect();
                return Some(view);
            }
        }
        if let Some(prev) = map.insert(client.host_id.clone(), Arc::clone(client))
            && !Arc::ptr_eq(&prev, client)
        {
            replaced_prev = Some(prev);
        }
    }
    if let Some(prev) = replaced_prev {
        prev.disconnect();
    }
    spawn_client_control_event_forwarder(app, client);
    spawn_port_mapping_reconcile_and_disconnect_watch(app, client);
    emit_hosts_transport_updated(app, client, None);
    None
}

async fn reconnect_host_via_relay_inner(
    host_id: String,
    security_pin: Option<String>,
    allow_official_relay_fallback: Option<bool>,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<ConnectedHostView, String> {
    let clean_hid = host_id.trim().to_owned();
    if clean_hid.is_empty() {
        return Err("host_id cannot be empty".into());
    }
    if clean_hid == state.device_id {
        return Err("不能远程连接本机自身（已自动拦截自连死循环）".into());
    }
    let conn_lock = state.connect_lock_for(&clean_hid);
    let _conn_guard = conn_lock.lock().await;

    ensure_active_cloud_lease_synced(&state);
    let lease_opt = state.lookup_authorized_session_lease(&clean_hid);
    let mut pin_opt = security_pin
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .or_else(|| lease_opt.as_ref().and_then(|l| state.unseal_lease_pin(l)))
        .or_else(|| {
            state.bookmarks.read().ok().and_then(|bms| {
                bms.iter()
                    .find(|b| b.host_id == clean_hid)
                    .and_then(|b| b.security_pin.clone())
            })
        });

    let cfg_opt = state
        .standby_sh_config
        .read()
        .ok()
        .and_then(|g| g.clone())
        .or_else(|| load_standby_self_hosted(&state.data_dir));
    let saved_sh_nodes = state
        .self_hosted_relays
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();
    let has_private_sh = cfg_opt.is_some() || !saved_sh_nodes.is_empty();

    // Strict Direct-P2P Cost Protection Policy:
    // Whenever Direct P2P (physical NIC or virtual NIC) is active AND has actually delivered a
    // decodable video frame, manually switching to paid Official Relay is strictly forbidden
    // (only user-owned Private Self-Hosted Relay is allowed). However, when `DirectP2p` connected
    // control Ping yet delivered `0` decodable video frames (`!has_decodable_initial_frame()`,
    // e.g. MTU/TUN media blackhole), automatic/user failover to Official/Contributed/Self-Hosted
    // Relay MUST proceed!
    let mut is_healthy_direct_p2p = false;
    let mut is_zero_frame_direct_blackhole = false;
    if let Ok(map) = state.clients.lock()
        && let Some(existing) = map.get(&clean_hid)
        && existing.is_connected()
        && existing.transport_kind == TransportPathKind::DirectP2p
    {
        if existing.frames.has_decodable_initial_frame()
            || existing.frames.ever_received_decodable_frame()
        {
            is_healthy_direct_p2p = true;
            if !has_private_sh {
                if let Some(ref mut p) = pin_opt {
                    kuku_remote::zeroize_string(p);
                }
                return Err("当前已建立 P2P 高速直连通道，系统禁止手动切换至官方中继".into());
            }
        } else {
            is_zero_frame_direct_blackhole = true;
        }
    }
    if is_zero_frame_direct_blackhole {
        mark_direct_p2p_media_blackholed(&clean_hid);
    }
    let prev_client_ptr: Option<usize> = state
        .clients
        .lock()
        .ok()
        .and_then(|m| m.get(&clean_hid).map(|c| Arc::as_ptr(c) as usize));

    let local_client_name = crate::resolve_local_device_name(&state.data_dir);
    let peer_code = kuku_proto::derive_peer_code(&clean_hid);
    let mut last_sh_name: Option<String> = None;
    let mut last_sh_err: Option<String> = None;

    // 1. Try Private Self-Hosted Relay first (preferred self-hosted relay -> saved nodes -> standby config).
    let prefs = kuku_remote_backend::ops::get_ui_preferences(&state);
    let mut sh_candidates: Vec<(String, String, Option<String>)> = Vec::new();
    if let Some(pref_id) = prefs
        .preferred_self_hosted_relay_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != OFFICIAL_RELAY_OVERRIDE_ID)
        && let Some(pref_node) = saved_sh_nodes.iter().find(|n| n.id == pref_id)
    {
        sh_candidates.push((
            pref_node.name.clone(),
            pref_node.ws_url.clone(),
            pref_node.access_token.clone(),
        ));
    }
    for node in &saved_sh_nodes {
        if !sh_candidates.iter().any(|(_, u, _)| u == &node.ws_url) {
            sh_candidates.push((
                node.name.clone(),
                node.ws_url.clone(),
                node.access_token.clone(),
            ));
        }
    }
    if let Some(cfg) = cfg_opt
        && !sh_candidates.iter().any(|(_, u, _)| u == &cfg.ws_url)
    {
        sh_candidates.push(("Private Cloud".to_owned(), cfg.ws_url, cfg.access_token));
    }

    for (sh_name, ws_url, access_tok) in sh_candidates {
        match connect_self_hosted_room_relay_only(
            &ws_url,
            &peer_code,
            access_tok.as_deref(),
            &local_client_name,
            current_os_label(),
            pin_opt.clone(),
        )
        .await
        {
            Ok(client) => {
                if client.host_id != clean_hid {
                    client.disconnect();
                    last_sh_name = Some(sh_name);
                    last_sh_err = Some(format!(
                        "self-hosted relay host mismatch: expected '{clean_hid}', got '{}'",
                        client.host_id
                    ));
                    continue;
                }
                let existing_for_clone = state
                    .clients
                    .lock()
                    .ok()
                    .and_then(|m| m.get(&client.host_id).cloned())
                    .filter(|c| c.is_connected());
                if let Some(ref prev_cli) = existing_for_clone {
                    client.clone_stream_state_from(prev_cli).await;
                }
                if let Some(live_view) = recovered_direct_p2p_view_if_superseded(
                    &state,
                    &clean_hid,
                    prev_client_ptr,
                ) {
                    client.disconnect();
                    if let Some(ref mut p) = pin_opt {
                        kuku_remote::zeroize_string(p);
                    }
                    return Ok(live_view);
                }
                let view = build_connected_host_view(
                    &client,
                    client.addr.clone(),
                    client.is_connected(),
                    TransportPathKind::SelfHostedRelay,
                    client.cached_policy(),
                );
                state.record_authorized_session_lease(
                    &client,
                    None,
                    lease_opt.as_ref().and_then(|l| l.mesh_node.clone()),
                    Some(peer_code),
                    pin_opt.as_deref(),
                );
                if let Some(ref mut p) = pin_opt {
                    kuku_remote::zeroize_string(p);
                }
                state.clear_silent_upgrade_backoff(&client.host_id);
                if let Some(live_view) = install_connected_client_unless_recovered_direct_p2p(
                    &state,
                    &app,
                    &client,
                    prev_client_ptr,
                ) {
                    return Ok(live_view);
                }
                return Ok(view);
            }
            Err(err) => {
                last_sh_name = Some(if sh_name.trim().is_empty() {
                    ws_url
                } else {
                    sh_name
                });
                last_sh_err = Some(err);
            }
        }
    }

    if is_healthy_direct_p2p {
        if let Some(ref mut p) = pin_opt {
            kuku_remote::zeroize_string(p);
        }
        return Err(last_sh_err.unwrap_or_else(|| {
            "系统优先使用 P2P 直连通道，不支持手动强制切换至官方中继".into()
        }));
    }

    // 2. Official / Community-Contributed Cloud Relay failover when no private Self-Hosted Relay
    //    connected and the session is not blocked by healthy Direct-P2P Cost Protection.
    let (url_opt, token_opt, uid_opt) = state
        .account
        .read()
        .map(|a| {
            (
                a.cloud_url.clone(),
                a.access_token.clone(),
                a.lease.as_ref().map(|l| l.user_id.clone()),
            )
        })
        .unwrap_or((None, None, None));
    if let (Some(url), Some(tok)) = (
        url_opt.filter(|s| !s.trim().is_empty()),
        token_opt.filter(|s| !s.trim().is_empty()),
    ) {
        if has_private_sh && !allow_official_relay_fallback.unwrap_or(false) {
            if let Some(ref mut p) = pin_opt {
                kuku_remote::zeroize_string(p);
            }
            let sh_label = last_sh_name
                .unwrap_or_else(|| "Self-Hosted Relay".to_owned())
                .replace('|', "/");
            let sh_detail = last_sh_err.unwrap_or_else(|| "自建中继节点不可达".to_owned());
            return Err(format!(
                "{SELF_HOSTED_FALLBACK_CONSENT_PREFIX}|{sh_label}|{sh_detail}"
            ));
        }
        let cloud = CloudClient::new(&url);
        let mut rtts = kuku_remote::cloud::peek_or_warm_official_relay_rtts(&cloud, &tok);
        if rtts.is_empty() {
            rtts = tokio::time::timeout(
                std::time::Duration::from_millis(450),
                kuku_remote::cloud::probe_official_relay_rtts(&cloud, &tok),
            )
            .await
            .unwrap_or_default();
        }
        let mut exclude_ids: Vec<String> = Vec::new();
        let mut next_standby_hint: Option<String> = None;
        let mut last_relay_err = String::new();
        for _attempt in 0..2u8 {
            let ticket = match cloud
                .open_relay_session_smart_with_controller(
                    &tok,
                    Some(&state.device_id),
                    Some(&local_client_name),
                    Some(current_os_label()),
                    &clean_hid,
                    next_standby_hint.as_deref(),
                    &rtts,
                    &exclude_ids,
                )
                .await
            {
                Ok(t) => t,
                Err(err) => {
                    last_relay_err = err;
                    break;
                }
            };
            if !ticket.standby_candidates.is_empty() {
                next_standby_hint = ticket
                    .standby_candidates
                    .iter()
                    .find(|cand| !exclude_ids.contains(&cand.node_id))
                    .map(|cand| cand.node_id.clone());
                kuku_remote::cloud::cache_standby_official_relay_candidates(
                    cloud.base_url(),
                    ticket.standby_candidates.clone(),
                );
            } else {
                next_standby_hint = None;
            }
            let ctrl_ws_url = ticket.controller_ws_url();
            match KrpRemoteClient::connect_via_relay_with_account(
                &ctrl_ws_url,
                TransportPathKind::OfficialRelay,
                &local_client_name,
                current_os_label(),
                pin_opt.clone(),
                Some(tok.clone()),
                uid_opt.clone(),
            )
            .await
            {
                Ok(client) => {
                    if client.host_id != clean_hid {
                        client.disconnect();
                        if let Some(ref mut p) = pin_opt {
                            kuku_remote::zeroize_string(p);
                        }
                        return Err(format!(
                            "relay host mismatch: expected '{clean_hid}', got '{}'",
                            client.host_id
                        ));
                    }
                    let existing_for_clone = state
                        .clients
                        .lock()
                        .ok()
                        .and_then(|m| m.get(&client.host_id).cloned())
                        .filter(|c| c.is_connected());
                    if let Some(ref prev_cli) = existing_for_clone {
                        client.clone_stream_state_from(prev_cli).await;
                    }
                    if let Some(live_view) = recovered_direct_p2p_view_if_superseded(
                        &state,
                        &clean_hid,
                        prev_client_ptr,
                    ) {
                        client.disconnect();
                        if let Some(ref mut p) = pin_opt {
                            kuku_remote::zeroize_string(p);
                        }
                        return Ok(live_view);
                    }
                    let view = build_connected_host_view(
                        &client,
                        client.addr.clone(),
                        client.is_connected(),
                        client.transport_kind,
                        ticket.policy,
                    );
                    state.record_authorized_session_lease(
                        &client,
                        None,
                        lease_opt.as_ref().and_then(|l| l.mesh_node.clone()),
                        lease_opt
                            .as_ref()
                            .and_then(|l| l.peer_code.clone())
                            .or(Some(peer_code)),
                        pin_opt.as_deref(),
                    );
                    if let Some(ref mut p) = pin_opt {
                        kuku_remote::zeroize_string(p);
                    }
                    state.clear_silent_upgrade_backoff(&client.host_id);
                    if let Some(live_view) = install_connected_client_unless_recovered_direct_p2p(
                        &state,
                        &app,
                        &client,
                        prev_client_ptr,
                    ) {
                        return Ok(live_view);
                    }
                    return Ok(view);
                }
                Err(err) => {
                    last_relay_err = err;
                    if let Some(failed_id) = ticket.relay_node_id {
                        exclude_ids.push(failed_id);
                    } else {
                        break;
                    }
                }
            }
        }
        if let Some(ref mut p) = pin_opt {
            kuku_remote::zeroize_string(p);
        }
        return Err(if !last_relay_err.is_empty() {
            last_relay_err
        } else {
            last_sh_err.unwrap_or_else(|| "切换至中继连接失败".into())
        });
    }

    if let Some(ref mut p) = pin_opt {
        kuku_remote::zeroize_string(p);
    }
    Err(last_sh_err.unwrap_or_else(|| {
        "当前未登录酷酷云且未配置自建中继节点，无法切换至安全中继".into()
    }))
}

fn is_private_lan_endpoint_str(addr: &str) -> bool {
    let trimmed = addr.trim();
    if trimmed.starts_with("ws://") || trimmed.starts_with("wss://") {
        return false;
    }
    let Ok(sa) = trimmed.parse::<std::net::SocketAddr>() else {
        return false;
    };
    match sa.ip() {
        std::net::IpAddr::V4(v4) => {
            v4.is_loopback()
                || (kuku_remote::ws::is_private_lan_ip(&std::net::IpAddr::V4(v4))
                    && !kuku_remote::discovery::is_cgnat_or_sdwan_ipv4(v4))
        }
        std::net::IpAddr::V6(v6) => v6.is_loopback(),
    }
}

// Moved NIC hash helpers re-exported from `kuku_remote_backend::ops`.

/// Exponential backoff schedule (`8s -> 20s -> 45s -> 120s -> 300s` cap) applied after each failed
/// background Relay-to-DirectP2P upgrade probe when local NICs have not changed.
pub(crate) fn silent_upgrade_probe_backoff_duration(failures: u32) -> std::time::Duration {
    let secs = match failures {
        0 | 1 => 8,
        2 => 20,
        3 => 45,
        4 => 120,
        _ => 300,
    };
    std::time::Duration::from_secs(secs)
}

/// Throttled backoff (`30s -> 60s -> 120s` cap) for nudging `rebind_udp_fast_path()` when `KRP-UDP`
/// is blocked by a firewall/NAT and local NICs have not changed.
pub(crate) fn udp_rebind_backoff_duration(rebind_failures: u32) -> std::time::Duration {
    let secs = match rebind_failures {
        0 | 1 => 30,
        2 => 60,
        _ => 120,
    };
    std::time::Duration::from_secs(secs)
}

fn record_silent_upgrade_failure(state: &RemoteAppState, host_id: &str) {
    let now = std::time::Instant::now();
    if let Ok(mut g) = state.silent_upgrade_backoff.lock() {
        let entry = g
            .entry(host_id.to_owned())
            .or_insert(crate::SilentUpgradeBackoffState {
                failures: 0,
                next_allowed_at: now,
                last_udp_rebind_at: None,
                udp_rebind_failures: 0,
            });
        entry.failures = entry.failures.saturating_add(1);
        entry.next_allowed_at = now + silent_upgrade_probe_backoff_duration(entry.failures);
    }
}

fn maybe_rebind_udp_throttled(
    state: &RemoteAppState,
    host_id: &str,
    client: &KrpRemoteClient,
    did_nic_change: bool,
) {
    if client.is_udp_active() && !did_nic_change {
        if let Ok(mut g) = state.silent_upgrade_backoff.lock()
            && let Some(entry) = g.get_mut(host_id)
        {
            entry.udp_rebind_failures = 0;
        }
        return;
    }
    let now = std::time::Instant::now();
    let should_rebind = if let Ok(mut g) = state.silent_upgrade_backoff.lock() {
        let entry = g
            .entry(host_id.to_owned())
            .or_insert(crate::SilentUpgradeBackoffState {
                failures: 0,
                next_allowed_at: now,
                last_udp_rebind_at: None,
                udp_rebind_failures: 0,
            });
        if did_nic_change {
            entry.last_udp_rebind_at = Some(now);
            entry.udp_rebind_failures = 1;
            true
        } else {
            match entry.last_udp_rebind_at {
                None => {
                    entry.last_udp_rebind_at = Some(now);
                    entry.udp_rebind_failures = 1;
                    true
                }
                Some(prev_at) => {
                    let wait = udp_rebind_backoff_duration(entry.udp_rebind_failures);
                    if now.saturating_duration_since(prev_at) >= wait {
                        entry.last_udp_rebind_at = Some(now);
                        entry.udp_rebind_failures = entry.udp_rebind_failures.saturating_add(1);
                        true
                    } else {
                        false
                    }
                }
            }
        }
    } else {
        did_nic_change
    };

    if should_rebind {
        let _ = client.rebind_udp_fast_path();
    }
}

/// Silently attempts to promote an active Relay session (or WAN session after joining Wi-Fi LAN)
/// onto a zero-relay Direct P2P / LAN + `KRP-UDP` connection without interrupting the live stream!
/// Pre-warms the stream subscription & first IDR keyframe before swapping `state.clients` and
/// closing the paid/shared Relay WebSocket (`0ms` black screen, `0 B/s` residual relay traffic).
#[tauri::command]
pub async fn try_silent_upgrade_connection(
    host_id: String,
    security_pin: Option<String>,
    force_safe_relay: Option<bool>,
    nic_changed: Option<bool>,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<Option<ConnectedHostView>, String> {
    Box::pin(kuku_remote::with_auto_reconnect_connect(
        true,
        try_silent_upgrade_connection_inner(
            host_id,
            security_pin,
            force_safe_relay,
            nic_changed,
            state,
            app,
        ),
    ))
    .await
}

async fn try_silent_upgrade_connection_inner(
    host_id: String,
    security_pin: Option<String>,
    force_safe_relay: Option<bool>,
    nic_changed: Option<bool>,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<Option<ConnectedHostView>, String> {
    if force_safe_relay.unwrap_or(false)
        || kuku_remote::p2p_config::active_connection_route_mode()
            == kuku_remote::p2p_config::ConnectionRouteMode::ForceRelay
        || kuku_remote::active_network_profile().force_relay_only
    {
        return Ok(None);
    }
    let clean_hid = host_id.trim();
    if clean_hid.is_empty()
        || clean_hid == state.device_id
        || state.active_kicked_host_reason(clean_hid).is_some()
    {
        return Ok(None);
    }
    let host_conn_lock = state.connect_lock_for(clean_hid);
    let Ok(_host_guard) = host_conn_lock.try_lock() else {
        return Ok(None);
    };
    let upgrade_lock = state.connect_lock_for(&format!("silent_upgrade:{clean_hid}"));
    let Ok(_guard) = upgrade_lock.try_lock() else {
        return Ok(None);
    };

    let existing = {
        let Ok(map) = state.clients.lock() else {
            return Ok(None);
        };
        map.get(clean_hid).cloned()
    };
    let Some(existing) = existing else {
        return Ok(None);
    };
    if !existing.is_connected() {
        return Ok(None);
    }
    ensure_active_cloud_lease_synced(&state);

    let did_nic_change = nic_changed.unwrap_or(false);

    // Case A: Already on DirectP2p
    if existing.transport_kind == TransportPathKind::DirectP2p {
        let on_private_lan = is_private_lan_endpoint_str(&existing.addr);
        if on_private_lan {
            maybe_rebind_udp_throttled(&state, clean_hid, &existing, did_nic_change);
            return Ok(None);
        }
        // On WAN DirectP2p: if local NICs just changed (e.g. phone switched from 5G IPv6 to home Wi-Fi),
        // silently check if the host is reachable directly on local physical LAN!
        if did_nic_change {
            kuku_remote::invalidate_udp_preflight_cache();
            let pin_opt = security_pin
                .filter(|s| !s.trim().is_empty())
                .or_else(|| {
                    state.bookmarks.read().ok().and_then(|bms| {
                        bms.iter()
                            .find(|b| b.host_id == clean_hid)
                            .and_then(|b| b.security_pin.clone())
                    })
                });
            let (url_opt, token_opt, self_uid_opt) = state
                .account
                .read()
                .map(|a| {
                    (
                        a.cloud_url.clone(),
                        a.access_token.clone(),
                        a.lease.as_ref().map(|l| l.user_id.clone()),
                    )
                })
                .unwrap_or((None, None, None));
            let standby_sh = state
                .standby_sh_config
                .read()
                .ok()
                .and_then(|g| g.clone())
                .or_else(|| load_standby_self_hosted(&state.data_dir));
            let effective_uid = self_uid_opt.or_else(|| {
                standby_sh
                    .as_ref()
                    .filter(|_| url_opt.is_none())
                    .map(|sh| kuku_proto::private_node_scope_id(sh.access_token.as_deref()))
            });
            let local_client_name = crate::resolve_local_device_name(&state.data_dir);
            if let Some(lan_addr) =
                kuku_remote::discovery::probe_lan_peer_instant(clean_hid, &[], 180).await
                && let Ok(Ok(lan_client)) = tokio::time::timeout(
                    std::time::Duration::from_millis(650),
                    KrpRemoteClient::connect_with_account(
                        &lan_addr,
                        &local_client_name,
                        current_os_label(),
                        pin_opt,
                        token_opt,
                        effective_uid,
                    ),
                )
                .await
            {
                if lan_client.host_id == clean_hid {
                    let require_initial_frame = existing.is_stream_subscribed()
                        || existing.frames.has_decodable_initial_frame();
                    lan_client.clone_stream_state_from(&existing).await;
                    if require_initial_frame
                        && !lan_client
                            .wait_for_initial_video_frame(std::time::Duration::from_millis(950))
                            .await
                    {
                        lan_client.disconnect();
                        maybe_rebind_udp_throttled(&state, clean_hid, &existing, did_nic_change);
                        return Ok(None);
                    }
                    let view = build_connected_host_view(
                        &lan_client,
                        lan_client.addr.clone(),
                        lan_client.is_connected(),
                        TransportPathKind::DirectP2p,
                        lan_client.cached_policy(),
                    );
                    let mut swapped = false;
                    if let Ok(mut map) = state.clients.lock()
                        && map
                            .get(clean_hid)
                            .is_some_and(|cur| Arc::ptr_eq(cur, &existing) && cur.is_connected())
                    {
                        map.insert(clean_hid.to_owned(), Arc::clone(&lan_client));
                        swapped = true;
                    }
                    if swapped {
                        state.clear_handoff_grace(clean_hid);
                        spawn_client_control_event_forwarder(&app, &lan_client);
                        state.record_authorized_session_lease(
                            &lan_client,
                            Some(lan_client.addr.clone()),
                            None,
                            None,
                            None,
                        );
                        state.clear_silent_upgrade_backoff(clean_hid);
                        let prev_kind = existing.transport_kind;
                        existing.disconnect();
                        spawn_port_mapping_reconcile_and_disconnect_watch(&app, &lan_client);
                        emit_hosts_transport_updated(&app, &lan_client, Some(prev_kind));
                        return Ok(Some(view));
                    } else {
                        lan_client.disconnect();
                    }
                } else {
                    lan_client.disconnect();
                }
            }
        }
        maybe_rebind_udp_throttled(&state, clean_hid, &existing, did_nic_change);
        return Ok(None);
    }

    // Case B: Currently on Official Cloud Relay or Self-Hosted Relay -> silently probe LAN + WAN P2P
    // under strict per-host exponential backoff (`8s -> 20s -> 45s -> 120s -> 300s` cap) so blocked
    // NAT/firewall environments never experience 5-second HTTPS/UDP/smart_connect storms!
    if should_skip_silent_upgrade_for_blackhole(clean_hid, did_nic_change) {
        maybe_rebind_udp_throttled(&state, clean_hid, &existing, false);
        return Ok(None);
    }
    let now = std::time::Instant::now();
    if did_nic_change {
        if let Ok(mut g) = state.silent_upgrade_backoff.lock() {
            let entry = g
                .entry(clean_hid.to_owned())
                .or_insert(crate::SilentUpgradeBackoffState {
                    failures: 0,
                    next_allowed_at: now,
                    last_udp_rebind_at: None,
                    udp_rebind_failures: 0,
                });
            entry.failures = 0;
            entry.next_allowed_at = now;
        }
        kuku_remote::invalidate_udp_preflight_cache();
    } else {
        let blocked_by_backoff = state
            .silent_upgrade_backoff
            .lock()
            .ok()
            .and_then(|g| g.get(clean_hid).map(|st| now < st.next_allowed_at))
            .unwrap_or(false);
        if blocked_by_backoff {
            maybe_rebind_udp_throttled(&state, clean_hid, &existing, false);
            return Ok(None);
        }
    }

    let pin_opt = security_pin
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            state
                .bookmarks
                .read()
                .ok()
                .and_then(|bms| {
                    bms.iter()
                        .find(|b| b.host_id == clean_hid)
                        .and_then(|b| b.security_pin.clone())
                })
        });

    let (url_opt, token_opt, self_uid_opt) = state
        .account
        .read()
        .map(|a| {
            (
                a.cloud_url.clone(),
                a.access_token.clone(),
                a.lease.as_ref().map(|l| l.user_id.clone()),
            )
        })
        .unwrap_or((None, None, None));
    let standby_sh = state
        .standby_sh_config
        .read()
        .ok()
        .and_then(|g| g.clone())
        .or_else(|| load_standby_self_hosted(&state.data_dir));
    let effective_uid = self_uid_opt.or_else(|| {
        standby_sh
            .as_ref()
            .filter(|_| url_opt.is_none())
            .map(|sh| kuku_proto::private_node_scope_id(sh.access_token.as_deref()))
    });
    let local_client_name = crate::resolve_local_device_name(&state.data_dir);
    let cloud_client = url_opt.as_deref().map(CloudClient::new);

    let mut fresh_node_opt: Option<MeshNodeSummary> = None;
    if let (Some(cc), Some(tok)) = (
        cloud_client.as_ref(),
        token_opt.as_deref().filter(|s| !s.trim().is_empty()),
    )
        && let Ok(Ok(nodes)) =
            tokio::time::timeout(std::time::Duration::from_millis(1800), cc.list_nodes(tok)).await
        {
            fresh_node_opt = nodes.into_iter().find(|n| n.device_id == clean_hid);
        }
    if fresh_node_opt.is_none()
        && let Some(ref sh) = standby_sh
            && let Ok(Ok(peers)) = tokio::time::timeout(
                std::time::Duration::from_millis(1500),
                list_private_node_peers(&sh.ws_url, sh.access_token.as_deref()),
            )
            .await
            {
                fresh_node_opt = peers.into_iter().find(|n| n.device_id == clean_hid);
            }

    let probe_node = fresh_node_opt.unwrap_or_else(|| MeshNodeSummary {
        device_id: clean_hid.to_owned(),
        user_id: effective_uid.clone().unwrap_or_default(),
        display_name: existing.current_host_name(),
        os_platform: existing.host_platform.clone(),
        node_kind: RemoteNodeKind::WindowsDesktop,
        apk_flavor: None,
        public_key_hex: existing.host_identity_pubkey_hex.clone(),
        online: true,
        krp_port: kuku_proto::DEFAULT_KRP_PORT,
        lan_addrs: Vec::new(),
        wan_addrs: Vec::new(),
        wol_enabled: false,
        wol_macs: Vec::new(),
        wol_broadcast_addrs: Vec::new(),
        requires_pin: pin_opt.is_some(),
        targets: existing.cached_targets(),
        last_seen_ms: 0,
        ext: kuku_proto::KrpExtBag::new(),
    });

    let active_sh_id = (existing.transport_kind == TransportPathKind::SelfHostedRelay).then(|| {
        let relays = state
            .self_hosted_relays
            .read()
            .map(|g| g.clone())
            .unwrap_or_default();
        let standby = standby_sh.clone().map(standby_cfg_to_relay_node);
        kuku_remote::cloud::match_self_hosted_relay_id_by_addr(
            &relays,
            standby.as_ref(),
            &existing.addr,
        )
    }).flatten();
    let sh_for_punch = resolve_preferred_self_hosted_relay(&state, active_sh_id.as_deref())
        .or_else(|| standby_sh.as_ref().cloned().map(standby_cfg_to_relay_node));
    if sh_for_punch.as_ref().is_some_and(|sh| {
        sh.connection_mode
            .as_deref()
            .is_some_and(|m| m.trim().eq_ignore_ascii_case("relay_only"))
    }) {
        return Ok(None);
    }

    let Ok(direct_client) = probe_direct_p2p_only_with_self_hosted(
        cloud_client.as_ref(),
        token_opt.as_deref(),
        effective_uid.as_deref(),
        &state.device_id,
        &local_client_name,
        current_os_label(),
        &probe_node,
        pin_opt,
        sh_for_punch.as_ref(),
    )
    .await
    else {
        record_silent_upgrade_failure(&state, clean_hid);
        maybe_rebind_udp_throttled(&state, clean_hid, &existing, did_nic_change);
        return Ok(None);
    };

    if direct_client.host_id != clean_hid || is_direct_p2p_media_blackholed(clean_hid) {
        direct_client.disconnect();
        record_silent_upgrade_failure(&state, clean_hid);
        return Ok(None);
    }

    let relay_rtt = {
        let r = existing.live_rtt_ms();
        (r > 0).then_some(r)
    };
    let direct_rtt = {
        let r = direct_client.live_rtt_ms();
        (r > 0).then_some(r)
    };
    if !kuku_remote::cloud::should_accept_silent_p2p_upgrade(
        existing.transport_kind,
        relay_rtt,
        direct_rtt,
    ) {
        kuku_proto::record_diag(
            kuku_proto::DiagLevel::Info,
            "net.p2p",
            &format!(
                "silent_upgrade rejected due to degraded P2P RTT target={clean_hid} prev_kind={:?} relay_rtt={:?}ms direct_rtt={:?}ms",
                existing.transport_kind, relay_rtt, direct_rtt
            ),
        );
        direct_client.disconnect();
        record_silent_upgrade_failure(&state, clean_hid);
        return Ok(None);
    }

    let require_initial_frame =
        existing.is_stream_subscribed() || existing.frames.has_decodable_initial_frame();
    // Pre-subscribe stream & verify a real decodable initial IDR/video frame arrives BEFORE cutting
    // over so media-blackholed Direct-P2P paths never kill a working Relay stream!
    direct_client.clone_stream_state_from(&existing).await;
    if require_initial_frame
        && !direct_client
            .wait_for_initial_video_frame(std::time::Duration::from_millis(950))
            .await
    {
        mark_direct_p2p_media_blackholed(clean_hid);
        direct_client.disconnect();
        record_silent_upgrade_failure(&state, clean_hid);
        return Ok(None);
    }

    let view = build_connected_host_view(
        &direct_client,
        direct_client.addr.clone(),
        direct_client.is_connected(),
        TransportPathKind::DirectP2p,
        direct_client.cached_policy(),
    );

    let mut swapped = false;
    if let Ok(mut map) = state.clients.lock()
        && map
            .get(clean_hid)
            .is_some_and(|cur| Arc::ptr_eq(cur, &existing) && cur.is_connected())
        {
            map.insert(clean_hid.to_owned(), Arc::clone(&direct_client));
            swapped = true;
        }
    if swapped {
        state.clear_handoff_grace(clean_hid);
        spawn_client_control_event_forwarder(&app, &direct_client);
        state.record_authorized_session_lease(
            &direct_client,
            Some(direct_client.addr.clone()),
            Some(probe_node),
            None,
            None,
        );
        state.clear_silent_upgrade_backoff(clean_hid);
        let prev_kind = existing.transport_kind;
        existing.disconnect();
        spawn_port_mapping_reconcile_and_disconnect_watch(&app, &direct_client);
        emit_hosts_transport_updated(&app, &direct_client, Some(prev_kind));
        Ok(Some(view))
    } else {
        direct_client.disconnect();
        Ok(None)
    }
}

fn rpc_msg_to_remote_update_dto(
    host_id: &str,
    msg: kuku_proto::KrpRpcMessage,
) -> Result<RemoteHostUpdateStatusDto, String> {
    match msg {
        kuku_proto::KrpRpcMessage::RemoteSelfUpdateStatus {
            current_version,
            latest_version,
            update_mode,
            stage,
            percent,
            file_size_bytes,
            changelog,
            detail,
        } => Ok(RemoteHostUpdateStatusDto {
            host_id: host_id.to_owned(),
            current_version,
            latest_version,
            update_mode,
            stage,
            percent,
            file_size_bytes,
            changelog,
            detail,
        }),
        kuku_proto::KrpRpcMessage::HostUpdatingHandoff { new_version, .. } => {
            Ok(RemoteHostUpdateStatusDto {
                host_id: host_id.to_owned(),
                current_version: String::new(),
                latest_version: Some(new_version),
                update_mode: "core_silent".to_owned(),
                stage: "handoff_ready".to_owned(),
                percent: 100,
                file_size_bytes: 0,
                changelog: None,
                detail: "Host restarting for update".to_owned(),
            })
        }
        kuku_proto::KrpRpcMessage::ActionOk { action: _, detail } => Ok(RemoteHostUpdateStatusDto {
            host_id: host_id.to_owned(),
            current_version: String::new(),
            latest_version: None,
            update_mode: "none".to_owned(),
            stage: "applied".to_owned(),
            percent: 100,
            file_size_bytes: 0,
            changelog: None,
            detail,
        }),
        kuku_proto::KrpRpcMessage::Error { code, message } => Err(format!("{code}: {message}")),
        other => Err(format!("unexpected remote OTA response: {other:?}")),
    }
}

#[tauri::command]
pub async fn check_remote_host_update(
    host_id: String,
    state: State<'_, RemoteAppState>,
) -> Result<RemoteHostUpdateStatusDto, String> {
    Box::pin(check_remote_host_update_inner(host_id, state)).await
}

async fn check_remote_host_update_inner(
    host_id: String,
    state: State<'_, RemoteAppState>,
) -> Result<RemoteHostUpdateStatusDto, String> {
    let clean_hid = host_id.trim();
    if clean_hid.is_empty() {
        return Err("host_id is required".into());
    }
    let client = get_client(&state, clean_hid)?;
    let msg = client.check_remote_self_update().await?;
    rpc_msg_to_remote_update_dto(clean_hid, msg)
}

#[tauri::command]
pub async fn trigger_remote_host_update(
    host_id: String,
    target_version: Option<String>,
    allow_restart: Option<bool>,
    state: State<'_, RemoteAppState>,
) -> Result<RemoteHostUpdateStatusDto, String> {
    Box::pin(trigger_remote_host_update_inner(
        host_id,
        target_version,
        allow_restart,
        state,
    ))
    .await
}

async fn trigger_remote_host_update_inner(
    host_id: String,
    target_version: Option<String>,
    allow_restart: Option<bool>,
    state: State<'_, RemoteAppState>,
) -> Result<RemoteHostUpdateStatusDto, String> {
    let clean_hid = host_id.trim();
    if clean_hid.is_empty() {
        return Err("host_id is required".into());
    }
    let client = get_client(&state, clean_hid)?;
    let msg = client
        .trigger_remote_self_update(target_version, allow_restart.unwrap_or(true))
        .await?;
    rpc_msg_to_remote_update_dto(clean_hid, msg)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn handoff_reconnect_host(
    host_id: String,
    preferred_endpoints: Vec<String>,
    handoff_token: String,
    host_name: Option<String>,
    platform: Option<String>,
    pin: Option<String>,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<ConnectedHostView, String> {
    Box::pin(handoff_reconnect_host_inner(
        host_id,
        preferred_endpoints,
        handoff_token,
        host_name,
        platform,
        pin,
        state,
        app,
    ))
    .await
}

#[allow(clippy::too_many_arguments)]
async fn handoff_reconnect_host_inner(
    host_id: String,
    preferred_endpoints: Vec<String>,
    handoff_token: String,
    host_name: Option<String>,
    platform: Option<String>,
    pin: Option<String>,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<ConnectedHostView, String> {
    let clean_hid = host_id.trim().to_owned();
    if clean_hid.is_empty() {
        return Err("host_id is required".into());
    }
    if clean_hid == state.device_id {
        return Err("不能远程连接本机自身（已自动拦截自连死循环）".into());
    }

    let conn_lock = state.connect_lock_for(&clean_hid);
    let _conn_guard = conn_lock.lock().await;

    let existing_opt = state
        .clients
        .lock()
        .ok()
        .and_then(|m| m.get(&clean_hid).cloned());
    if let Some(ref existing) = existing_opt
        && existing.is_connected()
        && !existing.is_handoff_in_progress()
        && !state.is_host_in_handoff_grace(&clean_hid)
    {
        return Ok(build_connected_host_view(
            existing,
            existing.addr.clone(),
            true,
            existing.transport_kind,
            existing.cached_policy(),
        ));
    }

    let grace_opt = state.lookup_handoff_grace(&clean_hid);
    let prev_for_clone = existing_opt.or_else(|| grace_opt.as_ref().and_then(|g| g.prev_client.clone()));
    let effective_handoff_token = {
        let trimmed = handoff_token.trim();
        if !trimmed.is_empty() {
            trimmed.to_owned()
        } else {
            grace_opt
                .as_ref()
                .map(|g| g.handoff_token.trim().to_owned())
                .unwrap_or_default()
        }
    };

    ensure_active_cloud_lease_synced(&state);
    let lease_opt = state.lookup_authorized_session_lease(&clean_hid);
    let mut pin_opt = pin
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .or_else(|| lease_opt.as_ref().and_then(|l| state.unseal_lease_pin(l)))
        .or_else(|| {
            state.bookmarks.read().ok().and_then(|bms| {
                bms.iter()
                    .find(|b| b.host_id == clean_hid)
                    .and_then(|b| b.security_pin.clone())
            })
        });

    let (cloud_url_opt, token_opt, acc_uid_opt, account_lease_opt) = state
        .account
        .read()
        .map(|a| {
            (
                a.cloud_url.clone(),
                a.access_token.clone(),
                a.lease.as_ref().map(|l| l.user_id.clone()),
                a.lease.clone(),
            )
        })
        .unwrap_or((None, None, None, None));

    let chosen_sh = resolve_preferred_self_hosted_relay(&state, None);
    let effective_uid = acc_uid_opt.or_else(|| {
        chosen_sh
            .as_ref()
            .filter(|_| cloud_url_opt.is_none())
            .map(|sh| kuku_proto::private_node_scope_id(sh.access_token.as_deref()))
    });

    let mut direct_candidates: Vec<String> = Vec::new();
    let mut seen_eps: HashSet<String> = HashSet::new();
    let mut push_direct_ep = |raw: &str| {
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("relay://")
            || trimmed.starts_with("ws://")
            || trimmed.starts_with("wss://")
        {
            return;
        }
        let formatted = format_host_port(trimmed, kuku_proto::DEFAULT_KRP_PORT);
        if seen_eps.insert(formatted.clone()) {
            direct_candidates.push(formatted);
        }
    };
    for ep in &preferred_endpoints {
        push_direct_ep(ep);
    }
    if let Some(ref grace) = grace_opt {
        for ep in &grace.preferred_endpoints {
            push_direct_ep(ep);
        }
    }
    if let Some(ref prev) = prev_for_clone {
        push_direct_ep(&prev.addr);
    }
    if let Some(ref lease) = lease_opt {
        if let Some(ref addr) = lease.direct_addr {
            push_direct_ep(addr);
        }
        if let Some(ref mn) = lease.mesh_node {
            for ep in mn.lan_addrs.iter().chain(mn.wan_addrs.iter()) {
                push_direct_ep(ep);
            }
        }
    }
    if let Ok(bms) = state.bookmarks.read()
        && let Some(bm) = bms.iter().find(|b| b.host_id == clean_hid)
    {
        push_direct_ep(&bm.addr);
    }

    let local_client_name = crate::resolve_local_device_name(&state.data_dir);
    let mut direct_winner: Option<Arc<KrpRemoteClient>> = None;
    let mut last_direct_err: Option<String> = None;

    if !direct_candidates.is_empty() {
        let mut set = tokio::task::JoinSet::new();
        for ep in &direct_candidates {
            let ep_c = ep.clone();
            let hid_c = clean_hid.clone();
            let self_id_c = state.device_id.clone();
            let cname_c = local_client_name.clone();
            let pin_c = pin_opt.clone();
            let tok_c = token_opt.clone();
            let uid_c = effective_uid.clone();
            let lease_c = account_lease_opt.clone();
            let htok_c = (!effective_handoff_token.is_empty()).then(|| effective_handoff_token.clone());
            set.spawn(async move {
                KrpRemoteClient::connect_probe_with_handoff(
                    &ep_c,
                    Some(&hid_c),
                    &self_id_c,
                    &cname_c,
                    pin_c.as_deref(),
                    tok_c.as_deref(),
                    uid_c.as_deref(),
                    lease_c.as_ref(),
                    false,
                    htok_c.as_deref(),
                    2,
                )
                .await
            });
        }
        while let Some(res) = set.join_next().await {
            match res {
                Ok(Ok(cli)) => {
                    if cli.host_id == clean_hid {
                        direct_winner = Some(cli);
                        set.abort_all();
                        break;
                    }
                    cli.disconnect();
                }
                Ok(Err(err)) => {
                    last_direct_err = Some(err.to_string());
                }
                Err(join_err) => {
                    last_direct_err = Some(join_err.to_string());
                }
            }
        }
    }

    let mut resolved_node_opt: Option<MeshNodeSummary> = None;
    let client = if let Some(cli) = direct_winner {
        cli
    } else {
        let cloud_client = cloud_url_opt
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(CloudClient::new);
        let mut fresh_node: Option<MeshNodeSummary> = None;
        if let (Some(cc), Some(tok)) = (
            cloud_client.as_ref(),
            token_opt.as_deref().filter(|s| !s.trim().is_empty()),
        ) && let Ok(Ok(nodes)) =
            tokio::time::timeout(std::time::Duration::from_millis(2_000), cc.list_nodes(tok)).await
        {
            fresh_node = nodes.into_iter().find(|n| n.device_id == clean_hid);
        }
        if fresh_node.is_none()
            && let Some(ref sh) = chosen_sh
            && let Ok(Ok(peers)) = tokio::time::timeout(
                std::time::Duration::from_millis(1_500),
                list_private_node_peers(&sh.ws_url, sh.access_token.as_deref()),
            )
            .await
        {
            fresh_node = peers.into_iter().find(|n| n.device_id == clean_hid);
        }

        if cloud_client.is_some() || chosen_sh.is_some() {
            let probe_node = fresh_node
                .or_else(|| lease_opt.as_ref().and_then(|l| l.mesh_node.clone()))
                .unwrap_or_else(|| MeshNodeSummary {
                    device_id: clean_hid.clone(),
                    user_id: effective_uid.clone().unwrap_or_default(),
                    display_name: host_name
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .or_else(|| lease_opt.as_ref().map(|l| l.host_name.clone()))
                        .unwrap_or_else(|| clean_hid.clone()),
                    os_platform: platform
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .or_else(|| lease_opt.as_ref().map(|l| l.host_platform.clone()))
                        .unwrap_or_else(|| "windows".to_owned()),
                    node_kind: RemoteNodeKind::WindowsDesktop,
                    apk_flavor: None,
                    public_key_hex: lease_opt
                        .as_ref()
                        .and_then(|l| l.host_identity_pubkey_hex.clone()),
                    online: true,
                    krp_port: kuku_proto::DEFAULT_KRP_PORT,
                    lan_addrs: direct_candidates.clone(),
                    wan_addrs: Vec::new(),
                    wol_enabled: false,
                    wol_macs: Vec::new(),
                    wol_broadcast_addrs: Vec::new(),
                    requires_pin: pin_opt.is_some(),
                    targets: prev_for_clone
                        .as_ref()
                        .map(|c| c.cached_targets())
                        .unwrap_or_default(),
                    last_seen_ms: 0,
                    ext: kuku_proto::KrpExtBag::new(),
                });
            resolved_node_opt = Some(probe_node.clone());
            match core_smart_connect(
                cloud_client.as_ref(),
                token_opt.as_deref(),
                effective_uid.as_deref(),
                &state.device_id,
                &local_client_name,
                current_os_label(),
                &probe_node,
                pin_opt.clone(),
                chosen_sh.as_ref(),
                None,
            )
            .await
            {
                Ok((cli, _)) => cli,
                Err(mesh_err) => {
                    if let Some(ref mut p) = pin_opt {
                        kuku_remote::zeroize_string(p);
                    }
                    if mesh_err.starts_with(SELF_HOSTED_FALLBACK_CONSENT_PREFIX) {
                        return Err(mesh_err);
                    }
                    return Err(last_direct_err
                        .map(|d| format!("{d}; mesh fallback: {mesh_err}"))
                        .unwrap_or(mesh_err));
                }
            }
        } else if let Some(lan_addr) =
            kuku_remote::discovery::probe_lan_peer_instant(&clean_hid, &[], 500).await
        {
            let htok_opt =
                (!effective_handoff_token.is_empty()).then_some(effective_handoff_token.as_str());
            match KrpRemoteClient::connect_probe_with_handoff(
                &lan_addr,
                Some(&clean_hid),
                &state.device_id,
                &local_client_name,
                pin_opt.as_deref(),
                token_opt.as_deref(),
                effective_uid.as_deref(),
                account_lease_opt.as_ref(),
                false,
                htok_opt,
                2,
            )
            .await
            {
                Ok(cli) => cli,
                Err(err) => {
                    if let Some(ref mut p) = pin_opt {
                        kuku_remote::zeroize_string(p);
                    }
                    return Err(err.to_string());
                }
            }
        } else {
            if let Some(ref mut p) = pin_opt {
                kuku_remote::zeroize_string(p);
            }
            return Err(last_direct_err
                .unwrap_or_else(|| "handoff reconnect failed: host unreachable".into()));
        }
    };

    if client.host_id != clean_hid {
        client.disconnect();
        if let Some(ref mut p) = pin_opt {
            kuku_remote::zeroize_string(p);
        }
        return Err(format!(
            "handoff reconnect mismatch: expected '{clean_hid}', got '{}'",
            client.host_id
        ));
    }

    let expected_pk = state
        .bookmarks
        .read()
        .ok()
        .and_then(|bms| {
            bms.iter()
                .find(|b| b.host_id == clean_hid)
                .and_then(|b| b.host_identity_pubkey_hex.clone())
        })
        .or_else(|| {
            lease_opt
                .as_ref()
                .and_then(|l| l.host_identity_pubkey_hex.clone())
        });
    if let Some(ref expected) = expected_pk
        && let Err(err) = client.verify_pinned_host_identity(expected)
    {
        client.disconnect();
        if let Some(ref mut p) = pin_opt {
            kuku_remote::zeroize_string(p);
        }
        return Err(err);
    }

    if let Some(ref prev) = prev_for_clone {
        client.clone_stream_state_from(prev).await;
    }

    let direct_addr_opt = (!client.addr.starts_with("relay://")
        && !client.addr.starts_with("ws://")
        && !client.addr.starts_with("wss://"))
    .then(|| client.addr.clone());
    state.record_authorized_session_lease(
        &client,
        direct_addr_opt,
        resolved_node_opt,
        None,
        pin_opt.as_deref(),
    );
    if let Some(ref mut p) = pin_opt {
        kuku_remote::zeroize_string(p);
    }
    state.clear_silent_upgrade_backoff(&clean_hid);
    install_connected_client(&state, &app, &client);

    Ok(build_connected_host_view(
        &client,
        client.addr.clone(),
        client.is_connected(),
        client.transport_kind,
        client.cached_policy(),
    ))
}

#[tauri::command]
pub fn request_remote_keyframe(
    host_id: String,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    let client = get_client(&state, &host_id)?;
    client.request_keyframe()
}

#[tauri::command]
pub fn send_remote_video_ack(
    host_id: String,
    acked_seq: u32,
    render_delay_ms: u16,
    rx_kbps: u32,
    jitter_ms: u16,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    let client = get_client(&state, &host_id)?;
    client.send_video_ack(kuku_proto::VideoFrameAck {
        acked_seq,
        flags: 0,
        render_delay_ms,
        rx_kbps_div8: (rx_kbps / 8).min(u32::from(u16::MAX)) as u16,
        jitter_ms,
    })
}

#[tauri::command]
pub fn get_remote_frame_ws_port(state: State<'_, RemoteAppState>) -> u16 {
    let existing = state
        .frame_ws_port
        .load(std::sync::atomic::Ordering::SeqCst);
    if existing != 0 {
        return existing;
    }
    let port = crate::frame_ws::spawn_frame_ws_server(
        Arc::clone(&state.clients),
        state.frame_ws_tickets.clone(),
    );
    if port != 0 {
        state
            .frame_ws_port
            .store(port, std::sync::atomic::Ordering::SeqCst);
    }
    port
}

/// Zero-copy raw `[width_le, height_le, seq_le, rgba...]` IPC delivery to WebGL/Canvas viewport.
#[tauri::command]
pub fn poll_remote_frame(
    host_id: String,
    last_seq: u32,
    state: State<'_, RemoteAppState>,
) -> tauri::ipc::Response {
    let bytes = get_client(&state, &host_id)
        .map(|c| {
            let (pkt, needs_kf) = c.frames.encode_live_packet_with_pli(last_seq);
            if needs_kf && c.is_stream_subscribed() {
                let _ = c.request_keyframe();
            }
            pkt
        })
        .unwrap_or_default();
    tauri::ipc::Response::new(bytes)
}

#[tauri::command]
pub fn send_remote_multitouch(
    host_id: String,
    slots: Vec<TouchSlotCommand>,
    normalized: bool,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    let client = get_client(&state, &host_id)?;
    client.send_multitouch(&slots, normalized)
}

#[tauri::command]
pub fn send_remote_pointer(
    host_id: String,
    relative: bool,
    buttons: u8,
    x_or_dx: i32,
    y_or_dy: i32,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    let client = get_client(&state, &host_id)?;
    client.send_pointer_mouse(relative, buttons, x_or_dx, y_or_dy)
}

#[tauri::command]
pub fn send_remote_wheel(
    host_id: String,
    line_units: bool,
    dx: f32,
    dy: f32,
    phase_flags: Option<u8>,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    let client = get_client(&state, &host_id)?;
    client.send_wheel_scroll_with_phase(line_units, dx, dy, phase_flags.unwrap_or(0))
}

#[tauri::command]
pub fn send_remote_trackpad_gesture(
    host_id: String,
    kind: String,
    phase: Option<String>,
    value: Option<f32>,
    aux_value: Option<f32>,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    let parsed_kind = kuku_proto::TrackpadGestureKind::from_str_name(&kind)
        .ok_or_else(|| format!("unsupported trackpad gesture kind '{kind}'"))?;
    let parsed_phase = phase
        .as_deref()
        .and_then(kuku_proto::TrackpadGesturePhase::from_str_name)
        .unwrap_or(kuku_proto::TrackpadGesturePhase::None);
    let client = get_client(&state, &host_id)?;
    client.send_trackpad_gesture(
        parsed_kind,
        parsed_phase,
        value.unwrap_or(0.0),
        aux_value.unwrap_or(0.0),
    )
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub fn send_remote_gamepad(
    host_id: String,
    buttons: u32,
    lx: i16,
    ly: i16,
    rx: i16,
    ry: i16,
    lt: u16,
    rt: u16,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    let client = get_client(&state, &host_id)?;
    client.send_gamepad(buttons, lx, ly, rx, ry, lt, rt)
}

pub(crate) fn parse_stream_quality_preset_arg(
    preset: &str,
    max_height_px: Option<u32>,
) -> (kuku_proto::StreamQualityPreset, Option<u32>) {
    let (parsed, implied_height) = match preset.trim().to_ascii_lowercase().as_str() {
        "original" | "lossless" | "native" => (kuku_proto::StreamQualityPreset::Original, None),
        "p4k" => (kuku_proto::StreamQualityPreset::Ultra, Some(2160)),
        "p2k" => (kuku_proto::StreamQualityPreset::Ultra, Some(1440)),
        "ultra" => (kuku_proto::StreamQualityPreset::Ultra, None),
        "p1080" | "balanced" => (kuku_proto::StreamQualityPreset::Balanced, Some(1080)),
        "p720" | "smooth" | "low" | "ultra_low" => {
            (kuku_proto::StreamQualityPreset::Smooth, Some(720))
        }
        _ => (kuku_proto::StreamQualityPreset::Auto, None),
    };
    let eff_height = max_height_px
        .filter(|&h| h > 0)
        .or(implied_height)
        .map(|h| h.clamp(720, 4320));
    (parsed, eff_height)
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn set_remote_stream_quality(
    host_id: String,
    target_id: String,
    preset: String,
    max_fps: Option<u32>,
    max_height_px: Option<u32>,
    bitrate_kbps: Option<u32>,
    dynamic_fps: Option<bool>,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    Box::pin(set_remote_stream_quality_inner(
        host_id,
        target_id,
        preset,
        max_fps,
        max_height_px,
        bitrate_kbps,
        dynamic_fps,
        state,
    ))
    .await
}

#[allow(clippy::too_many_arguments)]
async fn set_remote_stream_quality_inner(
    host_id: String,
    target_id: String,
    preset: String,
    max_fps: Option<u32>,
    max_height_px: Option<u32>,
    bitrate_kbps: Option<u32>,
    dynamic_fps: Option<bool>,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    let client = get_client(&state, &host_id)?;
    let (parsed, eff_height) = parse_stream_quality_preset_arg(&preset, max_height_px);
    client
        .set_stream_quality_ex(
            &target_id,
            parsed,
            max_fps,
            eff_height,
            bitrate_kbps,
            dynamic_fps,
        )
        .await
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct RemoteDisplayModesView {
    pub target_id: String,
    pub current: (u32, u32),
    pub original: (u32, u32),
    pub modes: Vec<kuku_proto::DisplayResolutionOption>,
    pub current_hi_dpi: bool,
    pub supports_hi_dpi: bool,
    pub current_scale_percent: Option<u32>,
    pub recommended_scale_percent: Option<u32>,
    pub scale_options: Vec<u32>,
}

#[tauri::command]
pub async fn list_remote_display_modes(
    host_id: String,
    target_id: String,
    state: State<'_, RemoteAppState>,
) -> Result<RemoteDisplayModesView, String> {
    let client = get_client(&state, &host_id)?;
    let snap = client.list_display_modes(&target_id).await?;
    Ok(RemoteDisplayModesView {
        target_id,
        current: snap.current,
        original: snap.original,
        modes: snap.modes,
        current_hi_dpi: snap.current_hi_dpi,
        supports_hi_dpi: snap.supports_hi_dpi,
        current_scale_percent: snap.current_scale_percent,
        recommended_scale_percent: snap.recommended_scale_percent,
        scale_options: snap.scale_options,
    })
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn set_remote_display_resolution(
    host_id: String,
    target_id: String,
    width: u32,
    height: u32,
    hi_dpi: Option<bool>,
    permanent: Option<bool>,
    scale_percent: Option<u32>,
    state: State<'_, RemoteAppState>,
) -> Result<String, String> {
    let client = get_client(&state, &host_id)?;
    client
        .set_display_resolution_with_options(
            &target_id,
            width,
            height,
            hi_dpi,
            permanent.unwrap_or(false),
            scale_percent,
        )
        .await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn create_remote_virtual_display(
    host_id: String,
    width: u32,
    height: u32,
    refresh_rate: Option<u32>,
    hi_dpi: Option<bool>,
    name: Option<String>,
    scale_percent: Option<u32>,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<Vec<RemoteTargetSummary>, String> {
    Box::pin(async move {
        let client = get_client(&state, &host_id)?;
        let before_ids: HashSet<String> = client
            .cached_targets()
            .into_iter()
            .map(|t| t.id)
            .collect();
        let default_hi_dpi = {
            let hp = client.host_platform.to_ascii_lowercase();
            hp.contains("mac") || hp.contains("darwin") || cfg!(any(target_os = "macos", target_os = "ios", target_os = "android"))
        };
        let targets = client
            .create_virtual_display_with_scale(
                width,
                height,
                refresh_rate.unwrap_or(60),
                hi_dpi.unwrap_or(default_hi_dpi),
                name,
                scale_percent,
            )
            .await?;
        let refreshed = if targets.is_empty() {
            client.refresh_targets().await.unwrap_or(targets)
        } else {
            targets
        };
        let created_target_id = refreshed
            .iter()
            .find(|t| !before_ids.contains(&t.id))
            .or_else(|| {
                refreshed
                    .iter()
                    .rev()
                    .find(|t| t.capabilities.desktop.as_ref().is_some_and(|d| d.is_virtual))
            })
            .map(|t| t.id.clone());
        if let Some(ref vid) = created_target_id {
            state.record_created_virtual_display(&host_id, vid);
        }
        let _ = app.emit(
            "connected-hosts-updated",
            serde_json::json!({
                "host_id": host_id,
                "created_target_id": created_target_id,
                "targets": refreshed,
            }),
        );
        Ok(refreshed)
    })
    .await
}

#[tauri::command]
pub async fn remove_remote_virtual_display(
    host_id: String,
    target_id: String,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<Vec<RemoteTargetSummary>, String> {
    let client = get_client(&state, &host_id)?;
    let refreshed = client.remove_virtual_display(&target_id).await?;
    state.untrack_created_virtual_display(&host_id, &target_id);
    let _ = app.emit(
        "connected-hosts-updated",
        serde_json::json!({
            "host_id": host_id,
            "targets": refreshed,
        }),
    );
    Ok(refreshed)
}

#[tauri::command]
pub async fn send_remote_key_combo(
    host_id: String,
    target_id: String,
    combo: String,
    state: State<'_, RemoteAppState>,
) -> Result<String, String> {
    let client = get_client(&state, &host_id)?;
    client.send_key_combo(&target_id, &combo).await
}

#[tauri::command]
pub async fn submit_pending_connect_auth(
    attempt_id: Option<String>,
    host_id: Option<String>,
    mut security_pin: String,
    trust_device: Option<bool>,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    Box::pin(async move {
        state.stage_pending_auth_pin(attempt_id.as_deref(), host_id.as_deref(), &security_pin);
        let res = kuku_remote::submit_pending_auth(
            attempt_id.as_deref(),
            host_id.as_deref(),
            &security_pin,
            trust_device,
        )
        .await;
        kuku_remote::zeroize_string(&mut security_pin);
        res
    })
    .await
}

#[tauri::command]
pub fn cancel_pending_connect_auth(
    attempt_id: Option<String>,
    host_id: Option<String>,
) -> Result<(), String> {
    let _ = kuku_remote::cancel_pending_auth(attempt_id.as_deref(), host_id.as_deref());
    Ok(())
}

#[tauri::command]
pub fn set_native_pointer_lock(
    window: tauri::WebviewWindow,
    locked: bool,
    fix_x_pct: Option<f64>,
    fix_y_pct: Option<f64>,
) -> Result<bool, String> {
    crate::pointer_lock::set_pointer_lock(
        &window,
        locked,
        fix_x_pct.unwrap_or(0.5),
        fix_y_pct.unwrap_or(0.5),
    )
}

#[tauri::command]
pub fn set_native_system_key_capture(
    window: tauri::WebviewWindow,
    enabled: bool,
) -> Result<bool, String> {
    crate::system_key_hook::set_system_key_capture(&window, enabled)
}

#[tauri::command]
pub fn set_native_trackpad_capture(
    window: tauri::WebviewWindow,
    enabled: bool,
) -> Result<bool, String> {
    crate::system_key_hook::set_trackpad_capture(&window, enabled)
}

#[tauri::command]
pub async fn set_window_fullscreen(
    window: tauri::WebviewWindow,
    fullscreen: bool,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        if fullscreen {
            if window.is_fullscreen().unwrap_or(false) {
                return Ok(());
            }
            crate::macos_set_borderless_fullscreen(&window, true)?;
        } else {
            if crate::macos_is_borderless_fullscreen(&window) {
                crate::macos_set_borderless_fullscreen(&window, false)?;
            }
            if window.is_fullscreen().unwrap_or(false) {
                window.set_fullscreen(false).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }
    #[cfg(all(not(any(target_os = "android", target_os = "ios")), not(target_os = "macos")))]
    {
        window
            .set_fullscreen(fullscreen)
            .map_err(|e| e.to_string())?;
        #[cfg(target_os = "windows")]
        if !crate::pointer_lock::is_pointer_locked() {
            let _ = window.set_cursor_visible(true);
            let _ = window.set_focus();
        }
        Ok(())
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (window, fullscreen);
        Ok(())
    }
}

#[tauri::command]
pub async fn get_window_fullscreen(window: tauri::WebviewWindow) -> Result<bool, String> {
    #[cfg(target_os = "macos")]
    {
        Ok(window.is_fullscreen().unwrap_or(false)
            || crate::macos_is_borderless_fullscreen(&window))
    }
    #[cfg(all(not(any(target_os = "android", target_os = "ios")), not(target_os = "macos")))]
    {
        window.is_fullscreen().map_err(|e| e.to_string())
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = window;
        Ok(false)
    }
}

fn resolve_client_and_target(
    state: &RemoteAppState,
    host_id: Option<&str>,
    target_id: Option<&str>,
) -> Result<(Arc<KrpRemoteClient>, String), String> {
    let requested_host = host_id.map(str::trim).filter(|s| !s.is_empty());
    let requested_target = target_id.map(str::trim).filter(|s| !s.is_empty());

    let client = if let Some(hid) = requested_host {
        get_client(state, hid)?
    } else {
        let connected: Vec<Arc<KrpRemoteClient>> = {
            let mut map = state
                .clients
                .lock()
                .map_err(|_| "clients lock poisoned".to_owned())?;
            map.retain(|_, c| c.is_connected());
            map.values().cloned().collect()
        };
        if connected.is_empty() {
            return Err("no remote host is currently connected".to_owned());
        }
        if connected.len() == 1 {
            Arc::clone(&connected[0])
        } else if let Some(tid) = requested_target
            && let Some(found) = connected
                .iter()
                .find(|c| c.cached_targets().iter().any(|t| t.id == tid))
        {
            Arc::clone(found)
        } else if let Some(main_hid) = state
            .active_window_streams
            .lock()
            .ok()
            .and_then(|ws| ws.get("main").cloned())
            && let Some(found) = connected.iter().find(|c| c.host_id == main_hid)
        {
            Arc::clone(found)
        } else {
            Arc::clone(&connected[0])
        }
    };

    let resolved_target = requested_target
        .map(str::to_owned)
        .or_else(|| client.cached_targets().into_iter().next().map(|t| t.id))
        .unwrap_or_else(|| "primary".to_owned());
    Ok((client, resolved_target))
}

#[tauri::command]
pub async fn set_remote_cursor_capture(
    host_id: String,
    target_id: String,
    capture_cursor: bool,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    Box::pin(async move {
        let client = get_client(&state, &host_id)?;
        client.set_cursor_capture(&target_id, capture_cursor).await
    })
    .await
}

#[tauri::command]
pub async fn set_remote_host_cursor_hidden(
    host_id: Option<String>,
    target_id: Option<String>,
    hidden: bool,
    state: State<'_, RemoteAppState>,
) -> Result<String, String> {
    Box::pin(async move {
        let (client, tid) =
            resolve_client_and_target(&state, host_id.as_deref(), target_id.as_deref())?;
        client.set_host_cursor_hidden(&tid, hidden).await
    })
    .await
}

#[tauri::command]
pub async fn release_remote_modifiers(
    host_id: String,
    target_id: String,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    Box::pin(async move {
        let client = get_client(&state, &host_id)?;
        client.release_all_modifiers_and_inputs(&target_id).await
    })
    .await
}

#[tauri::command]
pub async fn set_remote_auto_clipboard(
    host_id: String,
    enabled: bool,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    let client = get_client(&state, &host_id)?;
    client.set_auto_clipboard(enabled).await
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct RemoteSessionLiveMeta {
    pub cursor_css: String,
    pub cursor_visible: bool,
    pub clipboard_seq: u64,
    pub clipboard_text: Option<String>,
    pub live_rtt_ms: u32,
    pub udp_active: bool,
    pub transport_kind: TransportPathKind,
    pub addr: String,
    #[serde(default)]
    pub is_lan: bool,
    pub direct_network: Option<kuku_remote::DirectNetwork>,
    pub effective_encryption_mode: kuku_proto::DirectCipherMode,
    pub local_nic_hash: u64,
    pub capture_ms: f32,
    pub encode_ms: f32,
    pub pacer_ms: f32,
    pub decode_ms: f32,
    pub fec_active: bool,
    pub fec_recovered: u64,
    pub quality_tier: u8,
    pub session_state: String,
    #[serde(default)]
    pub targets_hash: u64,
    #[serde(default)]
    pub latest_frame_seq: u64,
}

fn compute_targets_topology_hash(targets: &[RemoteTargetSummary]) -> u64 {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut h = FNV_OFFSET ^ (targets.len() as u64);
    let mut mix = |v: u64| {
        h ^= v;
        h = h.wrapping_mul(FNV_PRIME);
    };
    for t in targets {
        for &b in t.id.as_bytes() {
            mix(u64::from(b));
        }
        for &b in t.status.as_bytes() {
            mix(u64::from(b));
        }
        mix(u64::from(t.resolution.0));
        mix(u64::from(t.resolution.1));
        mix(u64::from(t.refresh_rate));
    }
    // Fit within IEEE-754 53-bit exact safe integer range for JS `number` comparison (`!==`).
    (h & 0x001F_FFFF_FFFF_FFFF).max(1)
}

#[tauri::command]
pub fn poll_remote_live_meta(
    host_id: String,
    since_clipboard_seq: u64,
    app: AppHandle,
    state: State<'_, RemoteAppState>,
) -> Result<RemoteSessionLiveMeta, String> {
    let client = get_client(&state, &host_id)?;
    if !client.is_connected() {
        evict_kicked_remote_hosts(&state, &app);
        return Err("REMOTE_HOST_DISCONNECTED".into());
    }
    let cur = client.latest_cursor_shape();
    let clip = client.pushed_clipboard_since(since_clipboard_seq);
    let telem = client.pipeline_telemetry();
    let targets_hash = compute_targets_topology_hash(&client.cached_targets());
    let latest_frame_seq = if client.frames.has_decodable_initial_frame() {
        u64::from(client.frames.latest_seq().unwrap_or(0))
    } else {
        0
    };
    let session_state = if telem.degraded {
        "degraded"
    } else if telem.still_mode {
        "still"
    } else {
        "connected"
    };
    let direct_network = client.direct_network();
    Ok(RemoteSessionLiveMeta {
        cursor_css: cur.shape.as_css_cursor().to_owned(),
        cursor_visible: cur.visible,
        clipboard_seq: clip.as_ref().map(|(s, _)| *s).unwrap_or(since_clipboard_seq),
        clipboard_text: clip.map(|(_, t)| t),
        live_rtt_ms: client.live_rtt_ms(),
        udp_active: client.is_udp_active(),
        transport_kind: client.transport_kind,
        addr: client.addr.clone(),
        is_lan: direct_network.is_some_and(kuku_remote::DirectNetwork::is_lan),
        direct_network,
        effective_encryption_mode: client.effective_encryption_mode,
        local_nic_hash: compute_local_nic_hash_cached(),
        capture_ms: telem.capture_ms,
        encode_ms: telem.encode_ms,
        pacer_ms: telem.pacer_ms,
        decode_ms: telem.decode_ms,
        fec_active: telem.fec_active,
        fec_recovered: telem.fec_recovered,
        quality_tier: telem.quality_tier,
        session_state: session_state.to_owned(),
        targets_hash,
        latest_frame_seq,
    })
}

/// Projects a resolution-independent L3 `InputDomainEvent` (`Tap`, `Joystick`, `CameraLook`, etc.)
/// from `kuku-core` directly onto the remote target's resolution and dispatches it over `ch-input`.
#[tauri::command]
pub fn send_remote_domain_event(
    host_id: String,
    target_id: String,
    event: InputDomainEvent,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    let client = get_client(&state, &host_id)?;
    let res = client
        .cached_targets()
        .into_iter()
        .find(|t| t.id == target_id)
        .map(|t| t.resolution)
        .unwrap_or((1920, 1080));
    let cmd = event.project_to_resolution(res);
    client.send_multitouch(&[cmd], false)
}

#[tauri::command]
pub fn send_remote_nav(
    host_id: String,
    nav: String,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    let client = get_client(&state, &host_id)?;
    let code = match nav.as_str() {
        "back" => NavActionCode::Back,
        "home" => NavActionCode::Home,
        "recents" => NavActionCode::Recents,
        "vol_up" => NavActionCode::VolumeUp,
        "vol_down" => NavActionCode::VolumeDown,
        "rotate" => NavActionCode::RotateScreen,
        "wake" => NavActionCode::WakeScreen,
        "lock" => NavActionCode::LockScreen,
        other => return Err(format!("unknown nav action '{other}'")),
    };
    client.send_nav_action(code)
}

#[tauri::command]
pub fn send_remote_hid_key(
    host_id: String,
    usb_hid_usage: u16,
    pressed: bool,
    modifiers: Option<u8>,
    lock_flags: Option<u8>,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    let client = get_client(&state, &host_id)?;
    client.send_hid_key_with_locks(
        usb_hid_usage,
        pressed,
        modifiers.unwrap_or(0),
        lock_flags.unwrap_or(0),
    )
}

#[tauri::command]
pub fn send_remote_text(
    host_id: String,
    text: String,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    let client = get_client(&state, &host_id)?;
    client.send_text_commit(&text)
}

#[tauri::command]
pub async fn get_remote_clipboard(
    host_id: String,
    target_id: String,
    state: State<'_, RemoteAppState>,
) -> Result<String, String> {
    let client = get_client(&state, &host_id)?;
    client.get_clipboard(&target_id).await
}

#[tauri::command]
pub async fn set_remote_clipboard(
    host_id: String,
    target_id: String,
    text: String,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    let client = get_client(&state, &host_id)?;
    client.set_clipboard(&target_id, &text).await
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RemoteClipboardFileDto {
    pub name: String,
    pub remote_path: String,
    pub size_bytes: u64,
    pub is_dir: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RemoteClipboardBundleDto {
    pub kind: String,
    pub text: String,
    pub files: Vec<RemoteClipboardFileDto>,
    pub seq: u64,
    #[serde(default)]
    pub updated_at_ms: u64,
    #[serde(default)]
    pub age_ms: Option<u64>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct LocalClipboardWriteResult {
    pub written: usize,
    pub seq: u64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SyncRemoteClipboardResult {
    pub staged_paths: Vec<String>,
    pub total_bytes: u64,
    pub seq: u64,
    #[serde(default)]
    pub saved_dir: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct ExpandedDropFile {
    pub local_path: String,
    pub relative_path: String,
    pub file_name: String,
    pub size_bytes: u64,
    #[serde(default)]
    pub is_dir: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RemoteActiveDragDto {
    pub active: bool,
    pub files: Vec<RemoteClipboardFileDto>,
    pub seq: u64,
}

const MAX_DROP_BATCH_FILES: usize = 500;
const MAX_DROP_BATCH_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const MAX_DROP_DIR_DEPTH: usize = 32;
const MAX_CLIPBOARD_SYNC_FILES: usize = 64;
const MAX_CLIPBOARD_SYNC_BYTES: u64 = 200 * 1024 * 1024;
const MAX_CLIPBOARD_CACHE_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
const CLIPBOARD_CACHE_TTL_SECS: u64 = 24 * 60 * 60;

struct SuppressedClipboardEcho {
    seq: u64,
    paths: HashSet<String>,
}

static SUPPRESSED_CLIPBOARD_ECHO: std::sync::LazyLock<
    std::sync::Mutex<Option<SuppressedClipboardEcho>>,
> = std::sync::LazyLock::new(|| std::sync::Mutex::new(None));

fn record_suppressed_clipboard_echo(paths: &[String], seq: u64) {
    if let Ok(mut g) = SUPPRESSED_CLIPBOARD_ECHO.lock() {
        *g = Some(SuppressedClipboardEcho {
            seq,
            paths: paths.iter().cloned().collect(),
        });
    }
}

fn is_suppressed_clipboard_echo(bundle: &crate::desktop_host::LocalClipboardBundle) -> bool {
    let Ok(g) = SUPPRESSED_CLIPBOARD_ECHO.lock() else {
        return false;
    };
    let Some(ref suppressed) = *g else {
        return false;
    };
    if bundle.seq == 0 || bundle.seq != suppressed.seq || bundle.files.is_empty() {
        return false;
    }
    bundle
        .files
        .iter()
        .all(|f| suppressed.paths.contains(&f.local_path))
}

fn is_ignored_folder_junk(name: &str) -> bool {
    matches!(name, ".DS_Store" | "Thumbs.db" | "desktop.ini") || name.starts_with("._")
}

fn expand_local_drop_paths_sync(paths: &[String]) -> Result<Vec<ExpandedDropFile>, String> {
    let mut out = Vec::new();
    let mut total_bytes: u64 = 0;
    let mut seen_files: HashSet<PathBuf> = HashSet::new();
    let mut visited_dirs: HashSet<PathBuf> = HashSet::new();

    for raw in paths {
        if raw.is_empty() {
            continue;
        }
        let root_path = PathBuf::from(raw);
        let sym_meta = std::fs::symlink_metadata(&root_path)
            .map_err(|e| format!("无法读取拖拽路径 {}: {e}", root_path.display()))?;
        let resolved_meta = if sym_meta.file_type().is_symlink() {
            std::fs::metadata(&root_path)
                .map_err(|e| format!("无法解析符号链接 {}: {e}", root_path.display()))?
        } else {
            sym_meta
        };

        if resolved_meta.is_file() {
            let dedup_key = std::fs::canonicalize(&root_path).unwrap_or_else(|_| root_path.clone());
            if !seen_files.insert(dedup_key) {
                continue;
            }
            let size = resolved_meta.len();
            if out.len() >= MAX_DROP_BATCH_FILES {
                return Err(format!(
                    "单次拖拽文件数量超过上限（最多 {MAX_DROP_BATCH_FILES} 个）"
                ));
            }
            total_bytes = total_bytes.saturating_add(size);
            if total_bytes > MAX_DROP_BATCH_BYTES {
                return Err("单次拖拽文件总大小超过上限（最多 4 GiB）".to_owned());
            }
            let file_name = root_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "file".to_owned());
            out.push(ExpandedDropFile {
                local_path: root_path.to_string_lossy().into_owned(),
                relative_path: file_name.clone(),
                file_name,
                size_bytes: size,
                is_dir: false,
            });
        } else if resolved_meta.is_dir() {
            let root_name = root_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "folder".to_owned());
            let mut stack: Vec<(PathBuf, String, usize)> = vec![(root_path, root_name, 0)];
            while let Some((dir_path, rel_prefix, depth)) = stack.pop() {
                let canonical_dir =
                    std::fs::canonicalize(&dir_path).unwrap_or_else(|_| dir_path.clone());
                if !visited_dirs.insert(canonical_dir) {
                    continue;
                }
                let rd = std::fs::read_dir(&dir_path)
                    .map_err(|e| format!("无法读取目录 {}: {e}", dir_path.display()))?;
                let mut entries: Vec<_> = rd.flatten().collect();
                entries.sort_by_key(|e| e.file_name());

                let mut subdirs = Vec::new();
                let mut added_child = false;
                for entry in entries {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if is_ignored_folder_junk(&name) {
                        continue;
                    }
                    let entry_path = entry.path();
                    let Ok(meta) = std::fs::symlink_metadata(&entry_path) else {
                        continue;
                    };
                    if meta.file_type().is_symlink() {
                        continue;
                    }
                    let rel_path = format!("{rel_prefix}/{name}");
                    if meta.is_dir() {
                        if depth < MAX_DROP_DIR_DEPTH {
                            added_child = true;
                            subdirs.push((entry_path, rel_path, depth + 1));
                        }
                    } else if meta.is_file() {
                        let dedup_key =
                            std::fs::canonicalize(&entry_path).unwrap_or_else(|_| entry_path.clone());
                        if !seen_files.insert(dedup_key) {
                            continue;
                        }
                        if out.len() >= MAX_DROP_BATCH_FILES {
                            return Err(format!(
                                "单次拖拽文件数量超过上限（最多 {MAX_DROP_BATCH_FILES} 个）"
                            ));
                        }
                        let size = meta.len();
                        total_bytes = total_bytes.saturating_add(size);
                        if total_bytes > MAX_DROP_BATCH_BYTES {
                            return Err("单次拖拽文件总大小超过上限（最多 4 GiB）".to_owned());
                        }
                        added_child = true;
                        out.push(ExpandedDropFile {
                            local_path: entry_path.to_string_lossy().into_owned(),
                            relative_path: rel_path,
                            file_name: name,
                            size_bytes: size,
                            is_dir: false,
                        });
                    }
                }
                if !added_child {
                    if out.len() >= MAX_DROP_BATCH_FILES {
                        return Err(format!(
                            "单次拖拽文件数量超过上限（最多 {MAX_DROP_BATCH_FILES} 个）"
                        ));
                    }
                    let leaf_name = dir_path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| rel_prefix.clone());
                    out.push(ExpandedDropFile {
                        local_path: dir_path.to_string_lossy().into_owned(),
                        relative_path: rel_prefix,
                        file_name: leaf_name,
                        size_bytes: 0,
                        is_dir: true,
                    });
                }
                // Push subdirectories in reverse sorted order so LIFO stack visits them in alphabetical order.
                for sub in subdirs.into_iter().rev() {
                    stack.push(sub);
                }
            }
        }
    }

    Ok(out)
}

#[tauri::command]
pub async fn expand_local_drop_paths(paths: Vec<String>) -> Result<Vec<ExpandedDropFile>, String> {
    Box::pin(async move {
        tokio::task::spawn_blocking(move || expand_local_drop_paths_sync(&paths))
            .await
            .map_err(|e| e.to_string())?
    })
    .await
}

async fn write_local_clipboard_files_blocking(paths: Vec<String>) -> Result<u64, String> {
    tokio::task::spawn_blocking(move || crate::desktop_host::write_local_clipboard_files(&paths))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn write_local_clipboard_files(
    local_paths: Vec<String>,
) -> Result<LocalClipboardWriteResult, String> {
    Box::pin(async move {
        let cleaned: Vec<String> = local_paths
            .into_iter()
            .map(|p| p.trim().to_owned())
            .filter(|p| !p.is_empty())
            .collect();
        if cleaned.is_empty() {
            return Err("未提供可写入本地剪贴板的文件路径".to_owned());
        }
        let written = cleaned.len();
        let seq = write_local_clipboard_files_blocking(cleaned).await?;
        Ok(LocalClipboardWriteResult { written, seq })
    })
    .await
}

#[tauri::command]
pub async fn get_remote_clipboard_bundle(
    host_id: Option<String>,
    target_id: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<RemoteClipboardBundleDto, String> {
    Box::pin(async move {
        let (client, tid) =
            resolve_client_and_target(&state, host_id.as_deref(), target_id.as_deref())?;
        let bundle = client.get_clipboard_bundle(&tid).await?;
        Ok(RemoteClipboardBundleDto {
            kind: bundle.kind,
            text: bundle.text,
            files: bundle
                .files
                .into_iter()
                .map(|f| RemoteClipboardFileDto {
                    name: f.name,
                    remote_path: f.remote_path,
                    size_bytes: f.size_bytes,
                    is_dir: f.is_dir,
                })
                .collect(),
            seq: bundle.seq,
            updated_at_ms: bundle.updated_at_ms,
            age_ms: bundle.age_ms,
        })
    })
    .await
}

#[tauri::command]
pub async fn stage_remote_clipboard_files(
    host_id: Option<String>,
    target_id: Option<String>,
    remote_paths: Vec<String>,
    state: State<'_, RemoteAppState>,
) -> Result<String, String> {
    Box::pin(async move {
        let (client, tid) =
            resolve_client_and_target(&state, host_id.as_deref(), target_id.as_deref())?;
        client.stage_clipboard_files(&tid, remote_paths).await
    })
    .await
}

fn sanitize_cache_segment(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(64));
    for ch in raw.chars() {
        if out.len() >= 64 {
            break;
        }
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "default".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn sanitize_clipboard_filename(raw_path: &str, idx: usize) -> String {
    let base = raw_path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim()
        .replace('\0', "");
    let mut cleaned: String = base
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control()
            {
                '_'
            } else {
                c
            }
        })
        .collect();
    cleaned = cleaned.trim_matches([' ', '.']).to_owned();
    let upper = cleaned.to_ascii_uppercase();
    let stem_upper = upper.split('.').next().unwrap_or("");
    let is_windows_reserved = matches!(
        stem_upper,
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );
    if cleaned.is_empty() || is_windows_reserved {
        format!("clipboard_file_{idx}")
    } else {
        cleaned
    }
}

fn allocate_unique_clipboard_dest(
    dir: &Path,
    sanitized_name: &str,
    used_names: &mut HashSet<String>,
) -> PathBuf {
    let mut candidate = sanitized_name.to_owned();
    if !used_names.insert(candidate.to_ascii_lowercase()) {
        let (stem, ext) = match sanitized_name.rsplit_once('.') {
            Some((s, e)) if !s.is_empty() && !e.is_empty() => (s, Some(e)),
            _ => (sanitized_name, None),
        };
        let mut n = 1usize;
        loop {
            candidate = match ext {
                Some(e) => format!("{stem}_{n}.{e}"),
                None => format!("{stem}_{n}"),
            };
            if used_names.insert(candidate.to_ascii_lowercase()) {
                break;
            }
            n += 1;
        }
    }
    dir.join(candidate)
}

fn dir_size_and_mtime(path: &Path) -> (u64, std::time::SystemTime) {
    let mut total = 0u64;
    let mut latest = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
    if let Ok(rd) = std::fs::read_dir(path) {
        for entry in rd.flatten() {
            let p = entry.path();
            if let Ok(meta) = std::fs::symlink_metadata(&p) {
                if let Ok(m) = meta.modified()
                    && m > latest
                {
                    latest = m;
                }
                if meta.is_file() {
                    total = total.saturating_add(meta.len());
                } else if meta.is_dir() {
                    let (sub_sz, sub_mt) = dir_size_and_mtime(&p);
                    total = total.saturating_add(sub_sz);
                    if sub_mt > latest {
                        latest = sub_mt;
                    }
                }
            }
        }
    }
    (total, latest)
}

fn prune_clipboard_cache_root(cache_root: &Path, keep_dir: Option<&Path>) {
    let Ok(rd) = std::fs::read_dir(cache_root) else {
        return;
    };
    let now = std::time::SystemTime::now();
    let ttl = std::time::Duration::from_secs(CLIPBOARD_CACHE_TTL_SECS);
    let mut entries: Vec<(PathBuf, u64, std::time::SystemTime)> = Vec::new();
    let mut total_bytes: u64 = 0;

    for item in rd.flatten() {
        let p = item.path();
        if keep_dir.is_some_and(|k| k == p) {
            continue;
        }
        let (sz, mtime) = dir_size_and_mtime(&p);
        let expired = now
            .duration_since(mtime)
            .map(|age| age > ttl)
            .unwrap_or(false);
        if expired {
            let _ = if p.is_dir() {
                std::fs::remove_dir_all(&p)
            } else {
                std::fs::remove_file(&p)
            };
            continue;
        }
        total_bytes = total_bytes.saturating_add(sz);
        entries.push((p, sz, mtime));
    }

    if total_bytes > MAX_CLIPBOARD_CACHE_TOTAL_BYTES {
        entries.sort_by_key(|(_, _, mtime)| *mtime);
        for (p, sz, _) in entries {
            if total_bytes <= MAX_CLIPBOARD_CACHE_TOTAL_BYTES {
                break;
            }
            let _ = if p.is_dir() {
                std::fs::remove_dir_all(&p)
            } else {
                std::fs::remove_file(&p)
            };
            total_bytes = total_bytes.saturating_sub(sz);
        }
    }
}

enum PlannedRemotePullNode {
    CreateDir {
        local_dir: PathBuf,
    },
    DownloadFile {
        remote_path: String,
        local_dest: PathBuf,
        display_name: String,
    },
}

fn allocate_non_clobbering_dest(
    dir: &Path,
    sanitized_name: &str,
    used_names: &mut HashSet<String>,
) -> PathBuf {
    let mut candidate = sanitized_name.to_owned();
    let mut candidate_path = dir.join(&candidate);
    if used_names.insert(candidate.to_ascii_lowercase()) && !candidate_path.exists() {
        return candidate_path;
    }
    let (stem, ext) = match sanitized_name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && !e.is_empty() => (s, Some(e)),
        _ => (sanitized_name, None),
    };
    let mut n = 1usize;
    loop {
        candidate = match ext {
            Some(e) => format!("{stem} ({n}).{e}"),
            None => format!("{stem} ({n})"),
        };
        candidate_path = dir.join(&candidate);
        if !candidate_path.exists() && used_names.insert(candidate.to_ascii_lowercase()) {
            return candidate_path;
        }
        n += 1;
    }
}

async fn plan_remote_tree_pull(
    client: &Arc<KrpRemoteClient>,
    tid: &str,
    unique_paths: &[String],
    dest_root: &Path,
    max_total_bytes: u64,
    check_existing_disk: bool,
) -> Result<(Vec<String>, Vec<PlannedRemotePullNode>, u64, usize), String> {
    let mut used_top_names = HashSet::new();
    let mut top_level_local_paths = Vec::with_capacity(unique_paths.len());
    let mut ops = Vec::new();
    let mut planned_bytes: u64 = 0;
    let mut planned_files: usize = 0;

    for (idx, rp) in unique_paths.iter().enumerate() {
        let stat_opt = client.stat_file(tid, rp).await.unwrap_or(None);
        let (is_dir, size_hint, name_hint) = match stat_opt {
            Some(entry) => (entry.is_dir, entry.size_bytes, entry.name),
            None => (false, 0, rp.clone()),
        };
        let safe_top = sanitize_clipboard_filename(&name_hint, idx);
        let top_dest = if check_existing_disk {
            allocate_non_clobbering_dest(dest_root, &safe_top, &mut used_top_names)
        } else {
            allocate_unique_clipboard_dest(dest_root, &safe_top, &mut used_top_names)
        };
        if top_dest.parent() != Some(dest_root) {
            return Err("非法目标文件名".to_owned());
        }

        if !is_dir {
            planned_files += 1;
            if planned_files > MAX_DROP_BATCH_FILES {
                return Err(format!(
                    "单次拷贝文件数量超过上限（最多 {MAX_DROP_BATCH_FILES} 个）"
                ));
            }
            planned_bytes = planned_bytes.saturating_add(size_hint);
            if planned_bytes > max_total_bytes {
                return Err(format!(
                    "远程文件总大小超过 {} MiB 上限，请改用文件管理器分批传输",
                    max_total_bytes / (1024 * 1024)
                ));
            }
            top_level_local_paths.push(top_dest.to_string_lossy().into_owned());
            ops.push(PlannedRemotePullNode::DownloadFile {
                remote_path: rp.clone(),
                local_dest: top_dest,
                display_name: safe_top,
            });
        } else {
            top_level_local_paths.push(top_dest.to_string_lossy().into_owned());
            ops.push(PlannedRemotePullNode::CreateDir {
                local_dir: top_dest.clone(),
            });
            let mut dir_stack: Vec<(String, PathBuf, usize)> = vec![(rp.clone(), top_dest, 0)];
            let mut visited_remote = HashSet::new();
            while let Some((rem_dir, loc_dir, depth)) = dir_stack.pop() {
                if !visited_remote.insert(rem_dir.clone()) {
                    continue;
                }
                let listing = client.list_files(tid, Some(&rem_dir)).await?;
                let mut sub_used = HashSet::new();
                let mut child_dirs = Vec::new();
                for (cidx, child) in listing.entries.into_iter().enumerate() {
                    if is_ignored_folder_junk(&child.name) {
                        continue;
                    }
                    let safe_child = sanitize_clipboard_filename(&child.name, cidx);
                    let child_dest = allocate_unique_clipboard_dest(&loc_dir, &safe_child, &mut sub_used);
                    if child_dest.parent() != Some(loc_dir.as_path()) {
                        continue;
                    }
                    if child.is_dir {
                        if depth < 16 {
                            ops.push(PlannedRemotePullNode::CreateDir {
                                local_dir: child_dest.clone(),
                            });
                            child_dirs.push((child.path, child_dest, depth + 1));
                        }
                    } else {
                        planned_files += 1;
                        if planned_files > MAX_DROP_BATCH_FILES {
                            return Err(format!(
                                "文件夹内文件数量超过上限（最多 {MAX_DROP_BATCH_FILES} 个）"
                            ));
                        }
                        planned_bytes = planned_bytes.saturating_add(child.size_bytes);
                        if planned_bytes > max_total_bytes {
                            return Err(format!(
                                "远程文件夹总大小超过 {} MiB 上限，请改用文件管理器传输",
                                max_total_bytes / (1024 * 1024)
                            ));
                        }
                        ops.push(PlannedRemotePullNode::DownloadFile {
                            remote_path: child.path,
                            local_dest: child_dest,
                            display_name: safe_child,
                        });
                    }
                }
                for sub in child_dirs.into_iter().rev() {
                    dir_stack.push(sub);
                }
            }
        }
    }

    Ok((top_level_local_paths, ops, planned_bytes, planned_files))
}

struct RemoteDragProgressGuard<'a> {
    app: &'a AppHandle,
    enabled: bool,
    total_files: usize,
    planned_bytes: u64,
    done_files: usize,
    transferred_bytes: u64,
    active_file_name: String,
    last_emit: Option<std::time::Instant>,
    finished: bool,
}

impl<'a> RemoteDragProgressGuard<'a> {
    fn new(app: &'a AppHandle, enabled: bool, total_files: usize, planned_bytes: u64) -> Self {
        Self {
            app,
            enabled,
            total_files,
            planned_bytes,
            done_files: 0,
            transferred_bytes: 0,
            active_file_name: String::new(),
            last_emit: None,
            finished: false,
        }
    }

    fn emit_active(&mut self, force: bool) {
        if !self.enabled {
            return;
        }
        let now = std::time::Instant::now();
        if !force
            && let Some(prev) = self.last_emit
            && now.duration_since(prev) < std::time::Duration::from_millis(120)
        {
            return;
        }
        self.last_emit = Some(now);
        let _ = self.app.emit(
            "remote-drag-download-progress",
            serde_json::json!({
                "active": true,
                "done_count": self.done_files,
                "total_count": self.total_files.max(1),
                "transferred_bytes": self.transferred_bytes,
                "total_bytes": self.planned_bytes.max(self.transferred_bytes),
                "active_file_name": self.active_file_name,
            }),
        );
    }

    fn finish(&mut self) {
        if self.finished {
            return;
        }
        self.finished = true;
        if !self.enabled {
            return;
        }
        let _ = self.app.emit(
            "remote-drag-download-progress",
            serde_json::json!({
                "active": false,
                "done_count": self.done_files,
                "total_count": self.total_files.max(1),
                "transferred_bytes": self.transferred_bytes,
                "total_bytes": self.transferred_bytes.max(self.planned_bytes),
                "active_file_name": "",
            }),
        );
    }
}

impl Drop for RemoteDragProgressGuard<'_> {
    fn drop(&mut self) {
        self.finish();
    }
}

struct ExecutedRemotePull {
    downloaded_files: Vec<(PathBuf, String)>,
    total_bytes: u64,
}

fn normalized_relative_path(dest_root: &Path, local_dest: &Path, fallback_name: &str) -> String {
    local_dest
        .strip_prefix(dest_root)
        .ok()
        .map(|p| {
            p.components()
                .filter_map(|c| match c {
                    std::path::Component::Normal(seg) => Some(seg.to_string_lossy().into_owned()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("/")
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_name.to_owned())
}

async fn execute_remote_tree_pull(
    client: &KrpRemoteClient,
    tid: &str,
    dest_root: &Path,
    ops: Vec<PlannedRemotePullNode>,
    max_total_bytes: Option<u64>,
    progress: &mut RemoteDragProgressGuard<'_>,
) -> Result<ExecutedRemotePull, String> {
    let mut total_bytes: u64 = 0;
    let mut done_files: usize = 0;
    let mut downloaded_files = Vec::new();

    for op in ops {
        match op {
            PlannedRemotePullNode::CreateDir { local_dir } => {
                std::fs::create_dir_all(&local_dir).map_err(|e| e.to_string())?;
            }
            PlannedRemotePullNode::DownloadFile {
                remote_path,
                local_dest,
                display_name,
            } => {
                if let Some(parent) = local_dest.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                let bytes_before_file = total_bytes;
                progress.done_files = done_files;
                progress.transferred_bytes = bytes_before_file;
                progress.active_file_name = display_name.clone();
                progress.emit_active(true);

                let (_saved, bytes) = client
                    .download_remote_file_to_path_with_progress(
                        tid,
                        &remote_path,
                        &local_dest,
                        |file_done_bytes, _file_total| {
                            progress.transferred_bytes =
                                bytes_before_file.saturating_add(file_done_bytes);
                            progress.emit_active(false);
                        },
                    )
                    .await?;
                total_bytes = total_bytes.saturating_add(bytes);
                if let Some(limit) = max_total_bytes
                    && total_bytes > limit
                {
                    let _ = std::fs::remove_file(&local_dest);
                    return Err(
                        "远程剪贴板文件总大小超过 200 MiB 上限，请改用文件管理器传输".to_owned(),
                    );
                }
                done_files += 1;
                progress.done_files = done_files;
                progress.transferred_bytes = total_bytes;
                progress.emit_active(true);

                let rel_path = normalized_relative_path(dest_root, &local_dest, &display_name);
                downloaded_files.push((local_dest, rel_path));
            }
        }
    }

    Ok(ExecutedRemotePull {
        downloaded_files,
        total_bytes,
    })
}

#[cfg(target_os = "android")]
async fn android_export_clipboard_files_to_downloads(
    app: AppHandle,
    files: Vec<(PathBuf, String)>,
    session_dir: PathBuf,
) -> Result<(Vec<String>, String, u64), String> {
    if files.is_empty() {
        let _ = tokio::task::spawn_blocking(move || {
            if session_dir.exists() {
                let _ = std::fs::remove_dir_all(&session_dir);
            }
        })
        .await;
        return Ok((Vec::new(), "Download/KuKuRemote".to_owned(), 0));
    }
    let payload_files: Vec<serde_json::Value> = files
        .into_iter()
        .map(|(local_path, rel_path)| {
            serde_json::json!({
                "localPath": local_path.to_string_lossy().into_owned(),
                "relativePath": rel_path,
            })
        })
        .collect();
    let payload = serde_json::json!({ "files": payload_files });
    tokio::task::spawn_blocking(move || {
        use tauri::Manager;
        #[cfg(feature = "role-controller")]
        let res: serde_json::Value = {
            let handle = app
                .try_state::<crate::KukuAndroidControllerHandle>()
                .ok_or_else(|| "KukuAndroidControllerHandle unavailable".to_owned())?;
            handle
                .0
                .run_mobile_plugin("exportFilesToDownloadsAndClipboard", payload)
                .map_err(|e| e.to_string())?
        };
        #[cfg(all(feature = "role-agent", not(feature = "role-controller")))]
        let res: serde_json::Value = {
            let handle = app
                .try_state::<crate::KukuAndroidAgentHandle>()
                .ok_or_else(|| "KukuAndroidAgentHandle unavailable".to_owned())?;
            handle
                .0
                .run_mobile_plugin("exportFilesToDownloadsAndClipboard", payload)
                .map_err(|e| e.to_string())?
        };
        #[cfg(not(any(feature = "role-controller", feature = "role-agent")))]
        let res: serde_json::Value = {
            let _ = (app, payload);
            return Err("Android role plugin unavailable".to_owned());
        };
        if session_dir.exists() {
            let _ = std::fs::remove_dir_all(&session_dir);
        }
        let display_paths: Vec<String> = res
            .get("displayPaths")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| item.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let saved_dir = res
            .get("savedDir")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Download/KuKuRemote")
            .to_owned();
        let seq = res.get("seq").and_then(|v| v.as_u64()).unwrap_or(0);
        Ok((display_paths, saved_dir, seq))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(target_os = "ios")]
async fn ios_export_clipboard_files_to_documents(
    docs_dir: PathBuf,
    files: Vec<(PathBuf, String)>,
    session_dir: PathBuf,
) -> Result<Vec<String>, String> {
    tokio::task::spawn_blocking(move || {
        let root = docs_dir.join("KuKuRemote");
        std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let mut saved_paths = Vec::with_capacity(files.len());
        let mut used_by_dir: std::collections::HashMap<PathBuf, HashSet<String>> =
            std::collections::HashMap::new();
        for (src_path, rel_path) in files {
            if !src_path.is_file() {
                continue;
            }
            let rel_clean = rel_path.replace('\\', "/");
            let segments: Vec<&str> = rel_clean
                .split('/')
                .map(str::trim)
                .filter(|s| !s.is_empty() && *s != "." && *s != "..")
                .collect();
            let (target_dir, leaf_name) = if segments.is_empty() {
                let fallback = src_path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("kuku_file");
                (root.clone(), fallback.to_owned())
            } else {
                let mut dir = root.clone();
                for seg in &segments[..segments.len() - 1] {
                    dir.push(seg);
                }
                (dir, segments[segments.len() - 1].to_owned())
            };
            std::fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;
            let used = used_by_dir.entry(target_dir.clone()).or_default();
            let dest_path = allocate_non_clobbering_dest(&target_dir, &leaf_name, used);
            if std::fs::rename(&src_path, &dest_path).is_err() {
                std::fs::copy(&src_path, &dest_path).map_err(|e| e.to_string())?;
                let _ = std::fs::remove_file(&src_path);
            }
            saved_paths.push(dest_path.to_string_lossy().into_owned());
        }
        if session_dir.exists() {
            let _ = std::fs::remove_dir_all(&session_dir);
        }
        Ok(saved_paths)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn sync_remote_clipboard_files_to_local(
    app: AppHandle,
    state: State<'_, RemoteAppState>,
    host_id: Option<String>,
    target_id: Option<String>,
    remote_paths: Vec<String>,
) -> Result<SyncRemoteClipboardResult, String> {
    Box::pin(async move {
        let (client, tid) =
            resolve_client_and_target(&state, host_id.as_deref(), target_id.as_deref())?;
        let mut unique_paths = Vec::new();
        let mut seen = HashSet::new();
        for rp in remote_paths {
            let trimmed = rp.trim();
            if trimmed.is_empty() || !seen.insert(trimmed.to_owned()) {
                continue;
            }
            unique_paths.push(trimmed.to_owned());
            if unique_paths.len() >= MAX_CLIPBOARD_SYNC_FILES {
                break;
            }
        }
        if unique_paths.is_empty() {
            return Ok(SyncRemoteClipboardResult {
                staged_paths: Vec::new(),
                total_bytes: 0,
                seq: 0,
                saved_dir: None,
            });
        }

        let cache_root = state.data_dir.join("clipboard-cache");
        let session_dir = cache_root.join(sanitize_cache_segment(&format!(
            "{}_{}",
            client.host_id, tid
        )));
        let (top_level_paths, ops, planned_bytes, total_files) = plan_remote_tree_pull(
            &client,
            &tid,
            &unique_paths,
            &session_dir,
            MAX_CLIPBOARD_SYNC_BYTES,
            false,
        )
        .await?;

        if top_level_paths.is_empty() || ops.is_empty() {
            return Ok(SyncRemoteClipboardResult {
                staged_paths: Vec::new(),
                total_bytes: 0,
                seq: 0,
                saved_dir: None,
            });
        }

        let cache_root_prep = cache_root.clone();
        let session_dir_prep = session_dir.clone();
        tokio::task::spawn_blocking(move || {
            let _ = std::fs::create_dir_all(&cache_root_prep);
            prune_clipboard_cache_root(&cache_root_prep, Some(&session_dir_prep));
            if session_dir_prep.exists() {
                let _ = std::fs::remove_dir_all(&session_dir_prep);
            }
            std::fs::create_dir_all(&session_dir_prep).map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())??;

        let show_progress = planned_bytes > 0 || total_files >= 1;
        let mut progress =
            RemoteDragProgressGuard::new(&app, show_progress, total_files, planned_bytes);

        let pulled = execute_remote_tree_pull(
            &client,
            &tid,
            &session_dir,
            ops,
            Some(MAX_CLIPBOARD_SYNC_BYTES),
            &mut progress,
        )
        .await?;
        let total_bytes = pulled.total_bytes;

        #[cfg(target_os = "android")]
        let (staged_paths, seq, saved_dir) = {
            let _ = top_level_paths;
            let (display_paths, dir_label, s) = android_export_clipboard_files_to_downloads(
                app.clone(),
                pulled.downloaded_files,
                session_dir,
            )
            .await?;
            (display_paths, s, Some(dir_label))
        };

        #[cfg(target_os = "ios")]
        let (staged_paths, seq, saved_dir) = {
            let _ = top_level_paths;
            let docs_dir = default_local_home_dir(&state);
            let saved_paths = ios_export_clipboard_files_to_documents(
                docs_dir,
                pulled.downloaded_files,
                session_dir,
            )
            .await?;
            (saved_paths, 0u64, Some("Documents/KuKuRemote".to_owned()))
        };

        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        let (staged_paths, seq, saved_dir) = {
            let _ = (&pulled.downloaded_files, &session_dir);
            let paths: Vec<String> = top_level_paths
                .into_iter()
                .filter(|p| std::path::Path::new(p).exists())
                .collect();
            let s = if paths.is_empty() {
                0
            } else {
                let s = write_local_clipboard_files_blocking(paths.clone()).await?;
                record_suppressed_clipboard_echo(&paths, s);
                s
            };
            (paths, s, None)
        };

        progress.finish();

        let _ = app.emit(
            "remote-clipboard-synced-to-local",
            serde_json::json!({
                "host_id": client.host_id,
                "target_id": tid,
                "staged_paths": staged_paths,
                "total_bytes": total_bytes,
                "seq": seq,
                "saved_dir": saved_dir,
            }),
        );

        Ok(SyncRemoteClipboardResult {
            staged_paths,
            total_bytes,
            seq,
            saved_dir,
        })
    })
    .await
}

#[tauri::command]
pub async fn resolve_remote_drop_target(
    host_id: Option<String>,
    target_id: Option<String>,
    norm_x: u16,
    norm_y: u16,
    state: State<'_, RemoteAppState>,
) -> Result<kuku_proto::ResolvedDropTarget, String> {
    Box::pin(async move {
        let (client, tid) =
            resolve_client_and_target(&state, host_id.as_deref(), target_id.as_deref())?;
        client.resolve_drop_target(&tid, norm_x, norm_y).await
    })
    .await
}

#[tauri::command]
pub async fn inspect_remote_active_drag(
    host_id: Option<String>,
    target_id: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<RemoteActiveDragDto, String> {
    Box::pin(async move {
        let (client, tid) =
            resolve_client_and_target(&state, host_id.as_deref(), target_id.as_deref())?;
        let bundle = client.inspect_active_file_drag(&tid).await?;
        Ok(RemoteActiveDragDto {
            active: bundle.active,
            files: bundle
                .files
                .into_iter()
                .map(|f| RemoteClipboardFileDto {
                    name: f.name,
                    remote_path: f.remote_path,
                    size_bytes: f.size_bytes,
                    is_dir: f.is_dir,
                })
                .collect(),
            seq: bundle.seq,
        })
    })
    .await
}

#[tauri::command]
pub async fn pull_remote_drag_files_to_local(
    app: AppHandle,
    state: State<'_, RemoteAppState>,
    host_id: Option<String>,
    target_id: Option<String>,
    remote_paths: Vec<String>,
    local_dir: Option<String>,
) -> Result<SyncRemoteClipboardResult, String> {
    Box::pin(async move {
        let (client, tid) =
            resolve_client_and_target(&state, host_id.as_deref(), target_id.as_deref())?;
        let mut unique_paths = Vec::new();
        let mut seen = HashSet::new();
        for rp in remote_paths {
            let trimmed = rp.trim();
            if trimmed.is_empty() || !seen.insert(trimmed.to_owned()) {
                continue;
            }
            unique_paths.push(trimmed.to_owned());
            if unique_paths.len() >= MAX_CLIPBOARD_SYNC_FILES {
                break;
            }
        }
        if unique_paths.is_empty() {
            return Ok(SyncRemoteClipboardResult {
                staged_paths: Vec::new(),
                total_bytes: 0,
                seq: 0,
                saved_dir: None,
            });
        }

        let dest_root = if let Some(ref custom_dir) = local_dir
            && !custom_dir.trim().is_empty()
        {
            resolve_local_browse_dir(Some(custom_dir.trim()), &state)
        } else {
            resolve_local_browse_dir(Some("@downloads"), &state).join("KukuShare")
        };
        std::fs::create_dir_all(&dest_root).map_err(|e| e.to_string())?;

        let (top_level_paths, ops, planned_bytes, total_files) = plan_remote_tree_pull(
            &client,
            &tid,
            &unique_paths,
            &dest_root,
            MAX_DROP_BATCH_BYTES,
            true,
        )
        .await?;

        let show_progress = planned_bytes > 0 || total_files >= 1;
        let mut progress =
            RemoteDragProgressGuard::new(&app, show_progress, total_files, planned_bytes);
        let pulled =
            execute_remote_tree_pull(&client, &tid, &dest_root, ops, None, &mut progress).await?;
        let _ = &pulled.downloaded_files;
        let total_bytes = pulled.total_bytes;
        progress.finish();

        let staged_paths: Vec<String> = top_level_paths
            .into_iter()
            .filter(|p| std::path::Path::new(p).exists())
            .collect();
        let seq = if staged_paths.is_empty() {
            0
        } else {
            match write_local_clipboard_files_blocking(staged_paths.clone()).await {
                Ok(s) => {
                    record_suppressed_clipboard_echo(&staged_paths, s);
                    s
                }
                Err(_) => 0,
            }
        };

        Ok(SyncRemoteClipboardResult {
            staged_paths,
            total_bytes,
            seq,
            saved_dir: None,
        })
    })
    .await
}

#[tauri::command]
pub async fn start_native_file_drag(
    window: tauri::WebviewWindow,
    local_paths: Vec<String>,
) -> Result<bool, String> {
    Box::pin(async move {
        let cleaned: Vec<String> = local_paths
            .into_iter()
            .map(|p| p.trim().to_owned())
            .filter(|p| !p.is_empty() && std::path::Path::new(p).exists())
            .collect();
        if cleaned.is_empty() {
            return Ok(false);
        }
        #[cfg(target_os = "macos")]
        {
            let ns_win = window.ns_window().map_err(|e| e.to_string())? as usize;
            let (tx, rx) = tokio::sync::oneshot::channel();
            window
                .run_on_main_thread(move || {
                    let res =
                        crate::desktop_host::start_native_outbound_file_drag(ns_win, &cleaned);
                    let _ = tx.send(res);
                })
                .map_err(|e| e.to_string())?;
            rx.await.map_err(|e| e.to_string())?
        }
        #[cfg(target_os = "windows")]
        {
            let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as usize;
            let (tx, rx) = tokio::sync::oneshot::channel();
            window
                .run_on_main_thread(move || {
                    let res = crate::desktop_host::start_native_outbound_file_drag(hwnd, &cleaned);
                    let _ = tx.send(res);
                })
                .map_err(|e| e.to_string())?;
            rx.await.map_err(|e| e.to_string())?
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let _ = window;
            Ok(false)
        }
    })
    .await
}

#[tauri::command]
pub async fn reveal_local_path_in_folder(local_path: String) -> Result<(), String> {
    Box::pin(async move {
        let p = PathBuf::from(local_path.trim());
        if !p.exists() {
            return Err("本地文件或目录不存在".to_owned());
        }
        tokio::task::spawn_blocking(move || {
            #[cfg(target_os = "macos")]
            {
                let _ = std::process::Command::new("/usr/bin/open")
                    .arg("-R")
                    .arg(&p)
                    .spawn()
                    .map_err(|e| e.to_string())?;
            }
            #[cfg(target_os = "windows")]
            {
                let _ = std::process::Command::new("explorer.exe")
                    .arg(format!("/select,{}", p.display()))
                    .spawn()
                    .map_err(|e| e.to_string())?;
            }
            #[cfg(target_os = "linux")]
            {
                let target_dir = if p.is_dir() {
                    p.as_path()
                } else {
                    p.parent().unwrap_or(p.as_path())
                };
                let _ = std::process::Command::new("xdg-open")
                    .arg(target_dir)
                    .spawn()
                    .map_err(|e| e.to_string())?;
            }
            #[cfg(any(target_os = "ios", target_os = "android"))]
            {
                let _ = p;
            }
            Ok::<(), String>(())
        })
        .await
        .map_err(|e| e.to_string())?
    })
    .await
}

#[tauri::command]
pub async fn capture_target_thumbnail(
    host_id: String,
    target_id: String,
    max_width: Option<u32>,
    state: State<'_, RemoteAppState>,
) -> Result<String, String> {
    let client = get_client(&state, &host_id)?;
    client
        .capture_thumbnail(&target_id, max_width.unwrap_or(384))
        .await
}

#[tauri::command]
pub async fn list_remote_apps(
    host_id: String,
    target_id: String,
    state: State<'_, RemoteAppState>,
) -> Result<Vec<RemoteAppEntry>, String> {
    let client = get_client(&state, &host_id)?;
    client.list_apps(&target_id).await
}

#[tauri::command]
pub async fn launch_remote_app(
    host_id: String,
    target_id: String,
    package_name: String,
    auto_start: bool,
    orientation: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    let client = get_client(&state, &host_id)?;
    let _ = client
        .call_rpc(
            KrpRpcRequest::LaunchApp {
                target_id,
                package_name,
                auto_start,
                orientation,
            },
            75,
        )
        .await?;
    Ok(())
}

/// Cold-boot pipeline invoked when a user clicks a desktop/home-screen app shortcut (`docs/08` §7.3).
/// Attempts fast direct P2P first (~800ms) with strict same-account identity, then falls back
/// seamlessly via `smart_connect_mesh_node` (WAN PunchHole / local Self-Hosted Relay / Official Relay).
#[tauri::command]
pub async fn ensure_remote_app_ready(
    launch: RemoteAppLaunchUri,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<ConnectedHostView, String> {
    Box::pin(ensure_remote_app_ready_inner(launch, state, app)).await
}

async fn ensure_remote_app_ready_inner(
    launch: RemoteAppLaunchUri,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<ConnectedHostView, String> {
    let existing = get_client(&state, &launch.host).ok();
    let client = match existing {
        Some(c) if c.is_connected() => c,
        _ => {
            ensure_active_cloud_lease_synced(&state);
            let bookmark = state
                .bookmarks
                .read()
                .ok()
                .and_then(|list| list.iter().find(|b| b.host_id == launch.host).cloned());
            let (url_opt, token_opt, uid_opt) = state
                .account
                .read()
                .map(|a| {
                    (
                        a.cloud_url.clone(),
                        a.access_token.clone(),
                        a.lease.as_ref().map(|l| l.user_id.clone()),
                    )
                })
                .unwrap_or((None, None, None));

            let addr_opt = launch
                .addr
                .clone()
                .or_else(|| bookmark.as_ref().map(|b| b.addr.clone()))
                .filter(|s| s.contains(':'));
            let pin = bookmark.and_then(|b| b.security_pin);

            let local_client_name = crate::resolve_local_device_name(&state.data_dir);
            let mut direct_conn = None;
            if let Some(ref addr) = addr_opt
                && let Ok(Ok(c)) = tokio::time::timeout(
                    std::time::Duration::from_millis(800),
                    KrpRemoteClient::connect_with_account(
                        addr,
                        &local_client_name,
                        current_os_label(),
                        pin.clone(),
                        token_opt.clone(),
                        uid_opt.clone(),
                    ),
                )
                .await
                {
                    direct_conn = Some(c);
                }

            let connected = if let Some(c) = direct_conn {
                c
            } else if let (Some(url), Some(tok)) = (url_opt, token_opt) {
                let cloud = CloudClient::new(&url);
                let nodes = cloud.list_nodes(&tok).await?;
                let node = nodes
                    .into_iter()
                    .find(|n| n.device_id == launch.host || n.display_name == launch.host)
                    .ok_or_else(|| {
                        format!(
                            "host '{}' is unreachable directly and not found under your KuKu account mesh",
                            launch.host
                        )
                    })?;
                let first_sh = resolve_preferred_self_hosted_relay(&state, None);
                let (c, _) = core_smart_connect(
                    Some(&cloud),
                    Some(&tok),
                    uid_opt.as_deref(),
                    &state.device_id,
                    &local_client_name,
                    current_os_label(),
                    &node,
                    pin,
                    first_sh.as_ref(),
                    None,
                )
                .await?;
                c
            } else {
                let fallback_addr = addr_opt.unwrap_or_else(|| launch.host.clone());
                KrpRemoteClient::connect_with_account(
                    &fallback_addr,
                    &local_client_name,
                    current_os_label(),
                    pin,
                    None,
                    uid_opt,
                )
                .await?
            };

            state.record_authorized_session_lease(&connected, None, None, None, None);
            install_connected_client(&state, &app, &connected);
            connected
        }
    };

    client
        .ensure_app_ready(
            &launch.target,
            &launch.package_name,
            launch.orientation.clone(),
        )
        .await?;

    Ok(build_connected_host_view(
        &client,
        client.addr.clone(),
        client.is_connected(),
        client.transport_kind,
        client.cached_policy(),
    ))
}

#[tauri::command]
pub fn stage_local_package_chunk(
    upload_id: String,
    file_name: String,
    chunk: Vec<u8>,
    reset: bool,
    state: State<'_, RemoteAppState>,
) -> Result<String, String> {
    use std::io::Write;
    let safe_id: String = upload_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    let base_name = std::path::Path::new(&file_name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("package.apk");
    let safe_name: String = base_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if safe_id.is_empty() {
        return Err("invalid upload_id".into());
    }
    let dir = state.data_dir.join("uploads").join(&safe_id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(&safe_name);
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(reset)
        .append(!reset)
        .open(&dest)
        .map_err(|e| e.to_string())?;
    f.write_all(&chunk).map_err(|e| e.to_string())?;
    Ok(dest.to_string_lossy().into_owned())
}

/// Inspects a local `.apk` or `.apks` file in 100% pure Rust (`crates/kuku-apk`, 0 external tools).
#[tauri::command]
pub async fn inspect_local_package(path: String) -> Result<LocalPackagePreview, String> {
    let p = PathBuf::from(&path);
    let meta = tokio::task::spawn_blocking(move || kuku_apk::inspect_package_file(&p))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;

    let icon_data_url = match (&meta.icon_bytes, &meta.icon_mime) {
        (Some(bytes), Some(mime)) => Some(format!("data:{mime};base64,{}", base64_encode(bytes))),
        _ => None,
    };

    Ok(LocalPackagePreview {
        path,
        file_name: meta.file_name,
        size_bytes: meta.size_bytes,
        sha256: meta.sha256,
        is_split_bundle: meta.is_split_bundle,
        split_count: meta.split_count,
        package_name: meta.package_name,
        app_label: meta.app_label,
        version_name: meta.version_name,
        native_abis: meta.native_abis,
        arm64_compatible: meta.arm64_compatible,
        is_game: meta.is_game,
        recommended_orientation: meta.recommended_orientation,
        icon_data_url,
    })
}

/// Uploads and installs a local `.apk` or `.apks` onto a remote `KuKuVM` VM or physical Android phone.
#[tauri::command]
pub async fn install_local_package_to_remote(
    host_id: String,
    target_id: String,
    package_path: String,
    auto_launch: bool,
    state: State<'_, RemoteAppState>,
) -> Result<RemoteInstallOutcome, String> {
    Box::pin(install_local_package_to_remote_inner(
        host_id,
        target_id,
        package_path,
        auto_launch,
        state,
    ))
    .await
}

async fn install_local_package_to_remote_inner(
    host_id: String,
    target_id: String,
    package_path: String,
    auto_launch: bool,
    state: State<'_, RemoteAppState>,
) -> Result<RemoteInstallOutcome, String> {
    let client = get_client(&state, &host_id)?;
    let path = PathBuf::from(&package_path);
    let (package_name, detail, instant_dedup_hit) = client
        .upload_and_install_package(&path, &target_id, auto_launch)
        .await?;
    Ok(RemoteInstallOutcome {
        package_name,
        detail,
        instant_dedup_hit,
    })
}

/// Streams any local file to a remote `KuKuVM` VM or physical Android phone's directory.
#[tauri::command]
pub async fn push_local_file_to_remote(
    host_id: String,
    target_id: String,
    file_path: String,
    dest_dir: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<RemoteInstallOutcome, String> {
    Box::pin(push_local_file_to_remote_inner(
        host_id,
        target_id,
        file_path,
        dest_dir,
        state,
    ))
    .await
}

async fn push_local_file_to_remote_inner(
    host_id: String,
    target_id: String,
    file_path: String,
    dest_dir: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<RemoteInstallOutcome, String> {
    let client = get_client(&state, &host_id)?;
    let path = PathBuf::from(&file_path);
    let (detail, instant_dedup_hit) = client
        .upload_and_push_file_to(&path, &target_id, dest_dir.as_deref())
        .await?;
    Ok(RemoteInstallOutcome {
        package_name: None,
        detail,
        instant_dedup_hit,
    })
}

fn default_local_home_dir(state: &RemoteAppState) -> PathBuf {
    #[cfg(target_os = "ios")]
    {
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            let docs = home.join("Documents");
            let _ = std::fs::create_dir_all(docs.join("Downloads"));
            if docs.is_dir() {
                return docs;
            }
        }
        let fallback = state.data_dir.join("Documents");
        let _ = std::fs::create_dir_all(fallback.join("Downloads"));
        fallback
    }
    #[cfg(not(target_os = "ios"))]
    {
        #[cfg(target_os = "android")]
        {
            for candidate in [
                "/storage/emulated/0/Download",
                "/storage/emulated/0",
                "/sdcard/Download",
                "/sdcard",
            ] {
                let p = PathBuf::from(candidate);
                if p.is_dir() && std::fs::read_dir(&p).is_ok() {
                    return p;
                }
            }
        }
        std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| state.data_dir.clone())
    }
}

fn resolve_local_browse_dir(path: Option<&str>, state: &RemoteAppState) -> PathBuf {
    let home = default_local_home_dir(state);
    match path.map(str::trim).filter(|s| !s.is_empty()) {
        None | Some("@home") => home,
        Some("@downloads") => {
            #[cfg(target_os = "android")]
            {
                for candidate in ["/storage/emulated/0/Download", "/sdcard/Download"] {
                    let p = PathBuf::from(candidate);
                    if p.is_dir() && std::fs::read_dir(&p).is_ok() {
                        return p;
                    }
                }
            }
            let dl = home.join("Downloads");
            if dl.is_dir() { dl } else { home }
        }
        Some("@desktop") => {
            let dt = home.join("Desktop");
            if dt.is_dir() { dt } else { home }
        }
        Some(raw) => PathBuf::from(raw),
    }
}

/// Lists local files & folders for the RustDesk-style left file pane.
#[tauri::command]
pub async fn list_local_files(
    path: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<RemoteFilesListing, String> {
    if cfg!(target_os = "windows")
        && path
            .as_deref()
            .is_some_and(|p| matches!(p.trim(), "@drives" | "/@drives"))
    {
        return tokio::task::spawn_blocking(move || {
            let mut entries = Vec::new();
            for letter in b'A'..=b'Z' {
                let drive = format!("{}:\\", letter as char);
                if PathBuf::from(&drive).is_dir() {
                    entries.push(RemoteFileEntry {
                        name: format!("{}:", letter as char),
                        path: drive,
                        is_dir: true,
                        size_bytes: 0,
                        modified_ms: 0,
                    });
                }
            }
            Ok(RemoteFilesListing {
                target_id: "local".into(),
                current_path: "@drives".into(),
                parent_path: None,
                entries,
            })
        })
        .await
        .map_err(|e| e.to_string())?;
    }
    let target_dir = resolve_local_browse_dir(path.as_deref(), &state);
    tokio::task::spawn_blocking(move || {
        let raw_canonical = std::fs::canonicalize(&target_dir).unwrap_or(target_dir);
        #[cfg(target_os = "windows")]
        let canonical = {
            let s = raw_canonical.to_string_lossy();
            PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s))
        };
        #[cfg(not(target_os = "windows"))]
        let canonical = raw_canonical;

        let rd = std::fs::read_dir(&canonical)
            .map_err(|e| format!("unable to read {}: {e}", canonical.display()))?;
        let mut entries = Vec::new();
        for item in rd.flatten() {
            let name = item.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let Ok(meta) = item.metadata() else {
                continue;
            };
            let is_dir = meta.is_dir();
            let size_bytes = if is_dir { 0 } else { meta.len() };
            let modified_ms = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            entries.push(RemoteFileEntry {
                name,
                path: item.path().to_string_lossy().into_owned(),
                is_dir,
                size_bytes,
                modified_ms,
            });
        }
        entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        let parent_path = canonical
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.to_string_lossy().into_owned())
            .or_else(|| {
                if cfg!(target_os = "windows") {
                    Some("@drives".into())
                } else {
                    None
                }
            });
        Ok(RemoteFilesListing {
            target_id: "local".into(),
            current_path: canonical.to_string_lossy().into_owned(),
            parent_path,
            entries,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Creates a new local directory inside the left file pane.
#[tauri::command]
pub async fn create_local_dir(path: String) -> Result<(), String> {
    let p = PathBuf::from(path.trim());
    if p.as_os_str().is_empty() || p.parent().is_none() {
        return Err("invalid directory path".into());
    }
    tokio::task::spawn_blocking(move || std::fs::create_dir_all(&p).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

/// Deletes a local file or directory from the left file pane.
#[tauri::command]
pub async fn delete_local_file(path: String) -> Result<(), String> {
    let p = PathBuf::from(path.trim());
    if p.as_os_str().is_empty() || p.parent().is_none() {
        return Err("refusing to delete root path".into());
    }
    tokio::task::spawn_blocking(move || {
        let meta = std::fs::metadata(&p).map_err(|e| e.to_string())?;
        if meta.is_dir() {
            std::fs::remove_dir_all(&p).map_err(|e| e.to_string())
        } else {
            std::fs::remove_file(&p).map_err(|e| e.to_string())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Lists remote device files & directories over KRP v1 (`ListFiles`).
#[tauri::command]
pub async fn list_remote_files(
    host_id: String,
    target_id: String,
    path: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<RemoteFilesListing, String> {
    let client = get_client(&state, &host_id)?;
    client.list_files(&target_id, path.as_deref()).await
}

/// Creates a directory on the remote device over KRP v1 (`CreateDir`).
#[tauri::command]
pub async fn create_remote_dir(
    host_id: String,
    target_id: String,
    path: String,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    let client = get_client(&state, &host_id)?;
    client.create_dir(&target_id, &path).await
}

/// Deletes a file or directory on the remote device over KRP v1 (`DeleteFile`).
#[tauri::command]
pub async fn delete_remote_file(
    host_id: String,
    target_id: String,
    path: String,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    let client = get_client(&state, &host_id)?;
    client.delete_file(&target_id, &path).await
}

/// Downloads a remote file in 256 KiB chunks into `local_dir` (defaulting to local Downloads/home).
#[tauri::command]
pub async fn pull_remote_file_to_local(
    host_id: String,
    target_id: String,
    remote_path: String,
    local_dir: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<RemoteInstallOutcome, String> {
    Box::pin(pull_remote_file_to_local_inner(
        host_id,
        target_id,
        remote_path,
        local_dir,
        state,
    ))
    .await
}

async fn pull_remote_file_to_local_inner(
    host_id: String,
    target_id: String,
    remote_path: String,
    local_dir: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<RemoteInstallOutcome, String> {
    let client = get_client(&state, &host_id)?;
    let dir = resolve_local_browse_dir(local_dir.as_deref().or(Some("@downloads")), &state);
    let (saved_path, _bytes) = client
        .download_remote_file_to_dir(&target_id, &remote_path, &dir)
        .await?;
    Ok(RemoteInstallOutcome {
        package_name: None,
        detail: saved_path,
        instant_dedup_hit: false,
    })
}

/// Registers a remote Android app as a native desktop shortcut (`.app` / `.url`+`.ico` / `.desktop`)
/// and returns its artifact + iOS WebClip HTML helper (`docs/08` §7.2).
#[tauri::command]
pub async fn register_desktop_app_shortcut(
    req: RemoteShortcutRequest,
) -> Result<(CreatedShortcutArtifact, String), String> {
    let webclip = build_ios_webclip_html(&req);
    let artifact = tokio::task::spawn_blocking(move || create_native_remote_shortcut(&req))
        .await
        .map_err(|e| e.to_string())??;
    Ok((artifact, webclip))
}

#[tauri::command]
pub async fn open_standalone_remote_window(
    launch: RemoteAppLaunchUri,
    app: AppHandle,
) -> Result<(), String> {
    spawn_standalone_remote_window(&app, &launch)
}

#[tauri::command]
pub async fn open_settings_window(title: Option<String>, app: AppHandle) -> Result<(), String> {
    spawn_settings_window(&app, title.as_deref().unwrap_or("设置与安全"))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn open_vm_remote_window(
    host_id: String,
    target_id: String,
    title: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    dedicated_slot: Option<bool>,
    prefer_tabs: Option<bool>,
    hide_main_window: Option<bool>,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<(), String> {
    Box::pin(async move {
        let resolved_title = title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&target_id);
        let is_dedicated = dedicated_slot.unwrap_or(false);
        let created_new = spawn_vm_remote_window(
            &app,
            &host_id,
            &target_id,
            resolved_title,
            width.unwrap_or(1280),
            height.unwrap_or(720),
            is_dedicated,
            prefer_tabs.unwrap_or(true),
            None,
        )?;
        if hide_main_window.unwrap_or(false) && !is_dedicated {
            crate::desktop_tray::hide_main_window(&app, false);
        }
        if !created_new
            && let Ok(client) = get_client(&state, &host_id)
            && client.is_connected()
        {
            // Reusing an already-open window/tab: request an immediate IDR keyframe without clobbering
            // its negotiated H.264/HEVC codec list with a codec-less `subscribe_stream` call.
            let _ = client.request_keyframe();
        }
        Ok(())
    })
    .await
}

async fn teardown_or_disconnect_closed_host(
    app: &AppHandle,
    state: &RemoteAppState,
    hid: &str,
    target_ids: Vec<String>,
    other_viewing: bool,
    disconnect_host: bool,
) {
    if other_viewing {
        for tid in target_ids {
            if !tid.is_empty()
                && !state.has_any_other_window_viewing_target(hid, &tid, None)
                && state.take_created_virtual_display(hid, &tid)
                && let Ok(cli) = get_client(state, hid)
            {
                crate::teardown_remote_virtual_displays(&cli, vec![tid]).await;
            }
        }
        return;
    }
    if disconnect_host {
        state.clear_all_streams_for_host(hid);
        let vids = state.take_created_virtual_displays_for_host(hid);
        let existing_cli = state
            .clients
            .lock()
            .ok()
            .and_then(|map| map.get(hid).cloned());
        if let Some(cli) = existing_cli
            && state.should_preserve_client_for_background_services(hid, &cli)
        {
            crate::teardown_remote_virtual_displays(&cli, vids).await;
            let _ = cli.unsubscribe_stream().await;
        } else {
            state.clear_silent_upgrade_backoff(hid);
            let removed_client = state
                .clients
                .lock()
                .ok()
                .and_then(|mut map| map.remove(hid));
            close_remote_windows_for_host(app, hid);
            let _ = app.emit(
                "remote-host-manually-disconnected",
                serde_json::json!({ "host_id": hid }),
            );
            if let Some(c) = removed_client {
                crate::teardown_remote_virtual_displays(&c, vids).await;
                c.disconnect();
            }
        }
    }
}

fn close_current_remote_window_fut<'a>(
    host_id: Option<String>,
    disconnect_host: Option<bool>,
    window: tauri::WebviewWindow,
    state: State<'a, RemoteAppState>,
    app: AppHandle,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), String>> + Send + 'a>> {
    Box::pin(async move {
        #[cfg(not(mobile))]
        if window.label() != "main" && window.label() != crate::desktop_tray::HOST_GUARD_WINDOW_LABEL
        {
            let _ = window.hide();
        }
        let no_standalone_left = {
            #[cfg(not(mobile))]
            {
                let tracked = untrack_remote_vm_window(&app, window.label());
                let empty_left = state
                    .standalone_windows
                    .lock()
                    .ok()
                    .is_some_and(|m| m.is_empty());
                let disconnect = disconnect_host.unwrap_or(true);
                if tracked.is_empty() {
                    if let Some(hid) = host_id.filter(|s| !s.trim().is_empty()) {
                        let other_viewing = state.has_any_other_window_viewing_host(
                            &hid,
                            Some(window.label()),
                        );
                        teardown_or_disconnect_closed_host(
                            &app,
                            &state,
                            &hid,
                            Vec::new(),
                            other_viewing,
                            disconnect,
                        )
                        .await;
                    }
                } else {
                    for UntrackedWindowHost {
                        host_id: tracked_hid,
                        target_ids,
                        other_viewing,
                    } in tracked
                    {
                        teardown_or_disconnect_closed_host(
                            &app,
                            &state,
                            &tracked_hid,
                            target_ids,
                            other_viewing,
                            disconnect,
                        )
                        .await;
                    }
                }
                empty_left
            }
            #[cfg(mobile)]
            {
                let empty_left = state
                    .standalone_windows
                    .lock()
                    .ok()
                    .is_some_and(|m| m.is_empty());
                if let Some(hid) = host_id.filter(|s| !s.trim().is_empty()) {
                    teardown_or_disconnect_closed_host(
                        &app,
                        &state,
                        &hid,
                        Vec::new(),
                        false,
                        disconnect_host.unwrap_or(true),
                    )
                    .await;
                }
                empty_left
            }
        };
        #[cfg(not(mobile))]
        if window.label() != "main" && window.label() != crate::desktop_tray::HOST_GUARD_WINDOW_LABEL
        {
            crate::safely_close_webview_window(window);
            if no_standalone_left && !crate::desktop_tray::is_quitting() {
                crate::desktop_tray::show_main_window(&app, None);
            }
        }
        #[cfg(mobile)]
        {
            let _ = (window, no_standalone_left);
        }
        Ok(())
    })
}

#[tauri::command(async)]
pub fn close_current_remote_window<'a>(
    host_id: Option<String>,
    disconnect_host: Option<bool>,
    window: tauri::WebviewWindow,
    state: State<'a, RemoteAppState>,
    app: AppHandle,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), String>> + Send + 'a>> {
    close_current_remote_window_fut(host_id, disconnect_host, window, state, app)
}

#[tauri::command]
pub fn get_stage_window_tabs(
    window: tauri::WebviewWindow,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<StageWindowTabsPayload, String> {
    #[cfg(mobile)]
    {
        let _ = (&state, &app);
        Ok(StageWindowTabsPayload {
            window_label: window.label().to_owned(),
            tabs: Vec::new(),
            active_index: 0,
            dedicated_slot: false,
        })
    }
    #[cfg(not(mobile))]
    {
        use tauri::Manager;
        let mut wins = state
            .standalone_windows
            .lock()
            .map_err(|_| "standalone window lock poisoned".to_owned())?;
        wins.retain(|lbl, e| e.building || app.get_webview_window(lbl).is_some());
        if let Some(entry) = wins.get(window.label()) {
            Ok(entry.to_tabs_payload(window.label()))
        } else {
            Ok(StageWindowTabsPayload {
                window_label: window.label().to_owned(),
                tabs: Vec::new(),
                active_index: 0,
                dedicated_slot: false,
            })
        }
    }
}

#[tauri::command]
pub fn list_open_stage_windows(
    window: tauri::WebviewWindow,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<Vec<StageWindowSummary>, String> {
    #[cfg(mobile)]
    {
        let _ = (&window, &state, &app);
        Ok(Vec::new())
    }
    #[cfg(not(mobile))]
    {
        use tauri::Manager;
        let _ = &window;
        let mut wins = state
            .standalone_windows
            .lock()
            .map_err(|_| "standalone window lock poisoned".to_owned())?;
        wins.retain(|lbl, e| e.building || app.get_webview_window(lbl).is_some());
        let mut items: Vec<(u64, StageWindowSummary)> = wins
            .iter()
            .filter(|(lbl, e)| {
                crate::is_stage_remote_window_label(lbl)
                    && !e.building
                    && !e.dedicated_slot
                    && !e.tabs.is_empty()
                    && app.get_webview_window(lbl).is_some()
            })
            .map(|(lbl, e)| {
                let active = e.active_tab();
                (
                    e.last_focused_seq,
                    StageWindowSummary {
                        window_label: lbl.clone(),
                        active_host_id: active
                            .map(|t| t.host_id.clone())
                            .unwrap_or_else(|| e.host_id.clone()),
                        active_title: active.map(|t| t.title.clone()).unwrap_or_default(),
                        tabs: e.tabs.clone(),
                        dedicated_slot: e.dedicated_slot,
                    },
                )
            })
            .collect();
        items.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.window_label.cmp(&b.1.window_label))
        });
        Ok(items.into_iter().map(|(_, s)| s).collect())
    }
}

#[tauri::command(async)]
pub fn activate_stage_window_tab(
    host_id: String,
    target_id: String,
    window: tauri::WebviewWindow,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<StageWindowTabsPayload, String> {
    let _ = &app;
    let focus_seq = {
        #[cfg(not(mobile))]
        {
            crate::next_window_focus_seq()
        }
        #[cfg(mobile)]
        {
            0
        }
    };
    let (payload, active_title, active_host_id) =
        state.activate_stage_tab_in_state(window.label(), &host_id, &target_id, focus_seq)?;
    state.record_window_stream(window.label(), &active_host_id);
    #[cfg(not(mobile))]
    if !active_title.is_empty() {
        let _ = window.set_title(&active_title);
    }
    #[cfg(mobile)]
    let _ = &active_title;
    let _ = window.emit("stage-window-tabs-updated", &payload);
    if let Ok(cli) = get_client(&state, &active_host_id)
        && cli.is_connected()
    {
        let _ = cli.request_keyframe();
    }
    Ok(payload)
}

#[tauri::command]
pub fn update_stage_window_tab_target(
    host_id: String,
    target_id: String,
    title: Option<String>,
    window: tauri::WebviewWindow,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<StageWindowTabsPayload, String> {
    let _ = &app;
    let (payload, active_title) = state.update_stage_tab_target_in_state(
        window.label(),
        &host_id,
        &target_id,
        title.as_deref(),
    )?;
    let clean_tid = target_id.trim();
    if !clean_tid.is_empty()
        && let Ok(slots) = state.window_display_slots.lock()
        && let Some(binding) = slots.get(&(window.label().to_owned(), host_id.clone()))
        && let Ok(mut bt) = binding.bound_target.lock()
    {
        *bt = Some(clean_tid.to_owned());
    }
    #[cfg(not(mobile))]
    if !active_title.is_empty() {
        let _ = window.set_title(&active_title);
    }
    #[cfg(mobile)]
    let _ = &active_title;
    let _ = window.emit("stage-window-tabs-updated", &payload);
    Ok(payload)
}

#[tauri::command]
pub fn reorder_stage_window_tab(
    from_index: usize,
    to_index: usize,
    window: tauri::WebviewWindow,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<StageWindowTabsPayload, String> {
    let _ = &app;
    let (payload, active_title) =
        state.reorder_stage_tab_in_state(window.label(), from_index, to_index)?;
    #[cfg(not(mobile))]
    if !active_title.is_empty() {
        let _ = window.set_title(&active_title);
    }
    #[cfg(mobile)]
    let _ = &active_title;
    let _ = window.emit("stage-window-tabs-updated", &payload);
    Ok(payload)
}

fn close_stage_window_tab_fut<'a>(
    host_id: String,
    target_id: Option<String>,
    disconnect_host: Option<bool>,
    window: tauri::WebviewWindow,
    state: State<'a, RemoteAppState>,
    app: AppHandle,
) -> std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<StageWindowTabsPayload, String>> + Send + 'a>,
> {
    Box::pin(async move {
        let label = window.label().to_owned();
        let Some(outcome) =
            state.remove_stage_tab_in_state(&label, &host_id, target_id.as_deref())?
        else {
            if state
                .standalone_windows
                .lock()
                .ok()
                .is_some_and(|m| m.contains_key(&label))
            {
                return get_stage_window_tabs(window, state, app);
            }
            close_current_remote_window_fut(Some(host_id), disconnect_host, window, state, app)
                .await?;
            return Ok(StageWindowTabsPayload {
                window_label: label,
                tabs: Vec::new(),
                active_index: 0,
                dedicated_slot: false,
            });
        };

        if outcome.remaining_count == 0 {
            let dedicated_slot = state
                .standalone_windows
                .lock()
                .ok()
                .and_then(|m| m.get(&label).map(|e| e.dedicated_slot))
                .unwrap_or(false);
            close_current_remote_window_fut(
                Some(outcome.removed_tab.host_id),
                disconnect_host,
                window,
                state,
                app,
            )
            .await?;
            return Ok(StageWindowTabsPayload {
                window_label: label,
                tabs: Vec::new(),
                active_index: 0,
                dedicated_slot,
            });
        }

        let removed_hid = outcome.removed_tab.host_id.clone();
        let removed_tid = outcome.removed_tab.target_id.clone();
        let taken_slot = if !outcome.remaining_has_same_host {
            state.clear_window_stream(&label, Some(&removed_hid));
            state.take_window_display_slot(&label, &removed_hid)
        } else {
            None
        };

        let payload = if let Some((next_payload, next_title, next_host)) = outcome.next_payload {
            if !next_host.is_empty() {
                state.record_window_stream(&label, &next_host);
            }
            #[cfg(not(mobile))]
            if !next_title.is_empty() {
                let _ = window.set_title(&next_title);
            }
            #[cfg(mobile)]
            let _ = &next_title;
            let _ = window.emit("stage-window-tabs-updated", &next_payload);
            next_payload
        } else {
            StageWindowTabsPayload {
                window_label: label.clone(),
                tabs: Vec::new(),
                active_index: 0,
                dedicated_slot: false,
            }
        };

        let other_viewing = state.has_any_other_window_viewing_host(&removed_hid, None);
        if other_viewing {
            if let Some((binding, _)) = taken_slot
                && binding.slot >= 1
                && let Ok(cli) = get_client(&state, &removed_hid)
            {
                if let Some(tid) = binding.bound_target.lock().ok().and_then(|g| g.clone()) {
                    let _ = cli.release_target_slot(&tid);
                }
                let _ = cli.unsubscribe_stream_slot(binding.slot).await;
            }
            if !removed_tid.is_empty()
                && !state.has_any_other_window_viewing_target(
                    &removed_hid,
                    &removed_tid,
                    None,
                )
                && state.take_created_virtual_display(&removed_hid, &removed_tid)
                && let Ok(cli) = get_client(&state, &removed_hid)
            {
                crate::teardown_remote_virtual_displays(&cli, vec![removed_tid]).await;
            }
        } else if disconnect_host.unwrap_or(true) {
            teardown_or_disconnect_closed_host(
                &app,
                &state,
                &removed_hid,
                vec![removed_tid],
                false,
                true,
            )
            .await;
        } else {
            let vids = state.take_created_virtual_displays_for_host(&removed_hid);
            if let Ok(cli) = get_client(&state, &removed_hid) {
                crate::teardown_remote_virtual_displays(&cli, vids).await;
                let _ = cli.unsubscribe_stream().await;
            }
        }

        Ok(payload)
    })
}

#[tauri::command(async)]
pub fn close_stage_window_tab<'a>(
    host_id: String,
    target_id: Option<String>,
    disconnect_host: Option<bool>,
    window: tauri::WebviewWindow,
    state: State<'a, RemoteAppState>,
    app: AppHandle,
) -> std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<StageWindowTabsPayload, String>> + Send + 'a>,
> {
    close_stage_window_tab_fut(host_id, target_id, disconnect_host, window, state, app)
}

#[cfg(not(mobile))]
fn detach_stage_tab_to_window_inner(
    host_id: &str,
    target_id: Option<&str>,
    initial_position: Option<(i32, i32)>,
    window: &tauri::WebviewWindow,
    state: &RemoteAppState,
    app: &AppHandle,
) -> Result<StageTabDropActionResult, String> {
    let src_label = window.label();
    let Some(outcome) = state.remove_stage_tab_in_state(src_label, host_id, target_id)? else {
        return Ok(StageTabDropActionResult {
            action: "none".to_owned(),
            target_window_label: None,
        });
    };
    if outcome.remaining_count == 0 {
        return Ok(StageTabDropActionResult {
            action: "none".to_owned(),
            target_window_label: None,
        });
    }
    let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
    let (win_w, win_h) = window
        .inner_size()
        .ok()
        .map(|s| {
            (
                ((f64::from(s.width) / scale).round() as u32).max(420),
                ((f64::from(s.height) / scale).round() as u32).max(360),
            )
        })
        .unwrap_or((1200, 713));

    let removed_tab = outcome.removed_tab;
    let new_lbl = match crate::build_and_register_vm_remote_window(
        app,
        state,
        &removed_tab.host_id,
        &removed_tab.target_id,
        &removed_tab.title,
        win_w,
        win_h,
        false,
        initial_position,
    ) {
        Ok(lbl) => lbl,
        Err(err) => {
            if let Ok(mut wins) = state.standalone_windows.lock()
                && let Some(src_entry) = wins.get_mut(src_label)
            {
                src_entry.tabs.push(removed_tab);
                src_entry.active_index = src_entry.tabs.len() - 1;
                src_entry.sync_active_fields();
            }
            return Err(err);
        }
    };

    if !outcome.remaining_has_same_host {
        state.transfer_window_display_slot(src_label, &new_lbl, &removed_tab.host_id);
    }
    state.record_window_stream(&new_lbl, &removed_tab.host_id);

    if let Some((src_payload, next_title, next_host)) = outcome.next_payload {
        if !outcome.remaining_has_same_host {
            state.clear_window_stream(src_label, Some(&removed_tab.host_id));
        }
        if !next_host.is_empty() {
            state.record_window_stream(src_label, &next_host);
        }
        if !next_title.is_empty() {
            let _ = window.set_title(&next_title);
        }
        let _ = window.emit("stage-window-tabs-updated", &src_payload);
    }

    if let Ok(cli) = get_client(state, &removed_tab.host_id)
        && cli.is_connected()
    {
        let _ = cli.request_keyframe();
    }

    Ok(StageTabDropActionResult {
        action: "detached".to_owned(),
        target_window_label: Some(new_lbl),
    })
}

#[cfg(not(mobile))]
fn merge_stage_tab_into_window_inner(
    host_id: &str,
    target_id: Option<&str>,
    target_window_label: &str,
    insert_index: Option<usize>,
    window: &tauri::WebviewWindow,
    state: &RemoteAppState,
    app: &AppHandle,
) -> Result<StageTabDropActionResult, String> {
    use tauri::Manager;
    let src_label = window.label();
    if src_label == target_window_label {
        return Ok(StageTabDropActionResult {
            action: "none".to_owned(),
            target_window_label: None,
        });
    }
    let Some(target_win) = app.get_webview_window(target_window_label) else {
        return Ok(StageTabDropActionResult {
            action: "none".to_owned(),
            target_window_label: None,
        });
    };
    let Some(outcome) = state.transfer_stage_tab_in_state(
        src_label,
        host_id,
        target_id,
        target_window_label,
        insert_index,
        crate::next_window_focus_seq(),
    )?
    else {
        return Ok(StageTabDropActionResult {
            action: "none".to_owned(),
            target_window_label: None,
        });
    };

    if outcome.src_emptied {
        state.clear_window_stream(src_label, None);
    } else if let Some((_, _, ref next_hid)) = outcome.src_payload {
        if !outcome.src_has_more_for_host {
            state.clear_window_stream(src_label, Some(&outcome.removed_tab.host_id));
        }
        if !next_hid.is_empty() {
            state.record_window_stream(src_label, next_hid);
        }
    }
    if !outcome.src_has_more_for_host {
        state.transfer_window_display_slot(
            src_label,
            target_window_label,
            &outcome.removed_tab.host_id,
        );
    }
    state.record_window_stream(target_window_label, &outcome.removed_tab.host_id);

    if !outcome.dst_title.is_empty() {
        let _ = target_win.set_title(&outcome.dst_title);
    }
    let _ = target_win.emit("stage-window-tabs-updated", &outcome.dst_payload);
    let _ = target_win.show();
    let _ = target_win.unminimize();
    let _ = target_win.set_focus();

    if let Some((src_payload, next_title, _)) = outcome.src_payload {
        if !next_title.is_empty() {
            let _ = window.set_title(&next_title);
        }
        let _ = window.emit("stage-window-tabs-updated", &src_payload);
    } else if outcome.src_emptied {
        crate::safely_close_webview_window(window.clone());
    }

    if let Ok(cli) = get_client(state, &outcome.removed_tab.host_id)
        && cli.is_connected()
    {
        let _ = cli.request_keyframe();
    }

    Ok(StageTabDropActionResult {
        action: "merged".to_owned(),
        target_window_label: Some(target_window_label.to_owned()),
    })
}

#[tauri::command(async)]
pub fn detach_stage_tab_to_window(
    host_id: String,
    target_id: Option<String>,
    drop_x: Option<f64>,
    drop_y: Option<f64>,
    window: tauri::WebviewWindow,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<StageTabDropActionResult, String> {
    #[cfg(mobile)]
    {
        let _ = (host_id, target_id, drop_x, drop_y, window, state, app);
        Ok(StageTabDropActionResult {
            action: "none".to_owned(),
            target_window_label: None,
        })
    }
    #[cfg(not(mobile))]
    {
        crate::clear_all_stage_merge_hovers(&app, &state);
        let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
        let initial_position = match (drop_x, drop_y) {
            (Some(x), Some(y)) if x.is_finite() && y.is_finite() => Some((
                (x - 160.0 * scale).round() as i32,
                (y - 20.0 * scale).round() as i32,
            )),
            _ => window
                .outer_position()
                .ok()
                .map(|p| {
                    (
                        p.x + (36.0 * scale).round() as i32,
                        p.y + (36.0 * scale).round() as i32,
                    )
                })
                .or_else(|| {
                    window.cursor_position().ok().map(|p| {
                        (
                            (p.x - 160.0 * scale).round() as i32,
                            (p.y - 20.0 * scale).round() as i32,
                        )
                    })
                }),
        };
        detach_stage_tab_to_window_inner(
            &host_id,
            target_id.as_deref(),
            initial_position,
            &window,
            &state,
            &app,
        )
    }
}

#[tauri::command(async)]
pub fn merge_stage_tab_into_window(
    host_id: String,
    target_window_label: String,
    insert_index: Option<usize>,
    window: tauri::WebviewWindow,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<StageTabDropActionResult, String> {
    #[cfg(mobile)]
    {
        let _ = (
            host_id,
            target_window_label,
            insert_index,
            window,
            state,
            app,
        );
        Ok(StageTabDropActionResult {
            action: "none".to_owned(),
            target_window_label: None,
        })
    }
    #[cfg(not(mobile))]
    {
        crate::clear_all_stage_merge_hovers(&app, &state);
        merge_stage_tab_into_window_inner(
            &host_id,
            None,
            &target_window_label,
            insert_index,
            &window,
            &state,
            &app,
        )
    }
}

#[tauri::command(async)]
pub fn merge_all_stage_windows_into_current(
    window: tauri::WebviewWindow,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<StageWindowTabsPayload, String> {
    #[cfg(mobile)]
    {
        get_stage_window_tabs(window, state, app)
    }
    #[cfg(not(mobile))]
    {
        use tauri::Manager;
        crate::clear_all_stage_merge_hovers(&app, &state);
        let dst_label = window.label().to_owned();
        let outcome = state.merge_all_stage_windows_in_state(
            &dst_label,
            crate::next_window_focus_seq(),
            |lbl| app.get_webview_window(lbl).is_some(),
        )?;
        for (src_lbl, host_ids) in outcome.sources {
            state.clear_window_stream(&src_lbl, None);
            for hid in host_ids {
                state.transfer_window_display_slot(&src_lbl, &dst_label, &hid);
            }
            if let Some(src_win) = app.get_webview_window(&src_lbl) {
                crate::safely_close_webview_window(src_win);
            }
        }
        if !outcome.dst_title.is_empty() {
            let _ = window.set_title(&outcome.dst_title);
        }
        let _ = window.emit("stage-window-tabs-updated", &outcome.dst_payload);
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        Ok(outcome.dst_payload)
    }
}

#[tauri::command]
pub fn probe_stage_tab_drop_target(
    host_id: String,
    client_x: f64,
    client_y: f64,
    tab_title: Option<String>,
    window: tauri::WebviewWindow,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<StageTabDropProbeResult, String> {
    #[cfg(mobile)]
    {
        let _ = (host_id, client_x, client_y, tab_title, window, state, app);
        Ok(StageTabDropProbeResult {
            target_window_label: None,
            target_window_title: None,
            insert_index: None,
            can_detach: false,
        })
    }
    #[cfg(not(mobile))]
    {
        let src_label = window.label();
        let (cursor_x, cursor_y) =
            crate::resolve_global_cursor_physical_pos(&window, client_x, client_y)?;
        let (matched, can_detach) = crate::hit_test_stage_window_candidates(
            &app,
            &state,
            src_label,
            cursor_x,
            cursor_y,
        );
        if let Some(ref hit) = matched {
            crate::update_stage_merge_hover_targets(
                &app,
                Some((
                    &hit.target_window_label,
                    src_label,
                    &host_id,
                    tab_title.as_deref(),
                    hit.insert_index,
                )),
            );
            Ok(StageTabDropProbeResult {
                target_window_label: Some(hit.target_window_label.clone()),
                target_window_title: hit.target_window_title.clone(),
                insert_index: Some(hit.insert_index),
                can_detach,
            })
        } else {
            crate::update_stage_merge_hover_targets(&app, None);
            Ok(StageTabDropProbeResult {
                target_window_label: None,
                target_window_title: None,
                insert_index: None,
                can_detach,
            })
        }
    }
}

#[tauri::command]
pub fn cancel_stage_tab_drag(
    window: tauri::WebviewWindow,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<(), String> {
    #[cfg(mobile)]
    {
        let _ = (window, state, app);
    }
    #[cfg(not(mobile))]
    {
        let _ = window;
        crate::clear_all_stage_merge_hovers(&app, &state);
    }
    Ok(())
}

#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub fn complete_stage_tab_drop(
    host_id: String,
    target_id: Option<String>,
    client_x: f64,
    client_y: f64,
    allow_detach: bool,
    window: tauri::WebviewWindow,
    state: State<'_, RemoteAppState>,
    app: AppHandle,
) -> Result<StageTabDropActionResult, String> {
    #[cfg(mobile)]
    {
        let _ = (
            host_id,
            target_id,
            client_x,
            client_y,
            allow_detach,
            window,
            state,
            app,
        );
        Ok(StageTabDropActionResult {
            action: "none".to_owned(),
            target_window_label: None,
        })
    }
    #[cfg(not(mobile))]
    {
        crate::clear_all_stage_merge_hovers(&app, &state);
        let src_label = window.label();
        let (cursor_x, cursor_y) =
            crate::resolve_global_cursor_physical_pos(&window, client_x, client_y)?;
        let (matched, can_detach) = crate::hit_test_stage_window_candidates(
            &app,
            &state,
            src_label,
            cursor_x,
            cursor_y,
        );
        if let Some(hit) = matched {
            return merge_stage_tab_into_window_inner(
                &host_id,
                target_id.as_deref(),
                &hit.target_window_label,
                Some(hit.insert_index),
                &window,
                &state,
                &app,
            );
        }
        if allow_detach && can_detach {
            let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
            let px = (cursor_x - 160.0 * scale).round() as i32;
            let py = (cursor_y - 20.0 * scale).round() as i32;
            return detach_stage_tab_to_window_inner(
                &host_id,
                target_id.as_deref(),
                Some((px, py)),
                &window,
                &state,
                &app,
            );
        }
        Ok(StageTabDropActionResult {
            action: "none".to_owned(),
            target_window_label: None,
        })
    }
}

#[tauri::command]
pub fn list_builtin_keymap_presets() -> Vec<BuiltinKeymapSummary> {
    BUILTIN_PROFILES
        .iter()
        .map(|p| {
            let binding_count = builtin_profile(p.id, "com.kukuvm.default")
                .map(|prof| prof.bindings.len())
                .unwrap_or(0);
            BuiltinKeymapSummary {
                id: p.id.to_owned(),
                name: p.display_name.to_owned(),
                binding_count,
            }
        })
        .collect()
}

#[tauri::command]
pub fn get_builtin_keymap_profile(preset_id: String, package_name: String) -> Result<KeymapProfile, String> {
    builtin_profile(&preset_id, &package_name).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn take_pending_launch_uri(state: State<'_, RemoteAppState>) -> Option<RemoteAppLaunchUri> {
    state
        .pending_launch
        .lock()
        .ok()
        .and_then(|mut s| s.take())
}

#[tauri::command]
pub fn take_pending_package_paths(state: State<'_, RemoteAppState>) -> Vec<String> {
    state
        .pending_packages
        .lock()
        .map(|mut q| std::mem::take(&mut *q))
        .unwrap_or_default()
}

#[tauri::command]
pub async fn get_agent_host_status(
    state: State<'_, RemoteAppState>,
) -> Result<AgentHostStatusView, String> {
    Ok(kuku_remote_backend::ops::get_agent_host_status_inner(&state))
}

#[tauri::command]
pub async fn set_agent_security_pin(
    pin: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<AgentHostStatusView, String> {
    Box::pin(kuku_remote_backend::ops::set_agent_security_pin(pin, &state)).await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn set_agent_security_options(
    dynamic_token_enabled: Option<bool>,
    manual_approval_enabled: Option<bool>,
    require_verify_for_same_account: Option<bool>,
    lan_only_mode: Option<bool>,
    guard_banner_mode: Option<String>,
    require_piv_hardware_controller: Option<bool>,
    state: State<'_, RemoteAppState>,
) -> Result<AgentHostStatusView, String> {
    Box::pin(kuku_remote_backend::ops::set_agent_security_options(
        dynamic_token_enabled,
        manual_approval_enabled,
        require_verify_for_same_account,
        lan_only_mode,
        guard_banner_mode,
        require_piv_hardware_controller,
        &state,
    ))
    .await
}

#[tauri::command]
pub async fn rotate_agent_dynamic_token(
    state: State<'_, RemoteAppState>,
) -> Result<AgentHostStatusView, String> {
    Box::pin(kuku_remote_backend::ops::rotate_agent_dynamic_token(&state)).await
}

#[tauri::command]
pub async fn resolve_incoming_control_approval(
    request_id: String,
    approved: bool,
    state: State<'_, RemoteAppState>,
) -> Result<AgentHostStatusView, String> {
    Box::pin(kuku_remote_backend::ops::resolve_incoming_control_approval(
        request_id,
        approved,
        &state,
    ))
    .await
}

#[tauri::command]
pub fn list_trusted_controllers(
    state: State<'_, RemoteAppState>,
) -> Vec<kuku_proto::TrustedControllerEntry> {
    kuku_remote_backend::ops::list_trusted_controllers(&state)
}

#[tauri::command]
pub fn revoke_trusted_controller(
    id_or_pubkey: String,
    state: State<'_, RemoteAppState>,
) -> Result<Vec<kuku_proto::TrustedControllerEntry>, String> {
    kuku_remote_backend::ops::revoke_trusted_controller(id_or_pubkey, &state)
}

#[tauri::command]
pub fn clear_trusted_controllers(
    state: State<'_, RemoteAppState>,
) -> Result<usize, String> {
    kuku_remote_backend::ops::clear_trusted_controllers(&state)
}

#[tauri::command]
pub fn list_security_audit_logs(
    limit: Option<usize>,
    state: State<'_, RemoteAppState>,
) -> Vec<kuku_proto::SecurityAuditRecord> {
    kuku_remote_backend::ops::list_security_audit_logs(limit, &state)
}

#[tauri::command]
pub async fn stop_all_agent_sessions(
    reason: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<AgentHostStatusView, String> {
    Box::pin(kuku_remote_backend::ops::stop_all_agent_sessions(reason, &state)).await
}

#[tauri::command]
pub async fn disconnect_active_agent_sessions(
    reason: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<AgentHostStatusView, String> {
    Box::pin(kuku_remote_backend::ops::disconnect_active_agent_sessions(
        reason, &state,
    ))
    .await
}

#[tauri::command]
pub async fn resume_agent_hosting(
    state: State<'_, RemoteAppState>,
) -> Result<AgentHostStatusView, String> {
    Box::pin(kuku_remote_backend::ops::resume_agent_hosting(&state)).await
}

#[tauri::command]
pub async fn set_local_device_name(
    device_name: Option<String>,
    _app: AppHandle,
    state: State<'_, RemoteAppState>,
) -> Result<AgentHostStatusView, String> {
    Box::pin(kuku_remote_backend::ops::set_local_device_name(device_name, &state)).await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn set_agent_host_preferences(
    remember_hosting_state: Option<bool>,
    launch_at_login: Option<bool>,
    close_to_tray: Option<bool>,
    silent_autostart: Option<bool>,
    lan_only_mode: Option<bool>,
    guard_banner_mode: Option<String>,
    _app: AppHandle,
    state: State<'_, RemoteAppState>,
) -> Result<AgentHostStatusView, String> {
    Box::pin(kuku_remote_backend::ops::set_agent_host_preferences(
        remember_hosting_state,
        launch_at_login,
        close_to_tray,
        silent_autostart,
        lan_only_mode,
        guard_banner_mode,
        &state,
    ))
    .await
}

#[tauri::command]
pub fn show_main_app_window(section: Option<String>, app: AppHandle) {
    crate::desktop_tray::show_main_window(&app, section.as_deref());
}

#[tauri::command]
pub fn hide_main_app_window(app: AppHandle) {
    crate::desktop_tray::hide_main_window(&app, true);
}

#[tauri::command]
pub fn toggle_main_app_window(section: Option<String>, app: AppHandle) -> bool {
    crate::desktop_tray::toggle_main_window(&app, section.as_deref())
}

#[tauri::command]
pub fn is_main_window_visible(app: AppHandle) -> bool {
    crate::desktop_tray::is_main_window_visible(&app)
}

#[tauri::command]
pub async fn set_host_guard_collapsed(collapsed: bool, app: AppHandle) -> Result<(), String> {
    crate::desktop_tray::set_guard_window_collapsed(&app, collapsed);
    Ok(())
}

#[tauri::command]
pub fn move_host_guard_window(dx: f64, dy: f64, app: AppHandle) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let now_ms = kuku_remote::now_epoch_ms();
        if now_ms.saturating_sub(crate::desktop_host::platform::last_remote_pointer_inject_ms())
            < 140
        {
            return Ok(());
        }
    }
    crate::desktop_tray::move_guard_window_by_delta(&app, dx, dy)
}

#[tauri::command]
pub async fn get_desktop_permissions() -> Result<crate::desktop_host::DesktopPermissionStatus, String> {
    Box::pin(kuku_remote_backend::ops::get_desktop_permissions()).await
}

#[tauri::command]
pub async fn get_macos_prelogin_status() -> Result<crate::autostart::MacosPreloginStatus, String> {
    Box::pin(kuku_remote_backend::ops::get_macos_prelogin_status()).await
}

#[tauri::command]
pub async fn install_macos_prelogin_service(
    state: State<'_, RemoteAppState>,
) -> Result<crate::autostart::MacosPreloginStatus, String> {
    Box::pin(kuku_remote_backend::ops::install_macos_prelogin_service(&state)).await
}

#[tauri::command]
pub async fn uninstall_macos_prelogin_service() -> Result<crate::autostart::MacosPreloginStatus, String> {
    Box::pin(kuku_remote_backend::ops::uninstall_macos_prelogin_service()).await
}

#[tauri::command]
pub async fn trigger_macos_filevault_authrestart() -> Result<(), String> {
    Box::pin(kuku_remote_backend::ops::trigger_macos_filevault_authrestart()).await
}

#[tauri::command]
pub async fn get_windows_prelogin_status() -> Result<crate::win_service::WindowsPreloginStatus, String> {
    Box::pin(kuku_remote_backend::ops::get_windows_prelogin_status()).await
}

#[tauri::command]
pub async fn install_windows_prelogin_service(
    state: State<'_, RemoteAppState>,
) -> Result<crate::win_service::WindowsPreloginStatus, String> {
    Box::pin(kuku_remote_backend::ops::install_windows_prelogin_service(&state)).await
}

#[tauri::command]
pub async fn uninstall_windows_prelogin_service() -> Result<crate::win_service::WindowsPreloginStatus, String> {
    Box::pin(kuku_remote_backend::ops::uninstall_windows_prelogin_service()).await
}

#[tauri::command]
pub async fn get_virtual_display_host_status() -> Result<crate::desktop_host::VirtualDisplayHostStatus, String> {
    Box::pin(kuku_remote_backend::ops::get_virtual_display_host_status()).await
}

#[tauri::command]
pub async fn set_headless_virtual_display_pref(
    enabled: bool,
    state: State<'_, RemoteAppState>,
) -> Result<crate::desktop_host::VirtualDisplayHostStatus, String> {
    Box::pin(kuku_remote_backend::ops::set_headless_virtual_display_pref(
        enabled, &state,
    ))
    .await
}

#[tauri::command]
pub async fn prepare_local_virtual_display_driver(
    activate_now: Option<bool>,
) -> Result<crate::desktop_host::VirtualDisplayHostStatus, String> {
    Box::pin(kuku_remote_backend::ops::prepare_local_virtual_display_driver(activate_now)).await
}

#[tauri::command]
pub async fn set_local_virtual_display_active(
    active: bool,
) -> Result<crate::desktop_host::VirtualDisplayHostStatus, String> {
    Box::pin(kuku_remote_backend::ops::set_local_virtual_display_active(active)).await
}

#[tauri::command]
pub async fn request_desktop_permission(
    kind: String,
    state: State<'_, RemoteAppState>,
) -> Result<crate::desktop_host::DesktopPermissionStatus, String> {
    Box::pin(kuku_remote_backend::ops::request_desktop_permission(kind, &state)).await
}

#[tauri::command]
pub async fn request_mobile_screen_capture(app: AppHandle) -> Result<serde_json::Value, String> {
    #[cfg(all(target_os = "android", feature = "role-agent"))]
    {
        use tauri::Manager;
        let Some(handle) = app.try_state::<crate::KukuAndroidAgentHandle>() else {
            return Err("当前版本未启用手机被控组件（请安装 KuKu 远程全能版或守护版）".into());
        };
        let h_app = app.clone();
        tokio::task::spawn_blocking(move || {
            let h = h_app
                .try_state::<crate::KukuAndroidAgentHandle>()
                .ok_or_else(|| "Android agent plugin unavailable".to_owned())?;
            h.0.run_mobile_plugin::<serde_json::Value>("requestScreenCapture", serde_json::json!({}))
                .map_err(|e| format!("开启屏幕录制失败: {e}"))
        })
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| {
            let _ = handle;
            r
        })
    }
    #[cfg(target_os = "ios")]
    {
        let _ = app;
        unsafe extern "C" {
            fn kuku_ios_start_screen_capture() -> i32;
        }
        tokio::task::spawn_blocking(move || {
            let ok = unsafe { kuku_ios_start_screen_capture() != 0 };
            if ok {
                Ok(serde_json::json!({ "capturing": true }))
            } else {
                Err("iOS ReplayKit 屏幕共享未授权或被取消".to_owned())
            }
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[cfg(not(any(all(target_os = "android", feature = "role-agent"), target_os = "ios")))]
    {
        let _ = app;
        Err("mobile screen capture is only supported on Android (Full/Agent) and iOS".into())
    }
}

#[tauri::command]
pub fn open_mobile_permission_wizard(
    step: String,
    app: AppHandle,
) -> Result<serde_json::Value, String> {
    #[cfg(all(target_os = "android", feature = "role-agent"))]
    {
        use tauri::Manager;
        let Some(handle) = app.try_state::<crate::KukuAndroidAgentHandle>() else {
            return Err("当前版本未启用手机被控组件".into());
        };
        handle
            .0
            .run_mobile_plugin::<serde_json::Value>(
                "openPermissionWizard",
                serde_json::json!({ "step": step }),
            )
            .map_err(|e| format!("无法打开权限引导: {e}"))
    }
    #[cfg(not(all(target_os = "android", feature = "role-agent")))]
    {
        let _ = (step, app);
        Ok(serde_json::json!({ "opened": false }))
    }
}

#[tauri::command]
pub fn set_mobile_system_bar_theme(light: bool, app: AppHandle) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        #[cfg(feature = "role-agent")]
        if let Some(handle) = app.try_state::<crate::KukuAndroidAgentHandle>() {
            let _ = handle.0.run_mobile_plugin::<serde_json::Value>(
                "setSystemBarTheme",
                serde_json::json!({ "light": light }),
            );
            return Ok(());
        }
        #[cfg(feature = "role-controller")]
        if let Some(handle) = app.try_state::<crate::KukuAndroidControllerHandle>() {
            let _ = handle.0.run_mobile_plugin::<serde_json::Value>(
                "setSystemBarTheme",
                serde_json::json!({ "light": light }),
            );
            return Ok(());
        }
    }
    let _ = (light, app);
    Ok(())
}

#[tauri::command]
pub fn check_mobile_biometric(app: AppHandle) -> bool {
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        #[cfg(feature = "role-agent")]
        if let Some(handle) = app.try_state::<crate::KukuAndroidAgentHandle>()
            && let Ok(res) =
                handle
                    .0
                    .run_mobile_plugin::<serde_json::Value>("checkBiometric", serde_json::json!({}))
            {
                return res
                    .get("available")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
            }
        #[cfg(feature = "role-controller")]
        if let Some(handle) = app.try_state::<crate::KukuAndroidControllerHandle>()
            && let Ok(res) =
                handle
                    .0
                    .run_mobile_plugin::<serde_json::Value>("checkBiometric", serde_json::json!({}))
            {
                return res
                    .get("available")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
            }
        false
    }
    #[cfg(target_os = "ios")]
    {
        let _ = app;
        unsafe extern "C" {
            fn kuku_ios_biometric_available() -> i32;
        }
        unsafe { kuku_ios_biometric_available() != 0 }
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let _ = app;
        false
    }
}

#[tauri::command]
pub async fn authenticate_mobile_biometric(
    title: Option<String>,
    subtitle: Option<String>,
    cancel_text: Option<String>,
    app: AppHandle,
) -> Result<bool, String> {
    #[cfg(target_os = "android")]
    {
        let t = title.unwrap_or_else(|| "KuKu 远程安全锁".into());
        let s = subtitle.unwrap_or_else(|| "请验证指纹或生物识别解锁".into());
        let c = cancel_text.unwrap_or_else(|| "使用密码/手势".into());
        tokio::task::spawn_blocking(move || {
            use tauri::Manager;
            #[cfg(feature = "role-agent")]
            if let Some(handle) = app.try_state::<crate::KukuAndroidAgentHandle>() {
                let res = handle
                    .0
                    .run_mobile_plugin::<serde_json::Value>(
                        "authenticateBiometric",
                        serde_json::json!({ "title": t, "subtitle": s, "cancelText": c }),
                    )
                    .map_err(|e| e.to_string())?;
                return Ok(res
                    .get("authenticated")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false));
            }
            #[cfg(feature = "role-controller")]
            if let Some(handle) = app.try_state::<crate::KukuAndroidControllerHandle>() {
                let res = handle
                    .0
                    .run_mobile_plugin::<serde_json::Value>(
                        "authenticateBiometric",
                        serde_json::json!({ "title": t, "subtitle": s, "cancelText": c }),
                    )
                    .map_err(|e| e.to_string())?;
                return Ok(res
                    .get("authenticated")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false));
            }
            Ok(false)
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[cfg(target_os = "ios")]
    {
        let _ = (title, cancel_text, app);
        let reason = subtitle.unwrap_or_else(|| "验证面容 ID 或触控 ID 以解锁 KuKu 远程".into());
        tokio::task::spawn_blocking(move || {
            unsafe extern "C" {
                fn kuku_ios_authenticate_biometric(reason_utf8: *const std::ffi::c_char) -> i32;
            }
            let cstr = std::ffi::CString::new(reason).unwrap_or_default();
            Ok(unsafe { kuku_ios_authenticate_biometric(cstr.as_ptr()) != 0 })
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let _ = (title, subtitle, cancel_text, app);
        Ok(false)
    }
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MobileCameraPermissionStatus {
    pub granted: bool,
    pub permanently_denied: bool,
    pub can_ask_again: bool,
}

#[tauri::command]
pub async fn ensure_mobile_camera_permission_detail(
    app: AppHandle,
    request: Option<bool>,
) -> Result<MobileCameraPermissionStatus, String> {
    #[cfg(target_os = "android")]
    {
        let should_request = request.unwrap_or(true);
        tokio::task::spawn_blocking(move || {
            #[cfg(any(feature = "role-agent", feature = "role-controller"))]
            use tauri::Manager;
            #[cfg(feature = "role-agent")]
            if let Some(handle) = app.try_state::<crate::KukuAndroidAgentHandle>() {
                let res = handle
                    .0
                    .run_mobile_plugin::<serde_json::Value>(
                        "ensureCameraPermission",
                        serde_json::json!({ "request": should_request }),
                    )
                    .map_err(|e| e.to_string())?;
                let granted = res.get("granted").and_then(|v| v.as_bool()).unwrap_or(false);
                let permanently_denied = res
                    .get("permanentlyDenied")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let can_ask_again = res
                    .get("canAskAgain")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(!granted && !permanently_denied);
                return Ok(MobileCameraPermissionStatus {
                    granted,
                    permanently_denied,
                    can_ask_again,
                });
            }
            #[cfg(feature = "role-controller")]
            if let Some(handle) = app.try_state::<crate::KukuAndroidControllerHandle>() {
                let res = handle
                    .0
                    .run_mobile_plugin::<serde_json::Value>(
                        "ensureCameraPermission",
                        serde_json::json!({ "request": should_request }),
                    )
                    .map_err(|e| e.to_string())?;
                let granted = res.get("granted").and_then(|v| v.as_bool()).unwrap_or(false);
                let permanently_denied = res
                    .get("permanentlyDenied")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let can_ask_again = res
                    .get("canAskAgain")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(!granted && !permanently_denied);
                return Ok(MobileCameraPermissionStatus {
                    granted,
                    permanently_denied,
                    can_ask_again,
                });
            }
            #[cfg(not(any(feature = "role-agent", feature = "role-controller")))]
            let _ = (&app, should_request);
            Ok(MobileCameraPermissionStatus {
                granted: false,
                permanently_denied: false,
                can_ask_again: true,
            })
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[cfg(target_os = "ios")]
    {
        let _ = (app, request);
        let granted = tokio::task::spawn_blocking(move || {
            unsafe extern "C" {
                fn kuku_ios_ensure_camera_permission() -> i32;
            }
            unsafe { kuku_ios_ensure_camera_permission() != 0 }
        })
        .await
        .map_err(|e| e.to_string())?;
        Ok(MobileCameraPermissionStatus {
            granted,
            permanently_denied: !granted,
            can_ask_again: false,
        })
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let _ = (app, request);
        Ok(MobileCameraPermissionStatus {
            granted: true,
            permanently_denied: false,
            can_ask_again: true,
        })
    }
}

#[tauri::command]
pub async fn ensure_mobile_camera_permission(app: AppHandle) -> bool {
    ensure_mobile_camera_permission_detail(app, Some(true))
        .await
        .map(|status| status.granted)
        .unwrap_or(false)
}

#[tauri::command]
pub async fn open_mobile_app_settings(app: AppHandle) -> Result<bool, String> {
    #[cfg(target_os = "android")]
    {
        tokio::task::spawn_blocking(move || {
            #[cfg(any(feature = "role-agent", feature = "role-controller"))]
            use tauri::Manager;
            #[cfg(feature = "role-agent")]
            if let Some(handle) = app.try_state::<crate::KukuAndroidAgentHandle>() {
                let res = handle
                    .0
                    .run_mobile_plugin::<serde_json::Value>(
                        "openAppSettings",
                        serde_json::json!({}),
                    )
                    .map_err(|e| e.to_string())?;
                return Ok(res.get("opened").and_then(|v| v.as_bool()).unwrap_or(false));
            }
            #[cfg(feature = "role-controller")]
            if let Some(handle) = app.try_state::<crate::KukuAndroidControllerHandle>() {
                let res = handle
                    .0
                    .run_mobile_plugin::<serde_json::Value>(
                        "openAppSettings",
                        serde_json::json!({}),
                    )
                    .map_err(|e| e.to_string())?;
                return Ok(res.get("opened").and_then(|v| v.as_bool()).unwrap_or(false));
            }
            #[cfg(not(any(feature = "role-agent", feature = "role-controller")))]
            let _ = &app;
            Ok(false)
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(false)
    }
}

#[cfg(target_os = "android")]
fn android_read_system_clipboard_snapshot(app: &AppHandle) -> Result<(String, u64, u64), String> {
    #[cfg(feature = "role-agent")]
    {
        use tauri::Manager;
        if let Some(handle) = app.try_state::<crate::KukuAndroidAgentHandle>()
            && let Ok(res) = handle.0.run_mobile_plugin::<serde_json::Value>(
                "getSystemClipboard",
                serde_json::json!({}),
            )
            && let Some(txt) = res.get("text").and_then(|v| v.as_str())
        {
            let seq = res.get("seq").and_then(|v| v.as_u64()).unwrap_or(0);
            let updated_at_ms = res
                .get("updatedAtMs")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            return Ok((txt.to_owned(), seq, updated_at_ms));
        }
    }
    #[cfg(feature = "role-controller")]
    {
        use tauri::Manager;
        if let Some(handle) = app.try_state::<crate::KukuAndroidControllerHandle>()
            && let Ok(res) = handle.0.run_mobile_plugin::<serde_json::Value>(
                "getSystemClipboard",
                serde_json::json!({}),
            )
            && let Some(txt) = res.get("text").and_then(|v| v.as_str())
        {
            let seq = res.get("seq").and_then(|v| v.as_u64()).unwrap_or(0);
            let updated_at_ms = res
                .get("updatedAtMs")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            return Ok((txt.to_owned(), seq, updated_at_ms));
        }
    }
    let _ = app;
    Err("clipboard_fallback".into())
}

#[cfg(target_os = "android")]
fn android_write_system_clipboard_text(app: &AppHandle, text: &str) -> Result<(), String> {
    #[cfg(feature = "role-agent")]
    {
        use tauri::Manager;
        if let Some(handle) = app.try_state::<crate::KukuAndroidAgentHandle>()
            && handle
                .0
                .run_mobile_plugin::<serde_json::Value>(
                    "setSystemClipboard",
                    serde_json::json!({ "text": text }),
                )
                .is_ok()
        {
            return Ok(());
        }
    }
    #[cfg(feature = "role-controller")]
    {
        use tauri::Manager;
        if let Some(handle) = app.try_state::<crate::KukuAndroidControllerHandle>()
            && handle
                .0
                .run_mobile_plugin::<serde_json::Value>(
                    "setSystemClipboard",
                    serde_json::json!({ "text": text }),
                )
                .is_ok()
        {
            return Ok(());
        }
    }
    let _ = (app, text);
    Err("clipboard_fallback".into())
}

#[tauri::command]
pub async fn read_local_clipboard_text(app: AppHandle) -> Result<String, String> {
    #[cfg(target_os = "ios")]
    {
        let _ = app;
        tokio::task::spawn_blocking(move || {
            unsafe extern "C" {
                fn kuku_ios_get_clipboard() -> *mut std::ffi::c_char;
                fn kuku_ios_free_str(ptr: *mut std::ffi::c_char);
            }
            let raw = unsafe { kuku_ios_get_clipboard() };
            if raw.is_null() {
                return Ok(String::new());
            }
            let txt = unsafe { std::ffi::CStr::from_ptr(raw) }
                .to_string_lossy()
                .into_owned();
            unsafe { kuku_ios_free_str(raw) };
            Ok(txt)
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[cfg(target_os = "android")]
    {
        android_read_system_clipboard_snapshot(&app).map(|(txt, _, _)| txt)
    }
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    {
        let _ = app;
        tokio::task::spawn_blocking(crate::desktop_host::get_clipboard)
            .await
            .map_err(|e| e.to_string())?
    }
}

#[tauri::command]
pub async fn read_local_clipboard_bundle(
    app: AppHandle,
    suppress_echo: Option<bool>,
) -> Result<crate::desktop_host::LocalClipboardBundle, String> {
    Box::pin(async move {
        let should_suppress = suppress_echo.unwrap_or(false);
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        let bundle = {
            let _ = app;
            tokio::task::spawn_blocking(crate::desktop_host::read_local_clipboard_bundle)
                .await
                .map_err(|e| e.to_string())??
        };
        #[cfg(target_os = "android")]
        let bundle = {
            let (text, seq, updated_at_ms) = android_read_system_clipboard_snapshot(&app)?;
            let kind = if text.is_empty() {
                "empty".to_owned()
            } else {
                "text".to_owned()
            };
            let age_ms = crate::desktop_host::clipboard_age_ms(updated_at_ms);
            crate::desktop_host::LocalClipboardBundle {
                kind,
                text,
                files: Vec::new(),
                seq,
                updated_at_ms,
                age_ms,
            }
        };
        #[cfg(target_os = "ios")]
        let bundle = {
            let _ = app;
            let skip_stale_unprompted = should_suppress;
            tokio::task::spawn_blocking(move || {
                unsafe extern "C" {
                    fn kuku_ios_get_clipboard_meta(
                        out_seq: *mut u64,
                        out_updated_at_ms: *mut u64,
                        out_has_strings: *mut i32,
                        out_is_cached: *mut i32,
                    );
                    fn kuku_ios_get_clipboard() -> *mut std::ffi::c_char;
                    fn kuku_ios_free_str(ptr: *mut std::ffi::c_char);
                }
                let mut seq = 0u64;
                let mut updated_at_ms = 0u64;
                let mut has_strings = 0i32;
                let mut is_cached = 0i32;
                unsafe {
                    kuku_ios_get_clipboard_meta(
                        &mut seq,
                        &mut updated_at_ms,
                        &mut has_strings,
                        &mut is_cached,
                    );
                }
                if has_strings == 0 || (skip_stale_unprompted && updated_at_ms == 0 && is_cached == 0)
                {
                    let age_ms = crate::desktop_host::clipboard_age_ms(updated_at_ms);
                    return Ok::<_, String>(crate::desktop_host::LocalClipboardBundle {
                        kind: "empty".to_owned(),
                        text: String::new(),
                        files: Vec::new(),
                        seq,
                        updated_at_ms,
                        age_ms,
                    });
                }
                let raw = unsafe { kuku_ios_get_clipboard() };
                let text = if raw.is_null() {
                    String::new()
                } else {
                    let s = unsafe { std::ffi::CStr::from_ptr(raw) }
                        .to_string_lossy()
                        .into_owned();
                    unsafe { kuku_ios_free_str(raw) };
                    s
                };
                let kind = if text.is_empty() {
                    "empty".to_owned()
                } else {
                    "text".to_owned()
                };
                let age_ms = crate::desktop_host::clipboard_age_ms(updated_at_ms);
                Ok(crate::desktop_host::LocalClipboardBundle {
                    kind,
                    text,
                    files: Vec::new(),
                    seq,
                    updated_at_ms,
                    age_ms,
                })
            })
            .await
            .map_err(|e| e.to_string())??
        };
        if should_suppress && is_suppressed_clipboard_echo(&bundle) {
            return Ok(crate::desktop_host::LocalClipboardBundle {
                kind: "empty".to_owned(),
                text: String::new(),
                files: Vec::new(),
                seq: bundle.seq,
                updated_at_ms: bundle.updated_at_ms,
                age_ms: bundle.age_ms,
            });
        }
        Ok(bundle)
    })
    .await
}

#[tauri::command]
pub async fn write_local_clipboard_text(text: String, app: AppHandle) -> Result<(), String> {
    #[cfg(target_os = "ios")]
    {
        let _ = app;
        tokio::task::spawn_blocking(move || {
            unsafe extern "C" {
                fn kuku_ios_set_clipboard(utf8: *const std::ffi::c_char) -> i32;
            }
            let cstr = std::ffi::CString::new(text).map_err(|e| e.to_string())?;
            if unsafe { kuku_ios_set_clipboard(cstr.as_ptr()) } != 0 {
                Ok(())
            } else {
                Err("UIPasteboard write failed".into())
            }
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[cfg(target_os = "android")]
    {
        android_write_system_clipboard_text(&app, &text)
    }
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    {
        let _ = app;
        tokio::task::spawn_blocking(move || crate::desktop_host::set_clipboard(&text))
            .await
            .map_err(|e| e.to_string())?
    }
}

#[tauri::command]
pub fn set_mobile_keep_screen_awake(enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "ios")]
    {
        unsafe extern "C" {
            fn kuku_ios_set_keep_screen_awake(enabled: i32);
        }
        unsafe {
            kuku_ios_set_keep_screen_awake(if enabled { 1 } else { 0 });
        }
    }
    #[cfg(not(target_os = "ios"))]
    let _ = enabled;
    Ok(())
}

#[tauri::command]
pub fn trigger_mobile_haptic(kind: Option<String>) -> Result<(), String> {
    #[cfg(target_os = "ios")]
    {
        let style = match kind.as_deref() {
            Some("medium") => 1,
            Some("rigid") | Some("heavy") => 2,
            _ => 0,
        };
        unsafe extern "C" {
            fn kuku_ios_haptic_tap(style: i32);
        }
        unsafe {
            kuku_ios_haptic_tap(style);
        }
    }
    #[cfg(not(target_os = "ios"))]
    let _ = kind;
    Ok(())
}

#[tauri::command]
pub async fn decode_qr_rgba_frame(
    width: u32,
    height: u32,
    rgba_base64: String,
) -> Result<Option<String>, String> {
    #[cfg(target_os = "ios")]
    {
        if width == 0 || height == 0 || width > 4096 || height > 4096 {
            return Ok(None);
        }
        let bytes = kuku_remote::base64_decode(&rgba_base64)
            .ok_or_else(|| "invalid base64 QR frame".to_owned())?;
        let expected = (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4);
        if bytes.len() < expected {
            return Ok(None);
        }
        tokio::task::spawn_blocking(move || {
            unsafe extern "C" {
                fn kuku_ios_decode_qr_rgba(
                    rgba: *const u8,
                    width: u32,
                    height: u32,
                ) -> *mut std::ffi::c_char;
                fn kuku_ios_free_str(ptr: *mut std::ffi::c_char);
            }
            let raw = unsafe { kuku_ios_decode_qr_rgba(bytes.as_ptr(), width, height) };
            if raw.is_null() {
                return Ok(None);
            }
            let txt = unsafe { std::ffi::CStr::from_ptr(raw) }
                .to_string_lossy()
                .trim()
                .to_owned();
            unsafe { kuku_ios_free_str(raw) };
            Ok((!txt.is_empty()).then_some(txt))
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[cfg(not(target_os = "ios"))]
    {
        let _ = (width, height, rgba_base64);
        Ok(None)
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct AndroidPipResult {
    pub entered: bool,
    pub permission_required: bool,
    pub supported: bool,
}

#[cfg(target_os = "ios")]
static IOS_PIP_APP_HANDLE: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();

#[cfg(target_os = "ios")]
unsafe extern "C" {
    fn kuku_ios_pip_register_callback(cb: extern "C" fn(i32));
    fn kuku_ios_pip_is_active() -> i32;
    fn kuku_ios_pip_set_auto_state(eligible: i32, width: u32, height: u32) -> i32;
    fn kuku_ios_pip_enter_now(width: u32, height: u32) -> i32;
    fn kuku_ios_pip_push_packet(pkt: *const u8, len: usize);
}

#[cfg(target_os = "ios")]
extern "C" fn on_ios_pip_state_changed(active: i32) {
    if let Some(app) = IOS_PIP_APP_HANDLE.get() {
        let flag = active != 0;
        let _ = app.emit("kuku-system-pip", serde_json::json!({ "active": flag }));
    }
}

#[cfg(target_os = "ios")]
fn extract_pkt_seq(pkt: &[u8]) -> Option<u32> {
    if pkt.len() >= 20 && u32::from_le_bytes([pkt[0], pkt[1], pkt[2], pkt[3]]) == 0x3436_3248 {
        return Some(u32::from_le_bytes([pkt[12], pkt[13], pkt[14], pkt[15]]));
    }
    if pkt.len() >= 12 {
        return Some(u32::from_le_bytes([pkt[8], pkt[9], pkt[10], pkt[11]]));
    }
    None
}

#[tauri::command]
pub fn set_android_auto_pip_state(
    app: AppHandle,
    state: State<'_, RemoteAppState>,
    eligible: bool,
    width: u32,
    height: u32,
    host_id: Option<String>,
) -> bool {
    #[cfg(target_os = "ios")]
    {
        use std::sync::atomic::Ordering;
        let _ = IOS_PIP_APP_HANDLE.set(app.clone());
        unsafe { kuku_ios_pip_register_callback(on_ios_pip_state_changed) };
        let pip_gen = state.ios_pip_gen.fetch_add(1, Ordering::SeqCst) + 1;
        let ok = unsafe {
            kuku_ios_pip_set_auto_state(i32::from(eligible), width.max(16), height.max(9)) != 0
        };
        if eligible
            && let Some(hid) = host_id.as_deref().map(str::trim).filter(|s| !s.is_empty())
            && let Ok(client) = get_client(&state, hid)
        {
            let gen_ref = Arc::clone(&state.ios_pip_gen);
            let mut rx = client.frames.subscribe_seq();
            tauri::async_runtime::spawn(async move {
                let mut last_seq = 0u32;
                let mut last_push = std::time::Instant::now()
                    .checked_sub(std::time::Duration::from_secs(1))
                    .unwrap_or_else(std::time::Instant::now);
                loop {
                    if gen_ref.load(Ordering::Acquire) != pip_gen || !client.is_connected() {
                        break;
                    }
                    let pip_active = unsafe { kuku_ios_pip_is_active() != 0 };
                    let pkt = client.frames.encode_live_packet(last_seq);
                    if !pkt.is_empty()
                        && let Some(seq) = extract_pkt_seq(&pkt)
                    {
                        last_seq = seq;
                        if pip_active || last_push.elapsed() >= std::time::Duration::from_millis(250) {
                            unsafe { kuku_ios_pip_push_packet(pkt.as_ptr(), pkt.len()) };
                            last_push = std::time::Instant::now();
                        }
                        if pip_active {
                            let _ = client.send_video_ack(kuku_proto::VideoFrameAck {
                                acked_seq: seq,
                                flags: 0,
                                render_delay_ms: 4,
                                rx_kbps_div8: 0,
                                jitter_ms: 0,
                            });
                        }
                    }
                    tokio::select! {
                        res = rx.changed() => {
                            if res.is_err() {
                                break;
                            }
                        }
                        _ = tokio::time::sleep(std::time::Duration::from_millis(if pip_active { 16 } else { 250 })) => {}
                    }
                }
            });
        }
        ok
    }
    #[cfg(target_os = "android")]
    {
        let _ = (state, host_id);
        use tauri::Manager;
        let payload = serde_json::json!({
            "eligible": eligible,
            "width": width.max(16),
            "height": height.max(9),
        });
        #[cfg(feature = "role-controller")]
        if let Some(handle) = app.try_state::<crate::KukuAndroidControllerHandle>()
            && let Ok(res) = handle.0.run_mobile_plugin::<serde_json::Value>("setAutoPipState", payload.clone()) {
                return res.get("allowed").and_then(|v| v.as_bool()).unwrap_or(false);
            }
        #[cfg(feature = "role-agent")]
        if let Some(handle) = app.try_state::<crate::KukuAndroidAgentHandle>()
            && let Ok(res) = handle.0.run_mobile_plugin::<serde_json::Value>("setAutoPipState", payload) {
                return res.get("allowed").and_then(|v| v.as_bool()).unwrap_or(false);
            }
        false
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let _ = (app, state, eligible, width, height, host_id);
        false
    }
}

#[tauri::command]
pub fn enter_android_pip_mode(
    app: AppHandle,
    width: u32,
    height: u32,
) -> AndroidPipResult {
    #[cfg(target_os = "ios")]
    {
        let _ = IOS_PIP_APP_HANDLE.set(app);
        unsafe { kuku_ios_pip_register_callback(on_ios_pip_state_changed) };
        let flags = unsafe { kuku_ios_pip_enter_now(width.max(16), height.max(9)) };
        AndroidPipResult {
            entered: (flags & 2) != 0,
            permission_required: false,
            supported: (flags & 1) != 0,
        }
    }
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        let payload = serde_json::json!({
            "eligible": true,
            "width": width.max(16),
            "height": height.max(9),
        });
        #[cfg(feature = "role-controller")]
        if let Some(handle) = app.try_state::<crate::KukuAndroidControllerHandle>()
            && let Ok(res) = handle.0.run_mobile_plugin::<serde_json::Value>("enterPipMode", payload.clone()) {
                return AndroidPipResult {
                    entered: res.get("entered").and_then(|v| v.as_bool()).unwrap_or(false),
                    permission_required: res.get("permissionRequired").and_then(|v| v.as_bool()).unwrap_or(false),
                    supported: res.get("supported").and_then(|v| v.as_bool()).unwrap_or(false),
                };
            }
        #[cfg(feature = "role-agent")]
        if let Some(handle) = app.try_state::<crate::KukuAndroidAgentHandle>()
            && let Ok(res) = handle.0.run_mobile_plugin::<serde_json::Value>("enterPipMode", payload) {
                return AndroidPipResult {
                    entered: res.get("entered").and_then(|v| v.as_bool()).unwrap_or(false),
                    permission_required: res.get("permissionRequired").and_then(|v| v.as_bool()).unwrap_or(false),
                    supported: res.get("supported").and_then(|v| v.as_bool()).unwrap_or(false),
                };
            }
        AndroidPipResult {
            entered: false,
            permission_required: false,
            supported: false,
        }
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let _ = (app, width, height);
        AndroidPipResult {
            entered: false,
            permission_required: false,
            supported: false,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct MobileOrientationResult {
    pub supported: bool,
    pub orientation: String,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct MobileImmersiveResult {
    pub supported: bool,
    pub immersive: bool,
}

#[tauri::command]
pub fn set_mobile_screen_orientation(
    app: AppHandle,
    orientation: String,
) -> MobileOrientationResult {
    let normalized = orientation.trim().to_ascii_lowercase();
    let orient = if normalized.is_empty() {
        "auto".to_owned()
    } else {
        normalized
    };
    #[cfg(target_os = "ios")]
    {
        let _ = app;
        unsafe extern "C" {
            fn kuku_ios_set_screen_orientation(
                orientation_utf8: *const std::os::raw::c_char,
            ) -> bool;
        }
        let supported = std::ffi::CString::new(orient.as_str())
            .map(|cstr| unsafe { kuku_ios_set_screen_orientation(cstr.as_ptr()) })
            .unwrap_or(false);
        MobileOrientationResult {
            supported,
            orientation: orient,
        }
    }
    #[cfg(target_os = "android")]
    {
        #[cfg(any(feature = "role-controller", feature = "role-agent"))]
        use tauri::Manager;
        let payload = serde_json::json!({ "orientation": orient });
        #[cfg(feature = "role-controller")]
        if let Some(handle) = app.try_state::<crate::KukuAndroidControllerHandle>()
            && let Ok(res) = handle
                .0
                .run_mobile_plugin::<serde_json::Value>("setScreenOrientation", payload.clone())
        {
            return MobileOrientationResult {
                supported: res
                    .get("supported")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true),
                orientation: res
                    .get("orientation")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&orient)
                    .to_owned(),
            };
        }
        #[cfg(feature = "role-agent")]
        if let Some(handle) = app.try_state::<crate::KukuAndroidAgentHandle>()
            && let Ok(res) = handle
                .0
                .run_mobile_plugin::<serde_json::Value>("setScreenOrientation", payload.clone())
        {
            return MobileOrientationResult {
                supported: res
                    .get("supported")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true),
                orientation: res
                    .get("orientation")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&orient)
                    .to_owned(),
            };
        }
        let _ = (app, payload);
        MobileOrientationResult {
            supported: false,
            orientation: orient,
        }
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let _ = app;
        MobileOrientationResult {
            supported: false,
            orientation: orient,
        }
    }
}

#[tauri::command]
pub fn set_mobile_immersive_system_bars(
    app: AppHandle,
    immersive: bool,
) -> MobileImmersiveResult {
    #[cfg(target_os = "ios")]
    {
        let _ = app;
        unsafe extern "C" {
            fn kuku_ios_set_immersive_system_bars(immersive: bool);
        }
        unsafe { kuku_ios_set_immersive_system_bars(immersive) };
        MobileImmersiveResult {
            supported: true,
            immersive,
        }
    }
    #[cfg(target_os = "android")]
    {
        #[cfg(any(feature = "role-controller", feature = "role-agent"))]
        use tauri::Manager;
        let payload = serde_json::json!({ "immersive": immersive });
        #[cfg(feature = "role-controller")]
        if let Some(handle) = app.try_state::<crate::KukuAndroidControllerHandle>()
            && let Ok(res) = handle
                .0
                .run_mobile_plugin::<serde_json::Value>("setImmersiveSystemBars", payload.clone())
        {
            return MobileImmersiveResult {
                supported: res
                    .get("supported")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true),
                immersive: res
                    .get("immersive")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(immersive),
            };
        }
        #[cfg(feature = "role-agent")]
        if let Some(handle) = app.try_state::<crate::KukuAndroidAgentHandle>()
            && let Ok(res) = handle
                .0
                .run_mobile_plugin::<serde_json::Value>("setImmersiveSystemBars", payload.clone())
        {
            return MobileImmersiveResult {
                supported: res
                    .get("supported")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true),
                immersive: res
                    .get("immersive")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(immersive),
            };
        }
        let _ = (app, payload);
        MobileImmersiveResult {
            supported: false,
            immersive,
        }
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let _ = app;
        MobileImmersiveResult {
            supported: false,
            immersive,
        }
    }
}

#[tauri::command]
pub fn get_dynamic_network_profile() -> kuku_proto::DynamicNetworkProfile {
    kuku_remote::active_network_profile()
}

#[tauri::command]
pub async fn sync_dynamic_network_profile(
    state: State<'_, RemoteAppState>,
) -> Result<kuku_proto::DynamicNetworkProfile, String> {
    let base_url = state
        .account
        .read()
        .ok()
        .and_then(|a| a.cloud_url.clone())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_OFFICIAL_CLOUD_URL.to_owned());
    kuku_remote::refresh_network_profile_from_cloud(&base_url).await
}

#[tauri::command]
pub fn get_hot_ui_boot_descriptor(
    state: State<'_, RemoteAppState>,
) -> crate::ota_updater::HotUiBootDescriptor {
    kuku_remote_backend::ops::get_hot_ui_boot_descriptor(&state)
}

#[tauri::command]
pub fn confirm_hot_ui_healthy(version: String, state: State<'_, RemoteAppState>) {
    kuku_remote_backend::ops::confirm_hot_ui_healthy(version, &state);
}

#[tauri::command]
pub fn report_hot_ui_boot_failure(
    version: String,
    reason: String,
    state: State<'_, RemoteAppState>,
) {
    kuku_remote_backend::ops::report_hot_ui_boot_failure(version, reason, &state);
}

#[tauri::command]
pub fn confirm_app_boot_healthy(state: State<'_, RemoteAppState>) {
    kuku_remote_backend::ops::confirm_app_boot_healthy(&state);
}

#[tauri::command]
pub fn get_ota_rollback_status(
    state: State<'_, RemoteAppState>,
) -> kuku_remote_backend::ota_rollback::OtaRollbackStatusView {
    kuku_remote_backend::ops::get_ota_rollback_status(&state)
}

#[tauri::command]
pub async fn rollback_last_hot_update(
    feedback: Option<kuku_remote_backend::ota_rollback::RollbackFeedbackInput>,
    state: State<'_, RemoteAppState>,
) -> Result<String, String> {
    Box::pin(kuku_remote_backend::ops::rollback_last_hot_update(
        feedback, &state,
    ))
    .await
}

#[tauri::command]
pub async fn flush_pending_rollback_feedback(
    state: State<'_, RemoteAppState>,
) -> Result<Option<kuku_proto::CloudFeedbackSubmitResponse>, String> {
    Box::pin(kuku_remote_backend::ops::flush_pending_rollback_feedback(&state)).await
}

#[tauri::command]
pub async fn submit_auto_rollback_feedback(
    input: kuku_remote_backend::ota_rollback::RollbackFeedbackInput,
    state: State<'_, RemoteAppState>,
) -> Result<kuku_proto::CloudFeedbackSubmitResponse, String> {
    Box::pin(kuku_remote_backend::ops::submit_auto_rollback_feedback(
        input, &state,
    ))
    .await
}

#[tauri::command]
pub fn dismiss_auto_rollback_notice(state: State<'_, RemoteAppState>) {
    kuku_remote_backend::ops::dismiss_auto_rollback_notice(&state);
}

#[tauri::command]
pub async fn check_app_update(
    state: State<'_, RemoteAppState>,
) -> Result<kuku_remote::AppUpdateCheckView, String> {
    Box::pin(kuku_remote_backend::ops::check_app_update(&state)).await
}

#[tauri::command]
pub fn open_external_url(app: AppHandle, url: String) -> Result<(), String> {
    use tauri::Manager;
    if let Some(st) = app.try_state::<RemoteAppState>() {
        return kuku_remote_backend::ops::open_external_url(st.ui_port().as_ref(), url);
    }
    kuku_remote_backend::ops::open_external_url(&crate::ui_port::NoopUiPort, url)
}

#[tauri::command]
pub async fn download_and_install_app_update(
    _app: AppHandle,
    state: State<'_, RemoteAppState>,
) -> Result<String, String> {
    Box::pin(kuku_remote_backend::ops::download_and_install_app_update(&state)).await
}

#[tauri::command]
pub async fn fetch_official_announcements(
    state: State<'_, RemoteAppState>,
) -> Result<Vec<kuku_remote::ClientAnnouncementItem>, String> {
    if is_pure_self_hosted_or_community_mode(&state) {
        return Ok(Vec::new());
    }
    let base = active_cloud_base_url(&state);
    CloudClient::new(&base)
        .fetch_public_announcements("kuku-remote")
        .await
}

#[tauri::command]
pub fn issue_remote_frame_ws_ticket(
    host_id: String,
    target_id: Option<String>,
    dedicated_slot: Option<bool>,
    window: tauri::WebviewWindow,
    state: State<'_, RemoteAppState>,
    _app: AppHandle,
) -> crate::FrameWsTicketView {
    let mut port = state
        .frame_ws_port
        .load(std::sync::atomic::Ordering::SeqCst);
    if port == 0 {
        port = crate::frame_ws::spawn_frame_ws_server(
            Arc::clone(&state.clients),
            state.frame_ws_tickets.clone(),
        );
        if port != 0 {
            state
                .frame_ws_port
                .store(port, std::sync::atomic::Ordering::SeqCst);
        }
    }
    let clean_hid = host_id.trim();
    let ticket = if port > 0 && !clean_hid.is_empty() {
        let cli_opt = get_client(&state, clean_hid).ok();
        let binding = state.resolve_or_assign_window_display_slot(
            window.label(),
            clean_hid,
            target_id.as_deref(),
            dedicated_slot.unwrap_or(false),
            cli_opt.as_deref(),
        );
        state
            .frame_ws_tickets
            .issue_for_slot(clean_hid, binding.slot, binding.bound_target)
    } else {
        String::new()
    };
    crate::FrameWsTicketView { port, ticket }
}

#[tauri::command]
pub async fn list_remote_terminals(
    host_id: String,
    target_id: String,
    state: State<'_, RemoteAppState>,
) -> Result<Vec<kuku_proto::RemoteTerminalSummary>, String> {
    let client = get_client(&state, &host_id)?;
    client.list_terminals(&target_id).await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn open_remote_terminal(
    host_id: String,
    target_id: String,
    custom_title: Option<String>,
    shell: Option<String>,
    cols: u16,
    rows: u16,
    cwd: Option<String>,
    persistent: Option<bool>,
    state: State<'_, RemoteAppState>,
) -> Result<crate::RemoteTerminalAttachedView, String> {
    Box::pin(open_remote_terminal_inner(
        host_id,
        target_id,
        custom_title,
        shell,
        cols,
        rows,
        cwd,
        persistent,
        state,
    ))
    .await
}

#[allow(clippy::too_many_arguments)]
async fn open_remote_terminal_inner(
    host_id: String,
    target_id: String,
    custom_title: Option<String>,
    shell: Option<String>,
    cols: u16,
    rows: u16,
    cwd: Option<String>,
    persistent: Option<bool>,
    state: State<'_, RemoteAppState>,
) -> Result<crate::RemoteTerminalAttachedView, String> {
    let client = get_client(&state, &host_id)?;
    let (summary, term_num, hydrate_mode, payload) = client
        .open_terminal(
            &target_id,
            custom_title,
            shell,
            cols.clamp(20, 400),
            rows.clamp(6, 200),
            cwd,
            persistent.unwrap_or(true),
            false,
        )
        .await?;
    Ok(crate::RemoteTerminalAttachedView {
        summary,
        term_num,
        hydrate_mode,
        payload_base64: base64_encode(&payload),
    })
}

#[tauri::command]
pub async fn attach_remote_terminal(
    host_id: String,
    target_id: String,
    term_id: String,
    cols: u16,
    rows: u16,
    known_offset: Option<u64>,
    state: State<'_, RemoteAppState>,
) -> Result<crate::RemoteTerminalAttachedView, String> {
    let client = get_client(&state, &host_id)?;
    let (summary, term_num, hydrate_mode, payload) = client
        .attach_terminal(
            &target_id,
            &term_id,
            cols.clamp(20, 400),
            rows.clamp(6, 200),
            known_offset,
        )
        .await?;
    Ok(crate::RemoteTerminalAttachedView {
        summary,
        term_num,
        hydrate_mode,
        payload_base64: base64_encode(&payload),
    })
}

#[tauri::command]
pub async fn detach_remote_terminal(
    host_id: String,
    target_id: String,
    term_id: String,
    state: State<'_, RemoteAppState>,
) -> Result<Vec<kuku_proto::RemoteTerminalSummary>, String> {
    let client = get_client(&state, &host_id)?;
    client.detach_terminal(&target_id, &term_id).await
}

#[tauri::command]
pub async fn rename_remote_terminal(
    host_id: String,
    target_id: String,
    term_id: String,
    custom_title: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<Vec<kuku_proto::RemoteTerminalSummary>, String> {
    let client = get_client(&state, &host_id)?;
    client.rename_terminal(&target_id, &term_id, custom_title).await
}

#[tauri::command]
pub async fn close_remote_terminal(
    host_id: String,
    target_id: String,
    term_id: String,
    force_kill: Option<bool>,
    state: State<'_, RemoteAppState>,
) -> Result<Vec<kuku_proto::RemoteTerminalSummary>, String> {
    let client = get_client(&state, &host_id)?;
    client
        .close_terminal(&target_id, &term_id, force_kill.unwrap_or(true))
        .await
}

#[tauri::command]
pub fn write_remote_terminal(
    host_id: String,
    term_num: u16,
    data_base64: Option<String>,
    text: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    let client = get_client(&state, &host_id)?;
    if let Some(b64) = data_base64 {
        let raw = kuku_remote::base64_decode(&b64)
            .ok_or_else(|| "invalid base64 terminal input".to_owned())?;
        if !raw.is_empty() {
            client.send_terminal_input(term_num, &raw)?;
        }
        return Ok(());
    }
    if let Some(txt) = text
        && !txt.is_empty() {
            client.send_terminal_input(term_num, txt.as_bytes())?;
        }
    Ok(())
}

#[tauri::command]
pub fn resize_remote_terminal(
    host_id: String,
    term_num: u16,
    cols: u16,
    rows: u16,
    pixel_width: Option<u16>,
    pixel_height: Option<u16>,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    let client = get_client(&state, &host_id)?;
    client.send_terminal_resize(
        term_num,
        cols.clamp(20, 400),
        rows.clamp(6, 200),
        pixel_width.unwrap_or(0),
        pixel_height.unwrap_or(0),
    )
}

#[tauri::command]
pub fn signal_remote_terminal(
    host_id: String,
    term_num: u16,
    signal: String,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    let client = get_client(&state, &host_id)?;
    let clean = signal.trim().to_ascii_lowercase();
    if clean == "eof" || clean == "ctrl_d" {
        return client.send_terminal_input(term_num, &[0x04]);
    }
    if clean == "quit" || clean == "sigquit" {
        return client.send_terminal_input(term_num, &[0x1c]);
    }
    let sig = kuku_proto::TermSignalCode::from_name(&clean)
        .ok_or_else(|| format!("unsupported terminal signal '{clean}'"))?;
    client.send_terminal_signal(term_num, sig)
}

#[tauri::command]
pub fn poll_remote_terminal_output(
    host_id: String,
    term_num: u16,
    state: State<'_, RemoteAppState>,
) -> Result<crate::RemoteTerminalPollView, String> {
    let client = get_client(&state, &host_id)?;
    let (bytes, latest_offset, exit_info) = client.drain_terminal_output(term_num);
    let (exit_code, exit_reason) = match exit_info {
        Some((code, reason)) => (code, Some(reason)),
        None => (None, None),
    };
    Ok(crate::RemoteTerminalPollView {
        data_base64: if bytes.is_empty() {
            String::new()
        } else {
            base64_encode(&bytes)
        },
        latest_offset,
        exit_code,
        exit_reason,
    })
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn exec_remote_command(
    host_id: String,
    target_id: String,
    command: String,
    shell: Option<String>,
    cwd: Option<String>,
    timeout_ms: Option<u64>,
    state: State<'_, RemoteAppState>,
) -> Result<kuku_remote::ExecCommandOutcome, String> {
    Box::pin(exec_remote_command_inner(
        host_id,
        target_id,
        command,
        shell,
        cwd,
        timeout_ms,
        state,
    ))
    .await
}

#[allow(clippy::too_many_arguments)]
async fn exec_remote_command_inner(
    host_id: String,
    target_id: String,
    command: String,
    shell: Option<String>,
    cwd: Option<String>,
    timeout_ms: Option<u64>,
    state: State<'_, RemoteAppState>,
) -> Result<kuku_remote::ExecCommandOutcome, String> {
    let client = get_client(&state, &host_id)?;
    client
        .exec_command(
            &target_id,
            &command,
            shell,
            cwd,
            std::collections::HashMap::new(),
            timeout_ms,
            None,
            false,
        )
        .await
}

#[tauri::command]
pub async fn get_remote_system_telemetry(
    host_id: String,
    target_id: String,
    state: State<'_, RemoteAppState>,
) -> Result<kuku_proto::RemoteSystemTelemetry, String> {
    let client = get_client(&state, &host_id)?;
    client.get_system_telemetry(&target_id).await
}

#[tauri::command]
pub async fn bridge_remote_oauth_callback(
    host_id: String,
    target_id: String,
    callback_url: String,
    state: State<'_, RemoteAppState>,
) -> Result<String, String> {
    let client = get_client(&state, &host_id)?;
    let trimmed = callback_url.trim();
    let rest = trimmed
        .strip_prefix("http://localhost:")
        .or_else(|| trimmed.strip_prefix("http://127.0.0.1:"))
        .ok_or_else(|| "callback URL must start with http://localhost:<port> or http://127.0.0.1:<port>".to_owned())?;
    let (port_str, path_and_query) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let port: u16 = port_str
        .parse()
        .map_err(|_| "invalid loopback port in callback URL".to_owned())?;
    if port < 1024 {
        return Err("privileged loopback port (< 1024) is forbidden".into());
    }
    let http_req = format!(
        "GET {path_and_query} HTTP/1.1\r\nHost: localhost:{port}\r\nConnection: close\r\nUser-Agent: KuKuRemote-OAuthBridge/1.0\r\n\r\n"
    );
    let resp_bytes = client
        .forward_oauth_callback_once(&target_id, port, http_req.as_bytes())
        .await?;
    Ok(String::from_utf8_lossy(&resp_bytes).into_owned())
}

#[tauri::command]
pub async fn paste_image_to_remote_terminal(
    host_id: String,
    target_id: String,
    file_name: Option<String>,
    image_base64: String,
    state: State<'_, RemoteAppState>,
) -> Result<String, String> {
    Box::pin(paste_image_to_remote_terminal_inner(
        host_id,
        target_id,
        file_name,
        image_base64,
        state,
    ))
    .await
}

async fn paste_image_to_remote_terminal_inner(
    host_id: String,
    target_id: String,
    file_name: Option<String>,
    image_base64: String,
    state: State<'_, RemoteAppState>,
) -> Result<String, String> {
    let client = get_client(&state, &host_id)?;
    let bytes = kuku_remote::base64_decode(&image_base64)
        .ok_or_else(|| "invalid base64 image data".to_owned())?;
    if bytes.is_empty() || bytes.len() > 24 * 1024 * 1024 {
        return Err("pasted image must be between 1 B and 24 MiB".into());
    }
    let ext = file_name
        .as_deref()
        .and_then(|n| std::path::Path::new(n).extension().and_then(|e| e.to_str()))
        .filter(|e| matches!(e.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif"))
        .unwrap_or("png");
    let stamp = kuku_remote::now_epoch_ms();
    let clean_name = format!("kuku-paste-{stamp}.{ext}");
    let temp_dir = state.data_dir.join("staging").join("paste_tmp");
    let _ = std::fs::create_dir_all(&temp_dir);
    let local_tmp = temp_dir.join(&clean_name);
    std::fs::write(&local_tmp, &bytes).map_err(|e| format!("unable to stage pasted image: {e}"))?;
    let push_res = client
        .upload_and_push_file_to(&local_tmp, &target_id, Some("/Downloads/KuKuShare/.kuku-paste"))
        .await;
    let _ = std::fs::remove_file(&local_tmp);
    let (remote_display_path, _) = push_res?;
    // Translate virtual user-home scope path (`/Downloads/...`) into an OS-resolvable shell path
    // (`~/Downloads/...` on POSIX or `%USERPROFILE%\Downloads\...` on Windows) so AI CLIs can open it!
    let resolved_path = if remote_display_path.starts_with("/Downloads/") {
        if client.host_platform.to_ascii_lowercase().contains("win") {
            format!(
                "%USERPROFILE%{}",
                remote_display_path.replace('/', "\\")
            )
        } else {
            format!("~{remote_display_path}")
        }
    } else {
        remote_display_path
    };
    Ok(resolved_path)
}

#[tauri::command]
pub async fn check_remote_terminal_environment(
    host_id: String,
    target_id: String,
    state: State<'_, RemoteAppState>,
) -> Result<crate::RemoteTerminalEnvView, String> {
    let client = get_client(&state, &host_id)?;
    let msg = client.check_terminal_environment(&target_id).await?;
    match msg {
        kuku_proto::KrpRpcMessage::TerminalEnvironment {
            target_id,
            ready,
            mux_backend,
            mux_version,
            available_shells,
            default_shell,
            user_logged_in,
            screen_locked,
            access_verified,
            supports_local_co_view,
            os_platform,
            hint,
        } => Ok(crate::RemoteTerminalEnvView {
            target_id,
            ready,
            mux_backend,
            mux_version,
            available_shells,
            default_shell,
            user_logged_in,
            screen_locked,
            access_verified,
            supports_local_co_view,
            os_platform,
            hint,
        }),
        other => Err(format!("unexpected terminal environment reply: {other:?}")),
    }
}

#[tauri::command]
pub async fn verify_remote_terminal_access(
    host_id: String,
    target_id: String,
    credential: String,
    unlock_desktop: Option<bool>,
    state: State<'_, RemoteAppState>,
) -> Result<crate::RemoteTerminalVerifyView, String> {
    let client = get_client(&state, &host_id)?;
    let (verified, attempts_used, max_attempts, message) = client
        .verify_terminal_access(&target_id, &credential, unlock_desktop.unwrap_or(false))
        .await?;
    Ok(crate::RemoteTerminalVerifyView {
        target_id,
        verified,
        attempts_used,
        max_attempts,
        message,
    })
}

#[tauri::command]
pub async fn open_remote_local_terminal_co_view(
    host_id: String,
    target_id: String,
    term_id: String,
    state: State<'_, RemoteAppState>,
) -> Result<String, String> {
    let client = get_client(&state, &host_id)?;
    client.open_local_terminal_co_view(&target_id, &term_id).await
}

#[tauri::command]
pub async fn host_power_control(
    host_id: String,
    target_id: String,
    action: String,
    state: State<'_, RemoteAppState>,
) -> Result<String, String> {
    Box::pin(async move {
        let client = get_client(&state, &host_id)?;
        client.host_power_control(&target_id, &action).await
    })
    .await
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CustomPowerWebhookHeader {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CustomPowerWebhookResult {
    pub ok: bool,
    pub status: u16,
    pub response_preview: String,
}

fn validate_custom_power_webhook_input(
    url: &str,
    method: &str,
    headers: &[CustomPowerWebhookHeader],
    body: Option<&str>,
) -> Result<(reqwest::Url, reqwest::Method, reqwest::header::HeaderMap, Option<String>), String> {
    let trimmed_url = url.trim();
    if trimmed_url.is_empty() {
        return Err("webhook_url_empty".to_owned());
    }
    let parsed_url =
        reqwest::Url::parse(trimmed_url).map_err(|e| format!("webhook_url_invalid: {e}"))?;
    match parsed_url.scheme().to_ascii_lowercase().as_str() {
        "http" | "https" => {}
        other => {
            return Err(format!("webhook_url_unsupported_scheme: {other}"));
        }
    }
    if parsed_url.host_str().is_none() {
        return Err("webhook_url_missing_host".to_owned());
    }

    let parsed_method = match method.trim().to_ascii_uppercase().as_str() {
        "GET" => reqwest::Method::GET,
        "POST" => reqwest::Method::POST,
        "PUT" => reqwest::Method::PUT,
        other => return Err(format!("webhook_method_unsupported: {other}")),
    };

    const MAX_HEADERS: usize = 16;
    if headers.len() > MAX_HEADERS {
        return Err(format!("webhook_too_many_headers: {} > {MAX_HEADERS}", headers.len()));
    }
    let mut header_map = reqwest::header::HeaderMap::new();
    for h in headers {
        let k = h.key.trim();
        let v = h.value.trim();
        if k.is_empty() {
            return Err("webhook_header_key_empty".to_owned());
        }
        if k.contains(['\r', '\n', '\0']) || v.contains(['\r', '\n', '\0']) {
            return Err("webhook_header_control_chars".to_owned());
        }
        let name = reqwest::header::HeaderName::from_bytes(k.as_bytes())
            .map_err(|e| format!("webhook_header_name_invalid ({k}): {e}"))?;
        let val = reqwest::header::HeaderValue::from_str(v)
            .map_err(|e| format!("webhook_header_value_invalid ({k}): {e}"))?;
        header_map.insert(name, val);
    }

    const MAX_BODY_BYTES: usize = 64 * 1024;
    let body_opt = if parsed_method == reqwest::Method::GET {
        None
    } else if let Some(b) = body {
        if b.len() > MAX_BODY_BYTES {
            return Err(format!("webhook_body_too_large: {} > {MAX_BODY_BYTES}", b.len()));
        }
        if b.is_empty() {
            None
        } else {
            Some(b.to_owned())
        }
    } else {
        None
    };

    Ok((parsed_url, parsed_method, header_map, body_opt))
}

#[tauri::command]
pub async fn trigger_custom_power_webhook(
    url: String,
    method: String,
    headers: Option<Vec<CustomPowerWebhookHeader>>,
    body: Option<String>,
    timeout_ms: Option<u64>,
) -> Result<CustomPowerWebhookResult, String> {
    Box::pin(async move {
        let headers_vec = headers.unwrap_or_default();
        let (parsed_url, parsed_method, header_map, body_opt) =
            validate_custom_power_webhook_input(&url, &method, &headers_vec, body.as_deref())?;
        let timeout = std::time::Duration::from_millis(timeout_ms.unwrap_or(10_000).clamp(2_000, 15_000));
        let proxy_mode = kuku_remote::system_proxy::current_user_proxy_settings().mode;
        let mut client_builder = reqwest::Client::builder()
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::limited(3));
        if proxy_mode == kuku_remote::system_proxy::NetworkProxyMode::Direct {
            client_builder = client_builder.no_proxy();
        } else {
            client_builder = client_builder.proxy(reqwest::Proxy::custom(
                kuku_remote::system_proxy::resolve_http_proxy_for_url,
            ));
        }
        let http_client = client_builder
            .build()
            .map_err(|e| format!("webhook_client_init_failed: {e}"))?;

        let mut req_builder = http_client.request(parsed_method, parsed_url).headers(header_map);
        if let Some(payload) = body_opt {
            req_builder = req_builder.body(payload);
        }

        let resp = req_builder
            .send()
            .await
            .map_err(|e| format!("webhook_request_failed: {e}"))?;
        let status = resp.status();
        let raw_bytes = resp.bytes().await.unwrap_or_default();
        let capped = &raw_bytes[..raw_bytes.len().min(512)];
        let decoded = String::from_utf8_lossy(capped);
        let preview: String = decoded.trim().chars().take(240).collect();

        Ok(CustomPowerWebhookResult {
            ok: status.is_success(),
            status: status.as_u16(),
            response_preview: preview,
        })
    })
    .await
}

#[tauri::command]
pub async fn wake_remote_device(
    device_id: String,
    macs: Option<Vec<String>>,
    broadcast_addrs: Option<Vec<String>>,
    state: State<'_, RemoteAppState>,
) -> Result<WakeRemoteDeviceResult, String> {
    Box::pin(async move {
        kuku_remote_backend::ops::wake_remote_device(&state, device_id, macs, broadcast_addrs)
            .await
    })
    .await
}

#[tauri::command]
pub async fn inspect_local_wol_readiness(
    selected_macs: Option<Vec<String>>,
    state: State<'_, RemoteAppState>,
) -> Result<kuku_remote::wol::LocalWolReadinessReport, String> {
    Box::pin(kuku_remote_backend::ops::inspect_local_wol_readiness(
        selected_macs,
        &state,
    ))
    .await
}

#[tauri::command]
pub async fn apply_local_wol_os_setup(
    adapter_ids: Vec<String>,
    disable_fast_startup: bool,
    state: State<'_, RemoteAppState>,
) -> Result<kuku_remote::wol::LocalWolOsSetupResult, String> {
    Box::pin(kuku_remote_backend::ops::apply_local_wol_os_setup(
        adapter_ids,
        disable_fast_startup,
        &state,
    ))
    .await
}

#[tauri::command]
pub async fn verify_local_wol_availability(
    selected_macs: Vec<String>,
    broadcast_addrs: Option<Vec<String>>,
    state: State<'_, RemoteAppState>,
) -> Result<kuku_remote::wol::LocalWolVerifyResult, String> {
    Box::pin(kuku_remote_backend::ops::verify_local_wol_availability(
        selected_macs,
        broadcast_addrs,
        &state,
    ))
    .await
}

#[tauri::command]
pub async fn set_agent_wol_config(
    enabled: bool,
    selected_macs: Vec<String>,
    broadcast_addrs: Vec<String>,
    bios_confirmed: bool,
    state: State<'_, RemoteAppState>,
) -> Result<AgentHostStatusView, String> {
    Box::pin(kuku_remote_backend::ops::set_agent_wol_config(
        enabled,
        selected_macs,
        broadcast_addrs,
        bios_confirmed,
        &state,
    ))
    .await
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn set_agent_terminal_and_mcp_options(
    allow_remote_terminal: Option<bool>,
    allow_guest_power_control: Option<bool>,
    mcp_allowed: Option<bool>,
    mcp_allow_terminal_exec: Option<bool>,
    mcp_allow_file_read: Option<bool>,
    mcp_allow_file_write: Option<bool>,
    mcp_allow_screen_capture: Option<bool>,
    mcp_allow_gui_input: Option<bool>,
    state: State<'_, RemoteAppState>,
) -> Result<AgentHostStatusView, String> {
    Box::pin(kuku_remote_backend::ops::set_agent_terminal_and_mcp_options(
        allow_remote_terminal,
        allow_guest_power_control,
        mcp_allowed,
        mcp_allow_terminal_exec,
        mcp_allow_file_read,
        mcp_allow_file_write,
        mcp_allow_screen_capture,
        mcp_allow_gui_input,
        &state,
    ))
    .await
}

fn snapshot_connected_clients(state: &RemoteAppState) -> Vec<Arc<KrpRemoteClient>> {
    state
        .clients
        .lock()
        .ok()
        .map(|m| m.values().filter(|c| c.is_connected()).cloned().collect())
        .unwrap_or_default()
}

fn current_account_policy(state: &RemoteAppState) -> EntitlementPolicy {
    state
        .account
        .read()
        .map(|a| a.policy.clone())
        .unwrap_or_else(|_| EntitlementPolicy::pioneer_free())
}

#[tauri::command]
pub fn list_port_mapping_rules(
    device_id: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Vec<crate::port_mapping::PortMappingRuleRuntimeView> {
    let clients = snapshot_connected_clients(&state);
    state
        .port_mapping
        .list_runtime_views(device_id.as_deref(), &clients)
}

#[tauri::command]
pub async fn upsert_port_mapping_rule(
    input: crate::port_mapping::PortMappingUpsertInput,
    state: State<'_, RemoteAppState>,
    _app: AppHandle,
) -> Result<crate::port_mapping::PortMappingRuleRuntimeView, String> {
    let should_start_now = input.enabled;
    let saved = state.port_mapping.upsert_rule(input)?;
    if should_start_now {
        state
            .port_mapping
            .mark_rule_manually_started(&saved.device_id, &saved.rule_id);
    }
    let client = state
        .clients
        .lock()
        .ok()
        .and_then(|m| m.get(&saved.device_id).cloned())
        .filter(|c| c.is_connected());
    let policy = current_account_policy(&state);
    let views = state
        .port_mapping
        .reconcile_host_with_trigger(&saved.device_id, client, &policy, Some(&state.ui_port()), true)
        .await;
    if let Some(view) = views.into_iter().find(|v| v.rule.rule_id == saved.rule_id) {
        return Ok(view);
    }
    let clients = snapshot_connected_clients(&state);
    state
        .port_mapping
        .list_runtime_views(Some(&saved.device_id), &clients)
        .into_iter()
        .find(|v| v.rule.rule_id == saved.rule_id)
        .ok_or_else(|| "port mapping rule vanished after upsert".to_owned())
}

#[tauri::command]
pub async fn delete_port_mapping_rule(
    rule_id: String,
    state: State<'_, RemoteAppState>,
    _app: AppHandle,
) -> Result<(), String> {
    if let Some(device_id) = state.port_mapping.delete_rule(&rule_id)? {
        let client = state
            .clients
            .lock()
            .ok()
            .and_then(|m| m.get(&device_id).cloned())
            .filter(|c| c.is_connected());
        let policy = current_account_policy(&state);
        let _ = state
            .port_mapping
            .reconcile_host_with_trigger(&device_id, client, &policy, Some(&state.ui_port()), true)
            .await;
    }
    Ok(())
}

#[tauri::command]
pub async fn toggle_port_mapping_rule(
    rule_id: String,
    enabled: bool,
    state: State<'_, RemoteAppState>,
    _app: AppHandle,
) -> Result<crate::port_mapping::PortMappingRuleRuntimeView, String> {
    let updated = state.port_mapping.toggle_rule(&rule_id, enabled)?;
    if enabled {
        state
            .port_mapping
            .mark_rule_manually_started(&updated.device_id, &updated.rule_id);
    }
    let client = state
        .clients
        .lock()
        .ok()
        .and_then(|m| m.get(&updated.device_id).cloned())
        .filter(|c| c.is_connected());
    let policy = current_account_policy(&state);
    let views = state
        .port_mapping
        .reconcile_host_with_trigger(&updated.device_id, client, &policy, Some(&state.ui_port()), true)
        .await;
    if let Some(view) = views
        .into_iter()
        .find(|v| v.rule.rule_id == updated.rule_id)
    {
        return Ok(view);
    }
    let clients = snapshot_connected_clients(&state);
    state
        .port_mapping
        .list_runtime_views(Some(&updated.device_id), &clients)
        .into_iter()
        .find(|v| v.rule.rule_id == updated.rule_id)
        .ok_or_else(|| "port mapping rule vanished after toggle".to_owned())
}

#[tauri::command]
pub fn reorder_port_mapping_rules(
    device_id: String,
    rule_ids: Vec<String>,
    state: State<'_, RemoteAppState>,
    _app: AppHandle,
) -> Result<Vec<crate::port_mapping::PortMappingRuleRuntimeView>, String> {
    state.port_mapping.reorder_rules(&device_id, &rule_ids)?;
    state
        .port_mapping
        .emit_state_changed_immediate(&state.ui_port(), device_id.trim());
    let clients = snapshot_connected_clients(&state);
    Ok(state
        .port_mapping
        .list_runtime_views(Some(&device_id), &clients))
}

#[tauri::command]
pub async fn probe_port_mapping_target(
    host_id: String,
    target_id: Option<String>,
    remote_host: String,
    remote_port: u16,
    state: State<'_, RemoteAppState>,
) -> Result<crate::port_mapping::PortMappingProbeResult, String> {
    let client = get_client(&state, &host_id)?;
    let outcome = client
        .probe_tcp_tunnel(
            target_id.as_deref().unwrap_or(""),
            &remote_host,
            remote_port,
        )
        .await?;
    state.port_mapping.record_probe_outcome(
        &host_id,
        &remote_host,
        remote_port,
        outcome.reachable,
        outcome.latency_ms,
    );
    Ok(crate::port_mapping::PortMappingProbeResult {
        reachable: outcome.reachable,
        resolved_addr: outcome.resolved_addr,
        latency_ms: outcome.latency_ms,
        error_code: outcome.error_code,
        error_message: outcome.error_message,
    })
}

#[tauri::command]
pub fn pick_free_local_port(
    bind_ip: Option<String>,
    preferred_port: Option<u16>,
    state: State<'_, RemoteAppState>,
) -> Result<u16, String> {
    state
        .port_mapping
        .pick_free_local_port_avoiding_enabled_rules(bind_ip.as_deref(), preferred_port)
}

#[tauri::command]
pub async fn reconcile_host_port_mappings(
    host_id: String,
    state: State<'_, RemoteAppState>,
    _app: AppHandle,
) -> Result<Vec<crate::port_mapping::PortMappingRuleRuntimeView>, String> {
    let hid = host_id.trim();
    if hid.is_empty() {
        return Err("INVALID_ARGUMENT: host_id is required".to_owned());
    }
    let client = state
        .clients
        .lock()
        .ok()
        .and_then(|m| m.get(hid).cloned())
        .filter(|c| c.is_connected());
    let policy = current_account_policy(&state);
    state
        .port_mapping
        .mark_all_host_rules_manually_started(hid);
    Ok(state
        .port_mapping
        .reconcile_host(hid, client, &policy, Some(&state.ui_port()))
        .await)
}

#[tauri::command]
pub async fn merge_port_mapping_rules_from_cloud(
    snapshot: crate::port_mapping::PortMappingSyncSnapshot,
    state: State<'_, RemoteAppState>,
    _app: AppHandle,
) -> Result<crate::port_mapping::PortMappingCloudMergeResult, String> {
    let merged = state.port_mapping.merge_from_cloud(snapshot)?;
    if merged.changed_local {
        let connected = snapshot_connected_clients(&state);
        let policy = current_account_policy(&state);
        let mut reconciled_hosts = HashSet::new();
        for cli in connected {
            let hid = cli.host_id.clone();
            reconciled_hosts.insert(hid.clone());
            let _ = state
                .port_mapping
                .reconcile_host_with_trigger(&hid, Some(cli), &policy, Some(&state.ui_port()), true)
                .await;
        }
        for did in state.port_mapping.list_device_ids_with_rules() {
            if !reconciled_hosts.contains(&did) {
                state.port_mapping.emit_state_changed_immediate(&state.ui_port(), &did);
            }
        }
        if reconciled_hosts.is_empty() {
            state.port_mapping.emit_state_changed_immediate(&state.ui_port(), "");
        }
    }
    Ok(merged)
}

#[tauri::command]
pub fn export_port_mapping_sync_snapshot(
    state: State<'_, RemoteAppState>,
) -> crate::port_mapping::PortMappingSyncSnapshot {
    state.port_mapping.export_sync_snapshot()
}

#[tauri::command]
pub fn list_ephemeral_tunnels(
    host_id: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Vec<crate::port_mapping::EphemeralTunnelInfo> {
    let clients = snapshot_connected_clients(&state);
    crate::port_mapping::PortMappingCoordinator::list_ephemeral_tunnels(
        host_id.as_deref(),
        &clients,
    )
}

#[tauri::command]
pub fn close_ephemeral_tunnel(
    host_id: String,
    tunnel_id: String,
    state: State<'_, RemoteAppState>,
    _app: AppHandle,
) -> Result<usize, String> {
    let tid = tunnel_id.trim();
    if tid.is_empty() {
        return Err("INVALID_ARGUMENT: tunnel_id is required".to_owned());
    }
    let client = get_client(&state, &host_id)?;
    if client
        .list_local_port_forwards()
        .iter()
        .any(|f| f.tunnel_id == tid && f.origin == "user_rule")
    {
        return Err(
            "INVALID_ARGUMENT: persistent port mapping rules must be disabled or deleted rather than closed as ephemeral tunnels"
                .to_owned(),
        );
    }
    let closed = client.close_local_port_forward(Some(tid));
    if closed > 0 {
        state
            .port_mapping
            .emit_state_changed_immediate(&state.ui_port(), &client.host_id);
    }
    Ok(closed)
}

#[tauri::command]
pub async fn set_agent_port_mapping_options(
    allow_port_mapping: Option<bool>,
    port_mapping_scope: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<AgentHostStatusView, String> {
    #[cfg(not(feature = "role-agent"))]
    {
        let _ = (allow_port_mapping, port_mapping_scope, state);
        Err("agent host role is not enabled in this edition".into())
    }
    #[cfg(feature = "role-agent")]
    {
        let status = state
            .agent_backend
            .set_port_mapping_options(allow_port_mapping, port_mapping_scope)?;
        sync_cloud_mesh_registration_inner(&state);
        Ok(status)
    }
}

fn relaunch_clean_main_executable() {
    #[cfg(not(mobile))]
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
}

#[tauri::command]
pub fn get_pending_crash_report(
    state: State<'_, RemoteAppState>,
) -> Option<kuku_proto::LocalCrashPendingReport> {
    let explicit = crate::explicit_crash_dialog_file();
    kuku_proto::load_pending_crash_report(explicit.as_deref(), &state.data_dir)
}

#[tauri::command]
pub async fn submit_anonymous_crash_report(
    report_id: String,
    consented_fields: Vec<String>,
    user_note: Option<String>,
    relaunch_after: Option<bool>,
    app: AppHandle,
    state: State<'_, RemoteAppState>,
) -> Result<kuku_proto::AnonymousCrashReportResponse, String> {
    Box::pin(submit_anonymous_crash_report_inner(
        report_id,
        consented_fields,
        user_note,
        relaunch_after,
        app,
        state,
    ))
    .await
}

async fn submit_anonymous_crash_report_inner(
    report_id: String,
    consented_fields: Vec<String>,
    user_note: Option<String>,
    relaunch_after: Option<bool>,
    app: AppHandle,
    state: State<'_, RemoteAppState>,
) -> Result<kuku_proto::AnonymousCrashReportResponse, String> {
    let explicit = crate::explicit_crash_dialog_file();
    let pending = kuku_proto::load_pending_crash_report(explicit.as_deref(), &state.data_dir)
        .filter(|r| r.report_id == report_id || explicit.is_some())
        .ok_or_else(|| "ERR_CRASH_REPORT_NOT_FOUND".to_owned())?;

    let req = kuku_proto::AnonymousCrashReportRequest {
        product: pending.product.clone(),
        app_version: pending.app_version.clone(),
        crash_kind: pending.crash_kind.clone(),
        signal_or_code: pending.signal_or_code.clone(),
        error_summary: pending.error_summary.clone(),
        location: pending.location.clone(),
        backtrace: pending.backtrace_scrubbed.clone(),
        uptime_secs: pending.uptime_secs,
        occurred_at_ms: pending.occurred_at_ms,
        consented_fields,
        environment: Some(pending.env_preview.clone()),
        breadcrumbs: pending.breadcrumbs_scrubbed.clone(),
        user_note,
    };

    let res = CloudClient::new(kuku_proto::DEFAULT_CRASH_REPORT_API_ORIGIN)
        .submit_anonymous_crash_report(req)
        .await?;

    let p_override = pending
        .pending_file_path
        .as_deref()
        .map(std::path::PathBuf::from)
        .or(explicit.clone());
    kuku_proto::remove_pending_crash_report(
        &pending.report_id,
        &state.data_dir,
        p_override.as_deref(),
    );

    if relaunch_after.unwrap_or(false) {
        relaunch_clean_main_executable();
    }
    if crate::is_crash_dialog_mode() {
        crate::desktop_tray::mark_quitting();
        app.exit(0);
    }
    Ok(res)
}

#[tauri::command]
pub fn dismiss_pending_crash_report(
    report_id: String,
    relaunch_after: Option<bool>,
    app: AppHandle,
    state: State<'_, RemoteAppState>,
) -> Result<(), String> {
    let explicit = crate::explicit_crash_dialog_file();
    let pending_path = kuku_proto::load_pending_crash_report(explicit.as_deref(), &state.data_dir)
        .and_then(|r| r.pending_file_path.map(std::path::PathBuf::from))
        .or(explicit);
    kuku_proto::remove_pending_crash_report(&report_id, &state.data_dir, pending_path.as_deref());
    if relaunch_after.unwrap_or(false) {
        relaunch_clean_main_executable();
    }
    if crate::is_crash_dialog_mode() {
        crate::desktop_tray::mark_quitting();
        app.exit(0);
    }
    Ok(())
}

#[tauri::command]
pub fn record_frontend_fatal_error(
    error_summary: String,
    backtrace: Option<String>,
    app: AppHandle,
    state: State<'_, RemoteAppState>,
) -> Option<kuku_proto::LocalCrashPendingReport> {
    kuku_proto::record_diag(
        kuku_proto::DiagLevel::Error,
        "webview.fatal",
        &error_summary,
    );
    let rep = kuku_proto::record_component_crash(
        &state.data_dir,
        "kuku-remote",
        &kuku_proto::app_display_version(),
        "webview_fatal",
        Some("unhandled_frontend_error"),
        &error_summary,
        backtrace.as_deref(),
    );
    if let Some(ref r) = rep {
        let _ = tauri::Emitter::emit(&app, "kuku-crash-detected", r);
    }
    rep
}

#[tauri::command]
pub fn get_diagnostic_log_snapshot(
    max_lines: Option<usize>,
    warn_only: Option<bool>,
) -> kuku_proto::DiagnosticLogSnapshot {
    kuku_remote_backend::ops::get_diagnostic_log_snapshot(max_lines, warn_only)
}

#[tauri::command]
pub fn record_diagnostic_event(level: String, category: String, message: String) {
    kuku_remote_backend::ops::record_diagnostic_event(level, category, message);
}

#[tauri::command]
pub fn clear_diagnostic_logs() {
    kuku_remote_backend::ops::clear_diagnostic_logs();
}

#[tauri::command]
pub fn get_ui_preferences(state: State<'_, RemoteAppState>) -> crate::UiPreferencesView {
    kuku_remote_backend::ops::get_ui_preferences(&state)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn sync_ui_preferences(
    language: Option<String>,
    theme: Option<String>,
    prefer_official_relay_only: Option<bool>,
    keep_connection_on_stage_exit: Option<bool>,
    mobile_auto_pip_on_background: Option<bool>,
    preferred_self_hosted_relay_id: Option<String>,
    preferred_official_relay_id: Option<String>,
    relay_sync_enabled: Option<bool>,
    relay_sync_include_keys: Option<bool>,
    boss_key_enabled: Option<bool>,
    boss_key_shortcut: Option<String>,
    boss_key_mute_audio: Option<bool>,
    boss_key_hide_tray: Option<bool>,
    connection_route_mode: Option<String>,
    relay_transport_mode: Option<String>,
    relay_disable_dscp: Option<bool>,
    direct_encryption_mode: Option<String>,
    allow_wan_p2p_unencrypted: Option<bool>,
    host_min_direct_encryption_mode: Option<String>,
    app: AppHandle,
    state: State<'_, RemoteAppState>,
) -> crate::UiPreferencesView {
    let direct_cipher_changed =
        direct_encryption_mode.is_some() || allow_wan_p2p_unencrypted.is_some();
    let saved = kuku_remote_backend::ops::sync_ui_preferences_patch(
        kuku_remote_backend::UiPreferencesPatch {
            language: language.as_deref(),
            theme: theme.as_deref(),
            prefer_official_relay_only,
            keep_connection_on_stage_exit,
            mobile_auto_pip_on_background,
            preferred_self_hosted_relay_id: preferred_self_hosted_relay_id.as_deref(),
            preferred_official_relay_id: preferred_official_relay_id.as_deref(),
            relay_sync_enabled,
            relay_sync_include_keys,
            boss_key_enabled,
            boss_key_shortcut: boss_key_shortcut.as_deref(),
            boss_key_mute_audio,
            boss_key_hide_tray,
            connection_route_mode: connection_route_mode.as_deref(),
            relay_transport_mode: relay_transport_mode.as_deref(),
            relay_disable_dscp,
            direct_encryption_mode: direct_encryption_mode.as_deref(),
            allow_wan_p2p_unencrypted,
            host_min_direct_encryption_mode: host_min_direct_encryption_mode.as_deref(),
        },
        &state,
    );
    let _ = crate::boss_key::reconfigure(&app, &saved);
    if direct_cipher_changed {
        spawn_live_direct_cipher_renegotiation(&app);
    }
    saved
}

/// Performs a zero-black-screen Make-Before-Break local Direct re-handshake for any currently
/// active `DirectP2p` session whose `effective_encryption_mode` differs from the user's newly
/// saved direct cipher preference. Active Relay sessions remain untouched and locked to `Full`.
fn spawn_live_direct_cipher_renegotiation(app: &AppHandle) {
    let Some(st) = app.try_state::<RemoteAppState>() else {
        return;
    };
    let candidates: Vec<String> = st
        .clients
        .lock()
        .ok()
        .map(|map| {
            map.iter()
                .filter(|(_, cli)| {
                    !cli.via_relay
                        && cli.transport_kind == TransportPathKind::DirectP2p
                        && cli.is_connected()
                })
                .map(|(hid, _)| hid.clone())
                .collect()
        })
        .unwrap_or_default();
    if candidates.is_empty() {
        return;
    }
    let local_client_name = crate::resolve_local_device_name(&st.data_dir);
    let self_device_id = st.device_id.clone();
    ensure_active_cloud_lease_synced(&st);
    let (cloud_url_opt, tok_opt, acc_uid_opt, account_lease_opt) = st
        .account
        .read()
        .map(|a| {
            (
                a.cloud_url.clone(),
                a.access_token.clone(),
                a.lease.as_ref().map(|l| l.user_id.clone()),
                a.lease.clone(),
            )
        })
        .unwrap_or((None, None, None, None));
    let chosen_sh = resolve_preferred_self_hosted_relay(&st, None);
    let effective_uid = acc_uid_opt.or_else(|| {
        chosen_sh
            .as_ref()
            .filter(|_| cloud_url_opt.is_none())
            .map(|sh| kuku_proto::private_node_scope_id(sh.access_token.as_deref()))
    });
    let app_clone = app.clone();
    tauri::async_runtime::spawn(async move {
        for hid in candidates {
            let Some(st_now) = app_clone.try_state::<RemoteAppState>() else {
                break;
            };
            if st_now.active_kicked_host_reason(&hid).is_some() {
                continue;
            }
            let host_conn_lock = st_now.connect_lock_for(&hid);
            let _host_guard = host_conn_lock.lock().await;
            let p2p_cfg = kuku_remote::p2p_config::snapshot();
            let Some(existing) = st_now
                .clients
                .lock()
                .ok()
                .and_then(|map| map.get(&hid).cloned())
            else {
                continue;
            };
            if existing.via_relay
                || existing.transport_kind != TransportPathKind::DirectP2p
                || !existing.is_connected()
                || existing.is_via_proxy()
                || existing.addr.starts_with("udp://")
                || st_now.active_kicked_host_reason(&hid).is_some()
                || existing.has_disruptive_live_workloads()
            {
                continue;
            }
            let is_lan = existing
                .direct_network()
                .is_some_and(kuku_remote::DirectNetwork::is_lan)
                || existing.is_local_lan_session();
            let desired = kuku_proto::DirectCipherMode::resolve_effective(
                false,
                p2p_cfg.direct_encryption_mode,
                is_lan,
                p2p_cfg.allow_wan_p2p_unencrypted,
                kuku_proto::DirectCipherMode::None,
            );
            if desired == existing.effective_encryption_mode {
                continue;
            }
            let lease_opt = st_now.lookup_authorized_session_lease(&hid);
            let mut pin_opt = lease_opt
                .as_ref()
                .and_then(|l| st_now.unseal_lease_pin(l))
                .or_else(|| {
                    st_now.bookmarks.read().ok().and_then(|bms| {
                        bms.iter()
                            .find(|b| b.host_id == hid)
                            .and_then(|b| b.security_pin.clone())
                    })
                });
            let expected_pk = st_now
                .bookmarks
                .read()
                .ok()
                .and_then(|bms| {
                    bms.iter()
                        .find(|b| b.host_id == hid)
                        .and_then(|b| b.host_identity_pubkey_hex.clone())
                })
                .or_else(|| {
                    lease_opt
                        .as_ref()
                        .and_then(|l| l.host_identity_pubkey_hex.clone())
                });
            let connect_res = kuku_remote::with_auto_reconnect_connect(
                true,
                KrpRemoteClient::connect_probe_with_handoff(
                    &existing.addr,
                    Some(&hid),
                    &self_device_id,
                    &local_client_name,
                    pin_opt.as_deref(),
                    tok_opt.as_deref(),
                    effective_uid.as_deref(),
                    account_lease_opt.as_ref(),
                    false,
                    None,
                    3,
                ),
            )
            .await;
            let Ok(new_direct) = connect_res else {
                if let Some(ref mut p) = pin_opt {
                    kuku_remote::zeroize_string(p);
                }
                continue;
            };
            if let Some(ref expected) = expected_pk
                && new_direct.verify_pinned_host_identity(expected).is_err()
            {
                if let Some(ref mut p) = pin_opt {
                    kuku_remote::zeroize_string(p);
                }
                new_direct.disconnect();
                continue;
            }
            if new_direct.effective_encryption_mode == existing.effective_encryption_mode {
                // Host minimum security floor clamped to the same tier; keep existing socket.
                if let Some(ref mut p) = pin_opt {
                    kuku_remote::zeroize_string(p);
                }
                new_direct.disconnect();
                continue;
            }
            let require_frame =
                existing.is_stream_subscribed() || existing.frames.has_decodable_initial_frame();
            new_direct.clone_stream_state_from(&existing).await;
            if require_frame
                && !new_direct
                    .wait_for_initial_video_frame(std::time::Duration::from_millis(650))
                    .await
            {
                if let Some(ref mut p) = pin_opt {
                    kuku_remote::zeroize_string(p);
                }
                new_direct.disconnect();
                continue;
            }
            let mut swapped = false;
            if let Ok(mut map) = st_now.clients.lock()
                && map
                    .get(&hid)
                    .is_some_and(|cur| Arc::ptr_eq(cur, &existing) && cur.is_connected())
            {
                map.insert(hid.clone(), Arc::clone(&new_direct));
                swapped = true;
            }
            if swapped {
                st_now.clear_handoff_grace(&hid);
                st_now.clear_silent_upgrade_backoff(&hid);
                let direct_addr_opt = (!new_direct.addr.starts_with("relay://")
                    && !new_direct.addr.starts_with("ws://")
                    && !new_direct.addr.starts_with("wss://"))
                .then(|| new_direct.addr.clone());
                st_now.record_authorized_session_lease(
                    &new_direct,
                    direct_addr_opt,
                    None,
                    None,
                    pin_opt.as_deref(),
                );
            }
            if let Some(ref mut p) = pin_opt {
                kuku_remote::zeroize_string(p);
            }
            drop(_host_guard);
            if swapped {
                spawn_client_control_event_forwarder(&app_clone, &new_direct);
                existing.disconnect();
                spawn_port_mapping_reconcile_and_disconnect_watch(&app_clone, &new_direct);
                emit_hosts_transport_updated(&app_clone, &new_direct, None);
            } else {
                new_direct.disconnect();
            }
        }
    });
}

#[tauri::command]
pub fn get_boss_key_status(state: State<'_, RemoteAppState>) -> crate::boss_key::BossKeyStatusView {
    let prefs = kuku_remote_backend::ops::get_ui_preferences(&state);
    crate::boss_key::status(&prefs)
}

#[tauri::command]
pub fn set_boss_key_recording(recording: bool) {
    crate::boss_key::set_recording(recording);
}

#[tauri::command]
pub fn trigger_boss_key(app: AppHandle) -> bool {
    crate::boss_key::toggle_boss_mode(&app)
}

#[tauri::command]
pub fn update_p2p_port_settings(
    custom_p2p_port: u16,
    external_wan_host: Option<String>,
    external_wan_port: u16,
    enable_local_upnp: bool,
    state: State<'_, RemoteAppState>,
) -> Result<AgentHostStatusView, String> {
    kuku_remote_backend::ops::update_p2p_port_settings_inner(
        custom_p2p_port,
        external_wan_host,
        external_wan_port,
        enable_local_upnp,
        &state,
    )
}

#[tauri::command]
pub fn get_network_proxy_settings(state: State<'_, RemoteAppState>) -> NetworkProxySettingsView {
    kuku_remote_backend::ops::get_network_proxy_settings(&state)
}

#[tauri::command]
pub fn set_network_proxy_settings(
    mode: kuku_remote::system_proxy::NetworkProxyMode,
    custom_url: String,
    control_plane_only: bool,
    bypass_hosts: String,
    _app: AppHandle,
    state: State<'_, RemoteAppState>,
) -> Result<NetworkProxySettingsView, String> {
    kuku_remote_backend::ops::set_network_proxy_settings(
        mode,
        custom_url,
        control_plane_only,
        bypass_hosts,
        &state,
    )
}

#[tauri::command]
pub async fn test_network_proxy(
    mode: kuku_remote::system_proxy::NetworkProxyMode,
    custom_url: String,
    control_plane_only: bool,
    bypass_hosts: String,
    state: State<'_, RemoteAppState>,
) -> Result<NetworkProxyTestResult, String> {
    Box::pin(kuku_remote_backend::ops::test_network_proxy(
        mode,
        custom_url,
        control_plane_only,
        bypass_hosts,
        &state,
    ))
    .await
}

#[tauri::command]
pub fn get_mcp_audit_recent(
    limit: Option<usize>,
    state: State<'_, RemoteAppState>,
) -> Vec<serde_json::Value> {
    let max_lines = limit.unwrap_or(50).clamp(1, 200);
    kuku_remote::vault::read_mcp_audit_tail(&state.data_dir, max_lines)
}

#[tauri::command]
pub fn get_piv_runtime_status(
    state: State<'_, RemoteAppState>,
) -> kuku_remote_backend::piv_auth::PivRuntimeStatusView {
    state.piv.status()
}

#[tauri::command]
pub async fn detect_piv_card() -> kuku_remote_backend::piv_auth::PivDetectedCardView {
    Box::pin(kuku_remote_backend::piv_auth::detect_piv_card_async()).await
}

struct TauriPivHost(AppHandle);

impl kuku_remote_backend::piv_auth::PivStateHost for TauriPivHost {
    fn access(&self, f: &mut dyn FnMut(&RemoteAppState)) {
        if let Some(st) = self.0.try_state::<RemoteAppState>() {
            f(&st);
        }
    }
}

#[tauri::command]
pub async fn unlock_with_piv(
    req: kuku_remote_backend::piv_auth::PivUnlockRequest,
    app: AppHandle,
    state: State<'_, RemoteAppState>,
) -> Result<kuku_remote_backend::piv_auth::PivRuntimeStatusView, String> {
    Box::pin(kuku_remote_backend::piv_auth::unlock_with_piv(
        &state,
        Arc::new(TauriPivHost(app)),
        req,
    ))
    .await
}

#[tauri::command]
pub fn lock_piv_session(reason: Option<String>, state: State<'_, RemoteAppState>) {
    let why = reason
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Locked by user");
    kuku_remote_backend::piv_auth::lock_and_zeroize(&state, why);
}

#[tauri::command]
pub async fn provision_portable_usb(
    req: kuku_remote_backend::piv_auth::PivProvisionRequest,
    state: State<'_, RemoteAppState>,
) -> Result<String, String> {
    Box::pin(kuku_remote_backend::piv_auth::provision_portable_usb(
        &state, req,
    ))
    .await
}

#[tauri::command]
pub async fn trigger_two_plane_sync(
    passphrase: Option<String>,
    state: State<'_, RemoteAppState>,
) -> Result<kuku_remote_backend::piv_auth::PivSyncOutcome, String> {
    Box::pin(kuku_remote_backend::piv_auth::trigger_two_plane_sync(
        &state,
        passphrase.as_deref(),
    ))
    .await
}

#[cfg(test)]
mod ipc_stack_budget_tests {
    use super::*;

    fn ret_sz_1<A1, R>(_: fn(A1) -> R) -> usize {
        std::mem::size_of::<R>()
    }
    fn ret_sz_2<A1, A2, R>(_: fn(A1, A2) -> R) -> usize {
        std::mem::size_of::<R>()
    }
    fn ret_sz_3<A1, A2, A3, R>(_: fn(A1, A2, A3) -> R) -> usize {
        std::mem::size_of::<R>()
    }
    fn ret_sz_4<A1, A2, A3, A4, R>(_: fn(A1, A2, A3, A4) -> R) -> usize {
        std::mem::size_of::<R>()
    }
    fn ret_sz_5<A1, A2, A3, A4, A5, R>(_: fn(A1, A2, A3, A4, A5) -> R) -> usize {
        std::mem::size_of::<R>()
    }
    fn ret_sz_6<A1, A2, A3, A4, A5, A6, R>(_: fn(A1, A2, A3, A4, A5, A6) -> R) -> usize {
        std::mem::size_of::<R>()
    }
    #[allow(clippy::too_many_arguments)]
    fn ret_sz_7<A1, A2, A3, A4, A5, A6, A7, R>(_: fn(A1, A2, A3, A4, A5, A6, A7) -> R) -> usize {
        std::mem::size_of::<R>()
    }
    #[allow(clippy::too_many_arguments)]
    fn ret_sz_8<A1, A2, A3, A4, A5, A6, A7, A8, R>(
        _: fn(A1, A2, A3, A4, A5, A6, A7, A8) -> R,
    ) -> usize {
        std::mem::size_of::<R>()
    }
    #[allow(clippy::too_many_arguments)]
    fn ret_sz_9<A1, A2, A3, A4, A5, A6, A7, A8, A9, R>(
        _: fn(A1, A2, A3, A4, A5, A6, A7, A8, A9) -> R,
    ) -> usize {
        std::mem::size_of::<R>()
    }
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn ret_sz_10<A1, A2, A3, A4, A5, A6, A7, A8, A9, A10, R>(
        _: fn(A1, A2, A3, A4, A5, A6, A7, A8, A9, A10) -> R,
    ) -> usize {
        std::mem::size_of::<R>()
    }

    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn ret_sz_11<A1, A2, A3, A4, A5, A6, A7, A8, A9, A10, A11, R>(
        _: fn(A1, A2, A3, A4, A5, A6, A7, A8, A9, A10, A11) -> R,
    ) -> usize {
        std::mem::size_of::<R>()
    }

    /// Android's `Ipc.kt` dispatches `Rust.ipc(...)` on a 1 MiB JVM `Executors.newSingleThreadExecutor()`
    /// thread (~800 KiB usable native stack above ART guard pages) and passes the command `Future`
    /// by value across 4 stack frames (`generate_handler!` -> `respond_async_serialized` ->
    /// `tauri::async_runtime::spawn` -> `tokio::task::spawn`). Every heavy Tauri async command MUST
    /// stay `<= 1024 B` so stack overflow (`SIGSEGV` `SEGV_ACCERR`) is impossible.
    #[test]
    fn tauri_async_command_futures_stay_under_1kb_for_android_ipc_thread() {
        type St = State<'static, RemoteAppState>;
        let checks: &[(&str, usize)] = &[
            (
                "smart_connect_mesh_node",
                ret_sz_11::<_, _, _, _, _, _, _, _, _, St, AppHandle, _>(smart_connect_mesh_node),
            ),
            (
                "connect_remote_host",
                ret_sz_6::<_, _, _, _, St, AppHandle, _>(connect_remote_host),
            ),
            (
                "connect_cloud_relay_node",
                ret_sz_5::<_, _, _, St, AppHandle, _>(connect_cloud_relay_node),
            ),
            (
                "connect_self_hosted_room_node",
                ret_sz_6::<_, _, _, _, St, AppHandle, _>(connect_self_hosted_room_node),
            ),
            (
                "connect_private_cloud_peer_id",
                ret_sz_4::<_, _, St, AppHandle, _>(connect_private_cloud_peer_id),
            ),
            (
                "reconnect_host_via_relay",
                ret_sz_5::<_, _, _, St, AppHandle, _>(reconnect_host_via_relay),
            ),
            (
                "handoff_reconnect_host",
                ret_sz_8::<_, _, _, _, _, _, St, AppHandle, _>(handoff_reconnect_host),
            ),
            (
                "try_silent_upgrade_connection",
                ret_sz_6::<_, _, _, _, St, AppHandle, _>(try_silent_upgrade_connection),
            ),
            ("scan_lan_hosts", ret_sz_2::<_, St, _>(scan_lan_hosts)),
            (
                "reset_remote_network_stack",
                ret_sz_3::<_, _, St, _>(reset_remote_network_stack),
            ),
            (
                "test_network_proxy",
                ret_sz_5::<_, _, _, _, St, _>(test_network_proxy),
            ),
            (
                "sign_in_pioneer_account",
                ret_sz_6::<_, _, _, _, _, St, _>(sign_in_pioneer_account),
            ),
            (
                "confirm_qr_login_uri",
                ret_sz_4::<_, _, _, St, _>(confirm_qr_login_uri),
            ),
            (
                "refresh_cloud_policy",
                ret_sz_1::<St, _>(refresh_cloud_policy),
            ),
            (
                "create_device_enroll_token",
                ret_sz_3::<_, _, St, _>(create_device_enroll_token),
            ),
            (
                "refresh_cloud_session",
                ret_sz_1::<St, _>(refresh_cloud_session),
            ),
            (
                "update_account_profile",
                ret_sz_4::<_, _, _, St, _>(update_account_profile),
            ),
            (
                "set_private_cloud_config",
                ret_sz_3::<_, _, St, _>(set_private_cloud_config),
            ),
            (
                "ensure_remote_app_ready",
                ret_sz_3::<_, St, AppHandle, _>(ensure_remote_app_ready),
            ),
            (
                "install_local_package_to_remote",
                ret_sz_5::<_, _, _, _, St, _>(install_local_package_to_remote),
            ),
            (
                "push_local_file_to_remote",
                ret_sz_5::<_, _, _, _, St, _>(push_local_file_to_remote),
            ),
            (
                "pull_remote_file_to_local",
                ret_sz_5::<_, _, _, _, St, _>(pull_remote_file_to_local),
            ),
            ("check_app_update", ret_sz_1::<St, _>(check_app_update)),
            (
                "rollback_last_hot_update",
                ret_sz_2::<_, St, _>(rollback_last_hot_update),
            ),
            (
                "flush_pending_rollback_feedback",
                ret_sz_1::<St, _>(flush_pending_rollback_feedback),
            ),
            (
                "submit_auto_rollback_feedback",
                ret_sz_2::<_, St, _>(submit_auto_rollback_feedback),
            ),
            (
                "download_and_install_app_update",
                ret_sz_2::<_, St, _>(download_and_install_app_update),
            ),
            (
                "check_remote_host_update",
                ret_sz_2::<_, St, _>(check_remote_host_update),
            ),
            (
                "trigger_remote_host_update",
                ret_sz_4::<_, _, _, St, _>(trigger_remote_host_update),
            ),
            (
                "open_remote_terminal",
                ret_sz_9::<_, _, _, _, _, _, _, _, St, _>(open_remote_terminal),
            ),
            (
                "exec_remote_command",
                ret_sz_7::<_, _, _, _, _, _, St, _>(exec_remote_command),
            ),
            (
                "paste_image_to_remote_terminal",
                ret_sz_5::<_, _, _, _, St, _>(paste_image_to_remote_terminal),
            ),
            (
                "submit_anonymous_crash_report",
                ret_sz_6::<_, _, _, _, _, St, _>(submit_anonymous_crash_report),
            ),
            (
                "submit_pending_connect_auth",
                ret_sz_5::<_, _, _, _, St, _>(submit_pending_connect_auth),
            ),
            (
                "set_remote_cursor_capture",
                ret_sz_4::<_, _, _, St, _>(set_remote_cursor_capture),
            ),
            (
                "set_remote_host_cursor_hidden",
                ret_sz_4::<_, _, _, St, _>(set_remote_host_cursor_hidden),
            ),
            (
                "create_remote_virtual_display",
                ret_sz_9::<_, _, _, _, _, _, _, St, AppHandle, _>(create_remote_virtual_display),
            ),
            (
                "expand_local_drop_paths",
                ret_sz_1::<_, _>(expand_local_drop_paths),
            ),
            (
                "read_local_clipboard_bundle",
                ret_sz_2::<AppHandle, _, _>(read_local_clipboard_bundle),
            ),
            (
                "write_local_clipboard_files",
                ret_sz_1::<_, _>(write_local_clipboard_files),
            ),
            (
                "get_remote_clipboard_bundle",
                ret_sz_3::<_, _, St, _>(get_remote_clipboard_bundle),
            ),
            (
                "stage_remote_clipboard_files",
                ret_sz_4::<_, _, _, St, _>(stage_remote_clipboard_files),
            ),
            (
                "sync_remote_clipboard_files_to_local",
                ret_sz_5::<AppHandle, St, _, _, _, _>(sync_remote_clipboard_files_to_local),
            ),
            (
                "resolve_remote_drop_target",
                ret_sz_5::<_, _, _, _, St, _>(resolve_remote_drop_target),
            ),
            (
                "inspect_remote_active_drag",
                ret_sz_3::<_, _, St, _>(inspect_remote_active_drag),
            ),
            (
                "pull_remote_drag_files_to_local",
                ret_sz_6::<AppHandle, St, _, _, _, _, _>(pull_remote_drag_files_to_local),
            ),
            (
                "start_native_file_drag",
                ret_sz_2::<tauri::WebviewWindow, _, _>(start_native_file_drag),
            ),
            (
                "reveal_local_path_in_folder",
                ret_sz_1::<_, _>(reveal_local_path_in_folder),
            ),
            (
                "release_remote_modifiers",
                ret_sz_3::<_, _, St, _>(release_remote_modifiers),
            ),
            (
                "set_remote_stream_quality",
                ret_sz_8::<_, _, _, _, _, _, _, St, _>(set_remote_stream_quality),
            ),
            (
                "host_power_control",
                ret_sz_4::<_, _, _, St, _>(host_power_control),
            ),
            (
                "wake_remote_device",
                ret_sz_4::<_, _, _, St, _>(wake_remote_device),
            ),
            (
                "inspect_local_wol_readiness",
                ret_sz_2::<_, St, _>(inspect_local_wol_readiness),
            ),
            (
                "apply_local_wol_os_setup",
                ret_sz_3::<_, _, St, _>(apply_local_wol_os_setup),
            ),
            (
                "verify_local_wol_availability",
                ret_sz_3::<_, _, St, _>(verify_local_wol_availability),
            ),
            (
                "set_agent_wol_config",
                ret_sz_5::<_, _, _, _, St, _>(set_agent_wol_config),
            ),
            (
                "trigger_custom_power_webhook",
                ret_sz_5::<_, _, _, _, _, _>(trigger_custom_power_webhook),
            ),
            (
                "subscribe_remote_stream",
                ret_sz_8::<_, _, _, _, _, _, tauri::Window, St, _>(
                    subscribe_remote_stream,
                ),
            ),
            (
                "unsubscribe_remote_stream",
                ret_sz_5::<_, _, _, tauri::Window, St, _>(
                    unsubscribe_remote_stream,
                ),
            ),
            (
                "open_vm_remote_window",
                ret_sz_10::<_, _, _, _, _, _, _, _, St, AppHandle, _>(open_vm_remote_window),
            ),
            (
                "close_current_remote_window",
                ret_sz_5::<_, _, tauri::WebviewWindow, St, AppHandle, _>(
                    close_current_remote_window,
                ),
            ),
            (
                "activate_stage_window_tab",
                ret_sz_5::<_, _, tauri::WebviewWindow, St, AppHandle, _>(activate_stage_window_tab),
            ),
            (
                "close_stage_window_tab",
                ret_sz_6::<_, _, _, tauri::WebviewWindow, St, AppHandle, _>(close_stage_window_tab),
            ),
            (
                "detach_stage_tab_to_window",
                ret_sz_7::<_, _, _, _, tauri::WebviewWindow, St, AppHandle, _>(
                    detach_stage_tab_to_window,
                ),
            ),
            (
                "merge_stage_tab_into_window",
                ret_sz_6::<_, _, _, tauri::WebviewWindow, St, AppHandle, _>(
                    merge_stage_tab_into_window,
                ),
            ),
            (
                "merge_all_stage_windows_into_current",
                ret_sz_3::<tauri::WebviewWindow, St, AppHandle, _>(
                    merge_all_stage_windows_into_current,
                ),
            ),
            (
                "complete_stage_tab_drop",
                ret_sz_8::<_, _, _, _, _, tauri::WebviewWindow, St, AppHandle, _>(
                    complete_stage_tab_drop,
                ),
            ),
            (
                "set_agent_security_options",
                ret_sz_7::<_, _, _, _, _, _, St, _>(set_agent_security_options),
            ),
            (
                "set_agent_host_preferences",
                ret_sz_8::<_, _, _, _, _, _, AppHandle, St, _>(set_agent_host_preferences),
            ),
        ];

        for &(name, sz) in checks {
            assert!(
                sz <= 1024,
                "Tauri async command `{name}` Future is {sz} B (> 1024 B limit); wrap in `Box::pin(...)` to prevent Android 1 MiB IPC thread stack overflow!"
            );
        }
    }

    #[test]
    fn silent_upgrade_and_udp_rebind_backoff_schedules_enforce_anti_storm_caps() {
        assert_eq!(
            silent_upgrade_probe_backoff_duration(1),
            std::time::Duration::from_secs(8)
        );
        assert_eq!(
            silent_upgrade_probe_backoff_duration(2),
            std::time::Duration::from_secs(20)
        );
        assert_eq!(
            silent_upgrade_probe_backoff_duration(3),
            std::time::Duration::from_secs(45)
        );
        assert_eq!(
            silent_upgrade_probe_backoff_duration(4),
            std::time::Duration::from_secs(120)
        );
        assert_eq!(
            silent_upgrade_probe_backoff_duration(5),
            std::time::Duration::from_secs(300)
        );
        assert_eq!(
            silent_upgrade_probe_backoff_duration(99),
            std::time::Duration::from_secs(300)
        );

        assert_eq!(
            udp_rebind_backoff_duration(1),
            std::time::Duration::from_secs(30)
        );
        assert_eq!(
            udp_rebind_backoff_duration(2),
            std::time::Duration::from_secs(60)
        );
        assert_eq!(
            udp_rebind_backoff_duration(3),
            std::time::Duration::from_secs(120)
        );
        assert_eq!(
            udp_rebind_backoff_duration(50),
            std::time::Duration::from_secs(120)
        );
    }

    #[test]
    fn parse_stream_quality_preset_arg_maps_original_and_standard_tiers() {
        assert_eq!(
            parse_stream_quality_preset_arg("original", None),
            (kuku_proto::StreamQualityPreset::Original, None)
        );
        assert_eq!(
            parse_stream_quality_preset_arg(" ORIGINAL ", Some(0)),
            (kuku_proto::StreamQualityPreset::Original, None)
        );
        assert_eq!(
            parse_stream_quality_preset_arg("native", None),
            (kuku_proto::StreamQualityPreset::Original, None)
        );
        assert_eq!(
            parse_stream_quality_preset_arg("lossless", Some(2880)),
            (kuku_proto::StreamQualityPreset::Original, Some(2880))
        );
        assert_eq!(
            parse_stream_quality_preset_arg("p4k", None),
            (kuku_proto::StreamQualityPreset::Ultra, Some(2160))
        );
        assert_eq!(
            parse_stream_quality_preset_arg("p2k", None),
            (kuku_proto::StreamQualityPreset::Ultra, Some(1440))
        );
        assert_eq!(
            parse_stream_quality_preset_arg("ultra", None),
            (kuku_proto::StreamQualityPreset::Ultra, None)
        );
        assert_eq!(
            parse_stream_quality_preset_arg("p1080", None),
            (kuku_proto::StreamQualityPreset::Balanced, Some(1080))
        );
        assert_eq!(
            parse_stream_quality_preset_arg("p720", None),
            (kuku_proto::StreamQualityPreset::Smooth, Some(720))
        );
        assert_eq!(
            parse_stream_quality_preset_arg("auto", None),
            (kuku_proto::StreamQualityPreset::Auto, None)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Mutex, RwLock};

    #[test]
    fn temporary_trust_mode_preserves_ram_lease_without_disk_leak() {
        // Deterministically serialize after `agent_host::tests::signed_lease_same_account_zero_prompt_and_coexisting_credentials`
        // (which mutates the process-global `ACTIVE_CLOUD_LEASE` singleton) whenever `role-agent` tests run in the same binary.
        let has_filter_excluding_agent_host = std::env::args()
            .skip(1)
            .filter(|a| !a.starts_with('-'))
            .any(|f| {
                !"agent_host::tests::signed_lease_same_account_zero_prompt_and_coexisting_credentials"
                    .contains(f.as_str())
            });
        if !has_filter_excluding_agent_host && cfg!(feature = "role-agent") {
            let wait_start = std::time::Instant::now();
            while wait_start.elapsed() < std::time::Duration::from_secs(10) {
                if kuku_remote::trusted_cloud_authority_pubkey().is_some()
                    && kuku_remote::active_cloud_lease().is_none()
                {
                    std::thread::sleep(std::time::Duration::from_millis(30));
                    if kuku_remote::active_cloud_lease().is_none() {
                        break;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }

        let dir = std::env::temp_dir().join(format!(
            "kuku-temp-trust-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).expect("create temp test dir");

        let now_ms = kuku_remote::now_epoch_ms();
        let lease = kuku_proto::DeviceMeshLease {
            lease_id: "lease-temp-test-1".into(),
            user_id: "user-temp-42".into(),
            email: "temp@kukuvm.com".into(),
            device_id: "dev-temp-1".into(),
            node_kind: RemoteNodeKind::MacOsDesktop,
            apk_flavor: None,
            display_name: "Temp Mac".into(),
            os_platform: "macos".into(),
            public_key_hex: "11".repeat(32),
            policy: EntitlementPolicy::pioneer_free(),
            issued_at_ms: now_ms.saturating_sub(1_000),
            expires_at_ms: now_ms + 3_600_000,
            signature_hex: "22".repeat(64),
        };

        // Pre-seed `cloud_session.json` to ensure temporary mode wipes stale disk credentials too.
        save_cloud_session(
            &dir,
            &PersistedCloudSession {
                cloud_base_url: "https://control-remote.kukuvm.com".into(),
                access_token: "stale-disk-token".into(),
                refresh_token: "stale-refresh-token".into(),
                lease: lease.clone(),
            },
        )
        .expect("seed cloud_session.json");
        assert!(dir.join("cloud_session.json").exists());

        let temp_session = AccountSessionView {
            signed_in: true,
            email: Some("temp@kukuvm.com".into()),
            display_name: Some("Temp User".into()),
            avatar: None,
            client_prefs_json: None,
            cloud_url: Some("https://control-remote.kukuvm.com".into()),
            device_id: "dev-temp-1".into(),
            access_token: Some("tok-temp-secret".into()),
            refresh_token: None,
            lease: Some(lease.clone()),
            policy: EntitlementPolicy::pioneer_free(),
            cloud_online: true,
            cloud_error: None,
            trust_mode: "temporary".into(),
            temp_idle_timeout_mins: 30,
        };

        persist_account_respecting_trust_mode(&dir, &temp_session);

        // 1. Zero credentials or leases on disk (`cloud_session.json` removed, `account.json` blank).
        assert!(
            !dir.join("cloud_session.json").exists(),
            "temporary session must remove cloud_session.json from disk"
        );
        let raw_account_json =
            std::fs::read_to_string(dir.join("account.json")).expect("read account.json");
        assert!(!raw_account_json.contains("tok-temp-secret"));
        assert!(!raw_account_json.contains("lease-temp-test-1"));
        let disk_view: AccountSessionView =
            serde_json::from_str(&raw_account_json).expect("parse account.json");
        assert!(!disk_view.signed_in);
        assert!(disk_view.access_token.is_none());
        assert!(disk_view.refresh_token.is_none());
        assert!(disk_view.lease.is_none());

        // 2. Global RAM `active_cloud_lease()` MUST remain populated for same-account KRP handshakes!
        let active = kuku_remote::active_cloud_lease()
            .expect("active_cloud_lease must stay populated in RAM for temporary session");
        assert_eq!(active.lease_id, "lease-temp-test-1");
        assert_eq!(active.user_id, "user-temp-42");

        // 3. Defensive sync restores RAM lease from `state.account` if cleared, and `force_sign_out_state`
        //    (as well as persisting default session) wipes `active_cloud_lease()` to `None`.
        let clients = Arc::new(Mutex::new(HashMap::new()));
        let port_mapping = Arc::new(crate::port_mapping::PortMappingCoordinator::load_with_clients(
            &dir,
            Some(Arc::clone(&clients)),
        ));
        let state = RemoteAppState {
            data_dir: dir.clone(),
            device_id: "dev-temp-1".into(),
            device_pubkey_hex: "11".repeat(32),
            clients,
            connect_locks: Mutex::new(HashMap::new()),
            silent_upgrade_backoff: Mutex::new(HashMap::new()),
            standalone_windows: Mutex::new(HashMap::new()),
            active_window_streams: Mutex::new(HashMap::new()),
            window_display_slots: Mutex::new(HashMap::new()),
            created_virtual_displays: Mutex::new(HashMap::new()),
            last_net_reset_nic_hash: std::sync::atomic::AtomicU64::new(0),
            frame_ws_port: std::sync::atomic::AtomicU16::new(0),
            frame_ws_tickets: crate::frame_ws::FrameWsTicketStore::new(),
            ios_pip_gen: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            mcp_http_port: std::sync::atomic::AtomicU16::new(0),
            mcp_engine: Mutex::new(None),
            bookmarks: RwLock::new(Vec::new()),
            authorized_leases: RwLock::new(HashMap::new()),
            pending_auth_sealed_pins: Mutex::new(HashMap::new()),
            handoff_grace: Mutex::new(HashMap::new()),
            recently_kicked_hosts: Mutex::new(HashMap::new()),
            startup_handoff_armed: std::sync::atomic::AtomicBool::new(false),
            account: RwLock::new(temp_session),
            cloud_handle: Mutex::new(None),
            cloud_handle_gen: std::sync::atomic::AtomicU64::new(0),
            qr_challenge: Arc::new(Mutex::new(None)),
            standby_sh_config: RwLock::new(None),
            standby_sh_shutdown: Mutex::new(None),
            self_hosted_relays: RwLock::new(Vec::new()),
            network_proxy: RwLock::new(kuku_remote::system_proxy::NetworkProxySettings::default()),
            ui_preferences: RwLock::new(crate::UiPreferencesView::default()),
            pending_launch: Mutex::new(None),
            pending_packages: Mutex::new(Vec::new()),
            cached_update_check: RwLock::new(None),
            port_mapping,
            piv: Arc::new(kuku_remote_backend::piv_auth::PivSessionController::new_for_data_dir(&dir)),
            ui_port: std::sync::RwLock::new(Arc::new(crate::ui_port::NoopUiPort)),
            #[cfg(feature = "role-agent")]
            agent_backend: Arc::new(crate::agent_host::LocalAgentHostBackend::new(
                "dev-temp-1".into(),
                "Temp Device".into(),
                "android".into(),
                dir.join("staging"),
                Some("user-temp-42".into()),
            )),
        };

        kuku_remote::set_active_cloud_lease(None);
        ensure_active_cloud_lease_synced(&state);
        assert_eq!(
            kuku_remote::active_cloud_lease()
                .as_ref()
                .map(|l| l.lease_id.as_str()),
            Some("lease-temp-test-1")
        );

        let signed_out = force_sign_out_state(&state, "unit_test_sign_out");
        assert!(!signed_out.signed_in);
        assert!(kuku_remote::active_cloud_lease().is_none());

        kuku_remote::set_active_cloud_lease(Some(lease));
        persist_account_respecting_trust_mode(&dir, &AccountSessionView::default());
        assert!(kuku_remote::active_cloud_lease().is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn non_recoverable_ota_security_error_blocks_crypto_downgrade_and_checksum_fallback() {
        assert!(is_non_recoverable_ota_security_error(
            "invalid client OTA Ed25519 signature"
        ));
        assert!(is_non_recoverable_ota_security_error(
            "OTA_DOWNGRADE_BLOCKED: 拒绝安装旧版或同版本核心补丁"
        ));
        assert!(is_non_recoverable_ota_security_error(
            "更新包 SHA-256 完整性校验未通过"
        ));
        assert!(is_non_recoverable_ota_security_error(
            "新版 KuKu Remote.app 代码签名校验未通过 (codesign)"
        ));
        assert!(!is_non_recoverable_ota_security_error(
            "当前安装目录无写入权限（如通过 root .deb 安装）"
        ));
    }

    #[test]
    fn rpc_msg_to_remote_update_dto_maps_status_handoff_action_and_errors() {
        let status = rpc_msg_to_remote_update_dto(
            "host-1",
            kuku_proto::KrpRpcMessage::RemoteSelfUpdateStatus {
                current_version: "0.1.8.0070".into(),
                latest_version: Some("0.1.8.0071".into()),
                update_mode: "core_silent".into(),
                stage: "downloading".into(),
                percent: 42,
                file_size_bytes: 12_345,
                changelog: Some("Fix".into()),
                detail: "downloading".into(),
            },
        )
        .expect("map status");
        assert_eq!(status.host_id, "host-1");
        assert_eq!(status.latest_version.as_deref(), Some("0.1.8.0071"));
        assert_eq!(status.percent, 42);

        let handoff = rpc_msg_to_remote_update_dto(
            "host-1",
            kuku_proto::KrpRpcMessage::HostUpdatingHandoff {
                new_version: "0.1.8.0071".into(),
                estimated_handoff_ms: 1500,
                handoff_token: "tok".into(),
                preferred_endpoints: vec![],
                monitor_id: String::new(),
            },
        )
        .expect("map handoff");
        assert_eq!(handoff.stage, "handoff_ready");
        assert_eq!(handoff.latest_version.as_deref(), Some("0.1.8.0071"));

        let err = rpc_msg_to_remote_update_dto(
            "host-1",
            kuku_proto::KrpRpcMessage::Error {
                code: "OTA_ERR".into(),
                message: "boom".into(),
            },
        )
        .expect_err("map error");
        assert_eq!(err, "OTA_ERR: boom");
    }

    #[test]
    fn expand_local_drop_paths_preserves_hierarchy_skips_junk_and_symlinks() {
        let base = std::env::temp_dir().join(format!(
            "kuku-drop-expand-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let folder = base.join("MyFolder");
        let sub = folder.join("sub");
        std::fs::create_dir_all(&sub).expect("create temp dirs");
        std::fs::write(folder.join(".DS_Store"), b"junk").unwrap();
        std::fs::write(folder.join("Thumbs.db"), b"junk").unwrap();
        std::fs::write(folder.join("top.txt"), b"hello").unwrap();
        std::fs::write(sub.join("a.png"), b"pngdata").unwrap();
        let single = base.join("solo.bin");
        std::fs::write(&single, b"123").unwrap();

        #[cfg(unix)]
        {
            let _ = std::os::unix::fs::symlink(&folder, sub.join("cycle_link"));
        }

        let expanded = expand_local_drop_paths_sync(&[
            folder.to_string_lossy().into_owned(),
            single.to_string_lossy().into_owned(),
        ])
        .expect("expand drop paths");

        let rels: Vec<&str> = expanded.iter().map(|e| e.relative_path.as_str()).collect();
        assert_eq!(rels, vec!["MyFolder/top.txt", "MyFolder/sub/a.png", "solo.bin"]);
        assert!(expanded.iter().all(|e| !e.is_dir));
        assert_eq!(expanded[0].size_bytes, 5);
        assert_eq!(expanded[1].size_bytes, 7);
        assert_eq!(expanded[2].size_bytes, 3);

        let empty_dir = base.join("EmptyFolder");
        std::fs::create_dir_all(&empty_dir).unwrap();
        let expanded_empty =
            expand_local_drop_paths_sync(&[empty_dir.to_string_lossy().into_owned()])
                .expect("expand empty folder");
        assert_eq!(expanded_empty.len(), 1);
        assert!(expanded_empty[0].is_dir);
        assert_eq!(expanded_empty[0].relative_path, "EmptyFolder");

        let mut used = HashSet::new();
        let p1 = allocate_non_clobbering_dest(&base, "solo.bin", &mut used);
        assert_eq!(p1.file_name().unwrap().to_str(), Some("solo (1).bin"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn sanitize_clipboard_filename_and_cache_segment_block_traversal_and_reserved() {
        assert_eq!(sanitize_cache_segment("../../etc/passwd"), "etc_passwd");
        assert_eq!(sanitize_cache_segment("..."), "default");
        assert_eq!(sanitize_clipboard_filename("../../evil.png", 0), "evil.png");
        assert_eq!(sanitize_clipboard_filename("C:\\dir\\CON.txt", 3), "clipboard_file_3");
        assert_eq!(sanitize_clipboard_filename("..", 2), "clipboard_file_2");
    }

    #[test]
    fn macos_update_platform_slot_distinguishes_intel_x64_and_apple_silicon_arm64() {
        assert_eq!(macos_update_platform_slot_for_arch("x86_64"), "darwin-x64");
        assert_eq!(macos_update_platform_slot_for_arch("aarch64"), "darwin-arm64");
        assert_eq!(linux_update_platform_slot_for_arch("x86_64"), "linux-x64");
        assert_eq!(linux_update_platform_slot_for_arch("aarch64"), "linux-arm64");
    }

    #[test]
    fn hostname_extraction_and_lan_beacon_matching_cover_os_suffixes_and_mdns_slugs() {
        assert_eq!(
            extract_non_ip_hostname_and_port("192.168.1.42:17582"),
            None
        );
        assert_eq!(
            extract_non_ip_hostname_and_port("[fe80::1]:17582"),
            None
        );
        assert_eq!(
            extract_non_ip_hostname_and_port("localhost:17582"),
            None
        );
        assert_eq!(
            extract_non_ip_hostname_and_port("DESKTOP-ABCD:17582"),
            Some(("DESKTOP-ABCD".to_owned(), 17582))
        );
        assert_eq!(
            extract_non_ip_hostname_and_port("Office-Mac.local.:17583"),
            Some(("Office-Mac.local".to_owned(), 17583))
        );
        assert_eq!(strip_local_mdns_suffix("Office-Mac.local."), "Office-Mac");
        assert_eq!(strip_local_mdns_suffix("DESKTOP-ABCD"), "DESKTOP-ABCD");

        let peer = kuku_remote::DiscoveredPeer {
            addr: "192.168.1.88:17582".to_owned(),
            beacon: kuku_proto::LanDiscoveryBeacon {
                protocol_version: 1,
                host_id: "kcremote-aabbccddeeff".to_owned(),
                host_name: "Office Mac (macOS)".to_owned(),
                platform: "macos".to_owned(),
                krp_port: 17582,
                requires_pin: false,
                target_count: 2,
                running_count: 2,
                account_id_hint: None,
            },
        };
        assert!(lan_peer_matches_hostname(&peer, "Office-Mac"));
        assert!(lan_peer_matches_hostname(&peer, "office mac"));
        assert!(lan_peer_matches_hostname(&peer, "Office-Mac.local"));
        assert!(lan_peer_matches_hostname(&peer, "kcremote-aabbccddeeff"));
        assert!(!lan_peer_matches_hostname(&peer, "Other-PC"));
    }

    #[test]
    fn preferred_self_hosted_relay_auto_selects_configured_node_and_respects_official_override() {
        let meta_only = SelfHostedRelayNode {
            id: "sh-meta".into(),
            name: "Synced Metadata Only".into(),
            ws_url: "wss://meta.example.com:17690".into(),
            access_token: None,
            server_pubkey_hex: None,
            connection_mode: Some("auto".into()),
            link_mode: None,
            updated_at_ms: 100,
        };
        let active_keyed = SelfHostedRelayNode {
            id: "sh-keyed".into(),
            name: "Keyed Edge".into(),
            ws_url: "wss://edge.example.com:17690".into(),
            access_token: Some("edge_secret_2026".into()),
            server_pubkey_hex: None,
            connection_mode: Some("relay_only".into()),
            link_mode: None,
            updated_at_ms: 200,
        };
        let standby = SelfHostedRelayNode {
            id: "private-cloud".into(),
            name: "Private Cloud".into(),
            ws_url: "ws://10.0.0.2:17690".into(),
            access_token: Some("standby_secret_99".into()),
            server_pubkey_hex: None,
            connection_mode: None,
            link_mode: None,
            updated_at_ms: 0,
        };
        let list = vec![meta_only.clone(), active_keyed.clone()];

        // 1. Default auto-pick prefers the first saved node with a non-empty access_token.
        let picked =
            resolve_preferred_self_hosted_relay_from_parts(&list, Some(standby.clone()), None, None);
        assert_eq!(picked.as_ref().map(|n| n.id.as_str()), Some("sh-keyed"));

        // 2. Saved UI preference `__official__` disables auto-pick so user stays on Official Relay.
        let pref_official = resolve_preferred_self_hosted_relay_from_parts(
            &list,
            Some(standby.clone()),
            Some(OFFICIAL_RELAY_OVERRIDE_ID),
            None,
        );
        assert!(pref_official.is_none());

        // 3. Explicit per-connect `self_hosted_relay_id` overrides saved `__official__` preference.
        let explicit_override = resolve_preferred_self_hosted_relay_from_parts(
            &list,
            Some(standby.clone()),
            Some(OFFICIAL_RELAY_OVERRIDE_ID),
            Some("sh-keyed"),
        );
        assert_eq!(
            explicit_override.as_ref().map(|n| n.id.as_str()),
            Some("sh-keyed")
        );

        // 4. Explicit `__official__` overrides a saved self-hosted preference.
        let explicit_official = resolve_preferred_self_hosted_relay_from_parts(
            &list,
            Some(standby.clone()),
            Some("sh-keyed"),
            Some(OFFICIAL_RELAY_OVERRIDE_ID),
        );
        assert!(explicit_official.is_none());

        // 5. Empty saved list falls back to Private Cloud standby config.
        let fallback_standby =
            resolve_preferred_self_hosted_relay_from_parts(&[], Some(standby), None, None);
        assert_eq!(
            fallback_standby.as_ref().map(|n| n.id.as_str()),
            Some("private-cloud")
        );
    }

    #[test]
    fn sync_remote_host_identities_tick_skips_uninitialized_rev0_and_emits_on_respawn_with_same_rev() {
        let dir = std::env::temp_dir().join(format!(
            "kuku-nodes-watch-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let state = RemoteAppState::with_data_dir_headless_mcp(dir.clone());
        let mut cursor = CloudNodesWatchCursor::default();
        let mut client_name_revs = HashMap::new();

        let make_reg = |dev: &str| kuku_proto::MeshDeviceRegistration {
            device_id: dev.to_owned(),
            display_name: "Test Mac".to_owned(),
            os_platform: "macos".to_owned(),
            node_kind: kuku_proto::RemoteNodeKind::MacOsDesktop,
            apk_flavor: None,
            public_key_hex: "11".repeat(32),
            krp_port: 0,
            lan_addrs: Vec::new(),
            wan_addrs: Vec::new(),
            wol_enabled: false,
            wol_macs: Vec::new(),
            wol_broadcast_addrs: Vec::new(),
            requires_pin: false,
            targets: Vec::new(),
            ext: kuku_proto::KrpExtBag::new(),
        };
        let make_node = |dev: &str, name: &str| MeshNodeSummary {
            device_id: dev.to_owned(),
            user_id: "user-1".to_owned(),
            display_name: name.to_owned(),
            os_platform: "windows".to_owned(),
            node_kind: kuku_proto::RemoteNodeKind::WindowsDesktop,
            apk_flavor: None,
            public_key_hex: None,
            online: true,
            krp_port: 17560,
            lan_addrs: Vec::new(),
            wan_addrs: Vec::new(),
            wol_enabled: false,
            wol_macs: Vec::new(),
            wol_broadcast_addrs: Vec::new(),
            requires_pin: false,
            targets: Vec::new(),
            last_seen_ms: 1,
            ext: kuku_proto::KrpExtBag::new(),
        };

        // 1. Newly spawned handle at cur_rev == 0 must NOT emit [] and has no live snapshot yet.
        let h1 = kuku_remote::spawn_cloud_mesh_agent(
            "http://127.0.0.1:0".into(),
            "tok-1".into(),
            make_reg("dev-self"),
            kuku_proto::EntitlementPolicy::default(),
            None,
        );
        state.replace_cloud_handle(Some(h1));
        assert!(live_cloud_mesh_nodes_snapshot(&state).is_none());
        let (nodes_0, _) =
            sync_remote_host_identities_tick(&state, &mut cursor, &mut client_name_revs);
        assert!(nodes_0.is_none());

        // 2. First DirectorySnapshot (rev = 1) emits nodes and satisfies live snapshot fallback.
        if let Ok(ch) = state.cloud_handle.lock()
            && let Some(ref handle) = *ch
        {
            if let Ok(mut g) = handle.nodes.write() {
                *g = vec![make_node("pc-1", "Office PC")];
            }
            handle
                .nodes_rev
                .store(1, std::sync::atomic::Ordering::SeqCst);
        }
        assert_eq!(
            live_cloud_mesh_nodes_snapshot(&state).map(|v| v.len()),
            Some(1)
        );
        let (nodes_1, _) =
            sync_remote_host_identities_tick(&state, &mut cursor, &mut client_name_revs);
        assert_eq!(nodes_1.as_ref().map(|v| v.len()), Some(1));

        // 3. Unchanged rev = 1 on same handle does not re-emit.
        let (nodes_same, _) =
            sync_remote_host_identities_tick(&state, &mut cursor, &mut client_name_revs);
        assert!(nodes_same.is_none());

        // 4. Respawned handle starts at rev = 0 -> must NOT emit [].
        let h2 = kuku_remote::spawn_cloud_mesh_agent(
            "http://127.0.0.1:0".into(),
            "tok-1".into(),
            make_reg("dev-self"),
            kuku_proto::EntitlementPolicy::default(),
            None,
        );
        state.replace_cloud_handle(Some(h2));
        let (nodes_h2_rev0, _) =
            sync_remote_host_identities_tick(&state, &mut cursor, &mut client_name_revs);
        assert!(nodes_h2_rev0.is_none());

        // 5. Respawned handle reaching rev = 1 MUST emit even though previous handle was also rev = 1.
        if let Ok(ch) = state.cloud_handle.lock()
            && let Some(ref handle) = *ch
        {
            if let Ok(mut g) = handle.nodes.write() {
                *g = vec![make_node("pc-1", "Office PC"), make_node("pc-2", "Home PC")];
            }
            handle
                .nodes_rev
                .store(1, std::sync::atomic::Ordering::SeqCst);
        }
        let (nodes_h2_rev1, _) =
            sync_remote_host_identities_tick(&state, &mut cursor, &mut client_name_revs);
        assert_eq!(nodes_h2_rev1.as_ref().map(|v| v.len()), Some(2));

        // 6. Respawned handle already at rev = 1 before tick also emits.
        let h3 = kuku_remote::spawn_cloud_mesh_agent(
            "http://127.0.0.1:0".into(),
            "tok-1".into(),
            make_reg("dev-self"),
            kuku_proto::EntitlementPolicy::default(),
            None,
        );
        if let Ok(mut g) = h3.nodes.write() {
            *g = vec![make_node("pc-3", "Lab PC")];
        }
        h3.nodes_rev.store(1, std::sync::atomic::Ordering::SeqCst);
        state.replace_cloud_handle(Some(h3));
        let (nodes_h3_rev1, _) =
            sync_remote_host_identities_tick(&state, &mut cursor, &mut client_name_revs);
        assert_eq!(nodes_h3_rev1.as_ref().map(|v| v.len()), Some(1));

        state.replace_cloud_handle(None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn direct_p2p_media_blackhole_cooldown_is_60s_and_clears_on_nic_change() {
        assert_eq!(
            DIRECT_P2P_MEDIA_BLACKHOLE_COOLDOWN,
            std::time::Duration::from_secs(60)
        );
        let hid = "host-blackhole-unit-test";
        clear_direct_p2p_media_blackholed(hid);
        assert!(!is_direct_p2p_media_blackholed(hid));

        mark_direct_p2p_media_blackholed(hid);
        assert!(is_direct_p2p_media_blackholed(hid));
        assert!(should_skip_silent_upgrade_for_blackhole(hid, false));

        // NIC change clears the host's blackhole entry before checking whether to skip upgrade.
        assert!(!should_skip_silent_upgrade_for_blackhole(hid, true));
        assert!(!is_direct_p2p_media_blackholed(hid));
    }

    #[test]
    fn connect_lock_resolves_host_id_from_bookmark_and_authorized_lease_for_udp_addr() {
        let dir = std::env::temp_dir().join(format!(
            "kuku-connect-lock-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let state = RemoteAppState::with_data_dir_headless_mcp(dir.clone());

        // 1. Unknown address falls back to clean_addr as lock key.
        let (hid_missing, key_missing) =
            resolve_connect_lock_key_for_addr(&state, "udp://125.71.10.20:60364");
        assert_eq!(hid_missing, None);
        assert_eq!(key_missing, "udp://125.71.10.20:60364");

        // 2. Authorized session lease with `direct_addr` resolves `host_id` for both `udp://` and bare addrs.
        let now_ms = kuku_remote::now_epoch_ms();
        if let Ok(mut map) = state.authorized_leases.write() {
            map.insert(
                "host-lease-1".to_owned(),
                kuku_remote_backend::AuthorizedSessionLease {
                    host_id: "host-lease-1".to_owned(),
                    host_name: "Lease Host".to_owned(),
                    host_platform: "windows".to_owned(),
                    direct_addr: Some("udp://125.71.10.20:60364".to_owned()),
                    mesh_node: None,
                    peer_code: None,
                    host_identity_pubkey_hex: None,
                    sealed_session_pin: None,
                    expires_at_ms: now_ms + 60_000,
                },
            );
        }
        let (hid_udp, key_udp) =
            resolve_connect_lock_key_for_addr(&state, "udp://125.71.10.20:60364");
        assert_eq!(hid_udp.as_deref(), Some("host-lease-1"));
        assert_eq!(key_udp, "host-lease-1");
        assert!(Arc::ptr_eq(
            &state.connect_lock_for(&key_udp),
            &state.connect_lock_for("host-lease-1")
        ));

        let (hid_bare, key_bare) = resolve_connect_lock_key_for_addr(&state, "125.71.10.20:60364");
        assert_eq!(hid_bare.as_deref(), Some("host-lease-1"));
        assert_eq!(key_bare, "host-lease-1");

        // 3. Bookmark entry also resolves `host_id` when connecting by `udp://` or bare addr.
        if let Ok(mut bms) = state.bookmarks.write() {
            bms.push(SavedHostBookmark {
                host_id: "host-bm-2".to_owned(),
                host_name: "Bookmark Host".to_owned(),
                addr: "192.168.1.99:17560".to_owned(),
                security_pin: None,
                host_identity_pubkey_hex: None,
                ..Default::default()
            });
        }
        let (hid_bm, key_bm) =
            resolve_connect_lock_key_for_addr(&state, "udp://192.168.1.99:17560");
        assert_eq!(hid_bm.as_deref(), Some("host-bm-2"));
        assert_eq!(key_bm, "host-bm-2");
        assert!(Arc::ptr_eq(
            &state.connect_lock_for(&key_bm),
            &state.connect_lock_for("host-bm-2")
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sync_remote_clipboard_result_deserializes_with_and_without_saved_dir() {
        let legacy: SyncRemoteClipboardResult = serde_json::from_str(
            r#"{"staged_paths":["/tmp/a.png"],"total_bytes":128,"seq":9}"#,
        )
        .expect("legacy payload without saved_dir must deserialize");
        assert_eq!(legacy.staged_paths, vec!["/tmp/a.png"]);
        assert_eq!(legacy.total_bytes, 128);
        assert_eq!(legacy.seq, 9);
        assert_eq!(legacy.saved_dir, None);

        let mobile: SyncRemoteClipboardResult = serde_json::from_str(
            r#"{"staged_paths":["Download/KuKuRemote/a.png"],"total_bytes":128,"seq":42,"saved_dir":"Download/KuKuRemote"}"#,
        )
        .expect("mobile payload with saved_dir must deserialize");
        assert_eq!(mobile.saved_dir.as_deref(), Some("Download/KuKuRemote"));
    }

    #[test]
    fn normalized_relative_path_preserves_nested_subdirectories() {
        let root = Path::new("/tmp/kuku-session");
        let nested = root.join("docs").join("2026").join("report.pdf");
        assert_eq!(
            normalized_relative_path(root, &nested, "report.pdf"),
            "docs/2026/report.pdf"
        );
        let outside = Path::new("/other/place/fallback.txt");
        assert_eq!(
            normalized_relative_path(root, outside, "fallback.txt"),
            "fallback.txt"
        );
    }

    #[test]
    fn custom_power_webhook_validator_enforces_scheme_method_headers_and_body() {
        assert!(validate_custom_power_webhook_input("file:///etc/passwd", "POST", &[], None).is_err());
        assert!(validate_custom_power_webhook_input("javascript:alert(1)", "GET", &[], None).is_err());
        assert!(validate_custom_power_webhook_input("http://192.168.1.50:8123/api/services/switch/turn_on", "DELETE", &[], None).is_err());

        let too_many: Vec<CustomPowerWebhookHeader> = (0..17)
            .map(|i| CustomPowerWebhookHeader {
                key: format!("X-K-{i}"),
                value: "1".to_owned(),
            })
            .collect();
        assert!(validate_custom_power_webhook_input("https://example.com/hook", "POST", &too_many, None).is_err());

        let crlf = vec![CustomPowerWebhookHeader {
            key: "Authorization".to_owned(),
            value: "Bearer abc\r\nEvil: 1".to_owned(),
        }];
        assert!(validate_custom_power_webhook_input("https://example.com/hook", "POST", &crlf, None).is_err());

        let big_body = "x".repeat(64 * 1024 + 1);
        assert!(validate_custom_power_webhook_input("https://example.com/hook", "POST", &[], Some(&big_body)).is_err());

        let ok = validate_custom_power_webhook_input(
            "http://192.168.1.50:8123/api/webhook/pc_on",
            "post",
            &[CustomPowerWebhookHeader {
                key: "Authorization".to_owned(),
                value: "Bearer tok123".to_owned(),
            }],
            Some("{\"on\":true}"),
        )
        .expect("valid local LAN webhook must pass");
        assert_eq!(ok.1, reqwest::Method::POST);
        assert_eq!(ok.3.as_deref(), Some("{\"on\":true}"));

        let get_ok = validate_custom_power_webhook_input(
            "https://iot.example.com/wake",
            "GET",
            &[],
            Some("ignored-on-get"),
        )
        .expect("GET request ignores body cleanly");
        assert!(get_ok.3.is_none());
    }
}
