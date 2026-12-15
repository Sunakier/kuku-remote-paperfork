//! Zero-Tauri cross-platform `KuKu Remote` data directory resolution & ChaCha20-Poly1305 AEAD
//! bookmark/PIN vault (`docs/11` §9.2–9.3), shared identically between the desktop/mobile GUI
//! (`kuku-remote-app`) and the official `kuku` CLI (`kuku-cli`).

use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use rand::RngCore;
use serde::{Deserialize, Serialize};

use crate::{
    is_sealed_secret_at_rest, open_secret_at_rest, seal_secret_at_rest, zeroize_bytes,
    zeroize_string,
};

/// RAII wrapper around a fixed-size sensitive byte array that zeroizes on `Drop`.
#[derive(Clone)]
pub struct ZeroizingBytes<const N: usize>([u8; N]);

impl<const N: usize> ZeroizingBytes<N> {
    pub fn new(bytes: [u8; N]) -> Self {
        Self(bytes)
    }

    pub fn zeroed() -> Self {
        Self([0u8; N])
    }

    /// Transfers ownership of the inner array while zeroizing the wrapper buffer.
    pub fn into_inner(mut self) -> [u8; N] {
        let out = self.0;
        zeroize_bytes(&mut self.0);
        std::mem::forget(self);
        out
    }
}

impl<const N: usize> Default for ZeroizingBytes<N> {
    fn default() -> Self {
        Self::zeroed()
    }
}

impl<const N: usize> std::ops::Deref for ZeroizingBytes<N> {
    type Target = [u8; N];
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<const N: usize> std::ops::DerefMut for ZeroizingBytes<N> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<const N: usize> AsRef<[u8]> for ZeroizingBytes<N> {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl<const N: usize> AsMut<[u8]> for ZeroizingBytes<N> {
    fn as_mut(&mut self) -> &mut [u8] {
        &mut self.0
    }
}

impl<const N: usize> From<[u8; N]> for ZeroizingBytes<N> {
    fn from(bytes: [u8; N]) -> Self {
        Self(bytes)
    }
}

impl<const N: usize> Drop for ZeroizingBytes<N> {
    fn drop(&mut self) {
        zeroize_bytes(&mut self.0);
    }
}

impl<const N: usize> std::fmt::Debug for ZeroizingBytes<N> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ZeroizingBytes<{N}>([REDACTED])")
    }
}

/// RAII wrapper around a `Vec<u8>` that zeroizes its contents and spare capacity on `Drop`.
#[derive(Clone, Default)]
pub struct ZeroizingVec(Vec<u8>);

impl ZeroizingVec {
    pub fn new(vec: Vec<u8>) -> Self {
        Self(vec)
    }

    pub fn with_capacity(cap: usize) -> Self {
        Self(Vec::with_capacity(cap))
    }

    /// Transfers ownership of the inner `Vec<u8>` without zeroizing it.
    pub fn into_inner(mut self) -> Vec<u8> {
        let out = std::mem::take(&mut self.0);
        std::mem::forget(self);
        out
    }
}

impl std::ops::Deref for ZeroizingVec {
    type Target = Vec<u8>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for ZeroizingVec {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AsRef<[u8]> for ZeroizingVec {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl AsMut<[u8]> for ZeroizingVec {
    fn as_mut(&mut self) -> &mut [u8] {
        &mut self.0
    }
}

impl From<Vec<u8>> for ZeroizingVec {
    fn from(vec: Vec<u8>) -> Self {
        Self(vec)
    }
}

impl Drop for ZeroizingVec {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        zeroize_bytes(&mut self.0);
        self.0.zeroize();
    }
}

impl std::fmt::Debug for ZeroizingVec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ZeroizingVec([REDACTED; {}])", self.0.len())
    }
}

/// RAII wrapper around a `String` that zeroizes its contents on `Drop`.
#[derive(Clone, Default)]
pub struct ZeroizingString(String);

impl ZeroizingString {
    pub fn new(s: String) -> Self {
        Self(s)
    }

    pub fn into_inner(mut self) -> String {
        let out = std::mem::take(&mut self.0);
        std::mem::forget(self);
        out
    }
}

