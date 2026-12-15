//! Windows Pre-Login Service (`KuKuRemoteService`) and headless `Winlogon` host runtime.
//!
//! Mirrors `autostart::MacosPreloginStatus` so Windows hosts can accept remote connections at the
//! boot login screen before any user signs in, and cleanly hand off to the user's tray instance
//! once desktop sign-in completes.

use std::fs;
use std::path::{Path, PathBuf};

pub const WINDOWS_SERVICE_NAME: &str = "KuKuRemoteService";
pub const WINDOWS_SYSTEM_HOST_DATA_DIR: &str = r"C:\ProgramData\KuKuRemote\SystemHost";
pub const SOURCE_USER_DIR_FILE: &str = "source_user_data_dir.txt";

#[derive(Debug, Clone, serde::Serialize)]
pub struct WindowsPreloginStatus {
    pub supported: bool,
    pub service_installed: bool,
    pub service_running: bool,
    pub sas_enabled: bool,
}

fn copy_host_profile_files(src_dir: &Path, dst_dir: &Path) {
    let _ = fs::create_dir_all(dst_dir);
    let Ok(entries) = fs::read_dir(src_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if fname == SOURCE_USER_DIR_FILE || fname == "wake.signal" || fname == "prelogin_yield.signal" {
            continue;
        }
        if fname.ends_with(".json") || fname.ends_with(".txt") || fname.ends_with(".key") {
            let _ = fs::copy(&p, dst_dir.join(fname));
        }
    }
    if !src_dir.join("cloud_session.json").is_file() {
        let _ = fs::remove_file(dst_dir.join("cloud_session.json"));
    }
}

pub fn stage_windows_system_host_dir(user_data_dir: &Path) -> Result<PathBuf, String> {
    let sys_dir = PathBuf::from(WINDOWS_SYSTEM_HOST_DATA_DIR);
    fs::create_dir_all(&sys_dir)
        .map_err(|e| format!("unable to create SystemHost directory {}: {e}", sys_dir.display()))?;
    copy_host_profile_files(user_data_dir, &sys_dir);
    let _ = fs::write(
        sys_dir.join(SOURCE_USER_DIR_FILE),
        user_data_dir.to_string_lossy().as_bytes(),
    );

    let sec_path = sys_dir.join("host_security.json");
    let mut sec_json: serde_json::Value = fs::read_to_string(&sec_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    if let Some(obj) = sec_json.as_object_mut() {
        obj.insert("hosting_remembered".into(), serde_json::Value::Bool(true));
        obj.insert("remember_hosting_state".into(), serde_json::Value::Bool(true));
        obj.insert("silent_autostart".into(), serde_json::Value::Bool(true));
    }
    if let Ok(serialized) = serde_json::to_string_pretty(&sec_json) {
        let _ = fs::write(&sec_path, serialized);
    }
    Ok(sys_dir)
}

pub fn sync_from_registered_user_dir_to_system() {
    let sys_dir = PathBuf::from(WINDOWS_SYSTEM_HOST_DATA_DIR);
    let src_marker = sys_dir.join(SOURCE_USER_DIR_FILE);
    let Ok(raw) = fs::read_to_string(&src_marker) else {
        return;
    };
    let user_dir = PathBuf::from(raw.trim());
    if user_dir.is_dir() && user_dir != sys_dir {
        let _ = stage_windows_system_host_dir(&user_dir);
    }
}

#[cfg(target_os = "windows")]
pub fn clear_system_host_cloud_session(user_data_dir: &Path) {
    let sys_dir = PathBuf::from(WINDOWS_SYSTEM_HOST_DATA_DIR);
    if !sys_dir.is_dir() || sys_dir == user_data_dir {
        return;
    }
    let src_matches = fs::read_to_string(sys_dir.join(SOURCE_USER_DIR_FILE))
        .ok()
        .is_some_and(|raw| Path::new(raw.trim()) == user_data_dir);
    let dev_matches = match (
        fs::read_to_string(sys_dir.join("device-id.txt")),
        fs::read_to_string(user_data_dir.join("device-id.txt")),
    ) {
        (Ok(a), Ok(b)) => !a.trim().is_empty() && a.trim() == b.trim(),
        _ => false,
    };
    if !src_matches && !dev_matches {
        return;
    }
    let _ = fs::remove_file(sys_dir.join("cloud_session.json"));
    let _ = fs::write(sys_dir.join("account.json"), b"{\"signed_in\":false}");
}

pub fn sync_cloud_session_back_to_user_dir(sys_dir: &Path) {
    let src_marker = sys_dir.join(SOURCE_USER_DIR_FILE);
    let Ok(raw) = fs::read_to_string(&src_marker) else {
        return;
    };
    let user_dir = PathBuf::from(raw.trim());
    if !user_dir.is_dir() || user_dir == sys_dir {
        return;
    }
    let Some(sys_sess) = kuku_remote::load_cloud_session(sys_dir) else {
        return;
    };
    let Some(user_sess) = kuku_remote::load_cloud_session(&user_dir) else {
        // User signed out while service was running/idle; never resurrect stale SystemHost creds.
        let _ = fs::remove_file(sys_dir.join("cloud_session.json"));
        let _ = fs::write(sys_dir.join("account.json"), b"{\"signed_in\":false}");
        return;
    };
    if user_sess.lease.user_id != sys_sess.lease.user_id {
        return;
    }
    for fname in ["cloud_session.json", "account.json"] {
        let from = sys_dir.join(fname);
        if from.is_file() {
            let _ = fs::copy(&from, user_dir.join(fname));
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn get_windows_prelogin_status() -> WindowsPreloginStatus {
    WindowsPreloginStatus {
        supported: false,
        service_installed: false,
        service_running: false,
        sas_enabled: false,
    }
}

#[cfg(not(target_os = "windows"))]
pub fn install_windows_prelogin_service(_user_data_dir: &Path) -> Result<WindowsPreloginStatus, String> {
    if kuku_remote::portable::is_portable_mode() {
        return Err("便携模式下禁止安装宿主机系统服务".into());
    }
    Err("Windows pre-login service is only supported on Windows".to_owned())
}

#[cfg(not(target_os = "windows"))]
pub fn uninstall_windows_prelogin_service() -> Result<WindowsPreloginStatus, String> {
    Err("Windows pre-login service is only supported on Windows".to_owned())
}

#[cfg(target_os = "windows")]
pub(crate) const HANDOFF_DIR: &str = r"C:\Users\Public\KuKuRemote";

#[cfg(target_os = "windows")]
pub fn notify_prelogin_agent_yield_on_windows() {
    let dir = PathBuf::from(HANDOFF_DIR);
    let prelogin_flag = dir.join("prelogin_listening.flag");
    if !prelogin_flag.exists() {
        return;
    }
    let _ = fs::create_dir_all(&dir);
    let yield_flag = dir.join("user_session_yield.flag");
    let _ = fs::write(&yield_flag, b"yield");
    for _ in 0..96 {
        if !prelogin_flag.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    let _ = fs::remove_file(&yield_flag);
}

#[cfg(target_os = "windows")]
fn query_sas_generation_enabled() -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("reg")
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "query",
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System",
            "/v",
            "SoftwareSASGeneration",
        ])
        .output()
        .ok()
        .is_some_and(|o| {
            let s = String::from_utf8_lossy(&o.stdout);
            o.status.success() && (s.contains("0x1") || s.contains("0x3"))
        })
}

#[cfg(target_os = "windows")]
pub fn get_windows_prelogin_status() -> WindowsPreloginStatus {
    use windows::core::PCWSTR;
    use windows::Win32::System::Services::{
        CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceStatus,
        SC_MANAGER_CONNECT, SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_STATUS,
    };

    let mut installed = false;
    let mut running = false;
    let svc_name: Vec<u16> = WINDOWS_SERVICE_NAME
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        if let Ok(scm) = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT) {
            if let Ok(svc) = OpenServiceW(scm, PCWSTR(svc_name.as_ptr()), SERVICE_QUERY_STATUS) {
                installed = true;
                let mut status = SERVICE_STATUS::default();
                if QueryServiceStatus(svc, &mut status).is_ok() {
                    running = status.dwCurrentState == SERVICE_RUNNING;
                }
                let _ = CloseServiceHandle(svc);
            }
            let _ = CloseServiceHandle(scm);
        }
    }
    WindowsPreloginStatus {
        supported: true,
        service_installed: installed,
        service_running: running,
        sas_enabled: query_sas_generation_enabled(),
    }
}

#[cfg(target_os = "windows")]
fn lock_down_system_host_dir_acl() {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let _ = fs::create_dir_all(WINDOWS_SYSTEM_HOST_DATA_DIR);
    // Restrict SystemHost (containing the 256-bit UAC bridge secret & host credentials) strictly to
    // NT AUTHORITY\SYSTEM (S-1-5-18) and Builtin Administrators (S-1-5-32-544).
    let _ = std::process::Command::new("icacls")
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            WINDOWS_SYSTEM_HOST_DATA_DIR,
            "/inheritance:r",
            "/grant:r",
            "*S-1-5-18:(OI)(CI)F",
            "*S-1-5-32-544:(OI)(CI)F",
        ])
        .output();
}

#[cfg(target_os = "windows")]
pub fn apply_windows_prelogin_install_elevated(user_data_dir: &Path) -> Result<(), String> {
    apply_windows_service_install_elevated_opt(Some(user_data_dir))
}

#[cfg(target_os = "windows")]
pub fn stop_and_wait_windows_service_stopped(max_wait_ms: u64) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::System::Services::{
        CloseServiceHandle, ControlService, OpenSCManagerW, OpenServiceW, QueryServiceStatus,
        SC_MANAGER_CONNECT, SERVICE_CONTROL_STOP, SERVICE_QUERY_STATUS, SERVICE_STATUS,
        SERVICE_STOP, SERVICE_STOPPED,
    };

    let svc_name: Vec<u16> = WINDOWS_SERVICE_NAME
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(max_wait_ms);
    unsafe {
        let Ok(scm) = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT) else {
            return false;
        };
        let Ok(svc) = OpenServiceW(
            scm,
            PCWSTR(svc_name.as_ptr()),
            SERVICE_STOP | SERVICE_QUERY_STATUS,
        ) else {
            let _ = CloseServiceHandle(scm);
            return true;
        };
        let mut status = SERVICE_STATUS::default();
        if QueryServiceStatus(svc, &mut status).is_ok() && status.dwCurrentState == SERVICE_STOPPED {
            let _ = CloseServiceHandle(svc);
            let _ = CloseServiceHandle(scm);
            return true;
        }
        let _ = ControlService(svc, SERVICE_CONTROL_STOP, &mut status);
        loop {
            if QueryServiceStatus(svc, &mut status).is_ok()
                && status.dwCurrentState == SERVICE_STOPPED
            {
                let _ = CloseServiceHandle(svc);
                let _ = CloseServiceHandle(scm);
                return true;
            }
            if std::time::Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(80));
        }
        let _ = CloseServiceHandle(svc);
        let _ = CloseServiceHandle(scm);
    }
    false
}

