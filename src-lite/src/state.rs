//! Application state, bilingual localization helpers, and `UiPort` adapter for `kuku-remote-lite`.

use std::collections::HashMap;
use std::future::Future;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use cpui::Waker;
use kuku_proto::{
    MeshNodeSummary, OfficialRelayNodeCert, SelfHostedRelayNode, TrustedControllerEntry,
};
use kuku_remote::system_proxy::NetworkProxyMode;
use kuku_remote::{AppUpdateCheckView, DiscoveredPeer, SavedHostBookmark};
use kuku_remote_backend::app_sso::AppSsoChallengeView;
use kuku_remote_backend::autostart::MacosPreloginStatus;
use kuku_remote_backend::desktop_host::DesktopPermissionStatus;
use kuku_remote_backend::ops::{
    self, NetworkProxySettingsView, NetworkProxyTestResult, PrivateCloudStatusView,
};
use kuku_remote_backend::ota_updater::AppUpdateProgressEvent;
use kuku_remote_backend::piv_auth::{
    PivDetectedCardView, PivRuntimeStatusView, PivSyncOutcome,
};
use kuku_remote_backend::qr_login::DesktopQrLoginChallengeView;
use kuku_remote_backend::ui_port::UiPort;
use kuku_remote_backend::win_service::WindowsPreloginStatus;
use kuku_remote_backend::{
    AccountSessionView, AgentHostStatusView, PendingControlApprovalView, RemoteAppState,
};
use tokio::runtime::Runtime;
use tokio::sync::mpsc::UnboundedSender;

use crate::remote_session::ActiveRemoteSession;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Zh,
    En,
}

impl Lang {
    pub fn pick<'a>(self, zh: &'a str, en: &'a str) -> &'a str {
        match self {
            Lang::Zh => zh,
            Lang::En => en,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Remote,
    Host,
    Account,
    Relay,
    Service,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectMode {
    Direct,
    Relay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceFilter {
    All,
    Online,
}

#[derive(Debug, Clone)]
pub struct PendingToast {
    pub message: String,
    pub is_error: bool,
}

#[derive(Debug)]
pub enum LiteMsg {
    RefreshAll,
    HostStatus(Result<AgentHostStatusView, String>),
    AccountUpdated(Result<AccountSessionView, String>),
    MeshNodes(Result<Vec<MeshNodeSummary>, String>),
    QrChallenge(Result<DesktopQrLoginChallengeView, String>),
    AppSsoChallenge(Result<AppSsoChallengeView, String>),
    OfficialRelays(Result<Vec<OfficialRelayNodeCert>, String>),
    RelayRtts(Vec<(String, Option<u32>)>),
    PrivateCloud(Result<PrivateCloudStatusView, String>),
    PrivateCloudPeers(Result<Vec<MeshNodeSummary>, String>),
    ProxyTest(Result<NetworkProxyTestResult, String>),
    DesktopPermissions(Result<DesktopPermissionStatus, String>),
    MacosPrelogin(Result<MacosPreloginStatus, String>),
    WindowsPrelogin(Result<WindowsPreloginStatus, String>),
    UpdateCheck(Result<AppUpdateCheckView, String>),
    UpdateProgress(AppUpdateProgressEvent),
    IncomingApproval(Option<PendingControlApprovalView>),
    LanPeers(Vec<DiscoveredPeer>),
    RemoteConnected(Result<ActiveRemoteSession, String>),
    RemoteDisconnected {
        host_id: String,
        reason: String,
    },
    RemoteClipboardPulled(Result<String, String>),
    PivCard(PivDetectedCardView),
    PivStatusUpdated(PivRuntimeStatusView),
    PivUnlocked(Result<PivRuntimeStatusView, String>),
    PivSyncDone(Result<PivSyncOutcome, String>),
    PivProvisioned(Result<String, String>),
    WolReadiness(Result<kuku_remote::wol::LocalWolReadinessReport, String>),
    WolOsSetup(Result<kuku_remote::wol::LocalWolOsSetupResult, String>),
    WolVerify(Result<kuku_remote::wol::LocalWolVerifyResult, String>),
    WakeDeviceResult(Result<ops::WakeRemoteDeviceResult, String>),
    ShowMainWindow,
    RequestExit(i32),
}

/// Bridges backend UI events (`incoming-control-approval`, `app-update-progress`, SSO, tray)
/// into the `cpui` message queue + `Waker`.
pub struct LiteUiPort {
    tx: UnboundedSender<LiteMsg>,
    waker: Mutex<Option<Waker>>,
    state: OnceLock<Arc<RemoteAppState>>,
    window_open: AtomicBool,
    window_visible: AtomicBool,
    quitting: AtomicBool,
}

impl LiteUiPort {
    pub fn new(tx: UnboundedSender<LiteMsg>, initially_visible: bool) -> Self {
        Self {
            tx,
            waker: Mutex::new(None),
            state: OnceLock::new(),
            window_open: AtomicBool::new(initially_visible),
            window_visible: AtomicBool::new(initially_visible),
            quitting: AtomicBool::new(false),
        }
    }

    pub fn bind_state(&self, state: Arc<RemoteAppState>) {
        let _ = self.state.set(state);
    }

    pub fn set_waker(&self, waker: Waker) {
        if let Ok(mut guard) = self.waker.lock() {
            *guard = Some(waker);
        }
    }

    pub fn wake(&self) {
        if let Ok(guard) = self.waker.lock()
            && let Some(w) = guard.as_ref()
        {
            w.wake();
        }
    }

    pub fn set_window_visibility(&self, open: bool, visible: bool) {
        self.window_open.store(open, Ordering::Relaxed);
        self.window_visible.store(visible, Ordering::Relaxed);
    }

    fn send(&self, msg: LiteMsg) {
        let _ = self.tx.send(msg);
        self.wake();
    }
}

impl UiPort for LiteUiPort {
    fn emit_json(&self, event: &str, payload: serde_json::Value) {
        match event {
            "incoming-control-approval" => {
                let parsed = serde_json::from_value::<PendingControlApprovalView>(payload).ok();
                self.send(LiteMsg::IncomingApproval(parsed));
            }
            "agent-host-guard-updated" | "agent-host-status-updated" => {
                self.send(LiteMsg::RefreshAll);
            }
            "piv-status-updated" => {
                if let Ok(parsed) = serde_json::from_value::<PivRuntimeStatusView>(payload) {
                    self.send(LiteMsg::PivStatusUpdated(parsed));
                } else if let Some(st) = self.state.get() {
                    self.send(LiteMsg::PivStatusUpdated(st.piv.status()));
                } else {
                    self.send(LiteMsg::RefreshAll);
                }
            }
            "account-sso-approved" => {
                if let Some(st) = self.state.get() {
                    let acc = ops::get_account_session(st);
                    self.send(LiteMsg::AccountUpdated(Ok(acc)));
                }
                self.send(LiteMsg::RefreshAll);
            }
            "app-update-progress" => {
                let ev = AppUpdateProgressEvent {
                    stage: payload
                        .get("stage")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_owned(),
                    version: payload
                        .get("version")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_owned(),
                    downloaded_bytes: payload
                        .get("downloadedBytes")
                        .or_else(|| payload.get("downloaded_bytes"))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0),
                    total_bytes: payload
                        .get("totalBytes")
                        .or_else(|| payload.get("total_bytes"))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0),
                    percent: payload
                        .get("percent")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0)
                        .min(100) as u8,
                    speed_bps: payload
                        .get("speedBps")
                        .or_else(|| payload.get("speed_bps"))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0),
                    detail: payload
                        .get("detail")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_owned(),
                };
                self.send(LiteMsg::UpdateProgress(ev));
            }
            _ => {}
        }
    }

