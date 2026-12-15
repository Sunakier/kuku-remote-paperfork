//! Desktop System Tray resident daemon + Always-On-Top Active Remote Control Guard Banner.
//!
//! Ensures desktop `KuKu Remote` (`macOS`, `Windows`, `Linux`):
//! 1. Minimizes cleanly to the OS System Tray / Menu Bar when closing the main window (`X`),
//!    preserving background KRP LAN / Cloud / Private Cloud controlled standby.
//! 2. Displays an unmistakable, non-focus-stealing Always-On-Top floating security banner
//!    (`host-guard-banner`) whenever ≥1 remote controller is connected, showing live controller
//!    identity, elapsed time, real-time behavior, and a 1-click Disconnect button.

use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(mobile))]
use std::sync::atomic::AtomicU64;
use tauri::AppHandle;
#[cfg(not(mobile))]
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

static ALLOW_APP_EXIT: AtomicBool = AtomicBool::new(false);
#[cfg(not(mobile))]
static WAS_GUARD_VISIBLE: AtomicBool = AtomicBool::new(false);
#[cfg(not(mobile))]
static WAS_PENDING_APPROVAL: AtomicBool = AtomicBool::new(false);
#[cfg(not(mobile))]
static GUARD_COLLAPSED: AtomicBool = AtomicBool::new(false);
#[cfg(not(mobile))]
static GUARD_SPAWNING: AtomicBool = AtomicBool::new(false);
#[cfg(not(mobile))]
static LAST_GUARD_WORK_HASH: AtomicU64 = AtomicU64::new(0);
#[cfg(not(mobile))]
static LAST_TRAY_MENU_HASH: AtomicU64 = AtomicU64::new(0);
#[cfg(not(mobile))]
static CUSTOM_GUARD_LOGICAL_POS: std::sync::Mutex<Option<(f64, f64)>> =
    std::sync::Mutex::new(None);

pub fn set_custom_guard_position(pos: Option<(f64, f64)>) {
    #[cfg(mobile)]
    {
        let _ = pos;
    }
    #[cfg(not(mobile))]
    {
        if let Ok(mut guard) = CUSTOM_GUARD_LOGICAL_POS.lock() {
            *guard = pos.filter(|(x, y)| x.is_finite() && y.is_finite());
        }
    }
}

#[cfg(any(not(mobile), test))]
pub(crate) fn should_show_host_guard_banner(
    has_pending_approval: bool,
    active_count: usize,
    all_lan: bool,
    guard_banner_mode: &str,
) -> bool {
    if has_pending_approval {
        true
    } else if active_count == 0 {
        false
    } else {
        match guard_banner_mode.trim() {
            "always_silent" => false,
            "always_show" => true,
            _ => !all_lan,
        }
    }
}

#[cfg(not(mobile))]
fn invalidate_tray_menu_cache() {
    LAST_TRAY_MENU_HASH.store(0, Ordering::SeqCst);
}

pub const MAIN_TRAY_ID: &str = "kuku-main-tray";
pub const HOST_GUARD_WINDOW_LABEL: &str = "host-guard-banner";
#[cfg(not(mobile))]
pub(crate) const HOST_GUARD_COLLAPSED_EVENT: &str = "host-guard-collapsed-changed";

#[cfg(any(not(mobile), test))]
pub(crate) fn resolve_host_guard_layout(
    has_pending_approval: bool,
    requested_collapsed: bool,
) -> (bool, f64, f64) {
    if has_pending_approval {
        (false, 476.0, 96.0)
    } else if requested_collapsed {
        (true, 172.0, 36.0)
    } else {
        (false, 476.0, 58.0)
    }
}

pub fn is_quitting() -> bool {
    ALLOW_APP_EXIT.load(Ordering::SeqCst)
}

pub fn mark_quitting() {
    ALLOW_APP_EXIT.store(true, Ordering::SeqCst);
}

pub fn request_app_quit(app: &AppHandle) {
    ALLOW_APP_EXIT.store(true, Ordering::SeqCst);
    #[cfg(not(mobile))]
    if let Some(st) = app.try_state::<crate::RemoteAppState>() {
        if !kuku_remote::portable::is_read_only_portable() {
            kuku_proto::mark_clean_process_exit(&st.data_dir);
        }
        kuku_remote_backend::piv_auth::lock_and_zeroize(&st, "process_exit");
    }
    app.exit(0);
}

pub fn show_main_window(app: &AppHandle, navigate_section: Option<&str>) {
    #[cfg(mobile)]
    {
        let _ = (app, navigate_section);
    }
    #[cfg(not(mobile))]
    {
        #[cfg(target_os = "macos")]
        {
            let _ = app.show();
        }
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.show();
            let _ = win.unminimize();
            let _ = win.set_focus();
            let _ = app.emit(
                "main-window-visibility-changed",
                serde_json::json!({ "visible": true }),
            );
            if let Some(sec) = navigate_section {
                let _ = app.emit("navigate-main-section", sec);
            }
        } else {
            let h = app.clone();
            let sec_owned = navigate_section.map(str::to_owned);
            let base_dir = app
                .try_state::<crate::RemoteAppState>()
                .map(|st| st.data_dir.clone())
                .unwrap_or_else(crate::resolve_remote_data_dir);
            tauri::async_runtime::spawn(async move {
                crate::ensure_main_window_async(h.clone(), true, base_dir, false).await;
                let _ = h.emit(
                    "main-window-visibility-changed",
                    serde_json::json!({ "visible": true }),
                );
                if let Some(sec) = sec_owned {
                    let _ = h.emit("navigate-main-section", sec.as_str());
                    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
                    let _ = h.emit("navigate-main-section", sec.as_str());
                }
            });
        }
    }
}

