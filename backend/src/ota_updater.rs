//! Split Hot-Update Engine (`UI OTA` + Desktop `Core Silent OTA`, Phase 2 & Phase 3).
//!
//! Architecture & Safety Guarantees:
//! 1. **Store & iOS Isolation**:
//!    - Store Android (`flavor-controller`, i.e. `target_os = "android"` without `feature = "role-agent"`)
//!      and `iOS` (`target_os = "ios"`) compile with [`is_split_ota_allowed`] == `false`: zero custom
//!      protocol registration, zero hot-UI disk reads, and zero dynamic bundle downloads.
//! 2. **Zero-Origin-Drift `UI OTA`**:
//!    - Windows, macOS, Linux, and Website Android (`full` / `agent`) keep `tauri://localhost`
//!      (`http://tauri.localhost`) as the primary window origin (preserving `localStorage` and Tauri
//!      IPC capabilities) while serving verified hot UI ES modules and stylesheets from the local
//!      `kukuota` URI scheme (`<data_dir>/hot_ui/v<ver>/`).
//! 3. **Ed25519 + SHA-256 + `KUKU_REMOTE_IPC_ABI` + 3rd-Segment Baseline Gate + 8s Anti-Brick Watchdog**:
//!    - Every OTA artifact is verified against the Cloud Ed25519 authority public key and SHA-256
//!      digest before extraction.
//!    - Minor 4th-segment updates (`0.1.8.00xx`) with matching `KUKU_REMOTE_IPC_ABI` hot-mount in `<1s`.
//!    - If a hot UI fails to confirm health within 8 seconds (or fails twice consecutively), it is
//!      automatically blacklisted and rolled back to the previous healthy version or factory bundle.
//! 4. **Desktop `Core Silent OTA` (Zero Installer Wizard)**:
//!    - Windows atomically swaps `kuku-remote-app.exe` in-place (renaming running `.exe` to `.old.exe`)
//!      and refreshes `KuKuRemoteService` with zero extra UAC prompts.
//!    - macOS verifies fixed code signature (`Identifier=com.kukuvm.remote`, bound `Info.plist`) and
//!      atomically swaps `/Applications/KuKu Remote.app` without mounting `.dmg` images, preserving
//!      Screen Recording and Accessibility TCC permissions.
//!    - Linux atomically replaces writable `APPIMAGE` / ELF binaries in-place.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

#[cfg(not(any(
    target_os = "ios",
    all(target_os = "android", not(feature = "role-agent"))
)))]
use std::fs;
#[cfg(any(target_os = "windows", target_os = "linux"))]
use std::path::PathBuf;
#[cfg(not(any(
    target_os = "ios",
    all(target_os = "android", not(feature = "role-agent"))
)))]
use std::sync::Mutex;

/// Returns `true` when compiled as an unsigned/third-party community build (`community-build`
/// Cargo feature, `KUKU_COMMUNITY_BUILD=1`, or standalone open-source checkout without
/// `KUKU_OFFICIAL_RELEASE=1`), preventing official Split OTA bundles from overwriting custom code.
pub const fn is_community_build() -> bool {
    if cfg!(feature = "community-build") {
        return true;
    }
    match option_env!("KUKU_IS_COMMUNITY_BUILD") {
        Some(raw) => {
            let b = raw.as_bytes();
            b.len() == 1 && b[0] == b'1'
        }
        None => false,
    }
}

/// Compile-time & runtime gate enforcing User Rule #1 (Store `controller` APK disables hot-update),
/// iOS merged `.ipa` packaging, and open-source `community-build` Split OTA isolation.
pub const fn is_split_ota_allowed() -> bool {
    #[cfg(any(target_os = "ios", all(target_os = "android", not(feature = "role-agent"))))]
    {
        false
    }
    #[cfg(not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    )))]
    {
        !is_community_build()
    }
}

/// Pure helper combining compile-time split-OTA eligibility with the runtime Lite edition flag.
pub const fn split_ota_enabled_for(allowed_by_build: bool, is_lite: bool) -> bool {
    allowed_by_build && !is_lite
}

/// Runtime split-OTA gate combining [`is_split_ota_allowed`] with `!crate::ops::is_lite_edition()`.
pub fn split_ota_enabled() -> bool {
    split_ota_enabled_for(is_split_ota_allowed(), crate::ops::is_lite_edition())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HotUiBootDescriptor {
    pub active: bool,
    pub version: String,
    pub native_version: String,
    pub base_url: String,
    pub entry_js: String,
    pub css_files: Vec<String>,
}

impl HotUiBootDescriptor {
    pub fn inactive() -> Self {
        Self {
            active: false,
            version: kuku_proto::native_build_version(),
            native_version: kuku_proto::native_build_version(),
            base_url: String::new(),
            entry_js: String::new(),
            css_files: Vec::new(),
        }
    }
}

#[cfg(not(any(
    target_os = "ios",
    all(target_os = "android", not(feature = "role-agent"))
)))]
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct HotUiPersistedState {
    #[serde(default)]
    active_version: Option<String>,
    #[serde(default)]
    previous_good_version: Option<String>,
    #[serde(default)]
    pending_boot_attempts: u32,
    #[serde(default)]
    healthy_confirmed: bool,
    #[serde(default)]
    blacklisted_versions: Vec<String>,
}

#[cfg(not(any(
    target_os = "ios",
    all(target_os = "android", not(feature = "role-agent"))
)))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UiEntryManifestFile {
    entry_js: String,
    #[serde(default)]
    css_files: Vec<String>,
}

#[cfg(not(any(
    target_os = "ios",
    all(target_os = "android", not(feature = "role-agent"))
)))]
#[derive(Debug, Clone, Serialize, Deserialize)]
struct InstalledUiMetaFile {
    version: String,
    baseline_semver: String,
    required_ipc_abi: u32,
    installed_at_ms: u64,
}

#[cfg(not(any(
    target_os = "ios",
    all(target_os = "android", not(feature = "role-agent"))
)))]
static HOT_UI_LOCK: Mutex<()> = Mutex::new(());

pub fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Sweeps leftover `.old.exe`, `.staging`, and `.part.*` files/directories in `exe_dir` and
/// `data_dir` from prior `Core Silent OTA` or interrupted `UI OTA` operations, ignoring errors if
/// an exiting parent process still holds a file lock or the installation directory is read-only.
pub fn sweep_stale_ota_artifacts_in_dirs(exe_dir: Option<&Path>, data_dir: Option<&Path>) {
    if let Some(parent) = exe_dir {
        for exact in [
            "kuku-remote-app.old.exe",
            "kuku-remote-app.staging.exe",
            "kuku-remote.old.exe",
            "kuku-remote.staging.exe",
        ] {
            let p = parent.join(exact);
            if p.is_file() {
                let _ = std::fs::remove_file(&p);
            }
        }
        if let Ok(entries) = std::fs::read_dir(parent) {
            for entry in entries.flatten() {
                let path = entry.path();
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let lower = name.to_ascii_lowercase();
                let is_stale_exe_or_stage = ((lower.starts_with("kuku-remote")
                    && (lower.ends_with(".old.exe")
                        || lower.ends_with(".staging.exe")
                        || lower.ends_with(".staging")))
                    || name.starts_with(".kuku-remote-stage-"))
                    && path.is_file();
                if is_stale_exe_or_stage {
                    let _ = std::fs::remove_file(&path);
                } else if (name.starts_with(".kuku-remote-ota-stage-")
                    || name == ".KuKu-Remote-backup.app")
                    && path.is_dir()
                {
                    let _ = std::fs::remove_dir_all(&path);
                }
            }
        }
    }

    if let Some(dd) = data_dir {
        let hot_ui = dd.join("hot_ui");
        if let Ok(entries) = std::fs::read_dir(&hot_ui) {
            for entry in entries.flatten() {
                let path = entry.path();
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if name.starts_with(".staging-") && path.is_dir() {
                    let _ = std::fs::remove_dir_all(&path);
                } else if name == "state.json.tmp" && path.is_file() {
                    let _ = std::fs::remove_file(&path);
                }
            }
        }
        let updates = dd.join("updates");
        if let Ok(entries) = std::fs::read_dir(&updates) {
            for entry in entries.flatten() {
                let path = entry.path();
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let lower = name.to_ascii_lowercase();
                if (lower.contains(".part.")
                    || lower.ends_with(".staging")
                    || lower.ends_with(".staging.exe")
                    || (lower.starts_with("core-patch-") && lower.ends_with(".pkg"))
                    || (lower.starts_with("ui-bundle-") && lower.ends_with(".tar.gz")))
                    && path.is_file()
                {
                    let _ = std::fs::remove_file(&path);
                }
            }
        }
    }
}

/// Cleans up stale `.old.exe` / `.staging` files left behind by a previous Windows/Desktop in-place Core OTA swap.
pub fn cleanup_stale_old_executables() {
    if let Ok(cur) = std::env::current_exe()
        && let Some(parent) = cur.parent()
    {
        let parent_buf = parent.to_path_buf();
        sweep_stale_ota_artifacts_in_dirs(Some(&parent_buf), None);
        #[cfg(target_os = "windows")]
        {
            // On Windows, `apply_windows_core_patch_in_place` spawns the new `.exe` right before
            // `app.exit(0)`; retry once after 1.5s once the old process releases its image lock.
            let _ = std::thread::Builder::new()
                .name("kuku-ota-old-sweep".into())
                .spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                    sweep_stale_ota_artifacts_in_dirs(Some(&parent_buf), None);
                });
        }
    }
}

/// Initializes local `hot_ui` state on process startup, pruning any superseded hot UI bundles if
/// the native binary itself was upgraded to an equal/newer version or a new `X.Y.Z` baseline.
pub fn init_hot_ui_on_startup(data_dir: &Path) {
    #[cfg(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    ))]
    {
        let _ = data_dir;
        kuku_proto::set_active_ota_ui_version(None);
    }

    #[cfg(not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    )))]
    {
        if !split_ota_enabled() {
            kuku_proto::set_active_ota_ui_version(None);
            return;
        }
        let _guard = HOT_UI_LOCK.lock().ok();
        sweep_stale_ota_artifacts_in_dirs(None, Some(data_dir));
        let root = data_dir.join("hot_ui");
        let state_path = root.join("state.json");
        let Ok(raw) = fs::read_to_string(&state_path) else {
            kuku_proto::set_active_ota_ui_version(None);
            return;
        };
        let Ok(mut st) = serde_json::from_str::<HotUiPersistedState>(&raw) else {
            kuku_proto::set_active_ota_ui_version(None);
            return;
        };
        let native_ver = kuku_proto::native_build_version();
        if let Some(ref act) = st.active_version.clone() {
            let valid = is_installed_ui_dir_compatible(&root, act, &native_ver);
            if !valid {
                st.active_version = None;
                st.previous_good_version = None;
                st.pending_boot_attempts = 0;
                st.healthy_confirmed = false;
                let _ = save_hot_ui_state(&root, &st);
                prune_unused_hot_ui_dirs(&root, None, None);
                kuku_proto::set_active_ota_ui_version(None);
                return;
            }
            kuku_proto::set_active_ota_ui_version(Some(act.clone()));
        } else {
            kuku_proto::set_active_ota_ui_version(None);
        }
    }
}

/// Returns the active `hot_ui` entry descriptor for `boot.ts` (and increments unconfirmed boot
/// attempt counter so two consecutive crashes automatically roll back to factory UI).
pub fn get_hot_ui_boot_descriptor_inner(data_dir: &Path) -> HotUiBootDescriptor {
    #[cfg(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    ))]
    {
        let _ = data_dir;
        HotUiBootDescriptor::inactive()
    }

    #[cfg(not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    )))]
    {
        if !split_ota_enabled() {
            return HotUiBootDescriptor::inactive();
        }
        let _guard = HOT_UI_LOCK.lock().ok();
        let root = data_dir.join("hot_ui");
        let state_path = root.join("state.json");
        let Ok(raw) = fs::read_to_string(&state_path) else {
            return HotUiBootDescriptor::inactive();
        };
        let Ok(mut st) = serde_json::from_str::<HotUiPersistedState>(&raw) else {
            return HotUiBootDescriptor::inactive();
        };
        let native_ver = kuku_proto::native_build_version();

        while let Some(act) = st.active_version.clone() {
            if st.blacklisted_versions.iter().any(|b| b == &act)
                || !is_installed_ui_dir_compatible(&root, &act, &native_ver)
            {
                rollback_state_locked(&mut st);
                let _ = save_hot_ui_state(&root, &st);
                continue;
            }
            if !st.healthy_confirmed {
                if st.pending_boot_attempts >= 2 {
                    if !st.blacklisted_versions.iter().any(|b| b == &act) {
                        st.blacklisted_versions.push(act.clone());
                    }
                    rollback_state_locked(&mut st);
                    let _ = save_hot_ui_state(&root, &st);
                    continue;
                }
                st.pending_boot_attempts = st.pending_boot_attempts.saturating_add(1);
                let _ = save_hot_ui_state(&root, &st);
            }
            let ver_dir = root.join(format!("v{act}"));
            let entry_path = ver_dir.join("kuku-ui-entry.json");
            let Ok(entry_raw) = fs::read_to_string(&entry_path) else {
                rollback_state_locked(&mut st);
                let _ = save_hot_ui_state(&root, &st);
                continue;
            };
            let Ok(entry) = serde_json::from_str::<UiEntryManifestFile>(&entry_raw) else {
                rollback_state_locked(&mut st);
                let _ = save_hot_ui_state(&root, &st);
                continue;
            };
            let clean_entry = entry.entry_js.trim().trim_start_matches('/').to_owned();
            if clean_entry.is_empty() || !is_safe_rel_path(&clean_entry) || !ver_dir.join(&clean_entry).is_file() {
                rollback_state_locked(&mut st);
                let _ = save_hot_ui_state(&root, &st);
                continue;
            }
            let css_files: Vec<String> = entry
                .css_files
                .into_iter()
                .map(|c| c.trim().trim_start_matches('/').to_owned())
                .filter(|c| !c.is_empty() && is_safe_rel_path(c) && ver_dir.join(c).is_file())
                .collect();

            kuku_proto::set_active_ota_ui_version(Some(act.clone()));
            let base_url = kukuota_base_url_for_version(&act);
            return HotUiBootDescriptor {
                active: true,
                version: act,
                native_version: native_ver,
                base_url,
                entry_js: clean_entry,
                css_files,
            };
        }

        kuku_proto::set_active_ota_ui_version(None);
        HotUiBootDescriptor::inactive()
    }
}

/// Called by React `<App />` once the hot UI bundle renders cleanly, disarming the anti-brick counter.
pub fn confirm_hot_ui_healthy_inner(data_dir: &Path, version: &str) {
    #[cfg(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    ))]
    {
        let _ = (data_dir, version);
    }

    #[cfg(not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    )))]
    {
        if !split_ota_enabled() {
            return;
        }
        let _guard = HOT_UI_LOCK.lock().ok();
        let root = data_dir.join("hot_ui");
        let state_path = root.join("state.json");
        let Ok(raw) = fs::read_to_string(&state_path) else {
            return;
        };
        let Ok(mut st) = serde_json::from_str::<HotUiPersistedState>(&raw) else {
            return;
        };
        let clean_v = version.trim().trim_start_matches(['v', 'V']);
        if st.active_version.as_deref() == Some(clean_v) {
            st.healthy_confirmed = true;
            st.pending_boot_attempts = 0;
            let _ = save_hot_ui_state(&root, &st);
            prune_unused_hot_ui_dirs(
                &root,
                st.active_version.as_deref(),
                st.previous_good_version.as_deref(),
            );
        }
    }
}

/// Immediately blacklists a broken `hot_ui` version and rolls back to the previous working UI or factory bundle.
pub fn report_hot_ui_boot_failure_inner(data_dir: &Path, version: &str, reason: &str) {
    #[cfg(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    ))]
    {
        let _ = (data_dir, version, reason);
    }

    #[cfg(not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    )))]
    {
        if !split_ota_enabled() {
            return;
        }
        let _guard = HOT_UI_LOCK.lock().ok();
        let root = data_dir.join("hot_ui");
        let state_path = root.join("state.json");
        let mut st = fs::read_to_string(&state_path)
            .ok()
            .and_then(|s| serde_json::from_str::<HotUiPersistedState>(&s).ok())
            .unwrap_or_default();
        let prev_active_for_notice = st.active_version.clone();
        let clean_v = version.trim().trim_start_matches(['v', 'V']).to_owned();
        let mut rolled_back_to: Option<String> = None;
        if !clean_v.is_empty() && !st.blacklisted_versions.iter().any(|b| b == &clean_v) {
            st.blacklisted_versions.push(clean_v.clone());
        }
        if st.active_version.as_deref() == Some(clean_v.as_str()) {
            rollback_state_locked(&mut st);
            rolled_back_to = Some(
                st.active_version
                    .clone()
                    .unwrap_or_else(kuku_proto::native_build_version),
            );
        }
        let _ = save_hot_ui_state(&root, &st);
        kuku_proto::set_active_ota_ui_version(st.active_version.clone());
        drop(_guard);
        if let Some(restored_v) = rolled_back_to
            && prev_active_for_notice.as_deref() == Some(clean_v.as_str())
        {
            crate::ota_rollback::record_auto_ui_rollback_notice(
                data_dir,
                &restored_v,
                &clean_v,
                reason,
            );
        }
        kuku_proto::record_diag(
            kuku_proto::DiagLevel::Warn,
            "ota.ui_rollback",
            &format!("rolled back broken hot_ui v{clean_v}: {reason}"),
        );
    }
}