    fn request_exit(&self, code: i32) {
        self.mark_quitting();
        self.send(LiteMsg::RequestExit(code));
    }

    fn mark_quitting(&self) {
        self.quitting.store(true, Ordering::Relaxed);
    }

    fn refresh_tray_and_guard(&self) {
        self.send(LiteMsg::RefreshAll);
    }

    fn show_main_window(&self, _section: Option<&str>) {
        self.send(LiteMsg::ShowMainWindow);
    }

    fn has_window(&self, label: &str) -> bool {
        label == "main" && self.window_open.load(Ordering::Relaxed)
    }

    fn is_window_visible(&self, label: &str) -> bool {
        label == "main" && self.window_visible.load(Ordering::Relaxed)
    }

    fn close_or_destroy_all_windows(&self) {
        self.mark_quitting();
        self.set_window_visibility(false, false);
        self.send(LiteMsg::RequestExit(0));
    }

    fn on_data_dir_ready(&self, _data_dir: &Path) {}

    fn spawn_app_sso_poller(
        &self,
        ticket_id: String,
        mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
        expires_at_ms: u64,
    ) {
        let Some(state) = self.state.get().cloned() else {
            return;
        };
        let tx = self.tx.clone();
        let waker = self.waker.lock().ok().and_then(|g| g.clone());
        let remain_ms = expires_at_ms
            .saturating_sub(kuku_remote::now_epoch_ms())
            .max(5_000);
        kuku_remote_backend::spawn_bg(async move {
            let deadline =
                tokio::time::Instant::now() + std::time::Duration::from_millis(remain_ms + 2_000);
            let mut ticker = tokio::time::interval(std::time::Duration::from_millis(1400));
            ticker.tick().await;
            loop {
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            break;
                        }
                    }
                    _ = tokio::time::sleep_until(deadline) => break,
                    _ = ticker.tick() => {
                        if let Ok(res) = kuku_remote_backend::app_sso::poll_app_sso_flow(&state, &ticket_id).await {
                            let done = res.status != "pending";
                            let _ = tx.send(LiteMsg::AppSsoChallenge(Ok(res)));
                            if let Some(w) = &waker {
                                w.wake();
                            }
                            if done {
                                break;
                            }
                        }
                    }
                }
            }
        });
    }

    fn stop_agent_sessions(&self, stop_all: bool, reason: &str) {
        if let Some(st) = self.state.get() {
            if stop_all {
                let _ = ops::stop_all_agent_sessions_inner(st, reason);
            } else {
                let _ = ops::disconnect_active_agent_sessions_inner(st, reason);
            }
            self.send(LiteMsg::RefreshAll);
        }
    }

    fn force_sign_out_state(&self, reason: &str) -> bool {
        if let Some(st) = self.state.get() {
            let acc = ops::force_sign_out_state(st, reason);
            self.send(LiteMsg::AccountUpdated(Ok(acc)));
            true
        } else {
            false
        }
    }

    fn broadcast_ota_handoff(&self, new_version: &str, estimated_ms: u32) -> bool {
        if let Some(st) = self.state.get() {
            return kuku_remote_backend::ota_updater::broadcast_agent_handoff(
                st,
                new_version,
                estimated_ms,
            );
        }
        false
    }

    fn stop_host_network_handles(&self) {
        if let Some(st) = self.state.get() {
            kuku_remote_backend::ota_updater::stop_state_network_handles(st);
        }
    }

    fn is_lite_shell(&self) -> bool {
        true
    }
}