pub fn hide_main_window(app: &AppHandle, refocus_stage: bool) {
    #[cfg(mobile)]
    {
        let _ = (app, refocus_stage);
    }
    #[cfg(not(mobile))]
    {
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.hide();
        }
        let _ = app.emit(
            "main-window-visibility-changed",
            serde_json::json!({ "visible": false }),
        );
        if refocus_stage {
            crate::focus_most_recent_stage_window(app);
        }
    }
}

pub fn is_main_window_visible(app: &AppHandle) -> bool {
    #[cfg(mobile)]
    {
        let _ = app;
        false
    }
    #[cfg(not(mobile))]
    {
        app.get_webview_window("main")
            .is_some_and(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
    }
}

pub fn toggle_main_window(app: &AppHandle, navigate_section: Option<&str>) -> bool {
    if is_main_window_visible(app) {
        hide_main_window(app, true);
        false
    } else {
        show_main_window(app, navigate_section);
        true
    }
}

#[cfg(not(mobile))]
fn build_tray_menu(
    app: &AppHandle,
) -> Result<(tauri::menu::Menu<tauri::Wry>, String), tauri::Error> {
    use tauri::menu::{CheckMenuItemBuilder, MenuBuilder, MenuItemBuilder};

    let (listening, active_count, first_peer, pending_peer, close_to_tray) = app
        .try_state::<crate::RemoteAppState>()
        .map(|st| {
            #[cfg(feature = "role-agent")]
            {
                let view = st.agent_backend.status_view();
                let first = view
                    .active_controllers
                    .first()
                    .map(|c| format!("{} ({})", c.client_name, c.client_platform))
                    .unwrap_or_default();
                let pending = view
                    .pending_approval
                    .as_ref()
                    .map(|p| format!("{} ({})", p.client_name, p.client_platform));
                (
                    view.listening,
                    view.active_controllers.len(),
                    first,
                    pending,
                    view.close_to_tray,
                )
            }
            #[cfg(not(feature = "role-agent"))]
            {
                let _ = st;
                (false, 0usize, String::new(), None::<String>, true)
            }
        })
        .unwrap_or((false, 0, String::new(), None::<String>, true));

    let autostart_on = crate::autostart::is_autostart_enabled();

    let (status_label, tooltip) = if active_count > 0 {
        (
            format!("正在被远控中 ({active_count} 台连接 · {first_peer})"),
            format!("KuKu 远程 · 正在被 {first_peer} 远控"),
        )
    } else if let Some(ref req_peer) = pending_peer {
        (
            format!("待确认远控请求 ({req_peer})"),
            format!("KuKu 远程 · 待确认来自 {req_peer} 的远控申请"),
        )
    } else if listening {
        (
            "状态：本机被控已开启（后台待命）".to_owned(),
            "KuKu 远程 · 本机被控后台待命中".to_owned(),
        )
    } else {
        (
            "状态：本机被控未开启".to_owned(),
            "KuKu 远程 · 未开启本机被控".to_owned(),
        )
    };

    let status_item = MenuItemBuilder::with_id("tray_status", status_label)
        .enabled(false)
        .build(app)?;
    let open_item = MenuItemBuilder::with_id("tray_open", "打开 KuKu 远程主界面").build(app)?;
    let disconnect_item = MenuItemBuilder::with_id("tray_disconnect", "立即断开当前远控连接")
        .enabled(active_count > 0 || pending_peer.is_some())
        .build(app)?;
    let toggle_host_label = if listening {
        "关闭本机被控"
    } else {
        "开启本机被控"
    };
    let toggle_host_item =
        MenuItemBuilder::with_id("tray_toggle_host", toggle_host_label).build(app)?;
    let settings_item = MenuItemBuilder::with_id("tray_settings", "安全与后台自启设置...").build(app)?;

    let autostart_item = CheckMenuItemBuilder::with_id("tray_autostart", "开机自动启动")
        .checked(autostart_on)
        .build(app)?;
    let boss_label = if crate::boss_key::is_boss_hidden() {
        "老板键恢复所有窗口"
    } else {
        "老板键一键隐藏窗口"
    };
    let boss_toggle_item = MenuItemBuilder::with_id("tray_boss_toggle", boss_label).build(app)?;
    let close_tray_item =
        CheckMenuItemBuilder::with_id("tray_close_to_tray", "关闭窗口时驻留后台托盘")
            .checked(close_to_tray)
            .build(app)?;
    let quit_item = MenuItemBuilder::with_id("tray_quit", "完全退出 KuKu 远程").build(app)?;

    let menu = MenuBuilder::new(app)
        .item(&status_item)
        .separator()
        .item(&open_item)
        .item(&boss_toggle_item)
        .item(&disconnect_item)
        .item(&toggle_host_item)
        .item(&settings_item)
        .separator()
        .item(&autostart_item)
        .item(&close_tray_item)
        .separator()
        .item(&quit_item)
        .build()?;

    Ok((menu, tooltip))
}

#[cfg(target_os = "linux")]
fn linux_appindicator_available() -> bool {
    use std::ffi::{CStr, c_char, c_int, c_void};

    // On Linux (`<dlfcn.h>`), `RTLD_LAZY = 0x00001` and `RTLD_LOCAL = 0` (implicit default).
    const RTLD_LAZY_LOCAL: c_int = 0x00001;

    #[link(name = "dl")]
    unsafe extern "C" {
        fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
        fn dlclose(handle: *mut c_void) -> c_int;
    }

    const CANDIDATES: &[&CStr] = &[
        c"libayatana-appindicator3.so.1",
        c"libappindicator3.so.1",
        c"libayatana-appindicator3.so",
        c"libappindicator3.so",
    ];

    for &lib in CANDIDATES {
        let handle = unsafe { dlopen(lib.as_ptr(), RTLD_LAZY_LOCAL) };
        if !handle.is_null() {
            let _ = unsafe { dlclose(handle) };
            return true;
        }
    }
    false
}

pub fn setup_desktop_tray(app: &AppHandle) {
    #[cfg(mobile)]
    {
        let _ = app;
    }
    #[cfg(not(mobile))]
    {
        use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

        #[cfg(target_os = "linux")]
        if !linux_appindicator_available() {
            tracing::warn!(
                "Linux system tray disabled: neither libayatana-appindicator3 nor libappindicator3 is installed; continuing without tray icon"
            );
            return;
        }

        let Ok((menu, tooltip)) = build_tray_menu(app) else {
            return;
        };
        let mut builder = TrayIconBuilder::with_id(MAIN_TRAY_ID)
            .menu(&menu)
            .tooltip(tooltip)
            .show_menu_on_left_click(cfg!(target_os = "macos"))
            .on_menu_event(|app_handle, event| match event.id().as_ref() {
                "tray_open" => {
                    if crate::boss_key::is_boss_hidden() {
                        crate::boss_key::exit_boss_mode(app_handle);
                    } else {
                        show_main_window(app_handle, None);
                    }
                }
                "tray_boss_toggle" => {
                    let _ = crate::boss_key::toggle_boss_mode(app_handle);
                }
                "tray_settings" => {
                    if crate::boss_key::is_boss_hidden() {
                        crate::boss_key::exit_boss_mode(app_handle);
                    }
                    show_main_window(app_handle, Some("settings-security"));
                }
                "tray_disconnect" => {
                    if let Some(st) = app_handle.try_state::<crate::RemoteAppState>() {
                        let _ = crate::commands::disconnect_active_agent_sessions_inner(
                            &st,
                            "tray_manual_disconnect",
                        );
                    }
                    invalidate_tray_menu_cache();
                    refresh_desktop_tray_and_guard(app_handle);
                }
                "tray_toggle_host" => {
                    let prompt_enable = app_handle
                        .try_state::<crate::RemoteAppState>()
                        .map(|st| {
                            #[cfg(feature = "role-agent")]
                            {
                                if st.agent_backend.status_view().listening {
                                    let _ = crate::commands::stop_all_agent_sessions_inner(
                                        &st,
                                        "tray_pause_hosting",
                                    );
                                    false
                                } else {
                                    true
                                }
                            }
                            #[cfg(not(feature = "role-agent"))]
                            {
                                let _ = st;
                                false
                            }
                        })
                        .unwrap_or(false);
                    invalidate_tray_menu_cache();
                    refresh_desktop_tray_and_guard(app_handle);
                    if prompt_enable {
                        show_main_window(app_handle, Some("prompt-enable-hosting"));
                    }
                }
                "tray_autostart" => {
                    let next = !crate::autostart::is_autostart_enabled();
                    let _ = crate::autostart::set_autostart_enabled(next);
                    invalidate_tray_menu_cache();
                    refresh_desktop_tray_and_guard(app_handle);
                    let _ = app_handle.emit("agent-host-guard-updated", ());
                }
                "tray_close_to_tray" => {
                    if let Some(_st) = app_handle.try_state::<crate::RemoteAppState>() {
                        #[cfg(feature = "role-agent")]
                        {
                            let next = !_st.agent_backend.close_to_tray();
                            _st.agent_backend.set_host_preferences(None, Some(next), None);
                        }
                    }
                    invalidate_tray_menu_cache();
                    refresh_desktop_tray_and_guard(app_handle);
                    let _ = app_handle.emit("agent-host-guard-updated", ());
                }
                "tray_quit" => {
                    request_app_quit(app_handle);
                }
                _ => {}
            })
            .on_tray_icon_event(|tray, event| {
                if !cfg!(target_os = "macos")
                    && let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                {
                    if crate::boss_key::is_boss_hidden() {
                        crate::boss_key::exit_boss_mode(tray.app_handle());
                    } else {
                        show_main_window(tray.app_handle(), None);
                    }
                }
            });

        if let Some(icon) = app.default_window_icon().cloned() {
            builder = builder.icon(icon);
        }
        #[cfg(target_os = "linux")]
        {
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| builder.build(app))) {
                Ok(Ok(_)) => {}
                Ok(Err(err)) => {
                    tracing::warn!(
                        %err,
                        "Linux system tray initialization failed; continuing without tray icon"
                    );
                }
                Err(_) => {
                    tracing::warn!(
                        "Linux system tray initialization panicked (missing/broken appindicator library); continuing without tray icon"
                    );
                }
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = builder.build(app);
        }
    }
}