#[cfg(not(any(
    target_os = "ios",
    all(target_os = "android", not(feature = "role-agent"))
)))]
pub(crate) fn rollback_hot_ui_to_previous_or_factory(
    data_dir: &Path,
    expected_broken_ver: &str,
) -> Result<String, String> {
    let _guard = HOT_UI_LOCK.lock().ok();
    let root = data_dir.join("hot_ui");
    let state_path = root.join("state.json");
    let mut st = fs::read_to_string(&state_path)
        .ok()
        .and_then(|s| serde_json::from_str::<HotUiPersistedState>(&s).ok())
        .unwrap_or_default();
    let clean_broken = expected_broken_ver.trim().trim_start_matches(['v', 'V']).to_owned();
    if !clean_broken.is_empty() && !st.blacklisted_versions.iter().any(|b| b == &clean_broken) {
        st.blacklisted_versions.push(clean_broken.clone());
    }
    if st.active_version.as_deref() == Some(clean_broken.as_str()) {
        rollback_state_locked(&mut st);
    }
    save_hot_ui_state(&root, &st)?;
    let restored = st
        .active_version
        .clone()
        .unwrap_or_else(kuku_proto::native_build_version);
    kuku_proto::set_active_ota_ui_version(st.active_version.clone());
    prune_unused_hot_ui_dirs(
        &root,
        st.active_version.as_deref(),
        st.previous_good_version.as_deref(),
    );
    Ok(restored)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn prune_hot_ui_newer_than(data_dir: &Path, max_ver: &str) {
    let _guard = HOT_UI_LOCK.lock().ok();
    let root = data_dir.join("hot_ui");
    let state_path = root.join("state.json");
    let mut st = fs::read_to_string(&state_path)
        .ok()
        .and_then(|s| serde_json::from_str::<HotUiPersistedState>(&s).ok())
        .unwrap_or_default();
    let mut changed = false;
    if let Some(ref act) = st.active_version
        && kuku_proto::is_newer_semver(act, max_ver)
    {
        st.active_version = None;
        st.healthy_confirmed = false;
        st.pending_boot_attempts = 0;
        changed = true;
    }
    if let Some(ref prev) = st.previous_good_version
        && kuku_proto::is_newer_semver(prev, max_ver)
    {
        st.previous_good_version = None;
        changed = true;
    }
    if changed {
        let _ = save_hot_ui_state(&root, &st);
    }
    if let Ok(entries) = fs::read_dir(&root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if let Some(ver) = name.strip_prefix('v')
                && kuku_proto::is_newer_semver(ver, max_ver)
            {
                let _ = fs::remove_dir_all(&p);
            }
        }
    }
    kuku_proto::set_active_ota_ui_version(st.active_version);
}

#[cfg(not(any(
    target_os = "ios",
    all(target_os = "android", not(feature = "role-agent"))
)))]
fn kukuota_base_url_for_version(ver: &str) -> String {
    #[cfg(any(target_os = "windows", target_os = "android"))]
    {
        format!("http://kukuota.localhost/v{ver}")
    }
    #[cfg(not(any(target_os = "windows", target_os = "android")))]
    {
        format!("kukuota://localhost/v{ver}")
    }
}

#[cfg(not(any(
    target_os = "ios",
    all(target_os = "android", not(feature = "role-agent"))
)))]
fn rollback_state_locked(st: &mut HotUiPersistedState) {
    let prev = st.previous_good_version.take();
    if let Some(p) = prev
        && !st.blacklisted_versions.iter().any(|b| b == &p)
    {
        st.active_version = Some(p);
        st.healthy_confirmed = true;
        st.pending_boot_attempts = 0;
    } else {
        st.active_version = None;
        st.healthy_confirmed = false;
        st.pending_boot_attempts = 0;
    }
}

#[cfg(not(any(
    target_os = "ios",
    all(target_os = "android", not(feature = "role-agent"))
)))]
fn save_hot_ui_state(root: &Path, st: &HotUiPersistedState) -> Result<(), String> {
    fs::create_dir_all(root).map_err(|e| format!("failed creating hot_ui dir: {e}"))?;
    let json = serde_json::to_vec_pretty(st).map_err(|e| e.to_string())?;
    let tmp = root.join("state.json.tmp");
    fs::write(&tmp, &json).map_err(|e| format!("failed writing hot_ui state: {e}"))?;
    fs::rename(&tmp, root.join("state.json"))
        .map_err(|e| format!("failed committing hot_ui state: {e}"))
}

#[cfg(not(any(
    target_os = "ios",
    all(target_os = "android", not(feature = "role-agent"))
)))]
fn is_installed_ui_dir_compatible(root: &Path, ver: &str, native_ver: &str) -> bool {
    if !kuku_proto::is_newer_semver(ver, native_ver) {
        return false;
    }
    if !kuku_proto::is_same_major_minor_patch(ver, native_ver) {
        return false;
    }
    let ver_dir = root.join(format!("v{ver}"));
    let meta_path = ver_dir.join("ota-meta.json");
    let Ok(raw) = fs::read_to_string(&meta_path) else {
        return false;
    };
    let Ok(meta) = serde_json::from_str::<InstalledUiMetaFile>(&raw) else {
        return false;
    };
    meta.required_ipc_abi == kuku_proto::KUKU_REMOTE_IPC_ABI
        && ver_dir.join("kuku-ui-entry.json").is_file()
}

#[cfg(not(any(
    target_os = "ios",
    all(target_os = "android", not(feature = "role-agent"))
)))]
fn prune_unused_hot_ui_dirs(root: &Path, keep_a: Option<&str>, keep_b: Option<&str>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let ka = keep_a.map(|v| format!("v{v}"));
    let kb = keep_b.map(|v| format!("v{v}"));
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.starts_with('v') {
            continue;
        }
        if ka.as_deref() == Some(name) || kb.as_deref() == Some(name) {
            continue;
        }
        let _ = fs::remove_dir_all(&p);
    }
}

#[cfg(not(any(
    target_os = "ios",
    all(target_os = "android", not(feature = "role-agent"))
)))]
fn is_safe_rel_path(rel: &str) -> bool {
    if rel.is_empty() || rel.contains('\\') || rel.contains(':') || rel.contains('\0') {
        return false;
    }
    for seg in rel.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return false;
        }
    }
    true
}

/// Serves static files from `<data_dir>/hot_ui/v<ver>/<path>` for the `kukuota` URI scheme.
#[cfg(not(any(
    target_os = "ios",
    all(target_os = "android", not(feature = "role-agent"))
)))]
pub fn resolve_kukuota_asset(
    data_dir: &Path,
    method: &str,
    raw_path: &str,
) -> (u16, &'static str, Vec<u8>) {
    if method == "OPTIONS" {
        return (204, "text/plain; charset=utf-8", Vec::new());
    }

    let raw_path = raw_path.trim_start_matches('/');
    let mut parts = raw_path.splitn(2, '/');
    let ver_seg = parts.next().unwrap_or("");
    let file_rel = parts.next().unwrap_or("");
    if !ver_seg.starts_with('v')
        || ver_seg.len() < 4
        || ver_seg.contains("..")
        || !is_safe_rel_path(file_rel)
    {
        return (403, "text/plain; charset=utf-8", b"forbidden path".to_vec());
    }

    let full_path = data_dir.join("hot_ui").join(ver_seg).join(file_rel);
    let Ok(bytes) = fs::read(&full_path) else {
        return (404, "text/plain; charset=utf-8", b"not found".to_vec());
    };

    (200, guess_mime_type(file_rel), bytes)
}

#[cfg(not(any(
    target_os = "ios",
    all(target_os = "android", not(feature = "role-agent"))
)))]
fn guess_mime_type(path: &str) -> &'static str {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".js") || lower.ends_with(".mjs") {
        "text/javascript; charset=utf-8"
    } else if lower.ends_with(".css") {
        "text/css; charset=utf-8"
    } else if lower.ends_with(".json") {
        "application/json; charset=utf-8"
    } else if lower.ends_with(".svg") {
        "image/svg+xml"
    } else if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".woff2") {
        "font/woff2"
    } else if lower.ends_with(".wasm") {
        "application/wasm"
    } else if lower.ends_with(".html") {
        "text/html; charset=utf-8"
    } else {
        "application/octet-stream"
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct AppUpdateProgressEvent {
    pub stage: String,
    pub version: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: u8,
    pub speed_bps: u64,
    pub detail: String,
}

pub fn emit_app_update_progress(
    ui: Option<&dyn crate::ui_port::UiPort>,
    stage: &str,
    version: &str,
    downloaded_bytes: u64,
    total_bytes: u64,
    speed_bps: u64,
    detail: &str,
) {
    let Some(handle) = ui else {
        return;
    };
    let percent = if matches!(stage, "verifying" | "applying" | "done") {
        100u8
    } else {
        (downloaded_bytes.saturating_mul(100))
            .checked_div(total_bytes)
            .map(|p| p.min(100) as u8)
            .unwrap_or(0)
    };
    let payload = AppUpdateProgressEvent {
        stage: stage.to_owned(),
        version: version.to_owned(),
        downloaded_bytes,
        total_bytes,
        percent,
        speed_bps,
        detail: detail.to_owned(),
    };
    handle.emit_json(
        "app-update-progress",
        serde_json::to_value(&payload).unwrap_or_default(),
    );
}

/// Pure-Rust safe `.tar.gz` extractor for `UI OTA` bundles (zero external `tar` dependency, strict
/// Zip-Slip / symlink / size bounds enforcement, zero whole-archive RAM buffering).
#[cfg(any(
    test,
    not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    ))
))]
pub fn extract_safe_ui_tar_gz(tar_gz_bytes: &[u8], dest_dir: &Path) -> Result<usize, String> {
    extract_safe_ui_tar_gz_reader(std::io::Cursor::new(tar_gz_bytes), dest_dir)
}

#[cfg(any(
    test,
    not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    ))
))]
pub fn extract_safe_ui_tar_gz_file(archive_path: &Path, dest_dir: &Path) -> Result<usize, String> {
    let file = std::fs::File::open(archive_path)
        .map_err(|e| format!("读取前端热更包失败: {e}"))?;
    let buffered = std::io::BufReader::with_capacity(256 * 1024, file);
    extract_safe_ui_tar_gz_reader(buffered, dest_dir)
}

#[cfg(any(
    test,
    not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    ))
))]
fn extract_safe_ui_tar_gz_reader<R: std::io::Read>(
    reader: R,
    dest_dir: &Path,
) -> Result<usize, String> {
    use std::io::{Read as _, Write as _};

    const MAX_TOTAL_EXTRACTED_BYTES: u64 = 48 * 1024 * 1024;
    const MAX_FILES: usize = 2048;

    std::fs::create_dir_all(dest_dir)
        .map_err(|e| format!("failed creating extraction dir: {e}"))?;
    let mut gz = flate2::read::GzDecoder::new(reader);

    fn read_header_or_eof<R: std::io::Read>(
        r: &mut R,
        header: &mut [u8; 512],
    ) -> Result<bool, String> {
        let mut filled = 0usize;
        while filled < 512 {
            let n = r
                .read(&mut header[filled..])
                .map_err(|e| format!("corrupt gzip/tar stream: {e}"))?;
            if n == 0 {
                if filled == 0 {
                    return Ok(false);
                }
                return Err("truncated tar header".into());
            }
            filled += n;
        }
        Ok(true)
    }

    fn skip_exact<R: std::io::Read>(r: &mut R, mut count: u64) -> Result<(), String> {
        let mut scratch = [0u8; 4096];
        while count > 0 {
            let step = (count as usize).min(scratch.len());
            let n = r
                .read(&mut scratch[..step])
                .map_err(|e| format!("corrupt tar payload: {e}"))?;
            if n == 0 {
                return Err("truncated tar entry payload".into());
            }
            count -= n as u64;
        }
        Ok(())
    }

    let mut total_extracted = 0u64;
    let mut extracted_files = 0usize;
    let mut gnu_long_name: Option<String> = None;
    let mut header = [0u8; 512];

    while read_header_or_eof(&mut gz, &mut header)? {
        if header.iter().all(|&b| b == 0) {
            break;
        }

        let size = parse_tar_octal(&header[124..136])?;
        let typeflag = header[156];
        let pad_rem = (512 - (size % 512)) % 512;

        total_extracted = total_extracted.saturating_add(size);
        if total_extracted > MAX_TOTAL_EXTRACTED_BYTES {
            return Err("extracted UI archive exceeds 48 MiB safety ceiling".into());
        }

        if typeflag == b'L' {
            if size > 4096 {
                return Err("GNU long name entry exceeds 4 KiB limit".into());
            }
            let mut long_buf = vec![0u8; size as usize];
            gz.read_exact(&mut long_buf)
                .map_err(|_| "truncated tar entry payload".to_owned())?;
            skip_exact(&mut gz, pad_rem)?;
            gnu_long_name = Some(trim_tar_field(&long_buf));
            continue;
        }
        if typeflag == b'x' || typeflag == b'g' {
            // PAX extended header — ignore metadata, next header holds actual entry
            skip_exact(&mut gz, size.saturating_add(pad_rem))?;
            continue;
        }

        let raw_name = if let Some(long) = gnu_long_name.take() {
            long
        } else {
            let name = trim_tar_field(&header[0..100]);
            let prefix = trim_tar_field(&header[345..500]);
            if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            }
        };

        let rel = raw_name
            .trim()
            .trim_start_matches("./")
            .trim_start_matches('/')
            .trim_end_matches('/');
        if rel.is_empty() {
            skip_exact(&mut gz, size.saturating_add(pad_rem))?;
            continue;
        }
        for seg in rel.split('/') {
            if seg.is_empty()
                || seg == "."
                || seg == ".."
                || seg.contains('\\')
                || seg.contains(':')
            {
                return Err(format!("unsafe tar entry path rejected: '{raw_name}'"));
            }
        }

        match typeflag {
            b'5' => {
                std::fs::create_dir_all(dest_dir.join(rel))
                    .map_err(|e| format!("failed creating dir '{rel}': {e}"))?;
                skip_exact(&mut gz, size.saturating_add(pad_rem))?;
            }
            0 | b'0' => {
                extracted_files += 1;
                if extracted_files > MAX_FILES {
                    return Err("UI bundle exceeds maximum allowed file count".into());
                }
                let out_path = dest_dir.join(rel);
                if let Some(parent) = out_path.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| format!("failed creating parent for '{rel}': {e}"))?;
                }
                let out_file = std::fs::File::create(&out_path)
                    .map_err(|e| format!("failed creating '{rel}': {e}"))?;
                let mut writer = std::io::BufWriter::with_capacity(64 * 1024, out_file);
                let mut limited = (&mut gz).take(size);
                let copied = std::io::copy(&mut limited, &mut writer)
                    .map_err(|e| format!("failed streaming '{rel}': {e}"))?;
                if copied != size {
                    return Err("truncated tar entry payload".into());
                }
                writer
                    .flush()
                    .map_err(|e| format!("failed flushing '{rel}': {e}"))?;
                skip_exact(&mut gz, pad_rem)?;
            }
            b'1' | b'2' => {
                return Err(format!(
                    "symlinks/hardlinks prohibited in UI bundle: '{raw_name}'"
                ));
            }
            _ => {
                skip_exact(&mut gz, size.saturating_add(pad_rem))?;
            }
        }
    }

    if extracted_files == 0 {
        return Err("UI bundle tar archive contained zero files".into());
    }
    Ok(extracted_files)
}

#[cfg(any(
    test,
    not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    ))
))]
fn trim_tar_field(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).trim().to_owned()
}

#[cfg(any(
    test,
    not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    ))
))]
fn parse_tar_octal(field: &[u8]) -> Result<u64, String> {
    if field.first().copied() == Some(0x80) {
        // Base-256 GNU binary size extension
        let mut val: u64 = 0;
        for &b in &field[1..] {
            val = val.checked_shl(8).ok_or("tar size overflow")? | u64::from(b);
        }
        return Ok(val);
    }
    let s = trim_tar_field(field);
    if s.is_empty() {
        return Ok(0);
    }
    u64::from_str_radix(&s, 8).map_err(|e| format!("invalid tar octal size '{s}': {e}"))
}

#[cfg(any(
    test,
    not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    ))
))]
fn hex_lower_32(digest: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(digest.len() * 2);
    for &b in digest {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

#[cfg(any(
    test,
    not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    ))
))]
pub(crate) fn compute_file_sha256_streaming(path: &Path) -> Result<(String, u64), String> {
    use sha2::{Digest, Sha256};
    use std::io::Read as _;

    let mut file =
        std::fs::File::open(path).map_err(|e| format!("读取更新包文件失败: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 512 * 1024];
    let mut total = 0u64;
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("校验更新包读取失败: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total = total.saturating_add(n as u64);
    }
    Ok((hex_lower_32(&hasher.finalize()), total))
}

#[cfg(any(
    test,
    not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    ))
))]
fn parse_content_range_total_len(raw_hdr: &str) -> Option<u64> {
    let (_, total_part) = raw_hdr.trim().rsplit_once('/')?;
    let trimmed = total_part.trim();
    if trimmed == "*" || trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<u64>().ok().filter(|&v| v > 0)
}