#[cfg(target_os = "windows")]
pub fn start_and_wait_windows_service_running(max_wait_ms: u64) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::System::Services::{
        CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceStatus, StartServiceW,
        SC_MANAGER_CONNECT, SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_START, SERVICE_STATUS,
        SERVICE_STOP_PENDING,
    };

    let svc_name: Vec<u16> = WINDOWS_SERVICE_NAME
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(max_wait_ms);
    unsafe {
        let Ok(scm) = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT) else {
            return false;
        };
        let Ok(svc) = OpenServiceW(
            scm,
            PCWSTR(svc_name.as_ptr()),
            SERVICE_START | SERVICE_QUERY_STATUS,
        ) else {
            let _ = CloseServiceHandle(scm);
            return false;
        };
        let mut status = SERVICE_STATUS::default();
        while QueryServiceStatus(svc, &mut status).is_ok()
            && status.dwCurrentState == SERVICE_STOP_PENDING
            && std::time::Instant::now() < deadline
        {
            std::thread::sleep(std::time::Duration::from_millis(80));
        }
        if QueryServiceStatus(svc, &mut status).is_ok() && status.dwCurrentState == SERVICE_RUNNING {
            let _ = CloseServiceHandle(svc);
            let _ = CloseServiceHandle(scm);
            return true;
        }
        let _ = StartServiceW(svc, None);
        loop {
            if QueryServiceStatus(svc, &mut status).is_ok()
                && status.dwCurrentState == SERVICE_RUNNING
            {
                let _ = CloseServiceHandle(svc);
                let _ = CloseServiceHandle(scm);
                return true;
            }
            if std::time::Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(80));
        }
        let _ = CloseServiceHandle(svc);
        let _ = CloseServiceHandle(scm);
    }
    false
}

#[cfg(target_os = "windows")]
fn apply_windows_service_install_elevated_opt(user_data_dir: Option<&Path>) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let exe_raw = std::env::current_exe()
        .map_err(|e| format!("unable to locate executable: {e}"))?;
    let exe_resolved = fs::canonicalize(&exe_raw).unwrap_or(exe_raw);
    let exe = crate::autostart::normalize_windows_exe_path(&exe_resolved.to_string_lossy());

    if let Some(dir) = user_data_dir {
        stage_windows_system_host_dir(dir)?;
    } else {
        let _ = fs::create_dir_all(WINDOWS_SYSTEM_HOST_DATA_DIR);
    }
    lock_down_system_host_dir_acl();

    let _ = std::process::Command::new("reg")
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "add",
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System",
            "/v",
            "SoftwareSASGeneration",
            "/t",
            "REG_DWORD",
            "/d",
            "3",
            "/f",
        ])
        .output();

    let bin_value = format!("\"{exe}\" --windows-service");
    let exists = get_windows_prelogin_status().service_installed;
    if exists {
        let _ = stop_and_wait_windows_service_stopped(5_000);
        let cfg_out = std::process::Command::new("sc")
            .creation_flags(CREATE_NO_WINDOW)
            .args([
                "config",
                WINDOWS_SERVICE_NAME,
                "binPath=",
                &bin_value,
                "start=",
                "auto",
                "obj=",
                "LocalSystem",
                "DisplayName=",
                "KuKu Remote Pre-Login Service",
            ])
            .output()
            .map_err(|e| format!("failed to invoke sc config: {e}"))?;
        if !cfg_out.status.success() {
            let msg = String::from_utf8_lossy(&cfg_out.stdout);
            return Err(format!(
                "failed to reconfigure Windows service: {}",
                msg.trim()
            ));
        }
    } else {
        let create_out = std::process::Command::new("sc")
            .creation_flags(CREATE_NO_WINDOW)
            .args([
                "create",
                WINDOWS_SERVICE_NAME,
                "binPath=",
                &bin_value,
                "start=",
                "auto",
                "obj=",
                "LocalSystem",
                "DisplayName=",
                "KuKu Remote Pre-Login Service",
            ])
            .output()
            .map_err(|e| format!("failed to invoke sc create: {e}"))?;
        if !create_out.status.success() {
            let msg = String::from_utf8_lossy(&create_out.stdout);
            return Err(format!("failed to register Windows service: {}", msg.trim()));
        }
    }

    let _ = std::process::Command::new("sc")
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "description",
            WINDOWS_SERVICE_NAME,
            "Provides KuKu Remote pre-login screen and input access before Windows user sign-in.",
        ])
        .output();
    let _ = std::process::Command::new("sc")
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "failure",
            WINDOWS_SERVICE_NAME,
            "reset=",
            "60",
            "actions=",
            "restart/3000/restart/5000/restart/10000",
        ])
        .output();

    let started = start_and_wait_windows_service_running(4_500);
    if started {
        let stamp_path = PathBuf::from(WINDOWS_SYSTEM_HOST_DATA_DIR).join("service_stamp.json");
        let stamp = serde_json::json!({
            "version": kuku_proto::native_build_version(),
            "exe": exe,
        });
        if let Ok(bytes) = serde_json::to_vec(&stamp) {
            let _ = fs::write(&stamp_path, bytes);
        }
    }

    Ok(())
}

#[cfg(target_os = "windows")]
pub fn ensure_windows_uac_service_installed_and_running(user_data_dir: Option<&Path>) {
    if kuku_remote::portable::is_portable_mode() {
        return;
    }
    if !crate::desktop_host::is_process_elevated() {
        return;
    }
    crate::desktop_host::ensure_windows_firewall_rules_if_elevated();
    let Ok(exe_raw) = std::env::current_exe() else {
        return;
    };
    let exe_resolved = fs::canonicalize(&exe_raw).unwrap_or(exe_raw);
    let cur_exe = crate::autostart::normalize_windows_exe_path(&exe_resolved.to_string_lossy());
    let cur_ver = kuku_proto::native_build_version();

    let st = get_windows_prelogin_status();
    let stamp_path = PathBuf::from(WINDOWS_SYSTEM_HOST_DATA_DIR).join("service_stamp.json");
    let stamp_matches = fs::read_to_string(&stamp_path)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .is_some_and(|v| {
            let v_ver = v.get("version").and_then(|x| x.as_str()).unwrap_or("");
            let v_exe_raw = v.get("exe").and_then(|x| x.as_str()).unwrap_or("");
            let v_exe = crate::autostart::normalize_windows_exe_path(v_exe_raw);
            v_ver == cur_ver && v_exe.eq_ignore_ascii_case(&cur_exe)
        });

    if st.service_installed && stamp_matches {
        if let Some(dir) = user_data_dir {
            let src_marker = PathBuf::from(WINDOWS_SYSTEM_HOST_DATA_DIR).join(SOURCE_USER_DIR_FILE);
            if !src_marker.is_file() {
                let _ = stage_windows_system_host_dir(dir);
                lock_down_system_host_dir_acl();
            }
        }
        if st.service_running || start_and_wait_windows_service_running(3_500) {
            return;
        }
    }

    let _ = apply_windows_service_install_elevated_opt(user_data_dir);
}

#[cfg(target_os = "windows")]
static LAST_UAC_SERVICE_NUDGE_MS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

#[cfg(target_os = "windows")]
pub fn nudge_ensure_uac_service_async() {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let prev = LAST_UAC_SERVICE_NUDGE_MS.load(std::sync::atomic::Ordering::Relaxed);
    if now_ms.saturating_sub(prev) < 5_000 {
        return;
    }
    if LAST_UAC_SERVICE_NUDGE_MS
        .compare_exchange(
            prev,
            now_ms,
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::Relaxed,
        )
        .is_ok()
    {
        std::thread::spawn(|| {
            ensure_windows_uac_service_installed_and_running(None);
        });
    }
}

#[cfg(target_os = "windows")]
pub fn apply_windows_prelogin_uninstall_elevated() -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let _ = std::process::Command::new("sc")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["stop", WINDOWS_SERVICE_NAME])
        .output();
    std::thread::sleep(std::time::Duration::from_millis(400));
    let _ = std::process::Command::new("sc")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["delete", WINDOWS_SERVICE_NAME])
        .output();
    let _ = fs::remove_dir_all(r"C:\ProgramData\KuKuRemote");
    let _ = fs::remove_dir_all(HANDOFF_DIR);
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn install_windows_prelogin_service(user_data_dir: &Path) -> Result<WindowsPreloginStatus, String> {
    if kuku_remote::portable::is_portable_mode() {
        return Err("便携模式下禁止安装宿主机系统服务".into());
    }
    let _ = crate::autostart::set_autostart_enabled(true);
    let perm = crate::desktop_host::permission_status();
    if perm.is_elevated {
        apply_windows_prelogin_install_elevated(user_data_dir)?;
        for _ in 0..8 {
            let st = get_windows_prelogin_status();
            if st.service_running {
                return Ok(st);
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        return Ok(get_windows_prelogin_status());
    }

    let exe_raw = std::env::current_exe()
        .map_err(|e| format!("unable to locate executable: {e}"))?;
    let exe_resolved = fs::canonicalize(&exe_raw).unwrap_or(exe_raw);
    let exe = crate::autostart::normalize_windows_exe_path(&exe_resolved.to_string_lossy());
    let arg_str = format!(
        "--install-windows-prelogin \"{}\"",
        user_data_dir.to_string_lossy().trim_end_matches('\\')
    );
    if !run_elevated_self_command(&exe, &arg_str) {
        return Err("UAC administrator authorization was declined or failed".to_owned());
    }
    for _ in 0..30 {
        std::thread::sleep(std::time::Duration::from_millis(300));
        let st = get_windows_prelogin_status();
        if st.service_installed && st.service_running {
            return Ok(st);
        }
    }
    let st = get_windows_prelogin_status();
    if st.service_installed {
        Ok(st)
    } else {
        Err("Windows pre-login service did not finish starting in time".to_owned())
    }
}

#[cfg(target_os = "windows")]
pub fn uninstall_windows_prelogin_service() -> Result<WindowsPreloginStatus, String> {
    let perm = crate::desktop_host::permission_status();
    if perm.is_elevated {
        apply_windows_prelogin_uninstall_elevated()?;
        return Ok(get_windows_prelogin_status());
    }
    let exe_raw = std::env::current_exe()
        .map_err(|e| format!("unable to locate executable: {e}"))?;
    let exe_resolved = fs::canonicalize(&exe_raw).unwrap_or(exe_raw);
    let exe = crate::autostart::normalize_windows_exe_path(&exe_resolved.to_string_lossy());
    if !run_elevated_self_command(&exe, "--uninstall-windows-prelogin") {
        return Err("UAC administrator authorization was declined or failed".to_owned());
    }
    for _ in 0..25 {
        std::thread::sleep(std::time::Duration::from_millis(300));
        let st = get_windows_prelogin_status();
        if !st.service_installed {
            return Ok(st);
        }
    }
    Ok(get_windows_prelogin_status())
}

#[cfg(target_os = "windows")]
fn run_elevated_self_command(exe: &str, params: &str) -> bool {
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            hwnd: *mut std::ffi::c_void,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }
    let verb: Vec<u16> = "runas\0".encode_utf16().collect();
    let file: Vec<u16> = exe.encode_utf16().chain(std::iter::once(0)).collect();
    let args: Vec<u16> = params.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            args.as_ptr(),
            std::ptr::null(),
            0,
        ) > 32
    }
}