pub fn refresh_desktop_tray_and_guard(app: &AppHandle) {
    #[cfg(mobile)]
    {
        let _ = app;
    }
    #[cfg(not(mobile))]
    {
        let app_clone = app.clone();
        let _ = app.run_on_main_thread(move || {
            let (
                listening,
                active_count,
                has_pending_approval,
                pending_peer,
                first_peer,
                close_to_tray,
                all_lan,
                guard_banner_mode,
            ) = app_clone
                .try_state::<crate::RemoteAppState>()
                .map(|st| {
                    #[cfg(feature = "role-agent")]
                    {
                        let view = st.agent_backend.status_view();
                        let first = view
                            .active_controllers
                            .first()
                            .map(|c| format!("{} ({})", c.client_name, c.client_platform))
                            .unwrap_or_default();
                        let pending = view
                            .pending_approval
                            .as_ref()
                            .map(|p| format!("{} ({})", p.client_name, p.client_platform))
                            .unwrap_or_default();
                        let every_lan = view.active_controllers.iter().all(|c| c.is_lan);
                        (
                            !st.agent_backend.is_shield_paused()
                                && st.agent_backend.krp_port() > 0,
                            view.active_controllers.len(),
                            view.pending_approval.is_some(),
                            pending,
                            first,
                            view.close_to_tray,
                            every_lan,
                            view.guard_banner_mode,
                        )
                    }
                    #[cfg(not(feature = "role-agent"))]
                    {
                        let _ = st;
                        (
                            false,
                            0usize,
                            false,
                            String::new(),
                            String::new(),
                            true,
                            true,
                            "lan_silent".to_owned(),
                        )
                    }
                })
                .unwrap_or((
                    false,
                    0,
                    false,
                    String::new(),
                    String::new(),
                    true,
                    true,
                    "lan_silent".to_owned(),
                ));

            let autostart_on = crate::autostart::is_autostart_enabled();
            let boss_hidden = crate::boss_key::is_boss_hidden();

            let tray_hash = {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                listening.hash(&mut h);
                active_count.hash(&mut h);
                has_pending_approval.hash(&mut h);
                pending_peer.hash(&mut h);
                first_peer.hash(&mut h);
                close_to_tray.hash(&mut h);
                autostart_on.hash(&mut h);
                boss_hidden.hash(&mut h);
                h.finish().max(1)
            };
            let prev_tray_hash = LAST_TRAY_MENU_HASH.swap(tray_hash, Ordering::SeqCst);
            if prev_tray_hash != tray_hash
                && let Some(tray) = app_clone.tray_by_id(MAIN_TRAY_ID)
                && let Ok((menu, tooltip)) = build_tray_menu(&app_clone)
            {
                let _ = tray.set_menu(Some(menu));
                let _ = tray.set_tooltip(Some(tooltip));
                #[cfg(target_os = "macos")]
                {
                    let title = if active_count > 0 {
                        " ● 远控中"
                    } else if has_pending_approval {
                        " ● 待确认"
                    } else {
                        ""
                    };
                    let _ = tray.set_title(Some(title));
                }
            }

            crate::desktop_host::sync_host_power_keepawake(listening, active_count);
            let _ = app_clone.emit("agent-host-guard-updated", ());

            let should_show_guard = !boss_hidden
                && should_show_host_guard_banner(
                    has_pending_approval,
                    active_count,
                    all_lan,
                    &guard_banner_mode,
                );
            if should_show_guard {
                if has_pending_approval && GUARD_COLLAPSED.swap(false, Ordering::SeqCst) {
                    let _ = app_clone.emit(HOST_GUARD_COLLAPSED_EVENT, false);
                }
                let (effective_collapsed, target_w, target_h) = resolve_host_guard_layout(
                    has_pending_approval,
                    GUARD_COLLAPSED.load(Ordering::SeqCst),
                );
                let cur_work_hash = current_primary_work_hash(&app_clone);
                let session_just_started = !WAS_GUARD_VISIBLE.swap(true, Ordering::SeqCst);
                let pending_changed =
                    WAS_PENDING_APPROVAL.swap(has_pending_approval, Ordering::SeqCst)
                        != has_pending_approval;
                let display_changed =
                    LAST_GUARD_WORK_HASH.swap(cur_work_hash, Ordering::SeqCst) != cur_work_hash;

                if let Some(win) = app_clone.get_webview_window(HOST_GUARD_WINDOW_LABEL) {
                    // Only reposition/resize/show when visibility, pending-approval state, or display
                    // bounds changed; calling `win.show()` / `set_always_on_top` on routine mouse-click
                    // activity updates steals Win32 activation (`WM_CAPTURECHANGED`) and aborts drags!
                    if session_just_started || pending_changed || display_changed {
                        let _ = win.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
                            target_w, target_h,
                        )));
                        position_guard_window(&app_clone, &win, target_w, target_h);
                        let _ = win.set_always_on_top(true);
                        let _ = win.show();
                        #[cfg(target_os = "windows")]
                        if let Ok(hwnd) = win.hwnd() {
                            let raw_hwnd = hwnd.0 as isize;
                            crate::desktop_host::platform::register_host_guard_hwnd(raw_hwnd);
                            let _ = crate::desktop_host::exclude_hwnd_from_capture(raw_hwnd);
                        }
                        if session_just_started || pending_changed {
                            let _ = app_clone.emit(HOST_GUARD_COLLAPSED_EVENT, effective_collapsed);
                        }
                    }
                } else if !GUARD_SPAWNING.swap(true, Ordering::SeqCst) {
                    // CRITICAL: Never call `WebviewWindowBuilder::build()` synchronously on the
                    // Windows STA main thread — Tauri's `create_webview` sends to the main event
                    // loop and blocks on `rx.recv()`, which deadlocks WebView2 on Windows!
                    let spawn_app = app_clone.clone();
                    tauri::async_runtime::spawn(async move {
                        if let Some(existing) = spawn_app.get_webview_window(HOST_GUARD_WINDOW_LABEL)
                        {
                            GUARD_SPAWNING.store(false, Ordering::SeqCst);
                            let _ = existing.set_size(tauri::Size::Logical(
                                tauri::LogicalSize::new(target_w, target_h),
                            ));
                            position_guard_window(&spawn_app, &existing, target_w, target_h);
                            let _ = existing.set_always_on_top(true);
                            let _ = existing.show();
                            #[cfg(target_os = "windows")]
                            if let Ok(hwnd) = existing.hwnd() {
                                let raw_hwnd = hwnd.0 as isize;
                                crate::desktop_host::platform::register_host_guard_hwnd(raw_hwnd);
                                let _ = crate::desktop_host::exclude_hwnd_from_capture(raw_hwnd);
                            }
                            let _ = spawn_app.emit(HOST_GUARD_COLLAPSED_EVENT, effective_collapsed);
                            return;
                        }
                        let built = crate::apply_windows_webview2_browser_args(
                            WebviewWindowBuilder::new(
                                &spawn_app,
                                HOST_GUARD_WINDOW_LABEL,
                                WebviewUrl::App("index.html?view=host-guard".into()),
                            )
                            .title("KuKu 远程安全提示")
                            .inner_size(target_w, target_h)
                            .visible(false)
                            .decorations(false)
                            .shadow(true)
                            .transparent(false)
                            .background_color(tauri::window::Color(255, 255, 255, 255))
                            .always_on_top(true)
                            .resizable(false)
                            .skip_taskbar(true)
                            .focused(false)
                            .focusable(false)
                            .visible_on_all_workspaces(true),
                        )
                        .build();
                        GUARD_SPAWNING.store(false, Ordering::SeqCst);
                        if let Ok(win) = built {
                            let (live_show, live_pending) = spawn_app
                                .try_state::<crate::RemoteAppState>()
                                .map(|st| {
                                    #[cfg(feature = "role-agent")]
                                    {
                                        let v = st.agent_backend.status_view();
                                        let pend = v.pending_approval.is_some();
                                        let every_lan =
                                            v.active_controllers.iter().all(|c| c.is_lan);
                                        let show = should_show_host_guard_banner(
                                            pend,
                                            v.active_controllers.len(),
                                            every_lan,
                                            &v.guard_banner_mode,
                                        );
                                        (show, pend)
                                    }
                                    #[cfg(not(feature = "role-agent"))]
                                    {
                                        let _ = st;
                                        (false, false)
                                    }
                                })
                                .unwrap_or((false, false));
                            if !live_show {
                                WAS_GUARD_VISIBLE.store(false, Ordering::SeqCst);
                                WAS_PENDING_APPROVAL.store(false, Ordering::SeqCst);
                                GUARD_COLLAPSED.store(false, Ordering::SeqCst);
                                #[cfg(target_os = "windows")]
                                crate::desktop_host::platform::register_host_guard_hwnd(0);
                                let _ = win.hide();
                                let _ = spawn_app.emit(HOST_GUARD_COLLAPSED_EVENT, false);
                                return;
                            }
                            let (live_collapsed, live_w, live_h) = resolve_host_guard_layout(
                                live_pending,
                                GUARD_COLLAPSED.load(Ordering::SeqCst),
                            );
                            let _ = win.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
                                live_w, live_h,
                            )));
                            position_guard_window(&spawn_app, &win, live_w, live_h);
                            let _ = win.set_always_on_top(true);
                            let _ = win.show();
                            #[cfg(target_os = "windows")]
                            if let Ok(hwnd) = win.hwnd() {
                                let raw_hwnd = hwnd.0 as isize;
                                crate::desktop_host::platform::register_host_guard_hwnd(raw_hwnd);
                                let _ = crate::desktop_host::exclude_hwnd_from_capture(raw_hwnd);
                            }
                            let _ = spawn_app.emit(HOST_GUARD_COLLAPSED_EVENT, live_collapsed);
                        }
                    });
                }
            } else {
                let was_visible = WAS_GUARD_VISIBLE.swap(false, Ordering::SeqCst);
                WAS_PENDING_APPROVAL.store(false, Ordering::SeqCst);
                let was_collapsed = GUARD_COLLAPSED.swap(false, Ordering::SeqCst);
                #[cfg(target_os = "windows")]
                crate::desktop_host::platform::register_host_guard_hwnd(0);
                if let Some(win) = app_clone.get_webview_window(HOST_GUARD_WINDOW_LABEL) {
                    let _ = win.hide();
                }
                if was_visible || was_collapsed {
                    let _ = app_clone.emit(HOST_GUARD_COLLAPSED_EVENT, false);
                }
            }
        });
    }
}

