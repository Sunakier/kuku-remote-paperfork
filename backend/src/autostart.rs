//! Cross-platform OS Launch-at-Login (`开机自动启动`) manager for `KuKu Remote`.
//!
//! - **macOS**: User `LaunchAgent` plist at `~/Library/LaunchAgents/com.kukuvm.remote.autostart.plist`
//!   (works reliably with persistent local self-signed certificates as well as Developer ID).
//! - **Windows**: Current-user registry entry `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\KuKuRemote`
//!   (zero UAC elevation required; integrates natively with Windows Startup Apps).
//! - **Linux**: XDG Autostart entry at `~/.config/autostart/com.kukuvm.remote.desktop`.

use std::fs;
use std::path::Path;
#[cfg(any(target_os = "macos", target_os = "linux"))]
use std::path::PathBuf;

pub const MACOS_LAUNCH_AGENT_LABEL: &str = "com.kukuvm.remote.autostart";
pub const MACOS_LOGINWINDOW_AGENT_LABEL: &str = "com.kukuvm.remote.loginwindow";
pub const MACOS_LOGINWINDOW_PLIST_PATH: &str =
    "/Library/LaunchAgents/com.kukuvm.remote.loginwindow.plist";
pub const MACOS_SYSTEM_HOST_DATA_DIR: &str =
    "/Library/Application Support/KuKuRemote/SystemHost";

#[derive(Debug, Clone, serde::Serialize)]
pub struct MacosPreloginStatus {
    pub supported: bool,
    pub service_installed: bool,
    pub filevault_active: bool,
    pub authrestart_supported: bool,
}

pub fn format_macos_loginwindow_agent_plist(exe_path: &str) -> String {
    let escaped = exe_path
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{MACOS_LOGINWINDOW_AGENT_LABEL}</string>
  <key>LimitLoadToSessionType</key>
  <array>
    <string>LoginWindow</string>
  </array>
  <key>ProgramArguments</key>
  <array>
    <string>{escaped}</string>
    <string>--autostart</string>
    <string>--loginwindow-agent</string>
  </array>
  <key>EnvironmentVariables</key>
  <dict>
    <key>KUKU_REMOTE_DATA_DIR</key>
    <string>{MACOS_SYSTEM_HOST_DATA_DIR}</string>
  </dict>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <true/>
  <key>ProcessType</key>
  <string>Interactive</string>
</dict>
</plist>
"#
    )
}

pub fn format_macos_launch_agent_plist(exe_path: &str) -> String {
    let escaped = exe_path
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{MACOS_LAUNCH_AGENT_LABEL}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{escaped}</string>
    <string>--autostart</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>ProcessType</key>
  <string>Interactive</string>
</dict>
</plist>
"#
    )
}

pub fn format_linux_autostart_desktop(exe_path: &str) -> String {
    let escaped = exe_path.replace('"', "\\\"");
    format!(
        "[Desktop Entry]\nType=Application\nVersion=1.0\nName=KuKu Remote\nComment=KuKu Remote Background Host & Controller\nExec=\"{escaped}\" --autostart\nTerminal=false\nStartupNotify=false\nX-GNOME-Autostart-enabled=true\n"
    )
}

pub fn normalize_windows_exe_path(raw: &str) -> String {
    raw.strip_prefix(r"\\?\").unwrap_or(raw).to_owned()
}

#[allow(dead_code)]
fn current_executable_string() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| format!("unable to locate executable: {e}"))?;
    let resolved = fs::canonicalize(&exe).unwrap_or(exe);
    let raw = resolved.to_string_lossy().into_owned();
    #[cfg(target_os = "windows")]
    {
        Ok(normalize_windows_exe_path(&raw))
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(raw)
    }
}

#[cfg(target_os = "macos")]
fn macos_plist_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    Some(
        home.join("Library/LaunchAgents")
            .join(format!("{MACOS_LAUNCH_AGENT_LABEL}.plist")),
    )
}

#[cfg(target_os = "linux")]
fn linux_desktop_path() -> Option<PathBuf> {
    let config_root = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(config_root.join("autostart/com.kukuvm.remote.desktop"))
}

#[allow(dead_code)]
fn remove_file_if_exists(path: &Path) -> Result<(), String> {
    if path.exists() {
        fs::remove_file(path).map_err(|e| format!("failed to remove {}: {e}", path.display()))?;
    }
    Ok(())
}

#[cfg(target_os = "windows")]
mod win_reg {
    use std::ffi::c_void;
    use std::ptr;