#[cfg(target_os = "windows")]
fn is_console_session_user_logged_in(session_id: u32) -> bool {
    use windows::Win32::System::RemoteDesktop::{
        WTSActive, WTSConnectState, WTSFreeMemory, WTSQuerySessionInformationW,
        WTS_CONNECTSTATE_CLASS, WTS_CURRENT_SERVER_HANDLE,
    };

    if session_id == 0 || session_id == 0xFFFF_FFFF {
        return false;
    }
    unsafe {
        let mut buf = windows::core::PWSTR::null();
        let mut bytes: u32 = 0;
        let ok = WTSQuerySessionInformationW(
            Some(WTS_CURRENT_SERVER_HANDLE),
            session_id,
            WTSConnectState,
            &mut buf,
            &mut bytes,
        )
        .is_ok();
        if !ok || buf.is_null() {
            return false;
        }
        let state = if bytes as usize >= std::mem::size_of::<WTS_CONNECTSTATE_CLASS>() {
            *(buf.0 as *const WTS_CONNECTSTATE_CLASS)
        } else {
            WTS_CONNECTSTATE_CLASS(-1)
        };
        WTSFreeMemory(buf.0 as *mut _);
        state == WTSActive
    }
}

/// Runs the pure headless KRP + KuKu Cloud Mesh host loop inside the Windows `Winlogon` console
/// session without initializing Edge WebView2 or any Win32 GUI window.
#[cfg(target_os = "windows")]
pub fn run_headless_loginwindow_agent() {
    crate::desktop_host::mark_system_desktop_worker_mode();
    crate::desktop_host::init_process_dpi_awareness();
    let headless_vdd_on = crate::win_vdd::read_headless_vdd_flag();
    crate::desktop_host::init_headless_virtual_display_enabled(headless_vdd_on);
    if headless_vdd_on {
        std::thread::Builder::new()
            .name("kuku-prelogin-vdd".into())
            .spawn(|| {
                let _ = crate::desktop_host::ensure_headless_virtual_display_if_needed();
            })
            .ok();
    }
    let sys_dir = PathBuf::from(WINDOWS_SYSTEM_HOST_DATA_DIR);
    let _ = fs::create_dir_all(&sys_dir);
    kuku_proto::init_diagnostic_logger(
        "kuku-remote-prelogin",
        &kuku_proto::native_build_version(),
        &sys_dir,
    );
    let handoff = PathBuf::from(HANDOFF_DIR);
    let _ = fs::create_dir_all(&handoff);
    let listening_flag = handoff.join("prelogin_listening.flag");
    let yield_flag = handoff.join("user_session_yield.flag");
    let _ = fs::write(&listening_flag, b"active");

    let Ok(rt) = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    else {
        let _ = fs::remove_file(&listening_flag);
        return;
    };

    rt.block_on(async move {
        let state = crate::RemoteAppState::with_data_dir(sys_dir.clone());
        let boot_cloud_url = state
            .account
            .read()
            .ok()
            .and_then(|a| a.cloud_url.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| kuku_proto::DEFAULT_OFFICIAL_CLOUD_URL.to_owned());
        let _ = kuku_remote::refresh_network_profile_from_cloud(&boot_cloud_url).await;

        refresh_headless_session_if_needed(&state).await;
        crate::ops::force_start_loginwindow_hosting(&state);

        #[cfg(feature = "role-agent")]
        let mut last_lan_addrs = state.agent_backend.lan_addrs_if_listening();

        let mut tick: u64 = 0;
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(40)).await;
            tick = tick.wrapping_add(1);

            if yield_flag.exists() {
                break;
            }

            // Re-sync LAN addresses & Cloud Mesh when Ethernet/Wi-Fi finishes DHCP after reboot
            if tick.is_multiple_of(100) {
                #[cfg(feature = "role-agent")]
                {
                    let cur_addrs = state.agent_backend.lan_addrs_if_listening();
                    let need_rebind = state.agent_backend.krp_port() == 0 || cur_addrs != last_lan_addrs;
                    if need_rebind {
                        last_lan_addrs = cur_addrs;
                        refresh_headless_session_if_needed(&state).await;
                        crate::ops::force_start_loginwindow_hosting(&state);
                    }
                }
            }
        }

        sync_cloud_session_back_to_user_dir(&sys_dir);
        crate::desktop_host::set_privacy_blackout(false);
        crate::desktop_host::restore_all_display_resolutions();
        crate::desktop_host::release_all_modifiers();
        let _ = crate::ops::stop_all_agent_sessions_inner(&state, "user_session_takeover");
        let _ = fs::remove_file(&listening_flag);
        let _ = fs::remove_file(&yield_flag);
    });
}

#[cfg(target_os = "windows")]
async fn refresh_headless_session_if_needed(state: &crate::RemoteAppState) {
    let needs_refresh = state
        .account
        .read()
        .map(|a| !a.signed_in && a.refresh_token.is_some())
        .unwrap_or(false);
    if !needs_refresh {
        return;
    }
    let Some(persisted) = kuku_remote::load_cloud_session(&state.data_dir) else {
        return;
    };
    if persisted.refresh_token.trim().is_empty() {
        return;
    }
    let client = kuku_remote::CloudClient::new(&persisted.cloud_base_url);
    if let Ok(res) = client
        .refresh_session(&persisted.refresh_token, &state.device_id)
        .await
    {
        let updated = kuku_remote::PersistedCloudSession {
            cloud_base_url: persisted.cloud_base_url.clone(),
            access_token: res.access_token.clone(),
            refresh_token: res.refresh_token.clone(),
            lease: res.lease.clone(),
        };
        let _ = kuku_remote::save_cloud_session(&state.data_dir, &updated);
        if let Ok(mut acc) = state.account.write() {
            acc.signed_in = true;
            acc.email = Some(res.lease.email.clone());
            acc.display_name = Some(res.lease.display_name.clone());
            acc.cloud_url = Some(persisted.cloud_base_url);
            acc.device_id = state.device_id.clone();
            acc.access_token = Some(res.access_token);
            acc.refresh_token = Some(res.refresh_token);
            acc.lease = Some(res.lease);
            acc.policy = res.policy;
        }
        sync_cloud_session_back_to_user_dir(&state.data_dir);
    }
}

#[cfg(target_os = "windows")]
static SERVICE_STOP_REQUESTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(target_os = "windows")]
static SERVICE_STATUS_HANDLE_RAW: std::sync::atomic::AtomicIsize =
    std::sync::atomic::AtomicIsize::new(0);
#[cfg(target_os = "windows")]
static SERVICE_WAKE_PAIR: std::sync::OnceLock<(std::sync::Mutex<bool>, std::sync::Condvar)> =
    std::sync::OnceLock::new();

#[cfg(target_os = "windows")]
fn notify_service_loop_wakeup() {
    let pair = SERVICE_WAKE_PAIR
        .get_or_init(|| (std::sync::Mutex::new(false), std::sync::Condvar::new()));
    if let Ok(mut ready) = pair.0.lock() {
        *ready = true;
        pair.1.notify_all();
    }
}

#[cfg(target_os = "windows")]
pub fn run_windows_service_entry() {
    use windows::core::PWSTR;
    use windows::Win32::System::Services::{
        StartServiceCtrlDispatcherW, SERVICE_TABLE_ENTRYW,
    };

    let mut name_w: Vec<u16> = WINDOWS_SERVICE_NAME
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let table = [
        SERVICE_TABLE_ENTRYW {
            lpServiceName: PWSTR(name_w.as_mut_ptr()),
            lpServiceProc: Some(kuku_service_main),
        },
        SERVICE_TABLE_ENTRYW {
            lpServiceName: PWSTR::null(),
            lpServiceProc: None,
        },
    ];
    unsafe {
        let _ = StartServiceCtrlDispatcherW(table.as_ptr());
    }
}

#[cfg(target_os = "windows")]
unsafe extern "system" fn kuku_service_ctrl_handler(
    control: u32,
    _event_type: u32,
    _event_data: *mut std::ffi::c_void,
    _context: *mut std::ffi::c_void,
) -> u32 {
    use windows::Win32::Foundation::NO_ERROR;
    use windows::Win32::System::Services::{
        SERVICE_CONTROL_INTERROGATE, SERVICE_CONTROL_SESSIONCHANGE, SERVICE_CONTROL_SHUTDOWN,
        SERVICE_CONTROL_STOP,
    };

    if control == SERVICE_CONTROL_STOP || control == SERVICE_CONTROL_SHUTDOWN {
        SERVICE_STOP_REQUESTED.store(true, std::sync::atomic::Ordering::SeqCst);
        let handoff = PathBuf::from(HANDOFF_DIR);
        let _ = fs::create_dir_all(&handoff);
        let _ = fs::write(handoff.join("user_session_yield.flag"), b"service_stop");
        notify_service_loop_wakeup();
    } else if control == SERVICE_CONTROL_SESSIONCHANGE {
        notify_service_loop_wakeup();
    } else if control == SERVICE_CONTROL_INTERROGATE {
        return NO_ERROR.0;
    }
    NO_ERROR.0
}

#[cfg(target_os = "windows")]
fn report_scm_state(
    state: windows::Win32::System::Services::SERVICE_STATUS_CURRENT_STATE,
    controls: u32,
) {
    use windows::Win32::Foundation::NO_ERROR;
    use windows::Win32::System::Services::{
        SetServiceStatus, SERVICE_STATUS, SERVICE_STATUS_HANDLE, SERVICE_WIN32_OWN_PROCESS,
    };

    let raw = SERVICE_STATUS_HANDLE_RAW.load(std::sync::atomic::Ordering::SeqCst);
    if raw == 0 {
        return;
    }
    let handle = SERVICE_STATUS_HANDLE(raw as *mut std::ffi::c_void);
    let status = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: state,
        dwControlsAccepted: controls,
        dwWin32ExitCode: NO_ERROR.0,
        dwServiceSpecificExitCode: 0,
        dwCheckPoint: 0,
        dwWaitHint: 2000,
    };
    unsafe {
        let _ = SetServiceStatus(handle, &status);
    }
}

#[cfg(target_os = "windows")]
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct WinLuid {
    low_part: u32,
    high_part: i32,
}

#[cfg(target_os = "windows")]
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct WinLuidAndAttributes {
    luid: WinLuid,
    attributes: u32,
}

#[cfg(target_os = "windows")]
#[repr(C)]
struct WinTokenPrivileges1 {
    privilege_count: u32,
    privileges: [WinLuidAndAttributes; 1],
}

#[cfg(target_os = "windows")]
#[repr(C)]
struct WinWtsProcessInfoW {
    session_id: u32,
    process_id: u32,
    p_process_name: *mut u16,
    p_user_sid: *mut std::ffi::c_void,
}

#[cfg(target_os = "windows")]
#[link(name = "advapi32")]
unsafe extern "system" {
    fn LookupPrivilegeValueW(
        lp_system_name: *const u16,
        lp_name: *const u16,
        lp_luid: *mut WinLuid,
    ) -> i32;
    fn AdjustTokenPrivileges(
        token_handle: *mut std::ffi::c_void,
        disable_all_privileges: i32,
        new_state: *const WinTokenPrivileges1,
        buffer_length: u32,
        previous_state: *mut std::ffi::c_void,
        return_length: *mut u32,
    ) -> i32;
}