#[cfg(any(
    test,
    not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    ))
))]
fn response_supports_byte_ranges(headers: &reqwest::header::HeaderMap) -> bool {
    let mut saw_bytes = false;
    for val in headers.get_all(reqwest::header::ACCEPT_RANGES) {
        let Ok(s) = val.to_str() else {
            continue;
        };
        for token in s.split(',').map(str::trim) {
            if token.eq_ignore_ascii_case("none") {
                return false;
            }
            if token.eq_ignore_ascii_case("bytes") {
                saw_bytes = true;
            }
        }
    }
    saw_bytes
}

#[cfg(any(
    test,
    not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    ))
))]
fn write_slice_at_offset(file: &std::fs::File, offset: u64, data: &[u8]) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileExt;
        file.write_all_at(data, offset)
            .map_err(|e| format!("写入更新包分片失败: {e}"))
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileExt;
        let mut cur_off = offset;
        let mut rem = data;
        while !rem.is_empty() {
            let n = file
                .seek_write(rem, cur_off)
                .map_err(|e| format!("写入更新包分片失败: {e}"))?;
            if n == 0 {
                return Err("写入更新包分片返回 0 字节".into());
            }
            cur_off = cur_off.saturating_add(n as u64);
            rem = &rem[n..];
        }
        Ok(())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (file, offset, data);
        Err("当前平台不支持定位写入".into())
    }
}

#[cfg(any(
    test,
    not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    ))
))]
fn build_ota_http_client(no_proxy: bool) -> Result<reqwest::Client, String> {
    let tls = kuku_remote::rustls_http_client_config()
        .map_err(|e| format!("初始化内置 TLS 根证书失败: {e}"))?;
    let mut b = reqwest::Client::builder()
        .tls_backend_preconfigured(tls)
        .connect_timeout(std::time::Duration::from_secs(8))
        .read_timeout(std::time::Duration::from_secs(45))
        .pool_max_idle_per_host(8)
        .pool_idle_timeout(std::time::Duration::from_secs(30))
        .tcp_nodelay(true)
        .user_agent(concat!("KuKuUpdater/", env!("CARGO_PKG_VERSION")));
    if no_proxy {
        b = b.no_proxy();
    } else {
        b = b.proxy(reqwest::Proxy::custom(
            kuku_remote::system_proxy::resolve_http_proxy_for_url,
        ));
    }
    b.build().map_err(|e| format!("初始化 HTTP 下载客户端失败: {e}"))
}

#[cfg(any(
    test,
    not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    ))
))]
async fn download_ota_parallel_ranges(
    client: &reqwest::Client,
    url: &str,
    total_bytes: u64,
    tmp_path: &Path,
    on_progress: std::sync::Arc<dyn Fn(u64, u64, u64) + Send + Sync>,
) -> Result<(), String> {
    const RANGE_CHUNK_BYTES: u64 = 1_572_864; // 1.5 MiB dynamic work-queue chunks
    const MAX_RANGE_WORKERS: u64 = 6;
    const MAX_CHUNK_ATTEMPTS: u32 = 3;
    const FLUSH_CHUNK_BYTES: usize = 256 * 1024;

    let tmp_init = tmp_path.to_path_buf();
    let shared_file =
        tokio::task::spawn_blocking(move || -> Result<std::sync::Arc<std::fs::File>, String> {
            let f = std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&tmp_init)
                .map_err(|e| format!("创建临时更新包失败: {e}"))?;
            f.set_len(total_bytes)
                .map_err(|e| format!("预分配更新包空间失败: {e}"))?;
            Ok(std::sync::Arc::new(f))
        })
        .await
        .map_err(|e| format!("预分配任务异常: {e}"))??;

    on_progress(0, total_bytes, 0);
    let chunk_count = total_bytes.div_ceil(RANGE_CHUNK_BYTES).max(1);
    let worker_count = chunk_count.min(MAX_RANGE_WORKERS);
    let next_chunk_idx = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let downloaded = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let max_reported_bytes = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let last_emit_ms = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let direct_client = build_ota_http_client(true).ok();
    let started = std::time::Instant::now();

    let mut workers = tokio::task::JoinSet::new();
    for _ in 0..worker_count {
        let cli = client.clone();
        let direct_cli_opt = direct_client.clone();
        let target_url = url.to_owned();
        let file_ref = std::sync::Arc::clone(&shared_file);
        let next_idx_ref = std::sync::Arc::clone(&next_chunk_idx);
        let dl_ref = std::sync::Arc::clone(&downloaded);
        let max_rep_ref = std::sync::Arc::clone(&max_reported_bytes);
        let emit_ref = std::sync::Arc::clone(&last_emit_ms);
        let prog_cb = std::sync::Arc::clone(&on_progress);

        workers.spawn(async move {
            loop {
                let idx = next_idx_ref.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if idx >= chunk_count {
                    break;
                }
                let start = idx.saturating_mul(RANGE_CHUNK_BYTES);
                if start >= total_bytes {
                    break;
                }
                let end = ((idx + 1).saturating_mul(RANGE_CHUNK_BYTES)).min(total_bytes) - 1;
                let expected_part_len = end - start + 1;

                let mut last_err = String::new();
                let mut chunk_ok = false;
                for attempt in 0..MAX_CHUNK_ATTEMPTS {
                    if attempt > 0 {
                        tokio::time::sleep(std::time::Duration::from_millis(
                            250 * u64::from(attempt),
                        ))
                        .await;
                    }
                    let active_cli = if attempt >= 1 {
                        direct_cli_opt.as_ref().unwrap_or(&cli)
                    } else {
                        &cli
                    };
                    let mut attempt_added = 0u64;
                    let attempt_res: Result<(), String> = async {
                        let mut resp = tokio::time::timeout(
                            std::time::Duration::from_secs(20),
                            active_cli
                                .get(&target_url)
                                .header(reqwest::header::RANGE, format!("bytes={start}-{end}"))
                                .send(),
                        )
                        .await
                        .map_err(|_| format!("并发分片 #{idx} 请求超时"))?
                        .map_err(|e| format!("并发分片 #{idx} 请求失败: {e}"))?;
                        if resp.status() != reqwest::StatusCode::PARTIAL_CONTENT {
                            return Err(format!(
                                "并发分片 #{idx} 未返回 206 Partial Content (实际 {})",
                                resp.status()
                            ));
                        }
                        let mut buf: Vec<u8> = Vec::with_capacity(FLUSH_CHUNK_BYTES + 65_536);
                        let mut write_offset = start;
                        let mut part_received = 0u64;

                        while let Some(chunk) = resp
                            .chunk()
                            .await
                            .map_err(|e| format!("读取并发分片 #{idx} 数据失败: {e}"))?
                        {
                            if chunk.is_empty() {
                                continue;
                            }
                            let c_len = chunk.len() as u64;
                            part_received = part_received.saturating_add(c_len);
                            if part_received > expected_part_len {
                                return Err(format!("并发分片 #{idx} 超出预期字节边界"));
                            }
                            buf.extend_from_slice(&chunk);
                            attempt_added = attempt_added.saturating_add(c_len);
                            let cur_dl = dl_ref
                                .fetch_add(c_len, std::sync::atomic::Ordering::Relaxed)
                                .saturating_add(c_len)
                                .min(total_bytes);
                            let reported = max_rep_ref
                                .fetch_max(cur_dl, std::sync::atomic::Ordering::Relaxed)
                                .max(cur_dl);

                            let elapsed_ms = started.elapsed().as_millis() as u64;
                            let prev_ms = emit_ref.load(std::sync::atomic::Ordering::Relaxed);
                            if elapsed_ms.saturating_sub(prev_ms) >= 80
                                && emit_ref
                                    .compare_exchange(
                                        prev_ms,
                                        elapsed_ms,
                                        std::sync::atomic::Ordering::SeqCst,
                                        std::sync::atomic::Ordering::Relaxed,
                                    )
                                    .is_ok()
                            {
                                let speed_bps = reported
                                    .saturating_mul(1000)
                                    .checked_div(elapsed_ms)
                                    .unwrap_or(0);
                                prog_cb(reported, total_bytes, speed_bps);
                            }

                            if buf.len() >= FLUSH_CHUNK_BYTES {
                                let to_write = std::mem::replace(
                                    &mut buf,
                                    Vec::with_capacity(FLUSH_CHUNK_BYTES + 65_536),
                                );
                                let off = write_offset;
                                write_offset += to_write.len() as u64;
                                let f_clone = std::sync::Arc::clone(&file_ref);
                                tokio::task::spawn_blocking(move || {
                                    write_slice_at_offset(&f_clone, off, &to_write)
                                })
                                .await
                                .map_err(|e| format!("分片落盘线程异常: {e}"))??;
                            }
                        }

                        if !buf.is_empty() {
                            let off = write_offset;
                            let f_clone = std::sync::Arc::clone(&file_ref);
                            tokio::task::spawn_blocking(move || {
                                write_slice_at_offset(&f_clone, off, &buf)
                            })
                            .await
                            .map_err(|e| format!("分片尾块落盘线程异常: {e}"))??;
                        }
                        if part_received != expected_part_len {
                            return Err(format!(
                                "并发分片 #{idx} 字节不完整 ({part_received}/{expected_part_len})"
                            ));
                        }
                        Ok(())
                    }
                    .await;

                    match attempt_res {
                        Ok(()) => {
                            chunk_ok = true;
                            break;
                        }
                        Err(err) => {
                            if attempt_added > 0 {
                                dl_ref.fetch_sub(
                                    attempt_added,
                                    std::sync::atomic::Ordering::Relaxed,
                                );
                            }
                            last_err = err;
                        }
                    }
                }

                if !chunk_ok {
                    return Err(last_err);
                }
            }
            Ok::<(), String>(())
        });
    }

    while let Some(res) = workers.join_next().await {
        match res {
            Ok(Ok(())) => {}
            Ok(Err(err)) => {
                workers.abort_all();
                while workers.join_next().await.is_some() {}
                for _ in 0..100 {
                    if std::sync::Arc::strong_count(&shared_file) <= 1 {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                }
                drop(shared_file);
                return Err(err);
            }
            Err(join_err) => {
                workers.abort_all();
                while workers.join_next().await.is_some() {}
                for _ in 0..100 {
                    if std::sync::Arc::strong_count(&shared_file) <= 1 {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                }
                drop(shared_file);
                return Err(format!("并发下载工作协程异常: {join_err}"));
            }
        }
    }

    tokio::task::spawn_blocking(move || {
        let _ = shared_file.sync_data();
    })
    .await
    .map_err(|e| format!("同步更新包磁盘缓存失败: {e}"))?;

    let elapsed_ms = started.elapsed().as_millis().max(1) as u64;
    let final_speed = total_bytes.saturating_mul(1000) / elapsed_ms;
    on_progress(total_bytes, total_bytes, final_speed);
    Ok(())
}

#[cfg(any(
    test,
    not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    ))
))]
async fn stream_ota_single_response_to_file(
    mut resp: reqwest::Response,
    tmp_path: &Path,
    expected_sha256: &str,
    on_progress: std::sync::Arc<dyn Fn(u64, u64, u64) + Send + Sync>,
) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    use std::io::Write as _;

    const FLUSH_CHUNK_BYTES: usize = 256 * 1024;
    let total_bytes = resp.content_length().unwrap_or(0);
    let tmp_init = tmp_path.to_path_buf();
    let writer = tokio::task::spawn_blocking(
        move || -> Result<std::sync::Arc<std::sync::Mutex<std::fs::File>>, String> {
            let f = std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&tmp_init)
                .map_err(|e| format!("创建临时更新包失败: {e}"))?;
            Ok(std::sync::Arc::new(std::sync::Mutex::new(f)))
        },
    )
    .await
    .map_err(|e| format!("创建文件线程异常: {e}"))??;

    on_progress(0, total_bytes, 0);
    let mut sha_ctx = Sha256::new();
    let mut buf: Vec<u8> = Vec::with_capacity(FLUSH_CHUNK_BYTES + 65_536);
    let mut downloaded = 0u64;
    let started = std::time::Instant::now();
    let mut last_emit_ms = 0u64;

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("流式读取更新包中断: {e}"))?
    {
        if chunk.is_empty() {
            continue;
        }
        sha_ctx.update(&chunk);
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        buf.extend_from_slice(&chunk);

        let elapsed_ms = started.elapsed().as_millis() as u64;
        if elapsed_ms.saturating_sub(last_emit_ms) >= 80 {
            last_emit_ms = elapsed_ms;
            let speed_bps = downloaded
                .saturating_mul(1000)
                .checked_div(elapsed_ms)
                .unwrap_or(0);
            on_progress(downloaded, total_bytes.max(downloaded), speed_bps);
        }

        if buf.len() >= FLUSH_CHUNK_BYTES {
            let to_write =
                std::mem::replace(&mut buf, Vec::with_capacity(FLUSH_CHUNK_BYTES + 65_536));
            let w_ref = std::sync::Arc::clone(&writer);
            tokio::task::spawn_blocking(move || -> Result<(), String> {
                let mut g = w_ref
                    .lock()
                    .map_err(|_| "文件写入互斥锁异常".to_owned())?;
                g.write_all(&to_write)
                    .map_err(|e| format!("写入更新包失败: {e}"))
            })
            .await
            .map_err(|e| format!("写入线程异常: {e}"))??;
        }
    }

    if !buf.is_empty() {
        let w_ref = std::sync::Arc::clone(&writer);
        tokio::task::spawn_blocking(move || -> Result<(), String> {
            let mut g = w_ref
                .lock()
                .map_err(|_| "文件写入互斥锁异常".to_owned())?;
            g.write_all(&buf)
                .and_then(|_| g.flush())
                .map_err(|e| format!("刷新更新包缓存失败: {e}"))
        })
        .await
        .map_err(|e| format!("尾块落盘线程异常: {e}"))??;
    }

    if downloaded < 128 {
        return Err("下载的更新包体积异常过小".into());
    }
    let actual_hex = hex_lower_32(&sha_ctx.finalize());
    if expected_sha256.len() == 64 && actual_hex != expected_sha256 {
        return Err(format!(
            "更新包 SHA-256 完整性校验未通过 (期望 {expected_sha256}, 实际 {actual_hex})"
        ));
    }
    let elapsed_ms = started.elapsed().as_millis().max(1) as u64;
    let final_speed = downloaded.saturating_mul(1000) / elapsed_ms;
    on_progress(downloaded, downloaded, final_speed);
    Ok(())
}

/// Downloads and SHA-256-verifies an OTA or installer artifact with dynamic-chunk HTTP `Range`
/// acceleration (`6` workers pulling `1.5 MiB` chunks with up to `3` per-chunk retries & `no_proxy`
/// failover for `>= 2 MiB` when the server confirms both `206 Partial Content` and
/// `Accept-Ranges: bytes`), gracefully falling back to single-stream download whenever a CDN or
/// proxy returns `200 OK`, omits `Accept-Ranges: bytes`, rejects `Range`, or fails all retries.
#[cfg(any(
    test,
    not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    ))
))]
pub async fn download_verified_ota_artifact_with_progress<F>(
    download_url: &str,
    expected_sha256: &str,
    dest_path: &Path,
    on_progress: F,
) -> Result<std::path::PathBuf, String>
where
    F: Fn(u64, u64, u64) + Send + Sync + 'static,
{
    let progress_cb: std::sync::Arc<dyn Fn(u64, u64, u64) + Send + Sync> =
        std::sync::Arc::new(on_progress);
    Box::pin(download_verified_ota_artifact_unboxed(
        download_url,
        expected_sha256,
        dest_path,
        progress_cb,
    ))
    .await
}