/// Core mutable state owned by the single `cpui::App` instance.
pub struct LiteAppState {
    pub rt: Arc<Runtime>,
    pub backend: Arc<RemoteAppState>,
    pub ui_port: Arc<LiteUiPort>,
    pub tx: UnboundedSender<LiteMsg>,
    pub waker: Option<Waker>,

    pub lang: Lang,
    pub dark_mode: bool,
    pub tab: Tab,
    pub pending_toasts: Vec<PendingToast>,

    // Live snapshots pulled from `kuku_remote_backend`
    pub host_status: AgentHostStatusView,
    pub trusted_controllers: Vec<TrustedControllerEntry>,
    pub account: AccountSessionView,
    pub mesh_nodes: Vec<MeshNodeSummary>,
    pub official_relays: Vec<OfficialRelayNodeCert>,
    pub self_hosted_relays: Vec<SelfHostedRelayNode>,
    pub private_cloud: PrivateCloudStatusView,
    pub private_cloud_peers: Vec<MeshNodeSummary>,
    pub proxy_settings: NetworkProxySettingsView,
    pub proxy_test_result: Option<NetworkProxyTestResult>,
    pub permissions: Option<DesktopPermissionStatus>,
    pub macos_prelogin: Option<MacosPreloginStatus>,
    pub windows_prelogin: Option<WindowsPreloginStatus>,
    pub update_check: Option<AppUpdateCheckView>,
    pub update_progress: Option<AppUpdateProgressEvent>,
    pub diag_snapshot: Option<kuku_proto::DiagnosticLogSnapshot>,

    // Host tab inputs
    pub device_name_input: String,
    pub static_pin_input: String,
    pub dynamic_token_toggle: bool,
    pub manual_approval_toggle: bool,
    pub same_account_verify_toggle: bool,
    pub lan_only_toggle: bool,
    pub require_piv_hardware_controller_toggle: bool,
    pub host_min_direct_encryption_mode: String,
    pub allow_terminal_toggle: bool,
    pub allow_power_toggle: bool,
    pub mcp_allowed_toggle: bool,
    pub mcp_exec_toggle: bool,
    pub mcp_read_toggle: bool,
    pub mcp_write_toggle: bool,
    pub wol_readiness: Option<kuku_remote::wol::LocalWolReadinessReport>,
    pub wol_setup_result: Option<kuku_remote::wol::LocalWolOsSetupResult>,
    pub wol_verify_result: Option<kuku_remote::wol::LocalWolVerifyResult>,
    pub wol_selected_macs: Vec<String>,
    pub wol_bios_confirmed: bool,
    pub wol_enabled_toggle: bool,

    // Account tab inputs
    pub email_input: String,
    pub password_input: String,
    pub display_name_input: String,
    pub cloud_url_input: String,
    pub temporary_trust_toggle: bool,
    pub qr_challenge: Option<DesktopQrLoginChallengeView>,
    pub app_sso_challenge: Option<AppSsoChallengeView>,
    pub last_qr_poll_at_ms: u64,

    // Relay & Proxy inputs
    pub new_relay_name: String,
    pub new_relay_url: String,
    pub new_relay_token: String,
    pub new_relay_pubkey: String,
    pub new_relay_conn_mode: String,
    pub new_relay_link_mode: String,
    pub relay_bundle_input: String,
    pub relay_passphrase_input: String,
    pub private_cloud_url_input: String,
    pub private_cloud_key_input: String,
    pub proxy_mode_choice: usize,
    pub proxy_custom_url_input: String,
    pub proxy_control_only_toggle: bool,
    pub proxy_bypass_input: String,
    pub direct_encryption_mode: String,
    pub allow_wan_p2p_unencrypted_toggle: bool,
    pub preferred_self_hosted_relay_id: String,
    pub preferred_official_relay_id: String,
    pub prefer_official_relay_only: bool,
    pub connection_route_mode: String,
    pub relay_transport_mode: String,
    pub relay_disable_dscp: bool,
    pub relay_rtts: HashMap<String, Option<u32>>,

    // Service tab inputs
    pub launch_at_login_toggle: bool,
    pub close_to_tray_toggle: bool,
    /// Lite-only close-button preference (`false` = closing the main window exits cleanly;
    /// `true` = minimize to tray on close when tray is available).
    pub lite_hide_to_tray: bool,
    pub silent_autostart_toggle: bool,
    pub remember_hosting_toggle: bool,
    pub diag_warn_only: bool,
    pub busy_flags: HashMap<&'static str, bool>,

    // Controller tab state & active viewer session
    pub bookmarks: Vec<SavedHostBookmark>,
    pub lan_peers: Vec<DiscoveredPeer>,
    pub connect_mode: ConnectMode,
    pub device_search_input: String,
    pub device_filter: DeviceFilter,
    pub direct_addr_input: String,
    pub direct_pin_input: String,
    pub peer_code_input: String,
    pub selected_relay_idx: usize,
    pub active_remote: Option<ActiveRemoteSession>,
    pub prev_mouse_buttons: u8,
    pub prev_mouse_norm: Option<(i32, i32)>,
    pub remote_fullscreen: bool,
    pub remote_hud_hidden: bool,
    pub remote_hud_hover_revealed: bool,
    pub remote_hud_bottom_px: Option<f32>,
    pub remote_needs_focus: bool,
    pub piv_status: PivRuntimeStatusView,
    pub piv_card: Option<PivDetectedCardView>,
    pub piv_pin_input: String,
    pub piv_provision_pin_input: String,
    pub piv_force_retry: bool,
    pub piv_sync_passphrase: String,
    pub piv_provision_dir: String,
    pub piv_provision_label: String,
    pub last_piv_poll_ms: u64,
    #[cfg(feature = "readme-demo")]
    pub demo_active: bool,
    #[cfg(feature = "readme-demo")]
    pub demo_krp_port: Option<u16>,
}

