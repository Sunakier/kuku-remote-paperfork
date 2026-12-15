//! Entry point and main shell for `kuku-remote-lite` (`cpui` CPU-rendered desktop host).
//!
//! Runs natively on Windows 7 SP1+, Linux (zero WebKitGTK), and macOS while sharing one compiled
//! `kuku-remote-backend` crate and disk configuration directory with the Full Tauri edition.

#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(feature = "readme-demo")]
mod demo;
mod remote_session;
mod state;
mod ui_account;
mod ui_host;
mod ui_piv;
mod ui_relay;
mod ui_remote;
mod ui_service;
mod video_decoder;

use std::sync::Arc;

use cpui::{
    App, AppControl, Appearance, BaseColor, Bitmap, Color, FontSet, Frame, IconName, Options,
    Rect, Theme, Ui, Window,
};
use cpui_desktop::{Acquired, SingleInstance, Tray, TrayEvent, TrayItem, TrayMenu};
use kuku_remote_backend::ops;
use kuku_remote_backend::ui_port::UiPort as _;
use kuku_remote_backend::RemoteAppState;
use tokio::runtime::Runtime;
use tokio::sync::mpsc::{self, UnboundedReceiver};

use remote_session::REMOTE_SCREEN_TAG;
use state::{short_id, Lang, LiteAppState, LiteMsg, LiteUiPort, Tab};

const DEFAULT_WIDTH: u32 = 1080;
const DEFAULT_HEIGHT: u32 = 720;
const MIN_WIDTH: u32 = 860;
const MIN_HEIGHT: u32 = 560;
const SIDEBAR_WIDTH: f32 = 224.0;

struct KuKuLiteApp {
    state: LiteAppState,
    rx: UnboundedReceiver<LiteMsg>,
    instance: SingleInstance,
    tray: Option<Tray>,
    tray_retry_attempts: u8,
    last_tray_attempt_ms: u64,
    last_tray_listening: Option<bool>,
    pending_hide_main: bool,
    pending_reveal_main: bool,
    pending_reopen_main: bool,
    pure_wayland_shell: bool,
    pending_quit: bool,
    allow_quit: bool,
    initial_refresh_started: bool,
    applied_dark_mode: Option<bool>,
    last_tab: Tab,
    last_main_scroll_offset: f32,
    last_tick_refresh_ms: u64,
    last_perm_poll_ms: u64,
    pending_copy_text: Option<String>,
    scaled_video_cache: video_decoder::ScaledVideoCache,
}

enum WindowAction {
    RevealMain,
    Quit,
}

impl KuKuLiteApp {
    fn new(
        state: LiteAppState,
        rx: UnboundedReceiver<LiteMsg>,
        instance: SingleInstance,
    ) -> Self {
        let initial_tab = state.tab;
        let now_ms = kuku_remote::now_epoch_ms();
        Self {
            state,
            rx,
            instance,
            tray: None,
            tray_retry_attempts: 0,
            last_tray_attempt_ms: 0,
            last_tray_listening: None,
            pending_hide_main: false,
            pending_reveal_main: false,
            pending_reopen_main: false,
            pure_wayland_shell: is_pure_wayland_shell(),
            pending_quit: false,
            allow_quit: false,
            initial_refresh_started: false,
            applied_dark_mode: None,
            last_tab: initial_tab,
            last_main_scroll_offset: 0.0,
            last_tick_refresh_ms: now_ms,
            last_perm_poll_ms: now_ms,
            pending_copy_text: None,
            scaled_video_cache: video_decoder::ScaledVideoCache::default(),
        }
    }

    fn apply_ui_prefs_after_sync(&mut self) {
        let ui_prefs = ops::get_ui_preferences(&self.state.backend);
        self.state.dark_mode = ui_prefs.theme.as_deref() != Some("light");
        let next_lang = match ui_prefs.language.as_deref() {
            Some("en") | Some("en-US") => Lang::En,
            _ => Lang::Zh,
        };
        if self.state.lang != next_lang {
            self.state.lang = next_lang;
            self.last_tray_listening = None;
        }
        self.state.direct_encryption_mode = ui_prefs.direct_encryption_mode.clone();
        self.state.allow_wan_p2p_unencrypted_toggle = ui_prefs.allow_wan_p2p_unencrypted;
        self.state.host_min_direct_encryption_mode = ui_prefs.host_min_direct_encryption_mode.clone();
        self.state.sync_relay_prefs_from_ui_prefs(&ui_prefs);
    }

    fn refresh_ram_views_from_backend(&mut self) {
        self.state.bookmarks = self
            .state
            .backend
            .bookmarks
            .read()
            .map(|b| b.clone())
            .unwrap_or_default();
        self.state.self_hosted_relays = ops::list_self_hosted_relays(&self.state.backend);
        self.state.private_cloud = ops::get_private_cloud_config(&self.state.backend);
        self.state.proxy_settings = ops::get_network_proxy_settings(&self.state.backend);
        self.apply_ui_prefs_after_sync();
    }

    fn sync_network_inputs_from_ram(&mut self) {
        self.state.proxy_mode_choice = match self.state.proxy_settings.mode {
            kuku_remote::system_proxy::NetworkProxyMode::System => 0,
            kuku_remote::system_proxy::NetworkProxyMode::Direct => 1,
            kuku_remote::system_proxy::NetworkProxyMode::Custom => 2,
        };
        self.state.proxy_custom_url_input = self.state.proxy_settings.custom_url.clone();
        self.state.proxy_control_only_toggle = self.state.proxy_settings.control_plane_only;
        self.state.proxy_bypass_input = self.state.proxy_settings.bypass_hosts.clone();
        self.state.private_cloud_url_input = self.state.private_cloud.ws_url.clone();
    }

    fn handle_piv_locked_transition(&mut self, prev_locked: bool) {
        let has_active = self.state.active_remote.is_some();
        if !prev_locked || has_active {
            if let Some(prev) = self.state.active_remote.take() {
                prev.shutdown();
            }
            self.scaled_video_cache = video_decoder::ScaledVideoCache::default();
            self.state.prev_mouse_buttons = 0;
            self.state.prev_mouse_norm = None;
            self.state.remote_fullscreen = false;
            self.state.remote_hud_hidden = false;
            self.state.remote_hud_hover_revealed = false;
            self.state.remote_hud_bottom_px = None;
            self.state.remote_needs_focus = false;
            self.state.zeroize_sensitive_ram();
        }
        self.state.account = ops::get_account_session(&self.state.backend);
    }

    fn lock_workspace_now(&mut self) {
        if let Some(prev) = self.state.active_remote.take() {
            prev.shutdown();
        }
        self.scaled_video_cache = video_decoder::ScaledVideoCache::default();
        kuku_remote_backend::piv_auth::lock_and_zeroize(
            &self.state.backend,
            self.state
                .lang
                .pick("用户手动锁定便携工作台", "Locked manually by user"),
        );
        self.state.piv_status = self.state.backend.piv.status();
        self.handle_piv_locked_transition(false);
    }

    fn cleanup_before_quit(&mut self) {
        if let Some(prev) = self.state.active_remote.take() {
            prev.shutdown();
        }
        self.scaled_video_cache = video_decoder::ScaledVideoCache::default();
        kuku_remote_backend::piv_auth::lock_and_zeroize(&self.state.backend, "process_exit");
        self.state.zeroize_sensitive_ram();
        self.allow_quit = true;
        self.state.ui_port.mark_quitting();
    }