#[cfg(not(mobile))]
fn resolve_target_monitor(app: &AppHandle) -> Option<tauri::Monitor> {
    app.primary_monitor()
        .ok()
        .flatten()
        .or_else(|| app.available_monitors().ok().and_then(|v| v.into_iter().next()))
}

#[cfg(not(mobile))]
fn current_primary_work_hash(app: &AppHandle) -> u64 {
    let Some(m) = resolve_target_monitor(app) else {
        return 0;
    };
    let w = m.work_area();
    let scale_milli = (m.scale_factor() * 1000.0).round() as u64;
    let raw = ((w.size.width as u64) << 40)
        ^ ((w.size.height as u64) << 24)
        ^ (((w.position.x as i64 as u64) & 0xFFFF) << 12)
        ^ ((w.position.y as i64 as u64) & 0xFFFF)
        ^ (scale_milli << 52);
    raw.max(1)
}

#[cfg(any(not(mobile), test))]
pub(crate) fn compute_default_guard_top_right_position(
    (work_left, work_top, work_right, work_bottom): (i32, i32, i32, i32),
    (win_w, win_h): (i32, i32),
    scale: f64,
    is_macos: bool,
) -> (i32, i32) {
    let scale = scale.max(0.5);
    let margin_x = (16.0 * scale).round() as i32;
    let top_margin = if is_macos {
        (12.0 * scale).round() as i32
    } else {
        // Leave top-right ~44dp below maximized windows' `— □ ×` titlebar buttons so normal
        // close/maximize clicks never collide with the floating banner.
        (44.0 * scale).round() as i32
    };
    let min_x = work_left + (8.0 * scale).round() as i32;
    let min_y = work_top + (8.0 * scale).round() as i32;
    let max_y = (work_bottom - win_h - (8.0 * scale).round() as i32).max(min_y);
    let bx = (work_right - win_w - margin_x).max(min_x);
    let by = (work_top + top_margin).clamp(min_y, max_y);
    (bx, by)
}