impl LiteAppState {
    pub fn new(
        rt: Arc<Runtime>,
        backend: Arc<RemoteAppState>,
        ui_port: Arc<LiteUiPort>,
        tx: UnboundedSender<LiteMsg>,
    ) -> Self {
        let host_status = ops::get_agent_host_status_inner(&backend);
        let account = ops::get_account_session(&backend);
        let ui_prefs = ops::get_ui_preferences(&backend);
        let dark_mode = ui_prefs.theme.as_deref() != Some("light");
        let lang = match ui_prefs.language.as_deref() {
            Some("en") | Some("en-US") => Lang::En,
            _ => Lang::Zh,
        };
        let self_hosted_relays = ops::list_self_hosted_relays(&backend);
        let private_cloud = ops::get_private_cloud_config(&backend);
        let proxy_settings = ops::get_network_proxy_settings(&backend);
        let proxy_mode_choice = match proxy_settings.mode {
            NetworkProxyMode::System => 0,
            NetworkProxyMode::Direct => 1,
            NetworkProxyMode::Custom => 2,
        };
        let trusted_controllers = ops::list_trusted_controllers(&backend);
        let bookmarks = ops::list_bookmarks(&backend);
        let piv_status = backend.piv.status();

        Self {
            rt,
            backend: Arc::clone(&backend),
            ui_port,
            tx,
            waker: None,
            lang,
            dark_mode,
            tab: Tab::Remote,
            pending_toasts: Vec::new(),

            device_name_input: host_status.host_name.clone(),
            static_pin_input: String::new(),
            dynamic_token_toggle: host_status.dynamic_token_enabled,
            manual_approval_toggle: host_status.manual_approval_enabled,
            same_account_verify_toggle: host_status.require_verify_for_same_account,
            lan_only_toggle: host_status.lan_only_mode,
            require_piv_hardware_controller_toggle: host_status.require_piv_hardware_controller,
            host_min_direct_encryption_mode: ui_prefs.host_min_direct_encryption_mode.clone(),
            allow_terminal_toggle: host_status.allow_remote_terminal,
            allow_power_toggle: host_status.allow_guest_power_control,
            mcp_allowed_toggle: host_status.mcp_allowed,
            mcp_exec_toggle: host_status.mcp_allow_terminal_exec,
            mcp_read_toggle: host_status.mcp_allow_file_read,
            mcp_write_toggle: host_status.mcp_allow_file_write,
            wol_readiness: None,
            wol_setup_result: None,
            wol_verify_result: None,
            wol_selected_macs: host_status.wol_selected_macs.clone(),
            wol_bios_confirmed: host_status.wol_bios_confirmed,
            wol_enabled_toggle: host_status.wol_enabled,

            email_input: account.email.clone().unwrap_or_default(),
            password_input: String::new(),
            display_name_input: account.display_name.clone().unwrap_or_default(),
            cloud_url_input: account
                .cloud_url
                .clone()
                .unwrap_or_else(|| kuku_proto::DEFAULT_OFFICIAL_CLOUD_URL.to_owned()),
            temporary_trust_toggle: account.trust_mode == "temporary",
            qr_challenge: None,
            app_sso_challenge: None,
            last_qr_poll_at_ms: 0,

            new_relay_name: String::new(),
            new_relay_url: String::new(),
            new_relay_token: String::new(),
            new_relay_pubkey: String::new(),
            new_relay_conn_mode: "auto".to_owned(),
            new_relay_link_mode: "auto".to_owned(),
            relay_bundle_input: String::new(),
            relay_passphrase_input: ops::get_relay_sync_passphrase(&backend).unwrap_or_default(),
            private_cloud_url_input: private_cloud.ws_url.clone(),
            private_cloud_key_input: String::new(),
            proxy_mode_choice,
            proxy_custom_url_input: proxy_settings.custom_url.clone(),
            proxy_control_only_toggle: proxy_settings.control_plane_only,
            proxy_bypass_input: proxy_settings.bypass_hosts.clone(),
            direct_encryption_mode: ui_prefs.direct_encryption_mode.clone(),
            allow_wan_p2p_unencrypted_toggle: ui_prefs.allow_wan_p2p_unencrypted,
            preferred_self_hosted_relay_id: ui_prefs
                .preferred_self_hosted_relay_id
                .clone()
                .unwrap_or_default(),
            preferred_official_relay_id: ui_prefs
                .preferred_official_relay_id
                .clone()
                .unwrap_or_default(),
            prefer_official_relay_only: ui_prefs.prefer_official_relay_only,
            connection_route_mode: ui_prefs.connection_route_mode.clone(),
            relay_transport_mode: ui_prefs.relay_transport_mode.clone(),
            relay_disable_dscp: ui_prefs.relay_disable_dscp,
            relay_rtts: HashMap::new(),

            launch_at_login_toggle: host_status.launch_at_login,
            close_to_tray_toggle: host_status.close_to_tray,
            lite_hide_to_tray: false,
            silent_autostart_toggle: host_status.silent_autostart,
            remember_hosting_toggle: host_status.remember_hosting_state,
            diag_warn_only: false,

            host_status,
            trusted_controllers,
            account,
            mesh_nodes: Vec::new(),
            official_relays: Vec::new(),
            self_hosted_relays,
            private_cloud,
            private_cloud_peers: Vec::new(),
            proxy_settings,
            proxy_test_result: None,
            permissions: None,
            macos_prelogin: None,
            windows_prelogin: None,
            update_check: None,
            update_progress: None,
            diag_snapshot: None,
            busy_flags: HashMap::new(),

            bookmarks,
            lan_peers: Vec::new(),
            connect_mode: ConnectMode::Direct,
            device_search_input: String::new(),
            device_filter: DeviceFilter::All,
            direct_addr_input: String::new(),
            direct_pin_input: String::new(),
            peer_code_input: String::new(),
            selected_relay_idx: 0,
            active_remote: None,
            prev_mouse_buttons: 0,
            prev_mouse_norm: None,
            remote_fullscreen: false,
            remote_hud_hidden: false,
            remote_hud_hover_revealed: false,
            remote_hud_bottom_px: None,
            remote_needs_focus: false,
            piv_status,
            piv_card: None,
            piv_pin_input: String::new(),
            piv_provision_pin_input: String::new(),
            piv_force_retry: false,
            piv_sync_passphrase: String::new(),
            piv_provision_dir: String::new(),
            piv_provision_label: String::new(),
            last_piv_poll_ms: 0,
            #[cfg(feature = "readme-demo")]
            demo_active: false,
            #[cfg(feature = "readme-demo")]
            demo_krp_port: None,
        }
    }