    fn process_state_msg(&mut self, msg: LiteMsg) -> Option<WindowAction> {
        match msg {
            LiteMsg::RefreshAll => {
                #[cfg(feature = "readme-demo")]
                if self.state.demo_active {
                    return None;
                }
                let prev_locked = self.state.piv_status.locked;
                let st = ops::get_agent_host_status_inner(&self.state.backend);
                self.state.apply_host_status(st);
                self.state.account = ops::get_account_session(&self.state.backend);
                self.state.piv_status = self.state.backend.piv.status();
                if self.state.piv_status.locked {
                    self.handle_piv_locked_transition(prev_locked);
                } else {
                    self.refresh_ram_views_from_backend();
                }
            }
            LiteMsg::HostStatus(Ok(st)) => self.state.apply_host_status(st),
            LiteMsg::HostStatus(Err(err)) => {
                kuku_proto::record_diag(
                    kuku_proto::DiagLevel::Warn,
                    "lite.host",
                    &format!("host status error: {err}"),
                );
                self.state.toast(err, true);
            }
            LiteMsg::AccountUpdated(Ok(acc)) => {
                self.state.account = acc;
                self.state.piv_status = self.state.backend.piv.status();
                self.state.qr_challenge = None;
                self.state.app_sso_challenge = None;
                self.state.password_input.clear();
                self.state.refresh_all_async();
            }
            LiteMsg::AccountUpdated(Err(err)) => self.state.toast(err, true),
            LiteMsg::MeshNodes(Ok(nodes)) => self.state.mesh_nodes = nodes,
            LiteMsg::MeshNodes(Err(err)) => {
                kuku_proto::record_diag(
                    kuku_proto::DiagLevel::Warn,
                    "lite.mesh",
                    &format!("list_cloud_mesh_nodes failed: {err}"),
                );
            }
            LiteMsg::QrChallenge(Ok(qr)) => {
                if let Some(sess) = qr.session.clone() {
                    self.state.account = sess;
                    self.state.qr_challenge = None;
                    self.state.refresh_all_async();
                    self.state.toast(
                        self.state.lang.pick("扫码登录成功", "QR login succeeded"),
                        false,
                    );
                } else {
                    self.state.qr_challenge = Some(qr);
                }
            }
            LiteMsg::QrChallenge(Err(err)) => self.state.toast(err, true),
            LiteMsg::AppSsoChallenge(Ok(sso)) => {
                if let Some(sess) = sso.session.clone() {
                    self.state.account = sess;
                    self.state.app_sso_challenge = None;
                    self.state.refresh_all_async();
                    self.state.toast(
                        self.state.lang.pick("SSO 登录成功", "SSO login succeeded"),
                        false,
                    );
                } else {
                    self.state.app_sso_challenge = Some(sso);
                }
            }
            LiteMsg::AppSsoChallenge(Err(err)) => self.state.toast(err, true),
            LiteMsg::OfficialRelays(Ok(list)) => self.state.official_relays = list,
            LiteMsg::OfficialRelays(Err(_)) => {}
            LiteMsg::RelayRtts(results) => {
                self.state.set_busy("relay_probe", false);
                for (id, rtt) in results {
                    self.state.relay_rtts.insert(id, rtt);
                }
            }
            LiteMsg::PrivateCloud(Ok(cfg)) => {
                self.state.private_cloud = cfg;
                self.state.toast(
                    self.state.lang.pick("私有云配置已更新", "Private cloud updated"),
                    false,
                );
            }
            LiteMsg::PrivateCloud(Err(err)) => self.state.toast(err, true),
            LiteMsg::PrivateCloudPeers(Ok(peers)) => self.state.private_cloud_peers = peers,
            LiteMsg::PrivateCloudPeers(Err(err)) => self.state.toast(err, true),
            LiteMsg::ProxyTest(Ok(res)) => self.state.proxy_test_result = Some(res),
            LiteMsg::ProxyTest(Err(err)) => self.state.toast(err, true),
            LiteMsg::DesktopPermissions(Ok(p)) => {
                kuku_proto::record_diag(
                    kuku_proto::DiagLevel::Info,
                    "lite.perm",
                    &format!(
                        "platform={} screen={} input={} elevated={}",
                        p.platform,
                        p.screen_capture_granted,
                        p.input_control_granted,
                        p.is_elevated
                    ),
                );
                self.state.permissions = Some(p);
            }
            LiteMsg::DesktopPermissions(Err(err)) => {
                kuku_proto::record_diag(
                    kuku_proto::DiagLevel::Warn,
                    "lite.perm",
                    &format!("get_desktop_permissions failed: {err}"),
                );
                self.state.toast(err, true);
            }
            LiteMsg::MacosPrelogin(Ok(m)) => self.state.macos_prelogin = Some(m),
            LiteMsg::MacosPrelogin(Err(err)) => self.state.toast(err, true),
            LiteMsg::WindowsPrelogin(Ok(w)) => self.state.windows_prelogin = Some(w),
            LiteMsg::WindowsPrelogin(Err(err)) => self.state.toast(err, true),
            LiteMsg::UpdateCheck(Ok(chk)) => self.state.update_check = Some(chk),
            LiteMsg::UpdateCheck(Err(err)) => self.state.toast(err, true),
            LiteMsg::UpdateProgress(ev) => self.state.update_progress = Some(ev),
            LiteMsg::LanPeers(peers) => self.state.lan_peers = peers,
            LiteMsg::RemoteConnected(res) => {
                self.state.busy_flags.insert("remote_connect", false);
                match res {
                    Ok(session) => {
                        kuku_proto::record_diag(
                            kuku_proto::DiagLevel::Info,
                            "lite.remote",
                            &format!(
                                "connected host={} platform={} transport={} targets={}",
                                session.host_id,
                                session.host_platform,
                                session.transport_label(),
                                session.targets.len()
                            ),
                        );
                        if let Some(prev) = self.state.active_remote.take() {
                            prev.shutdown();
                        }
                        self.state.active_remote = Some(session);
                        self.state.remote_needs_focus = true;
                        self.state.remote_hud_hidden = false;
                        self.state.remote_hud_hover_revealed = false;
                        self.state.remote_hud_bottom_px = None;
                        self.state.tab = Tab::Remote;
                        self.state.toast(
                            self.state.lang.pick("远程控制已连接", "Remote session connected"),
                            false,
                        );
                    }
                    Err(err) => {
                        kuku_proto::record_diag(
                            kuku_proto::DiagLevel::Warn,
                            "lite.remote",
                            &format!("connect failed: {err}"),
                        );
                        self.state.toast(err, true);
                    }
                }
            }
            LiteMsg::RemoteDisconnected { host_id, reason } => {
                kuku_proto::record_diag(
                    kuku_proto::DiagLevel::Info,
                    "lite.remote",
                    &format!("disconnected host={host_id} reason={reason}"),
                );
                if self
                    .state
                    .active_remote
                    .as_ref()
                    .is_some_and(|s| s.host_id == host_id)
                    && let Some(prev) = self.state.active_remote.take()
                {
                    prev.shutdown();
                }
                self.state.prev_mouse_buttons = 0;
                self.state.prev_mouse_norm = None;
                self.state.remote_fullscreen = false;
                self.state.remote_hud_hidden = false;
                self.state.remote_hud_hover_revealed = false;
                self.state.remote_hud_bottom_px = None;
                self.state.remote_needs_focus = false;
                self.state.toast(reason, true);
            }
            LiteMsg::RemoteClipboardPulled(res) => {
                if let Some(txt) = ui_remote::sync_clipboard_msg(&mut self.state, res) {
                    self.pending_copy_text = Some(txt);
                }
            }
            LiteMsg::PivCard(card) => {
                self.state.set_busy("piv_detect", false);
                self.state.piv_card = Some(card);
            }
            LiteMsg::PivStatusUpdated(st) => {
                let prev_locked = self.state.piv_status.locked;
                self.state.piv_status = st;
                if self.state.piv_status.locked {
                    self.handle_piv_locked_transition(prev_locked);
                } else {
                    self.state.account = ops::get_account_session(&self.state.backend);
                    self.refresh_ram_views_from_backend();
                }
            }
            LiteMsg::PivUnlocked(res) => {
                self.state.set_busy("piv_unlock", false);
                self.state.piv_status = self.state.backend.piv.status();
                match res {
                    Ok(st) => {
                        self.state.piv_status = st;
                        self.state.account = ops::get_account_session(&self.state.backend);
                        self.refresh_ram_views_from_backend();
                        self.sync_network_inputs_from_ram();
                        self.state.refresh_all_async();
                        self.state.toast(
                            self.state
                                .lang
                                .pick("硬件安全密钥已解锁工作台", "Hardware PIV key unlocked"),
                            false,
                        );
                    }
                    Err(err) => self.state.toast(err, true),
                }
            }
            LiteMsg::PivSyncDone(res) => {
                self.state.set_busy("piv_sync", false);
                self.state.piv_status = self.state.backend.piv.status();
                match res {
                    Ok(out) => {
                        self.refresh_ram_views_from_backend();
                        self.sync_network_inputs_from_ram();
                        self.state.refresh_all_async();
                        self.state.toast(
                            format!(
                                "{} (rev v{}, prefs {}, {} bookmarks)",
                                self.state.lang.pick("双向加密同步完成", "Two-plane sync completed"),
                                out.revision,
                                out.prefs_fields_count,
                                out.bookmarks_count
                            ),
                            false,
                        );
                    }
                    Err(err) => self.state.toast(err, true),
                }
            }
            LiteMsg::PivProvisioned(res) => {
                self.state.set_busy("piv_provision", false);
                match res {
                    Ok(msg) => self.state.toast(msg, false),
                    Err(err) => self.state.toast(err, true),
                }
            }
            LiteMsg::IncomingApproval(pending) => {
                let has_pending = pending.is_some();
                self.state.host_status.pending_approval = pending;
                if has_pending {
                    return Some(WindowAction::RevealMain);
                }
            }
            LiteMsg::WolReadiness(Ok(rep)) => {
                if self.state.wol_selected_macs.is_empty()
                    && let Some(first_mac) = rep.recommended_macs.first()
                {
                    self.state.wol_selected_macs = vec![first_mac.clone()];
                }
                self.state.wol_readiness = Some(rep);
            }
            LiteMsg::WolReadiness(Err(err)) => self.state.toast(err, true),
            LiteMsg::WolOsSetup(Ok(res)) => {
                let msg = res.message.clone();
                let is_err = !res.applied && !res.requires_elevation;
                self.state.wol_readiness = Some(res.readiness.clone());
                self.state.wol_setup_result = Some(res);
                self.state.toast(msg, is_err);
            }
            LiteMsg::WolOsSetup(Err(err)) => self.state.toast(err, true),
            LiteMsg::WolVerify(Ok(res)) => {
                let lang = self.state.lang;
                self.state.wol_readiness = Some(res.readiness.clone());
                let st = ops::get_agent_host_status_inner(&self.state.backend);
                self.state.apply_host_status(st);
                if res.ok {
                    self.state.toast(
                        if lang == crate::state::Lang::Zh {
                            format!(
                                "WoL 可用性检测通过（派发 {} 组幻数据包 · 在线局域网转发节点 {} 台）",
                                res.packets_sent, res.online_lan_peer_count
                            )
                        } else {
                            format!(
                                "WoL availability verified ({} packet(s) sent · {} online LAN peer(s))",
                                res.packets_sent, res.online_lan_peer_count
                            )
                        },
                        false,
                    );
                } else {
                    self.state.toast(
                        res.failure_reason.clone().unwrap_or_else(|| {
                            lang.pick("WoL 可用性检测未通过", "WoL availability check failed")
                                .to_owned()
                        }),
                        true,
                    );
                }
                self.state.wol_verify_result = Some(res);
            }
            LiteMsg::WolVerify(Err(err)) => self.state.toast(err, true),
            LiteMsg::WakeDeviceResult(Ok(res)) => {
                self.state.set_busy("wake_device", false);
                let lang = self.state.lang;
                let macs = res.normalized_macs.join(", ");
                if res.local_packets_sent == 0 && res.peer_forwarded_count == 0 {
                    let err_detail = res
                        .cloud_error
                        .as_deref()
                        .map(|e| format!(": {e}"))
                        .unwrap_or_default();
                    self.state.toast(
                        if lang == crate::state::Lang::Zh {
                            format!("已尝试唤醒 {macs}，但本机直发 0 组且暂无在线局域网转发节点{err_detail}")
                        } else {
                            format!("Attempted WoL for {macs}, but 0 local packets sent and no online LAN peer available{err_detail}")
                        },
                        true,
                    );
                } else {
                    self.state.toast(
                        if lang == crate::state::Lang::Zh {
                            format!(
                                "已向 {macs} 发送唤醒包（本机 {} 组 · 同账号节点 {} 台）",
                                res.local_packets_sent, res.peer_forwarded_count
                            )
                        } else {
                            format!(
                                "Sent WoL packet to {macs} ({} local · {} peer(s))",
                                res.local_packets_sent, res.peer_forwarded_count
                            )
                        },
                        false,
                    );
                }
            }
            LiteMsg::WakeDeviceResult(Err(err)) => {
                self.state.set_busy("wake_device", false);
                self.state.toast(err, true);
            }
            LiteMsg::ShowMainWindow => return Some(WindowAction::RevealMain),
            LiteMsg::RequestExit(_code) => return Some(WindowAction::Quit),
        }
        None
    }