#[cfg(target_os = "windows")]
#[link(name = "wtsapi32")]
unsafe extern "system" {
    fn WTSEnumerateProcessesW(
        h_server: *mut std::ffi::c_void,
        reserved: u32,
        version: u32,
        pp_process_info: *mut *mut WinWtsProcessInfoW,
        p_count: *mut u32,
    ) -> i32;
    fn WTSFreeMemory(p_memory: *mut std::ffi::c_void);
}

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetExitCodeProcess(h_process: *mut std::ffi::c_void, lp_exit_code: *mut u32) -> i32;
    fn ProcessIdToSessionId(dw_process_id: u32, p_session_id: *mut u32) -> i32;
}

#[cfg(target_os = "windows")]
fn enable_token_privileges(tok: windows::Win32::Foundation::HANDLE) {
    const SE_PRIVILEGE_ENABLED: u32 = 0x0000_0002;
    for priv_name in [
        "SeDebugPrivilege",
        "SeTcbPrivilege",
        "SeAssignPrimaryTokenPrivilege",
        "SeIncreaseQuotaPrivilege",
    ] {
        let wide: Vec<u16> = priv_name.encode_utf16().chain(std::iter::once(0)).collect();
        let mut luid = WinLuid::default();
        unsafe {
            if LookupPrivilegeValueW(std::ptr::null(), wide.as_ptr(), &mut luid) != 0 {
                let tp = WinTokenPrivileges1 {
                    privilege_count: 1,
                    privileges: [WinLuidAndAttributes {
                        luid,
                        attributes: SE_PRIVILEGE_ENABLED,
                    }],
                };
                let _ = AdjustTokenPrivileges(
                    tok.0,
                    0,
                    &tp,
                    std::mem::size_of::<WinTokenPrivileges1>() as u32,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                );
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn find_session_winlogon_pid(console_sid: u32) -> Option<u32> {
    unsafe {
        let mut p_info: *mut WinWtsProcessInfoW = std::ptr::null_mut();
        let mut count: u32 = 0;
        if WTSEnumerateProcessesW(std::ptr::null_mut(), 0, 1, &mut p_info, &mut count) == 0
            || p_info.is_null()
        {
            return None;
        }
        let mut found_pid = None;
        let entries = std::slice::from_raw_parts(p_info, count as usize);
        for entry in entries {
            if entry.session_id != console_sid || entry.p_process_name.is_null() {
                continue;
            }
            let mut len = 0usize;
            while *entry.p_process_name.add(len) != 0 && len < 260 {
                len += 1;
            }
            let name =
                String::from_utf16_lossy(std::slice::from_raw_parts(entry.p_process_name, len));
            if name.eq_ignore_ascii_case("winlogon.exe") && entry.process_id > 0 {
                found_pid = Some(entry.process_id);
                break;
            }
        }
        WTSFreeMemory(p_info.cast());
        found_pid
    }
}

#[cfg(target_os = "windows")]
fn duplicate_interactive_session_system_token(
    console_sid: u32,
) -> Option<windows::Win32::Foundation::HANDLE> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{
        DuplicateTokenEx, SecurityImpersonation, SetTokenInformation, TokenPrimary,
        TokenSessionId, TokenUIAccess, TOKEN_ALL_ACCESS, TOKEN_ADJUST_PRIVILEGES, TOKEN_DUPLICATE,
        TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_INFORMATION,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    unsafe {
        let mut self_tok = HANDLE::default();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut self_tok,
        )
        .is_ok()
        {
            enable_token_privileges(self_tok);
            let _ = CloseHandle(self_tok);
        }

        // Prefer duplicating the interactive session's `winlogon.exe` primary token so the spawned
        // worker inherits the exact console-session WindowStation / Desktop security context.
        let mut primary_tok = HANDLE::default();
        if let Some(wl_pid) = find_session_winlogon_pid(console_sid) {
            let proc_res = OpenProcess(PROCESS_QUERY_INFORMATION, false, wl_pid)
                .or_else(|_| OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, wl_pid));
            if let Ok(wl_proc) = proc_res {
                let mut wl_tok = HANDLE::default();
                let opened = OpenProcessToken(
                    wl_proc,
                    TOKEN_DUPLICATE | TOKEN_QUERY,
                    &mut wl_tok,
                )
                .is_ok();
                let _ = CloseHandle(wl_proc);
                if opened {
                    let mut cand = HANDLE::default();
                    if DuplicateTokenEx(
                        wl_tok,
                        TOKEN_ALL_ACCESS,
                        None,
                        SecurityImpersonation,
                        TokenPrimary,
                        &mut cand,
                    )
                    .is_ok()
                    {
                        primary_tok = cand;
                    }
                    let _ = CloseHandle(wl_tok);
                }
            }
        }

        // Fallback: duplicate the current `SYSTEM` token and assign `TokenSessionId = console_sid`.
        if primary_tok.is_invalid() || primary_tok.0.is_null() {
            let mut cur_tok = HANDLE::default();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_ALL_ACCESS, &mut cur_tok).is_err() {
                return None;
            }
            let mut cand = HANDLE::default();
            let dup_ok = DuplicateTokenEx(
                cur_tok,
                TOKEN_ALL_ACCESS,
                None,
                SecurityImpersonation,
                TokenPrimary,
                &mut cand,
            )
            .is_ok();
            let _ = CloseHandle(cur_tok);
            if !dup_ok {
                return None;
            }
            let sid_bytes = console_sid;
            if SetTokenInformation(
                cand,
                TokenSessionId,
                (&sid_bytes as *const u32) as *const std::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            )
            .is_err()
            {
                let _ = CloseHandle(cand);
                return None;
            }
            primary_tok = cand;
        }

        let ui_access: u32 = 1;
        let _ = SetTokenInformation(
            primary_tok,
            TokenUIAccess,
            (&ui_access as *const u32) as *const std::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        );
        enable_token_privileges(primary_tok);
        Some(primary_tok)
    }
}

#[cfg(any(target_os = "windows", test))]
fn sanitize_desktop_arg(raw: &str) -> String {
    let trimmed = raw.trim();
    let cleaned: String = trimmed
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(*c, '_' | '-' | '.'))
        .take(64)
        .collect();
    if cleaned.is_empty() {
        "Winlogon".to_owned()
    } else {
        cleaned
    }
}

#[cfg(target_os = "windows")]
fn spawn_console_system_worker_on_desktop(
    console_sid: u32,
    desktop_short_name: &str,
    cli_args: &str,
) -> Option<(windows::Win32::Foundation::HANDLE, u32)> {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        CreateProcessAsUserW, CREATE_NO_WINDOW, PROCESS_INFORMATION, STARTUPINFOW,
    };

    let exe_raw = std::env::current_exe().ok()?;
    let exe_resolved = fs::canonicalize(&exe_raw).unwrap_or(exe_raw);
    let exe = crate::autostart::normalize_windows_exe_path(&exe_resolved.to_string_lossy());
    let mut cmd_w: Vec<u16> = format!("\"{exe}\" {cli_args}")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let clean_desk = sanitize_desktop_arg(desktop_short_name);
    let mut desktop_w: Vec<u16> = format!("winsta0\\{clean_desk}")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        let dup_tok = duplicate_interactive_session_system_token(console_sid)?;
        let si = STARTUPINFOW {
            cb: std::mem::size_of::<STARTUPINFOW>() as u32,
            lpDesktop: PWSTR(desktop_w.as_mut_ptr()),
            ..Default::default()
        };
        let mut pi = PROCESS_INFORMATION::default();
        let launched = CreateProcessAsUserW(
            Some(dup_tok),
            PCWSTR::null(),
            Some(PWSTR(cmd_w.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_NO_WINDOW,
            None,
            PCWSTR::null(),
            &si,
            &mut pi,
        )
        .is_ok();
        let _ = CloseHandle(dup_tok);
        if !launched {
            return None;
        }
        let _ = CloseHandle(pi.hThread);
        Some((pi.hProcess, pi.dwProcessId))
    }
}

#[cfg(target_os = "windows")]
fn spawn_console_system_worker(
    console_sid: u32,
    cli_args: &str,
) -> Option<windows::Win32::Foundation::HANDLE> {
    spawn_console_system_worker_on_desktop(console_sid, "default", cli_args).map(|(h, _)| h)
}

#[cfg(target_os = "windows")]
fn process_pending_system_ota_rollback_request(handoff: &Path) {
    use std::io::Read as _;

    let req_path = handoff.join("ota_rollback_request.json");
    if !req_path.is_file() {
        return;
    }
    let raw_req = fs::read_to_string(&req_path).ok();
    let _ = fs::remove_file(&req_path);
    let Some(raw_req) = raw_req else {
        return;
    };
    let Ok(req) = serde_json::from_str::<crate::ota_rollback::WindowsRollbackRequest>(&raw_req)
    else {
        return;
    };
    let now_ms = crate::ota_updater::now_epoch_ms();
    if now_ms.saturating_sub(req.requested_at_ms) > 120_000 {
        return;
    }

    let sys_root = PathBuf::from(WINDOWS_SYSTEM_HOST_DATA_DIR);
    let sys_rb_root = sys_root.join(crate::ota_rollback::ROLLBACK_DIR_NAME);
    let manifest_path = sys_rb_root.join("trusted_rollback_manifest.json");
    let Ok(raw_manifest) = fs::read_to_string(&manifest_path) else {
        return;
    };
    let Ok(manifest) =
        serde_json::from_str::<crate::ota_rollback::TrustedSystemRollbackManifest>(&raw_manifest)
    else {
        return;
    };
    if manifest.from_version != req.from_version || manifest.to_version != req.to_version {
        return;
    }

    let backup_path = PathBuf::from(&manifest.backup_path);
    let Ok(canon_backup) = fs::canonicalize(&backup_path) else {
        return;
    };
    let Ok(canon_rb_root) = fs::canonicalize(&sys_rb_root) else {
        return;
    };
    if !canon_backup.starts_with(&canon_rb_root) || !canon_backup.is_file() {
        return;
    }

    let cur_exe_norm = std::env::current_exe()
        .ok()
        .map(|p| crate::autostart::normalize_windows_exe_path(&p.to_string_lossy()))
        .unwrap_or_default();
    let target_norm = crate::autostart::normalize_windows_exe_path(&manifest.target_exe);
    if cur_exe_norm.is_empty() || !cur_exe_norm.eq_ignore_ascii_case(&target_norm) {
        return;
    }

    let mut magic = [0u8; 2];
    if fs::File::open(&canon_backup)
        .and_then(|mut f| f.read_exact(&mut magic))
        .is_err()
        || &magic != b"MZ"
    {
        return;
    }
    let Ok((actual_sha, _)) = crate::ota_updater::compute_file_sha256_streaming(&canon_backup)
    else {
        return;
    };
    if actual_sha != manifest.backup_sha256.trim().to_ascii_lowercase() {
        return;
    }

    let target_exe = PathBuf::from(&target_norm);
    let Some(exe_dir) = target_exe.parent() else {
        return;
    };
    let dir_staging = exe_dir.join("kuku-remote-app.staging.exe");
    let mut old_exe = exe_dir.join("kuku-remote-app.old.exe");
    if fs::copy(&canon_backup, &dir_staging).is_err() {
        return;
    }
    let _ = fs::remove_file(&old_exe);
    if old_exe.exists() {
        old_exe = exe_dir.join(format!("kuku-remote-app.old.{now_ms}.exe"));
    }
    if fs::rename(&target_exe, &old_exe).is_err() {
        let _ = fs::remove_file(&dir_staging);
        return;
    }
    if fs::rename(&dir_staging, &target_exe).is_err() {
        let _ = fs::rename(&old_exe, &target_exe);
        return;
    }

    let stamp_path = sys_root.join("service_stamp.json");
    let stamp = serde_json::json!({
        "version": manifest.from_version,
        "exe": target_norm,
    });
    if let Ok(bytes) = serde_json::to_vec(&stamp) {
        let _ = fs::write(&stamp_path, bytes);
    }
    let _ = fs::remove_file(&manifest_path);

    let done = crate::ota_rollback::WindowsRollbackDone {
        ok: true,
        restored_version: manifest.from_version,
        detail: "restored via KuKuRemoteService".to_owned(),
        at_ms: crate::ota_updater::now_epoch_ms(),
    };
    if let Ok(bytes) = serde_json::to_vec_pretty(&done) {
        let tmp = handoff.join("ota_rollback_done.json.tmp");
        if fs::write(&tmp, bytes).is_ok() {
            let _ = fs::rename(&tmp, handoff.join("ota_rollback_done.json"));
        }
    }
}