    pub fn zeroize_sensitive_ram(&mut self) {
        self.mesh_nodes.clear();
        for bm in &mut self.bookmarks {
            if let Some(ref mut pin) = bm.security_pin {
                kuku_remote::zeroize_string(pin);
            }
        }
        self.bookmarks.clear();
        for r in &mut self.self_hosted_relays {
            if let Some(ref mut tok) = r.access_token {
                kuku_remote::zeroize_string(tok);
            }
        }
        self.self_hosted_relays.clear();
        kuku_remote::zeroize_string(&mut self.private_cloud.ws_url);
        kuku_remote::zeroize_string(&mut self.private_cloud.peer_code);
        kuku_remote::zeroize_string(&mut self.private_cloud.device_id);
        self.private_cloud = PrivateCloudStatusView {
            enabled: false,
            ws_url: String::new(),
            has_key: false,
            peer_code: String::new(),
            device_id: String::new(),
        };
        self.private_cloud_peers.clear();
        self.lan_peers.clear();
        kuku_remote::zeroize_string(&mut self.proxy_settings.custom_url);
        kuku_remote::zeroize_string(&mut self.proxy_settings.bypass_hosts);
        if let Some(ref mut det) = self.proxy_settings.detected_system_proxy {
            kuku_remote::zeroize_string(det);
        }
        self.proxy_settings = NetworkProxySettingsView {
            mode: NetworkProxyMode::System,
            custom_url: String::new(),
            control_plane_only: false,
            bypass_hosts: String::new(),
            detected_system_proxy: None,
        };
        self.diag_snapshot = None;
        self.relay_rtts.clear();
        self.preferred_self_hosted_relay_id.clear();
        self.preferred_official_relay_id.clear();
        kuku_remote::zeroize_string(&mut self.direct_pin_input);
        kuku_remote::zeroize_string(&mut self.piv_pin_input);
        kuku_remote::zeroize_string(&mut self.piv_provision_pin_input);
        kuku_remote::zeroize_string(&mut self.piv_sync_passphrase);
        kuku_remote::zeroize_string(&mut self.password_input);
        kuku_remote::zeroize_string(&mut self.static_pin_input);
        kuku_remote::zeroize_string(&mut self.new_relay_token);
        kuku_remote::zeroize_string(&mut self.private_cloud_key_input);
        kuku_remote::zeroize_string(&mut self.relay_passphrase_input);
        kuku_remote::zeroize_string(&mut self.proxy_custom_url_input);
    }

    pub fn is_busy(&self, key: &str) -> bool {
        self.busy_flags.get(key).copied().unwrap_or(false)
    }

    pub fn set_busy(&mut self, key: &'static str, busy: bool) {
        self.busy_flags.insert(key, busy);
    }

    pub fn toast(&mut self, msg: impl Into<String>, is_error: bool) {
        self.pending_toasts.push(PendingToast {
            message: msg.into(),
            is_error,
        });
    }

    pub fn spawn_backend<F>(&self, task: F)
    where
        F: Future<Output = LiteMsg> + Send + 'static,
    {
        let tx = self.tx.clone();
        let ui_port = Arc::clone(&self.ui_port);
        self.rt.spawn(async move {
            let msg = task.await;
            let _ = tx.send(msg);
            ui_port.wake();
        });
    }

    pub fn sync_relay_prefs_from_ui_prefs(
        &mut self,
        ui_prefs: &kuku_remote_backend::UiPreferencesView,
    ) {
        self.preferred_self_hosted_relay_id = ui_prefs
            .preferred_self_hosted_relay_id
            .clone()
            .unwrap_or_default();
        self.preferred_official_relay_id = ui_prefs
            .preferred_official_relay_id
            .clone()
            .unwrap_or_default();
        self.prefer_official_relay_only = ui_prefs.prefer_official_relay_only;
        self.connection_route_mode = ui_prefs.connection_route_mode.clone();
        self.relay_transport_mode = ui_prefs.relay_transport_mode.clone();
        self.relay_disable_dscp = ui_prefs.relay_disable_dscp;
    }