#[cfg(not(mobile))]
fn position_guard_window(
    app: &AppHandle,
    win: &tauri::WebviewWindow,
    target_logical_w: f64,
    target_logical_h: f64,
) {
    let Some(m) = win
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| resolve_target_monitor(app))
    else {
        return;
    };
    let work = m.work_area();
    let scale = m.scale_factor().max(0.5);
    let win_w = if target_logical_w >= 80.0 {
        (target_logical_w * scale).round() as i32
    } else {
        win.outer_size()
            .ok()
            .filter(|s| s.width >= 80)
            .map(|s| s.width as i32)
            .unwrap_or_else(|| (476.0 * scale).round() as i32)
    };
    let win_h = if target_logical_h >= 24.0 {
        (target_logical_h * scale).round() as i32
    } else {
        win.outer_size()
            .ok()
            .filter(|s| s.height >= 24)
            .map(|s| s.height as i32)
            .unwrap_or_else(|| (58.0 * scale).round() as i32)
    };
    let work_left = work.position.x;
    let work_top = work.position.y;
    let work_right = work.position.x + (work.size.width as i32);
    let work_bottom = work.position.y + (work.size.height as i32);
    let custom_pos = CUSTOM_GUARD_LOGICAL_POS.lock().ok().and_then(|g| *g);

    let (target_x, target_y) = if let Some((lx, ly)) = custom_pos {
        let raw_x = (lx * scale).round() as i32;
        let raw_y = (ly * scale).round() as i32;
        let min_x = work_left + (8.0 * scale).round() as i32;
        let max_x = (work_right - win_w - (12.0 * scale).round() as i32).max(min_x);
        let min_y = work_top + (8.0 * scale).round() as i32;
        let max_y = (work_bottom - win_h - (8.0 * scale).round() as i32).max(min_y);
        (raw_x.clamp(min_x, max_x), raw_y.clamp(min_y, max_y))
    } else {
        compute_default_guard_top_right_position(
            (work_left, work_top, work_right, work_bottom),
            (win_w, win_h),
            scale,
            cfg!(target_os = "macos"),
        )
    };
    #[cfg(target_os = "windows")]
    crate::desktop_host::platform::clear_host_guard_dodge_state();
    let _ = win.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(
        target_x, target_y,
    )));
}