    fn drain_messages(&mut self, mut app: Option<&mut AppControl<'_>>) {
        while let Ok(msg) = self.rx.try_recv() {
            match self.process_state_msg(msg) {
                Some(WindowAction::RevealMain) => {
                    if let Some(ref mut a) = app {
                        self.reveal_main_window(a);
                    } else {
                        self.pending_reveal_main = true;
                    }
                }
                Some(WindowAction::Quit) => {
                    if let Some(ref mut a) = app {
                        self.shutdown_and_quit(a);
                    } else {
                        self.pending_quit = true;
                    }
                }
                None => {}
            }
        }
    }

    fn shutdown_and_quit(&mut self, app: &mut AppControl<'_>) {
        self.cleanup_before_quit();
        app.quit();
    }

    fn sync_tray(&mut self, app: &mut AppControl<'_>) {
        if self.tray.is_none() && self.tray_retry_attempts < 6 {
            let now_ms = kuku_remote::now_epoch_ms();
            if self.tray_retry_attempts == 0
                || now_ms.saturating_sub(self.last_tray_attempt_ms) >= 3_000
            {
                self.last_tray_attempt_ms = now_ms;
                match Tray::new("com.kukuvm.remote.lite", &build_tray_icon()) {
                    Ok(tray) => {
                        tray.wake_with(app.waker());
                        self.tray = Some(tray);
                        self.tray_retry_attempts = 0;
                    }
                    Err(_) => {
                        self.tray_retry_attempts = self.tray_retry_attempts.saturating_add(1);
                    }
                }
            }
        }
        let listening = self.state.host_status.listening && !self.state.host_status.shield_paused;
        let Some(ref tray) = self.tray else {
            return;
        };
        if self.last_tray_listening != Some(listening) {
            self.last_tray_listening = Some(listening);
            let tooltip = if listening {
                "KuKu Remote Lite — Hosting Ready"
            } else {
                "KuKu Remote Lite — Paused"
            };
            tray.set_tooltip(tooltip);
            let toggle_label = if listening {
                self.state.lang.pick("暂停全部被控", "Pause Hosting")
            } else {
                self.state.lang.pick("开启本机被控", "Start Hosting")
            };
            let menu = TrayMenu::new()
                .item(TrayItem::new(
                    "show",
                    self.state.lang.pick("显示主界面", "Show KuKu Remote Lite"),
                ))
                .item(TrayItem::new("toggle_host", toggle_label))
                .item(TrayItem::new(
                    "disconnect_all",
                    self.state.lang.pick("断开当前控制会话", "Disconnect Sessions"),
                ))
                .separator()
                .item(TrayItem::new(
                    "quit",
                    self.state.lang.pick("退出 KuKu Lite", "Quit"),
                ));
            tray.set_menu(&menu);
        }

        let events: Vec<TrayEvent> = tray.events().collect();
        for ev in events {
            match ev {
                TrayEvent::Clicked => self.reveal_main_window(app),
                TrayEvent::Menu(id) => match id.as_str() {
                    "show" => self.reveal_main_window(app),
                    "toggle_host" => {
                        let b = Arc::clone(&self.state.backend);
                        if listening {
                            self.state.spawn_backend(async move {
                                LiteMsg::HostStatus(
                                    ops::stop_all_agent_sessions(
                                        Some("tray_pause".to_owned()),
                                        &b,
                                    )
                                    .await,
                                )
                            });
                        } else {
                            self.state.spawn_backend(async move {
                                LiteMsg::HostStatus(ops::resume_agent_hosting(&b).await)
                            });
                        }
                    }
                    "disconnect_all" => {
                        let b = Arc::clone(&self.state.backend);
                        self.state.spawn_backend(async move {
                            LiteMsg::HostStatus(
                                ops::disconnect_active_agent_sessions(
                                    Some("tray_disconnect".to_owned()),
                                    &b,
                                )
                                .await,
                            )
                        });
                    }
                    "quit" => {
                        self.shutdown_and_quit(app);
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }

    fn render_sidebar(&mut self, ui: &mut Ui<'_>) {
        let lang = self.state.lang;
        let t = ui.theme();
        let listening = self.state.host_status.listening && !self.state.host_status.shield_paused;
        let online_cloud_ids: Vec<&str> = self
            .state
            .mesh_nodes
            .iter()
            .filter(|n| {
                let is_self = n.device_id == self.state.backend.device_id;
                let (st, _) =
                    ui_remote::classify_mesh_device(n, is_self, &self.state.lan_peers);
                st == ui_remote::DeviceStatus::OnlineReady
            })
            .map(|n| n.device_id.as_str())
            .collect();
        let extra_lan = self
            .state
            .lan_peers
            .iter()
            .filter(|p| !online_cloud_ids.contains(&p.beacon.host_id.as_str()))
            .count();
        let connectable_count = online_cloud_ids.len() + extra_lan;
        let relay_count = self.state.self_hosted_relays.len() + self.state.official_relays.len();
        let host_badge = if !self.state.host_status.active_controllers.is_empty() {
            format!("{}", self.state.host_status.active_controllers.len())
        } else if listening {
            "ON".to_owned()
        } else {
            "OFF".to_owned()
        };

        ui.column()
            .w(SIDEBAR_WIDTH)
            .h_fill()
            .bg_surface()
            .p(12)
            .gap(8)
            .children(|ui| {
                // Brand header
                ui.row().w_fill().gap(10).items_center().px(4).py(4).children(|ui| {
                    ui.row()
                        .size(34, 34)
                        .rounded(8)
                        .bg(t.accent)
                        .center()
                        .children(|ui| {
                            ui.icon(IconName::Monitor)
                                .size(18)
                                .text_color(Color::hex(0xffffff));
                        });
                    ui.column().w_fill().min_w(0).gap(1).children(|ui| {
                        ui.text("KuKu Remote").font_bold().truncate();
                        ui.text(format!("Lite · v{}", kuku_proto::app_display_version()))
                            .text_sm()
                            .muted()
                            .truncate();
                    });
                });

                if self.state.piv_status.portable_mode {
                    let mut lock_clicked = false;
                    ui.row()
                        .w_fill()
                        .px(6)
                        .py(4)
                        .gap(6)
                        .items_center()
                        .bg_muted()
                        .rounded_md()
                        .children(|ui| {
                            if self.state.piv_status.read_only_ram {
                                ui.badge(lang.pick("只读内存态", "Read-Only RAM"))
                                    .warning();
                            } else {
                                ui.badge(lang.pick("USB 便携", "USB Portable"))
                                    .primary();
                            }
                            ui.spacer();
                            if self.state.piv_status.unlocked_key_id.is_some()
                                && ui
                                    .button(lang.pick("锁屏", "Lock"))
                                    .icon(IconName::Lock)
                                    .icon_only()
                                    .tooltip(lang.pick("立即锁定便携工作台", "Lock Portable Workspace"))
                                    .danger()
                                    .small()
                                    .clicked()
                            {
                                lock_clicked = true;
                            }
                        });
                    if lock_clicked {
                        self.lock_workspace_now();
                    }
                }

                // Live local host pill card
                ui.column()
                    .w_fill()
                    .bg_muted()
                    .rounded_md()
                    .px(10)
                    .py(8)
                    .gap(4)
                    .children(|ui| {
                        ui.row().w_fill().gap(6).items_center().children(|ui| {
                            if listening {
                                ui.badge(lang.pick("被控在线", "Hosting On")).success();
                            } else {
                                ui.badge(lang.pick("被控暂停", "Host Paused")).warning();
                            }
                            ui.spacer();
                            if self.state.host_status.krp_port > 0 {
                                ui.text(format!(":{}", self.state.host_status.krp_port))
                                    .text_sm()
                                    .muted()
                                    .mono();
                            }
                        });
                        ui.text(format!(
                            "ID: {}",
                            short_id(&self.state.host_status.host_id)
                        ))
                        .text_sm()
                        .muted()
                        .mono()
                        .truncate();
                    });

                // Primary workspace navigation
                ui.sidebar_label(lang.pick("工作台", "WORKSPACE"));
                if connectable_count > 0 {
                    ui.sidebar_item(
                        &mut self.state.tab,
                        Tab::Remote,
                        lang.pick("设备与远控", "Devices"),
                    )
                    .icon(IconName::Monitor)
                    .badge(connectable_count);
                } else {
                    ui.sidebar_item(
                        &mut self.state.tab,
                        Tab::Remote,
                        lang.pick("设备与远控", "Devices"),
                    )
                    .icon(IconName::Monitor);
                }

                ui.sidebar_item(
                    &mut self.state.tab,
                    Tab::Host,
                    lang.pick("本机被控", "Local Host"),
                )
                .icon(IconName::ShieldCheck)
                .badge(host_badge);

                ui.sidebar_label(lang.pick("配置与网络", "CONFIGURATION"));
                ui.sidebar_item(
                    &mut self.state.tab,
                    Tab::Account,
                    lang.pick("账号管理", "Account"),
                )
                .icon(IconName::User);

                if relay_count > 0 {
                    ui.sidebar_item(
                        &mut self.state.tab,
                        Tab::Relay,
                        lang.pick("中继与网络", "Relays"),
                    )
                    .icon(IconName::Globe)
                    .badge(relay_count);
                } else {
                    ui.sidebar_item(
                        &mut self.state.tab,
                        Tab::Relay,
                        lang.pick("中继与网络", "Relays"),
                    )
                    .icon(IconName::Globe);
                }

                ui.sidebar_item(
                    &mut self.state.tab,
                    Tab::Service,
                    lang.pick("设置与诊断", "Settings"),
                )
                .icon(IconName::Settings);

                ui.spacer();
                ui.separator();

                // Signed-in account snippet
                let acc_label = if self.state.account.signed_in {
                    self.state
                        .account
                        .email
                        .clone()
                        .or_else(|| self.state.account.display_name.clone())
                        .unwrap_or_else(|| lang.pick("已登录账号", "Signed in").to_owned())
                } else {
                    lang.pick("未登录账号", "Not signed in").to_owned()
                };
                ui.row().w_fill().px(4).gap(6).items_center().children(|ui| {
                    ui.icon(IconName::User).size(14).text_color(t.muted_foreground);
                    ui.text(acc_label).text_sm().muted().truncate();
                });

                // Language & Theme toggles
                ui.row().w_fill().gap(6).children(|ui| {
                    if ui
                        .button(if lang == Lang::Zh { "EN" } else { "中文" })
                        .outline()
                        .small()
                        .w_fill()
                        .clicked()
                    {
                        self.state.lang = if lang == Lang::Zh { Lang::En } else { Lang::Zh };
                        self.last_tray_listening = None;
                        ops::sync_ui_preferences_patch(
                            kuku_remote_backend::UiPreferencesPatch {
                                language: Some(if self.state.lang == Lang::Zh {
                                    "zh-CN"
                                } else {
                                    "en-US"
                                }),
                                ..Default::default()
                            },
                            &self.state.backend,
                        );
                    }
                    if ui
                        .button(if self.state.dark_mode {
                            lang.pick("浅色", "Light")
                        } else {
                            lang.pick("深色", "Dark")
                        })
                        .icon(if self.state.dark_mode {
                            IconName::Sun
                        } else {
                            IconName::Moon
                        })
                        .outline()
                        .small()
                        .w_fill()
                        .clicked()
                    {
                        self.state.dark_mode = !self.state.dark_mode;
                        ops::sync_ui_preferences_patch(
                            kuku_remote_backend::UiPreferencesPatch {
                                theme: Some(if self.state.dark_mode {
                                    "dark"
                                } else {
                                    "light"
                                }),
                                ..Default::default()
                            },
                            &self.state.backend,
                        );
                    }
                });

                // Explicit Quit button (always works regardless of close-to-tray setting)
                if ui
                    .button(lang.pick("退出程序", "Quit"))
                    .icon(IconName::Power)
                    .outline()
                    .small()
                    .w_fill()
                    .clicked()
                {
                    self.cleanup_before_quit();
                    ui.quit();
                }
            });
    }

    fn render_content_header(&mut self, ui: &mut Ui<'_>) {
        let lang = self.state.lang;
        let (title, subtitle) = match self.state.tab {
            Tab::Remote => (
                lang.pick("设备与远程控制", "Devices & Remote Control"),
                lang.pick(
                    "一键连接账号设备、局域网主机或输入 IP / 中继识别码",
                    "Connect to account devices, LAN hosts, or direct IP / relay codes",
                ),
            ),
            Tab::Host => (
                lang.pick("本机被控与安全", "Local Host & Security"),
                lang.pick(
                    "查看本机识别码、6 位动态安全码及被控访问权限",
                    "Manage Host ID, dynamic verification code, and access permissions",
                ),
            ),
            Tab::Account => (
                lang.pick("账号与多端同步", "Account & Sync"),
                lang.pick(
                    "登录 KuKu 云账号以同步设备列表与官方中继节点",
                    "Sign in to sync your devices and official relay routes",
                ),
            ),
            Tab::Relay => (
                lang.pick("中继、私有云与代理", "Relays, Private Cloud & Proxy"),
                lang.pick(
                    "管理自建中继节点、私有云信令服务器及网络代理规则",
                    "Configure self-hosted relays, private cloud nodes, and network proxy",
                ),
            ),
            Tab::Service => (
                lang.pick("设置、更新与诊断", "Settings, Updates & Diagnostics"),
                lang.pick(
                    "窗口关闭行为、开机服务、系统权限、在线更新与运行日志",
                    "Close behavior, background services, OS permissions, updates, and logs",
                ),
            ),
        };

        ui.row()
            .w_fill()
            .bg_surface()
            .px(22)
            .py(14)
            .gap(12)
            .items_center()
            .children(|ui| {
                ui.column().w_fill().min_w(0).gap(2).children(|ui| {
                    ui.text(title).text_size(18).font_bold().truncate();
                    ui.text(subtitle).text_sm().muted().truncate();
                });

                let mut header_lock_clicked = false;
                if self.state.piv_status.portable_mode {
                    if self.state.piv_status.read_only_ram {
                        ui.badge(lang.pick("只读内存态", "Read-Only RAM"))
                            .warning();
                    } else {
                        ui.badge(lang.pick("USB 便携版", "USB Portable"))
                            .primary();
                    }
                    if self.state.piv_status.unlocked_key_id.is_some()
                        && ui
                            .button(lang.pick("锁屏", "Lock"))
                            .icon(IconName::Lock)
                            .danger()
                            .small()
                            .clicked()
                    {
                        header_lock_clicked = true;
                    }
                }
                if header_lock_clicked {
                    self.lock_workspace_now();
                }

                match self.state.tab {
                    Tab::Remote => {
                        if ui
                            .button(lang.pick("刷新设备", "Refresh"))
                            .icon(IconName::Refresh)
                            .outline()
                            .small()
                            .clicked()
                        {
                            self.state.refresh_devices();
                        }
                        if ui
                            .button(lang.pick("扫描局域网", "Scan LAN"))
                            .icon(IconName::Wifi)
                            .outline()
                            .small()
                            .clicked()
                        {
                            self.state.scan_lan();
                        }
                    }
                    Tab::Host => {
                        let listening = self.state.host_status.listening
                            && !self.state.host_status.shield_paused;
                        if listening {
                            if ui
                                .button(lang.pick("暂停被控", "Pause Host"))
                                .icon(IconName::Pause)
                                .danger()
                                .small()
                                .clicked()
                            {
                                let b = Arc::clone(&self.state.backend);
                                self.state.spawn_backend(async move {
                                    LiteMsg::HostStatus(
                                        ops::stop_all_agent_sessions(
                                            Some("lite_header_pause".to_owned()),
                                            &b,
                                        )
                                        .await,
                                    )
                                });
                            }
                        } else if ui
                            .button(lang.pick("开启被控", "Start Host"))
                            .icon(IconName::Play)
                            .primary()
                            .small()
                            .clicked()
                        {
                            let b = Arc::clone(&self.state.backend);
                            self.state.spawn_backend(async move {
                                LiteMsg::HostStatus(ops::resume_agent_hosting(&b).await)
                            });
                        }
                    }
                    Tab::Account | Tab::Relay | Tab::Service => {
                        if ui
                            .button(lang.pick("刷新", "Refresh"))
                            .icon(IconName::Refresh)
                            .outline()
                            .small()
                            .clicked()
                        {
                            self.state.refresh_all_async();
                        }
                    }
                }
            });
    }
}

impl App for KuKuLiteApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        // Keep shared Waker synchronized with current UI loop
        if self.state.waker.is_none() {
            let w = ui.waker();
            self.state.waker = Some(w.clone());
            self.state.ui_port.set_waker(w);
        }
        if !self.initial_refresh_started {
            self.initial_refresh_started = true;
            self.state.refresh_all_async();
        }
        self.drain_messages(None);
        if self.pending_quit {
            self.pending_quit = false;
            self.cleanup_before_quit();
            ui.quit();
            return;
        }
        if self.pending_reveal_main {
            ui.waker().wake();
        }
        self.state.ui_port.set_window_visibility(true, true);

        if self.applied_dark_mode != Some(self.state.dark_mode) {
            self.applied_dark_mode = Some(self.state.dark_mode);
            let appearance = if self.state.dark_mode {
                Appearance::Dark
            } else {
                Appearance::Light
            };
            ui.set_appearance(appearance);
        }

        // Emit any queued clipboard / toast actions on the active UI pass
        if let Some(clip) = self.pending_copy_text.take() {
            ui.copy_text(&clip);
        }
        if !self.state.pending_toasts.is_empty() {
            let toasts = std::mem::take(&mut self.state.pending_toasts);
            for t in toasts {
                if t.is_error {
                    ui.toast(&t.message).danger();
                } else {
                    ui.toast(&t.message).success();
                }
            }
        }

        if self.state.tab != self.last_tab {
            self.last_main_scroll_offset = 0.0;
        }
        if self.state.tab == Tab::Service && self.last_tab != Tab::Service {
            #[cfg(feature = "readme-demo")]
            let skip_diag = self.state.demo_active;
            #[cfg(not(feature = "readme-demo"))]
            let skip_diag = false;
            if !skip_diag {
                self.state.diag_snapshot = Some(ops::get_diagnostic_log_snapshot(
                    Some(120),
                    Some(self.state.diag_warn_only),
                ));
            }
        }
        self.last_tab = self.state.tab;

        if self.state.piv_status.locked {
            ui_piv::render_piv_lock_screen(&mut self.state, ui);
            return;
        }

        // Full-viewport viewer mode when an active remote screen session is running
        if self.state.tab == Tab::Remote && self.state.active_remote.is_some() {
            if self.state.remote_fullscreen || self.state.remote_hud_hidden {
                ui.column().fill().children(|ui| {
                    ui_remote::render_remote_tab(&mut self.state, ui);
                });
            } else {
                ui.column().fill().p(8).gap(6).children(|ui| {
                    ui_remote::render_remote_tab(&mut self.state, ui);
                });
            }
        } else {
            let border = ui.theme().border;
            ui.row().fill().children(|ui| {
                self.render_sidebar(ui);
                // 1px vertical divider between sidebar and main workspace
                ui.column().w(1).h_fill().bg(border);
                ui.column().w_fill().h_fill().min_w(0).children(|ui| {
                    self.render_content_header(ui);
                    ui.separator();
                    let (_, scroll_resp) =
                        ui.scroll().w_fill().h_fill().children_with_response(|ui| {
                            ui.column()
                                .w_fill()
                                .px(22)
                                .py(16)
                                .gap(14)
                                .children(|ui| match self.state.tab {
                                    Tab::Remote => ui_remote::render_remote_tab(&mut self.state, ui),
                                    Tab::Host => ui_host::render_host_tab(&mut self.state, ui),
                                    Tab::Account => {
                                        ui_account::render_account_tab(&mut self.state, ui)
                                    }
                                    Tab::Relay => ui_relay::render_relay_tab(&mut self.state, ui),
                                    Tab::Service => {
                                        ui_service::render_service_tab(&mut self.state, ui)
                                    }
                                });
                        });
                    let cur_offset = ui.scroll_offset(&scroll_resp);
                    let max_offset = ui
                        .scroll_metrics(&scroll_resp)
                        .map_or(0.0, |m| m.max_offset());
                    let boosted = compute_main_scroll_boost(
                        cur_offset,
                        self.last_main_scroll_offset,
                        ui.input(),
                        max_offset,
                    );
                    if let Some(clamped) = boosted {
                        ui.set_scroll_offset(&scroll_resp, clamped);
                        self.last_main_scroll_offset = clamped;
                    } else {
                        self.last_main_scroll_offset = cur_offset;
                    }
                });
            });
        }

        // Periodic light poll for live approval / session state when QR or active hosting runs
        if self.state.qr_challenge.is_some()
            || !self.state.host_status.active_controllers.is_empty()
            || self.state.host_status.pending_approval.is_some()
        {
            ui.request_repaint_after(std::time::Duration::from_millis(900));
        }
    }

    fn paint(&mut self, tag: u32, frame: &mut Frame<'_>, rect: Rect) {
        if tag != REMOTE_SCREEN_TAG {
            return;
        }
        frame.rect(rect, Color::hex(0x0b0f17));
        let Some(ref session) = self.state.active_remote else {
            return;
        };
        if let Some(f) = session.video_buf.latest() {
            let dst = remote_session::compute_video_dst_rect(
                rect,
                f.width,
                f.height,
                session.scale_mode,
            );
            let scale = frame.scale().max(0.5);
            let dst_w_px = (dst.w * scale).round().max(1.0) as u32;
            let dst_h_px = (dst.h * scale).round().max(1.0) as u32;
            let rev = session.video_buf.revision();
            let pixels = self
                .scaled_video_cache
                .get_or_scale(rev, &f, dst_w_px, dst_h_px);
            frame.pixels_scaled(dst, dst_w_px, dst_h_px, pixels, rect);
        }
    }

    fn close_requested(&mut self, _window: Window) -> bool {
        if !self.allow_quit && self.state.lite_hide_to_tray && self.tray.is_some() {
            self.pending_hide_main = true;
            if let Some(ref w) = self.state.waker {
                w.wake();
            }
            return false;
        }
        if let Some(prev) = self.state.active_remote.take() {
            prev.shutdown();
        }
        self.cleanup_before_quit();
        true
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        if self.state.waker.is_none() {
            let w = app.waker();
            self.state.waker = Some(w.clone());
            self.state.ui_port.set_waker(w);
        }
        if !self.initial_refresh_started {
            self.initial_refresh_started = true;
            self.state.refresh_all_async();
        }
        self.instance.wake_with(app.waker());
        if app.reopened() || self.instance.activations().count() > 0 || self.pending_reveal_main {
            self.pending_reveal_main = false;
            self.reveal_main_window(app);
        }
        if self.pending_hide_main {
            self.pending_hide_main = false;
            if self.pure_wayland_shell {
                self.state.ui_port.set_window_visibility(false, false);
                app.close_window(Window::MAIN);
            } else {
                self.state.ui_port.set_window_visibility(true, false);
                app.hide_window(Window::MAIN);
            }
        }
        self.drain_messages(Some(app));
        if self.pending_quit {
            self.pending_quit = false;
            self.shutdown_and_quit(app);
            return;
        }
        self.sync_tray(app);

        if self.pending_reopen_main && !app.windows().contains(&Window::MAIN) {
            self.pending_reopen_main = false;
            self.state.ui_port.set_window_visibility(true, true);
            app.open_window(
                Window::MAIN,
                main_window_options(self.state.dark_mode, self.state.lang),
            );
        }

        if self.allow_quit
            || (!self.state.lite_hide_to_tray
                && !self.pending_reopen_main
                && app.windows().is_empty())
        {
            if !self.allow_quit {
                self.cleanup_before_quit();
            }
            app.quit();
            return;
        }

        #[cfg(feature = "readme-demo")]
        let skip_poll = self.state.demo_active;
        #[cfg(not(feature = "readme-demo"))]
        let skip_poll = false;
        let now = kuku_remote::now_epoch_ms();
        if !skip_poll && now.saturating_sub(self.last_tick_refresh_ms) >= 3_500 {
            self.last_tick_refresh_ms = now;
            let auth_expired = self
                .state
                .backend
                .cloud_handle
                .lock()
                .ok()
                .and_then(|g| g.as_ref().map(|h| h.is_auth_expired()))
                .unwrap_or(false);
            if auth_expired {
                let signed_out =
                    ops::force_sign_out_state(&self.state.backend, "cloud_remote_signout");
                self.state.account = signed_out;
                self.state.mesh_nodes.clear();
                if let Some(prev) = self.state.active_remote.take() {
                    prev.shutdown();
                }
                self.state.toast(
                    self.state.lang.pick(
                        "当前设备已被移出账号，登录状态已失效",
                        "This device was signed out remotely",
                    ),
                    true,
                );
            }
            let st = ops::get_agent_host_status_inner(&self.state.backend);
            self.state.apply_host_status(st);
            if self.state.tab == Tab::Service {
                self.state.diag_snapshot = Some(ops::get_diagnostic_log_snapshot(
                    Some(120),
                    Some(self.state.diag_warn_only),
                ));
            }
        }
        if !skip_poll
            && now.saturating_sub(self.last_perm_poll_ms) >= 5_000
            && matches!(self.state.tab, Tab::Host | Tab::Service)
        {
            let needs_perm_poll = self.state.permissions.as_ref().is_none_or(|p| {
                !p.screen_capture_granted
                    || !p.input_control_granted
                    || (cfg!(target_os = "windows") && !p.is_elevated)
            });
            if needs_perm_poll {
                self.last_perm_poll_ms = now;
                self.state.spawn_backend(async move {
                    LiteMsg::DesktopPermissions(ops::get_desktop_permissions().await)
                });
            }
        }
    }
}

impl KuKuLiteApp {
    fn reveal_main_window(&mut self, app: &mut AppControl<'_>) {
        self.state.ui_port.set_window_visibility(true, true);
        if app.windows().contains(&Window::MAIN) {
            if self.pure_wayland_shell {
                self.pending_reopen_main = true;
                app.close_window(Window::MAIN);
            } else {
                app.focus_window(Window::MAIN);
            }
        } else {
            self.pending_reopen_main = false;
            app.open_window(
                Window::MAIN,
                main_window_options(self.state.dark_mode, self.state.lang),
            );
        }
    }
}

fn compute_main_scroll_boost(
    cur_offset: f32,
    last_offset: f32,
    input: &cpui::Input,
    max_offset: f32,
) -> Option<f32> {
    if input.touch_scroll
        || input.command
        || input.pinch.is_some()
        || input.scroll.abs() <= 0.01
        || (cur_offset - last_offset) * input.scroll <= 0.0
    {
        return None;
    }
    let target = if input.scroll_notches {
        last_offset + input.scroll * 1.9
    } else {
        let boost = if cfg!(target_os = "linux") { 2.0 } else { 1.0 };
        cur_offset + input.scroll * boost
    };
    Some(target.clamp(0.0, max_offset.max(0.0)))
}

#[cfg(any(target_os = "linux", test))]
fn parse_x11_display_number(display: &str) -> Option<u32> {
    let trimmed = display.trim();
    let after_colon = trimmed
        .strip_prefix(':')
        .or_else(|| trimmed.strip_prefix("unix:"))?;
    let (disp_part, screen_part) = match after_colon.split_once('.') {
        Some((d, s)) => (d, Some(s)),
        None => (after_colon, None),
    };
    if disp_part.is_empty() || !disp_part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if let Some(screen) = screen_part
        && (screen.is_empty() || !screen.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    disp_part.parse::<u32>().ok()
}

#[cfg(any(target_os = "linux", test))]
fn infer_xmodifiers_value(
    current_xmodifiers: Option<&str>,
    qt_im_module: Option<&str>,
    gtk_im_module: Option<&str>,
    has_fcitx_binary: bool,
) -> Option<&'static str> {
    let needs_override = match current_xmodifiers.map(str::trim) {
        None | Some("") => true,
        Some(v) => v.eq_ignore_ascii_case("@im=none") || v.eq_ignore_ascii_case("@im=local"),
    };
    if !needs_override {
        return None;
    }

    for candidate in [qt_im_module, gtk_im_module].into_iter().flatten() {
        let low = candidate.trim().to_ascii_lowercase();
        if low.is_empty() {
            continue;
        }
        if low.starts_with("fcitx") || low.starts_with("sogou") {
            return Some("@im=fcitx");
        }
        if low.starts_with("ibus") {
            return Some("@im=ibus");
        }
    }

    if has_fcitx_binary {
        Some("@im=fcitx")
    } else {
        None
    }
}

#[cfg(target_os = "linux")]
fn non_empty_env(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

#[cfg(target_os = "linux")]
fn probe_x11_socket(display_num: u32) -> bool {
    use std::os::linux::net::SocketAddrExt;
    use std::os::unix::net::{SocketAddr, UnixStream};

    let fs_path = format!("/tmp/.X11-unix/X{display_num}");
    if UnixStream::connect(&fs_path).is_ok() {
        return true;
    }
    if let Ok(abstract_addr) = SocketAddr::from_abstract_name(fs_path.as_bytes())
        && UnixStream::connect_addr(&abstract_addr).is_ok()
    {
        return true;
    }
    false
}

#[cfg(target_os = "linux")]
fn configure_linux_desktop_env() {
    let force_wayland = non_empty_env("KUKU_LITE_BACKEND")
        .is_some_and(|v| v.eq_ignore_ascii_case("wayland"));

    let orig_wayland_display = non_empty_env("WAYLAND_DISPLAY");
    let orig_wayland_socket = non_empty_env("WAYLAND_SOCKET");

    if !force_wayland
        && (orig_wayland_display.is_some() || orig_wayland_socket.is_some())
        && let Some(display) = non_empty_env("DISPLAY")
        && let Some(disp_num) = parse_x11_display_number(&display)
        && probe_x11_socket(disp_num)
    {
        // SAFETY: Called once in single-threaded `main()` before Tokio/cpui spawn any threads.
        unsafe {
            if let Some(val) = orig_wayland_display {
                std::env::set_var("KUKU_ORIG_WAYLAND_DISPLAY", val);
            }
            if let Some(val) = orig_wayland_socket {
                std::env::set_var("KUKU_ORIG_WAYLAND_SOCKET", val);
            }
            std::env::remove_var("WAYLAND_DISPLAY");
            std::env::remove_var("WAYLAND_SOCKET");
        }
    }

    if non_empty_env("WAYLAND_DISPLAY").is_none() && non_empty_env("WAYLAND_SOCKET").is_none() {
        let cur_xmod = non_empty_env("XMODIFIERS");
        let qt_im = non_empty_env("QT_IM_MODULE");
        let gtk_im = non_empty_env("GTK_IM_MODULE");
        let has_fcitx = std::path::Path::new("/usr/bin/fcitx5").exists()
            || std::path::Path::new("/usr/bin/fcitx").exists();
        if let Some(xmod) = infer_xmodifiers_value(
            cur_xmod.as_deref(),
            qt_im.as_deref(),
            gtk_im.as_deref(),
            has_fcitx,
        ) {
            // SAFETY: Called once in single-threaded `main()` before Tokio/cpui spawn any threads.
            unsafe {
                std::env::set_var("XMODIFIERS", xmod);
            }
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn configure_linux_desktop_env() {}

#[cfg(target_os = "linux")]
fn is_pure_wayland_shell() -> bool {
    non_empty_env("WAYLAND_DISPLAY").is_some() || non_empty_env("WAYLAND_SOCKET").is_some()
}

#[cfg(not(target_os = "linux"))]
fn is_pure_wayland_shell() -> bool {
    false
}

fn build_kuku_theme(dark: bool) -> Theme {
    let white = Color::hex(0xffffff);
    if dark {
        let base = Theme::dark()
            .with_base_color(BaseColor::Slate)
            .with_accent(Color::hex(0x2563eb))
            .with_radius(8.0);
        Theme {
            background: Color::hex(0x0b0f17),
            surface: Color::hex(0x131b29),
            muted: Color::hex(0x1a2538),
            border: Color::hex(0x253349),
            border_strong: Color::hex(0x364966),
            accent: Color::hex(0x2563eb),
            accent_hover: Color::hex(0x3b82f6),
            accent_active: Color::hex(0x1d4ed8),
            accent_foreground: white,
            danger: Color::hex(0xdc2626),
            danger_hover: Color::hex(0xef4444),
            danger_foreground: white,
            ..base
        }
    } else {
        let base = Theme::light()
            .with_base_color(BaseColor::Slate)
            .with_accent(Color::hex(0x2563eb))
            .with_radius(8.0);
        Theme {
            background: Color::hex(0xf3f6fb),
            surface: white,
            muted: Color::hex(0xe8eef6),
            border: Color::hex(0xdbe4f0),
            border_strong: Color::hex(0xbfd0e4),
            accent_foreground: white,
            danger_foreground: white,
            ..base
        }
    }
}

fn build_kuku_fonts(lang: Lang) -> FontSet {
    let mut fonts = FontSet::default();
    fonts.cjk_language = Some(match lang {
        Lang::Zh => "zh-CN".to_owned(),
        Lang::En => "en-US".to_owned(),
    });
    fonts
}

fn build_window_icon() -> Bitmap {
    let w = 64usize;
    let h = 64usize;
    let rx = 14.0f32;
    let mut rgba = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            let cx = (rx - x as f32 - 0.5)
                .max(0.0)
                .max(x as f32 + 0.5 - (w as f32 - rx));
            let cy = (rx - y as f32 - 0.5)
                .max(0.0)
                .max(y as f32 + 0.5 - (h as f32 - rx));
            if cx * cx + cy * cy > rx * rx {
                continue;
            }
            let in_stem = (19..27).contains(&x) && (15..49).contains(&y);
            let in_top = (15..32).contains(&y)
                && (27 + (32 - y)).saturating_sub(7) <= x
                && x < 27 + (32 - y) + 4
                && x >= 27;
            let in_bot = (32..49).contains(&y)
                && (27 + (y - 32)).saturating_sub(7) <= x
                && x < 27 + (y - 32) + 4
                && x >= 27;
            if in_stem || in_top || in_bot {
                rgba[idx] = 255;
                rgba[idx + 1] = 255;
                rgba[idx + 2] = 255;
                rgba[idx + 3] = 255;
            } else {
                rgba[idx] = 37;
                rgba[idx + 1] = 99;
                rgba[idx + 2] = 235;
                rgba[idx + 3] = 255;
            }
        }
    }
    Bitmap::from_rgba(w as u32, h as u32, rgba).unwrap_or_else(build_tray_icon)
}

fn main_window_options(dark_mode: bool, lang: Lang) -> Options {
    Options::new("KuKu Remote Lite")
        .app_id("kuku-remote-lite")
        .icon(build_window_icon())
        .fonts(build_kuku_fonts(lang))
        .size(DEFAULT_WIDTH, DEFAULT_HEIGHT)
        .min_size(MIN_WIDTH, MIN_HEIGHT)
        .centered()
        .themes(build_kuku_theme(false), build_kuku_theme(true))
        .appearance(if dark_mode {
            Appearance::Dark
        } else {
            Appearance::Light
        })
}

fn build_tray_icon() -> Bitmap {
    let w = 24usize;
    let h = 24usize;
    let mut rgba = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            let in_pad = (2..22).contains(&x) && (2..22).contains(&y);
            if !in_pad {
                continue;
            }
            // Blue badge with a simple white stylized K
            let is_k = (x == 7 || x == 8) && (6..=18).contains(&y)
                || ((y <= 12) && ((12 - y) + 9 == x || (12 - y) + 10 == x))
                || ((y >= 12) && ((y - 12) + 9 == x || (y - 12) + 10 == x));
            if is_k {
                rgba[idx] = 255;
                rgba[idx + 1] = 255;
                rgba[idx + 2] = 255;
                rgba[idx + 3] = 255;
            } else {
                rgba[idx] = 37;
                rgba[idx + 1] = 99;
                rgba[idx + 2] = 235;
                rgba[idx + 3] = 255;
            }
        }
    }
    Bitmap::from_rgba(w as u32, h as u32, rgba)
        .unwrap_or_else(|| Bitmap::from_rgba(1, 1, vec![37, 99, 235, 255]).expect("1x1 bitmap"))
}

fn acquire_single_instance_with_relaunch_retry(is_relaunch: bool) -> Option<SingleInstance> {
    if is_relaunch {
        // Give the exiting previous instance (e.g. `request_desktop_permission("admin")` 80ms wait)
        // time to exit and drop its single-instance pipe/socket before we probe.
        std::thread::sleep(std::time::Duration::from_millis(180));
        for attempt in 0..25 {
            match SingleInstance::acquire("com.kukuvm.remote.lite") {
                Ok(Acquired::Held(inst)) => return Some(inst),
                Ok(Acquired::Forwarded) | Err(_) => {
                    if attempt + 1 < 25 {
                        std::thread::sleep(std::time::Duration::from_millis(80));
                    }
                }
            }
        }
    }
    match SingleInstance::acquire("com.kukuvm.remote.lite") {
        Ok(Acquired::Held(inst)) => Some(inst),
        Ok(Acquired::Forwarded) => None,
        Err(err) => {
            eprintln!("WARN: SingleInstance acquire failed: {err}");
            None
        }
    }
}

fn parse_portable_cli_args() -> (bool, Option<std::path::PathBuf>) {
    let mut portable = false;
    let mut data_dir = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--portable" {
            portable = true;
        } else if arg == "--data-dir" {
            if let Some(val) = args.next()
                && !val.is_empty()
            {
                data_dir = Some(std::path::PathBuf::from(val));
            }
        } else if let Some(s) = arg.to_str()
            && let Some(val) = s.strip_prefix("--data-dir=")
            && !val.is_empty()
        {
            data_dir = Some(std::path::PathBuf::from(val));
        }
    }
    (portable, data_dir)
}

