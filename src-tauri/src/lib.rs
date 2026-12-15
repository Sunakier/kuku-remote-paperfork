//! `kuku-remote-app` (`KuKu远程`): 5-platform Tauri 2 client & Android 3-flavor application
//! (`docs/08-KUKU-REMOTE-ARCHITECTURE.md`).
//!
//! Thin Tauri 2 shell delegating all shared UI-agnostic state, KRP host/service/cloud/OTA logic
//! to `kuku-remote-backend`.

pub mod boss_key;
pub mod commands;
pub mod desktop_tray;
pub mod mcp;
pub mod pointer_lock;
pub mod system_key_hook;

pub use kuku_remote_backend::*;
pub use kuku_remote::SavedHostBookmark;

#[cfg(not(mobile))]
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
#[cfg(not(mobile))]
use std::sync::Mutex;

#[cfg(any(target_os = "macos", target_os = "ios"))]
use kuku_proto::percent_decode;
#[cfg(not(mobile))]
use kuku_proto::percent_encode;
#[allow(unused_imports)]
use kuku_proto::{
    AndroidApkFlavor, EntitlementPolicy, RemoteAppLaunchUri, RemoteTargetSummary, TransportPathKind,
};
use kuku_remote::KrpRemoteClient;
use tauri::{AppHandle, Emitter, Manager};
#[cfg(not(mobile))]
use tauri::{WebviewUrl, WebviewWindowBuilder};

#[cfg(all(target_os = "android", feature = "role-agent"))]
pub struct KukuAndroidAgentHandle(pub tauri::plugin::PluginHandle<tauri::Wry>);

#[cfg(all(target_os = "android", feature = "role-agent"))]
fn init_android_agent_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::<tauri::Wry, ()>::new("kuku-android")
        .setup(|app, api| {
            let handle =
                api.register_android_plugin("com.kukuvm.remote.agent", "KukuAgentPlugin")?;
            app.manage(KukuAndroidAgentHandle(handle));
            #[cfg(not(mobile))]
            {
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(6)).await;
                    kuku_remote_backend::ota_rollback::confirm_app_boot_healthy(&health_data_dir);
                });
            }
            Ok(())
        })
        .build()
}

#[cfg(all(target_os = "android", feature = "role-controller"))]
pub struct KukuAndroidControllerHandle(pub tauri::plugin::PluginHandle<tauri::Wry>);

#[cfg(all(target_os = "android", feature = "role-controller"))]
fn init_android_controller_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::<tauri::Wry, ()>::new("kuku-controller")
        .setup(|app, api| {
            let handle = api.register_android_plugin(
                "com.kukuvm.remote.controller",
                "KukuControllerPlugin",
            )?;
            app.manage(KukuAndroidControllerHandle(handle));
            #[cfg(not(mobile))]
            {
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(6)).await;
                    kuku_remote_backend::ota_rollback::confirm_app_boot_healthy(&health_data_dir);
                });
            }
            Ok(())
        })
        .build()
}

/// Tauri 2 implementation of `kuku_remote_backend::ui_port::UiPort`.
pub struct TauriUiPort {
    pub app: AppHandle,
}

impl ui_port::UiPort for TauriUiPort {
    fn emit_json(&self, event: &str, payload: serde_json::Value) {
        let _ = self.app.emit(event, &payload);
        #[cfg(not(mobile))]
        if event == "piv-status-updated"
            && payload.get("locked").and_then(|v| v.as_bool()) == Some(true)
            && !desktop_tray::is_quitting()
        {
            let app = self.app.clone();
            let _ = self.app.run_on_main_thread(move || {
                if desktop_tray::is_quitting() {
                    return;
                }
                crate::pointer_lock::restore_pointer_lock_unconditional();
                if let Some(st) = app.try_state::<RemoteAppState>() {
                    if let Ok(mut wins) = st.standalone_windows.lock() {
                        wins.clear();
                    }
                    if let Ok(mut ws) = st.active_window_streams.lock() {
                        ws.clear();
                    }
                    if let Ok(mut slots) = st.window_display_slots.lock() {
                        slots.clear();
                    }
                }
                let to_close: Vec<tauri::WebviewWindow> = app
                    .webview_windows()
                    .into_iter()
                    .filter(|(lbl, _)| is_standalone_remote_window_label(lbl))
                    .map(|(_, w)| w)
                    .collect();
                for win in to_close {
                    safely_close_webview_window(win);
                }
                desktop_tray::show_main_window(&app, None);
            });
        }
    }

    fn request_exit(&self, code: i32) {
        self.app.exit(code);
    }

    fn mark_quitting(&self) {
        desktop_tray::mark_quitting();
    }

    fn refresh_tray_and_guard(&self) {
        #[cfg(not(mobile))]
        desktop_tray::refresh_desktop_tray_and_guard(&self.app);
    }

    fn show_main_window(&self, section: Option<&str>) {
        #[cfg(not(mobile))]
        desktop_tray::show_main_window(&self.app, section);
        #[cfg(mobile)]
        let _ = section;
    }

    fn has_window(&self, label: &str) -> bool {
        #[cfg(mobile)]
        {
            label == "main"
        }
        #[cfg(not(mobile))]
        {
            self.app.get_webview_window(label).is_some()
        }
    }

    fn is_window_visible(&self, label: &str) -> bool {
        #[cfg(mobile)]
        {
            label == "main"
        }
        #[cfg(not(mobile))]
        {
            self.app
                .get_webview_window(label)
                .and_then(|w| w.is_visible().ok())
                .unwrap_or(false)
        }
    }

    fn close_or_destroy_all_windows(&self) {
        #[cfg(not(mobile))]
        for (_, win) in self.app.webview_windows() {
            let _ = win.destroy();
        }
    }

    fn on_data_dir_ready(&self, data_dir: &Path) {
        mcp::sync_mcp_gateway_enabled_from_disk(data_dir);
    }

    fn spawn_app_sso_poller(
        &self,
        ticket_id: String,
        mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
        expires_at_ms: u64,
    ) {
        let app = self.app.clone();
        let remain_ms = expires_at_ms
            .saturating_sub(kuku_remote::now_epoch_ms())
            .max(5_000);
        tauri::async_runtime::spawn(async move {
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
                        let st = app.state::<RemoteAppState>();
                        if let Ok(res) = app_sso::poll_app_sso_flow(&st, &ticket_id).await
                            && res.status != "pending"
                        {
                            break;
                        }
                    }
                }
            }
        });
    }

    fn stop_agent_sessions(&self, stop_all: bool, reason: &str) {
        if let Some(st) = self.app.try_state::<RemoteAppState>() {
            if stop_all {
                let _ = ops::stop_all_agent_sessions_inner(&st, reason);
            } else {
                let _ = ops::disconnect_active_agent_sessions_inner(&st, reason);
            }
        }
    }

    fn force_sign_out_state(&self, reason: &str) -> bool {
        if let Some(st) = self.app.try_state::<RemoteAppState>() {
            ops::force_sign_out_state(&st, reason);
            true
        } else {
            false
        }
    }

    fn broadcast_ota_handoff(&self, new_version: &str, estimated_ms: u32) -> bool {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if let Some(st) = self.app.try_state::<RemoteAppState>() {
            return ota_updater::broadcast_agent_handoff(&st, new_version, estimated_ms);
        }
        #[cfg(any(target_os = "android", target_os = "ios"))]
        let _ = (new_version, estimated_ms);
        false
    }

    fn stop_host_network_handles(&self) {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if let Some(st) = self.app.try_state::<RemoteAppState>() {
            ota_updater::stop_state_network_handles(&st);
        }
    }

    #[cfg(target_os = "android")]
    fn android_agent_call(
        &self,
        method: &str,
        payload: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        #[cfg(feature = "role-agent")]
        {
            let Some(handle) = self.app.try_state::<KukuAndroidAgentHandle>() else {
                return Err("KukuAndroidAgentHandle unavailable".to_owned());
            };
            handle
                .0
                .run_mobile_plugin::<serde_json::Value>(method, payload)
                .map_err(|e| e.to_string())
        }
        #[cfg(not(feature = "role-agent"))]
        {
            let _ = (method, payload);
            Err("role-agent feature is not enabled".to_owned())
        }
    }

    #[cfg(target_os = "android")]
    fn android_install_apk(&self, apk_path: &str) -> Result<(), String> {
        #[cfg(feature = "role-agent")]
        {
            let Some(handle) = self.app.try_state::<KukuAndroidAgentHandle>() else {
                return Err("KukuAndroidAgentHandle unavailable".to_owned());
            };
            handle
                .0
                .run_mobile_plugin::<serde_json::Value>(
                    "installApk",
                    serde_json::json!({ "apkPath": apk_path }),
                )
                .map(|_| ())
                .map_err(|e| e.to_string())
        }
        #[cfg(not(feature = "role-agent"))]
        {
            let _ = apk_path;
            Err("role-agent feature is not enabled".to_owned())
        }
    }

    #[cfg(target_os = "android")]
    fn android_open_external_url(&self, clean: &str) -> Result<(), String> {
        let payload = serde_json::json!({ "url": clean });
        #[cfg(feature = "role-controller")]
        if let Some(ctrl) = self.app.try_state::<KukuAndroidControllerHandle>()
            && ctrl
                .0
                .run_mobile_plugin::<serde_json::Value>("openExternalUrl", payload.clone())
                .is_ok()
        {
            return Ok(());
        }
        #[cfg(feature = "role-agent")]
        if let Some(agent) = self.app.try_state::<KukuAndroidAgentHandle>() {
            agent
                .0
                .run_mobile_plugin::<serde_json::Value>("openExternalUrl", payload)
                .map_err(|e| format!("无法拉起系统浏览器: {e}"))?;
            return Ok(());
        }
        Err("无法调用安卓系统浏览器组件".to_owned())
    }
}

#[cfg(not(any(
    target_os = "ios",
    all(target_os = "android", not(feature = "role-agent"))
)))]
fn handle_kukuota_uri_request(
    data_dir: &Path,
    request: tauri::http::Request<Vec<u8>>,
) -> tauri::http::Response<Vec<u8>> {
    let (status, mime, body) = ota_updater::resolve_kukuota_asset(
        data_dir,
        request.method().as_str(),
        request.uri().path(),
    );
    let mut b = tauri::http::Response::builder()
        .status(status)
        .header("Access-Control-Allow-Origin", "*")
        .header("Content-Type", mime);
    if status == 204 {
        b = b
            .header("Access-Control-Allow-Methods", "GET, HEAD, OPTIONS")
            .header("Access-Control-Allow-Headers", "*");
    } else if status == 200 {
        b = b.header("Cache-Control", "public, max-age=31536000, immutable");
    }
    b.body(body)
        .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
}