#[cfg(not(mobile))]
pub fn anchor_guard_window_top_right(
    app: &AppHandle,
    win: &tauri::WebviewWindow,
    target_logical_w: f64,
) {
    position_guard_window(app, win, target_logical_w, 0.0);
}

pub fn move_guard_window_by_delta(app: &AppHandle, dx: f64, dy: f64) -> Result<(), String> {
    #[cfg(mobile)]
    {
        let _ = (app, dx, dy);
        Ok(())
    }
    #[cfg(not(mobile))]
    {
        if !dx.is_finite() || !dy.is_finite() || (dx == 0.0 && dy == 0.0) {
            return Ok(());
        }
        let Some(win) = app.get_webview_window(HOST_GUARD_WINDOW_LABEL) else {
            return Ok(());
        };
        let cur_mon = win
            .current_monitor()
            .ok()
            .flatten()
            .or_else(|| resolve_target_monitor(app));
        let cur_scale = cur_mon.as_ref().map_or(1.0, |m| m.scale_factor()).max(0.5);
        let outer_pos = win.outer_position().map_err(|e| e.to_string())?;
        let outer_sz = win.outer_size().map_err(|e| e.to_string())?;
        let win_w = (outer_sz.width as i32).max((80.0 * cur_scale).round() as i32);
        let win_h = (outer_sz.height as i32).max((24.0 * cur_scale).round() as i32);

        let (base_lx, base_ly) = CUSTOM_GUARD_LOGICAL_POS
            .lock()
            .ok()
            .and_then(|g| *g)
            .filter(|(lx, ly)| {
                (lx * cur_scale - f64::from(outer_pos.x)).abs() <= 24.0
                    && (ly * cur_scale - f64::from(outer_pos.y)).abs() <= 24.0
            })
            .unwrap_or((
                f64::from(outer_pos.x) / cur_scale,
                f64::from(outer_pos.y) / cur_scale,
            ));
        let next_lx = base_lx + dx;
        let next_ly = base_ly + dy;
        let cand_phys_x = (next_lx * cur_scale).round() as i32;
        let cand_phys_y = (next_ly * cur_scale).round() as i32;
        let center_x = cand_phys_x + win_w / 2;
        let center_y = cand_phys_y + win_h / 2;

        let target_mon = app
            .available_monitors()
            .ok()
            .and_then(|mons| {
                mons.into_iter().find(|m| {
                    let w = m.work_area();
                    let wl = w.position.x;
                    let wt = w.position.y;
                    let wr = wl + (w.size.width as i32);
                    let wb = wt + (w.size.height as i32);
                    center_x >= wl && center_x <= wr && center_y >= wt && center_y <= wb
                })
            })
            .or(cur_mon);

        let (clamped_x, clamped_y, final_lx, final_ly) = if let Some(m) = target_mon {
            let scale = m.scale_factor().max(0.5);
            let work = m.work_area();
            let work_left = work.position.x;
            let work_top = work.position.y;
            let work_right = work_left + (work.size.width as i32);
            let work_bottom = work_top + (work.size.height as i32);
            let min_x = work_left + (4.0 * scale).round() as i32;
            let max_x = (work_right - win_w - (12.0 * scale).round() as i32).max(min_x);
            let min_y = work_top + (4.0 * scale).round() as i32;
            let max_y = (work_bottom - win_h - (8.0 * scale).round() as i32).max(min_y);
            let raw_px = (next_lx * scale).round() as i32;
            let raw_py = (next_ly * scale).round() as i32;
            let cx = raw_px.clamp(min_x, max_x);
            let cy = raw_py.clamp(min_y, max_y);
            let flx = if cx == raw_px {
                next_lx
            } else {
                f64::from(cx) / scale
            };
            let fly = if cy == raw_py {
                next_ly
            } else {
                f64::from(cy) / scale
            };
            (cx, cy, flx, fly)
        } else {
            (cand_phys_x, cand_phys_y, next_lx, next_ly)
        };

        #[cfg(target_os = "windows")]
        crate::desktop_host::platform::clear_host_guard_dodge_state();
        let _ = win.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(
            clamped_x, clamped_y,
        )));
        set_custom_guard_position(Some((final_lx, final_ly)));
        Ok(())
    }
}

