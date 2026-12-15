//! Cross-platform ChaCha20-Poly1305 AEAD vault for saved `security_pin` at rest (`docs/11` §9.2–9.3).
//!
//! Delegates directly to `kuku_remote::vault` so GUI (`kuku-remote-app`), official `kuku` CLI, and
//! headless `--mcp` share a single authoritative master-key & atomic migration implementation.

pub use kuku_remote::vault::{
    atomic_write_bytes, atomic_write_string, load_or_create_master_key, open_pin, seal_pin,
    with_migrate_lock,
};

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use rand::RngCore;

    use super::*;
    use crate::{SavedHostBookmark, load_bookmarks, save_bookmarks};

    #[cfg(unix)]
    const MASTER_KEY_FILE: &str = ".host_pin_master.key";

    fn unique_test_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "kuku-pin-vault-{tag}-{}-{}",
            std::process::id(),
            rand::rng().next_u64()
        ));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn roundtrip_sealing_and_master_key_permissions() {
        let dir = unique_test_dir("roundtrip");
        let sealed = seal_pin(&dir, "SecRet-PIN-2026").expect("seal pin");
        assert!(sealed.starts_with("enc:v1:"), "expected enc:v1 prefix, got {sealed}");
        assert!(!sealed.contains("SecRet-PIN-2026"));

        let (plain, was_clear) = open_pin(&dir, &sealed).expect("open sealed pin");
        assert_eq!(plain, "SecRet-PIN-2026");
        assert!(!was_clear);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.join(MASTER_KEY_FILE))
                .expect("master key exists")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600, "master key must have 0600 permissions");
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cleartext_hosts_json_migrates_transparently_on_load() {
        let dir = unique_test_dir("migrate");
        let legacy = vec![SavedHostBookmark {
            host_id: "host-a".into(),
            host_name: "Dev Mac".into(),
            addr: "192.168.1.10:17580".into(),
            security_pin: Some("123456".into()),
            host_identity_pubkey_hex: None,
            ..Default::default()
        }];
        fs::write(
            dir.join("hosts.json"),
            serde_json::to_string_pretty(&legacy).unwrap(),
        )
        .unwrap();

        // First load transparently decrypts cleartext and migrates hosts.json on disk to enc:v1:*
        let loaded = load_bookmarks(&dir);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].security_pin.as_deref(), Some("123456"));

        let on_disk_raw = fs::read_to_string(dir.join("hosts.json")).unwrap();
        assert!(
            !on_disk_raw.contains("\"123456\""),
            "migrated hosts.json must not contain cleartext PIN"
        );
        assert!(
            on_disk_raw.contains("enc:v1:"),
            "migrated hosts.json must contain enc:v1 sealed PIN"
        );

        // Reloading after migration returns exact plaintext PIN
        let reloaded = load_bookmarks(&dir);
        assert_eq!(reloaded[0].security_pin.as_deref(), Some("123456"));

        // Saving again keeps it sealed on disk
        save_bookmarks(&dir, &reloaded);
        let resaved_raw = fs::read_to_string(dir.join("hosts.json")).unwrap();
        assert!(resaved_raw.contains("enc:v1:"));
        assert!(!resaved_raw.contains("\"123456\""));

        let _ = fs::remove_dir_all(&dir);
    }
}