    pub fn effective_self_hosted_relay_id(&self) -> String {
        resolve_effective_self_hosted_relay_id(
            &self.preferred_self_hosted_relay_id,
            &self.self_hosted_relays,
            self.private_cloud.enabled,
        )
    }

    pub fn active_relay_summary(&self) -> String {
        format_active_relay_summary(
            self.lang,
            &self.effective_self_hosted_relay_id(),
            &self.preferred_official_relay_id,
            &self.self_hosted_relays,
            &self.official_relays,
            self.private_cloud.enabled,
        )
    }

    pub fn select_preferred_self_hosted_relay(&mut self, id: String) {
        let trimmed = id.trim().to_owned();
        self.preferred_self_hosted_relay_id = trimmed.clone();
        let saved = ops::sync_ui_preferences_patch(
            kuku_remote_backend::UiPreferencesPatch {
                preferred_self_hosted_relay_id: Some(&trimmed),
                ..Default::default()
            },
            &self.backend,
        );
        self.sync_relay_prefs_from_ui_prefs(&saved);
    }

    pub fn select_preferred_official_relay(&mut self, node_id: String) {
        let trimmed = node_id.trim().to_owned();
        let eff_sh = self.effective_self_hosted_relay_id();
        let overriding_sh =
            !eff_sh.is_empty() && eff_sh != kuku_remote::OFFICIAL_RELAY_OVERRIDE_ID;
        let next_sh_override = if overriding_sh && !trimmed.is_empty() {
            Some(kuku_remote::OFFICIAL_RELAY_OVERRIDE_ID)
        } else {
            None
        };
        self.preferred_official_relay_id = trimmed.clone();
        if let Some(sh) = next_sh_override {
            self.preferred_self_hosted_relay_id = sh.to_owned();
        }
        let saved = ops::sync_ui_preferences_patch(
            kuku_remote_backend::UiPreferencesPatch {
                preferred_official_relay_id: Some(&trimmed),
                preferred_self_hosted_relay_id: next_sh_override,
                ..Default::default()
            },
            &self.backend,
        );
        self.sync_relay_prefs_from_ui_prefs(&saved);
        if next_sh_override.is_some() {
            self.toast(
                self.lang.pick(
                    "已切换到官方中继并选中指定节点",
                    "Switched priority to Official Relay with selected node",
                ),
                false,
            );
        }
    }

    pub fn probe_all_relay_rtts(&mut self) {
        if self.is_busy("relay_probe") {
            return;
        }
        let mut endpoints: Vec<(String, String)> = Vec::new();
        for node in &self.official_relays {
            endpoints.push((node.node_id.clone(), node.ws_url.clone()));
        }
        for node in &self.self_hosted_relays {
            endpoints.push((node.id.clone(), node.ws_url.clone()));
        }
        if self.private_cloud.enabled && !self.private_cloud.ws_url.trim().is_empty() {
            endpoints.push(("private-cloud".to_owned(), self.private_cloud.ws_url.clone()));
        }
        if endpoints.is_empty() {
            self.toast(
                self.lang.pick(
                    "暂无可测速的中继节点，请先登录或添加节点",
                    "No relay nodes available to probe yet",
                ),
                false,
            );
            return;
        }
        self.set_busy("relay_probe", true);
        self.spawn_backend(async move {
            LiteMsg::RelayRtts(ops::probe_relay_nodes_rtt(endpoints).await)
        });
    }

    pub fn connect_mesh_node(&mut self, node: MeshNodeSummary) {
        if self.is_busy("remote_connect") {
            return;
        }
        #[cfg(feature = "readme-demo")]
        if self.demo_active
            && let Some(port) = self.demo_krp_port
        {
            self.connect_direct_addr(format!("127.0.0.1:{port}"), None);
            return;
        }
        kuku_proto::record_diag(
            kuku_proto::DiagLevel::Info,
            "lite.remote",
            &format!(
                "connect_mesh_node start target={} name={} os={} sh_pref={:?} official_pref={:?}",
                node.device_id,
                node.display_name,
                node.os_platform,
                self.preferred_self_hosted_relay_id,
                self.preferred_official_relay_id
            ),
        );
        let pin = (!self.direct_pin_input.trim().is_empty())
            .then(|| self.direct_pin_input.trim().to_owned());
        let preferred_official = (!self.preferred_official_relay_id.trim().is_empty())
            .then(|| self.preferred_official_relay_id.trim().to_owned());
        let b = Arc::clone(&self.backend);
        let ui_port = Arc::clone(&self.ui_port);
        let tx = self.tx.clone();
        self.busy_flags.insert("remote_connect", true);
        self.spawn_backend(async move {
            LiteMsg::RemoteConnected(
                crate::remote_session::connect_mesh_node(
                    node,
                    pin,
                    preferred_official,
                    b,
                    ui_port,
                    tx,
                )
                .await,
            )
        });
    }