#[cfg(any(
    test,
    not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    ))
))]
async fn download_verified_ota_artifact_unboxed(
    download_url: &str,
    expected_sha256: &str,
    dest_path: &Path,
    on_progress: std::sync::Arc<dyn Fn(u64, u64, u64) + Send + Sync>,
) -> Result<std::path::PathBuf, String> {
    const PARALLEL_RANGE_MIN_BYTES: u64 = 2 * 1024 * 1024;

    let clean_url = download_url.trim();
    if !clean_url.starts_with("https://")
        && !clean_url.starts_with("http://127.0.0.1")
        && !clean_url.starts_with("http://localhost")
    {
        return Err("更新安装包必须使用受信任的 HTTPS 地址".into());
    }
    if let Some(parent) = dest_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("无法创建更新缓存目录: {e}"))?;
    }
    let expected = expected_sha256.trim().to_ascii_lowercase();
    if dest_path.is_file() && expected.len() == 64 {
        let existing_path = dest_path.to_path_buf();
        if let Ok(Ok((hex, size))) =
            tokio::task::spawn_blocking(move || compute_file_sha256_streaming(&existing_path)).await
            && hex == expected
            && size >= 128
        {
            on_progress(size, size, 0);
            return Ok(dest_path.to_path_buf());
        }
    }

    let tmp_path = dest_path.with_extension(format!("part.{}", uuid::Uuid::new_v4().simple()));
    on_progress(0, 0, 0);
    let primary_client = build_ota_http_client(false)?;

    // Probe 1-byte Range (`bytes=0-0`); if system proxy hangs, fails, or returns 5xx (`500/502/503`),
    // transparently retry `no_proxy()` (`direct`).
    let (dl_client, probe_resp_opt) = match tokio::time::timeout(
        std::time::Duration::from_millis(4_500),
        primary_client
            .get(clean_url)
            .header(reqwest::header::RANGE, "bytes=0-0")
            .send(),
    )
    .await
    {
        Ok(Ok(r)) if !r.status().is_server_error() => (primary_client, Some(r)),
        _ => {
            let direct = build_ota_http_client(true)?;
            match tokio::time::timeout(
                std::time::Duration::from_millis(6_000),
                direct
                    .get(clean_url)
                    .header(reqwest::header::RANGE, "bytes=0-0")
                    .send(),
            )
            .await
            {
                Ok(Ok(r)) => (direct, Some(r)),
                _ => (direct, None),
            }
        }
    };

    let mut resolved_url = clean_url.to_owned();
    let mut reusable_full_200: Option<reqwest::Response> = None;
    let mut parallel_total_opt: Option<u64> = None;

    if let Some(probe_resp) = probe_resp_opt {
        resolved_url = probe_resp.url().as_str().to_owned();
        let status = probe_resp.status();
        if status == reqwest::StatusCode::PARTIAL_CONTENT {
            let accept_ranges_ok = response_supports_byte_ranges(probe_resp.headers());
            let total_opt = probe_resp
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(parse_content_range_total_len);
            if accept_ranges_ok {
                parallel_total_opt = total_opt.filter(|&t| t >= PARALLEL_RANGE_MIN_BYTES);
            }
            // Drop the 1-byte `206` probe body before either parallel Range or full single-stream GET
            drop(probe_resp);
        } else if status == reqwest::StatusCode::OK {
            // CDN/proxy ignored `Range: bytes=0-0` and returned `200 OK` with full body: stream it directly!
            reusable_full_200 = Some(probe_resp);
        } else if status == reqwest::StatusCode::NOT_FOUND
            || status == reqwest::StatusCode::FORBIDDEN
            || status == reqwest::StatusCode::UNAUTHORIZED
        {
            return Err(format!("下载更新包返回 HTTP {status}"));
        }
        // Any other status (e.g. 400 / 416 / 501 from a proxy rejecting `Range`) falls back to clean single-stream GET!
    }

    if let Some(total_bytes) = parallel_total_opt {
        match download_ota_parallel_ranges(
            &dl_client,
            &resolved_url,
            total_bytes,
            &tmp_path,
            std::sync::Arc::clone(&on_progress),
        )
        .await
        {
            Ok(()) => {
                let verify_path = tmp_path.clone();
                let (actual_hex, written_len) =
                    tokio::task::spawn_blocking(move || compute_file_sha256_streaming(&verify_path))
                        .await
                        .map_err(|e| format!("校验线程异常: {e}"))??;
                if written_len >= 128 && (expected.len() != 64 || actual_hex == expected) {
                    if dest_path.exists() {
                        let _ = std::fs::remove_file(dest_path);
                    }
                    std::fs::rename(&tmp_path, dest_path).map_err(|e| {
                        let _ = std::fs::remove_file(&tmp_path);
                        format!("保存更新包失败: {e}")
                    })?;
                    return Ok(dest_path.to_path_buf());
                }
                let _ = std::fs::remove_file(&tmp_path);
            }
            Err(_) => {
                // Gracefully fall back to single-stream download if a CDN edge returned 200 OK or dropped a sub-range!
                let _ = std::fs::remove_file(&tmp_path);
            }
        }
    }

    let single_resp = match reusable_full_200 {
        Some(r) => r,
        None => match tokio::time::timeout(
            std::time::Duration::from_secs(20),
            dl_client.get(&resolved_url).send(),
        )
        .await
        {
            Ok(Ok(r)) if r.status().is_success() => r,
            _ => {
                let direct = build_ota_http_client(true)?;
                let r2 = tokio::time::timeout(
                    std::time::Duration::from_secs(25),
                    direct.get(clean_url).send(),
                )
                .await
                .map_err(|_| "下载更新包请求超时".to_owned())?
                .map_err(|e| format!("下载更新包失败: {e}"))?;
                if !r2.status().is_success() {
                    return Err(format!("下载更新包返回 HTTP {}", r2.status()));
                }
                r2
            }
        },
    };

    if let Err(err) = stream_ota_single_response_to_file(
        single_resp,
        &tmp_path,
        &expected,
        std::sync::Arc::clone(&on_progress),
    )
    .await
    {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err);
    }
    if dest_path.exists() {
        let _ = std::fs::remove_file(dest_path);
    }
    std::fs::rename(&tmp_path, dest_path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp_path);
        format!("保存更新包失败: {e}")
    })?;
    Ok(dest_path.to_path_buf())
}

#[cfg(not(any(
    target_os = "ios",
    all(target_os = "android", not(feature = "role-agent"))
)))]
pub async fn resolve_trusted_authority_pubkey(
    cloud_base_url: &str,
    manifest_pubkey_hex: &str,
) -> Result<String, String> {
    let clean_url = cloud_base_url.trim().to_ascii_lowercase();
    let is_loopback =
        clean_url.starts_with("http://127.0.0.1") || clean_url.starts_with("http://localhost");
    if is_loopback && cfg!(test) {
        if let Ok(fetched) = kuku_remote::CloudClient::new(cloud_base_url)
            .fetch_authority_pubkey()
            .await
        {
            let clean = fetched.trim().to_ascii_lowercase();
            if clean.len() == 64 && clean.chars().all(|c| c.is_ascii_hexdigit()) {
                return Ok(clean);
            }
        }
        let fallback = manifest_pubkey_hex.trim().to_ascii_lowercase();
        if fallback.len() == 64 && fallback.chars().all(|c| c.is_ascii_hexdigit()) {
            return Ok(fallback);
        }
        return Err("本地测试环境未返回有效的 Ed25519 签名公钥".into());
    }
    let _ = manifest_pubkey_hex;
    Ok(kuku_proto::OFFICIAL_OTA_AUTHORITY_PUBKEY_HEX.to_owned())
}

/// Downloads, verifies (Ed25519 + SHA-256 + `KUKU_REMOTE_IPC_ABI` + `kuku-ui-entry.json`),
/// atomically installs, and activates a `UI OTA` bundle.
#[cfg(not(any(
    target_os = "ios",
    all(target_os = "android", not(feature = "role-agent"))
)))]
pub async fn download_and_stage_ui_bundle(
    ui: Option<&std::sync::Arc<dyn crate::ui_port::UiPort>>,
    data_dir: &Path,
    cloud_base_url: &str,
    artifact: &kuku_proto::SignedClientOtaArtifact,
    manifest_pubkey_hex: &str,
) -> Result<String, String> {
    Box::pin(download_and_stage_ui_bundle_unboxed(
        ui,
        data_dir,
        cloud_base_url,
        artifact,
        manifest_pubkey_hex,
    ))
    .await
}

#[cfg(not(any(
    target_os = "ios",
    all(target_os = "android", not(feature = "role-agent"))
)))]
async fn download_and_stage_ui_bundle_unboxed(
    ui: Option<&std::sync::Arc<dyn crate::ui_port::UiPort>>,
    data_dir: &Path,
    cloud_base_url: &str,
    artifact: &kuku_proto::SignedClientOtaArtifact,
    manifest_pubkey_hex: &str,
) -> Result<String, String> {
    let ui_ref = ui.map(|u| u.as_ref());
    let clean_ver = artifact
        .version
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_owned();
    let allow_loop = cloud_base_url.contains("127.0.0.1") || cloud_base_url.contains("localhost");
    let pubkey_hex = resolve_trusted_authority_pubkey(cloud_base_url, manifest_pubkey_hex).await?;
    artifact
        .verify_with_authority_pubkey(&pubkey_hex, now_epoch_ms(), allow_loop)
        .inspect_err(|e| {
            emit_app_update_progress(ui_ref, "error", &clean_ver, 0, 0, 0, e);
        })?;

    let native_ver = kuku_proto::native_build_version();
    if !artifact.is_ui_compatible_with_client(&native_ver, kuku_proto::KUKU_REMOTE_IPC_ABI) {
        let msg = "当前前端热更新包与本地宿主版本或 IPC 接口不兼容，请执行完整版本更新";
        emit_app_update_progress(ui_ref, "error", &clean_ver, 0, 0, 0, msg);
        return Err(msg.into());
    }

    let current_disp_ver = kuku_proto::app_display_version();
    if !kuku_proto::is_newer_semver(&clean_ver, &current_disp_ver) {
        let msg = format!(
            "OTA_DOWNGRADE_BLOCKED: 拒绝安装旧版或同版本前端热更包（当前 {current_disp_ver}，目标 {clean_ver}）"
        );
        emit_app_update_progress(ui_ref, "error", &clean_ver, 0, 0, 0, &msg);
        return Err(msg);
    }
    let archive_dest = data_dir
        .join("updates")
        .join(format!("ui-bundle-{clean_ver}.tar.gz"));
    let ui_for_prog = ui.cloned();
    let ver_for_prog = clean_ver.clone();
    let saved_archive = download_verified_ota_artifact_with_progress(
        &artifact.download_url,
        &artifact.sha256_hex,
        &archive_dest,
        move |dl, tot, bps| {
            emit_app_update_progress(
                ui_for_prog.as_deref(),
                "downloading",
                &ver_for_prog,
                dl,
                tot,
                bps,
                "正在高速下载热更新资源包...",
            );
        },
    )
    .await
    .inspect_err(|e| {
        emit_app_update_progress(ui_ref, "error", &clean_ver, 0, 0, 0, e);
    })?;

    let archive_len = fs::metadata(&saved_archive).map(|m| m.len()).unwrap_or(0);
    emit_app_update_progress(
        ui_ref,
        "verifying",
        &clean_ver,
        archive_len,
        archive_len,
        0,
        "已完成 SHA-256 与 Ed25519 签名校验",
    );
    emit_app_update_progress(
        ui_ref,
        "applying",
        &clean_ver,
        archive_len,
        archive_len,
        0,
        "正在流式解压并切换新版界面...",
    );

    let root = data_dir.join("hot_ui");
    let ver_bg = clean_ver.clone();
    let baseline_bg = artifact.baseline_semver.clone();
    let abi_bg = artifact.required_ipc_abi;
    let allow_rb_bg = artifact.allow_rollback;
    let saved_bg = saved_archive.clone();
    let data_dir_bg = data_dir.to_path_buf();
    let apply_res = tokio::task::spawn_blocking(move || -> Result<(), String> {
        let staging_dir = root.join(format!(".staging-v{ver_bg}-{}", uuid::Uuid::new_v4()));
        if staging_dir.exists() {
            let _ = fs::remove_dir_all(&staging_dir);
        }
        if let Err(e) = extract_safe_ui_tar_gz_file(&saved_bg, &staging_dir) {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err(format!("解压前端热更包失败: {e}"));
        }

        // Validate `kuku-ui-entry.json` and referenced assets before committing
        let entry_raw = fs::read_to_string(staging_dir.join("kuku-ui-entry.json")).map_err(|_| {
            let _ = fs::remove_dir_all(&staging_dir);
            "前端热更包缺少 kuku-ui-entry.json 入口清单".to_owned()
        })?;
        let entry: UiEntryManifestFile = serde_json::from_str(&entry_raw).map_err(|e| {
            let _ = fs::remove_dir_all(&staging_dir);
            format!("解析 kuku-ui-entry.json 失败: {e}")
        })?;
        let clean_js = entry.entry_js.trim().trim_start_matches('/');
        if clean_js.is_empty() || !staging_dir.join(clean_js).is_file() {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err("前端热更包入口脚本缺失".into());
        }

        let meta = InstalledUiMetaFile {
            version: ver_bg.clone(),
            baseline_semver: baseline_bg,
            required_ipc_abi: abi_bg,
            installed_at_ms: now_epoch_ms(),
        };
        let meta_bytes = serde_json::to_vec_pretty(&meta).map_err(|e| e.to_string())?;
        if let Err(e) = fs::write(staging_dir.join("ota-meta.json"), meta_bytes) {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err(format!("写入热更元数据失败: {e}"));
        }

        let final_dir = root.join(format!("v{ver_bg}"));
        let (prev_source_ver, prev_source_kind) = {
            let _guard = HOT_UI_LOCK.lock().ok();
            if final_dir.exists() {
                let _ = fs::remove_dir_all(&final_dir);
            }
            fs::rename(&staging_dir, &final_dir)
                .map_err(|e| format!("原子切换热更目录失败: {e}"))?;

            let mut st = fs::read_to_string(root.join("state.json"))
                .ok()
                .and_then(|s| serde_json::from_str::<HotUiPersistedState>(&s).ok())
                .unwrap_or_default();
            st.blacklisted_versions.retain(|b| b != &ver_bg);
            let mut from_ver = kuku_proto::native_build_version();
            let mut from_kind = "factory_builtin".to_owned();
            if st.healthy_confirmed
                && let Some(prev_act) = st.active_version.take()
                && prev_act != ver_bg
            {
                from_ver = prev_act.clone();
                from_kind = "hot_ui".to_owned();
                st.previous_good_version = Some(prev_act);
            } else if let Some(ref good_prev) = st.previous_good_version
                && good_prev != &ver_bg
            {
                from_ver = good_prev.clone();
                from_kind = "hot_ui".to_owned();
            }
            st.active_version = Some(ver_bg.clone());
            st.pending_boot_attempts = 0;
            st.healthy_confirmed = false;
            save_hot_ui_state(&root, &st)?;
            (from_ver, from_kind)
        };

        let _ = crate::ota_rollback::record_ui_hot_update_tx(
            &data_dir_bg,
            &prev_source_ver,
            &prev_source_kind,
            &ver_bg,
            allow_rb_bg,
        );
        let _ = fs::remove_file(&saved_bg);
        Ok(())
    })
    .await
    .map_err(|e| format!("热更落盘线程异常: {e}"))?;

    if let Err(err) = apply_res {
        let _ = fs::remove_file(&saved_archive);
        emit_app_update_progress(ui_ref, "error", &clean_ver, 0, 0, 0, &err);
        return Err(err);
    }

    // Only reflect the staged hot UI version in `app_display_version()` for interactive updates
    // ready for immediate reload, NOT during silent background prefetch (`ui == None`).
    if ui.is_some() {
        kuku_proto::set_active_ota_ui_version(Some(clean_ver.clone()));
    }
    emit_app_update_progress(
        ui_ref,
        "done",
        &clean_ver,
        archive_len,
        archive_len,
        0,
        "热更新完成",
    );
    Ok(clean_ver)
}