#[cfg(not(mobile))]
static NEXT_DESKTOP_WIN_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[cfg(not(mobile))]
static NEXT_WINDOW_FOCUS_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[cfg(not(mobile))]
pub(crate) fn next_window_focus_seq() -> u64 {
    NEXT_WINDOW_FOCUS_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

#[cfg(not(mobile))]
static LAST_MERGE_HOVER_TARGETS: std::sync::LazyLock<Mutex<std::collections::HashSet<String>>> =
    std::sync::LazyLock::new(|| Mutex::new(std::collections::HashSet::new()));

#[cfg(not(mobile))]
pub(crate) fn clear_all_stage_merge_hovers(app: &AppHandle, st: &RemoteAppState) {
    let mut targets: std::collections::HashSet<String> = LAST_MERGE_HOVER_TARGETS
        .lock()
        .map(|mut g| std::mem::take(&mut *g))
        .unwrap_or_default();
    if let Ok(wins) = st.standalone_windows.lock() {
        for lbl in wins.keys() {
            if is_stage_remote_window_label(lbl) {
                targets.insert(lbl.clone());
            }
        }
    }
    let clear_evt = StageTabMergeHoverEvent {
        active: false,
        source_window_label: None,
        host_id: None,
        title: None,
        insert_index: None,
    };
    for lbl in targets {
        if let Some(win) = app.get_webview_window(&lbl) {
            let _ = win.emit("stage-tab-merge-hover", &clear_evt);
        }
    }
}

#[cfg(not(mobile))]
pub(crate) fn update_stage_merge_hover_targets(
    app: &AppHandle,
    matched_target: Option<(&str, &str, &str, Option<&str>, usize)>,
) {
    let clear_evt = StageTabMergeHoverEvent {
        active: false,
        source_window_label: None,
        host_id: None,
        title: None,
        insert_index: None,
    };
    let mut prev_set = LAST_MERGE_HOVER_TARGETS
        .lock()
        .map(|mut g| std::mem::take(&mut *g))
        .unwrap_or_default();
    if let Some((target_lbl, src_lbl, host_id, title, insert_idx)) = matched_target {
        prev_set.remove(target_lbl);
        for old_lbl in prev_set {
            if let Some(win) = app.get_webview_window(&old_lbl) {
                let _ = win.emit("stage-tab-merge-hover", &clear_evt);
            }
        }
        if let Some(target_win) = app.get_webview_window(target_lbl) {
            let active_evt = StageTabMergeHoverEvent {
                active: true,
                source_window_label: Some(src_lbl.to_owned()),
                host_id: Some(host_id.to_owned()),
                title: title.map(str::to_owned),
                insert_index: Some(insert_idx),
            };
            let _ = target_win.emit("stage-tab-merge-hover", &active_evt);
        }
        if let Ok(mut g) = LAST_MERGE_HOVER_TARGETS.lock() {
            g.insert(target_lbl.to_owned());
        }
    } else {
        for old_lbl in prev_set {
            if let Some(win) = app.get_webview_window(&old_lbl) {
                let _ = win.emit("stage-tab-merge-hover", &clear_evt);
            }
        }
    }
}

#[cfg(not(mobile))]
pub(crate) fn clamp_window_position_to_monitors(
    app: &AppHandle,
    px: i32,
    py: i32,
    win_w: i32,
    win_h: i32,
) -> (i32, i32) {
    let monitors = app.available_monitors().unwrap_or_default();
    let probe_x = px.saturating_add(160);
    let probe_y = py.saturating_add(20);
    let target_mon = monitors
        .iter()
        .find(|m| {
            let pos = m.position();
            let sz = m.size();
            let left = pos.x;
            let top = pos.y;
            let right = left.saturating_add(sz.width as i32);
            let bottom = top.saturating_add(sz.height as i32);
            probe_x >= left && probe_x <= right && probe_y >= top && probe_y <= bottom
        })
        .or_else(|| monitors.first());
    let Some(mon) = target_mon else {
        return (px, py);
    };
    let work = mon.work_area();
    let wl = work.position.x;
    let wt = work.position.y;
    let wr = wl.saturating_add(work.size.width as i32);
    let wb = wt.saturating_add(work.size.height as i32);
    let visible_w = win_w.max(240).min(work.size.width as i32);
    let visible_h = win_h.max(120).min(work.size.height as i32);
    let max_x = wr.saturating_sub(visible_w).max(wl);
    let max_y = wb.saturating_sub(visible_h.min(80)).max(wt);
    (px.clamp(wl, max_x), py.clamp(wt, max_y))
}

#[cfg(not(mobile))]
pub(crate) fn resolve_global_cursor_physical_pos(
    win: &tauri::WebviewWindow,
    client_x: f64,
    client_y: f64,
) -> Result<(f64, f64), String> {
    if let Ok(pos) = win.cursor_position() {
        return Ok((pos.x, pos.y));
    }
    let inner_pos = win.inner_position().map_err(|e| e.to_string())?;
    let scale = win.scale_factor().unwrap_or(1.0).max(0.5);
    Ok((
        f64::from(inner_pos.x) + client_x * scale,
        f64::from(inner_pos.y) + client_y * scale,
    ))
}

#[cfg(not(mobile))]
pub(crate) struct StageDropHitMatch {
    pub target_window_label: String,
    pub target_window_title: Option<String>,
    pub insert_index: usize,
}

#[cfg(not(mobile))]
pub(crate) fn hit_test_stage_window_candidates(
    app: &AppHandle,
    st: &RemoteAppState,
    src_label: &str,
    cursor_x: f64,
    cursor_y: f64,
) -> (Option<StageDropHitMatch>, bool) {
    let (candidates, can_detach) = {
        let Ok(mut wins) = st.standalone_windows.lock() else {
            return (None, false);
        };
        wins.retain(|lbl, e| e.building || app.get_webview_window(lbl).is_some());
        let can_detach = wins.get(src_label).is_some_and(|e| e.tabs.len() > 1);
        let cands: Vec<(String, u64, usize, Option<String>)> = wins
            .iter()
            .filter(|(lbl, e)| {
                lbl.as_str() != src_label
                    && is_stage_remote_window_label(lbl)
                    && !e.building
                    && !e.dedicated_slot
            })
            .map(|(lbl, e)| {
                (
                    lbl.clone(),
                    e.last_focused_seq,
                    e.tabs.len(),
                    e.active_tab().map(|t| t.title.clone()),
                )
            })
            .collect();
        (cands, can_detach)
    };

    let mut best: Option<(u64, StageDropHitMatch)> = None;
    for (lbl, focus_seq, tab_count, active_title) in candidates {
        let Some(win) = app.get_webview_window(&lbl) else {
            continue;
        };
        if !win.is_visible().unwrap_or(false) || win.is_minimized().unwrap_or(false) {
            continue;
        }
        let Ok(pos) = win.outer_position() else {
            continue;
        };
        let Ok(size) = win.outer_size() else {
            continue;
        };
        let left = f64::from(pos.x);
        let top = f64::from(pos.y);
        let width = f64::from(size.width);
        let height = f64::from(size.height);
        if cursor_x >= left
            && cursor_x <= left + width
            && cursor_y >= top
            && cursor_y <= top + height
        {
            let frac = ((cursor_x - left) / width.max(1.0)).clamp(0.0, 1.0);
            let insert_index = ((frac * (tab_count as f64)).round() as usize).min(tab_count);
            let replace = best
                .as_ref()
                .is_none_or(|(best_seq, _)| focus_seq >= *best_seq);
            if replace {
                best = Some((
                    focus_seq,
                    StageDropHitMatch {
                        target_window_label: lbl,
                        target_window_title: active_title,
                        insert_index,
                    },
                ));
            }
        }
    }
    (best.map(|(_, m)| m), can_detach)
}

#[cfg(not(mobile))]
type RecentDropRecord = (Vec<String>, std::time::Instant);

#[cfg(not(mobile))]
type RecentDropMap = HashMap<String, RecentDropRecord>;

#[cfg(not(mobile))]
static RECENT_NATIVE_FILE_DROPS: std::sync::LazyLock<Mutex<RecentDropMap>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

#[cfg(target_os = "windows")]
static WIRED_UIPI_HWNDS: std::sync::LazyLock<Mutex<std::collections::HashSet<isize>>> =
    std::sync::LazyLock::new(|| Mutex::new(std::collections::HashSet::new()));

#[cfg(not(mobile))]
fn should_emit_deduped_file_drop(window_label: &str, paths: &[String]) -> bool {
    if paths.is_empty() {
        return true;
    }
    let mut normalized: Vec<String> = paths
        .iter()
        .map(|p| {
            if cfg!(target_os = "windows") {
                p.trim().replace('/', "\\").to_ascii_lowercase()
            } else {
                p.trim().to_owned()
            }
        })
        .collect();
    normalized.sort();
    let now = std::time::Instant::now();
    let Ok(mut map) = RECENT_NATIVE_FILE_DROPS.lock() else {
        return true;
    };
    map.retain(|_, (_, ts)| now.saturating_duration_since(*ts).as_millis() < 2_000);
    if let Some((prev_paths, prev_ts)) = map.get(window_label)
        && now.saturating_duration_since(*prev_ts).as_millis() <= 150
        && *prev_paths == normalized
    {
        return false;
    }
    map.insert(window_label.to_owned(), (normalized, now));
    true
}

#[cfg(not(mobile))]
fn attach_window_uipi_file_drop(win: &tauri::WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        if let Ok(hwnd) = win.hwnd() {
            let hwnd_isize = hwnd.0 as isize;
            if hwnd_isize != 0
                && WIRED_UIPI_HWNDS
                    .lock()
                    .ok()
                    .is_some_and(|mut s| s.insert(hwnd_isize))
            {
                let win_emit = win.clone();
                let label = win.label().to_owned();
                let _ = win.run_on_main_thread(move || {
                    crate::desktop_host::enable_window_uipi_file_drop(
                        hwnd_isize,
                        move |paths, x, y| {
                            if paths.is_empty() || !should_emit_deduped_file_drop(&label, &paths) {
                                return;
                            }
                            let payload = serde_json::json!({
                                "kind": "drop",
                                "paths": paths,
                                "x": x as f64,
                                "y": y as f64,
                            });
                            let _ = win_emit.emit_to(&label, "kuku://native-drag-drop", payload);
                        },
                    );
                });
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = win;
    }
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn kuku_macos_set_borderless_fullscreen(ns_window_ptr: usize, enabled: i32) -> i32;
    fn kuku_macos_is_borderless_fullscreen(ns_window_ptr: usize) -> i32;
    fn kuku_macos_clear_borderless_fullscreen(ns_window_ptr: usize);
}

#[cfg(target_os = "macos")]
pub(crate) fn macos_set_borderless_fullscreen(
    win: &tauri::WebviewWindow,
    fullscreen: bool,
) -> Result<(), String> {
    if cfg!(test) {
        return Ok(());
    }
    let ns_win = win.ns_window().map_err(|e| e.to_string())? as usize;
    if ns_win == 0 {
        return Err("missing NSWindow handle".to_owned());
    }
    let ok = unsafe { kuku_macos_set_borderless_fullscreen(ns_win, i32::from(fullscreen)) };
    if fullscreen && ok == 0 {
        return Err("failed to enter macOS borderless fullscreen".to_owned());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub(crate) fn macos_is_borderless_fullscreen(win: &tauri::WebviewWindow) -> bool {
    if cfg!(test) {
        return false;
    }
    let Ok(ns_win) = win.ns_window() else {
        return false;
    };
    let ptr = ns_win as usize;
    ptr != 0 && unsafe { kuku_macos_is_borderless_fullscreen(ptr) != 0 }
}

#[cfg(target_os = "macos")]
pub(crate) fn macos_clear_borderless_fullscreen(win: &tauri::Window) {
    if cfg!(test) {
        return;
    }
    if let Ok(ns_win) = win.ns_window() {
        let ptr = ns_win as usize;
        if ptr != 0 {
            unsafe {
                kuku_macos_clear_borderless_fullscreen(ptr);
            }
        }
    }
}

#[cfg(not(mobile))]
pub(crate) fn safely_close_webview_window(win: tauri::WebviewWindow) {
    #[cfg(target_os = "macos")]
    {
        if macos_is_borderless_fullscreen(&win) {
            let _ = macos_set_borderless_fullscreen(&win, false);
        }
        if win.is_fullscreen().unwrap_or(false) {
            let _ = win.set_fullscreen(false);
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(380)).await;
                let _ = win.hide();
                let _ = win.close();
            });
            return;
        }
    }
    let _ = win.hide();
    let _ = win.close();
}

pub(crate) fn close_remote_windows_for_host(app: &AppHandle, host_id: &str) {
    #[cfg(mobile)]
    {
        let _ = (app, host_id);
    }
    #[cfg(not(mobile))]
    {
        let mut labels_to_close = Vec::new();
        let mut updated_windows: Vec<(String, StageWindowTabsPayload, String, String)> = Vec::new();
        if let Some(st) = app.try_state::<RemoteAppState>() {
            st.clear_all_streams_for_host(host_id);
            if let Ok(mut map) = st.standalone_windows.lock() {
                map.retain(|lbl, entry| {
                    let has_in_tabs = entry.tabs.iter().any(|t| t.host_id == host_id);
                    if !has_in_tabs && entry.host_id != host_id {
                        return true;
                    }
                    if entry.tabs.is_empty() {
                        labels_to_close.push(lbl.clone());
                        return false;
                    }
                    let mut removed_before = 0usize;
                    let mut active_removed = false;
                    let mut new_tabs = Vec::with_capacity(entry.tabs.len());
                    for (i, tab) in entry.tabs.iter().enumerate() {
                        if tab.host_id == host_id {
                            if i < entry.active_index {
                                removed_before += 1;
                            } else if i == entry.active_index {
                                active_removed = true;
                            }
                        } else {
                            new_tabs.push(tab.clone());
                        }
                    }
                    entry.tabs = new_tabs;
                    if entry.tabs.is_empty() {
                        labels_to_close.push(lbl.clone());
                        return false;
                    }
                    if active_removed {
                        entry.active_index = entry.active_index.min(entry.tabs.len() - 1);
                    } else {
                        entry.active_index = entry
                            .active_index
                            .saturating_sub(removed_before)
                            .min(entry.tabs.len() - 1);
                    }
                    entry.sync_active_fields();
                    let payload = entry.to_tabs_payload(lbl);
                    let next_title = entry
                        .active_tab()
                        .map(|t| t.title.clone())
                        .unwrap_or_default();
                    let next_host = entry.host_id.clone();
                    updated_windows.push((lbl.clone(), payload, next_title, next_host));
                    true
                });
            }
            for (lbl, _, _, next_host) in &updated_windows {
                if !next_host.is_empty() {
                    st.record_window_stream(lbl, next_host);
                }
            }
        }
        for (lbl, payload, next_title, _) in updated_windows {
            if let Some(win) = app.get_webview_window(&lbl) {
                if !next_title.is_empty() {
                    let _ = win.set_title(&next_title);
                }
                let _ = win.emit("stage-window-tabs-updated", &payload);
            }
        }
        for lbl in labels_to_close {
            if let Some(win) = app.get_webview_window(&lbl) {
                safely_close_webview_window(win);
            }
        }
    }
}

#[cfg(not(mobile))]
pub(crate) fn untrack_remote_vm_window(app: &AppHandle, label: &str) -> Vec<UntrackedWindowHost> {
    let Some(st) = app.try_state::<RemoteAppState>() else {
        return Vec::new();
    };
    st.detach_window_display_slots_async(label);
    let stream_hid = st.clear_window_stream(label, None);
    let removed_entry = st
        .standalone_windows
        .lock()
        .ok()
        .and_then(|mut map| map.remove(label));
    let mut host_targets: Vec<(String, Vec<String>)> = Vec::new();
    if let Some(entry) = removed_entry {
        for tab in entry.tabs {
            let hid = tab.host_id.trim();
            if hid.is_empty() {
                continue;
            }
            if let Some((_, tids)) = host_targets.iter_mut().find(|(h, _)| h == hid) {
                if !tab.target_id.trim().is_empty() && !tids.iter().any(|t| t == &tab.target_id) {
                    tids.push(tab.target_id);
                }
            } else {
                let mut tids = Vec::new();
                if !tab.target_id.trim().is_empty() {
                    tids.push(tab.target_id);
                }
                host_targets.push((hid.to_owned(), tids));
            }
        }
        if host_targets.is_empty() && !entry.host_id.trim().is_empty() {
            let mut tids = Vec::new();
            if !entry.target_id.trim().is_empty() {
                tids.push(entry.target_id);
            }
            host_targets.push((entry.host_id, tids));
        }
    }
    if host_targets.is_empty()
        && let Some(hid) = stream_hid
        && !hid.trim().is_empty()
    {
        host_targets.push((hid, Vec::new()));
    }
    host_targets
        .into_iter()
        .map(|(host_id, target_ids)| {
            let other_viewing = st.has_any_other_window_viewing_host(&host_id, Some(label));
            UntrackedWindowHost {
                host_id,
                target_ids,
                other_viewing,
            }
        })
        .collect()
}

pub(crate) async fn teardown_remote_virtual_displays(
    client: &KrpRemoteClient,
    vids: Vec<String>,
) {
    if vids.is_empty() || !client.is_connected() {
        return;
    }
    for vid in vids {
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            client.remove_virtual_display(&vid),
        )
        .await;
    }
}

#[cfg(not(mobile))]
fn on_standalone_remote_window_closed(app: &AppHandle, label: &str) {
    let tracked = untrack_remote_vm_window(app, label);
    if tracked.is_empty() {
        return;
    }
    let no_standalone_left = app
        .try_state::<RemoteAppState>()
        .and_then(|st| st.standalone_windows.lock().ok().map(|m| m.is_empty()))
        .unwrap_or(false);
    for item in tracked {
        let UntrackedWindowHost {
            host_id,
            target_ids,
            other_viewing,
        } = item;
        if other_viewing {
            if let Some(st) = app.try_state::<RemoteAppState>() {
                let mut vids_to_teardown = Vec::new();
                for tid in target_ids {
                    if !tid.is_empty()
                        && !st.has_any_other_window_viewing_target(&host_id, &tid, Some(label))
                        && st.take_created_virtual_display(&host_id, &tid)
                    {
                        vids_to_teardown.push(tid);
                    }
                }
                if !vids_to_teardown.is_empty()
                    && let Some(cli) = st
                        .clients
                        .lock()
                        .ok()
                        .and_then(|map| map.get(&host_id).cloned())
                {
                    tauri::async_runtime::spawn(async move {
                        teardown_remote_virtual_displays(&cli, vids_to_teardown).await;
                    });
                }
            }
            continue;
        }
        if let Some(st) = app.try_state::<RemoteAppState>() {
            st.clear_all_streams_for_host(&host_id);
            let vids = st.take_created_virtual_displays_for_host(&host_id);
            let existing_cli = st
                .clients
                .lock()
                .ok()
                .and_then(|map| map.get(&host_id).cloned());
            if let Some(cli) = existing_cli
                && st.should_preserve_client_on_window_close(&host_id, &cli)
            {
                // Keep E2EE KRP session alive for active MCP session / local TCP port tunnels while
                // tearing down created virtual displays and dropping remote GPU screen capture to 0%!
                tauri::async_runtime::spawn(async move {
                    teardown_remote_virtual_displays(&cli, vids).await;
                    let _ = cli.unsubscribe_stream().await;
                });
            } else {
                let removed_client = st
                    .clients
                    .lock()
                    .ok()
                    .and_then(|mut map| map.remove(&host_id));
                if let Some(c) = removed_client {
                    let _ = app.emit(
                        "remote-host-manually-disconnected",
                        serde_json::json!({ "host_id": host_id }),
                    );
                    tauri::async_runtime::spawn(async move {
                        teardown_remote_virtual_displays(&c, vids).await;
                        c.disconnect();
                    });
                }
            }
        }
    }
    if no_standalone_left && !desktop_tray::is_quitting() {
        desktop_tray::show_main_window(app, None);
    }
}