#[cfg(target_os = "windows")]
unsafe extern "system" fn kuku_service_main(_argc: u32, _argv: *mut windows::core::PWSTR) {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_TIMEOUT};
    use windows::Win32::System::RemoteDesktop::WTSGetActiveConsoleSessionId;
    use windows::Win32::System::Services::{
        RegisterServiceCtrlHandlerExW, SERVICE_ACCEPT_SESSIONCHANGE, SERVICE_ACCEPT_SHUTDOWN,
        SERVICE_ACCEPT_STOP, SERVICE_RUNNING, SERVICE_START_PENDING, SERVICE_STOPPED,
        SERVICE_STOP_PENDING,
    };
    use windows::Win32::System::Threading::{TerminateProcess, WaitForSingleObject};

    SERVICE_STOP_REQUESTED.store(false, std::sync::atomic::Ordering::SeqCst);
    let svc_name: Vec<u16> = WINDOWS_SERVICE_NAME
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let Ok(status_handle) = (unsafe {
        RegisterServiceCtrlHandlerExW(
            PCWSTR(svc_name.as_ptr()),
            Some(kuku_service_ctrl_handler),
            None,
        )
    }) else {
        return;
    };
    SERVICE_STATUS_HANDLE_RAW.store(
        status_handle.0 as isize,
        std::sync::atomic::Ordering::SeqCst,
    );
    report_scm_state(SERVICE_START_PENDING, 0);
    report_scm_state(
        SERVICE_RUNNING,
        SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN | SERVICE_ACCEPT_SESSIONCHANGE,
    );

    let handoff = PathBuf::from(HANDOFF_DIR);
    let _ = fs::create_dir_all(&handoff);
    let yield_flag = handoff.join("user_session_yield.flag");
    let _ = fs::remove_file(&yield_flag);
    let uac_ep_path = uac_bridge_endpoint_path();

    let mut worker_proc: Option<(HANDLE, u32)> = None;
    let mut uac_helper_proc: Option<(HANDLE, u32)> = None;
    let mut logged_in_ticks: u32 = 0;

    while !SERVICE_STOP_REQUESTED.load(std::sync::atomic::Ordering::SeqCst) {
        process_pending_system_ota_rollback_request(&handoff);
        if let Some((h, _sid)) = worker_proc {
            let alive = unsafe { WaitForSingleObject(h, 0) == WAIT_TIMEOUT };
            if !alive {
                unsafe {
                    let _ = CloseHandle(h);
                }
                worker_proc = None;
            }
        }
        if let Some((h, _sid)) = uac_helper_proc {
            let alive = unsafe { WaitForSingleObject(h, 0) == WAIT_TIMEOUT };
            if !alive {
                unsafe {
                    let _ = CloseHandle(h);
                }
                let _ = fs::remove_file(&uac_ep_path);
                uac_helper_proc = None;
            }
        }

        let console_sid = unsafe { WTSGetActiveConsoleSessionId() };
        let mut user_logged_in = false;
        if console_sid != 0 && console_sid != 0xFFFF_FFFF {
            user_logged_in = is_console_session_user_logged_in(console_sid);
            if !user_logged_in {
                logged_in_ticks = 0;
                let _ = fs::remove_file(&yield_flag);
                if let Some((h, _)) = uac_helper_proc.take() {
                    unsafe {
                        let _ = TerminateProcess(h, 0);
                        let _ = CloseHandle(h);
                    }
                    let _ = fs::remove_file(&uac_ep_path);
                }
                let wrong_session = worker_proc.is_some_and(|(_, sid)| sid != console_sid);
                if wrong_session
                    && let Some((h, _)) = worker_proc.take()
                {
                    unsafe {
                        let _ = TerminateProcess(h, 0);
                        let _ = CloseHandle(h);
                    }
                }
                if worker_proc.is_none() {
                    sync_from_registered_user_dir_to_system();
                    if let Some(child_h) =
                        spawn_console_system_worker(console_sid, "--autostart --loginwindow-agent")
                    {
                        worker_proc = Some((child_h, console_sid));
                    }
                }
            } else {
                if worker_proc.is_some() {
                    // Keep `--loginwindow-agent` streaming seamlessly across the Windows 11
                    // "Welcome" (`欢迎`) profile initialization phase until the user-session
                    // `kuku-remote-app.exe --autostart` signals `user_session_yield.flag` (with a
                    // ~25s hard safety ceiling so SYSTEM worker never lingers if autostart is off).
                    logged_in_ticks = logged_in_ticks.saturating_add(1);
                    if yield_flag.exists() || logged_in_ticks >= 55 {
                        let _ = fs::write(&yield_flag, b"user_logged_in");
                        sync_cloud_session_back_to_user_dir(&PathBuf::from(
                            WINDOWS_SYSTEM_HOST_DATA_DIR,
                        ));
                        if let Some((h, _)) = worker_proc.take() {
                            unsafe {
                                if WaitForSingleObject(h, 1200) == WAIT_TIMEOUT {
                                    let _ = TerminateProcess(h, 0);
                                }
                                let _ = CloseHandle(h);
                            }
                        }
                    }
                }
                // Keep the zero-GUI, loopback-only SYSTEM `--uac-helper` alive inside the active
                // console session so the user's KuKu Remote host can view and click Windows UAC
                // Secure Desktop (`WinSta0\Winlogon`) prompts without disconnecting or freezing!
                let wrong_uac_sid = uac_helper_proc.is_some_and(|(_, sid)| sid != console_sid);
                if wrong_uac_sid
                    && let Some((h, _)) = uac_helper_proc.take()
                {
                    unsafe {
                        let _ = TerminateProcess(h, 0);
                        let _ = CloseHandle(h);
                    }
                    let _ = fs::remove_file(&uac_ep_path);
                }
                if uac_helper_proc.is_none()
                    && let Some(child_h) = spawn_console_system_worker(console_sid, "--uac-helper")
                {
                    uac_helper_proc = Some((child_h, console_sid));
                }
            }
        }

        let idle_wait_ms = if user_logged_in && worker_proc.is_none() {
            5_000
        } else {
            450
        };
        let wake_pair = SERVICE_WAKE_PAIR
            .get_or_init(|| (std::sync::Mutex::new(false), std::sync::Condvar::new()));
        let mut g = wake_pair.0.lock().unwrap_or_else(|e| e.into_inner());
        if !*g && !SERVICE_STOP_REQUESTED.load(std::sync::atomic::Ordering::SeqCst) {
            let (ng, _) = wake_pair
                .1
                .wait_timeout(g, std::time::Duration::from_millis(idle_wait_ms))
                .unwrap_or_else(|e| e.into_inner());
            g = ng;
        }
        *g = false;
    }

    report_scm_state(SERVICE_STOP_PENDING, 0);
    let _ = fs::write(&yield_flag, b"stop");
    if let Some((h, _)) = worker_proc.take() {
        unsafe {
            if WaitForSingleObject(h, 1500) == WAIT_TIMEOUT {
                let _ = TerminateProcess(h, 0);
            }
            let _ = CloseHandle(h);
        }
    }
    if let Some((h, _)) = uac_helper_proc.take() {
        unsafe {
            let _ = TerminateProcess(h, 0);
            let _ = CloseHandle(h);
        }
    }
    let _ = fs::remove_file(&uac_ep_path);
    let _ = fs::remove_file(handoff.join("prelogin_listening.flag"));
    let _ = fs::remove_file(&yield_flag);
    report_scm_state(SERVICE_STOPPED, 0);
}

// ============================================================================
// Windows SYSTEM Secure-Desktop (`WinSta0\Winlogon`) Bridge (`--uac-helper`)
// ============================================================================

#[cfg(target_os = "windows")]
const UAC_OP_CAPTURE: u8 = 0x01;
#[cfg(target_os = "windows")]
const UAC_OP_INPUT: u8 = 0x02;
#[cfg(target_os = "windows")]
const UAC_OP_COMBO: u8 = 0x03;
#[cfg(target_os = "windows")]
const UAC_OP_VDD_PROVISION: u8 = 0x04;

#[cfg(target_os = "windows")]
fn uac_bridge_endpoint_path() -> PathBuf {
    PathBuf::from(WINDOWS_SYSTEM_HOST_DATA_DIR).join("uac_bridge_endpoint.json")
}

#[cfg(target_os = "windows")]
#[derive(serde::Serialize, serde::Deserialize)]
struct UacBridgeEndpoint {
    port: u16,
    token_hex: String,
    pid: u32,
    #[serde(default)]
    supervisor_pid: u32,
    #[serde(default)]
    desktop: String,
}

#[cfg(target_os = "windows")]
fn is_pid_alive_win32(pid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, E_ACCESSDENIED};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    const STILL_ACTIVE_CODE: u32 = 259;

    if pid == 0 {
        return false;
    }
    unsafe {
        match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(h) => {
                // CRITICAL: `PROCESS_QUERY_LIMITED_INFORMATION` permits `GetExitCodeProcess`
                // (`STILL_ACTIVE == 259`), whereas `WaitForSingleObject` requires `SYNCHRONIZE`
                // and would fail unconditionally with `WAIT_FAILED` on a `SYSTEM` worker handle!
                let mut exit_code: u32 = 0;
                let alive = GetExitCodeProcess(h.0, &mut exit_code) != 0
                    && exit_code == STILL_ACTIVE_CODE;
                let _ = CloseHandle(h);
                alive
            }
            // `ERROR_ACCESS_DENIED` on a `SYSTEM` helper PID proves the kernel process object exists.
            Err(e) => e.code() == E_ACCESSDENIED,
        }
    }
}