/// Downloads, verifies Ed25519 + SHA-256, and silently replaces the Desktop core binary / `.app`
/// bundle in-place (~2s) without launching an external NSIS/MSI/DMG installer wizard.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub async fn download_and_apply_desktop_core_patch(
    ui: &std::sync::Arc<dyn crate::ui_port::UiPort>,
    data_dir: &Path,
    cloud_base_url: &str,
    artifact: &kuku_proto::SignedClientOtaArtifact,
    manifest_pubkey_hex: &str,
) -> Result<String, String> {
    Box::pin(download_and_apply_desktop_core_patch_unboxed(
        ui,
        data_dir,
        cloud_base_url,
        artifact,
        manifest_pubkey_hex,
    ))
    .await
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn download_and_apply_desktop_core_patch_unboxed(
    ui: &std::sync::Arc<dyn crate::ui_port::UiPort>,
    data_dir: &Path,
    cloud_base_url: &str,
    artifact: &kuku_proto::SignedClientOtaArtifact,
    manifest_pubkey_hex: &str,
) -> Result<String, String> {
    let clean_ver = artifact
        .version
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_owned();
    let allow_loop = cloud_base_url.contains("127.0.0.1") || cloud_base_url.contains("localhost");
    let pubkey_hex = resolve_trusted_authority_pubkey(cloud_base_url, manifest_pubkey_hex).await?;
    artifact
        .verify_with_authority_pubkey(&pubkey_hex, now_epoch_ms(), allow_loop)
        .inspect_err(|e| {
            emit_app_update_progress(Some(ui.as_ref()), "error", &clean_ver, 0, 0, 0, e);
        })?;

    let native_ver = kuku_proto::native_build_version();
    if !kuku_proto::is_newer_semver(&clean_ver, &native_ver) {
        let msg = format!(
            "OTA_DOWNGRADE_BLOCKED: 拒绝安装旧版或同版本核心补丁（当前 {native_ver}，目标 {clean_ver}）"
        );
        emit_app_update_progress(Some(ui.as_ref()), "error", &clean_ver, 0, 0, 0, &msg);
        return Err(msg);
    }
    let patch_dest = data_dir
        .join("updates")
        .join(format!("core-patch-{}-{clean_ver}.pkg", artifact.platform));
    let ui_for_prog = std::sync::Arc::clone(ui);
    let ver_for_prog = clean_ver.clone();
    let saved_patch = download_verified_ota_artifact_with_progress(
        &artifact.download_url,
        &artifact.sha256_hex,
        &patch_dest,
        move |dl, tot, bps| {
            emit_app_update_progress(
                Some(ui_for_prog.as_ref()),
                "downloading",
                &ver_for_prog,
                dl,
                tot,
                bps,
                "正在高速下载核心更新包...",
            );
        },
    )
    .await
    .inspect_err(|e| {
        emit_app_update_progress(Some(ui.as_ref()), "error", &clean_ver, 0, 0, 0, e);
    })?;

    let patch_len = fs::metadata(&saved_patch).map(|m| m.len()).unwrap_or(0);
    emit_app_update_progress(
        Some(ui.as_ref()),
        "verifying",
        &clean_ver,
        patch_len,
        patch_len,
        0,
        "已完成 SHA-256 与 Ed25519 签名校验",
    );
    emit_app_update_progress(
        Some(ui.as_ref()),
        "applying",
        &clean_ver,
        patch_len,
        patch_len,
        0,
        "正在解压并应用新版核心程序...",
    );

    let ui_bg = std::sync::Arc::clone(ui);
    let dir_bg = data_dir.to_path_buf();
    let patch_bg = saved_patch.clone();
    let ver_bg = clean_ver.clone();
    let allow_rb = artifact.allow_rollback;

    let apply_res = tokio::task::spawn_blocking(move || -> Result<(), String> {
        #[cfg(target_os = "windows")]
        {
            apply_windows_core_patch_in_place(
                ui_bg.as_ref(),
                &dir_bg,
                &patch_bg,
                &ver_bg,
                allow_rb,
            )
        }
        #[cfg(target_os = "macos")]
        {
            apply_macos_core_patch_in_place(
                ui_bg.as_ref(),
                &dir_bg,
                &patch_bg,
                &ver_bg,
                allow_rb,
            )
        }
        #[cfg(target_os = "linux")]
        {
            apply_linux_core_patch_in_place(
                ui_bg.as_ref(),
                &dir_bg,
                &patch_bg,
                &ver_bg,
                allow_rb,
            )
        }
    })
    .await
    .map_err(|e| format!("应用核心更新线程异常: {e}"))?;

    if let Err(err) = apply_res {
        emit_app_update_progress(Some(ui.as_ref()), "error", &clean_ver, 0, 0, 0, &err);
        return Err(err);
    }

    Ok(format!("core_restarting:{clean_ver}"))
}

#[cfg(target_os = "windows")]
pub fn launch_windows_installer_elevated_or_direct(
    installer_path: &Path,
    params: &str,
) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    if crate::desktop_host::is_process_elevated() {
        let mut cmd = std::process::Command::new(installer_path);
        cmd.creation_flags(CREATE_NO_WINDOW);
        for tok in params.split_whitespace() {
            cmd.arg(tok);
        }
        return cmd.spawn().is_ok();
    }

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
    let file: Vec<u16> = installer_path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let args: Vec<u16> = params.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            if params.is_empty() {
                std::ptr::null()
            } else {
                args.as_ptr()
            },
            std::ptr::null(),
            0,
        ) > 32
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn run_elevated_windows_helper_and_wait(
    exe_path: &Path,
    params: &str,
) -> Result<(), String> {
    run_elevated_windows_helper_and_wait_with_timeout(exe_path, params, 25_000)
}

#[cfg(target_os = "windows")]
pub fn run_elevated_windows_helper_and_wait_with_timeout(
    exe_path: &Path,
    params: &str,
    timeout_ms: u32,
) -> Result<(), String> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};

    #[repr(C)]
    #[allow(non_snake_case)]
    struct ShellExecuteInfoW {
        cbSize: u32,
        fMask: u32,
        hwnd: *mut std::ffi::c_void,
        lpVerb: *const u16,
        lpFile: *const u16,
        lpParameters: *const u16,
        lpDirectory: *const u16,
        nShow: i32,
        hInstApp: *mut std::ffi::c_void,
        lpIDList: *mut std::ffi::c_void,
        lpClass: *const u16,
        hkeyClass: *mut std::ffi::c_void,
        dwHotKey: u32,
        hIcon: *mut std::ffi::c_void,
        hProcess: *mut std::ffi::c_void,
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteExW(p_exec_info: *mut ShellExecuteInfoW) -> i32;
    }

    const SEE_MASK_NOCLOSEPROCESS: u32 = 0x0000_0040;
    const SEE_MASK_NOASYNC: u32 = 0x0000_0100;

    let verb: Vec<u16> = "runas\0".encode_utf16().collect();
    let file: Vec<u16> = exe_path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let args: Vec<u16> = params.encode_utf16().chain(std::iter::once(0)).collect();

    let mut sei = ShellExecuteInfoW {
        cbSize: std::mem::size_of::<ShellExecuteInfoW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        hwnd: std::ptr::null_mut(),
        lpVerb: verb.as_ptr(),
        lpFile: file.as_ptr(),
        lpParameters: args.as_ptr(),
        lpDirectory: std::ptr::null(),
        nShow: 0,
        hInstApp: std::ptr::null_mut(),
        lpIDList: std::ptr::null_mut(),
        lpClass: std::ptr::null(),
        hkeyClass: std::ptr::null_mut(),
        dwHotKey: 0,
        hIcon: std::ptr::null_mut(),
        hProcess: std::ptr::null_mut(),
    };

    let launched = unsafe { ShellExecuteExW(&mut sei) };
    if launched == 0 || sei.hProcess.is_null() {
        return Err("需要管理员权限以完成程序替换（UAC 授权被取消或失败）".into());
    }
    let proc_handle = HANDLE(sei.hProcess);
    let wait_rc = unsafe { WaitForSingleObject(proc_handle, timeout_ms) };
    let mut exit_code: u32 = 1;
    unsafe {
        if wait_rc == WAIT_OBJECT_0 {
            let _ = GetExitCodeProcess(proc_handle, &mut exit_code);
        }
        let _ = CloseHandle(proc_handle);
    }
    if wait_rc != WAIT_OBJECT_0 || exit_code != 0 {
        return Err(format!("提权应用核心补丁失败 (exit={exit_code})"));
    }
    Ok(())
}

#[cfg(target_os = "windows")]
pub(crate) fn swap_windows_core_exe_with_service_refresh(
    staged_source_exe: &Path,
    target_exe: &Path,
    new_version: &str,
    old_version_for_system_backup: Option<&str>,
) -> Result<(), std::io::Error> {
    let clean_target_str =
        crate::autostart::normalize_windows_exe_path(&target_exe.to_string_lossy());
    let clean_target_exe = PathBuf::from(&clean_target_str);
    let clean_staged_str =
        crate::autostart::normalize_windows_exe_path(&staged_source_exe.to_string_lossy());
    let clean_staged_exe = PathBuf::from(&clean_staged_str);

    let exe_dir = clean_target_exe.parent().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "missing exe parent dir")
    })?;
    let dir_staging = exe_dir.join("kuku-remote-app.staging.exe");
    let old_exe = exe_dir.join("kuku-remote-app.old.exe");

    // Copy into target_dir so the new binary cleanly inherits Program Files NTFS ACLs!
    fs::copy(&clean_staged_exe, &dir_staging)?;

    let svc_status = crate::win_service::get_windows_prelogin_status();
    if svc_status.service_running {
        let _ = crate::win_service::stop_and_wait_windows_service_stopped(2_500);
    }

    let _ = fs::remove_file(&old_exe);
    if let Err(e) = fs::rename(&clean_target_exe, &old_exe) {
        let _ = fs::remove_file(&dir_staging);
        if svc_status.service_running {
            let _ = crate::win_service::start_and_wait_windows_service_running(0);
        }
        return Err(e);
    }
    if let Err(e) = fs::rename(&dir_staging, &clean_target_exe) {
        let _ = fs::rename(&old_exe, &clean_target_exe);
        if svc_status.service_running {
            let _ = crate::win_service::start_and_wait_windows_service_running(0);
        }
        return Err(e);
    }

    if svc_status.service_installed {
        let sys_root = PathBuf::from(crate::win_service::WINDOWS_SYSTEM_HOST_DATA_DIR);
        if let Some(old_ver) = old_version_for_system_backup {
            let clean_old = old_ver.trim().trim_start_matches(['v', 'V']);
            if !clean_old.is_empty() && old_exe.is_file() {
                let sys_rb_root = sys_root.join(crate::ota_rollback::ROLLBACK_DIR_NAME);
                let sys_core_root = sys_rb_root.join("core");
                let sys_ver_dir = sys_core_root.join(format!("v{clean_old}"));
                if sys_core_root.is_dir()
                    && let Ok(entries) = fs::read_dir(&sys_core_root)
                {
                    for entry in entries.flatten() {
                        let p = entry.path();
                        if p.is_dir() && p != sys_ver_dir {
                            let _ = fs::remove_dir_all(&p);
                        }
                    }
                }
                let sys_backup_exe = sys_ver_dir.join("kuku-remote-app.exe");
                if fs::create_dir_all(&sys_ver_dir).is_ok()
                    && fs::copy(&old_exe, &sys_backup_exe).is_ok()
                    && let Ok((sha, _)) = compute_file_sha256_streaming(&sys_backup_exe)
                {
                    let manifest = crate::ota_rollback::TrustedSystemRollbackManifest {
                        from_version: clean_old.to_owned(),
                        to_version: new_version.trim().trim_start_matches(['v', 'V']).to_owned(),
                        target_exe: clean_target_str.clone(),
                        backup_path: sys_backup_exe.to_string_lossy().into_owned(),
                        backup_sha256: sha,
                        created_at_ms: now_epoch_ms(),
                    };
                    if let Ok(bytes) = serde_json::to_vec_pretty(&manifest) {
                        let manifest_tmp = sys_rb_root.join("trusted_rollback_manifest.json.tmp");
                        let manifest_path = sys_rb_root.join("trusted_rollback_manifest.json");
                        if fs::write(&manifest_tmp, bytes).is_ok() {
                            let _ = fs::rename(&manifest_tmp, &manifest_path);
                        }
                    }
                }
            }
        }
        let stamp_path = sys_root.join("service_stamp.json");
        let stamp = serde_json::json!({
            "version": new_version,
            "exe": clean_target_str,
        });
        if let Ok(bytes) = serde_json::to_vec(&stamp) {
            let _ = fs::write(&stamp_path, bytes);
        }
        // Trigger StartServiceW without blocking the offline relaunch critical path for 3.5s.
        let _ = crate::win_service::start_and_wait_windows_service_running(0);
    }
    Ok(())
}

/// Entry point for elevated `--apply-windows-core-ota <staged_exe> <target_exe> <version> [old_version]`.
#[cfg(target_os = "windows")]
pub fn run_elevated_windows_core_ota_helper(
    staged_exe: &Path,
    target_exe: &Path,
    new_version: &str,
    old_version: Option<&str>,
) -> i32 {
    use std::io::Read as _;
    let mut magic = [0u8; 2];
    let ok_mz = fs::File::open(staged_exe)
        .and_then(|mut f| f.read_exact(&mut magic))
        .is_ok()
        && &magic == b"MZ";
    if !ok_mz {
        return 2;
    }
    match swap_windows_core_exe_with_service_refresh(
        staged_exe,
        target_exe,
        new_version,
        old_version,
    ) {
        Ok(()) => 0,
        Err(_) => 1,
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn broadcast_agent_handoff(
    state: &crate::RemoteAppState,
    new_version: &str,
    estimated_ms: u32,
) -> bool {
    #[cfg(feature = "role-agent")]
    {
        if !state.agent_backend.has_active_controller_sessions() {
            return false;
        }
        let mut preferred_endpoints = state.agent_backend.lan_addrs_if_listening();
        if preferred_endpoints.is_empty() {
            let bound_port = state.agent_backend.krp_port();
            let port = if bound_port > 0 {
                bound_port
            } else {
                kuku_proto::DEFAULT_KRP_PORT
            };
            preferred_endpoints = kuku_remote::detect_local_lan_ips(port);
        }
        let clean_ver = new_version.trim().trim_start_matches(['v', 'V']);
        matches!(
            state.agent_backend.prepare_and_broadcast_handoff(
                clean_ver,
                estimated_ms,
                preferred_endpoints,
            ),
            Ok(notified) if notified > 0
        )
    }
    #[cfg(not(feature = "role-agent"))]
    {
        let _ = (state, new_version, estimated_ms);
        false
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn stop_state_network_handles(state: &crate::RemoteAppState) {
    #[cfg(feature = "role-agent")]
    state.agent_backend.stop_lan_listener();
    if let Ok(mut ch) = state.cloud_handle.lock()
        && let Some(prev) = ch.take()
    {
        prev.shutdown();
    }
    if let Ok(mut sh) = state.standby_sh_shutdown.lock()
        && let Some(prev) = sh.take()
    {
        let _ = prev.send(true);
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn prepare_core_patch_handoff_before_spawn(
    ui: &dyn crate::ui_port::UiPort,
    new_version: &str,
    estimated_ms: u32,
) -> bool {
    let handoff_broadcast = ui.broadcast_ota_handoff(new_version, estimated_ms);
    if handoff_broadcast {
        std::thread::sleep(std::time::Duration::from_millis(120));
    }
    ui.stop_host_network_handles();
    handoff_broadcast
}

#[cfg(target_os = "windows")]
pub async fn prepare_pre_installer_handoff(
    ui: &dyn crate::ui_port::UiPort,
    new_version: &str,
    estimated_ms: u32,
) {
    let handoff_broadcast = ui.broadcast_ota_handoff(new_version, estimated_ms);
    if handoff_broadcast {
        tokio::time::sleep(std::time::Duration::from_millis(120)).await;
    }
    ui.stop_host_network_handles();
}

#[cfg(target_os = "windows")]
fn apply_windows_core_patch_in_place(
    ui: &dyn crate::ui_port::UiPort,
    data_dir: &Path,
    saved_gz_path: &Path,
    new_version: &str,
    allow_rollback: bool,
) -> Result<(), String> {
    use std::io::{ErrorKind, Read as _, Write as _};

    let cur_exe = std::env::current_exe().map_err(|e| format!("无法定位当前程序路径: {e}"))?;
    let user_staged_exe = data_dir
        .join("updates")
        .join(format!("kuku-remote-app-core-{new_version}.staging.exe"));
    if let Some(parent) = user_staged_exe.parent() {
        let _ = fs::create_dir_all(parent);
    }

    {
        let gz_file =
            fs::File::open(saved_gz_path).map_err(|e| format!("读取核心补丁失败: {e}"))?;
        let mut gz = flate2::read::GzDecoder::new(std::io::BufReader::with_capacity(
            256 * 1024,
            gz_file,
        ))
        .take(128 * 1024 * 1024);
        let out_file = fs::File::create(&user_staged_exe)
            .map_err(|e| format!("创建更新暂存文件失败: {e}"))?;
        let mut writer = std::io::BufWriter::with_capacity(256 * 1024, out_file);
        let written = std::io::copy(&mut gz, &mut writer).map_err(|e| {
            let _ = fs::remove_file(&user_staged_exe);
            format!("解压 Windows 核心补丁失败: {e}")
        })?;
        writer.flush().map_err(|e| {
            let _ = fs::remove_file(&user_staged_exe);
            format!("刷新 Windows 核心补丁文件失败: {e}")
        })?;
        if written < 512 * 1024 {
            let _ = fs::remove_file(&user_staged_exe);
            return Err("Windows 核心补丁体积异常过小".into());
        }
    }
    let mut magic = [0u8; 2];
    {
        let mut verify_f = fs::File::open(&user_staged_exe)
            .map_err(|e| format!("校验 Windows 暂存文件失败: {e}"))?;
        if verify_f.read_exact(&mut magic).is_err() || &magic != b"MZ" {
            let _ = fs::remove_file(&user_staged_exe);
            return Err("Windows 核心补丁可执行文件头校验失败".into());
        }
    }

    let old_ver = kuku_proto::native_build_version();
    let backup_exec = crate::ota_rollback::archive_core_backup_and_record_tx(
        data_dir,
        &old_ver,
        new_version,
        &cur_exe,
        allow_rollback,
    )
    .inspect_err(|_| {
        let _ = fs::remove_file(&user_staged_exe);
    })?;

    match swap_windows_core_exe_with_service_refresh(
        &user_staged_exe,
        &cur_exe,
        new_version,
        Some(&old_ver),
    ) {
        Ok(()) => {}
        Err(err) if err.kind() == ErrorKind::PermissionDenied => {
            let params = format!(
                "--apply-windows-core-ota \"{}\" \"{}\" \"{}\" \"{}\"",
                user_staged_exe.display(),
                cur_exe.display(),
                new_version,
                old_ver
            );
            if let Err(uac_err) = run_elevated_windows_helper_and_wait(&user_staged_exe, &params) {
                crate::ota_rollback::clear_uncommitted_core_tx(data_dir, new_version);
                let _ = fs::remove_file(&user_staged_exe);
                return Err(uac_err);
            }
        }
        Err(err) => {
            crate::ota_rollback::clear_uncommitted_core_tx(data_dir, new_version);
            let _ = fs::remove_file(&user_staged_exe);
            return Err(format!("替换新版核心程序失败: {err}"));
        }
    }

    if crate::win_service::get_windows_prelogin_status().service_installed {
        crate::ota_rollback::mark_system_service_backup_ready(data_dir, new_version);
    }

    let _ = fs::remove_file(&user_staged_exe);
    let _ = fs::remove_file(saved_gz_path);
    emit_app_update_progress(
        Some(ui),
        "done",
        new_version,
        100,
        100,
        0,
        "更新完成，正在自动重启...",
    );
    let handoff_active = prepare_core_patch_handoff_before_spawn(ui, new_version, 1200);
    crate::thread_guard::execute_global_ordered_shutdown(400);
    ui.mark_quitting();
    kuku_proto::mark_clean_process_exit(data_dir);
    crate::desktop_host::release_single_instance_mutex();
    ui.close_or_destroy_all_windows();
    // Relaunch directly from the current user-session process so the new version opens immediately
    // with the user's normal desktop token (zero extra icon clicks or elevated-session quirks).
    let mut cmd = std::process::Command::new(&cur_exe);
    cmd.arg("--ota-relaunch");
    if handoff_active {
        cmd.arg("--handoff");
    }
    let child_pid = cmd.spawn().map(|c| c.id()).unwrap_or(0);
    crate::ota_rollback::spawn_known_good_boot_guardian(&backup_exec, child_pid, data_dir);
    ui.request_exit(0);
    Ok(())
}

/// Validates that a macOS Mach-O executable header (`MH_MAGIC_64` or Universal `FAT_MAGIC` / `FAT_MAGIC_64`)
/// contains a slice runnable on `expected_arch` (`"x86_64"` or `"aarch64"`), preventing cross-architecture
/// CorePatch packages from ever overwriting `/Applications/KuKu Remote.app`.
#[cfg(any(target_os = "macos", test))]
fn verify_macho_header_for_arch(hdr: &[u8], expected_arch: &str) -> Result<(), String> {
    const CPU_TYPE_X86_64: u32 = 0x0100_0007;
    const CPU_TYPE_ARM64: u32 = 0x0100_000C;

    let want_cpu = match expected_arch {
        "x86_64" => CPU_TYPE_X86_64,
        "aarch64" | "arm64" => CPU_TYPE_ARM64,
        other => return Err(format!("不支持的 macOS 目标架构校验: {other}")),
    };
    if hdr.len() < 8 {
        return Err("macOS 更新包主程序文件头不完整".into());
    }
    let magic_be = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]);
    let magic_le = u32::from_le_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]);

    // Thin 64-bit Mach-O (`MH_MAGIC_64` little-endian `0xFEEDFACF`)
    if magic_le == 0xFEED_FACF {
        let cpu = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]);
        if cpu == want_cpu {
            return Ok(());
        }
        return Err(format!(
            "macOS 更新包 CPU 架构不匹配（当前需要 {expected_arch}，包内 cputype=0x{cpu:08x}），已拦截替换"
        ));
    }

    // Universal Fat Mach-O (`FAT_MAGIC = 0xCAFEBABE`, 20-byte `fat_arch`; `FAT_MAGIC_64 = 0xCAFEBABF`, 32-byte `fat_arch_64`)
    if magic_be == 0xCAFE_BABE || magic_be == 0xCAFE_BABF {
        let nfat = u32::from_be_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as usize;
        let stride = if magic_be == 0xCAFE_BABF { 32usize } else { 20usize };
        if nfat == 0 || nfat > 16 || hdr.len() < 8 + nfat * stride {
            return Err("macOS Universal 二进制架构表无效或不完整".into());
        }
        for idx in 0..nfat {
            let off = 8 + idx * stride;
            let cpu = u32::from_be_bytes([hdr[off], hdr[off + 1], hdr[off + 2], hdr[off + 3]]);
            if cpu == want_cpu {
                return Ok(());
            }
        }
        return Err(format!(
            "macOS Universal 更新包未包含当前 {expected_arch} 架构切片，已拦截替换"
        ));
    }

    Err("macOS 更新包主程序不是有效的 64 位 Mach-O 可执行文件".into())
}