pub(crate) fn spawn_standalone_remote_window(
    app: &AppHandle,
    launch: &RemoteAppLaunchUri,
) -> Result<(), String> {
    #[cfg(mobile)]
    {
        if let Ok(mut slot) = app.state::<RemoteAppState>().pending_launch.lock() {
            *slot = Some(launch.clone());
        }
        let _ = app.emit("remote-launch-uri", launch);
        Ok(())
    }
    #[cfg(not(mobile))]
    {
        let clean_host: String = launch
            .host
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let clean_target: String = launch
            .target
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let clean_pkg: String = launch
            .package_name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let slot_key = format!("standalone::{}::{}::{}", launch.host, launch.target, clean_pkg);
        let st = app
            .try_state::<RemoteAppState>()
            .ok_or_else(|| "application state not initialized".to_owned())?;
        let mut stale_to_close: Vec<String> = Vec::new();
        let label = {
            let mut map = st
                .standalone_windows
                .lock()
                .map_err(|_| "standalone window lock poisoned".to_owned())?;
            map.retain(|lbl, e| e.building || app.get_webview_window(lbl).is_some());
            if let Some((existing_lbl, existing_entry)) = map
                .iter()
                .find(|(_, e)| {
                    e.slot_key == slot_key
                        || (!launch.host.is_empty()
                            && e.host_id == launch.host
                            && e.target_id == launch.target)
                })
                .map(|(k, v)| (k.clone(), v.clone()))
            {
                if existing_entry.building {
                    return Ok(());
                }
                if let Some(win) = app.get_webview_window(&existing_lbl) {
                    drop(map);
                    let _ = win.show();
                    let _ = win.unminimize();
                    let _ = win.set_focus();
                    return Ok(());
                }
                stale_to_close.push(existing_lbl.clone());
                map.remove(&existing_lbl);
            }
            let seq = NEXT_DESKTOP_WIN_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let next_label =
                format!("remote-standalone-{clean_host}-{clean_target}-{clean_pkg}-{seq}");
            let tab_title = launch
                .title
                .clone()
                .unwrap_or_else(|| launch.package_name.clone());
            map.insert(
                next_label.clone(),
                StandaloneWindowBinding {
                    slot_key,
                    host_id: launch.host.clone(),
                    target_id: launch.target.clone(),
                    tabs: vec![StageTabEntry {
                        host_id: launch.host.clone(),
                        target_id: launch.target.clone(),
                        title: tab_title,
                    }],
                    active_index: 0,
                    dedicated_slot: true,
                    last_focused_seq: next_window_focus_seq(),
                    building: true,
                },
            );
            next_label
        };
        for stale_lbl in stale_to_close {
            if let Some(win) = app.get_webview_window(&stale_lbl) {
                safely_close_webview_window(win);
            }
        }

        let ori = launch.orientation.as_deref().unwrap_or("portrait");
        let (w, h) = if ori == "landscape" {
            (1060.0, 630.0)
        } else {
            (430.0, 810.0)
        };
        let title = launch
            .title
            .clone()
            .unwrap_or_else(|| launch.package_name.clone());
        let query = format!(
            "index.html?view=standalone&uri={}",
            percent_encode(&launch.to_scheme_url())
        );

        let res = apply_windows_webview2_browser_args(
            WebviewWindowBuilder::new(app, label.clone(), WebviewUrl::App(query.into()))
                .title(title)
                .inner_size(w, h)
                .min_inner_size(320.0, 480.0)
                .resizable(true),
        )
        .build()
            .map(|win| {
                attach_window_uipi_file_drop(&win);
            })
            .map_err(|e| e.to_string());
        if let Ok(mut map) = st.standalone_windows.lock() {
            if res.is_ok() {
                if let Some(entry) = map.get_mut(&label) {
                    entry.building = false;
                }
            } else {
                map.remove(&label);
            }
        }
        res
    }
}

/// Focuses the desktop main window and switches inline to `SettingsCenterView` (`activeSection === "settings"`).
/// Preserved for backward-compatible IPC (`commands::open_settings_window`) without spawning a separate popup window.
pub(crate) fn spawn_settings_window(app: &AppHandle, _title: &str) -> Result<(), String> {
    #[cfg(mobile)]
    {
        let _ = app;
        Ok(())
    }
    #[cfg(not(mobile))]
    {
        crate::desktop_tray::show_main_window(app, Some("settings"));
        Ok(())
    }
}

#[cfg(not(mobile))]
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_and_register_vm_remote_window(
    app: &AppHandle,
    st: &RemoteAppState,
    host_id: &str,
    target_id: &str,
    title: &str,
    width: u32,
    height: u32,
    dedicated_slot: bool,
    initial_position: Option<(i32, i32)>,
) -> Result<String, String> {
    let clean_host: String = host_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let clean_target: String = target_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let resolved_title = if title.trim().is_empty() {
        target_id
    } else {
        title
    };
    let slot_key = format!("vm::{host_id}::{target_id}");
    let seq = NEXT_DESKTOP_WIN_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let label = format!("remote-vm-{clean_host}-{clean_target}-{seq}");
    {
        let mut map = st
            .standalone_windows
            .lock()
            .map_err(|_| "remote window lock poisoned".to_owned())?;
        map.insert(
            label.clone(),
            StandaloneWindowBinding {
                slot_key,
                host_id: host_id.to_owned(),
                target_id: target_id.to_owned(),
                tabs: vec![StageTabEntry {
                    host_id: host_id.to_owned(),
                    target_id: target_id.to_owned(),
                    title: resolved_title.to_owned(),
                }],
                active_index: 0,
                dedicated_slot,
                last_focused_seq: next_window_focus_seq(),
                building: true,
            },
        );
    }

    let is_landscape = width >= height;
    let (w, h) = if is_landscape {
        (1200.0, 713.0)
    } else {
        (432.0, 820.0)
    };
    let query = if dedicated_slot {
        format!(
            "index.html?view=vm&hostId={}&targetId={}&dedicatedSlot=1",
            percent_encode(host_id),
            percent_encode(target_id),
        )
    } else {
        format!(
            "index.html?view=vm&hostId={}&targetId={}",
            percent_encode(host_id),
            percent_encode(target_id),
        )
    };
    let builder = apply_windows_webview2_browser_args(
        WebviewWindowBuilder::new(app, label.clone(), WebviewUrl::App(query.into()))
            .title(resolved_title)
            .inner_size(w, h)
            .min_inner_size(420.0, 360.0)
            .resizable(true),
    );
    #[cfg(target_os = "macos")]
    let builder = builder
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true);
    let res = builder
        .build()
        .map(|win| {
            if let Some((px, py)) = initial_position {
                let outer = win.outer_size().ok();
                let win_w = outer.map_or(w as i32, |s| s.width as i32);
                let win_h = outer.map_or(h as i32, |s| s.height as i32);
                let (cx, cy) = clamp_window_position_to_monitors(app, px, py, win_w, win_h);
                let _ = win.set_position(tauri::Position::Physical(
                    tauri::PhysicalPosition::new(cx, cy),
                ));
            }
            attach_window_uipi_file_drop(&win);
            let _ = win.show();
            let _ = win.unminimize();
            let _ = win.set_focus();
            label.clone()
        })
        .map_err(|e| e.to_string());
    if let Ok(mut map) = st.standalone_windows.lock() {
        if res.is_ok() {
            if let Some(entry) = map.get_mut(&label) {
                entry.building = false;
                entry.last_focused_seq = next_window_focus_seq();
            }
        } else {
            map.remove(&label);
        }
    }
    res
}

/// Focuses the most recently active standalone remote control window, if any exist.
#[cfg(not(mobile))]
pub(crate) fn focus_most_recent_stage_window(app: &AppHandle) {
    let target_label = app.try_state::<RemoteAppState>().and_then(|st| {
        let mut map = st.standalone_windows.lock().ok()?;
        map.retain(|lbl, e| e.building || app.get_webview_window(lbl).is_some());
        map.iter()
            .filter(|(lbl, e)| !e.building && is_stage_remote_window_label(lbl))
            .max_by_key(|(_, e)| e.last_focused_seq)
            .map(|(lbl, _)| lbl.clone())
    });
    if let Some(lbl) = target_label
        && let Some(win) = app.get_webview_window(&lbl)
    {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

/// Spawns or focuses a standalone remote desktop/VM window (`remote-vm-*`).
/// Returns `Ok(true)` if a brand-new window was spawned, or `Ok(false)` if an existing live
/// window/tab was focused or appended in place.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_vm_remote_window(
    app: &AppHandle,
    host_id: &str,
    target_id: &str,
    title: &str,
    width: u32,
    height: u32,
    dedicated_slot: bool,
    prefer_tabs: bool,
    initial_position: Option<(i32, i32)>,
) -> Result<bool, String> {
    #[cfg(mobile)]
    {
        let _ = (
            app,
            host_id,
            target_id,
            title,
            width,
            height,
            dedicated_slot,
            prefer_tabs,
            initial_position,
        );
        Ok(false)
    }
    #[cfg(not(mobile))]
    {
        let resolved_title = if title.trim().is_empty() {
            target_id
        } else {
            title
        };
        let slot_key = format!("vm::{host_id}::{target_id}");
        let st = app
            .try_state::<RemoteAppState>()
            .ok_or_else(|| "application state not initialized".to_owned())?;
        let mut stale_to_close: Vec<String> = Vec::new();
        {
            let mut map = st
                .standalone_windows
                .lock()
                .map_err(|_| "remote window lock poisoned".to_owned())?;
            map.retain(|lbl, e| e.building || app.get_webview_window(lbl).is_some());

            if !dedicated_slot {
                let existing_lbl = map
                    .iter()
                    .filter(|(lbl, e)| {
                        is_stage_remote_window_label(lbl)
                            && !e.dedicated_slot
                            && (e.tabs.iter().any(|t| t.host_id == host_id)
                                || e.host_id == host_id)
                    })
                    .max_by_key(|(_, e)| e.last_focused_seq)
                    .map(|(lbl, _)| lbl.clone());
                if let Some(lbl) = existing_lbl {
                    let is_building = map.get(&lbl).is_some_and(|e| e.building);
                    if is_building {
                        return Ok(false);
                    }
                    if let Some(win) = app.get_webview_window(&lbl) {
                        let payload = if let Some(entry) = map.get_mut(&lbl) {
                            if let Some(idx) =
                                entry.tabs.iter().position(|t| t.host_id == host_id)
                            {
                                entry.tabs[idx].target_id = target_id.to_owned();
                                entry.tabs[idx].title = resolved_title.to_owned();
                                entry.active_index = idx;
                            } else {
                                entry.tabs.push(StageTabEntry {
                                    host_id: host_id.to_owned(),
                                    target_id: target_id.to_owned(),
                                    title: resolved_title.to_owned(),
                                });
                                entry.active_index = entry.tabs.len() - 1;
                            }
                            entry.sync_active_fields();
                            entry.last_focused_seq = next_window_focus_seq();
                            Some(entry.to_tabs_payload(&lbl))
                        } else {
                            None
                        };
                        drop(map);
                        st.record_window_stream(&lbl, host_id);
                        let _ = win.set_title(resolved_title);
                        if let Some(ref p) = payload {
                            let _ = win.emit("stage-window-tabs-updated", p);
                        }
                        let _ = win.show();
                        let _ = win.unminimize();
                        let _ = win.set_focus();
                        return Ok(false);
                    }
                    stale_to_close.push(lbl.clone());
                    map.remove(&lbl);
                }

                if prefer_tabs {
                    let append_lbl = map
                        .iter()
                        .filter(|(lbl, e)| {
                            is_stage_remote_window_label(lbl)
                                && !e.building
                                && !e.dedicated_slot
                                && app.get_webview_window(lbl).is_some()
                        })
                        .max_by_key(|(_, e)| e.last_focused_seq)
                        .map(|(lbl, _)| lbl.clone());
                    if let Some(lbl) = append_lbl
                        && let Some(win) = app.get_webview_window(&lbl)
                    {
                        let payload = if let Some(entry) = map.get_mut(&lbl) {
                            entry.tabs.push(StageTabEntry {
                                host_id: host_id.to_owned(),
                                target_id: target_id.to_owned(),
                                title: resolved_title.to_owned(),
                            });
                            entry.active_index = entry.tabs.len() - 1;
                            entry.sync_active_fields();
                            entry.last_focused_seq = next_window_focus_seq();
                            Some(entry.to_tabs_payload(&lbl))
                        } else {
                            None
                        };
                        drop(map);
                        st.record_window_stream(&lbl, host_id);
                        let _ = win.set_title(resolved_title);
                        if let Some(ref p) = payload {
                            let _ = win.emit("stage-window-tabs-updated", p);
                        }
                        let _ = win.show();
                        let _ = win.unminimize();
                        let _ = win.set_focus();
                        return Ok(false);
                    }
                }
            } else if let Some((existing_lbl, existing_entry)) = map
                .iter()
                .find(|(_, e)| {
                    e.dedicated_slot
                        && (e.slot_key == slot_key
                            || (e.host_id == host_id && e.target_id == target_id))
                })
                .map(|(k, v)| (k.clone(), v.clone()))
            {
                if existing_entry.building {
                    return Ok(false);
                }
                if let Some(win) = app.get_webview_window(&existing_lbl) {
                    drop(map);
                    let _ = win.set_title(resolved_title);
                    let _ = win.show();
                    let _ = win.unminimize();
                    let _ = win.set_focus();
                    return Ok(false);
                }
                stale_to_close.push(existing_lbl.clone());
                map.remove(&existing_lbl);
            }
        }
        for stale_lbl in stale_to_close {
            if let Some(win) = app.get_webview_window(&stale_lbl) {
                safely_close_webview_window(win);
            }
        }
        build_and_register_vm_remote_window(
            app,
            &st,
            host_id,
            target_id,
            resolved_title,
            width,
            height,
            dedicated_slot,
            initial_position,
        )?;
        Ok(true)
    }
}

static EXPLICIT_CRASH_DIALOG_FILE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
static CRASH_DIALOG_ONLY_MODE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(not(mobile))]
static MAIN_WINDOW_BUILDING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub(crate) fn explicit_crash_dialog_file() -> Option<PathBuf> {
    EXPLICIT_CRASH_DIALOG_FILE.get().cloned()
}

pub(crate) fn is_crash_dialog_mode() -> bool {
    CRASH_DIALOG_ONLY_MODE.load(std::sync::atomic::Ordering::SeqCst)
}

#[cfg(any(target_os = "windows", test))]
pub(crate) const WINDOWS_WV2_DEFAULT_BROWSER_ARGS: &str =
    "--autoplay-policy=no-user-gesture-required --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,DCompPresenter --disable-direct-composition --disable-direct-composition-video-overlays";

#[cfg(not(mobile))]
pub(crate) fn apply_windows_webview2_browser_args<'a, R: tauri::Runtime, M: tauri::Manager<R>>(
    builder: tauri::WebviewWindowBuilder<'a, R, M>,
) -> tauri::WebviewWindowBuilder<'a, R, M> {
    #[cfg(target_os = "windows")]
    {
        builder.additional_browser_args(WINDOWS_WV2_DEFAULT_BROWSER_ARGS)
    }
    #[cfg(not(target_os = "windows"))]
    {
        builder
    }
}

/// Builds deduplicated `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` for Windows WebView2 startup,
/// preserving any caller-supplied flags while disabling Chromium DirectComposition overlays by
/// default (`!enable_dcomp`) to avoid blank/black WebView2 swapchain frames on Windows.
#[cfg(any(target_os = "windows", test))]
fn build_windows_webview2_browser_args(existing: Option<&str>, enable_dcomp: bool) -> String {
    const BASE_FLAGS: [&str; 2] = [
        "--autoplay-policy=no-user-gesture-required",
        "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,DCompPresenter",
    ];
    const DISABLE_DCOMP_FLAGS: [&str; 2] = [
        "--disable-direct-composition",
        "--disable-direct-composition-video-overlays",
    ];

    let mut tokens: Vec<&str> = Vec::new();
    if let Some(raw) = existing {
        for tok in raw.split_whitespace() {
            if !tokens.contains(&tok) {
                tokens.push(tok);
            }
        }
    }
    for flag in BASE_FLAGS.iter().copied().chain(
        (!enable_dcomp)
            .then_some(DISABLE_DCOMP_FLAGS.iter().copied())
            .into_iter()
            .flatten(),
    ) {
        if !tokens.contains(&flag) {
            tokens.push(flag);
        }
    }
    tokens.join(" ")
}