    pub fn connect_direct_addr(&mut self, addr: String, pin_override: Option<String>) {
        if self.is_busy("remote_connect") {
            return;
        }
        #[cfg(feature = "readme-demo")]
        let addr = if self.demo_active
            && let Some(port) = self.demo_krp_port
        {
            format!("127.0.0.1:{port}")
        } else {
            addr
        };
        kuku_proto::record_diag(
            kuku_proto::DiagLevel::Info,
            "lite.remote",
            &format!("connect_direct_addr start addr={}", addr.trim()),
        );
        let pin = pin_override.or_else(|| {
            (!self.direct_pin_input.trim().is_empty())
                .then(|| self.direct_pin_input.trim().to_owned())
        });
        let b = Arc::clone(&self.backend);
        let ui_port = Arc::clone(&self.ui_port);
        let tx = self.tx.clone();
        self.busy_flags.insert("remote_connect", true);
        self.spawn_backend(async move {
            LiteMsg::RemoteConnected(
                crate::remote_session::connect_direct(addr, pin, b, ui_port, tx).await,
            )
        });
    }

    pub fn apply_host_status(&mut self, st: AgentHostStatusView) {
        if self.device_name_input.trim().is_empty() {
            self.device_name_input = st.host_name.clone();
        }
        self.dynamic_token_toggle = st.dynamic_token_enabled;
        self.manual_approval_toggle = st.manual_approval_enabled;
        self.same_account_verify_toggle = st.require_verify_for_same_account;
        self.lan_only_toggle = st.lan_only_mode;
        self.require_piv_hardware_controller_toggle = st.require_piv_hardware_controller;
        self.allow_terminal_toggle = st.allow_remote_terminal;
        self.allow_power_toggle = st.allow_guest_power_control;
        self.mcp_allowed_toggle = st.mcp_allowed;
        self.mcp_exec_toggle = st.mcp_allow_terminal_exec;
        self.mcp_read_toggle = st.mcp_allow_file_read;
        self.mcp_write_toggle = st.mcp_allow_file_write;
        self.launch_at_login_toggle = st.launch_at_login;
        self.close_to_tray_toggle = st.close_to_tray;
        self.silent_autostart_toggle = st.silent_autostart;
        self.remember_hosting_toggle = st.remember_hosting_state;
        self.wol_selected_macs = st.wol_selected_macs.clone();
        self.wol_bios_confirmed = st.wol_bios_confirmed;
        self.wol_enabled_toggle = st.wol_enabled;
        self.host_status = st;
        self.trusted_controllers = ops::list_trusted_controllers(&self.backend);
    }

    pub fn refresh_all_async(&mut self) {
        #[cfg(feature = "readme-demo")]
        if self.demo_active {
            return;
        }
        self.host_status = ops::get_agent_host_status_inner(&self.backend);
        self.apply_host_status(self.host_status.clone());
        self.account = ops::get_account_session(&self.backend);
        self.self_hosted_relays = ops::list_self_hosted_relays(&self.backend);
        self.private_cloud = ops::get_private_cloud_config(&self.backend);
        self.diag_snapshot = Some(ops::get_diagnostic_log_snapshot(
            Some(120),
            Some(self.diag_warn_only),
        ));

        let st = Arc::clone(&self.backend);
        self.spawn_backend(async move {
            LiteMsg::DesktopPermissions(ops::get_desktop_permissions().await)
        });
        let st2 = Arc::clone(&self.backend);
        self.spawn_backend(async move { LiteMsg::MeshNodes(ops::list_cloud_mesh_nodes(&st2).await) });
        let st3 = Arc::clone(&self.backend);
        self.spawn_backend(async move {
            LiteMsg::OfficialRelays(ops::list_official_relay_nodes(&st3).await)
        });
        if cfg!(target_os = "macos") {
            self.spawn_backend(async move {
                LiteMsg::MacosPrelogin(ops::get_macos_prelogin_status().await)
            });
        }
        if cfg!(target_os = "windows") {
            self.spawn_backend(async move {
                LiteMsg::WindowsPrelogin(ops::get_windows_prelogin_status().await)
            });
        }
        self.spawn_backend(async move {
            LiteMsg::LanPeers(
                kuku_remote::scan_lan_peers(kuku_proto::DEFAULT_DISCOVERY_UDP_PORT, 900).await,
            )
        });
        let st4 = Arc::clone(&self.backend);
        self.spawn_backend(async move {
            LiteMsg::WolReadiness(ops::inspect_local_wol_readiness(None, &st4).await)
        });
        let _ = st;
    }

    pub fn refresh_devices(&self) {
        #[cfg(feature = "readme-demo")]
        if self.demo_active {
            return;
        }
        let st = Arc::clone(&self.backend);
        self.spawn_backend(async move { LiteMsg::MeshNodes(ops::list_cloud_mesh_nodes(&st).await) });
        if self.private_cloud.enabled {
            let st2 = Arc::clone(&self.backend);
            self.spawn_backend(async move {
                LiteMsg::PrivateCloudPeers(ops::list_private_cloud_peers(&st2).await)
            });
        }
        self.scan_lan();
    }

    pub fn scan_lan(&self) {
        #[cfg(feature = "readme-demo")]
        if self.demo_active {
            return;
        }
        self.spawn_backend(async move {
            LiteMsg::LanPeers(
                kuku_remote::scan_lan_peers(kuku_proto::DEFAULT_DISCOVERY_UDP_PORT, 900).await,
            )
        });
    }
}