#[cfg(target_os = "macos")]
pub(crate) fn verify_macho_file_matches_current_arch(bin_path: &Path) -> Result<(), String> {
    use std::io::Read;
    let mut f = fs::File::open(bin_path)
        .map_err(|e| format!("读取新版 macOS 主程序架构头失败: {e}"))?;
    let mut buf = [0u8; 520];
    let n = f
        .read(&mut buf)
        .map_err(|e| format!("读取新版 macOS 主程序头部字节失败: {e}"))?;
    verify_macho_header_for_arch(&buf[..n], std::env::consts::ARCH)
}

#[cfg(target_os = "macos")]
pub(crate) fn verify_macos_app_codesign(app_path: &Path, bin_path: &Path) -> Result<(), String> {
    // Fast offline Mach-O CodeDirectory verification (`<30ms`, 0 `ocsp.apple.com` network stall!):
    // `.app.tar.gz` has ALREADY passed air-gapped Ed25519 (`OFFICIAL_OTA_AUTHORITY_PUBKEY_HEX`) +
    // SHA-256 verification; `--verify --no-strict` checks the signed binary locally before swap.
    let verify_out = std::process::Command::new("/usr/bin/codesign")
        .args(["--verify", "--no-strict"])
        .arg(bin_path)
        .output()
        .map_err(|e| format!("执行 codesign 签名校验失败: {e}"))?;
    if !verify_out.status.success() {
        return Err(
            "KuKu Remote.app 代码签名校验未通过，已拒绝替换以保护录屏与辅助功能权限".into(),
        );
    }
    let info_out = std::process::Command::new("/usr/bin/codesign")
        .args(["-dvvv"])
        .arg(app_path)
        .output()
        .map_err(|e| format!("读取应用签名标识失败: {e}"))?;
    let cs_meta = format!(
        "{}\n{}",
        String::from_utf8_lossy(&info_out.stdout),
        String::from_utf8_lossy(&info_out.stderr)
    );
    if !cs_meta.contains("Identifier=com.kukuvm.remote")
        || cs_meta.contains("Info.plist=not bound")
        || cs_meta.contains("linker-signed")
    {
        return Err("KuKu Remote.app 签名 Identifier 不匹配，已拦截替换".into());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn apply_macos_core_patch_in_place(
    ui: &dyn crate::ui_port::UiPort,
    data_dir: &Path,
    saved_tar_gz: &Path,
    new_version: &str,
    allow_rollback: bool,
) -> Result<(), String> {
    let cur_exe = std::env::current_exe().map_err(|e| format!("无法定位当前程序路径: {e}"))?;
    // Expected layout: `/Applications/KuKu Remote.app/Contents/MacOS/kuku-remote-app`
    let app_bundle = cur_exe
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .filter(|b| b.extension().and_then(|e| e.to_str()) == Some("app"))
        .ok_or_else(|| "当前未从标准 macOS .app 包启动，请使用完整安装包升级".to_owned())?
        .to_path_buf();
    let apps_parent = app_bundle
        .parent()
        .ok_or_else(|| "无法定位 .app 父目录".to_owned())?;

    let stage_dir = apps_parent.join(format!(".kuku-remote-ota-stage-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&stage_dir)
        .map_err(|e| format!("无法在应用程序目录创建更新暂存区: {e}"))?;

    let tar_status = std::process::Command::new("/usr/bin/tar")
        .args(["-xzf"])
        .arg(saved_tar_gz)
        .arg("-C")
        .arg(&stage_dir)
        .status()
        .map_err(|e| {
            let _ = fs::remove_dir_all(&stage_dir);
            format!("解压 macOS 更新包失败: {e}")
        })?;
    if !tar_status.success() {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err("macOS 更新包 tar 解压校验失败".into());
    }

    let staged_app = stage_dir.join("KuKu Remote.app");
    let staged_bin = staged_app
        .join("Contents")
        .join("MacOS")
        .join("kuku-remote-app");
    if !staged_app.is_dir() || !staged_bin.is_file() {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err("macOS 更新包内未找到有效的 KuKu Remote.app".into());
    }
    if let Err(arch_err) = verify_macho_file_matches_current_arch(&staged_bin) {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(arch_err);
    }
    if let Err(cs_err) = verify_macos_app_codesign(&staged_app, &staged_bin) {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(cs_err);
    }

    let old_ver = kuku_proto::native_build_version();
    let backup_exec = crate::ota_rollback::archive_core_backup_and_record_tx(
        data_dir,
        &old_ver,
        new_version,
        &app_bundle,
        allow_rollback,
    )
    .inspect_err(|_| {
        let _ = fs::remove_dir_all(&stage_dir);
    })?;

    let backup_app = apps_parent.join(".KuKu-Remote-backup.app");
    let _ = fs::remove_dir_all(&backup_app);
    fs::rename(&app_bundle, &backup_app).map_err(|e| {
        crate::ota_rollback::clear_uncommitted_core_tx(data_dir, new_version);
        let _ = fs::remove_dir_all(&stage_dir);
        format!("备份旧版 KuKu Remote.app 失败: {e}")
    })?;
    if let Err(e) = fs::rename(&staged_app, &app_bundle) {
        let _ = fs::rename(&backup_app, &app_bundle);
        crate::ota_rollback::clear_uncommitted_core_tx(data_dir, new_version);
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(format!("替换新版 KuKu Remote.app 失败: {e}"));
    }
    let _ = fs::remove_dir_all(&backup_app);
    let _ = fs::remove_dir_all(&stage_dir);
    let _ = fs::remove_file(saved_tar_gz);

    emit_app_update_progress(
        Some(ui),
        "done",
        new_version,
        100,
        100,
        0,
        "更新完成，正在自动重启...",
    );
    let handoff_active = prepare_core_patch_handoff_before_spawn(ui, new_version, 1200);
    crate::thread_guard::execute_global_ordered_shutdown(400);
    ui.mark_quitting();
    kuku_proto::mark_clean_process_exit(data_dir);
    crate::desktop_host::release_single_instance_mutex();
    let mut cmd = std::process::Command::new("/usr/bin/open");
    cmd.args(["-n"])
        .arg(&app_bundle)
        .args(["--args", "--ota-relaunch"]);
    if handoff_active {
        cmd.arg("--handoff");
    }
    let _ = cmd.spawn();
    // On macOS, `/usr/bin/open` exits immediately with 0 after handing off to LaunchServices;
    // pass `0` so Known-Good Boot Guardian tracks `state.active_boot_pid` written in Phase 0.
    crate::ota_rollback::spawn_known_good_boot_guardian(&backup_exec, 0, data_dir);
    ui.request_exit(0);
    Ok(())
}

/// Validates that a Linux 64-bit little-endian ELF executable header (`\x7fELF`, `ELFCLASS64`,
/// `ELFDATA2LSB`) matches `expected_arch` (`e_machine = 62` for `x86_64`, `183` for `aarch64`),
/// preventing cross-architecture CorePatch packages from overwriting the running binary.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn verify_elf_header(hdr: &[u8], expected_arch: &str) -> Result<(), String> {
    const ELFCLASS64: u8 = 2;
    const ELFDATA2LSB: u8 = 1;
    const EM_X86_64: u16 = 62;
    const EM_AARCH64: u16 = 183;

    let want_machine = match expected_arch {
        "x86_64" => EM_X86_64,
        "aarch64" | "arm64" => EM_AARCH64,
        other => return Err(format!("不支持的 Linux 目标架构校验: {other}")),
    };
    if hdr.len() < 20 {
        return Err("Linux 核心补丁 ELF 文件头不完整".into());
    }
    if &hdr[0..4] != b"\x7fELF" {
        return Err("Linux 核心补丁不是有效的 ELF 可执行文件".into());
    }
    if hdr[4] != ELFCLASS64 {
        return Err(format!(
            "Linux 核心补丁不是 64 位 ELF 可执行文件 (EI_CLASS={})",
            hdr[4]
        ));
    }
    if hdr[5] != ELFDATA2LSB {
        return Err(format!(
            "Linux 核心补丁不是小端序 ELF 可执行文件 (EI_DATA={})",
            hdr[5]
        ));
    }
    let e_machine = u16::from_le_bytes([hdr[18], hdr[19]]);
    if e_machine != want_machine {
        return Err(format!(
            "Linux 更新包 CPU 架构不匹配（当前需要 {expected_arch}，e_machine={e_machine}），已拦截替换"
        ));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn apply_linux_core_patch_in_place(
    ui: &dyn crate::ui_port::UiPort,
    data_dir: &Path,
    saved_gz_path: &Path,
    new_version: &str,
    allow_rollback: bool,
) -> Result<(), String> {
    use std::io::{Read as _, Write as _};
    use std::os::unix::fs::PermissionsExt;

    let target_bin = std::env::var("APPIMAGE")
        .ok()
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| std::env::current_exe().ok())
        .ok_or_else(|| "无法定位当前 Linux 可执行文件".to_owned())?;
    let bin_dir = target_bin
        .parent()
        .ok_or_else(|| "无法解析可执行文件所在目录".to_owned())?;

    let staging = bin_dir.join(format!(".kuku-remote-stage-{}", uuid::Uuid::new_v4()));
    {
        let gz_file =
            fs::File::open(saved_gz_path).map_err(|e| format!("读取 Linux 核心补丁失败: {e}"))?;
        let mut gz = flate2::read::GzDecoder::new(std::io::BufReader::with_capacity(
            256 * 1024,
            gz_file,
        ))
        .take(128 * 1024 * 1024);
        let out_file = fs::File::create(&staging).map_err(|e| {
            format!("当前安装目录无写入权限（如通过 root .deb 安装），请使用完整 .deb 包升级: {e}")
        })?;
        let mut writer = std::io::BufWriter::with_capacity(256 * 1024, out_file);
        let written = std::io::copy(&mut gz, &mut writer).map_err(|e| {
            let _ = fs::remove_file(&staging);
            format!("解压 Linux 核心补丁失败: {e}")
        })?;
        writer.flush().map_err(|e| {
            let _ = fs::remove_file(&staging);
            format!("刷新 Linux 核心补丁文件失败: {e}")
        })?;
        if written < 64 * 1024 {
            let _ = fs::remove_file(&staging);
            return Err("Linux 核心补丁体积异常过小".into());
        }
    }
    {
        let mut hdr = [0u8; 20];
        let mut verify_f =
            fs::File::open(&staging).map_err(|e| format!("校验 Linux 暂存文件失败: {e}"))?;
        if verify_f.read_exact(&mut hdr).is_err() {
            let _ = fs::remove_file(&staging);
            return Err("Linux 核心补丁 ELF 文件头校验失败".into());
        }
        if let Err(err) = verify_elf_header(&hdr, std::env::consts::ARCH) {
            let _ = fs::remove_file(&staging);
            return Err(err);
        }
    }

    let old_ver = kuku_proto::native_build_version();
    let backup_exec = crate::ota_rollback::archive_core_backup_and_record_tx(
        data_dir,
        &old_ver,
        new_version,
        &target_bin,
        allow_rollback,
    )
    .inspect_err(|_| {
        let _ = fs::remove_file(&staging);
    })?;

    if let Ok(meta) = fs::metadata(&staging) {
        let mut perms = meta.permissions();
        perms.set_mode(0o755);
        let _ = fs::set_permissions(&staging, perms);
    }
    if let Err(e) = fs::rename(&staging, &target_bin) {
        crate::ota_rollback::clear_uncommitted_core_tx(data_dir, new_version);
        let _ = fs::remove_file(&staging);
        return Err(format!("原子替换 Linux 二进制失败: {e}"));
    }
    let _ = fs::remove_file(saved_gz_path);

    emit_app_update_progress(
        Some(ui),
        "done",
        new_version,
        100,
        100,
        0,
        "更新完成，正在自动重启...",
    );
    let handoff_active = prepare_core_patch_handoff_before_spawn(ui, new_version, 1200);
    crate::thread_guard::execute_global_ordered_shutdown(400);
    ui.mark_quitting();
    kuku_proto::mark_clean_process_exit(data_dir);
    crate::desktop_host::release_single_instance_mutex();
    let mut cmd = std::process::Command::new(&target_bin);
    cmd.arg("--ota-relaunch");
    if handoff_active {
        cmd.arg("--handoff");
    }
    let child_pid = cmd.spawn().map(|c| c.id()).unwrap_or(0);
    crate::ota_rollback::spawn_known_good_boot_guardian(&backup_exec, child_pid, data_dir);
    ui.request_exit(0);
    Ok(())
}

/// Quietly checks for a compatible minor `UI OTA` bundle shortly after launch and pre-stages it
/// on disk so subsequent opens (or an idle user reload) apply in `<100ms` without blocking startup.
pub fn spawn_background_ui_ota_prefetch(
    data_dir: std::path::PathBuf,
    cloud_base_url: String,
    platform_slot: &'static str,
) {
    #[cfg(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    ))]
    {
        let _ = (data_dir, cloud_base_url, platform_slot);
    }

    #[cfg(not(any(
        target_os = "ios",
        all(target_os = "android", not(feature = "role-agent"))
    )))]
    {
        if !split_ota_enabled() {
            return;
        }
        crate::spawn_bg(async move {
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            let native_ver = kuku_proto::native_build_version();
            let effective_ver = kuku_proto::app_display_version();
            let Ok(info) = kuku_remote::CloudClient::new(&cloud_base_url)
                .check_smart_app_update(
                    "kuku-remote",
                    platform_slot,
                    &native_ver,
                    &effective_ver,
                    kuku_proto::KUKU_REMOTE_IPC_ABI,
                    split_ota_enabled(),
                )
                .await
            else {
                return;
            };
            if info.update_mode == "ui_hot"
                && let Some(ref bundle) = info.ota_ui_bundle
                && !crate::ota_rollback::is_version_suppressed(&data_dir, &bundle.version)
            {
                let _ = download_and_stage_ui_bundle(
                    None,
                    &data_dir,
                    &cloud_base_url,
                    bundle,
                    &info.authority_pubkey_hex,
                )
                .await;
            }
        });
    }
}