/// Returns `true` when a Windows WebView2 creation failure is a known transient race
/// (e.g. `0x80070490` `ERROR_NOT_FOUND` while a previous `msedgewebview2.exe` singleton on the
/// same `UserDataFolder` is exiting after Core OTA, Edge Evergreen background version swap, or
/// `Winlogon` -> `Default` desktop transition).
#[cfg(any(not(mobile), test))]
pub(crate) fn is_transient_webview2_init_error(err_msg: &str) -> bool {
    let lower = err_msg.to_ascii_lowercase();
    lower.contains("0x80070490")
        || lower.contains("找不到元素")
        || lower.contains("element not found")
        || lower.contains("0x800700aa")
        || lower.contains("0x80070020")
        || lower.contains("0x80080005")
        || lower.contains("0x800705b4")
        || lower.contains("0x80004004")
        || lower.contains("0x8007139f")
        || lower.contains("webview2 error")
}

/// Bounded backoff schedule `(delay_ms, optional_fallback_data_dir)` for recovering WebView2
/// window creation without panicking the Tauri host process.
///
/// The first two retries preserve the primary `WEBVIEW2_USER_DATA_FOLDER` (`localStorage` & session
/// cache) once an exiting `msedgewebview2.exe` releases its singleton pipe; the final two retries
/// isolate into `fallback_folder` if the primary profile directory lock is wedged.
#[cfg(any(not(mobile), test))]
pub(crate) fn webview2_recovery_attempts(
    base_data_dir: &Path,
    fallback_folder: &str,
) -> Vec<(u64, Option<PathBuf>)> {
    let fallback = base_data_dir.join(fallback_folder);
    vec![
        (350, None),
        (800, None),
        (1500, Some(fallback.clone())),
        (3000, Some(fallback)),
    ]
}

#[cfg(not(mobile))]
struct MainWindowBuildGuard;