#[cfg(target_os = "windows")]
fn read_uac_bridge_endpoint_record() -> Option<UacBridgeEndpoint> {
    let raw = fs::read_to_string(uac_bridge_endpoint_path()).ok()?;
    let ep: UacBridgeEndpoint = serde_json::from_str(&raw).ok()?;
    if ep.port == 0 || !is_pid_alive_win32(ep.pid) {
        return None;
    }
    Some(ep)
}

#[cfg(target_os = "windows")]
fn load_uac_bridge_endpoint() -> Option<(u16, [u8; 32], u32)> {
    let ep = read_uac_bridge_endpoint_record()?;
    let tok_vec = kuku_proto::hex_decode_vec(&ep.token_hex).ok()?;
    let tok: [u8; 32] = tok_vec.try_into().ok()?;
    Some((ep.port, tok, ep.pid))
}

#[cfg(target_os = "windows")]
pub fn uac_protected_pids() -> Vec<u32> {
    let mut out = Vec::with_capacity(2);
    if let Some(ep) = read_uac_bridge_endpoint_record() {
        if ep.pid > 0 {
            out.push(ep.pid);
        }
        if ep.supervisor_pid > 0 && ep.supervisor_pid != ep.pid {
            out.push(ep.supervisor_pid);
        }
    }
    out
}

#[cfg(target_os = "windows")]
#[derive(serde::Serialize, serde::Deserialize)]
struct UacVddProvisionReqPayload {
    extracted_dir: String,
    width: u32,
    height: u32,
    refresh_rate: u32,
    desired_count: u32,
}

#[cfg(target_os = "windows")]
#[derive(serde::Serialize, serde::Deserialize)]
struct UacCaptureReqPayload {
    monitor: crate::desktop_host::DesktopMonitorInfo,
    #[serde(default)]
    want_cursor: bool,
    force_full: bool,
}

#[cfg(target_os = "windows")]
enum UacInputJob {
    Dispatch {
        monitor: crate::desktop_host::DesktopMonitorInfo,
        packet: kuku_proto::KrpInputPacket,
        reply: std::sync::mpsc::SyncSender<bool>,
    },
    Combo {
        combo: String,
        reply: std::sync::mpsc::SyncSender<Result<String, String>>,
    },
}

#[cfg(target_os = "windows")]
struct UacCaptureDispatch {
    monitor: crate::desktop_host::DesktopMonitorInfo,
    want_cursor: bool,
    force_full: bool,
    reply: std::sync::mpsc::SyncSender<crate::desktop_host::UacHelperCaptureOutcome>,
}

#[cfg(target_os = "windows")]
struct UacDesktopCaptureManager {
    bound_desktop: String,
    tx: Option<std::sync::mpsc::SyncSender<UacCaptureDispatch>>,
}

#[cfg(target_os = "windows")]
impl UacDesktopCaptureManager {
    fn new() -> Self {
        Self {
            bound_desktop: String::new(),
            tx: None,
        }
    }

    fn capture(
        &mut self,
        monitor: crate::desktop_host::DesktopMonitorInfo,
        want_cursor: bool,
        force_full: bool,
    ) -> crate::desktop_host::UacHelperCaptureOutcome {
        let cur_desk_opt = crate::desktop_host::query_active_input_desktop_name();
        let need_respawn = self.tx.is_none()
            || cur_desk_opt
                .as_deref()
                .is_some_and(|d| !self.bound_desktop.eq_ignore_ascii_case(d));
        if need_respawn {
            self.tx = None;
            self.bound_desktop.clear();
            let (tx, rx) = std::sync::mpsc::sync_channel::<UacCaptureDispatch>(2);
            let (bind_tx, bind_rx) = std::sync::mpsc::sync_channel::<Option<String>>(1);
            std::thread::spawn(move || {
                // Bind brand-new OS thread (0 HWNDs, 0 hooks) BEFORE any GDI/DXGI call!
                let actual_desk = crate::desktop_host::bind_fresh_thread_to_active_input_desktop()
                    .unwrap_or_else(|| "Winlogon".to_owned());
                let _ = bind_tx.send(Some(actual_desk));
                let mut state = crate::desktop_host::UacBoundCaptureState::new();
                while let Ok(req) = rx.recv() {
                    let out = state.capture(&req.monitor, req.want_cursor, req.force_full);
                    let _ = req.reply.send(out);
                }
            });
            if let Ok(Some(bound_name)) =
                bind_rx.recv_timeout(std::time::Duration::from_millis(250))
            {
                self.bound_desktop = bound_name;
                self.tx = Some(tx);
            } else {
                return crate::desktop_host::UacHelperCaptureOutcome::Unavailable;
            }
        }
        let (rtx, rrx) = std::sync::mpsc::sync_channel(1);
        let Some(ref tx) = self.tx else {
            return crate::desktop_host::UacHelperCaptureOutcome::Unavailable;
        };
        if tx
            .send(UacCaptureDispatch {
                monitor,
                want_cursor,
                force_full,
                reply: rtx,
            })
            .is_err()
        {
            self.tx = None;
            self.bound_desktop.clear();
            return crate::desktop_host::UacHelperCaptureOutcome::Unavailable;
        }
        match rrx.recv_timeout(std::time::Duration::from_millis(750)) {
            Ok(out) => out,
            Err(_) => {
                self.tx = None;
                self.bound_desktop.clear();
                crate::desktop_host::UacHelperCaptureOutcome::Unavailable
            }
        }
    }
}

#[cfg(target_os = "windows")]
struct UacDesktopInputManager {
    bound_desktop: String,
    tx: Option<std::sync::mpsc::SyncSender<UacInputJob>>,
}

#[cfg(target_os = "windows")]
impl UacDesktopInputManager {
    fn new() -> Self {
        Self {
            bound_desktop: String::new(),
            tx: None,
        }
    }

    fn ensure_worker(&mut self) -> Option<&std::sync::mpsc::SyncSender<UacInputJob>> {
        let cur_desk_opt = crate::desktop_host::query_active_input_desktop_name();
        let need_respawn = self.tx.is_none()
            || cur_desk_opt
                .as_deref()
                .is_some_and(|d| !self.bound_desktop.eq_ignore_ascii_case(d));
        if need_respawn {
            self.tx = None;
            self.bound_desktop.clear();
            let (tx, rx) = std::sync::mpsc::sync_channel::<UacInputJob>(32);
            let (bind_tx, bind_rx) = std::sync::mpsc::sync_channel::<Option<String>>(1);
            let _ = std::thread::Builder::new()
                .name("kuku-win-uac-input".into())
                .spawn(move || {
                let actual_desk = crate::desktop_host::bind_fresh_thread_to_active_input_desktop()
                    .unwrap_or_else(|| "Winlogon".to_owned());
                let _ = bind_tx.send(Some(actual_desk));
                let mut input_state = crate::desktop_host::DesktopInputState::default();
                while let Ok(job) = rx.recv() {
                    match job {
                        UacInputJob::Dispatch {
                            monitor,
                            packet,
                            reply,
                        } => {
                            let ok = crate::desktop_host::dispatch_input_on_bound_desktop(
                                &monitor,
                                &mut input_state,
                                &packet,
                            )
                            .is_ok();
                            let _ = reply.send(ok);
                        }
                        UacInputJob::Combo { combo, reply } => {
                            let res = crate::desktop_host::send_key_combo(&combo);
                            let _ = reply.send(res);
                        }
                    }
                }
                crate::desktop_host::release_all_modifiers();
            });
            if let Ok(Some(bound_name)) =
                bind_rx.recv_timeout(std::time::Duration::from_millis(80))
            {
                self.bound_desktop = bound_name;
                self.tx = Some(tx);
            }
        }
        self.tx.as_ref()
    }

    fn dispatch(
        &mut self,
        monitor: crate::desktop_host::DesktopMonitorInfo,
        packet: kuku_proto::KrpInputPacket,
    ) -> bool {
        let (rtx, rrx) = std::sync::mpsc::sync_channel(1);
        let Some(tx) = self.ensure_worker() else {
            return false;
        };
        if tx
            .send(UacInputJob::Dispatch {
                monitor,
                packet,
                reply: rtx,
            })
            .is_err()
        {
            self.tx = None;
            self.bound_desktop.clear();
            return false;
        }
        match rrx.recv_timeout(std::time::Duration::from_millis(150)) {
            Ok(ok) => ok,
            Err(_) => {
                self.tx = None;
                self.bound_desktop.clear();
                false
            }
        }
    }

    fn send_combo(&mut self, combo: String) -> Result<String, String> {
        let (rtx, rrx) = std::sync::mpsc::sync_channel(1);
        let Some(tx) = self.ensure_worker() else {
            return Err("uac_input_worker_unavailable".into());
        };
        if tx
            .send(UacInputJob::Combo { combo, reply: rtx })
            .is_err()
        {
            self.tx = None;
            self.bound_desktop.clear();
            return Err("uac_input_worker_disconnected".into());
        }
        match rrx.recv_timeout(std::time::Duration::from_millis(250)) {
            Ok(res) => res,
            Err(_) => {
                self.tx = None;
                self.bound_desktop.clear();
                Err("uac_combo_timeout".into())
            }
        }
    }
}