#[cfg(feature = "role-agent")]
fn resolve_official_update_cloud_base_url(raw: &str) -> String {
    let clean = raw.trim().trim_end_matches('/').to_ascii_lowercase();
    if matches!(
        clean.as_str(),
        "https://api.kukuvm.com"
            | "https://cloud.kukuvm.com"
            | "https://control-remote.kukuvm.com"
    ) {
        return raw.trim().trim_end_matches('/').to_owned();
    }
    if cfg!(any(test, debug_assertions))
        && (clean.starts_with("http://127.0.0.1") || clean.starts_with("http://localhost"))
    {
        return raw.trim().trim_end_matches('/').to_owned();
    }
    kuku_proto::DEFAULT_OFFICIAL_CLOUD_URL.to_owned()
}

#[cfg(feature = "role-agent")]
fn format_remote_update_changelog(
    entry: Option<&kuku_proto::PublicChangelogEntry>,
) -> Option<String> {
    let c = entry?;
    let title = if !c.title_zh.trim().is_empty() {
        c.title_zh.trim()
    } else {
        c.title_en.trim()
    };
    let items = if !c.items_zh.is_empty() {
        &c.items_zh
    } else {
        &c.items_en
    };
    let mut out = String::new();
    if !title.is_empty() {
        out.push_str(title);
    }
    for item in items.iter().take(6) {
        let line = item.trim();
        if line.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str("• ");
        out.push_str(line);
    }
    if out.is_empty() { None } else { Some(out) }
}

/// Security/authenticity OTA errors MUST fail closed and never silently downgrade to Tier 3.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn is_non_recoverable_ota_security_error(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    err.contains("OTA_DOWNGRADE_BLOCKED")
        || lower.contains("invalid client ota ed25519 signature")
        || lower.contains("ed25519")
        || lower.contains("sha-256")
        || lower.contains("sha256")
        || lower.contains("codesign")
        || err.contains("代码签名")
        || err.contains("签名 Identifier")
}

/// Checks whether a newer OTA or installer release is available for this controlled host (`docs/18`).
#[cfg(feature = "role-agent")]
pub async fn remote_check_host_self_update(
    data_dir: &Path,
    cloud_base_url: &str,
) -> Result<kuku_proto::KrpRpcMessage, (String, String)> {
    if !split_ota_enabled() || is_community_build() {
        let _ = (data_dir, cloud_base_url);
        return Err((
            "remote_ota_unsupported".into(),
            "当前设备或构建不支持远程检查主机更新".into(),
        ));
    }
    let official_base = resolve_official_update_cloud_base_url(cloud_base_url);
    let slot = crate::ops::current_update_platform_slot();
    let native_ver = kuku_proto::native_build_version();
    let effective_ver = kuku_proto::app_display_version();
    let view = kuku_remote::CloudClient::new(&official_base)
        .check_smart_app_update(
            "kuku-remote",
            slot,
            &native_ver,
            &effective_ver,
            kuku_proto::KUKU_REMOTE_IPC_ABI,
            split_ota_enabled(),
        )
        .await
        .map_err(|e| ("ota_check_failed".to_owned(), e))?;
    if !view.has_update {
        return Ok(kuku_proto::KrpRpcMessage::RemoteSelfUpdateStatus {
            current_version: effective_ver,
            latest_version: Some(view.latest_version).filter(|s| !s.is_empty()),
            update_mode: "none".into(),
            stage: "idle".into(),
            percent: 100,
            file_size_bytes: 0,
            changelog: None,
            detail: "当前已是最新版本".into(),
        });
    }
    let update_mode = if view.update_mode.trim().is_empty() {
        "full_installer".to_owned()
    } else {
        view.update_mode.clone()
    };
    let file_size_bytes = match update_mode.as_str() {
        "ui_hot" => view
            .ota_ui_bundle
            .as_ref()
            .map(|b| b.file_size_bytes)
            .unwrap_or(view.file_size_bytes),
        "core_silent" => view
            .ota_core_patch
            .as_ref()
            .map(|p| p.file_size_bytes)
            .unwrap_or(view.file_size_bytes),
        _ => view.file_size_bytes,
    };
    let clean_latest = view
        .latest_version
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_owned();
    let already_staged_ui =
        update_mode == "ui_hot" && data_dir.join("hot_ui").join(format!("v{clean_latest}")).is_dir();
    let changelog = format_remote_update_changelog(view.target_changelog.as_ref());
    Ok(kuku_proto::KrpRpcMessage::RemoteSelfUpdateStatus {
        current_version: effective_ver,
        latest_version: Some(clean_latest),
        update_mode,
        stage: "available".into(),
        percent: if already_staged_ui { 100 } else { 0 },
        file_size_bytes,
        changelog,
        detail: if already_staged_ui {
            "新版前端热更新包已就绪".into()
        } else {
            String::new()
        },
    })
}