fn main() -> Result<(), cpui::Error> {
    kuku_proto::register_native_build_version(env!("KUKU_NATIVE_BUILD_VERSION"));
    kuku_remote_backend::ops::mark_lite_edition();
    if let Some(code) = kuku_remote_backend::run_early_headless_cli_if_needed() {
        std::process::exit(code);
    }
    configure_linux_desktop_env();
    #[cfg(feature = "readme-demo")]
    if demo::should_run_headless() {
        if let Err(err) = demo::run_headless_demo() {
            eprintln!("ERROR: {err}");
            std::process::exit(1);
        }
        return Ok(());
    }

    let is_relaunch = std::env::args()
        .any(|a| a == "--relaunch-elevated" || a == "--ota-relaunch" || a == "--handoff");
    let Some(instance) = acquire_single_instance_with_relaunch_retry(is_relaunch) else {
        return Ok(());
    };

    let (cli_portable, cli_data_dir) = parse_portable_cli_args();
    let portable_resolved = kuku_remote::portable::init_portable_runtime(
        cli_data_dir.as_deref(),
        cli_portable,
        cfg!(feature = "portable-default"),
    );
    if portable_resolved.mode.is_read_only_abort()
        || kuku_remote::portable::portable_fatal_abort_error().is_some()
    {
        let err = kuku_remote::portable::portable_fatal_abort_error()
            .or(portable_resolved.fatal_error)
            .unwrap_or_else(|| {
                "Portable mode aborted: data directory is read-only".to_owned()
            });
        eprintln!("FATAL: {err}");
        if !std::env::args().any(|a| a == "--hidden" || a == "--background") {
            struct PortableFatalApp {
                err: String,
            }
            impl App for PortableFatalApp {
                fn ui(&mut self, ui: &mut Ui<'_>) {
                    let theme = ui.theme();
                    ui.column()
                        .fill()
                        .p(24)
                        .items_center()
                        .justify_center()
                        .children(|ui| {
                            ui.card().w(480).p(20).children(|ui| {
                                ui.column().w_fill().gap(12).children(|ui| {
                                    ui.row().w_fill().gap(8).items_center().children(|ui| {
                                        ui.icon(IconName::Warning)
                                            .size(22)
                                            .text_color(theme.danger);
                                        ui.heading(
                                            "KuKu Remote Portable · 启动中止 / Startup Aborted",
                                        );
                                    });
                                    ui.text(&self.err).text_sm();
                                    ui.row().w_fill().children(|ui| {
                                        ui.spacer();
                                        if ui.button("退出 / Exit").danger().clicked() {
                                            ui.quit();
                                        }
                                    });
                                });
                            });
                        });
                }
            }
            let opts = Options::new("KuKu Remote Portable — Fatal Error")
                .size(540, 260)
                .min_size(420, 220)
                .centered()
                .themes(build_kuku_theme(false), build_kuku_theme(true))
                .appearance(Appearance::Dark);
            let _ = cpui::run(opts, PortableFatalApp { err });
        }
        drop(instance);
        std::process::exit(1);
    }
    let data_dir = kuku_remote_backend::resolve_remote_data_dir();
    if matches!(
        kuku_remote_backend::ota_rollback::run_stage0_ota_boot_gate(&data_dir),
        kuku_remote_backend::ota_rollback::Stage0BootAction::ExitAfterRollback
    ) {
        drop(instance);
        return Ok(());
    }
    let disp_ver = kuku_proto::app_display_version();
    kuku_proto::init_diagnostic_logger("kuku-remote-lite", &disp_ver, &data_dir);
    let crash_dir = kuku_proto::init_in_process_crash_hooks("kuku-remote-lite", &disp_ver, &data_dir);
    kuku_proto::spawn_detached_crash_watchdog(&crash_dir);

    kuku_remote_backend::desktop_host::init_process_dpi_awareness();
    kuku_remote_backend::desktop_host::startup_recover_host_cursor_cloak();
    #[cfg(target_os = "windows")]
    if !kuku_remote::portable::is_portable_mode() {
        kuku_remote_backend::win_service::notify_prelogin_agent_yield_on_windows();
    }

    let explicit_hidden_boot = std::env::args().any(|a| a == "--hidden" || a == "--background");
    let autostart_boot = std::env::args().any(|a| a == "--autostart");
    let lan_ips = kuku_remote::discovery::detect_local_lan_ips(kuku_proto::DEFAULT_KRP_PORT);
    let tun_active = kuku_remote::discovery::is_any_tun_adapter_active();
    let phys_egress = kuku_remote::discovery::find_primary_physical_egress_v4_if_tun_active();
    let phys_egress_v6 = kuku_remote::discovery::find_primary_physical_egress_v6_if_tun_active();
    kuku_proto::record_diag(
        kuku_proto::DiagLevel::Info,
        "net.env",
        &format!(
            "shell=lite lan_ips={:?} tun_active={} phys_egress={:?} phys_egress_v6={:?}",
            lan_ips, tun_active, phys_egress, phys_egress_v6
        ),
    );
    kuku_proto::record_diag(
        kuku_proto::DiagLevel::Info,
        "lite.boot",
        &format!(
            "explicit_hidden={} autostart={} relaunch={} data_dir={}",
            explicit_hidden_boot,
            autostart_boot,
            is_relaunch,
            data_dir.display()
        ),
    );

    let rt = Arc::new(
        Runtime::new().unwrap_or_else(|e| panic!("failed to start Tokio runtime: {e}")),
    );
    kuku_remote_backend::register_runtime_handle(rt.handle().clone());
    let _rt_guard = rt.enter();
    {
        let health_dir = data_dir.clone();
        rt.spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(4)).await;
            kuku_remote_backend::ota_rollback::confirm_app_boot_healthy(&health_dir);
        });
    }

    let (tx, rx) = mpsc::unbounded_channel::<LiteMsg>();
    let ui_port = Arc::new(LiteUiPort::new(tx.clone(), !explicit_hidden_boot));

    let backend = Arc::new(RemoteAppState::with_data_dir(data_dir));
    ui_port.bind_state(Arc::clone(&backend));
    let dyn_ui: Arc<dyn kuku_remote_backend::ui_port::UiPort> = ui_port.clone();
    backend.set_ui_port(Arc::clone(&dyn_ui));
    backend.agent_backend.attach_ui_port(dyn_ui);

    if kuku_remote::portable::portable_allow_host_mode() {
        ops::try_auto_restore_agent_hosting(&backend);
    }
    ops::apply_effective_cloud_base_url(&backend);
    ops::sync_cloud_mesh_registration_inner(&backend);

    let lite_state = LiteAppState::new(Arc::clone(&rt), Arc::clone(&backend), ui_port, tx);
    let hidden_boot =
        explicit_hidden_boot || (autostart_boot && lite_state.silent_autostart_toggle);
    lite_state
        .ui_port
        .set_window_visibility(!hidden_boot, !hidden_boot);
    let options = main_window_options(lite_state.dark_mode, lite_state.lang);
    let app = KuKuLiteApp::new(lite_state, rx, instance);
    if hidden_boot {
        cpui::run_in_background(options, app)
    } else {
        cpui::run(options, app)
    }
}