    const HKEY_CURRENT_USER: *mut c_void = 0x8000_0001usize as *mut c_void;
    const KEY_QUERY_VALUE: u32 = 0x0001;
    const KEY_SET_VALUE: u32 = 0x0002;
    const REG_SZ: u32 = 1;
    const ERROR_SUCCESS: i32 = 0;
    const ERROR_FILE_NOT_FOUND: i32 = 2;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExW(
            hkey: *mut c_void,
            sub_key: *const u16,
            options: u32,
            sam_desired: u32,
            phk_result: *mut *mut c_void,
        ) -> i32;
        fn RegCreateKeyExW(
            hkey: *mut c_void,
            sub_key: *const u16,
            reserved: u32,
            lp_class: *const u16,
            options: u32,
            sam_desired: u32,
            security_attributes: *const c_void,
            phk_result: *mut *mut c_void,
            disposition: *mut u32,
        ) -> i32;
        fn RegQueryValueExW(
            hkey: *mut c_void,
            value_name: *const u16,
            reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> i32;
        fn RegSetValueExW(
            hkey: *mut c_void,
            value_name: *const u16,
            reserved: u32,
            dw_type: u32,
            lp_data: *const u8,
            cb_data: u32,
        ) -> i32;
        fn RegDeleteValueW(hkey: *mut c_void, value_name: *const u16) -> i32;
        fn RegCloseKey(hkey: *mut c_void) -> i32;
    }

    fn wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn query_run_entry_exists() -> bool {
        let subkey = wide_null(r"Software\Microsoft\Windows\CurrentVersion\Run");
        let val_name = wide_null("KuKuRemote");
        unsafe {
            let mut hkey: *mut c_void = ptr::null_mut();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_QUERY_VALUE,
                &mut hkey,
            ) != ERROR_SUCCESS
            {
                return false;
            }
            let mut reg_type: u32 = 0;
            let mut cb_data: u32 = 0;
            let st = RegQueryValueExW(
                hkey,
                val_name.as_ptr(),
                ptr::null_mut(),
                &mut reg_type,
                ptr::null_mut(),
                &mut cb_data,
            );
            let _ = RegCloseKey(hkey);
            st == ERROR_SUCCESS && cb_data > 2
        }
    }

    pub fn set_run_entry(cmd_val: Option<&str>) -> Result<bool, String> {
        let subkey = wide_null(r"Software\Microsoft\Windows\CurrentVersion\Run");
        let val_name = wide_null("KuKuRemote");
        unsafe {
            let mut hkey: *mut c_void = ptr::null_mut();
            let open_st = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                ptr::null(),
                0,
                KEY_SET_VALUE | KEY_QUERY_VALUE,
                ptr::null(),
                &mut hkey,
                ptr::null_mut(),
            );
            if open_st != ERROR_SUCCESS {
                return Err(format!("failed to open HKCU Run registry key (code {open_st})"));
            }
            let res = match cmd_val {
                Some(cmd) => {
                    let wide = wide_null(cmd);
                    let st = RegSetValueExW(
                        hkey,
                        val_name.as_ptr(),
                        0,
                        REG_SZ,
                        wide.as_ptr() as *const u8,
                        (wide.len() * 2) as u32,
                    );
                    if st == ERROR_SUCCESS {
                        Ok(true)
                    } else {
                        Err(format!("failed to register Windows autostart (code {st})"))
                    }
                }
                None => {
                    let st = RegDeleteValueW(hkey, val_name.as_ptr());
                    if st == ERROR_SUCCESS || st == ERROR_FILE_NOT_FOUND {
                        Ok(false)
                    } else {
                        Err(format!("failed to remove Windows autostart (code {st})"))
                    }
                }
            };
            let _ = RegCloseKey(hkey);
            res
        }
    }
}

#[cfg(target_os = "windows")]
static WIN_AUTOSTART_CACHE_STATE: std::sync::atomic::AtomicU8 =
    std::sync::atomic::AtomicU8::new(0); // 0 = uncached, 1 = false, 2 = true
#[cfg(target_os = "windows")]
static WIN_AUTOSTART_CACHE_EPOCH_MS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

#[cfg(target_os = "windows")]
fn win_autostart_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(1)
        .max(1)
}

#[cfg(target_os = "windows")]
fn store_win_autostart_cache(enabled: bool) {
    use std::sync::atomic::Ordering;
    WIN_AUTOSTART_CACHE_STATE.store(if enabled { 2 } else { 1 }, Ordering::Release);
    WIN_AUTOSTART_CACHE_EPOCH_MS.store(win_autostart_now_ms(), Ordering::Release);
}