pub fn set_guard_window_collapsed(app: &AppHandle, collapsed: bool) {
    #[cfg(mobile)]
    {
        let _ = (app, collapsed);
    }
    #[cfg(not(mobile))]
    {
        let app_clone = app.clone();
        let _ = app.run_on_main_thread(move || {
            if !WAS_GUARD_VISIBLE.load(Ordering::SeqCst) {
                GUARD_COLLAPSED.store(false, Ordering::SeqCst);
                let _ = app_clone.emit(HOST_GUARD_COLLAPSED_EVENT, false);
                return;
            }
            let has_pending = app_clone
                .try_state::<crate::RemoteAppState>()
                .map(|st| {
                    #[cfg(feature = "role-agent")]
                    {
                        st.agent_backend.has_pending_approval()
                    }
                    #[cfg(not(feature = "role-agent"))]
                    {
                        let _ = st;
                        false
                    }
                })
                .unwrap_or(false);
            let (effective_collapsed, next_w, next_h) =
                resolve_host_guard_layout(has_pending, collapsed);
            GUARD_COLLAPSED.store(effective_collapsed, Ordering::SeqCst);
            let _ = app_clone.emit(HOST_GUARD_COLLAPSED_EVENT, effective_collapsed);
            let Some(win) = app_clone.get_webview_window(HOST_GUARD_WINDOW_LABEL) else {
                return;
            };
            #[cfg(target_os = "windows")]
            crate::desktop_host::platform::clear_host_guard_dodge_state();
            let monitor = win
                .current_monitor()
                .ok()
                .flatten()
                .or_else(|| resolve_target_monitor(&app_clone));
            let scale = monitor.as_ref().map_or(1.0, |m| m.scale_factor());
            let has_custom_pos = CUSTOM_GUARD_LOGICAL_POS
                .lock()
                .ok()
                .and_then(|g| *g)
                .is_some();
            let prev_right_edge = if has_custom_pos {
                win.outer_position()
                    .ok()
                    .zip(win.outer_size().ok())
                    .map(|(pos, sz)| (pos.x + (sz.width as i32), pos.y))
            } else {
                None
            };

            let _ = win.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
                next_w, next_h,
            )));

            let next_phys_w = (next_w * scale).round() as i32;
            let next_phys_h = (next_h * scale).round() as i32;
            if let Some((right_x, cur_y)) = prev_right_edge {
                let mut next_x = right_x - next_phys_w;
                let mut next_y = cur_y;
                if let Some(m) = monitor {
                    let work = m.work_area();
                    let min_x = work.position.x + (8.0 * scale).round() as i32;
                    let max_x = (work.position.x + (work.size.width as i32)
                        - next_phys_w
                        - (12.0 * scale).round() as i32)
                        .max(min_x);
                    let min_y = work.position.y + (8.0 * scale).round() as i32;
                    let max_y = (work.position.y + (work.size.height as i32)
                        - next_phys_h
                        - (8.0 * scale).round() as i32)
                        .max(min_y);
                    next_x = next_x.clamp(min_x, max_x);
                    next_y = next_y.clamp(min_y, max_y);
                }
                let _ = win.set_position(tauri::Position::Physical(
                    tauri::PhysicalPosition::new(next_x, next_y),
                ));
                if let Ok(mut custom) = CUSTOM_GUARD_LOGICAL_POS.lock()
                    && custom.is_some()
                {
                    let s = scale.max(0.5);
                    *custom = Some((f64::from(next_x) / s, f64::from(next_y) / s));
                }
            } else {
                position_guard_window(&app_clone, &win, next_w, next_h);
            }
            #[cfg(target_os = "windows")]
            if let Ok(hwnd) = win.hwnd() {
                let raw_hwnd = hwnd.0 as isize;
                crate::desktop_host::platform::register_host_guard_hwnd(raw_hwnd);
                let _ = crate::desktop_host::exclude_hwnd_from_capture(raw_hwnd);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{resolve_host_guard_layout, should_show_host_guard_banner};

    #[test]
    fn guard_banner_visibility_respects_lan_silent_and_pending_approval() {
        // Pending manual approval MUST always show regardless of mode so `[同意 / 拒绝]` is clickable!
        assert!(should_show_host_guard_banner(true, 0, true, "lan_silent"));
        assert!(should_show_host_guard_banner(true, 0, true, "always_silent"));
        assert!(should_show_host_guard_banner(true, 1, true, "always_silent"));

        // Zero active controllers and no pending approval -> hidden.
        assert!(!should_show_host_guard_banner(false, 0, true, "lan_silent"));
        assert!(!should_show_host_guard_banner(false, 0, false, "always_show"));

        // Default `"lan_silent"`: 100% silent when all controllers are LAN; visible when any WAN/Relay connects.
        assert!(!should_show_host_guard_banner(false, 1, true, "lan_silent"));
        assert!(!should_show_host_guard_banner(false, 2, true, ""));
        assert!(should_show_host_guard_banner(false, 1, false, "lan_silent"));

        // Explicit `"always_show"` & `"always_silent"` overrides.
        assert!(should_show_host_guard_banner(false, 1, true, "always_show"));
        assert!(!should_show_host_guard_banner(false, 1, false, "always_silent"));
    }

    #[test]
    fn guard_banner_layout_resolves_expanded_collapsed_and_pending_dimensions() {
        assert_eq!(resolve_host_guard_layout(false, false), (false, 476.0, 58.0));
        assert_eq!(resolve_host_guard_layout(false, true), (true, 172.0, 36.0));
        assert_eq!(resolve_host_guard_layout(true, false), (false, 476.0, 96.0));
        assert_eq!(resolve_host_guard_layout(true, true), (false, 476.0, 96.0));
    }

    #[test]
    fn guard_banner_default_position_anchors_top_right_across_platforms() {
        // macOS (work_top starts below menu bar, e.g. y = 25): anchors top-right near y = 25 + 12*scale
        let (mx, my) = super::compute_default_guard_top_right_position(
            (0, 25, 1728, 1080),
            (952, 116),
            2.0,
            true,
        );
        assert_eq!(mx, 1728 - 952 - 32);
        assert_eq!(my, 25 + 24);
        assert!(my < 25 + 1080 / 2);

        // Windows / Linux: anchors top-right at work_top + 44*scale (below window caption buttons, never bottom-right)
        let (wx, wy) = super::compute_default_guard_top_right_position(
            (0, 0, 1920, 1040),
            (476, 58),
            1.0,
            false,
        );
        assert_eq!(wx, 1920 - 476 - 16);
        assert_eq!(wy, 44);
        assert!(wy < 1040 / 2);

        // Secondary HiDPI monitor with non-zero negative/positive origin
        let (sx, sy) = super::compute_default_guard_top_right_position(
            (1920, -200, 3840, 840),
            (714, 87),
            1.5,
            false,
        );
        assert_eq!(sx, 3840 - 714 - 24);
        assert_eq!(sy, -200 + 66);
        assert!(sy < -200 + 1040 / 2);
    }
}