#[cfg(test)]
mod tests {
    use super::{compute_main_scroll_boost, infer_xmodifiers_value, parse_x11_display_number};
    use kuku_remote_backend::ops;

    #[test]
    fn parse_x11_display_number_handles_standard_and_screen_forms() {
        assert_eq!(parse_x11_display_number(":0"), Some(0));
        assert_eq!(parse_x11_display_number(":1.0"), Some(1));
        assert_eq!(parse_x11_display_number("unix:0"), Some(0));
        assert_eq!(parse_x11_display_number(" unix:12.3 "), Some(12));
        assert_eq!(parse_x11_display_number(""), None);
        assert_eq!(parse_x11_display_number(":"), None);
        assert_eq!(parse_x11_display_number(":1."), None);
        assert_eq!(parse_x11_display_number(":abc"), None);
        assert_eq!(parse_x11_display_number("localhost:10.0"), None);
    }

    #[test]
    fn infer_xmodifiers_value_handles_fcitx_sogou_and_ibus() {
        assert_eq!(
            infer_xmodifiers_value(None, Some("fcitx"), None, false),
            Some("@im=fcitx")
        );
        assert_eq!(
            infer_xmodifiers_value(Some("@im=none"), Some("sogoupinyin"), None, false),
            Some("@im=fcitx")
        );
        assert_eq!(
            infer_xmodifiers_value(Some("@im=local"), None, Some("fcitx5"), false),
            Some("@im=fcitx")
        );
        assert_eq!(
            infer_xmodifiers_value(Some(""), None, Some("ibus"), false),
            Some("@im=ibus")
        );
        assert_eq!(
            infer_xmodifiers_value(None, None, None, true),
            Some("@im=fcitx")
        );
        assert_eq!(
            infer_xmodifiers_value(Some("@im=ibus"), Some("fcitx"), None, true),
            None
        );
        assert_eq!(infer_xmodifiers_value(None, None, None, false), None);
    }