#[cfg(target_os = "windows")]
fn query_windows_autostart_uncached() -> bool {
    if win_reg::query_run_entry_exists() {
        return true;
    }
    let sys_root = std::env::var_os("SystemRoot")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"));
    let task_path = sys_root.join(r"System32\Tasks\KuKuRemoteAutostart");
    if task_path.is_file() {
        return true;
    }
    // When running elevated (`requireAdministrator`), `System32\Tasks` is directly readable,
    // so absence of `KuKuRemoteAutostart` on disk is authoritative with zero child processes.
    if crate::desktop_host::is_process_elevated() {
        return false;
    }
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("schtasks")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["/Query", "/TN", "KuKuRemoteAutostart"])
        .output()
        .is_ok_and(|o| o.status.success())
}

pub fn is_autostart_enabled() -> bool {
    if kuku_remote::portable::is_portable_mode() {
        return false;
    }
    #[cfg(target_os = "macos")]
    {
        macos_plist_path()
            .and_then(|p| fs::read_to_string(p).ok())
            .is_some_and(|raw| raw.contains("<key>RunAtLoad</key>") && raw.contains("<true/>"))
    }
    #[cfg(target_os = "linux")]
    {
        linux_desktop_path()
            .and_then(|p| fs::read_to_string(p).ok())
            .is_some_and(|raw| !raw.contains("X-GNOME-Autostart-enabled=false") && !raw.contains("Hidden=true"))
    }
    #[cfg(target_os = "windows")]
    {
        use std::sync::atomic::Ordering;
        const CACHE_TTL_MS: u64 = 120_000;
        let now = win_autostart_now_ms();
        let cached = WIN_AUTOSTART_CACHE_STATE.load(Ordering::Acquire);
        let cached_at = WIN_AUTOSTART_CACHE_EPOCH_MS.load(Ordering::Acquire);
        if cached != 0 && now.saturating_sub(cached_at) < CACHE_TTL_MS {
            return cached == 2;
        }
        let enabled = query_windows_autostart_uncached();
        store_win_autostart_cache(enabled);
        enabled
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        false
    }
}

pub fn set_autostart_enabled(enabled: bool) -> Result<bool, String> {
    if kuku_remote::portable::is_portable_mode() {
        if enabled {
            return Err("便携模式下禁止写入宿主机开机自启动（Zero-Host-Trace）".into());
        }
        return Ok(false);
    }
    #[cfg(target_os = "macos")]
    {
        let plist = macos_plist_path().ok_or_else(|| "HOME directory unavailable".to_owned())?;
        if enabled {
            if let Some(parent) = plist.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("failed to create LaunchAgents directory: {e}"))?;
            }
            let exe = current_executable_string()?;
            let content = format_macos_launch_agent_plist(&exe);
            fs::write(&plist, content)
                .map_err(|e| format!("failed to write LaunchAgent plist: {e}"))?;
            Ok(true)
        } else {
            remove_file_if_exists(&plist)?;
            Ok(false)
        }
    }
    #[cfg(target_os = "linux")]
    {
        let desktop = linux_desktop_path().ok_or_else(|| "XDG config directory unavailable".to_owned())?;
        if enabled {
            if let Some(parent) = desktop.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("failed to create autostart directory: {e}"))?;
            }
            // Prefer persistent `$APPIMAGE` path over ephemeral `/tmp/.mount_*` FUSE mount path
            let exe = std::env::var_os("APPIMAGE")
                .map(PathBuf::from)
                .filter(|p| p.is_file())
                .map(|p| p.to_string_lossy().into_owned())
                .map(Ok)
                .unwrap_or_else(current_executable_string)?;
            let content = format_linux_autostart_desktop(&exe);
            fs::write(&desktop, content)
                .map_err(|e| format!("failed to write XDG autostart file: {e}"))?;
            Ok(true)
        } else {
            remove_file_if_exists(&desktop)?;
            Ok(false)
        }
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let res = if enabled {
            let exe = current_executable_string()?;
            let cmd_val = format!("\"{exe}\" --autostart");
            // Register highest-privilege Scheduled Task so `requireAdministrator` binary launches
            // silently at Windows logon without UAC prompts or Run-key suppression!
            let task_ok = std::process::Command::new("schtasks")
                .creation_flags(CREATE_NO_WINDOW)
                .args([
                    "/Create",
                    "/TN",
                    "KuKuRemoteAutostart",
                    "/TR",
                    &cmd_val,
                    "/SC",
                    "ONLOGON",
                    "/RL",
                    "HIGHEST",
                    "/F",
                ])
                .output()
                .is_ok_and(|o| o.status.success());
            if task_ok {
                let _ = win_reg::set_run_entry(None);
                Ok(true)
            } else {
                win_reg::set_run_entry(Some(&cmd_val))
            }
        } else {
            let _ = std::process::Command::new("schtasks")
                .creation_flags(CREATE_NO_WINDOW)
                .args(["/Delete", "/TN", "KuKuRemoteAutostart", "/F"])
                .output();
            win_reg::set_run_entry(None)
        };
        if let Ok(applied) = res {
            store_win_autostart_cache(applied);
        } else {
            WIN_AUTOSTART_CACHE_STATE.store(0, std::sync::atomic::Ordering::Release);
        }
        res
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = enabled;
        Ok(false)
    }
}