#[cfg(not(mobile))]
impl Drop for MainWindowBuildGuard {
    fn drop(&mut self) {
        MAIN_WINDOW_BUILDING.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

#[cfg(not(mobile))]
fn try_build_main_window_once<M: tauri::Manager<tauri::Wry>>(
    manager: &M,
    visible: bool,
    custom_data_dir: Option<PathBuf>,
) -> Result<tauri::WebviewWindow, String> {
    if let Some(existing) = manager.get_webview_window("main") {
        attach_window_uipi_file_drop(&existing);
        if visible {
            let _ = existing.show();
            let _ = existing.unminimize();
            let _ = existing.set_focus();
        }
        return Ok(existing);
    }
    if MAIN_WINDOW_BUILDING
        .compare_exchange(
            false,
            true,
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::SeqCst,
        )
        .is_err()
    {
        return Err("main window build already in progress".to_owned());
    }
    let _guard = MainWindowBuildGuard;

    if let Some(existing) = manager.get_webview_window("main") {
        attach_window_uipi_file_drop(&existing);
        if visible {
            let _ = existing.show();
            let _ = existing.unminimize();
            let _ = existing.set_focus();
        }
        return Ok(existing);
    }

    let mut builder = if let Some(cfg) = manager
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == "main")
    {
        WebviewWindowBuilder::from_config(manager, cfg).map_err(|e| e.to_string())?
    } else {
        WebviewWindowBuilder::new(manager, "main", WebviewUrl::App("index.html".into()))
            .title("KuKu Remote")
            .inner_size(1240.0, 780.0)
            .min_inner_size(380.0, 540.0)
            .resizable(true)
    };
    builder = apply_windows_webview2_browser_args(builder)
        .visible(visible)
        .focused(visible);
    if let Some(dir) = custom_data_dir {
        let _ = fs::create_dir_all(&dir);
        builder = builder.data_directory(dir);
    }
    let win = builder.build().map_err(|e| e.to_string())?;
    attach_window_uipi_file_drop(&win);
    if visible {
        let _ = win.show();
        let _ = win.set_focus();
    }
    Ok(win)
}

#[cfg(not(mobile))]
pub(crate) async fn ensure_main_window_async(
    app: AppHandle,
    show_and_focus: bool,
    base_data_dir: PathBuf,
    skip_immediate: bool,
) {
    if let Some(win) = app.get_webview_window("main") {
        if show_and_focus {
            let _ = win.show();
            let _ = win.unminimize();
            let _ = win.set_focus();
        }
        return;
    }
    if !skip_immediate && try_build_main_window_once(&app, show_and_focus, None).is_ok() {
        return;
    }
    for (idx, (delay_ms, custom_dir)) in
        webview2_recovery_attempts(&base_data_dir, "webview2-elevated-fallback")
            .into_iter()
            .enumerate()
    {
        tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
        if let Some(win) = app.get_webview_window("main") {
            if show_and_focus {
                let _ = win.show();
                let _ = win.unminimize();
                let _ = win.set_focus();
            }
            return;
        }
        let using_fallback = custom_dir.is_some();
        match try_build_main_window_once(&app, show_and_focus, custom_dir) {
            Ok(_) => {
                kuku_proto::record_diag(
                    kuku_proto::DiagLevel::Info,
                    "webview2.init",
                    &format!(
                        "main window recovered on retry #{} (fallback_profile={})",
                        idx + 1,
                        using_fallback
                    ),
                );
                return;
            }
            Err(err) => {
                kuku_proto::record_diag(
                    kuku_proto::DiagLevel::Warn,
                    "webview2.init",
                    &format!(
                        "main window retry #{} failed (transient={}, fallback_profile={}): {}",
                        idx + 1,
                        is_transient_webview2_init_error(&err),
                        using_fallback,
                        err
                    ),
                );
            }
        }
    }
}

#[derive(Debug, Default)]
struct StartupCliArgs {
    pkgs: Vec<String>,
    launch: Option<RemoteAppLaunchUri>,
    autostart: bool,
    relaunch_elevated: bool,
    ota_relaunch: bool,
    rolled_back: bool,
    handoff: bool,
    loginwindow_agent: bool,
    portable: bool,
    data_dir: Option<PathBuf>,
    crash_dialog_file: Option<PathBuf>,
}

#[cfg(target_os = "windows")]
static PORTABLE_EPHEMERAL_WV2_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
#[cfg(target_os = "linux")]
static PORTABLE_EPHEMERAL_XDG_CACHE_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
#[cfg(target_os = "linux")]
static PORTABLE_EPHEMERAL_XDG_DATA_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

fn parse_startup_cli() -> StartupCliArgs {
    let args: Vec<String> = std::env::args().skip(1).collect();
    parse_startup_cli_from(&args)
}

fn parse_startup_cli_from(args: &[String]) -> StartupCliArgs {
    let mut parsed = StartupCliArgs::default();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--autostart" || a == "--minimized" {
            parsed.autostart = true;
            i += 1;
        } else if a == "--loginwindow-agent" {
            parsed.autostart = true;
            parsed.loginwindow_agent = true;
            i += 1;
        } else if a == "--relaunch-elevated" {
            parsed.relaunch_elevated = true;
            i += 1;
        } else if a == "--ota-relaunch" {
            parsed.ota_relaunch = true;
            i += 1;
        } else if a == "--rolled-back" {
            parsed.rolled_back = true;
            i += 1;
        } else if a == "--handoff" {
            parsed.handoff = true;
            i += 1;
        } else if a == "--portable" {
            parsed.portable = true;
            i += 1;
        } else if a == "--data-dir" && i + 1 < args.len() {
            if !args[i + 1].trim().is_empty() {
                parsed.data_dir = Some(PathBuf::from(&args[i + 1]));
            }
            i += 2;
        } else if let Some(val) = a.strip_prefix("--data-dir=") {
            if !val.trim().is_empty() {
                parsed.data_dir = Some(PathBuf::from(val));
            }
            i += 1;
        } else if a == "--crash-dialog" && i + 1 < args.len() {
            parsed.crash_dialog_file = Some(PathBuf::from(&args[i + 1]));
            i += 2;
        } else if a == "--launch-uri" && i + 1 < args.len() {
            parsed.launch = RemoteAppLaunchUri::parse(&args[i + 1]);
            i += 2;
        } else if a.starts_with("kukuremote://") {
            parsed.launch = RemoteAppLaunchUri::parse(a);
            i += 1;
        } else if (a.to_ascii_lowercase().ends_with(".apk")
            || a.to_ascii_lowercase().ends_with(".apks"))
            && Path::new(a).is_file()
        {
            parsed.pkgs.push(a.clone());
            i += 1;
        } else {
            i += 1;
        }
    }
    parsed
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    kuku_proto::register_native_build_version(env!("KUKU_NATIVE_BUILD_VERSION"));

    if let Some(code) = kuku_remote_backend::run_early_headless_cli_if_needed() {
        if code != 0 {
            std::process::exit(code);
        }
        return;
    }

    #[cfg(not(mobile))]
    {
        let first_cli_arg = std::env::args().nth(1);
        if matches!(
            first_cli_arg.as_deref(),
            Some(
                "remote"
                    | "mcp"
                    | "login"
                    | "logout"
                    | "bind"
                    | "enroll"
                    | "auth"
                    | "--help"
                    | "-h"
                    | "--version"
                    | "-V"
            )
        ) {
            #[cfg(target_os = "windows")]
            attach_parent_console_on_windows();
            let exit_code = mcp::run_embedded_cli_from_env();
            std::process::exit(exit_code);
        }
    }

    let StartupCliArgs {
        pkgs: cli_pkgs,
        launch: cli_launch,
        autostart: cli_autostart,
        relaunch_elevated: cli_relaunch_elevated,
        ota_relaunch: cli_ota_relaunch,
        rolled_back: _cli_rolled_back,
        handoff: cli_handoff,
        loginwindow_agent: cli_loginwindow_agent,
        portable: cli_portable,
        data_dir: cli_data_dir,
        crash_dialog_file: cli_crash_dialog,
    } = parse_startup_cli();
    #[cfg(not(mobile))]
    {
        let _portable_resolved = kuku_remote::portable::init_portable_runtime(
            cli_data_dir.as_deref(),
            cli_portable,
            false,
        );
        if let Some(err) = kuku_remote::portable::portable_fatal_abort_error() {
            eprintln!("ERROR: {err}");
            std::process::exit(2);
        }
    }
    #[cfg(mobile)]
    let _ = (&cli_portable, &cli_data_dir);

    #[cfg(not(mobile))]
    if std::env::args().skip(1).any(|a| a == "--mcp") {
        mcp::run_mcp_stdio_bridge(&resolve_remote_data_dir());
        return;
    }
    let is_crash_dialog = cli_crash_dialog.is_some();
    if let Some(ref f) = cli_crash_dialog {
        let _ = EXPLICIT_CRASH_DIALOG_FILE.set(f.clone());
        CRASH_DIALOG_ONLY_MODE.store(true, std::sync::atomic::Ordering::SeqCst);
        desktop_tray::mark_quitting();
    }

    #[cfg(target_os = "windows")]
    if cli_loginwindow_agent {
        desktop_host::init_process_dpi_awareness();
        win_service::run_headless_loginwindow_agent();
        return;
    }

    desktop_host::init_process_dpi_awareness();
    #[cfg(any(not(mobile), feature = "role-agent"))]
    let boot_data_dir = resolve_remote_data_dir();
    #[cfg(not(mobile))]
    if !is_crash_dialog
        && !cli_loginwindow_agent
        && matches!(
            kuku_remote_backend::ota_rollback::run_stage0_ota_boot_gate(&boot_data_dir),
            kuku_remote_backend::ota_rollback::Stage0BootAction::ExitAfterRollback
        )
    {
        return;
    }
    let has_pending_handoff_file = {
        #[cfg(feature = "role-agent")]
        {
            agent_host::LocalAgentHostBackend::has_pending_startup_handoff_file(&boot_data_dir)
        }
        #[cfg(not(feature = "role-agent"))]
        {
            false
        }
    };
    let is_fast_handoff_boot = cli_handoff || has_pending_handoff_file;
    if (cli_relaunch_elevated || cli_ota_relaunch) && !is_fast_handoff_boot {
        // Give the non-elevated instance time to release its KRP socket and WebView2 profile lock.
        std::thread::sleep(std::time::Duration::from_millis(650));
    }
    #[cfg(target_os = "windows")]
    if !is_crash_dialog
        && !kuku_remote::portable::is_portable_mode()
        && (!is_fast_handoff_boot
            || Path::new(r"C:\Users\Public\KuKuRemote\prelogin_listening.flag").exists())
    {
        win_service::notify_prelogin_agent_yield_on_windows();
    }
    #[cfg(not(mobile))]
    {
        #[cfg(target_os = "linux")]
        {
            if kuku_remote::portable::is_portable_mode() {
                let ts = kuku_remote::now_epoch_ms();
                let pid = std::process::id();
                let ephemeral_cache =
                    std::env::temp_dir().join(format!("kuku-xdg-cache-{pid}-{ts}"));
                let ephemeral_data =
                    std::env::temp_dir().join(format!("kuku-xdg-data-{pid}-{ts}"));
                let _ = fs::create_dir_all(&ephemeral_cache);
                let _ = fs::create_dir_all(&ephemeral_data);
                let _ = PORTABLE_EPHEMERAL_XDG_CACHE_DIR.set(ephemeral_cache.clone());
                let _ = PORTABLE_EPHEMERAL_XDG_DATA_DIR.set(ephemeral_data.clone());
                // SAFETY: Executed single-threaded before GTK / WebKitGTK / Tokio initialization.
                // `XDG_CONFIG_HOME` is deliberately untouched; `resolve_remote_data_dir()` is
                // already pinned by `init_portable_runtime(...)`.
                unsafe {
                    std::env::set_var("XDG_CACHE_HOME", &ephemeral_cache);
                    std::env::set_var("XDG_DATA_HOME", &ephemeral_data);
                }
            }
            let allow_dmabuf = std::env::var("KUKU_ALLOW_WEBKIT_DMABUF")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
            if !allow_dmabuf && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
                let is_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some()
                    || std::env::var("XDG_SESSION_TYPE")
                        .map(|s| s.eq_ignore_ascii_case("wayland"))
                        .unwrap_or(false);
                let has_nvidia = Path::new("/sys/module/nvidia").exists()
                    || Path::new("/proc/driver/nvidia/version").exists();
                if is_wayland || has_nvidia {
                    // SAFETY: Single-threaded before GTK / WebKitGTK / Tokio initialization.
                    unsafe {
                        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
                    }
                }
            }
        }
        #[cfg(target_os = "windows")]
        {
            if std::env::var_os("WEBVIEW2_USER_DATA_FOLDER").is_none() {
                let wv2_dir = if kuku_remote::portable::is_portable_mode() {
                    let ephemeral = std::env::temp_dir().join(format!(
                        "kuku-wv2-{}-{}",
                        std::process::id(),
                        kuku_remote::now_epoch_ms()
                    ));
                    let _ = fs::create_dir_all(&ephemeral);
                    let _ = PORTABLE_EPHEMERAL_WV2_DIR.set(ephemeral.clone());
                    ephemeral
                } else {
                    let folder_name = if is_crash_dialog {
                        "webview2-crash-dialog"
                    } else {
                        "webview2-elevated"
                    };
                    let dir = boot_data_dir.join(folder_name);
                    let _ = fs::create_dir_all(&dir);
                    dir
                };
                // SAFETY: Executed single-threaded before Tauri/Tokio runtime threads spawn.
                unsafe {
                    std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", &wv2_dir);
                }
            }
            // Keep Windows DWM + Edge WebView2 native window occlusion (`CalculateNativeWinOcclusion`),
            // renderer backgrounding, and occluded-window backgrounding enabled so any covered or
            // minimized window (e.g. `main` sitting behind `remote-vm-*`) automatically enters
            // Chromium EcoQoS / background mode while visible foreground windows run at 60–144fps.
            let enable_dcomp = std::env::var("KUKU_ENABLE_DIRECT_COMPOSITION")
                .ok()
                .is_some_and(|v| {
                    let trimmed = v.trim();
                    trimmed == "1" || trimmed.eq_ignore_ascii_case("true")
                });
            let existing_args = std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").ok();
            let merged_args =
                build_windows_webview2_browser_args(existing_args.as_deref(), enable_dcomp);
            // SAFETY: Executed single-threaded before Tauri/Tokio runtime threads spawn.
            unsafe {
                std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", merged_args);
            }
        }
        if !is_crash_dialog {
            let allow_multi = cli_launch.as_ref().is_some_and(|l| l.standalone);
            if !desktop_host::try_acquire_single_instance_or_signal_existing(
                &boot_data_dir,
                allow_multi,
            ) {
                if cli_launch.is_some() || !cli_pkgs.is_empty() {
                    let payload = serde_json::json!({
                        "launch": cli_launch,
                        "packages": cli_pkgs,
                    });
                    if let Ok(bytes) = serde_json::to_vec(&payload) {
                        let _ = fs::write(boot_data_dir.join("wake_args.json"), bytes);
                    }
                    let _ = fs::write(boot_data_dir.join("wake.signal"), b"wake");
                }
                return;
            }
            if !cli_loginwindow_agent {
                ota_updater::init_hot_ui_on_startup(&boot_data_dir);
                let disp_ver = kuku_proto::app_display_version();
                kuku_proto::init_diagnostic_logger(
                    "kuku-remote",
                    &disp_ver,
                    &boot_data_dir,
                );
                let crash_dir = kuku_proto::init_in_process_crash_hooks(
                    "kuku-remote",
                    &disp_ver,
                    &boot_data_dir,
                );
                #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
                kuku_proto::spawn_detached_crash_watchdog(&crash_dir);
                let lan_ips = kuku_remote::discovery::detect_local_lan_ips(kuku_proto::DEFAULT_KRP_PORT);
                let tun_active = kuku_remote::discovery::is_any_tun_adapter_active();
                let phys_egress = kuku_remote::discovery::find_primary_physical_egress_v4_if_tun_active();
                let phys_egress_v6 = kuku_remote::discovery::find_primary_physical_egress_v6_if_tun_active();
                kuku_proto::record_diag(
                    kuku_proto::DiagLevel::Info,
                    "net.env",
                    &format!(
                        "flavor={:?} lan_ips={:?} tun_active={} phys_egress={:?} phys_egress_v6={:?}",
                        active_apk_flavor(),
                        lan_ips,
                        tun_active,
                        phys_egress,
                        phys_egress_v6
                    ),
                );
                #[cfg(target_os = "windows")]
                kuku_proto::record_diag(
                    kuku_proto::DiagLevel::Info,
                    "webview2.init",
                    &format!(
                        "programmatic_additional_browser_args={WINDOWS_WV2_DEFAULT_BROWSER_ARGS}"
                    ),
                );
                #[cfg(target_os = "windows")]
                {
                    let svc_boot_dir = boot_data_dir.clone();
                    let _ = kuku_remote_backend::thread_guard::spawn_guarded_once(
                        "win-uac-svc-ensure",
                        move || {
                            win_service::ensure_windows_uac_service_installed_and_running(Some(
                                &svc_boot_dir,
                            ));
                        },
                    );
                }
            }
        }
    }
    kuku_remote_backend::register_runtime_handle(tauri::async_runtime::handle().inner().clone());
    let builder = tauri::Builder::default();
    #[cfg(not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    )))]
    let builder = builder.register_uri_scheme_protocol("kukuota", |ctx, request| {
        use tauri::Manager;
        let dir = ctx
            .app_handle()
            .try_state::<RemoteAppState>()
            .map(|st| st.data_dir.clone())
            .unwrap_or_else(resolve_remote_data_dir);
        handle_kukuota_uri_request(&dir, request)
    });
    #[cfg(all(target_os = "android", feature = "role-agent"))]
    let builder = builder.plugin(init_android_agent_plugin());
    #[cfg(all(target_os = "android", feature = "role-controller"))]
    let builder = builder.plugin(init_android_controller_plugin());

    let app = builder
        .on_window_event(|window, event| {
            #[cfg(not(mobile))]
            match event {
                tauri::WindowEvent::Focused(true) => {
                    if window.label() != desktop_tray::HOST_GUARD_WINDOW_LABEL {
                        crate::system_key_hook::on_window_focused(window.label());
                    }
                    if is_stage_remote_window_label(window.label())
                        && let Some(st) = window.app_handle().try_state::<RemoteAppState>()
                        && let Ok(mut wins) = st.standalone_windows.lock()
                        && let Some(entry) = wins.get_mut(window.label())
                    {
                        entry.last_focused_seq = next_window_focus_seq();
                    }
                }
                tauri::WindowEvent::Focused(false) => {
                    if window.label() != desktop_tray::HOST_GUARD_WINDOW_LABEL
                        && crate::pointer_lock::is_pointer_locked()
                    {
                        crate::pointer_lock::restore_pointer_lock_unconditional();
                    }
                }
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    if window.label() != desktop_tray::HOST_GUARD_WINDOW_LABEL {
                        crate::pointer_lock::restore_pointer_lock_unconditional();
                        crate::system_key_hook::clear_window_capture(window.label());
                        #[cfg(target_os = "macos")]
                        macos_clear_borderless_fullscreen(window);
                    }
                    if !desktop_tray::is_quitting() {
                        if window.label() == desktop_tray::HOST_GUARD_WINDOW_LABEL {
                            api.prevent_close();
                            let _ = window.hide();
                            return;
                        }
                        if window.label() == "main" {
                            let app_handle = window.app_handle();
                            let has_active_stage_windows = app_handle
                                .try_state::<RemoteAppState>()
                                .and_then(|st| {
                                    let mut map = st.standalone_windows.lock().ok()?;
                                    map.retain(|lbl, e| {
                                        e.building || app_handle.get_webview_window(lbl).is_some()
                                    });
                                    Some(map.values().any(|e| !e.tabs.is_empty()))
                                })
                                .unwrap_or(false);
                            let has_tray = app_handle
                                .tray_by_id(desktop_tray::MAIN_TRAY_ID)
                                .is_some();
                            let should_hide_to_tray = has_tray
                                && app_handle
                                    .try_state::<RemoteAppState>()
                                    .map(|st| {
                                        #[cfg(feature = "role-agent")]
                                        {
                                            st.agent_backend.close_to_tray()
                                        }
                                        #[cfg(not(feature = "role-agent"))]
                                        {
                                            let _ = st;
                                            true
                                        }
                                    })
                                    .unwrap_or(true);
                            if has_active_stage_windows || should_hide_to_tray {
                                api.prevent_close();
                                if let Some(st) = app_handle.try_state::<RemoteAppState>() {
                                    st.detach_window_display_slots_async("main");
                                    if st.clear_window_stream("main", None).is_some() {
                                        let _ = app_handle.emit("navigate-main-section", "devices");
                                    }
                                }
                                let _ = window.hide();
                                let _ = app_handle.emit(
                                    "main-window-visibility-changed",
                                    serde_json::json!({ "visible": false }),
                                );
                                if has_active_stage_windows {
                                    focus_most_recent_stage_window(app_handle);
                                }
                            } else {
                                desktop_tray::mark_quitting();
                                if let Some(st) = app_handle.try_state::<RemoteAppState>() {
                                    if !kuku_remote::portable::is_read_only_portable() {
                                        kuku_proto::mark_clean_process_exit(&st.data_dir);
                                    }
                                    kuku_remote_backend::piv_auth::lock_and_zeroize(
                                        &st,
                                        "process_exit",
                                    );
                                }
                                app_handle.exit(0);
                            }
                            return;
                        }
                        if is_standalone_remote_window_label(window.label()) {
                            #[cfg(target_os = "macos")]
                            if let Some(wv) = window.app_handle().get_webview_window(window.label())
                                && wv.is_fullscreen().unwrap_or(false) {
                                    api.prevent_close();
                                    on_standalone_remote_window_closed(
                                        window.app_handle(),
                                        window.label(),
                                    );
                                    safely_close_webview_window(wv);
                                    return;
                                }
                            on_standalone_remote_window_closed(window.app_handle(), window.label());
                        }
                    }
                }
                tauri::WindowEvent::Destroyed => {
                    #[cfg(target_os = "windows")]
                    if let Ok(hwnd) = window.hwnd()
                        && let Ok(mut set) = WIRED_UIPI_HWNDS.lock()
                    {
                        set.remove(&(hwnd.0 as isize));
                    }
                    if window.label() != desktop_tray::HOST_GUARD_WINDOW_LABEL {
                        crate::pointer_lock::restore_pointer_lock_unconditional();
                        crate::system_key_hook::clear_window_capture(window.label());
                        #[cfg(target_os = "macos")]
                        macos_clear_borderless_fullscreen(window);
                    }
                    if window.label() == "crash-dialog" {
                        window.app_handle().exit(0);
                    } else if is_standalone_remote_window_label(window.label()) {
                        on_standalone_remote_window_closed(window.app_handle(), window.label());
                    } else if window.label() == "main"
                        && let Some(st) = window.app_handle().try_state::<RemoteAppState>()
                    {
                        st.detach_window_display_slots_async("main");
                        st.clear_window_stream("main", None);
                    }
                }
                tauri::WindowEvent::DragDrop(drop_event) => {
                    let payload = match drop_event {
                        tauri::DragDropEvent::Enter { paths, position } => Some(serde_json::json!({
                            "kind": "enter",
                            "paths": paths.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<String>>(),
                            "x": position.x,
                            "y": position.y,
                        })),
                        tauri::DragDropEvent::Over { position } => Some(serde_json::json!({
                            "kind": "over",
                            "paths": Vec::<String>::new(),
                            "x": position.x,
                            "y": position.y,
                        })),
                        tauri::DragDropEvent::Drop { paths, position } => {
                            let paths_vec: Vec<String> = paths
                                .iter()
                                .map(|p| p.to_string_lossy().into_owned())
                                .collect();
                            if should_emit_deduped_file_drop(window.label(), &paths_vec) {
                                Some(serde_json::json!({
                                    "kind": "drop",
                                    "paths": paths_vec,
                                    "x": position.x,
                                    "y": position.y,
                                }))
                            } else {
                                None
                            }
                        }
                        tauri::DragDropEvent::Leave => Some(serde_json::json!({
                            "kind": "leave",
                            "paths": Vec::<String>::new(),
                            "x": 0.0_f64,
                            "y": 0.0_f64,
                        })),
                        _ => None,
                    };
                    if let Some(payload) = payload {
                        let _ = window.emit_to(window.label(), "kuku://native-drag-drop", payload);
                    }
                }
                _ => {}
            }
            #[cfg(mobile)]
            let _ = (window, event);
        })
        .setup(move |app| {
            #[cfg(mobile)]
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| resolve_remote_data_dir());
            #[cfg(not(mobile))]
            let data_dir = resolve_remote_data_dir();

            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            crate::desktop_host::startup_recover_host_cursor_cloak();

            #[cfg(target_os = "ios")]
            {
                unsafe extern "C" {
                    fn kuku_ios_configure_audio_session();
                }
                unsafe {
                    kuku_ios_configure_audio_session();
                }
            }
            #[cfg(mobile)]
            {
                ota_updater::init_hot_ui_on_startup(&data_dir);
                let disp_ver = kuku_proto::app_display_version();
                kuku_proto::init_diagnostic_logger(
                    "kuku-remote",
                    &disp_ver,
                    &data_dir,
                );
                let lan_ips = kuku_remote::discovery::detect_local_lan_ips(kuku_proto::DEFAULT_KRP_PORT);
                let tun_active = kuku_remote::discovery::is_any_tun_adapter_active();
                let phys_egress = kuku_remote::discovery::find_primary_physical_egress_v4_if_tun_active();
                let phys_egress_v6 = kuku_remote::discovery::find_primary_physical_egress_v6_if_tun_active();
                kuku_proto::record_diag(
                    kuku_proto::DiagLevel::Info,
                    "net.env",
                    &format!(
                        "flavor={:?} lan_ips={:?} tun_active={} phys_egress={:?} phys_egress_v6={:?}",
                        active_apk_flavor(),
                        lan_ips,
                        tun_active,
                        phys_egress,
                        phys_egress_v6
                    ),
                );
                let _ = kuku_proto::init_in_process_crash_hooks(
                    "kuku-remote",
                    &disp_ver,
                    &data_dir,
                );
            }

            let state = RemoteAppState::with_data_dir(data_dir);
            mcp::sync_mcp_gateway_enabled_from_disk(&state.data_dir);
            let tauri_ui_port: Arc<dyn ui_port::UiPort> = Arc::new(TauriUiPort {
                app: app.handle().clone(),
            });
            state.set_ui_port(Arc::clone(&tauri_ui_port));
            commands::apply_effective_cloud_base_url(&state);
            if is_crash_dialog {
                #[cfg(not(mobile))]
                let (win_title, crash_url, crash_base_dir) = {
                    let ui_prefs = load_ui_preferences(&state.data_dir);
                    let fallback_locale = kuku_proto::load_pending_crash_report(
                        explicit_crash_dialog_file().as_deref(),
                        &state.data_dir,
                    )
                    .and_then(|r| r.env_preview.locale);
                    let resolved_lang = ui_prefs
                        .language
                        .or(fallback_locale)
                        .and_then(|s| sanitize_pref_token(&s))
                        .unwrap_or_else(|| "en-US".to_owned());
                    let resolved_theme = ui_prefs
                        .theme
                        .and_then(|s| sanitize_pref_token(&s))
                        .unwrap_or_else(|| "light".to_owned());
                    let title = if resolved_lang.to_ascii_lowercase().starts_with("zh") {
                        "KuKu 远程 · 崩溃诊断与匿名上报".to_owned()
                    } else {
                        "KuKu Remote · Crash Guard & Anonymous Report".to_owned()
                    };
                    let url = format!(
                        "index.html?view=crash&lang={resolved_lang}&theme={resolved_theme}"
                    );
                    (title, url, state.data_dir.clone())
                };
                app.manage(state);
                #[cfg(not(mobile))]
                {
                    if let Some(main_win) = app.get_webview_window("main") {
                        let _ = main_win.hide();
                    }
                    let first_try = apply_windows_webview2_browser_args(
                        WebviewWindowBuilder::new(
                            app,
                            "crash-dialog",
                            WebviewUrl::App(crash_url.clone().into()),
                        )
                        .title(&win_title)
                        .inner_size(560.0, 620.0)
                        .min_inner_size(480.0, 520.0)
                        .center()
                        .always_on_top(true)
                        .focused(true),
                    )
                    .build();
                    if first_try.is_err() {
                        let retry_app = app.handle().clone();
                        tauri::async_runtime::spawn(async move {
                            for (delay_ms, custom_dir) in webview2_recovery_attempts(
                                &crash_base_dir,
                                "webview2-crash-dialog-fallback",
                            ) {
                                tokio::time::sleep(std::time::Duration::from_millis(delay_ms))
                                    .await;
                                if retry_app.get_webview_window("crash-dialog").is_some() {
                                    return;
                                }
                                let mut b = apply_windows_webview2_browser_args(
                                    WebviewWindowBuilder::new(
                                        &retry_app,
                                        "crash-dialog",
                                        WebviewUrl::App(crash_url.clone().into()),
                                    )
                                    .title(&win_title)
                                    .inner_size(560.0, 620.0)
                                    .min_inner_size(480.0, 520.0)
                                    .center()
                                    .always_on_top(true)
                                    .focused(true),
                                );
                                if let Some(dir) = custom_dir {
                                    let _ = fs::create_dir_all(&dir);
                                    b = b.data_directory(dir);
                                }
                                if b.build().is_ok() {
                                    return;
                                }
                            }
                            retry_app.exit(0);
                        });
                    }
                }
                return Ok(());
            }
            #[cfg(feature = "role-agent")]
            let lan_only_boot = state.agent_backend.is_lan_only_mode();
            #[cfg(not(feature = "role-agent"))]
            let lan_only_boot = false;
            if !lan_only_boot {
                let boot_cloud_url = state
                    .account
                    .read()
                    .ok()
                    .and_then(|a| a.cloud_url.clone())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| kuku_proto::DEFAULT_OFFICIAL_CLOUD_URL.to_owned());
                let ota_prefetch_dir = state.data_dir.clone();
                let ota_prefetch_url = commands::official_update_cloud_base_url(&state);
                ota_updater::spawn_background_ui_ota_prefetch(
                    ota_prefetch_dir,
                    ota_prefetch_url,
                    commands::current_update_platform_slot(),
                );
                tauri::async_runtime::spawn(async move {
                    let _ = kuku_remote::refresh_network_profile_from_cloud(&boot_cloud_url).await;
                    #[cfg(target_os = "windows")]
                    if !kuku_remote::portable::is_portable_mode()
                        && crate::autostart::is_autostart_enabled()
                    {
                        let _ = crate::autostart::set_autostart_enabled(true);
                    }
                });
            } else {
                #[cfg(target_os = "windows")]
                tauri::async_runtime::spawn(async move {
                    if !kuku_remote::portable::is_portable_mode()
                        && crate::autostart::is_autostart_enabled()
                    {
                        let _ = crate::autostart::set_autostart_enabled(true);
                    }
                });
            }
            let ws_port = frame_ws::spawn_frame_ws_server(
                Arc::clone(&state.clients),
                state.frame_ws_tickets.clone(),
            );
            state
                .frame_ws_port
                .store(ws_port, std::sync::atomic::Ordering::SeqCst);
            let auth_pending_app = app.handle().clone();
            kuku_remote::set_auth_pending_notifier(Arc::new(move |notice| {
                if notice.attempt_id.starts_with("mcp-nowait-") {
                    if !notice.credential_accepted && !notice.manual_approval_active {
                        let _ = kuku_remote::cancel_pending_auth(
                            Some(&notice.attempt_id),
                            Some(&notice.host_id),
                        );
                    }
                    return;
                }
                let _ = auth_pending_app.emit("remote-auth-pending", &notice);
            }));
            #[cfg(feature = "role-agent")]
            state.agent_backend.attach_ui_port(tauri_ui_port);

            if !cli_pkgs.is_empty()
                && let Ok(mut q) = state.pending_packages.lock() {
                    q.extend(cli_pkgs);
                }
            #[cfg(not(mobile))]
            let mut hide_main_on_boot = false;
            #[cfg(not(mobile))]
            let fallback_main_data_dir = state.data_dir.clone();
            #[cfg(not(mobile))]
            let health_data_dir = state.data_dir.clone();
            if let Some(req) = cli_launch {
                if req.standalone {
                    #[cfg(not(mobile))]
                    {
                        hide_main_on_boot = true;
                        if let Some(main_win) = app.get_webview_window("main") {
                            let _ = main_win.hide();
                        }
                    }
                    let h = app.handle().clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = spawn_standalone_remote_window(&h, &req);
                    });
                } else if let Ok(mut slot) = state.pending_launch.lock() {
                    *slot = Some(req);
                }
            } else if cli_autostart {
                #[cfg(not(mobile))]
                {
                    #[cfg(feature = "role-agent")]
                    let hide_on_boot =
                        cli_loginwindow_agent || state.agent_backend.silent_autostart();
                    #[cfg(not(feature = "role-agent"))]
                    let hide_on_boot = true;
                    if hide_on_boot {
                        hide_main_on_boot = true;
                        if let Some(main_win) = app.get_webview_window("main") {
                            let _ = main_win.hide();
                        }
                    }
                }
                #[cfg(mobile)]
                let _ = (cli_autostart, cli_loginwindow_agent);
            }
            app.manage(state);
            // Bind KRP 17582 and `/v1/signal` BEFORE initializing MCP HTTP, tray, or heavy WebView2
            // windows so `--handoff` restarts reach session readiness in <250ms.
            if let Some(st) = app.try_state::<RemoteAppState>() {
                if cli_loginwindow_agent {
                    commands::force_start_loginwindow_hosting(&st);
                } else if kuku_remote::portable::portable_allow_host_mode() {
                    commands::try_auto_restore_agent_hosting(&st);
                }
            }
            #[cfg(not(mobile))]
            if !cli_loginwindow_agent
                && !kuku_remote::portable::is_portable_mode()
                && let Some(st) = app.try_state::<RemoteAppState>() {
                    let eng = mcp::create_gui_mcp_engine(app.handle().clone());
                    let mcp_port = mcp::spawn_mcp_http_server(
                        Arc::clone(&eng),
                        &st.data_dir,
                        kuku_remote::DEFAULT_REMOTE_MCP_PORT,
                    );
                    st.mcp_http_port
                        .store(mcp_port, std::sync::atomic::Ordering::SeqCst);
                    if let Ok(mut g) = st.mcp_engine.lock() {
                        *g = Some(eng);
                    }
                }
            if !cli_loginwindow_agent {
                desktop_tray::setup_desktop_tray(app.handle());
                desktop_tray::refresh_desktop_tray_and_guard(app.handle());
                if let Some(st) = app.try_state::<RemoteAppState>() {
                    let boot_prefs = st
                        .ui_preferences
                        .read()
                        .map(|g| g.clone())
                        .unwrap_or_else(|_| load_ui_preferences(&st.data_dir));
                    boss_key::init(app.handle(), &boot_prefs);
                }
            }
            #[cfg(not(mobile))]
            if !cli_loginwindow_agent {
                if let Some(existing_main) = app.get_webview_window("main") {
                    attach_window_uipi_file_drop(&existing_main);
                } else {
                    let show_main = !hide_main_on_boot;
                    if let Err(err) = try_build_main_window_once(app, show_main, None) {
                        kuku_proto::record_diag(
                            kuku_proto::DiagLevel::Warn,
                            "webview2.init",
                            &format!(
                                "initial main window creation deferred (transient={}, show={}): {}",
                                is_transient_webview2_init_error(&err),
                                show_main,
                                err
                            ),
                        );
                        tauri::async_runtime::spawn(ensure_main_window_async(
                            app.handle().clone(),
                            show_main,
                            fallback_main_data_dir,
                            true,
                        ));
                    }
                }
            }
            #[cfg(target_os = "ios")]
            {
                unsafe extern "C" {
                    fn kuku_ios_init_clipboard_observer();
                }
                unsafe {
                    kuku_ios_init_clipboard_observer();
                }
            }
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            {
                desktop_host::tick_clipboard_timestamp_watcher();
                tauri::async_runtime::spawn(async move {
                    loop {
                        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                        desktop_host::tick_clipboard_timestamp_watcher();
                    }
                });
            }
            let watcher_app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut tick: u32 = 0;
                let mut cloud_nodes_cursor = commands::CloudNodesWatchCursor::default();
                let mut last_feedback_rev: u64 = 0;
                let mut client_name_revs: std::collections::HashMap<String, u64> =
                    std::collections::HashMap::new();
                loop {
                    tokio::time::sleep(std::time::Duration::from_millis(2_000)).await;
                    tick = tick.wrapping_add(1);
                    if let Some(st) = watcher_app.try_state::<RemoteAppState>() {
                        commands::evict_kicked_remote_hosts(&st, &watcher_app);
                        if let Some(updated_acc) = commands::sync_account_from_cloud_handle(&st) {
                            let _ = watcher_app.emit("account-profile-updated", &updated_acc);
                        }
                        if let Some(fb_ev) =
                            commands::poll_feedback_update_from_cloud_handle(&st, &mut last_feedback_rev)
                        {
                            let _ = watcher_app.emit("feedback-updated", &fb_ev);
                        }
                        let (nodes_opt, hosts_changed) = commands::sync_remote_host_identities_tick(
                            &st,
                            &mut cloud_nodes_cursor,
                            &mut client_name_revs,
                        );
                        if let Some(updated_nodes) = nodes_opt {
                            let _ = watcher_app.emit("cloud-nodes-updated", &updated_nodes);
                        }
                        if hosts_changed {
                            let _ = watcher_app.emit("connected-hosts-updated", ());
                        }
                        let wake_file = st.data_dir.join("wake.signal");
                        if wake_file.exists() {
                            let _ = fs::remove_file(&wake_file);
                            let wake_args_file = st.data_dir.join("wake_args.json");
                            if let Ok(raw) = fs::read_to_string(&wake_args_file) {
                                let _ = fs::remove_file(&wake_args_file);
                                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                                    if let Some(launch_val) = v.get("launch")
                                        && let Ok(req) = serde_json::from_value::<RemoteAppLaunchUri>(
                                            launch_val.clone(),
                                        )
                                    {
                                        if req.standalone {
                                            let _ = spawn_standalone_remote_window(
                                                &watcher_app,
                                                &req,
                                            );
                                        } else {
                                            if let Ok(mut slot) = st.pending_launch.lock() {
                                                *slot = Some(req.clone());
                                            }
                                            let _ = watcher_app.emit("remote-launch-uri", &req);
                                        }
                                    }
                                    if let Some(pkgs) = v.get("packages").and_then(|p| p.as_array())
                                    {
                                        for item in pkgs {
                                            if let Some(p) = item.as_str() {
                                                if let Ok(mut q) = st.pending_packages.lock() {
                                                    q.push(p.to_owned());
                                                }
                                                let _ = watcher_app.emit(
                                                    "remote-package-opened",
                                                    p.to_owned(),
                                                );
                                            }
                                        }
                                    }
                                }
                            }
                            if boss_key::is_boss_hidden() {
                                let app_for_main = watcher_app.clone();
                                let _ = watcher_app.run_on_main_thread(move || {
                                    boss_key::exit_boss_mode(&app_for_main);
                                });
                            } else {
                                desktop_tray::show_main_window(&watcher_app, None);
                            }
                        }
                    }
                    if tick.is_multiple_of(4) {
                        #[cfg(target_os = "macos")]
                        {
                            let has_live_controller = watcher_app
                                .try_state::<RemoteAppState>()
                                .and_then(|st| {
                                    st.clients
                                        .lock()
                                        .ok()
                                        .map(|g| g.values().any(|c| c.is_connected()))
                                })
                                .unwrap_or(false);
                            desktop_host::sync_controller_app_nap_keepawake(has_live_controller);
                        }
                        let expired = watcher_app
                            .try_state::<RemoteAppState>()
                            .and_then(|st| {
                                st.cloud_handle
                                    .lock()
                                    .ok()
                                    .and_then(|g| g.as_ref().map(|h| h.is_auth_expired()))
                            })
                            .unwrap_or(false);
                        if expired {
                            if let Some(st) = watcher_app.try_state::<RemoteAppState>() {
                                commands::force_sign_out_state(&st, "cloud_remote_signout");
                            }
                            let _ = watcher_app.emit(
                                "account-remotely-signed-out",
                                serde_json::json!({ "by": "cloud" }),
                            );
                        }
                    }
                }
            });
            #[cfg(not(mobile))]
            {
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(6)).await;
                    kuku_remote_backend::ota_rollback::confirm_app_boot_healthy(&health_data_dir);
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_build_flavor_info,
            commands::set_local_device_name,
            commands::get_account_session,
            commands::sign_in_pioneer_account,
            commands::list_control_oauth_providers,
            commands::start_control_app_sso_login,
            commands::poll_control_app_sso_login,
            commands::cancel_control_app_sso_login,
            commands::start_desktop_qr_login,
            commands::poll_desktop_qr_login,
            commands::scan_qr_login_uri,
            commands::confirm_qr_login_uri,
            commands::create_device_enroll_token,
            commands::expire_temporary_session,
            commands::remote_sign_out_desktop_device,
            commands::refresh_cloud_session,
            commands::update_account_profile,
            commands::change_cloud_password,
            commands::request_cloud_password_reset,
            commands::confirm_cloud_password_reset,
            commands::fetch_app_changelogs,
            commands::submit_app_feedback,
            commands::lookup_app_feedback_tickets,
            commands::followup_app_feedback,
            commands::get_pending_crash_report,
            commands::submit_anonymous_crash_report,
            commands::dismiss_pending_crash_report,
            commands::record_frontend_fatal_error,
            commands::get_diagnostic_log_snapshot,
            commands::record_diagnostic_event,
            commands::clear_diagnostic_logs,
            commands::get_ui_preferences,
            commands::sync_ui_preferences,
            commands::get_boss_key_status,
            commands::set_boss_key_recording,
            commands::trigger_boss_key,
            commands::update_p2p_port_settings,
            commands::get_network_proxy_settings,
            commands::set_network_proxy_settings,
            commands::test_network_proxy,
            commands::delete_cloud_account,
            commands::sign_out_account,
            commands::list_cloud_mesh_nodes,
            commands::refresh_cloud_policy,
            commands::connect_cloud_relay_node,
            commands::list_official_relay_nodes,
            commands::list_self_hosted_relays,
            commands::add_self_hosted_relay,
            commands::update_self_hosted_relay,
            commands::update_self_hosted_relay_link_mode,
            commands::replace_self_hosted_relays,
            commands::export_self_hosted_relay_code,
            commands::import_self_hosted_relay_code,
            commands::get_relay_sync_passphrase,
            commands::set_relay_sync_passphrase,
            commands::remove_self_hosted_relay,
            commands::connect_self_hosted_room_node,
            commands::get_private_cloud_config,
            commands::set_private_cloud_config,
            commands::clear_private_cloud_config,
            commands::list_private_cloud_peers,
            commands::connect_private_cloud_peer_id,
            commands::smart_connect_mesh_node,
            commands::reset_remote_network_stack,
            commands::get_dynamic_network_profile,
            commands::sync_dynamic_network_profile,
            commands::list_saved_bookmarks,
            commands::remove_saved_bookmark,
            commands::reset_host_trust,
            commands::scan_lan_hosts,
            commands::connect_remote_host,
            commands::disconnect_remote_host,
            commands::list_connected_hosts,
            commands::refresh_host_targets,
            commands::control_remote_target,
            commands::subscribe_remote_stream,
            commands::unsubscribe_remote_stream,
            commands::reconnect_host_via_relay,
            commands::handoff_reconnect_host,
            commands::try_silent_upgrade_connection,
            commands::request_remote_keyframe,
            commands::send_remote_video_ack,
            commands::get_remote_frame_ws_port,
            commands::issue_remote_frame_ws_ticket,
            commands::poll_remote_frame,
            commands::list_remote_terminals,
            commands::check_remote_terminal_environment,
            commands::verify_remote_terminal_access,
            commands::open_remote_local_terminal_co_view,
            commands::open_remote_terminal,
            commands::attach_remote_terminal,
            commands::detach_remote_terminal,
            commands::rename_remote_terminal,
            commands::close_remote_terminal,
            commands::write_remote_terminal,
            commands::resize_remote_terminal,
            commands::signal_remote_terminal,
            commands::poll_remote_terminal_output,
            commands::exec_remote_command,
            commands::get_remote_system_telemetry,
            commands::bridge_remote_oauth_callback,
            commands::paste_image_to_remote_terminal,
            commands::set_agent_terminal_and_mcp_options,
            commands::host_power_control,
            commands::wake_remote_device,
            commands::inspect_local_wol_readiness,
            commands::apply_local_wol_os_setup,
            commands::verify_local_wol_availability,
            commands::set_agent_wol_config,
            commands::trigger_custom_power_webhook,
            commands::list_port_mapping_rules,
            commands::upsert_port_mapping_rule,
            commands::delete_port_mapping_rule,
            commands::toggle_port_mapping_rule,
            commands::reorder_port_mapping_rules,
            commands::probe_port_mapping_target,
            commands::pick_free_local_port,
            commands::reconcile_host_port_mappings,
            commands::merge_port_mapping_rules_from_cloud,
            commands::export_port_mapping_sync_snapshot,
            commands::list_ephemeral_tunnels,
            commands::close_ephemeral_tunnel,
            commands::set_agent_port_mapping_options,
            mcp::get_mcp_gateway_status,
            mcp::set_mcp_gateway_enabled,
            mcp::get_mcp_control_states,
            mcp::set_mcp_allow_operate,
            mcp::set_mcp_human_pause,
            commands::get_mcp_audit_recent,
            commands::send_remote_multitouch,
            commands::send_remote_pointer,
            commands::send_remote_wheel,
            commands::send_remote_trackpad_gesture,
            commands::send_remote_gamepad,
            commands::set_remote_stream_quality,
            commands::list_remote_display_modes,
            commands::set_remote_display_resolution,
            commands::create_remote_virtual_display,
            commands::remove_remote_virtual_display,
            commands::send_remote_key_combo,
            commands::submit_pending_connect_auth,
            commands::cancel_pending_connect_auth,
            commands::set_native_pointer_lock,
            commands::set_native_system_key_capture,
            commands::set_native_trackpad_capture,
            commands::set_window_fullscreen,
            commands::get_window_fullscreen,
            commands::set_remote_cursor_capture,
            commands::set_remote_host_cursor_hidden,
            commands::release_remote_modifiers,
            commands::set_remote_auto_clipboard,
            commands::poll_remote_live_meta,
            commands::send_remote_domain_event,
            commands::send_remote_nav,
            commands::send_remote_hid_key,
            commands::send_remote_text,
            commands::get_remote_clipboard,
            commands::set_remote_clipboard,
            commands::get_remote_clipboard_bundle,
            commands::stage_remote_clipboard_files,
            commands::sync_remote_clipboard_files_to_local,
            commands::resolve_remote_drop_target,
            commands::inspect_remote_active_drag,
            commands::pull_remote_drag_files_to_local,
            commands::start_native_file_drag,
            commands::reveal_local_path_in_folder,
            commands::capture_target_thumbnail,
            commands::list_remote_apps,
            commands::launch_remote_app,
            commands::ensure_remote_app_ready,
            commands::stage_local_package_chunk,
            commands::inspect_local_package,
            commands::install_local_package_to_remote,
            commands::push_local_file_to_remote,
            commands::expand_local_drop_paths,
            commands::list_local_files,
            commands::create_local_dir,
            commands::delete_local_file,
            commands::list_remote_files,
            commands::create_remote_dir,
            commands::delete_remote_file,
            commands::pull_remote_file_to_local,
            commands::register_desktop_app_shortcut,
            commands::open_standalone_remote_window,
            commands::open_settings_window,
            commands::open_vm_remote_window,
            commands::get_stage_window_tabs,
            commands::list_open_stage_windows,
            commands::activate_stage_window_tab,
            commands::update_stage_window_tab_target,
            commands::reorder_stage_window_tab,
            commands::close_stage_window_tab,
            commands::detach_stage_tab_to_window,
            commands::merge_stage_tab_into_window,
            commands::merge_all_stage_windows_into_current,
            commands::probe_stage_tab_drop_target,
            commands::cancel_stage_tab_drag,
            commands::complete_stage_tab_drop,
            commands::close_current_remote_window,
            commands::list_builtin_keymap_presets,
            commands::get_builtin_keymap_profile,
            commands::take_pending_launch_uri,
            commands::take_pending_package_paths,
            commands::get_agent_host_status,
            commands::stop_all_agent_sessions,
            commands::disconnect_active_agent_sessions,
            commands::resume_agent_hosting,
            commands::set_agent_host_preferences,
            commands::show_main_app_window,
            commands::hide_main_app_window,
            commands::toggle_main_app_window,
            commands::is_main_window_visible,
            commands::set_host_guard_collapsed,
            commands::move_host_guard_window,
            commands::set_agent_security_pin,
            commands::set_agent_security_options,
            commands::rotate_agent_dynamic_token,
            commands::resolve_incoming_control_approval,
            commands::list_trusted_controllers,
            commands::revoke_trusted_controller,
            commands::clear_trusted_controllers,
            commands::list_security_audit_logs,
            commands::get_desktop_permissions,
            commands::request_desktop_permission,
            commands::get_macos_prelogin_status,
            commands::install_macos_prelogin_service,
            commands::uninstall_macos_prelogin_service,
            commands::trigger_macos_filevault_authrestart,
            commands::get_windows_prelogin_status,
            commands::install_windows_prelogin_service,
            commands::uninstall_windows_prelogin_service,
            commands::get_virtual_display_host_status,
            commands::set_headless_virtual_display_pref,
            commands::prepare_local_virtual_display_driver,
            commands::set_local_virtual_display_active,
            commands::request_mobile_screen_capture,
            commands::open_mobile_permission_wizard,
            commands::set_mobile_system_bar_theme,
            commands::check_mobile_biometric,
            commands::authenticate_mobile_biometric,
            commands::ensure_mobile_camera_permission,
            commands::ensure_mobile_camera_permission_detail,
            commands::open_mobile_app_settings,
            commands::read_local_clipboard_text,
            commands::read_local_clipboard_bundle,
            commands::write_local_clipboard_text,
            commands::write_local_clipboard_files,
            commands::set_mobile_keep_screen_awake,
            commands::trigger_mobile_haptic,
            commands::decode_qr_rgba_frame,
            commands::set_android_auto_pip_state,
            commands::enter_android_pip_mode,
            commands::set_mobile_screen_orientation,
            commands::set_mobile_immersive_system_bars,
            commands::check_app_update,
            commands::download_and_install_app_update,
            commands::check_remote_host_update,
            commands::trigger_remote_host_update,
            commands::get_hot_ui_boot_descriptor,
            commands::confirm_hot_ui_healthy,
            commands::report_hot_ui_boot_failure,
            commands::confirm_app_boot_healthy,
            commands::get_ota_rollback_status,
            commands::rollback_last_hot_update,
            commands::flush_pending_rollback_feedback,
            commands::submit_auto_rollback_feedback,
            commands::dismiss_auto_rollback_notice,
            commands::open_external_url,
            commands::fetch_official_announcements,
            commands::get_piv_runtime_status,
            commands::detect_piv_card,
            commands::unlock_with_piv,
            commands::lock_piv_session,
            commands::provision_portable_usb,
            commands::trigger_two_plane_sync,
        ])
        .build(tauri::generate_context!())
        .expect("failed to build KuKu Remote Tauri application");

    app.run(|app_handle, event| {
        #[cfg(target_os = "macos")]
        match &event {
            tauri::RunEvent::Reopen { .. } => {
                if boss_key::is_boss_hidden() {
                    boss_key::exit_boss_mode(app_handle);
                } else {
                    desktop_tray::show_main_window(app_handle, None);
                }
            }
            tauri::RunEvent::WindowEvent {
                event: tauri::WindowEvent::Focused(true),
                ..
            } if boss_key::is_boss_hidden() => {
                boss_key::exit_boss_mode(app_handle);
            }
            _ => {}
        }
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        if let tauri::RunEvent::Opened { urls } = &event {
            for url in urls {
                let raw = url.as_str();
                if raw.starts_with("kukuremote://sso-complete") {
                    let _ = app_handle.emit("app-sso-wakeup", ());
                } else if let Some(req) = RemoteAppLaunchUri::parse(raw) {
                    if req.standalone {
                        let _ = spawn_standalone_remote_window(app_handle, &req);
                    } else {
                        if let Ok(mut slot) =
                            app_handle.state::<RemoteAppState>().pending_launch.lock()
                        {
                            *slot = Some(req.clone());
                        }
                        let _ = app_handle.emit("remote-launch-uri", &req);
                    }
                } else if url.scheme() == "file" {
                    let p = percent_decode(url.path());
                    let lower = p.to_ascii_lowercase();
                    if lower.ends_with(".apk") || lower.ends_with(".apks") {
                        if let Ok(mut q) =
                            app_handle.state::<RemoteAppState>().pending_packages.lock()
                        {
                            q.push(p.clone());
                        }
                        let _ = app_handle.emit("remote-package-opened", p);
                    }
                }
            }
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if let tauri::RunEvent::ExitRequested { api, code, .. } = &event {
            if code.is_none() && !desktop_tray::is_quitting() && !is_crash_dialog_mode() {
                api.prevent_exit();
            } else {
                let _ = crate::desktop_host::set_host_cursor_hidden("all", false);
            }
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if let tauri::RunEvent::Exit = &event {
            desktop_tray::mark_quitting();
            desktop_host::shutdown_for_process_exit();
            crate::pointer_lock::restore_pointer_lock_unconditional();
            if let Some(st) = app_handle.try_state::<RemoteAppState>() {
                if !kuku_remote::portable::is_read_only_portable() {
                    kuku_proto::mark_clean_process_exit(&st.data_dir);
                }
                kuku_remote_backend::piv_auth::lock_and_zeroize(&st, "process_exit");
            }
            desktop_host::set_privacy_blackout(false);
            desktop_host::restore_all_display_resolutions();
            let _ = crate::desktop_host::set_host_cursor_hidden("all", false);
            #[cfg(target_os = "windows")]
            if let Some(ephemeral_dir) = PORTABLE_EPHEMERAL_WV2_DIR.get() {
                let _ = fs::remove_dir_all(ephemeral_dir);
            }
            #[cfg(target_os = "linux")]
            {
                if let Some(ephemeral_dir) = PORTABLE_EPHEMERAL_XDG_CACHE_DIR.get() {
                    let _ = fs::remove_dir_all(ephemeral_dir);
                }
                if let Some(ephemeral_dir) = PORTABLE_EPHEMERAL_XDG_DATA_DIR.get() {
                    let _ = fs::remove_dir_all(ephemeral_dir);
                }
            }
        }
        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
        let _ = (app_handle, event);
    });
}

#[cfg(target_os = "windows")]
fn attach_parent_console_on_windows() {
    const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(dwProcessId: u32) -> i32;
    }
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_build_flavor_exposes_expected_capabilities_and_pioneer_free_policy() {
        let flavor = active_apk_flavor();
        if cfg!(all(feature = "role-controller", feature = "role-agent")) {
            assert_eq!(flavor, AndroidApkFlavor::Full);
            assert_eq!(flavor.application_id(), "com.kukuvm.remote.full");
        } else if cfg!(feature = "role-agent") {
            assert_eq!(flavor, AndroidApkFlavor::Agent);
            assert_eq!(flavor.application_id(), "com.kukuvm.remote.agent");
        } else {
            assert_eq!(flavor, AndroidApkFlavor::Controller);
            assert_eq!(flavor.application_id(), "com.kukuvm.remote");
        }
        let presets = commands::list_builtin_keymap_presets();
        assert_eq!(presets.len(), 5);
        assert!(presets.iter().all(|p| p.binding_count > 0));
    }

    #[test]
    fn webview2_transient_error_classifier_and_recovery_schedule_cover_0x80070490() {
        let reported_panic = "Failed to setup app: runtime error: failed to create webview: WebView2 error: WindowsError(Error { code: HRESULT(0x80070490), message: \"找不到元素。\" })";
        assert!(is_transient_webview2_init_error(reported_panic));
        assert!(is_transient_webview2_init_error(
            "HRESULT(0x800700AA): The requested resource is in use."
        ));
        assert!(!is_transient_webview2_init_error("invalid URL syntax"));

        let base = std::env::temp_dir().join("kuku-wv2-test");
        let plan = webview2_recovery_attempts(&base, "webview2-elevated-fallback");
        assert_eq!(plan.len(), 4);
        assert!(plan[0].1.is_none(), "first retry keeps primary profile");
        assert!(plan[1].1.is_none(), "second retry keeps primary profile");
        assert_eq!(
            plan[2].1.as_deref(),
            Some(base.join("webview2-elevated-fallback").as_path())
        );
        assert_eq!(
            plan[3].1.as_deref(),
            Some(base.join("webview2-elevated-fallback").as_path())
        );
    }

    #[test]
    fn authorized_session_lease_seals_pin_and_supports_peer_code_lookup_and_revocation() {
        let dir = std::env::temp_dir().join(format!(
            "kuku-lease-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let _ = fs::create_dir_all(&dir);
        let st = RemoteAppState::with_data_dir_headless_mcp(dir.clone());
        st.stage_pending_auth_pin(Some("att-1"), Some("host-win-01"), "908172");
        assert!(
            st.take_staged_pending_sealed_pin("host-unrelated-02")
                .is_none(),
            "staged PIN for host-win-01 must NEVER leak to another host"
        );
        let staged = st
            .take_staged_pending_sealed_pin("host-win-01")
            .expect("staged sealed pin");
        assert!(
            staged.starts_with("enc:v1:") && !staged.contains("908172"),
            "staged auth PIN must be AEAD-sealed in memory"
        );

        let peer_code = kuku_proto::derive_peer_code("host-win-01");
        let lease = AuthorizedSessionLease {
            host_id: "host-win-01".to_owned(),
            host_name: "Win Workstation".to_owned(),
            host_platform: "windows".to_owned(),
            direct_addr: Some("192.168.10.50:19850".to_owned()),
            mesh_node: None,
            peer_code: Some(peer_code.clone()),
            host_identity_pubkey_hex: None,
            sealed_session_pin: Some(staged),
            expires_at_ms: kuku_remote::now_epoch_ms().saturating_add(AUTHORIZED_SESSION_LEASE_TTL_MS),
        };
        st.authorized_leases
            .write()
            .unwrap()
            .insert("host-win-01".to_owned(), lease);

        let found_by_id = st
            .lookup_authorized_session_lease("host-win-01")
            .expect("lookup by host_id");
        assert!(
            found_by_id
                .sealed_session_pin
                .as_deref()
                .is_some_and(|s| s.starts_with("enc:v1:") && !s.contains("908172"))
        );
        assert_eq!(st.unseal_lease_pin(&found_by_id).as_deref(), Some("908172"));
        assert!(
            st.lookup_authorized_session_lease("192.168.10.50:19850")
                .is_some(),
            "lookup by direct_addr"
        );
        assert!(
            st.lookup_authorized_session_lease(&peer_code).is_some(),
            "lookup by 9-digit peer_code"
        );

        st.remove_authorized_session_lease("host-win-01");
        assert!(st.lookup_authorized_session_lease("host-win-01").is_none());

        st.record_handoff_grace(
            "host-win-01",
            "tok-handoff-1".to_owned(),
            vec!["127.0.0.1:17582".to_owned()],
            "display-0".to_owned(),
            None,
            15_000,
        );
        assert!(st.is_host_in_handoff_grace("host-win-01"));
        let grace = st.lookup_handoff_grace("host-win-01").expect("handoff grace");
        assert_eq!(grace.handoff_token, "tok-handoff-1");
        assert_eq!(grace.preferred_endpoints, vec!["127.0.0.1:17582"]);
        assert_eq!(grace.monitor_id, "display-0");
        st.clear_handoff_grace("host-win-01");
        assert!(!st.is_host_in_handoff_grace("host-win-01"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_startup_cli_distinguishes_ota_relaunch_handoff_and_relaunch_elevated() {
        let ota = parse_startup_cli_from(&["--ota-relaunch".to_owned(), "--handoff".to_owned()]);
        assert!(ota.ota_relaunch);
        assert!(ota.handoff);
        assert!(!ota.relaunch_elevated);

        let elev = parse_startup_cli_from(&["--relaunch-elevated".to_owned()]);
        assert!(elev.relaunch_elevated);
        assert!(!elev.ota_relaunch);
        assert!(!elev.handoff);

        let portable_mcp = parse_startup_cli_from(&[
            "--portable".to_owned(),
            "--data-dir".to_owned(),
            "/tmp/usb-kuku".to_owned(),
            "--mcp".to_owned(),
        ]);
        assert!(portable_mcp.portable);
        assert_eq!(
            portable_mcp.data_dir.as_deref(),
            Some(Path::new("/tmp/usb-kuku"))
        );
    }

    #[test]
    fn windows_webview2_browser_args_disable_dcomp_by_default_and_deduplicate() {
        let default_args = build_windows_webview2_browser_args(None, false);
        assert_eq!(default_args, WINDOWS_WV2_DEFAULT_BROWSER_ARGS);
        assert_eq!(
            default_args,
            "--autoplay-policy=no-user-gesture-required --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,DCompPresenter --disable-direct-composition --disable-direct-composition-video-overlays"
        );

        let deduped = build_windows_webview2_browser_args(
            Some("  --custom-flag=1   --autoplay-policy=no-user-gesture-required  --custom-flag=1 --disable-direct-composition "),
            false,
        );
        assert_eq!(
            deduped,
            "--custom-flag=1 --autoplay-policy=no-user-gesture-required --disable-direct-composition --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,DCompPresenter --disable-direct-composition-video-overlays"
        );

        let with_dcomp = build_windows_webview2_browser_args(Some("--custom-flag=1"), true);
        assert_eq!(
            with_dcomp,
            "--custom-flag=1 --autoplay-policy=no-user-gesture-required --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,DCompPresenter"
        );
        assert!(!with_dcomp.contains("--disable-direct-composition"));
        assert!(!with_dcomp.contains("--disable-direct-composition-video-overlays"));
    }

    #[test]
    fn tauri_conf_main_window_additional_browser_args_match_canonical_constant() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json"))
                .expect("valid tauri.conf.json");
        let actual = conf["app"]["windows"][0]["additionalBrowserArgs"]
            .as_str()
            .expect("app.windows[0].additionalBrowserArgs string");
        assert_eq!(actual, WINDOWS_WV2_DEFAULT_BROWSER_ARGS);
    }

    #[test]
    fn created_virtual_displays_tracking_supports_per_target_and_host_teardown() {
        let dir = std::env::temp_dir().join(format!(
            "kuku-vdd-track-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let _ = fs::create_dir_all(&dir);
        let st = RemoteAppState::with_data_dir_headless_mcp(dir.clone());

        st.record_created_virtual_display("host-a", "display-1");
        st.record_created_virtual_display("host-a", "display-1");
        st.record_created_virtual_display("host-a", "display-2");
        st.record_created_virtual_display("host-b", "display-3");

        assert!(st.take_created_virtual_display("host-a", "display-1"));
        assert!(!st.take_created_virtual_display("host-a", "display-1"));
        assert_eq!(
            st.take_created_virtual_displays_for_host("host-a"),
            vec!["display-2".to_owned()]
        );
        assert!(st.take_created_virtual_displays_for_host("host-a").is_empty());

        st.untrack_created_virtual_display("host-b", "all");
        assert!(st.take_created_virtual_displays_for_host("host-b").is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    fn make_stage_binding(tabs: Vec<(&str, &str, &str)>, active_index: usize) -> StandaloneWindowBinding {
        let mut binding = StandaloneWindowBinding {
            slot_key: String::new(),
            host_id: String::new(),
            target_id: String::new(),
            tabs: tabs
                .into_iter()
                .map(|(h, t, title)| StageTabEntry {
                    host_id: h.to_owned(),
                    target_id: t.to_owned(),
                    title: title.to_owned(),
                })
                .collect(),
            active_index,
            dedicated_slot: false,
            last_focused_seq: 1,
            building: false,
        };
        binding.sync_active_fields();
        binding
    }

    #[test]
    fn stage_tab_ipc_structs_serialize_with_exact_camel_case_contract() {
        let payload = StageWindowTabsPayload {
            window_label: "remote-vm-a-1".to_owned(),
            tabs: vec![StageTabEntry {
                host_id: "h1".to_owned(),
                target_id: "t1".to_owned(),
                title: "Desktop 1".to_owned(),
            }],
            active_index: 0,
            dedicated_slot: false,
        };
        let v = serde_json::to_value(&payload).expect("serialize tabs payload");
        assert_eq!(v["windowLabel"], "remote-vm-a-1");
        assert_eq!(v["activeIndex"], 0);
        assert_eq!(v["dedicatedSlot"], false);
        assert_eq!(v["tabs"][0]["hostId"], "h1");
        assert_eq!(v["tabs"][0]["targetId"], "t1");
        assert_eq!(v["tabs"][0]["title"], "Desktop 1");

        let summary = StageWindowSummary {
            window_label: "remote-vm-a-1".to_owned(),
            active_host_id: "h1".to_owned(),
            active_title: "Desktop 1".to_owned(),
            tabs: payload.tabs.clone(),
            dedicated_slot: false,
        };
        let sv = serde_json::to_value(&summary).expect("serialize summary");
        assert_eq!(sv["windowLabel"], "remote-vm-a-1");
        assert_eq!(sv["activeHostId"], "h1");
        assert_eq!(sv["activeTitle"], "Desktop 1");
        assert_eq!(sv["dedicatedSlot"], false);

        let probe = StageTabDropProbeResult {
            target_window_label: Some("remote-vm-b-2".to_owned()),
            target_window_title: Some("Win 2".to_owned()),
            insert_index: Some(1),
            can_detach: true,
        };
        let pv = serde_json::to_value(&probe).expect("serialize probe");
        assert_eq!(pv["targetWindowLabel"], "remote-vm-b-2");
        assert_eq!(pv["targetWindowTitle"], "Win 2");
        assert_eq!(pv["insertIndex"], 1);
        assert_eq!(pv["canDetach"], true);

        let action = StageTabDropActionResult {
            action: "merged".to_owned(),
            target_window_label: Some("remote-vm-b-2".to_owned()),
        };
        let av = serde_json::to_value(&action).expect("serialize action");
        assert_eq!(av["action"], "merged");
        assert_eq!(av["targetWindowLabel"], "remote-vm-b-2");

        let hover = StageTabMergeHoverEvent {
            active: true,
            source_window_label: Some("remote-vm-a-1".to_owned()),
            host_id: Some("h1".to_owned()),
            title: Some("Desktop 1".to_owned()),
            insert_index: Some(2),
        };
        let hv = serde_json::to_value(&hover).expect("serialize hover");
        assert_eq!(hv["active"], true);
        assert_eq!(hv["sourceWindowLabel"], "remote-vm-a-1");
        assert_eq!(hv["hostId"], "h1");
        assert_eq!(hv["insertIndex"], 2);
    }

    #[test]
    fn stage_tab_activate_update_reorder_and_close_preserve_active_tab_state() {
        let dir = std::env::temp_dir().join(format!(
            "kuku-stage-tabs-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let _ = fs::create_dir_all(&dir);
        let st = RemoteAppState::with_data_dir_headless_mcp(dir.clone());
        {
            let mut wins = st.standalone_windows.lock().unwrap();
            wins.insert(
                "remote-vm-win1".to_owned(),
                make_stage_binding(
                    vec![
                        ("host-1", "disp-1", "Alpha"),
                        ("host-2", "disp-2", "Beta"),
                        ("host-3", "disp-3", "Gamma"),
                    ],
                    1,
                ),
            );
        }

        // Reorder: move index 0 -> 2 while index 1 ("Beta") is active; active becomes index 0.
        let (reordered, title) = st
            .reorder_stage_tab_in_state("remote-vm-win1", 0, 2)
            .expect("reorder");
        assert_eq!(title, "Beta");
        assert_eq!(reordered.active_index, 0);
        assert_eq!(
            reordered.tabs.iter().map(|t| t.host_id.as_str()).collect::<Vec<_>>(),
            vec!["host-2", "host-3", "host-1"]
        );

        // Reorder active tab 0 -> 1; active follows to index 1.
        let (reordered2, title2) = st
            .reorder_stage_tab_in_state("remote-vm-win1", 0, 1)
            .expect("reorder active");
        assert_eq!(title2, "Beta");
        assert_eq!(reordered2.active_index, 1);
        assert_eq!(
            reordered2.tabs.iter().map(|t| t.host_id.as_str()).collect::<Vec<_>>(),
            vec!["host-3", "host-2", "host-1"]
        );

        // Activate host-1 ("Gamma" / "Alpha").
        let (activated, act_title, act_host) = st
            .activate_stage_tab_in_state("remote-vm-win1", "host-1", "disp-1", 42)
            .expect("activate");
        assert_eq!(act_host, "host-1");
        assert_eq!(act_title, "Alpha");
        assert_eq!(activated.active_index, 2);

        // Update target + title on host-1.
        let (updated, upd_title) = st
            .update_stage_tab_target_in_state("remote-vm-win1", "host-1", "vdd-9", Some("Alpha 4K"))
            .expect("update target");
        assert_eq!(upd_title, "Alpha 4K");
        assert_eq!(updated.tabs[2].target_id, "vdd-9");

        // Close non-active tab before active (host-3 at index 0); active shifts from 2 -> 1.
        let rem1 = st
            .remove_stage_tab_in_state("remote-vm-win1", "host-3", None)
            .expect("remove host-3")
            .expect("tab existed");
        assert_eq!(rem1.remaining_count, 2);
        let (next_p, next_title, next_host) = rem1.next_payload.expect("remaining payload");
        assert_eq!(next_p.active_index, 1);
        assert_eq!(next_title, "Alpha 4K");
        assert_eq!(next_host, "host-1");

        // Close active tab (host-1 at index 1); active clamps to 0 ("host-2").
        let rem2 = st
            .remove_stage_tab_in_state("remote-vm-win1", "host-1", None)
            .expect("remove host-1")
            .expect("tab existed");
        assert_eq!(rem2.remaining_count, 1);
        let (next_p2, next_title2, next_host2) = rem2.next_payload.expect("remaining payload");
        assert_eq!(next_p2.active_index, 0);
        assert_eq!(next_title2, "Beta");
        assert_eq!(next_host2, "host-2");

        // Attempting to remove last tab returns remaining_count == 0 without dropping entry yet.
        let rem_last = st
            .remove_stage_tab_in_state("remote-vm-win1", "host-2", None)
            .expect("remove last")
            .expect("last tab");
        assert_eq!(rem_last.remaining_count, 0);
        assert!(rem_last.next_payload.is_none());
        assert!(st.standalone_windows.lock().unwrap().contains_key("remote-vm-win1"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stage_tab_transfer_and_merge_all_remove_emptied_sources_without_orphans() {
        let dir = std::env::temp_dir().join(format!(
            "kuku-stage-merge-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let _ = fs::create_dir_all(&dir);
        let st = RemoteAppState::with_data_dir_headless_mcp(dir.clone());
        {
            let mut wins = st.standalone_windows.lock().unwrap();
            let mut w1 = make_stage_binding(vec![("host-a", "t-a", "Host A")], 0);
            w1.last_focused_seq = 10;
            let mut w2 = make_stage_binding(
                vec![("host-b", "t-b", "Host B"), ("host-c", "t-c", "Host C")],
                0,
            );
            w2.last_focused_seq = 20;
            let mut w3_dedicated = make_stage_binding(vec![("host-d", "t-d", "Dedicated D")], 0);
            w3_dedicated.dedicated_slot = true;
            w3_dedicated.last_focused_seq = 30;
            wins.insert("remote-vm-1".to_owned(), w1);
            wins.insert("remote-vm-2".to_owned(), w2);
            wins.insert("remote-vm-3-ded".to_owned(), w3_dedicated);
        }

        // Transferring the only tab from remote-vm-1 into remote-vm-2 at insert_index=1 removes
        // remote-vm-1 from standalone_windows so its subsequent OS window close NEVER disconnects host-a!
        let outcome = st
            .transfer_stage_tab_in_state("remote-vm-1", "host-a", None, "remote-vm-2", Some(1), 50)
            .expect("transfer ok")
            .expect("transfer outcome");
        assert!(outcome.src_emptied);
        assert!(outcome.src_payload.is_none());
        assert_eq!(outcome.dst_payload.active_index, 1);
        assert_eq!(
            outcome
                .dst_payload
                .tabs
                .iter()
                .map(|t| t.host_id.as_str())
                .collect::<Vec<_>>(),
            vec!["host-b", "host-a", "host-c"]
        );
        {
            let wins = st.standalone_windows.lock().unwrap();
            assert!(!wins.contains_key("remote-vm-1"));
            let w2 = wins.get("remote-vm-2").expect("w2 remains");
            assert_eq!(w2.host_id, "host-a");
            assert_eq!(w2.last_focused_seq, 50);
            // Dedicated window cannot be a merge target.
            drop(wins);
            let denied = st
                .transfer_stage_tab_in_state(
                    "remote-vm-2",
                    "host-a",
                    None,
                    "remote-vm-3-ded",
                    None,
                    60,
                )
                .expect("transfer check");
            assert!(denied.is_none());
        }

        // Merge all non-dedicated stage windows into a new window remote-vm-4.
        {
            let mut wins = st.standalone_windows.lock().unwrap();
            let mut w4 = make_stage_binding(
                vec![("host-x", "t-x", "Host X"), ("host-b", "t-b", "Host B Dup")],
                0,
            );
            w4.last_focused_seq = 70;
            wins.insert("remote-vm-4".to_owned(), w4);
        }
        let merged = st
            .merge_all_stage_windows_in_state("remote-vm-4", 80, |_| true)
            .expect("merge all");
        assert_eq!(merged.sources.len(), 1);
        assert_eq!(merged.sources[0].0, "remote-vm-2");
        assert_eq!(merged.dst_payload.active_index, 0);
        assert_eq!(
            merged
                .dst_payload
                .tabs
                .iter()
                .map(|t| t.host_id.as_str())
                .collect::<Vec<_>>(),
            vec!["host-x", "host-b", "host-a", "host-c"]
        );
        let wins = st.standalone_windows.lock().unwrap();
        assert!(!wins.contains_key("remote-vm-2"));
        assert!(wins.contains_key("remote-vm-3-ded"), "dedicated window stays independent");
        assert!(wins.contains_key("remote-vm-4"));

        let _ = fs::remove_dir_all(&dir);
    }
}