/// Interactive console-session supervisor (`--uac-helper`): keeps a dedicated child worker process
/// (`--uac-desktop-worker <desktop> <supervisor_pid>`) pre-warmed and bound at process creation
/// (`STARTUPINFOW.lpDesktop = "winsta0\\Winlogon"`) with `winlogon.exe`'s `SYSTEM` token, and
/// recycles the worker cleanly after each Secure Desktop session returns to `Default`.
#[cfg(target_os = "windows")]
pub fn run_windows_uac_helper() {
    use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_TIMEOUT};
    use windows::Win32::System::RemoteDesktop::WTSGetActiveConsoleSessionId;
    use windows::Win32::System::Threading::{TerminateProcess, WaitForSingleObject};

    crate::desktop_host::mark_system_desktop_worker_mode();
    crate::desktop_host::init_worker_dpi_and_timer();
    let _ = fs::create_dir_all(WINDOWS_SYSTEM_HOST_DATA_DIR);
    lock_down_system_host_dir_acl();

    let self_pid = std::process::id();
    let mut own_sid: u32 = 0;
    let resolved_sid = unsafe {
        if ProcessIdToSessionId(self_pid, &mut own_sid) != 0 && own_sid != 0 {
            own_sid
        } else {
            WTSGetActiveConsoleSessionId()
        }
    };
    if resolved_sid == 0 || resolved_sid == 0xFFFF_FFFF {
        return;
    }

    let mut active_worker: Option<(HANDLE, u32, String)> = None;
    let mut worker_used_on_secure_desk = false;
    let mut default_return_ticks: u32 = 0;
    let mut idle_no_session_ticks: u32 = 0;

    loop {
        if let Some((h, _pid, _)) = active_worker.as_ref() {
            let alive = unsafe { WaitForSingleObject(*h, 0) == WAIT_TIMEOUT };
            if !alive {
                unsafe {
                    let _ = CloseHandle(*h);
                }
                active_worker = None;
                worker_used_on_secure_desk = false;
                default_return_ticks = 0;
            }
        }

        let session_active = crate::desktop_host::has_active_remote_session_flag();
        let cur_desk = crate::desktop_host::query_active_input_desktop_name();
        let is_secure = cur_desk
            .as_deref()
            .is_some_and(|d| !d.is_empty() && !d.eq_ignore_ascii_case("Default"));

        if !session_active && !is_secure {
            idle_no_session_ticks = idle_no_session_ticks.saturating_add(1);
            // When 0 remote controllers are connected on Default desktop for >=15s, release the
            // standby `--uac-desktop-worker` process and sleep 500ms per check (0.0% idle CPU!).
            if idle_no_session_ticks >= 30
                && let Some((h, _, _)) = active_worker.take()
            {
                unsafe {
                    let _ = TerminateProcess(h, 0);
                    let _ = CloseHandle(h);
                }
                let _ = fs::remove_file(uac_bridge_endpoint_path());
                worker_used_on_secure_desk = false;
                default_return_ticks = 0;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
            continue;
        }
        idle_no_session_ticks = 0;

        let desired_desk = if is_secure {
            sanitize_desktop_arg(cur_desk.as_deref().unwrap_or("Winlogon"))
        } else {
            "Winlogon".to_owned()
        };

        if is_secure {
            worker_used_on_secure_desk = true;
            default_return_ticks = 0;
            let mismatch = active_worker
                .as_ref()
                .is_some_and(|(_, _, d)| !d.eq_ignore_ascii_case(&desired_desk));
            if mismatch
                && let Some((h, _, _)) = active_worker.take()
            {
                unsafe {
                    let _ = TerminateProcess(h, 0);
                    let _ = CloseHandle(h);
                }
                let _ = fs::remove_file(uac_bridge_endpoint_path());
            }
        } else if worker_used_on_secure_desk {
            default_return_ticks = default_return_ticks.saturating_add(1);
            // Recycle the used Secure-Desktop worker ~240ms after returning to `Default` so all
            // D3D11/DXGI/DWM/GDI handles from the completed prompt are released and a fresh
            // `winsta0\Winlogon` worker is pre-warmed for the next prompt.
            if default_return_ticks >= 4 {
                if let Some((h, _, _)) = active_worker.take() {
                    unsafe {
                        let _ = TerminateProcess(h, 0);
                        let _ = CloseHandle(h);
                    }
                    let _ = fs::remove_file(uac_bridge_endpoint_path());
                }
                worker_used_on_secure_desk = false;
                default_return_ticks = 0;
            }
        }

        if active_worker.is_none() {
            let cli = format!("--uac-desktop-worker {desired_desk} {self_pid}");
            if let Some((h, child_pid)) =
                spawn_console_system_worker_on_desktop(resolved_sid, &desired_desk, &cli)
            {
                active_worker = Some((h, child_pid, desired_desk));
            }
        }

        std::thread::sleep(std::time::Duration::from_millis(60));
    }
}

/// Dedicated Secure-Desktop worker (`--uac-desktop-worker <desktop_name> <supervisor_pid>`):
/// spawned directly onto `winsta0\Winlogon` via `STARTUPINFOW.lpDesktop` with `winlogon.exe`'s
/// `SYSTEM` primary token (`TokenUIAccess = 1`), serving single-hop authenticated loopback capture
/// and `SendInput` requests from the user-session KuKu Remote host.
#[cfg(target_os = "windows")]
pub fn run_windows_uac_desktop_worker(desktop_name: &str, supervisor_pid: u32) {
    use rand::RngCore;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    };

    crate::desktop_host::mark_system_desktop_worker_mode();
    crate::desktop_host::init_worker_dpi_and_timer();
    let _ = fs::create_dir_all(WINDOWS_SYSTEM_HOST_DATA_DIR);

    if supervisor_pid > 0 {
        let _ = std::thread::Builder::new()
            .name("kuku-uac-parent-watch".into())
            .spawn(move || {
                use windows::Win32::Foundation::CloseHandle;
                use windows::Win32::System::Threading::{
                    INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
                };
                unsafe {
                    if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, supervisor_pid) {
                        let _ = WaitForSingleObject(h, INFINITE);
                        let _ = CloseHandle(h);
                        std::process::exit(0);
                    }
                }
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(2_000));
                    if !is_pid_alive_win32(supervisor_pid) {
                        std::process::exit(0);
                    }
                }
            });
    }

    let Ok(listener) = TcpListener::bind("127.0.0.1:0") else {
        return;
    };
    let Ok(local_addr) = listener.local_addr() else {
        return;
    };
    let mut secret = [0u8; 32];
    rand::rng().fill_bytes(&mut secret);

    let ep = UacBridgeEndpoint {
        port: local_addr.port(),
        token_hex: kuku_proto::hex_encode(&secret),
        pid: std::process::id(),
        supervisor_pid,
        desktop: sanitize_desktop_arg(desktop_name),
    };
    let ep_path = uac_bridge_endpoint_path();
    let tmp_path = ep_path.with_extension("json.tmp");
    if let Ok(bytes) = serde_json::to_vec(&ep) {
        if fs::write(&tmp_path, &bytes).is_ok() {
            if fs::rename(&tmp_path, &ep_path).is_err() {
                let _ = fs::write(&ep_path, &bytes);
                let _ = fs::remove_file(&tmp_path);
            }
        } else {
            let _ = fs::write(&ep_path, &bytes);
        }
    }

    let cap_mgr = Arc::new(Mutex::new(UacDesktopCaptureManager::new()));
    let inp_mgr = Arc::new(Mutex::new(UacDesktopInputManager::new()));
    let active_conns = Arc::new(AtomicUsize::new(0));

    for stream in listener.incoming().flatten() {
        if active_conns.load(Ordering::Relaxed) >= 4 {
            drop(stream);
            continue;
        }
        active_conns.fetch_add(1, Ordering::SeqCst);
        let cap_ref = Arc::clone(&cap_mgr);
        let inp_ref = Arc::clone(&inp_mgr);
        let conn_ref = Arc::clone(&active_conns);
        std::thread::spawn(move || {
            struct ConnGuard(Arc<AtomicUsize>);
            impl Drop for ConnGuard {
                fn drop(&mut self) {
                    self.0.fetch_sub(1, Ordering::SeqCst);
                }
            }
            let _guard = ConnGuard(conn_ref);
            let mut stream = stream;
            let _ = stream.set_nodelay(true);
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(15)));
            let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(2)));

            let mut peer_tok = [0u8; 32];
            if stream.read_exact(&mut peer_tok).is_err() {
                return;
            }
            let diff = peer_tok
                .iter()
                .zip(secret.iter())
                .fold(0u8, |acc, (&a, &b)| acc | (a ^ b));
            if diff != 0 {
                return;
            }

            let mut hdr = [0u8; 5];
            let mut payload = Vec::<u8>::with_capacity(1024);
            while stream.read_exact(&mut hdr).is_ok() {
                let op = hdr[0];
                let plen = u32::from_le_bytes([hdr[1], hdr[2], hdr[3], hdr[4]]) as usize;
                if plen > 65_536 {
                    break;
                }
                payload.resize(plen, 0);
                if plen > 0 && stream.read_exact(&mut payload).is_err() {
                    break;
                }
                match op {
                    UAC_OP_CAPTURE => {
                        let Ok(req) = serde_json::from_slice::<UacCaptureReqPayload>(&payload) else {
                            let _ = stream.write_all(&[0x02]);
                            continue;
                        };
                        let outcome = cap_ref
                            .lock()
                            .map(|mut mgr| mgr.capture(req.monitor, req.want_cursor, req.force_full))
                            .unwrap_or(crate::desktop_host::UacHelperCaptureOutcome::Unavailable);
                        match outcome {
                            crate::desktop_host::UacHelperCaptureOutcome::Unchanged => {
                                if stream.write_all(&[0x00]).is_err() {
                                    break;
                                }
                            }
                            crate::desktop_host::UacHelperCaptureOutcome::Unavailable => {
                                if stream.write_all(&[0x02]).is_err() {
                                    break;
                                }
                            }
                            crate::desktop_host::UacHelperCaptureOutcome::Frame(w, h, rgba) => {
                                let mut resp_hdr = [0u8; 13];
                                resp_hdr[0] = 0x01;
                                resp_hdr[1..5].copy_from_slice(&w.to_le_bytes());
                                resp_hdr[5..9].copy_from_slice(&h.to_le_bytes());
                                resp_hdr[9..13].copy_from_slice(&(rgba.len() as u32).to_le_bytes());
                                if stream.write_all(&resp_hdr).is_err()
                                    || stream.write_all(&rgba).is_err()
                                {
                                    break;
                                }
                            }
                        }
                    }
                    UAC_OP_INPUT => {
                        if payload.len() < 4 {
                            let _ = stream.write_all(&[0x00]);
                            continue;
                        }
                        let mlen = u32::from_le_bytes([
                            payload[0], payload[1], payload[2], payload[3],
                        ]) as usize;
                        if 4 + mlen > payload.len() {
                            let _ = stream.write_all(&[0x00]);
                            continue;
                        }
                        let ok = match (
                            serde_json::from_slice::<crate::desktop_host::DesktopMonitorInfo>(
                                &payload[4..4 + mlen],
                            ),
                            kuku_proto::KrpInputPacket::decode(&payload[4 + mlen..]),
                        ) {
                            (Ok(mon), Ok(pkt)) => inp_ref
                                .lock()
                                .map(|mut mgr| mgr.dispatch(mon, pkt))
                                .unwrap_or(false),
                            _ => false,
                        };
                        if stream.write_all(&[u8::from(ok)]).is_err() {
                            break;
                        }
                    }
                    UAC_OP_COMBO => {
                        let combo = String::from_utf8_lossy(&payload).into_owned();
                        let res = inp_ref
                            .lock()
                            .map(|mut mgr| mgr.send_combo(combo))
                            .unwrap_or_else(|_| Err("uac_input_lock_poisoned".into()));
                        let (tag, msg) = match res {
                            Ok(s) => (0x01u8, s),
                            Err(e) => (0x00u8, e),
                        };
                        let mb = msg.as_bytes();
                        let mut rhdr = [0u8; 5];
                        rhdr[0] = tag;
                        rhdr[1..5].copy_from_slice(&(mb.len() as u32).to_le_bytes());
                        if stream.write_all(&rhdr).is_err() || stream.write_all(mb).is_err() {
                            break;
                        }
                    }
                    UAC_OP_VDD_PROVISION => {
                        let res = serde_json::from_slice::<UacVddProvisionReqPayload>(&payload)
                            .map_err(|e| format!("invalid vdd payload: {e}"))
                            .and_then(|req| {
                                crate::win_vdd::handle_elevated_vdd_cli_provision(
                                    &req.extracted_dir,
                                    req.width,
                                    req.height,
                                    req.refresh_rate,
                                    req.desired_count,
                                )
                            });
                        let (tag, msg) = match res {
                            Ok(()) => (0x01u8, String::new()),
                            Err(e) => (0x00u8, e),
                        };
                        let mb = msg.as_bytes();
                        let mut rhdr = [0u8; 5];
                        rhdr[0] = tag;
                        rhdr[1..5].copy_from_slice(&(mb.len() as u32).to_le_bytes());
                        if stream.write_all(&rhdr).is_err() || stream.write_all(mb).is_err() {
                            break;
                        }
                    }
                    _ => break,
                }
            }
        });
    }
}

#[cfg(target_os = "windows")]
struct UacClientSlot {
    stream: std::net::TcpStream,
}