#[cfg(target_os = "macos")]
fn shell_single_quote(raw: &str) -> String {
    format!("'{}'", raw.replace('\'', "'\\''"))
}

#[cfg(target_os = "macos")]
fn run_macos_admin_shell(shell_cmd: &str) -> Result<(), String> {
    let escaped = shell_cmd.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!("do shell script \"{escaped}\" with administrator privileges");
    let out = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", &script])
        .output()
        .map_err(|e| format!("无法调用 macOS 管理员授权组件: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        if stderr.contains("-128") || stderr.to_ascii_lowercase().contains("canceled") {
            Err("已取消管理员密码授权".to_owned())
        } else if stderr.is_empty() {
            Err("管理员权限执行失败".to_owned())
        } else {
            Err(format!("管理员权限执行失败: {stderr}"))
        }
    }
}

pub fn get_macos_prelogin_status() -> MacosPreloginStatus {
    #[cfg(target_os = "macos")]
    {
        let service_installed = Path::new(MACOS_LOGINWINDOW_PLIST_PATH).is_file();
        let filevault_active = std::process::Command::new("/usr/bin/fdesetup")
            .arg("isactive")
            .output()
            .is_ok_and(|o| {
                o.status.success()
                    || String::from_utf8_lossy(&o.stdout)
                        .trim()
                        .eq_ignore_ascii_case("true")
            });
        let authrestart_supported = std::process::Command::new("/usr/bin/fdesetup")
            .arg("supportsauthrestart")
            .output()
            .is_ok_and(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .trim()
                    .eq_ignore_ascii_case("true")
            });
        MacosPreloginStatus {
            supported: true,
            service_installed,
            filevault_active,
            authrestart_supported,
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        MacosPreloginStatus {
            supported: false,
            service_installed: false,
            filevault_active: false,
            authrestart_supported: false,
        }
    }
}

pub fn install_macos_prelogin_service(user_data_dir: &Path) -> Result<MacosPreloginStatus, String> {
    if kuku_remote::portable::is_portable_mode() {
        return Err("便携模式下禁止安装宿主机系统服务".into());
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::PermissionsExt;
        // Ensure post-login user LaunchAgent is also active for seamless LoginWindow -> Aqua handoff.
        let _ = set_autostart_enabled(true);

        let exe = current_executable_string()?;
        let stage_dir = user_data_dir.join("prelogin-stage");
        let _ = fs::remove_dir_all(&stage_dir);
        fs::create_dir_all(&stage_dir)
            .map_err(|e| format!("创建临时安装目录失败: {e}"))?;
        if let Ok(meta) = fs::metadata(&stage_dir) {
            let mut perms = meta.permissions();
            perms.set_mode(0o700);
            let _ = fs::set_permissions(&stage_dir, perms);
        }

        let stage_data = stage_dir.join("SystemHost");
        fs::create_dir_all(&stage_data)
            .map_err(|e| format!("创建系统宿主配置目录失败: {e}"))?;

        if let Ok(entries) = fs::read_dir(user_data_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if fname.ends_with(".json") || fname.ends_with(".txt") || fname.ends_with(".key") {
                    let _ = fs::copy(&p, stage_data.join(fname));
                }
            }
        }

        // Force `hosting_remembered = true`, `remember_hosting_state = true`, `silent_autostart = true`
        // inside SystemHost's `host_security.json` so LoginWindow boot always starts listening immediately.
        let sec_path = stage_data.join("host_security.json");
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

        let stage_plist = stage_dir.join("com.kukuvm.remote.loginwindow.plist");
        let plist_xml = format_macos_loginwindow_agent_plist(&exe);
        fs::write(&stage_plist, plist_xml)
            .map_err(|e| format!("写入 LoginWindow plist 失败: {e}"))?;

        let q_stage_data = shell_single_quote(&stage_data.to_string_lossy());
        let q_sys_dir = shell_single_quote(MACOS_SYSTEM_HOST_DATA_DIR);
        let q_stage_plist = shell_single_quote(&stage_plist.to_string_lossy());
        let q_dest_plist = shell_single_quote(MACOS_LOGINWINDOW_PLIST_PATH);
        let shell_cmd = format!(
            "mkdir -p {q_sys_dir} && cp -f {q_stage_data}/* {q_sys_dir}/ 2>/dev/null || true; \
             chown -R root:wheel {q_sys_dir} && chmod 700 {q_sys_dir} && chmod 600 {q_sys_dir}/* 2>/dev/null || true; \
             cp -f {q_stage_plist} {q_dest_plist} && chown root:wheel {q_dest_plist} && chmod 644 {q_dest_plist}"
        );
        let res = run_macos_admin_shell(&shell_cmd);
        let _ = fs::remove_dir_all(&stage_dir);
        res?;
        Ok(get_macos_prelogin_status())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = user_data_dir;
        Err("macOS pre-login service is only supported on macOS".to_owned())
    }
}