impl std::ops::Deref for ZeroizingString {
    type Target = String;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for ZeroizingString {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AsRef<str> for ZeroizingString {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<String> for ZeroizingString {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl Drop for ZeroizingString {
    fn drop(&mut self) {
        zeroize_string(&mut self.0);
    }
}

impl std::fmt::Debug for ZeroizingString {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ZeroizingString([REDACTED; {}])", self.0.len())
    }
}

const MASTER_KEY_FILE: &str = ".host_pin_master.key";
const MIGRATE_LOCK_FILE: &str = ".migrate.lock";
const MCP_POLICY_FILE: &str = "mcp_policy.json";
const NETWORK_PROXY_FILE: &str = "network_proxy.json";

fn default_policy_true() -> bool {
    true
}

/// Machine-local MCP gateway & human emergency-pause policy persisted at `<data_dir>/mcp_policy.json` (`0600`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedMcpLocalPolicy {
    #[serde(default = "default_policy_true")]
    pub gateway_enabled: bool,
    #[serde(default = "default_policy_true")]
    pub allow_agent_operate: bool,
    #[serde(default)]
    pub global_paused: bool,
}

impl Default for PersistedMcpLocalPolicy {
    fn default() -> Self {
        Self {
            gateway_enabled: true,
            allow_agent_operate: true,
            global_paused: false,
        }
    }
}

/// Loads `<data_dir>/mcp_policy.json`, falling back to safe defaults when absent or unreadable.
pub fn load_mcp_local_policy(data_dir: &Path) -> PersistedMcpLocalPolicy {
    if data_dir.as_os_str().is_empty() {
        return PersistedMcpLocalPolicy::default();
    }
    fs::read_to_string(data_dir.join(MCP_POLICY_FILE))
        .ok()
        .and_then(|s| serde_json::from_str::<PersistedMcpLocalPolicy>(&s).ok())
        .unwrap_or_default()
}

/// Atomically persists `<data_dir>/mcp_policy.json` with `0600` owner-only permissions.
pub fn save_mcp_local_policy(
    data_dir: &Path,
    policy: &PersistedMcpLocalPolicy,
) -> Result<(), String> {
    if data_dir.as_os_str().is_empty() {
        return Err("MCP policy data_dir is unavailable".into());
    }
    let json = serde_json::to_string_pretty(policy)
        .map_err(|e| format!("failed to serialize mcp_policy.json: {e}"))?;
    atomic_write_string(&data_dir.join(MCP_POLICY_FILE), &json)
}

/// Reads at most the trailing `128 KiB` of `<data_dir>/mcp_audit.jsonl` via `SeekFrom::End`
/// and returns up to `limit` (`1..=200`) most-recent JSON records in reverse chronological order.
pub fn read_mcp_audit_tail(data_dir: &Path, limit: usize) -> Vec<serde_json::Value> {
    if data_dir.as_os_str().is_empty() {
        return Vec::new();
    }
    let max_lines = limit.clamp(1, 200);
    let path = data_dir.join("mcp_audit.jsonl");
    let Ok(mut file) = fs::File::open(&path) else {
        return Vec::new();
    };
    let Ok(file_len) = file.metadata().map(|m| m.len()) else {
        return Vec::new();
    };
    if file_len == 0 {
        return Vec::new();
    }
    const MAX_TAIL_BYTES: u64 = 128 * 1024;
    let seeked_mid_file = file_len > MAX_TAIL_BYTES;
    if seeked_mid_file {
        let offset = file_len - MAX_TAIL_BYTES;
        if file.seek(SeekFrom::End(-(MAX_TAIL_BYTES as i64))).is_err()
            && file.seek(SeekFrom::Start(offset)).is_err()
        {
            return Vec::new();
        }
    }
    let mut buf = Vec::with_capacity(file_len.min(MAX_TAIL_BYTES) as usize);
    if (&mut file).take(MAX_TAIL_BYTES).read_to_end(&mut buf).is_err() {
        return Vec::new();
    }
    let slice = if seeked_mid_file {
        match buf.iter().position(|&b| b == b'\n') {
            Some(pos) => &buf[pos + 1..],
            None => return Vec::new(),
        }
    } else {
        &buf[..]
    };
    let raw = String::from_utf8_lossy(slice);
    let lines: Vec<&str> = raw.lines().filter(|l| !l.trim().is_empty()).collect();
    let start = lines.len().saturating_sub(max_lines);
    lines[start..]
        .iter()
        .rev()
        .map(|line| {
            serde_json::from_str::<serde_json::Value>(line)
                .unwrap_or_else(|_| serde_json::json!({ "raw": line }))
        })
        .collect()
}

/// Saved host connection bookmark stored in `<remote_data_dir>/hosts.json` with AEAD-sealed PIN.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedHostBookmark {
    pub host_id: String,
    pub host_name: String,
    pub addr: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub security_pin: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_identity_pubkey_hex: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer_code: Option<String>,
    #[serde(default)]
    pub updated_at_ms: u64,
}

/// Normalizes `bm.peer_code` when present, or backfills it deterministically from `bm.host_id`
/// whenever `host_id` is a persistent device ID (not empty and not `"direct-*"` / `"peer-*"`).
pub fn backfill_saved_host_bookmark_peer_code(bm: &mut SavedHostBookmark) {
    if let Some(raw) = bm.peer_code.as_deref() {
        let clean = kuku_proto::normalize_peer_code(raw);
        if !clean.is_empty() {
            bm.peer_code = Some(clean);
            return;
        }
        bm.peer_code = None;
    }
    let hid = bm.host_id.trim();
    if !hid.is_empty() && !hid.starts_with("direct-") && !hid.starts_with("peer-") {
        let derived = kuku_proto::derive_peer_code(hid);
        if !derived.is_empty() {
            bm.peer_code = Some(derived);
        }
    }
}

/// Resolves the canonical `KuKu Remote` local data directory across macOS, Windows, and Linux,
/// honoring USB Portable Mode discovery (`docs/22` §3.1) before standard OS directories.
pub fn resolve_remote_data_dir() -> PathBuf {
    crate::portable::resolve_remote_data_dir()
}

/// Best-effort page-locking for sensitive RAM buffers (`VMK`, `SyncDEK`, `access_token`).
pub fn mlock_bytes(buf: &[u8]) {
    if buf.is_empty() {
        return;
    }
    #[cfg(unix)]
    unsafe {
        let _ = libc::mlock(buf.as_ptr().cast::<libc::c_void>(), buf.len());
    }
    #[cfg(target_os = "windows")]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn VirtualLock(lp_address: *const std::ffi::c_void, dw_size: usize) -> i32;
        }
        unsafe {
            let _ = VirtualLock(buf.as_ptr().cast::<std::ffi::c_void>(), buf.len());
        }
    }
    #[cfg(not(any(unix, target_os = "windows")))]
    {
        let _ = buf;
    }
}