#[cfg(target_os = "windows")]
static UAC_CAPTURE_CLIENT_CONN: std::sync::OnceLock<std::sync::Mutex<Option<UacClientSlot>>> =
    std::sync::OnceLock::new();

#[cfg(target_os = "windows")]
static UAC_INPUT_CLIENT_CONN: std::sync::OnceLock<std::sync::Mutex<Option<UacClientSlot>>> =
    std::sync::OnceLock::new();

#[cfg(target_os = "windows")]
static UAC_LAST_CONNECT_FAIL_MS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
#[cfg(target_os = "windows")]
static UAC_AVAIL_PROBE_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
#[cfg(target_os = "windows")]
static UAC_AVAIL_PROBE_VAL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(target_os = "windows")]
fn uac_monotonic_ms() -> u64 {
    static EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    EPOCH.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

/// Fast non-blocking check returning whether the Secure-Desktop loopback worker is currently
/// reachable (`0` disk I/O when already connected or within the 200ms negative-cache TTL).
#[cfg(target_os = "windows")]
pub fn is_uac_bridge_available_fast() -> bool {
    use std::sync::atomic::Ordering;
    if let Some(lk) = UAC_CAPTURE_CLIENT_CONN.get()
        && let Ok(g) = lk.lock()
        && g.is_some()
    {
        return true;
    }
    let now_ms = uac_monotonic_ms().max(1);
    let prev_ms = UAC_AVAIL_PROBE_MS.load(Ordering::Relaxed);
    if prev_ms > 0 && now_ms.saturating_sub(prev_ms) < 200 {
        return UAC_AVAIL_PROBE_VAL.load(Ordering::Relaxed);
    }
    let avail = load_uac_bridge_endpoint().is_some();
    UAC_AVAIL_PROBE_VAL.store(avail, Ordering::Relaxed);
    UAC_AVAIL_PROBE_MS.store(now_ms, Ordering::Relaxed);
    avail
}

#[cfg(target_os = "windows")]
fn with_uac_bridge_stream<T, F>(
    slot_cell: &'static std::sync::OnceLock<std::sync::Mutex<Option<UacClientSlot>>>,
    read_timeout_ms: u64,
    mut op_fn: F,
) -> Option<T>
where
    F: FnMut(&mut std::net::TcpStream) -> std::io::Result<T>,
{
    use std::io::Write;
    use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
    use std::sync::atomic::Ordering;

    let lock = slot_cell.get_or_init(|| std::sync::Mutex::new(None));
    let mut guard = lock.lock().ok()?;
    let mut had_stale_cached_conn = false;

    // Fast path: reuse live authenticated loopback socket with 0 disk I/O!
    if let Some(slot) = guard.as_mut() {
        match op_fn(&mut slot.stream) {
            Ok(val) => return Some(val),
            Err(_) => {
                *guard = None;
                had_stale_cached_conn = true;
            }
        }
    }

    // Bounded negative-cache backoff (80ms) so VBlank & Input threads NEVER stall when
    // `--uac-desktop-worker` is absent, while bypassing backoff when rolling over from a
    // freshly recycled worker socket.
    let now_ms = uac_monotonic_ms().max(1);
    if !had_stale_cached_conn {
        let last_fail = UAC_LAST_CONNECT_FAIL_MS.load(Ordering::Relaxed);
        if last_fail > 0 && now_ms.saturating_sub(last_fail) < 80 {
            return None;
        }
    }

    let Some((port, token, _)) = load_uac_bridge_endpoint() else {
        UAC_LAST_CONNECT_FAIL_MS.store(now_ms, Ordering::Relaxed);
        UAC_AVAIL_PROBE_VAL.store(false, Ordering::Relaxed);
        UAC_AVAIL_PROBE_MS.store(now_ms, Ordering::Relaxed);
        return None;
    };

    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(80))
    else {
        UAC_LAST_CONNECT_FAIL_MS.store(now_ms, Ordering::Relaxed);
        return None;
    };
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(read_timeout_ms)));
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_millis(80)));
    if stream.write_all(&token).is_err() {
        UAC_LAST_CONNECT_FAIL_MS.store(now_ms, Ordering::Relaxed);
        return None;
    }
    UAC_LAST_CONNECT_FAIL_MS.store(0, Ordering::Relaxed);
    UAC_AVAIL_PROBE_VAL.store(true, Ordering::Relaxed);
    UAC_AVAIL_PROBE_MS.store(now_ms, Ordering::Relaxed);

    match op_fn(&mut stream) {
        Ok(val) => {
            *guard = Some(UacClientSlot { stream });
            Some(val)
        }
        Err(_) => {
            UAC_LAST_CONNECT_FAIL_MS.store(uac_monotonic_ms().max(1), Ordering::Relaxed);
            None
        }
    }
}

#[cfg(target_os = "windows")]
pub fn uac_bridge_capture_monitor(
    monitor: &crate::desktop_host::DesktopMonitorInfo,
    want_cursor: bool,
    force_full: bool,
) -> Option<crate::desktop_host::UacHelperCaptureOutcome> {
    use std::io::{Read, Write};

    let payload = serde_json::to_vec(&UacCaptureReqPayload {
        monitor: monitor.clone(),
        want_cursor,
        force_full,
    })
    .ok()?;
    let mut req_hdr = [0u8; 5];
    req_hdr[0] = UAC_OP_CAPTURE;
    req_hdr[1..5].copy_from_slice(&(payload.len() as u32).to_le_bytes());

    with_uac_bridge_stream(&UAC_CAPTURE_CLIENT_CONN, 850, |stream| {
        stream.write_all(&req_hdr)?;
        stream.write_all(&payload)?;
        let mut tag = [0u8; 1];
        stream.read_exact(&mut tag)?;
        match tag[0] {
            0x00 => Ok(crate::desktop_host::UacHelperCaptureOutcome::Unchanged),
            0x01 => {
                let mut meta = [0u8; 12];
                stream.read_exact(&mut meta)?;
                let w = u32::from_le_bytes([meta[0], meta[1], meta[2], meta[3]]);
                let h = u32::from_le_bytes([meta[4], meta[5], meta[6], meta[7]]);
                let rlen = u32::from_le_bytes([meta[8], meta[9], meta[10], meta[11]]) as usize;
                if rlen == 0 || rlen > 48 * 1024 * 1024 {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "invalid uac frame size",
                    ));
                }
                let mut rgba = vec![0u8; rlen];
                stream.read_exact(&mut rgba)?;
                Ok(crate::desktop_host::UacHelperCaptureOutcome::Frame(
                    w, h, rgba,
                ))
            }
            _ => Ok(crate::desktop_host::UacHelperCaptureOutcome::Unavailable),
        }
    })
}

#[cfg(target_os = "windows")]
pub fn uac_bridge_dispatch_input(
    monitor: &crate::desktop_host::DesktopMonitorInfo,
    packet: &kuku_proto::KrpInputPacket,
) -> bool {
    use std::io::{Read, Write};

    let Ok(mon_bytes) = serde_json::to_vec(monitor) else {
        return false;
    };
    let pkt_bytes = packet.encode();
    let total_len = 4 + mon_bytes.len() + pkt_bytes.len();
    let mut req_hdr = [0u8; 5];
    req_hdr[0] = UAC_OP_INPUT;
    req_hdr[1..5].copy_from_slice(&(total_len as u32).to_le_bytes());
    let mlen_le = (mon_bytes.len() as u32).to_le_bytes();

    with_uac_bridge_stream(&UAC_INPUT_CLIENT_CONN, 160, |stream| {
        stream.write_all(&req_hdr)?;
        stream.write_all(&mlen_le)?;
        stream.write_all(&mon_bytes)?;
        stream.write_all(&pkt_bytes)?;
        let mut ack = [0u8; 1];
        stream.read_exact(&mut ack)?;
        Ok(ack[0] == 0x01)
    })
    .unwrap_or(false)
}

#[cfg(target_os = "windows")]
pub fn uac_bridge_send_key_combo(combo: &str) -> Option<Result<String, String>> {
    use std::io::{Read, Write};

    let cb = combo.as_bytes();
    let mut req_hdr = [0u8; 5];
    req_hdr[0] = UAC_OP_COMBO;
    req_hdr[1..5].copy_from_slice(&(cb.len() as u32).to_le_bytes());

    with_uac_bridge_stream(&UAC_INPUT_CLIENT_CONN, 260, |stream| {
        stream.write_all(&req_hdr)?;
        stream.write_all(cb)?;
        let mut rhdr = [0u8; 5];
        stream.read_exact(&mut rhdr)?;
        let mlen = u32::from_le_bytes([rhdr[1], rhdr[2], rhdr[3], rhdr[4]]) as usize;
        if mlen > 16_384 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "invalid combo reply",
            ));
        }
        let mut msg = vec![0u8; mlen];
        if mlen > 0 {
            stream.read_exact(&mut msg)?;
        }
        let s = String::from_utf8_lossy(&msg).into_owned();
        if rhdr[0] == 0x01 {
            Ok(Ok(s))
        } else {
            Ok(Err(s))
        }
    })
}

#[cfg(target_os = "windows")]
pub fn uac_bridge_provision_vdd(
    extracted_dir: &str,
    width: u32,
    height: u32,
    refresh_rate: u32,
    desired_count: u32,
) -> Option<Result<(), String>> {
    use std::io::{Read, Write};
    use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};

    let (port, token, _) = load_uac_bridge_endpoint()?;
    let payload = serde_json::to_vec(&UacVddProvisionReqPayload {
        extracted_dir: extracted_dir.to_owned(),
        width,
        height,
        refresh_rate,
        desired_count,
    })
    .ok()?;

    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let mut stream = TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(200)).ok()?;
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(95)));
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(2)));

    let mut req_hdr = [0u8; 5];
    req_hdr[0] = UAC_OP_VDD_PROVISION;
    req_hdr[1..5].copy_from_slice(&(payload.len() as u32).to_le_bytes());

    stream.write_all(&token).ok()?;
    stream.write_all(&req_hdr).ok()?;
    stream.write_all(&payload).ok()?;

    let mut rhdr = [0u8; 5];
    stream.read_exact(&mut rhdr).ok()?;
    let mlen = u32::from_le_bytes([rhdr[1], rhdr[2], rhdr[3], rhdr[4]]) as usize;
    if mlen > 16_384 {
        return None;
    }
    let mut msg = vec![0u8; mlen];
    if mlen > 0 {
        stream.read_exact(&mut msg).ok()?;
    }
    if rhdr[0] == 0x01 {
        Some(Ok(()))
    } else {
        Some(Err(String::from_utf8_lossy(&msg).into_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_desktop_arg_preserves_winlogon_and_strips_separators() {
        assert_eq!(sanitize_desktop_arg("Winlogon"), "Winlogon");
        assert_eq!(sanitize_desktop_arg("default"), "default");
        assert_eq!(sanitize_desktop_arg("  Custom_Desk-1.0  "), "Custom_Desk-1.0");
        assert_eq!(sanitize_desktop_arg("winsta0\\Winlogon\" --bad"), "winsta0Winlogon--bad");
        assert_eq!(sanitize_desktop_arg("   "), "Winlogon");
    }
}