pub fn uninstall_macos_prelogin_service() -> Result<MacosPreloginStatus, String> {
    #[cfg(target_os = "macos")]
    {
        let q_dest_plist = shell_single_quote(MACOS_LOGINWINDOW_PLIST_PATH);
        let q_sys_dir = shell_single_quote("/Library/Application Support/KuKuRemote");
        let shell_cmd = format!("rm -f {q_dest_plist} && rm -rf {q_sys_dir}");
        run_macos_admin_shell(&shell_cmd)?;
        Ok(get_macos_prelogin_status())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("macOS pre-login service is only supported on macOS".to_owned())
    }
}

pub fn trigger_macos_filevault_authrestart() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::PermissionsExt;
        let cmd_path = std::env::temp_dir().join("kuku-filevault-authrestart.command");
        let script = "#!/bin/zsh\nclear\necho \"=========================================================\"\necho \"  KuKu Remote · FileVault 文件保险箱免锁认证重启\"\necho \"=========================================================\"\necho \"请输入本机管理员登录密码，系统将自动解锁本次重启的 FileVault 预启动层，\"\necho \"重启后将直接进入 macOS 密码登录界面并可立即远程连接：\"\necho \"\"\nsudo /usr/bin/fdesetup authrestart\n";
        fs::write(&cmd_path, script)
            .map_err(|e| format!("无法生成免锁重启脚本: {e}"))?;
        if let Ok(meta) = fs::metadata(&cmd_path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o700);
            let _ = fs::set_permissions(&cmd_path, perms);
        }
        std::process::Command::new("/usr/bin/open")
            .arg(&cmd_path)
            .spawn()
            .map_err(|e| format!("无法打开终端执行 fdesetup authrestart: {e}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("FileVault authrestart is only supported on macOS".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_valid_macos_launch_agent_and_linux_desktop_entries() {
        let plist = format_macos_launch_agent_plist("/Applications/KuKu Remote.app/Contents/MacOS/kuku-remote-app");
        assert!(plist.contains("<string>com.kukuvm.remote.autostart</string>"));
        assert!(plist.contains("<string>/Applications/KuKu Remote.app/Contents/MacOS/kuku-remote-app</string>"));
        assert!(plist.contains("<string>--autostart</string>"));
        assert!(plist.contains("<key>RunAtLoad</key>"));
        assert!(plist.contains("<true/>"));

        let lw_plist = format_macos_loginwindow_agent_plist("/Applications/KuKu Remote.app/Contents/MacOS/kuku-remote-app");
        assert!(lw_plist.contains("<string>com.kukuvm.remote.loginwindow</string>"));
        assert!(lw_plist.contains("<string>LoginWindow</string>"));
        assert!(lw_plist.contains("<string>--loginwindow-agent</string>"));
        assert!(lw_plist.contains("<key>KUKU_REMOTE_DATA_DIR</key>"));

        let desktop = format_linux_autostart_desktop("/usr/bin/kuku-remote-app");
        assert!(desktop.contains("Exec=\"/usr/bin/kuku-remote-app\" --autostart"));
        assert!(desktop.contains("X-GNOME-Autostart-enabled=true"));

        assert_eq!(
            normalize_windows_exe_path(r"\\?\C:\Program Files\KuKu Remote\kuku-remote-app.exe"),
            r"C:\Program Files\KuKu Remote\kuku-remote-app.exe"
        );
    }
}