/// Releases a prior best-effort page lock before dropping/zeroizing.
pub fn munlock_bytes(buf: &[u8]) {
    if buf.is_empty() {
        return;
    }
    #[cfg(unix)]
    unsafe {
        let _ = libc::munlock(buf.as_ptr().cast::<libc::c_void>(), buf.len());
    }
    #[cfg(target_os = "windows")]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn VirtualUnlock(lp_address: *const std::ffi::c_void, dw_size: usize) -> i32;
        }
        unsafe {
            let _ = VirtualUnlock(buf.as_ptr().cast::<std::ffi::c_void>(), buf.len());
        }
    }
    #[cfg(not(any(unix, target_os = "windows")))]
    {
        let _ = buf;
    }
}

fn master_key_path(data_dir: &Path) -> PathBuf {
    data_dir.join(MASTER_KEY_FILE)
}

#[cfg(unix)]
fn set_owner_only_perms(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn set_owner_only_perms(_path: &Path) {}

/// Writes `bytes` atomically to `path` via a sibling temp file + rename, applying `0600` on Unix.
pub fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if crate::portable::is_read_only_portable() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create parent directory {}: {e}", parent.display()))?;
    }
    let tmp_name = format!(
        ".{}.tmp.{}.{}",
        path.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("kuku_vault"),
        std::process::id(),
        rand::rng().next_u64()
    );
    let tmp_path = path.with_file_name(tmp_name);

    #[cfg(unix)]
    let mut file = {
        use std::os::unix::fs::OpenOptionsExt;
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp_path)
            .map_err(|e| format!("failed to create temp file {}: {e}", tmp_path.display()))?
    };

    #[cfg(not(unix))]
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp_path)
        .map_err(|e| format!("failed to create temp file {}: {e}", tmp_path.display()))?;

    if let Err(e) = file.write_all(bytes).and_then(|()| file.sync_all()) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("failed to write temp file {}: {e}", tmp_path.display()));
    }
    drop(file);
    set_owner_only_perms(&tmp_path);

    let backoffs_ms = [15u64, 30, 60];
    let mut last_err = String::new();
    for delay_ms in backoffs_ms {
        match fs::rename(&tmp_path, path) {
            Ok(()) => {
                set_owner_only_perms(path);
                return Ok(());
            }
            Err(e) => {
                last_err = e.to_string();
                std::thread::sleep(Duration::from_millis(delay_ms));
            }
        }
    }
    let _ = fs::remove_file(&tmp_path);
    Err(format!("failed to replace {}: {last_err}", path.display()))
}