pub fn resolve_effective_self_hosted_relay_id(
    preferred_sh_id: &str,
    self_hosted_relays: &[SelfHostedRelayNode],
    private_cloud_enabled: bool,
) -> String {
    let trimmed = preferred_sh_id.trim();
    if trimmed == kuku_remote::OFFICIAL_RELAY_OVERRIDE_ID {
        return kuku_remote::OFFICIAL_RELAY_OVERRIDE_ID.to_owned();
    }
    if trimmed == "private-cloud" && private_cloud_enabled {
        return "private-cloud".to_owned();
    }
    if !trimmed.is_empty() && self_hosted_relays.iter().any(|n| n.id == trimmed) {
        return trimmed.to_owned();
    }
    if let Some(with_token) = self_hosted_relays.iter().find(|n| {
        n.access_token
            .as_deref()
            .is_some_and(|t| !t.trim().is_empty())
    }) {
        return with_token.id.clone();
    }
    if let Some(first) = self_hosted_relays.first() {
        return first.id.clone();
    }
    if private_cloud_enabled {
        return "private-cloud".to_owned();
    }
    String::new()
}

pub fn format_active_relay_summary(
    lang: Lang,
    effective_sh_id: &str,
    preferred_official_id: &str,
    self_hosted_relays: &[SelfHostedRelayNode],
    official_relays: &[OfficialRelayNodeCert],
    private_cloud_enabled: bool,
) -> String {
    if !effective_sh_id.is_empty() && effective_sh_id != kuku_remote::OFFICIAL_RELAY_OVERRIDE_ID {
        if effective_sh_id == "private-cloud" && private_cloud_enabled {
            return lang.pick("私有云节点", "Private Cloud").to_owned();
        }
        if let Some(sh) = self_hosted_relays.iter().find(|n| n.id == effective_sh_id) {
            return format!("{}: {}", lang.pick("自建中继", "Self-Hosted"), sh.name);
        }
    }
    let trimmed_off = preferred_official_id.trim();
    if !trimmed_off.is_empty() {
        if let Some(node) = official_relays.iter().find(|n| n.node_id == trimmed_off) {
            return format!(
                "{}: {} ({})",
                lang.pick("官方中继", "Official"),
                node.display_name,
                node.region
            );
        }
        return format!("{}: {}", lang.pick("官方中继", "Official"), trimmed_off);
    }
    lang.pick("官方中继 · 自动选优", "Official · Auto Best")
        .to_owned()
}

pub fn short_id(id: &str) -> String {
    let chars: Vec<char> = id.chars().collect();
    if chars.len() <= 14 {
        id.to_owned()
    } else {
        let head: String = chars[..8].iter().collect();
        let tail: String = chars[chars.len() - 4..].iter().collect();
        format!("{head}…{tail}")
    }
}

#[cfg(test)]
mod tests {
    use super::{format_active_relay_summary, resolve_effective_self_hosted_relay_id, Lang};
    use kuku_proto::{OfficialRelayNodeCert, SelfHostedRelayNode};

    fn sample_sh(id: &str, name: &str, token: Option<&str>) -> SelfHostedRelayNode {
        SelfHostedRelayNode {
            id: id.to_owned(),
            name: name.to_owned(),
            ws_url: format!("wss://{id}.example.com:8443"),
            access_token: token.map(str::to_owned),
            server_pubkey_hex: None,
            connection_mode: Some("auto".to_owned()),
            link_mode: Some("auto".to_owned()),
            updated_at_ms: 0,
        }
    }

    fn sample_off(id: &str, name: &str, region: &str) -> OfficialRelayNodeCert {
        OfficialRelayNodeCert {
            node_id: id.to_owned(),
            display_name: name.to_owned(),
            region: region.to_owned(),
            ws_url: format!("wss://{id}.kukuvm.com"),
            node_pubkey_hex: String::new(),
            issued_at_ms: 0,
            expires_at_ms: 0,
            signature_hex: String::new(),
        }
    }

    #[test]
    fn effective_self_hosted_relay_id_respects_priority_and_official_override() {
        let relays = vec![
            sample_sh("sh-1", "Node One", None),
            sample_sh("sh-2", "Node Two", Some("tok-2")),
        ];
        assert_eq!(
            resolve_effective_self_hosted_relay_id("", &relays, false),
            "sh-2"
        );
        assert_eq!(
            resolve_effective_self_hosted_relay_id("sh-1", &relays, false),
            "sh-1"
        );
        assert_eq!(
            resolve_effective_self_hosted_relay_id("__official__", &relays, true),
            "__official__"
        );
        assert_eq!(
            resolve_effective_self_hosted_relay_id("private-cloud", &relays, true),
            "private-cloud"
        );
        assert_eq!(
            resolve_effective_self_hosted_relay_id("missing", &[], false),
            ""
        );
    }

    #[test]
    fn active_relay_summary_formats_official_self_hosted_and_private_cloud() {
        let relays = vec![sample_sh("sh-1", "OfficeRelay", Some("tok"))];
        let official = vec![sample_off("hk-1", "Hong Kong 01", "HK")];

        assert_eq!(
            format_active_relay_summary(Lang::Zh, "", "", &relays, &official, false),
            "官方中继 · 自动选优"
        );
        assert_eq!(
            format_active_relay_summary(Lang::En, "__official__", "hk-1", &relays, &official, true),
            "Official: Hong Kong 01 (HK)"
        );
        assert_eq!(
            format_active_relay_summary(Lang::Zh, "sh-1", "hk-1", &relays, &official, false),
            "自建中继: OfficeRelay"
        );
        assert_eq!(
            format_active_relay_summary(Lang::En, "private-cloud", "", &relays, &official, true),
            "Private Cloud"
        );
    }
}