    #[test]
    fn compute_main_scroll_boost_boosts_wheel_and_skips_gestures() {
        let mut wheel_inp = cpui::Input::default();
        wheel_inp.scroll = 40.0;
        wheel_inp.scroll_notches = true;
        assert_eq!(
            compute_main_scroll_boost(140.0, 100.0, &wheel_inp, 500.0),
            Some(176.0)
        );
        // Clamped at max_offset
        assert_eq!(
            compute_main_scroll_boost(140.0, 100.0, &wheel_inp, 160.0),
            Some(160.0)
        );

        let mut touch_inp = cpui::Input::default();
        touch_inp.scroll = 40.0;
        touch_inp.touch_scroll = true;
        assert_eq!(
            compute_main_scroll_boost(140.0, 100.0, &touch_inp, 500.0),
            None
        );

        let mut cmd_inp = cpui::Input::default();
        cmd_inp.scroll = 40.0;
        cmd_inp.command = true;
        assert_eq!(
            compute_main_scroll_boost(140.0, 100.0, &cmd_inp, 500.0),
            None
        );

        // No delta movement (e.g. already at boundary) -> no boost
        assert_eq!(
            compute_main_scroll_boost(100.0, 100.0, &wheel_inp, 500.0),
            None
        );
    }

    #[test]
    fn diagnostic_logger_records_and_snapshots_non_empty_logs() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "kuku-lite-diag-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).expect("create temp dir");

        kuku_proto::init_diagnostic_logger("kuku-remote-lite", "0.1.9.001", &tmp_dir);
        kuku_proto::record_diag(
            kuku_proto::DiagLevel::Info,
            "lite.test",
            "lite diagnostic logger test probe",
        );

        let snap = ops::get_diagnostic_log_snapshot(Some(120), Some(false));
        assert!(snap.total_lines > 0, "expected diagnostic lines > 0");
        assert!(
            snap.log_file_path.ends_with("kuku-diag.log"),
            "unexpected log_file_path: {}",
            snap.log_file_path
        );
        assert!(
            snap.log_text.contains("lite diagnostic logger test probe"),
            "missing recorded test message in log_text: {}",
            snap.log_text
        );

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