/// Writes UTF-8 JSON/text atomically to `path`.
pub fn atomic_write_string(path: &Path, content: &str) -> Result<(), String> {
    atomic_write_bytes(path, content.as_bytes())
}

fn try_read_existing_master_key(path: &Path) -> Option<[u8; 32]> {
    let mut raw = fs::read(path).ok()?;
    if raw.len() == 32 {
        let mut key = [0u8; 32];
        key.copy_from_slice(&raw);
        zeroize_bytes(&mut raw);
        set_owner_only_perms(path);
        return Some(key);
    }
    let parsed = if let Ok(text) = std::str::from_utf8(&raw)
        && let Ok(mut decoded) = kuku_proto::hex_decode_vec(text.trim())
    {
        let key_opt = if decoded.len() == 32 {
            let mut key = [0u8; 32];
            key.copy_from_slice(&decoded);
            set_owner_only_perms(path);
            Some(key)
        } else {
            None
        };
        zeroize_bytes(&mut decoded);
        key_opt
    } else {
        None
    };
    zeroize_bytes(&mut raw);
    parsed
}

/// Loads `<data_dir>/.host_pin_master.key` or creates a fresh 32-byte key with `0600` permissions,
/// serialized under `.migrate.lock` with a re-read check so concurrent processes never clobber it.
pub fn load_or_create_master_key(data_dir: &Path) -> Result<[u8; 32], String> {
    if crate::portable::is_portable_mode() {
        return Err("Portable mode forbids .host_pin_master.key".into());
    }
    let _ = fs::create_dir_all(data_dir);
    let path = master_key_path(data_dir);
    if let Some(key) = try_read_existing_master_key(&path) {
        return Ok(key);
    }

    with_migrate_lock(data_dir, || {
        if let Some(key) = try_read_existing_master_key(&path) {
            return Ok(key);
        }
        let mut key = ZeroizingBytes::<32>::zeroed();
        rand::rng().fill_bytes(&mut *key);
        atomic_write_bytes(&path, key.as_ref())?;
        Ok(key.into_inner())
    })
}

/// Seals `pin` into `"enc:v1:<hex_nonce>:<hex_ct>"` using the machine-local master key.
pub fn seal_pin(data_dir: &Path, pin: &str) -> Result<String, String> {
    let trimmed = pin.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if is_sealed_secret_at_rest(trimmed) {
        return Ok(trimmed.to_owned());
    }
    let mut key = load_or_create_master_key(data_dir)?;
    let res = seal_secret_at_rest(&key, trimmed);
    zeroize_bytes(&mut key);
    res
}

/// Opens a stored PIN value. Returns `(plaintext, was_cleartext)`.
pub fn open_pin(data_dir: &Path, stored: &str) -> Result<(String, bool), String> {
    let trimmed = stored.trim();
    if trimmed.is_empty() {
        return Ok((String::new(), false));
    }
    if !is_sealed_secret_at_rest(trimmed) {
        return Ok((trimmed.to_owned(), true));
    }
    let mut key = load_or_create_master_key(data_dir)?;
    let res = open_secret_at_rest(&key, trimmed);
    zeroize_bytes(&mut key);
    res.map(|plain| (plain, false))
}

struct MigrateLockGuard {
    path: PathBuf,
}