/// Triggers an in-session remote host self-update (`ui_hot` 0ms / `core_silent` <=1.5s handoff /
/// Tier 3 installer handoff) from a connected controller (`docs/18`).
#[cfg(feature = "role-agent")]
pub async fn remote_trigger_host_self_update(
    ui: Option<std::sync::Arc<dyn crate::ui_port::UiPort>>,
    agent_backend: std::sync::Arc<crate::agent_host::LocalAgentHostBackend>,
    data_dir: std::path::PathBuf,
    cloud_base_url: String,
    target_version: Option<String>,
    allow_restart: bool,
) -> Result<kuku_proto::KrpRpcMessage, (String, String)> {
    if !split_ota_enabled() || is_community_build() {
        let _ = (
            ui,
            agent_backend,
            data_dir,
            cloud_base_url,
            target_version,
            allow_restart,
        );
        return Err((
            "remote_ota_unsupported".into(),
            "当前设备或构建不支持远程触发主机自更新".into(),
        ));
    }
    if agent_backend.is_shield_paused() {
        return Err((
            "agent_shield_paused".into(),
            "被控端当前处于隐私暂停状态，拒绝远程自更新".into(),
        ));
    }

    #[cfg(target_os = "ios")]
    {
        let _ = (
            ui,
            data_dir,
            cloud_base_url,
            target_version,
            allow_restart,
        );
        Err((
            "remote_ota_unsupported".into(),
            "iOS 客户端需通过 App Store / TestFlight 更新".into(),
        ))
    }

    #[cfg(not(target_os = "ios"))]
    {
        let official_base = resolve_official_update_cloud_base_url(&cloud_base_url);
        let slot = crate::ops::current_update_platform_slot();
        let native_ver = kuku_proto::native_build_version();
        let effective_ver = kuku_proto::app_display_version();
        let info = kuku_remote::CloudClient::new(&official_base)
            .check_smart_app_update(
                "kuku-remote",
                slot,
                &native_ver,
                &effective_ver,
                kuku_proto::KUKU_REMOTE_IPC_ABI,
                split_ota_enabled(),
            )
            .await
            .map_err(|e| ("ota_check_failed".to_owned(), e))?;

        if !info.has_update {
            return Ok(kuku_proto::KrpRpcMessage::RemoteSelfUpdateStatus {
                current_version: effective_ver,
                latest_version: Some(info.latest_version).filter(|s| !s.is_empty()),
                update_mode: "none".into(),
                stage: "idle".into(),
                percent: 100,
                file_size_bytes: 0,
                changelog: None,
                detail: "当前已是最新版本".into(),
            });
        }

        let clean_latest = info
            .latest_version
            .trim()
            .trim_start_matches(['v', 'V'])
            .to_owned();
        if let Some(req_ver) = target_version
            .as_deref()
            .map(|s| s.trim().trim_start_matches(['v', 'V']))
            .filter(|s| !s.is_empty())
            && req_ver != clean_latest
        {
            return Err((
                "ota_version_mismatch".into(),
                format!("目标版本已变更为 {clean_latest}（请求 {req_ver}）"),
            ));
        }

        let changelog = format_remote_update_changelog(info.target_changelog.as_ref());

        // 1. Tier 1: Zero-disconnect `UI OTA`
        if info.update_mode == "ui_hot"
            && let Some(ref bundle) = info.ota_ui_bundle
        {
            let applied_ver = download_and_stage_ui_bundle(
                ui.as_ref(),
                &data_dir,
                &official_base,
                bundle,
                &info.authority_pubkey_hex,
            )
            .await
            .map_err(|e| ("ota_apply_failed".to_owned(), e))?;
            return Ok(kuku_proto::KrpRpcMessage::RemoteSelfUpdateStatus {
                current_version: effective_ver,
                latest_version: Some(applied_ver),
                update_mode: "ui_hot".into(),
                stage: "applied".into(),
                percent: 100,
                file_size_bytes: bundle.file_size_bytes,
                changelog,
                detail: "前端界面热更新已完成（远程控制会话零中断）".into(),
            });
        }

        // 2. Tier 2: Desktop `Core Silent OTA` with <=1.5s seamless session handoff
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        let info = if info.update_mode == "core_silent"
            && let Some(ref patch) = info.ota_core_patch
        {
            if !allow_restart {
                return Err((
                    "restart_not_allowed".into(),
                    "核心补丁需要平滑重启被控端进程，当前请求未允许重启".into(),
                ));
            }
            let Some(ref ui_port) = ui else {
                return Err((
                    "headless_restart_unsupported".into(),
                    "无界面宿主模式暂不支持触发重启类自更新".into(),
                ));
            };
            match download_and_apply_desktop_core_patch(
                ui_port,
                &data_dir,
                &official_base,
                patch,
                &info.authority_pubkey_hex,
            )
            .await
            {
                Ok(_) => {
                    return Ok(kuku_proto::KrpRpcMessage::RemoteSelfUpdateStatus {
                        current_version: effective_ver,
                        latest_version: Some(clean_latest),
                        update_mode: "core_silent".into(),
                        stage: "handoff_ready".into(),
                        percent: 100,
                        file_size_bytes: patch.file_size_bytes,
                        changelog,
                        detail: "核心补丁已就绪，正在执行无感会话交接重启".into(),
                    });
                }
                Err(core_err) => {
                    if is_non_recoverable_ota_security_error(&core_err) {
                        return Err(("ota_security_rejected".to_owned(), core_err));
                    }
                    if let Ok(full_fallback) = kuku_remote::CloudClient::new(&official_base)
                        .check_latest_release("kuku-remote", slot, &native_ver)
                        .await
                        && full_fallback.has_update
                        && !full_fallback.download_url.trim().is_empty()
                    {
                        full_fallback
                    } else {
                        return Err(("ota_apply_failed".to_owned(), core_err));
                    }
                }
            }
        } else {
            info
        };

        // 3. Tier 3: Full Baseline Installer
        if info.download_url.trim().is_empty() {
            return Err((
                "ota_download_unavailable".into(),
                "暂无当前平台的更新包下载地址".into(),
            ));
        }
        let allow_loop =
            official_base.contains("127.0.0.1") || official_base.contains("localhost");
        let sha_clean = info.sha256.trim();
        if !allow_loop && (sha_clean.len() != 64 || !sha_clean.chars().all(|c| c.is_ascii_hexdigit())) {
            return Err((
                "ota_security_rejected".into(),
                "安装包缺少有效 SHA-256 校验摘要，出于安全原因拒绝远程安装".into(),
            ));
        }

        let safe_name = if info.file_name.trim().is_empty() {
            #[cfg(target_os = "android")]
            {
                format!("kuku-remote-update-{clean_latest}.apk")
            }
            #[cfg(not(target_os = "android"))]
            {
                format!("kuku-remote-update-{clean_latest}")
            }
        } else {
            Path::new(info.file_name.trim())
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("kuku-remote-update.bin")
                .to_owned()
        };
        let dest = data_dir.join("updates").join(&safe_name);
        let ver_for_prog = clean_latest.clone();
        let ui_for_prog = ui.clone();
        let saved = download_verified_ota_artifact_with_progress(
            &info.download_url,
            &info.sha256,
            &dest,
            move |dl, tot, bps| {
                emit_app_update_progress(
                    ui_for_prog.as_deref(),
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
        .map_err(|e| ("ota_download_failed".to_owned(), e))?;

        #[cfg(target_os = "windows")]
        {
            if !allow_restart {
                return Err((
                    "restart_not_allowed".into(),
                    "完整安装包升级需要重启被控端进程，当前请求未允许重启".into(),
                ));
            }
            let Some(ref ui_port) = ui else {
                return Err((
                    "headless_restart_unsupported".into(),
                    "无界面宿主模式暂不支持静默安装重启".into(),
                ));
            };
            let lower_name = saved.to_string_lossy().to_ascii_lowercase();
            if lower_name.ends_with(".exe") {
                prepare_pre_installer_handoff(ui_port.as_ref(), &clean_latest, 4_500).await;
                if launch_windows_installer_elevated_or_direct(&saved, "/S") {
                    ui_port.mark_quitting();
                    kuku_proto::mark_clean_process_exit(&data_dir);
                    crate::desktop_host::release_single_instance_mutex();
                    ui_port.request_exit(0);
                    return Ok(kuku_proto::KrpRpcMessage::RemoteSelfUpdateStatus {
                        current_version: effective_ver,
                        latest_version: Some(clean_latest),
                        update_mode: "full_installer".into(),
                        stage: "handoff_ready".into(),
                        percent: 100,
                        file_size_bytes: info.file_size_bytes,
                        changelog,
                        detail: "已启动静默安装程序，等待更新后自动重连".into(),
                    });
                }
            } else if lower_name.ends_with(".msi") {
                let msi_quoted = saved.to_string_lossy().replace('"', "");
                let relaunch_exe = std::env::current_exe()
                    .ok()
                    .map(|p| crate::autostart::normalize_windows_exe_path(&p.to_string_lossy()))
                    .unwrap_or_else(|| r"%ProgramFiles%\KuKu Remote\kuku-remote-app.exe".to_owned());
                let relaunch_quoted = relaunch_exe.replace('"', "");
                let chain = format!(
                    "/C msiexec.exe /i \"{msi_quoted}\" /passive /norestart && \"%WINDIR%\\explorer.exe\" \"{relaunch_quoted}\" --ota-relaunch --handoff"
                );
                prepare_pre_installer_handoff(ui_port.as_ref(), &clean_latest, 5_000).await;
                if launch_windows_installer_elevated_or_direct(Path::new("cmd.exe"), &chain) {
                    ui_port.mark_quitting();
                    kuku_proto::mark_clean_process_exit(&data_dir);
                    crate::desktop_host::release_single_instance_mutex();
                    ui_port.request_exit(0);
                    return Ok(kuku_proto::KrpRpcMessage::RemoteSelfUpdateStatus {
                        current_version: effective_ver,
                        latest_version: Some(clean_latest),
                        update_mode: "full_installer".into(),
                        stage: "handoff_ready".into(),
                        percent: 100,
                        file_size_bytes: info.file_size_bytes,
                        changelog,
                        detail: "已启动 MSI 静默安装程序，等待更新后自动重连".into(),
                    });
                }
            }
            Err((
                "ota_installer_launch_failed".into(),
                "无法拉起 Windows 安装程序（用户取消 UAC 或文件不可执行）".into(),
            ))
        }

        #[cfg(target_os = "macos")]
        {
            let _ = allow_restart;
            if ui.is_some() {
                let _ = std::process::Command::new("/usr/bin/open")
                    .arg(&saved)
                    .spawn();
            }
            Ok(kuku_proto::KrpRpcMessage::RemoteSelfUpdateStatus {
                current_version: effective_ver,
                latest_version: Some(clean_latest),
                update_mode: "full_installer".into(),
                stage: "available".into(),
                percent: 100,
                file_size_bytes: info.file_size_bytes,
                changelog,
                detail: "macOS 完整安装包已下载完成，请在被控端窗口确认替换安装".into(),
            })
        }

        #[cfg(target_os = "linux")]
        {
            let _ = allow_restart;
            #[cfg(unix)]
            if safe_name.to_ascii_lowercase().ends_with(".appimage") {
                use std::os::unix::fs::PermissionsExt;
                if let Ok(meta) = fs::metadata(&saved) {
                    let mut perms = meta.permissions();
                    perms.set_mode(0o755);
                    let _ = fs::set_permissions(&saved, perms);
                }
            }
            if ui.is_some() {
                let _ = std::process::Command::new("xdg-open").arg(&saved).spawn();
            }
            Ok(kuku_proto::KrpRpcMessage::RemoteSelfUpdateStatus {
                current_version: effective_ver,
                latest_version: Some(clean_latest),
                update_mode: "full_installer".into(),
                stage: "available".into(),
                percent: 100,
                file_size_bytes: info.file_size_bytes,
                changelog,
                detail: "Linux 完整安装包已下载完成，请在被控端确认安装".into(),
            })
        }

        #[cfg(target_os = "android")]
        {
            let _ = allow_restart;
            if let Some(ref ui_port) = ui {
                let _ = ui_port.android_install_apk(&saved.to_string_lossy());
            }
            Ok(kuku_proto::KrpRpcMessage::RemoteSelfUpdateStatus {
                current_version: effective_ver,
                latest_version: Some(clean_latest),
                update_mode: "full_installer".into(),
                stage: "applying".into(),
                percent: 100,
                file_size_bytes: info.file_size_bytes,
                changelog,
                detail: "Android 安装包已校验并拉起系统安装界面".into(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn build_minimal_tar_gz(entries: &[(&str, u8, &[u8])]) -> Vec<u8> {
        let mut raw_tar = Vec::new();
        for &(name, typeflag, data) in entries {
            let mut hdr = [0u8; 512];
            let nb = name.as_bytes();
            hdr[..nb.len()].copy_from_slice(nb);
            hdr[100..107].copy_from_slice(b"0000644");
            let size_oct = format!("{:011o}", data.len());
            hdr[124..135].copy_from_slice(size_oct.as_bytes());
            hdr[148..156].fill(b' ');
            hdr[156] = typeflag;
            hdr[257..263].copy_from_slice(b"ustar\0");
            hdr[263..265].copy_from_slice(b"00");
            let csum: u32 = hdr.iter().map(|&b| u32::from(b)).sum();
            let csum_oct = format!("{csum:06o}\0 ");
            hdr[148..156].copy_from_slice(csum_oct.as_bytes());
            raw_tar.extend_from_slice(&hdr);
            raw_tar.extend_from_slice(data);
            let rem = data.len() % 512;
            if rem != 0 {
                raw_tar.resize(raw_tar.len() + (512 - rem), 0);
            }
        }
        raw_tar.resize(raw_tar.len() + 1024, 0);
        let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        enc.write_all(&raw_tar).unwrap();
        enc.finish().unwrap()
    }

    #[test]
    fn safe_ui_tar_gz_extracts_valid_files_and_blocks_traversal_or_symlinks() {
        let tmp = std::env::temp_dir().join(format!("kuku-ui-tar-test-{}", uuid::Uuid::new_v4()));
        let good = build_minimal_tar_gz(&[
            (
                "kuku-ui-entry.json",
                b'0',
                br#"{"entryJs":"assets/main.js","cssFiles":["assets/main.css"]}"#,
            ),
            ("assets/main.js", b'0', b"console.log('ok');"),
            ("assets/main.css", b'0', b"body{margin:0}"),
        ]);
        let count = extract_safe_ui_tar_gz(&good, &tmp).expect("valid UI bundle should extract");
        assert_eq!(count, 3);
        assert!(tmp.join("kuku-ui-entry.json").is_file());
        assert!(tmp.join("assets/main.js").is_file());

        let traversal = build_minimal_tar_gz(&[("../escape.js", b'0', b"bad")]);
        assert!(extract_safe_ui_tar_gz(&traversal, &tmp).is_err());

        let symlink = build_minimal_tar_gz(&[("assets/link.js", b'2', b"")]);
        assert!(extract_safe_ui_tar_gz(&symlink, &tmp).is_err());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn split_ota_gate_matches_store_and_platform_rules() {
        if is_community_build()
            || cfg!(target_os = "ios")
            || cfg!(all(target_os = "android", not(feature = "role-agent")))
        {
            assert!(!is_split_ota_allowed());
        } else {
            assert!(is_split_ota_allowed());
        }
        let pinned = kuku_proto::OFFICIAL_OTA_AUTHORITY_PUBKEY_HEX;
        assert_eq!(pinned.len(), 64);
        assert!(pinned.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        assert!(!split_ota_enabled_for(true, true));
        assert!(!split_ota_enabled_for(false, true));
        assert!(!split_ota_enabled_for(false, false));
        assert!(split_ota_enabled_for(true, false));
    }

    #[test]
    fn startup_sweep_removes_stale_old_exe_staging_and_partial_files_safely() {
        let base = std::env::temp_dir().join(format!("kuku-ota-sweep-{}", uuid::Uuid::new_v4()));
        let exe_dir = base.join("bin");
        let data_dir = base.join("data");
        std::fs::create_dir_all(&exe_dir).unwrap();
        std::fs::create_dir_all(data_dir.join("hot_ui/.staging-v0.1.8.0099-abc")).unwrap();
        std::fs::create_dir_all(data_dir.join("hot_ui/v0.1.8.0098")).unwrap();
        std::fs::create_dir_all(data_dir.join("updates")).unwrap();

        let live_exe = exe_dir.join("kuku-remote-app.exe");
        let old_exe = exe_dir.join("kuku-remote-app.old.exe");
        let staging_exe = exe_dir.join("kuku-remote-app.staging.exe");
        let linux_stage = exe_dir.join(".kuku-remote-stage-123");
        let mac_backup = exe_dir.join(".KuKu-Remote-backup.app");
        std::fs::write(&live_exe, b"MZ-live").unwrap();
        std::fs::write(&old_exe, b"MZ-old").unwrap();
        std::fs::write(&staging_exe, b"MZ-staging").unwrap();
        std::fs::write(&linux_stage, b"\x7fELF").unwrap();
        std::fs::create_dir_all(&mac_backup).unwrap();

        let tmp_state = data_dir.join("hot_ui/state.json.tmp");
        let live_state = data_dir.join("hot_ui/state.json");
        let part_pkg = data_dir.join("updates/core-patch.pkg.part.deadbeef");
        let stale_win_stage = data_dir.join("updates/kuku-remote-app-core-0.1.8.0070.staging.exe");
        let stale_core_pkg = data_dir.join("updates/core-patch-win-x64-0.1.8.0070.pkg");
        let stale_ui_tgz = data_dir.join("updates/ui-bundle-0.1.8.0070.tar.gz");
        std::fs::write(&tmp_state, b"{}").unwrap();
        std::fs::write(&live_state, b"{\"healthy_confirmed\":true}").unwrap();
        std::fs::write(&part_pkg, b"partial").unwrap();
        std::fs::write(&stale_win_stage, b"MZ-stale").unwrap();
        std::fs::write(&stale_core_pkg, b"pkg-stale").unwrap();
        std::fs::write(&stale_ui_tgz, b"tgz-stale").unwrap();

        sweep_stale_ota_artifacts_in_dirs(Some(&exe_dir), Some(&data_dir));

        assert!(live_exe.is_file(), "live binary must remain untouched");
        assert!(!old_exe.exists(), ".old.exe must be swept");
        assert!(!staging_exe.exists(), ".staging.exe must be swept");
        assert!(!linux_stage.exists(), "Linux stage artifact must be swept");
        assert!(!mac_backup.exists(), "macOS backup bundle must be swept");
        assert!(
            !data_dir.join("hot_ui/.staging-v0.1.8.0099-abc").exists(),
            "hot_ui .staging-* dir must be swept"
        );
        assert!(
            data_dir.join("hot_ui/v0.1.8.0098").is_dir(),
            "installed hot_ui version dir must remain untouched"
        );
        assert!(!tmp_state.exists(), "state.json.tmp must be swept");
        assert!(live_state.is_file(), "state.json must remain untouched");
        assert!(!part_pkg.exists(), ".part.* download temp file must be swept");
        assert!(!stale_win_stage.exists(), "updates/*.staging.exe must be swept");
        assert!(!stale_core_pkg.exists(), "updates/core-patch-*.pkg must be swept");
        assert!(!stale_ui_tgz.exists(), "updates/ui-bundle-*.tar.gz must be swept");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn ota_range_download_handles_206_and_gracefully_falls_back_on_200_or_missing_accept_ranges()
    {
        use sha2::{Digest, Sha256};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        #[derive(Clone, Copy)]
        enum MockCdnMode {
            FullRange206,
            TransientTruncateFirstSubRange,
            IgnoreRangeReturn200,
            OmitAcceptRangesHeader,
            SubRangeWorkerReturns200,
        }

        async fn spawn_mock_cdn(payload: std::sync::Arc<Vec<u8>>, mode: MockCdnMode) -> u16 {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let dropped_once = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            tokio::spawn(async move {
                while let Ok((mut sock, _)) = listener.accept().await {
                    let data = std::sync::Arc::clone(&payload);
                    let drop_flag = std::sync::Arc::clone(&dropped_once);
                    tokio::spawn(async move {
                        let mut req_buf = Vec::new();
                        let mut b = [0u8; 1024];
                        loop {
                            let Ok(n) = sock.read(&mut b).await else {
                                return;
                            };
                            if n == 0 {
                                return;
                            };
                            req_buf.extend_from_slice(&b[..n]);
                            if req_buf.windows(4).any(|w| w == b"\r\n\r\n") {
                                break;
                            }
                        }
                        let req_text = String::from_utf8_lossy(&req_buf);
                        let range_hdr = req_text.lines().find_map(|l| {
                            let (k, v) = l.split_once(':')?;
                            if k.trim().eq_ignore_ascii_case("range") {
                                Some(v.trim().to_owned())
                            } else {
                                None
                            }
                        });

                        let total = data.len();
                        match (mode, range_hdr.as_deref()) {
                            (MockCdnMode::IgnoreRangeReturn200, _) | (_, None) => {
                                let hdr = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
                                );
                                let _ = sock.write_all(hdr.as_bytes()).await;
                                let _ = sock.write_all(&data).await;
                            }
                            (MockCdnMode::SubRangeWorkerReturns200, Some(r)) if r != "bytes=0-0" => {
                                let hdr = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
                                );
                                let _ = sock.write_all(hdr.as_bytes()).await;
                                let _ = sock.write_all(&data).await;
                            }
                            (m, Some(r)) => {
                                let spec = r.strip_prefix("bytes=").unwrap_or("0-0");
                                let (s_str, e_str) = spec.split_once('-').unwrap_or(("0", "0"));
                                let start = s_str.parse::<usize>().unwrap_or(0).min(total - 1);
                                let end = e_str.parse::<usize>().unwrap_or(total - 1).min(total - 1);
                                let slice = &data[start..=end];
                                if matches!(m, MockCdnMode::TransientTruncateFirstSubRange)
                                    && r != "bytes=0-0"
                                    && !drop_flag.swap(true, std::sync::atomic::Ordering::SeqCst)
                                {
                                    let hdr = format!(
                                        "HTTP/1.1 206 Partial Content\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{total}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                        slice.len()
                                    );
                                    let _ = sock.write_all(hdr.as_bytes()).await;
                                    let _ = sock.write_all(&slice[..slice.len() / 3]).await;
                                    return;
                                }
                                let accept_hdr = if matches!(m, MockCdnMode::OmitAcceptRangesHeader) {
                                    ""
                                } else {
                                    "Accept-Ranges: bytes\r\n"
                                };
                                let hdr = format!(
                                    "HTTP/1.1 206 Partial Content\r\n{accept_hdr}Content-Range: bytes {start}-{end}/{total}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    slice.len()
                                );
                                let _ = sock.write_all(hdr.as_bytes()).await;
                                let _ = sock.write_all(slice).await;
                            }
                        }
                    });
                }
            });
            port
        }

        // 2.25 MiB deterministic payload (> 2 MiB parallel Range threshold)
        let payload: Vec<u8> = (0..2_359_296usize)
            .map(|i| ((i.wrapping_mul(131) ^ (i >> 7)) & 0xff) as u8)
            .collect();
        let expected_sha = hex_lower_32(&Sha256::digest(&payload));
        let shared_payload = std::sync::Arc::new(payload);
        let dir = std::env::temp_dir().join(format!("kuku-ota-dl-{}", uuid::Uuid::new_v4()));

        for (idx, mode) in [
            MockCdnMode::FullRange206,
            MockCdnMode::TransientTruncateFirstSubRange,
            MockCdnMode::IgnoreRangeReturn200,
            MockCdnMode::OmitAcceptRangesHeader,
            MockCdnMode::SubRangeWorkerReturns200,
        ]
        .into_iter()
        .enumerate()
        {
            let port = spawn_mock_cdn(std::sync::Arc::clone(&shared_payload), mode).await;
            let dest = dir.join(format!("artifact-{idx}.bin"));
            let url = format!("http://127.0.0.1:{port}/ota.bin");
            let saved = download_verified_ota_artifact_with_progress(
                &url,
                &expected_sha,
                &dest,
                |_, _, _| {},
            )
            .await
            .unwrap_or_else(|e| panic!("mode #{idx} failed: {e}"));
            let got = std::fs::read(&saved).unwrap();
            assert_eq!(got.len(), shared_payload.len(), "mode #{idx} size mismatch");
            assert_eq!(
                hex_lower_32(&Sha256::digest(&got)),
                expected_sha,
                "mode #{idx} sha256 mismatch"
            );
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ota_http_client_builds_with_pure_rust_webpki_tls_without_platform_verifier() {
        let _c_default = build_ota_http_client(false)
            .expect("OTA HTTP client (proxy-aware) must build with preconfigured webpki-roots TLS");
        let _c_direct = build_ota_http_client(true)
            .expect("OTA HTTP client (direct) must build with preconfigured webpki-roots TLS");
    }

    #[test]
    fn verify_macho_header_enforces_exact_intel_x64_and_arm64_architecture_safety() {
        // Thin x86_64 (`MH_MAGIC_64` LE + `CPU_TYPE_X86_64 = 0x01000007` LE)
        let mut thin_x64 = [0u8; 32];
        thin_x64[0..4].copy_from_slice(&0xFEED_FACFu32.to_le_bytes());
        thin_x64[4..8].copy_from_slice(&0x0100_0007u32.to_le_bytes());
        assert!(verify_macho_header_for_arch(&thin_x64, "x86_64").is_ok());
        assert!(verify_macho_header_for_arch(&thin_x64, "aarch64").is_err());

        // Thin arm64 (`MH_MAGIC_64` LE + `CPU_TYPE_ARM64 = 0x0100000C` LE)
        let mut thin_arm64 = [0u8; 32];
        thin_arm64[0..4].copy_from_slice(&0xFEED_FACFu32.to_le_bytes());
        thin_arm64[4..8].copy_from_slice(&0x0100_000Cu32.to_le_bytes());
        assert!(verify_macho_header_for_arch(&thin_arm64, "aarch64").is_ok());
        assert!(verify_macho_header_for_arch(&thin_arm64, "x86_64").is_err());

        // Universal Fat binary (`FAT_MAGIC = 0xCAFEBABE` BE + 2 slices: x86_64 & arm64)
        let mut fat_univ = [0u8; 64];
        fat_univ[0..4].copy_from_slice(&0xCAFE_BABEu32.to_be_bytes());
        fat_univ[4..8].copy_from_slice(&2u32.to_be_bytes());
        fat_univ[8..12].copy_from_slice(&0x0100_0007u32.to_be_bytes());
        fat_univ[28..32].copy_from_slice(&0x0100_000Cu32.to_be_bytes());
        assert!(verify_macho_header_for_arch(&fat_univ, "x86_64").is_ok());
        assert!(verify_macho_header_for_arch(&fat_univ, "aarch64").is_ok());
    }

    #[test]
    fn verify_elf_header_enforces_x64_and_arm64_architecture_safety() {
        let make_elf_hdr = |class: u8, data: u8, machine: u16| -> [u8; 20] {
            let mut h = [0u8; 20];
            h[0..4].copy_from_slice(b"\x7fELF");
            h[4] = class;
            h[5] = data;
            h[18..20].copy_from_slice(&machine.to_le_bytes());
            h
        };

        let x64_hdr = make_elf_hdr(2, 1, 62);
        assert!(verify_elf_header(&x64_hdr, "x86_64").is_ok());
        assert!(verify_elf_header(&x64_hdr, "aarch64").is_err());

        let arm64_hdr = make_elf_hdr(2, 1, 183);
        assert!(verify_elf_header(&arm64_hdr, "aarch64").is_ok());
        assert!(verify_elf_header(&arm64_hdr, "x86_64").is_err());

        // Reject 32-bit, big-endian, non-ELF magic, and truncated headers
        assert!(verify_elf_header(&make_elf_hdr(1, 1, 62), "x86_64").is_err());
        assert!(verify_elf_header(&make_elf_hdr(2, 2, 183), "aarch64").is_err());
        assert!(verify_elf_header(b"MZ\x00\x00\x02\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x3e\x00", "x86_64").is_err());
        assert!(verify_elf_header(b"\x7fELF\x02\x01", "x86_64").is_err());
    }
}