impl Drop for MigrateLockGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(unix)]
fn is_unix_lock_pid_dead(lock_path: &Path) -> bool {
    let Ok(raw) = fs::read_to_string(lock_path) else {
        return false;
    };
    let Some(pid_str) = raw.lines().find_map(|l| l.trim().strip_prefix("pid=")) else {
        return false;
    };
    let Ok(pid) = pid_str.trim().parse::<libc::pid_t>() else {
        return false;
    };
    if pid <= 0 {
        return false;
    }
    let rc = unsafe { libc::kill(pid, 0) };
    if rc == 0 {
        return false;
    }
    std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
}

/// Runs `f` while holding `<data_dir>/.migrate.lock` (stale locks from dead PIDs or older than 30s are cleared).
pub fn with_migrate_lock<F, R>(data_dir: &Path, f: F) -> R
where
    F: FnOnce() -> R,
{
    if crate::portable::is_read_only_portable() {
        return f();
    }
    let _ = fs::create_dir_all(data_dir);
    let lock_path = data_dir.join(MIGRATE_LOCK_FILE);
    let mut guard: Option<MigrateLockGuard> = None;

    for attempt in 0..20 {
        #[cfg(unix)]
        let open_res = {
            use std::os::unix::fs::OpenOptionsExt;
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&lock_path)
        };
        #[cfg(not(unix))]
        let open_res = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock_path);

        match open_res {
            Ok(mut f_lock) => {
                let _ = writeln!(f_lock, "pid={}", std::process::id());
                set_owner_only_perms(&lock_path);
                guard = Some(MigrateLockGuard {
                    path: lock_path.clone(),
                });
                break;
            }
            Err(_) => {
                #[cfg(unix)]
                if is_unix_lock_pid_dead(&lock_path) {
                    let _ = fs::remove_file(&lock_path);
                    continue;
                }
                if let Ok(meta) = fs::metadata(&lock_path)
                    && let Ok(modified) = meta.modified()
                    && SystemTime::now()
                        .duration_since(modified)
                        .unwrap_or_default()
                        > Duration::from_secs(30)
                {
                    let _ = fs::remove_file(&lock_path);
                    continue;
                }
                if attempt < 19 {
                    std::thread::sleep(Duration::from_millis(15));
                }
            }
        }
    }

    let result = f();
    drop(guard);
    result
}

/// Loads and unseals `<data_dir>/hosts.json`, migrating any legacy cleartext PINs atomically.
pub fn load_saved_host_bookmarks(data_dir: &Path) -> Vec<SavedHostBookmark> {
    let mut list: Vec<SavedHostBookmark> = fs::read_to_string(data_dir.join("hosts.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let mut needs_migration = false;
    for bm in &mut list {
        backfill_saved_host_bookmark_peer_code(bm);
        if let Some(raw_pin) = bm.security_pin.as_deref() {
            let trimmed = raw_pin.trim();
            if trimmed.is_empty() {
                bm.security_pin = None;
                continue;
            }
            match open_pin(data_dir, trimmed) {
                Ok((plain, was_cleartext)) => {
                    if was_cleartext {
                        needs_migration = true;
                    }
                    bm.security_pin = if plain.is_empty() { None } else { Some(plain) };
                }
                Err(err) => {
                    tracing::warn!(
                        host_id = %bm.host_id,
                        error = %err,
                        "failed to decrypt saved host PIN; clearing unreadable entry"
                    );
                    bm.security_pin = None;
                }
            }
        }
    }
    if needs_migration {
        let snapshot = list.clone();
        with_migrate_lock(data_dir, || {
            let _ = save_saved_host_bookmarks(data_dir, &snapshot);
        });
    }
    list
}

/// Seals all non-empty PINs and writes `<data_dir>/hosts.json` atomically.
/// Fails closed if sealing any PIN fails, never persisting cleartext `security_pin`.
pub fn save_saved_host_bookmarks(data_dir: &Path, list: &[SavedHostBookmark]) -> Result<(), String> {
    let mut sealed_list = Vec::with_capacity(list.len());
    for bm in list {
        let mut copy = bm.clone();
        backfill_saved_host_bookmark_peer_code(&mut copy);
        if let Some(raw_pin) = copy.security_pin.as_deref() {
            let trimmed = raw_pin.trim();
            if trimmed.is_empty() {
                copy.security_pin = None;
            } else {
                let sealed = seal_pin(data_dir, trimmed)?;
                copy.security_pin = Some(sealed);
            }
        }
        sealed_list.push(copy);
    }
    let json = serde_json::to_string_pretty(&sealed_list)
        .map_err(|e| format!("failed to serialize hosts.json: {e}"))?;
    atomic_write_string(&data_dir.join("hosts.json"), &json)
}

/// Loads `<data_dir>/network_proxy.json`, transparently unsealing any AEAD-protected
/// `customUrl` in memory (and auto-migrating plaintext entries on disk).
pub fn load_network_proxy_settings(
    data_dir: &Path,
) -> crate::system_proxy::NetworkProxySettings {
    if data_dir.as_os_str().is_empty() {
        return crate::system_proxy::NetworkProxySettings::default();
    }
    let Ok(raw) = fs::read_to_string(data_dir.join(NETWORK_PROXY_FILE)) else {
        return crate::system_proxy::NetworkProxySettings::default();
    };
    let Ok(mut parsed) =
        serde_json::from_str::<crate::system_proxy::NetworkProxySettings>(&raw)
    else {
        return crate::system_proxy::NetworkProxySettings::default();
    };

    let trimmed = parsed.custom_url.trim().to_owned();
    if trimmed.is_empty() {
        parsed.custom_url.clear();
        return parsed;
    }

    match open_pin(data_dir, &trimmed) {
        Ok((plain, was_cleartext)) => {
            parsed.custom_url = plain;
            if was_cleartext {
                let snapshot = parsed.clone();
                with_migrate_lock(data_dir, || {
                    let _ = save_network_proxy_settings(data_dir, &snapshot);
                });
            }
        }
        Err(err) => {
            tracing::warn!(
                error = %err,
                "failed to decrypt saved custom network proxy URL; clearing unreadable entry"
            );
            parsed.custom_url.clear();
        }
    }
    parsed
}

/// Seals any non-empty `customUrl` via ChaCha20-Poly1305 AEAD (`enc:v1:...`) and atomically
/// persists `<data_dir>/network_proxy.json` with `0600` owner-only permissions on Unix.
pub fn save_network_proxy_settings(
    data_dir: &Path,
    settings: &crate::system_proxy::NetworkProxySettings,
) -> Result<(), String> {
    if data_dir.as_os_str().is_empty() {
        return Err("network proxy data_dir is unavailable".into());
    }
    let mut to_store = settings.clone();
    let trimmed = to_store.custom_url.trim().to_owned();
    if trimmed.is_empty() {
        to_store.custom_url.clear();
    } else {
        to_store.custom_url = seal_pin(data_dir, &trimmed)?;
    }
    let json = serde_json::to_string_pretty(&to_store)
        .map_err(|e| format!("failed to serialize network_proxy.json: {e}"))?;
    atomic_write_string(&data_dir.join(NETWORK_PROXY_FILE), &json)
}

#[cfg(test)]
mod network_proxy_vault_tests {
    use super::*;
    use crate::system_proxy::{NetworkProxyMode, NetworkProxySettings};

    #[test]
    fn network_proxy_settings_seals_custom_url_at_rest_and_migrates_plaintext() {
        let dir = std::env::temp_dir().join(format!(
            "kuku-vault-proxy-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&dir).unwrap();

        // Missing file returns defaults.
        assert_eq!(
            load_network_proxy_settings(&dir),
            NetworkProxySettings::default()
        );

        let settings = NetworkProxySettings {
            mode: NetworkProxyMode::Custom,
            custom_url: "http://alice:TopSecretPass@127.0.0.1:7890".into(),
            control_plane_only: true,
            bypass_hosts: "localhost,*.internal".into(),
        };
        save_network_proxy_settings(&dir, &settings).unwrap();

        let raw_on_disk = fs::read_to_string(dir.join(NETWORK_PROXY_FILE)).unwrap();
        assert!(
            raw_on_disk.contains("enc:v1:"),
            "customUrl must be AEAD-sealed on disk"
        );
        assert!(
            !raw_on_disk.contains("TopSecretPass"),
            "proxy password must NEVER be stored in cleartext"
        );

        let loaded = load_network_proxy_settings(&dir);
        assert_eq!(loaded, settings);

        // Plaintext migration: writing raw plaintext JSON is accepted on load and sealed on disk.
        let plain_json = r#"{"mode":"custom","customUrl":"http://bob:Plain123@127.0.0.1:8888","controlPlaneOnly":false,"bypassHosts":""}"#;
        fs::write(dir.join(NETWORK_PROXY_FILE), plain_json).unwrap();
        let migrated = load_network_proxy_settings(&dir);
        assert_eq!(migrated.mode, NetworkProxyMode::Custom);
        assert_eq!(migrated.custom_url, "http://bob:Plain123@127.0.0.1:8888");
        assert!(!migrated.control_plane_only);

        let migrated_on_disk = fs::read_to_string(dir.join(NETWORK_PROXY_FILE)).unwrap();
        assert!(migrated_on_disk.contains("enc:v1:"));
        assert!(!migrated_on_disk.contains("Plain123"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn zeroizing_wrappers_and_fail_closed_bookmarks_work() {
        {
            let mut b = ZeroizingBytes::new([0xAAu8; 16]);
            assert_eq!(b.len(), 16);
            assert_eq!(b[0], 0xAA);
            b[1] = 0xBB;
            assert_eq!(b.into_inner()[1], 0xBB);
        }
        let v = ZeroizingVec::new(vec![1, 2, 3, 4]);
        assert_eq!(&*v, &[1, 2, 3, 4]);
        let inner = v.into_inner();
        assert_eq!(inner, vec![1, 2, 3, 4]);

        let s = ZeroizingString::new("secret-pin".to_owned());
        assert_eq!(&*s, "secret-pin");
        drop(s);

        // Fail closed: if `.host_pin_master.key` cannot be read/created (e.g. blocked by a directory),
        // `save_saved_host_bookmarks` MUST return Err and MUST NOT write plaintext `security_pin`!
        let dir = std::env::temp_dir().join(format!(
            "kuku-vault-failclosed-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(dir.join(MASTER_KEY_FILE)).unwrap();
        let res = save_saved_host_bookmarks(
            &dir,
            &[SavedHostBookmark {
                host_id: "h1".into(),
                host_name: "Host".into(),
                addr: "127.0.0.1:17580".into(),
                security_pin: Some("123456".into()),
                host_identity_pubkey_hex: None,
                ..Default::default()
            }],
        );
        assert!(res.is_err());
        assert!(!dir.join("hosts.json").exists());

        #[cfg(unix)]
        {
            // Stale dead PID lock file must be cleared automatically
            let lock_path = dir.join(MIGRATE_LOCK_FILE);
            fs::write(&lock_path, "pid=99999999\n").unwrap();
            let ran = with_migrate_lock(&dir, || 42usize);
            assert_eq!(ran, 42);
            assert!(!lock_path.exists());
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn saved_host_bookmark_legacy_json_deserializes_and_backfills_peer_code() {
        let dir = std::env::temp_dir().join(format!(
            "kuku-vault-bookmark-backfill-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&dir).unwrap();

        let legacy_json = r#"[
            {"host_id":"device-abc-123","host_name":"Studio Mac","addr":"10.0.1.5:17580"},
            {"host_id":"direct-192.168.1.9:17580","host_name":"192.168.1.9:17580","addr":"192.168.1.9:17580"},
            {"host_id":"peer-999888777","host_name":"Legacy Peer","addr":"peer:999888777"}
        ]"#;
        fs::write(dir.join("hosts.json"), legacy_json).unwrap();

        let loaded = load_saved_host_bookmarks(&dir);
        assert_eq!(loaded.len(), 3);
        assert_eq!(
            loaded[0].peer_code.as_deref(),
            Some(kuku_proto::derive_peer_code("device-abc-123").as_str())
        );
        assert_eq!(loaded[0].updated_at_ms, 0);
        assert_eq!(loaded[1].peer_code, None);
        assert_eq!(loaded[2].peer_code, None);

        let mut to_save = loaded.clone();
        to_save[0].updated_at_ms = 1_770_000_000_123;
        to_save[0].peer_code = None; // verify save_saved_host_bookmarks also backfills
        save_saved_host_bookmarks(&dir, &to_save).unwrap();

        let reloaded = load_saved_host_bookmarks(&dir);
        assert_eq!(
            reloaded[0].peer_code.as_deref(),
            Some(kuku_proto::derive_peer_code("device-abc-123").as_str())
        );
        assert_eq!(reloaded[0].updated_at_ms, 1_770_000_000_123);

        let _ = fs::remove_dir_all(&dir);
    }
}
