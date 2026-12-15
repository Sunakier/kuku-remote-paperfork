//! Pure-Rust software PIV keyslot/container cryptography (`KKV1` `vault.enc`, `KKPB1` bootstrap
//! envelope sealing, P-256 ECDH / Argon2id key wrapping, and `PivSlot` identifiers) shared
//! unconditionally by `sync` (including mobile `--no-default-features`) and `piv` (`docs/22`).

use std::collections::BTreeMap;
use std::fmt;
use std::io::{Read, Write};

use argon2::{Algorithm, Argon2, Params, Version};
use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use kuku_proto::{
    DeviceMeshLease, SyncKeyslotEntry, SyncKeyslotKind, SyncPrefsV2Payload, hex_decode_vec,
    hex_encode,
};
use rand::RngCore;
use ring::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, Nonce, UnboundKey};
use ring::agreement::{ECDH_P256, EphemeralPrivateKey, UnparsedPublicKey, agree_ephemeral};
use ring::hkdf::{HKDF_SHA256, KeyType, Salt};
use ring::rand::SystemRandom;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::StandbySelfHostedConfig;
use crate::vault::{SavedHostBookmark, ZeroizingBytes, ZeroizingVec};

pub const VAULT_MAGIC: &[u8; 4] = b"KKV1";
#[cfg(feature = "piv")]
pub const BOOTSTRAP_MAGIC: &[u8; 5] = b"KKPB1";
#[cfg(feature = "piv")]
pub const MAX_BOOTSTRAP_BYTES: usize = 1536;
pub const MAX_DECOMPRESSED_VAULT_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PivSlot {
    Slot9A,
    Slot9C,
    Slot9D,
    Slot82,
    Slot83,
    Slot84,
    Slot85,
}

impl PivSlot {
    pub fn key_ref(self) -> u8 {
        match self {
            Self::Slot9A => 0x9A,
            Self::Slot9C => 0x9C,
            Self::Slot9D => 0x9D,
            Self::Slot82 => 0x82,
            Self::Slot83 => 0x83,
            Self::Slot84 => 0x84,
            Self::Slot85 => 0x85,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Slot9A => "9A",
            Self::Slot9C => "9C",
            Self::Slot9D => "9D",
            Self::Slot82 => "82",
            Self::Slot83 => "83",
            Self::Slot84 => "84",
            Self::Slot85 => "85",
        }
    }

    pub fn parse_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "9A" => Some(Self::Slot9A),
            "9C" => Some(Self::Slot9C),
            "9D" => Some(Self::Slot9D),
            "82" => Some(Self::Slot82),
            "83" => Some(Self::Slot83),
            "84" => Some(Self::Slot84),
            "85" => Some(Self::Slot85),
            _ => None,
        }
    }

    pub fn cert_object_id(self) -> [u8; 3] {
        match self {
            Self::Slot9A => [0x5F, 0xC1, 0x05],
            Self::Slot9C => [0x5F, 0xC1, 0x0A],
            Self::Slot9D => [0x5F, 0xC1, 0x0B],
            Self::Slot82 => [0x5F, 0xC1, 0x0D],
            Self::Slot83 => [0x5F, 0xC1, 0x0E],
            Self::Slot84 => [0x5F, 0xC1, 0x0F],
            Self::Slot85 => [0x5F, 0xC1, 0x10],
        }
    }
}

impl fmt::Display for PivSlot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

struct Hkdf32;
impl KeyType for Hkdf32 {
    fn len(&self) -> usize {
        32
    }
}

pub(crate) fn aead_seal_with_key(
    key_32: &[u8; 32],
    aad: &[u8],
    plaintext: &[u8],
) -> Result<([u8; 12], Vec<u8>), String> {
    let mut nonce_bytes = [0u8; 12];
    rand::rng().fill_bytes(&mut nonce_bytes);
    let unbound = UnboundKey::new(&CHACHA20_POLY1305, key_32)
        .map_err(|_| "invalid ChaCha20-Poly1305 key".to_owned())?;
    let key = LessSafeKey::new(unbound);
    let mut buf = ZeroizingVec::new(plaintext.to_vec());
    key.seal_in_place_append_tag(
        Nonce::assume_unique_for_key(nonce_bytes),
        Aad::from(aad),
        &mut *buf,
    )
    .map_err(|_| "ChaCha20-Poly1305 seal failed".to_owned())?;
    Ok((nonce_bytes, buf.into_inner()))
}

pub(crate) fn aead_open_with_key(
    key_32: &[u8; 32],
    aad: &[u8],
    nonce_bytes: &[u8; 12],
    ciphertext_and_tag: &[u8],
) -> Result<ZeroizingVec, String> {
    let unbound = UnboundKey::new(&CHACHA20_POLY1305, key_32)
        .map_err(|_| "invalid ChaCha20-Poly1305 key".to_owned())?;
    let key = LessSafeKey::new(unbound);
    let mut buf = ZeroizingVec::new(ciphertext_and_tag.to_vec());
    let plain_len = key
        .open_in_place(
            Nonce::assume_unique_for_key(*nonce_bytes),
            Aad::from(aad),
            &mut buf,
        )
        .map_err(|_| "ChaCha20-Poly1305 authentication failed".to_owned())?
        .len();
    buf.truncate(plain_len);
    Ok(buf)
}

pub(crate) fn hkdf_derive_32(
    ikm: &[u8],
    salt: &[u8],
    info: &[u8],
) -> Result<ZeroizingBytes<32>, String> {
    let s = Salt::new(HKDF_SHA256, salt);
    let prk = s.extract(ikm);
    let info_slice = [info];
    let okm = prk
        .expand(&info_slice, Hkdf32)
        .map_err(|_| "HKDF expand failed".to_owned())?;
    let mut out = ZeroizingBytes::<32>::zeroed();
    okm.fill(&mut *out)
        .map_err(|_| "HKDF fill failed".to_owned())?;
    Ok(out)
}

pub(crate) fn parse_enc_v1(wrapped: &str) -> Result<([u8; 12], Vec<u8>), String> {
    let rest = wrapped
        .trim()
        .strip_prefix("enc:v1:")
        .ok_or_else(|| "missing enc:v1 prefix".to_owned())?;
    let (nonce_hex, ct_hex) = rest
        .split_once(':')
        .ok_or_else(|| "malformed enc:v1 ciphertext".to_owned())?;
    let nonce_vec = hex_decode_vec(nonce_hex).map_err(|e| format!("invalid nonce hex: {e}"))?;
    if nonce_vec.len() != 12 {
        return Err("nonce must be 12 bytes".into());
    }
    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&nonce_vec);
    let ct = hex_decode_vec(ct_hex).map_err(|e| format!("invalid ct hex: {e}"))?;
    Ok((nonce, ct))
}

pub fn wrap_32_hex_key_piv_p256(
    km_pubkey_sec1: &[u8],
    context_info: &str,
    target_key_32: &[u8; 32],
) -> Result<(String, String), String> {
    if km_pubkey_sec1.len() != 65 || km_pubkey_sec1[0] != 0x04 {
        return Err("PIV 9D/83 public key must be 65-byte SEC1 uncompressed point".into());
    }
    let rng = SystemRandom::new();
    let epk = EphemeralPrivateKey::generate(&ECDH_P256, &rng)
        .map_err(|_| "failed to generate ephemeral P-256 key".to_owned())?;
    let epk_pub = epk
        .compute_public_key()
        .map_err(|_| "failed to compute ephemeral P-256 public key".to_owned())?;
    let epk_pub_hex = hex_encode(epk_pub.as_ref());
    let peer = UnparsedPublicKey::new(&ECDH_P256, km_pubkey_sec1);
    let kek = agree_ephemeral(epk, &peer, |shared| {
        hkdf_derive_32(shared, epk_pub.as_ref(), context_info.as_bytes())
    })
    .map_err(|_| "P-256 ECDH key wrap failed".to_owned())??;

    let (nonce, ct) = aead_seal_with_key(&kek, context_info.as_bytes(), target_key_32)?;
    let wrapped = format!("enc:v1:{}:{}", hex_encode(&nonce), hex_encode(&ct));
    Ok((epk_pub_hex, wrapped))
}

pub fn wrap_32_key_argon2id(
    passphrase: &str,
    context_info: &str,
    target_key_32: &[u8; 32],
) -> Result<(u32, u32, u32, String, String), String> {
    let trimmed = passphrase.trim();
    if trimmed.len() < 6 {
        return Err("同步恢复口令长度至少 6 位".into());
    }
    let mut salt = [0u8; 16];
    rand::rng().fill_bytes(&mut salt);
    let (m_kib, t, p) = (65_536u32, 3u32, 1u32);
    let kek = derive_argon2id_key(trimmed, &salt, m_kib, t, p)?;
    let (nonce, ct) = aead_seal_with_key(&kek, context_info.as_bytes(), target_key_32)?;
    let wrapped = format!("enc:v1:{}:{}", hex_encode(&nonce), hex_encode(&ct));
    Ok((m_kib, t, p, hex_encode(&salt), wrapped))
}

pub fn unwrap_32_key_argon2id(
    passphrase: &str,
    context_info: &str,
    salt_hex: &str,
    m_kib: u32,
    t: u32,
    p: u32,
    wrapped: &str,
) -> Result<[u8; 32], String> {
    let trimmed = passphrase.trim();
    if trimmed.is_empty() {
        return Err("同步恢复口令不能为空".into());
    }
    let salt = hex_decode_vec(salt_hex.trim())
        .map_err(|e| format!("invalid argon2 salt hex: {e}"))?;
    let kek = derive_argon2id_key(trimmed, &salt, m_kib, t, p)?;
    let (nonce, ct) = parse_enc_v1(wrapped)?;
    let plain = aead_open_with_key(&kek, context_info.as_bytes(), &nonce, &ct)?;
    if plain.len() != 32 {
        return Err("unwrapped Argon2id key is not 32 bytes".into());
    }
    let mut out = ZeroizingBytes::<32>::zeroed();
    out.copy_from_slice(&plain);
    Ok(out.into_inner())
}

fn derive_argon2id_key(
    passphrase: &str,
    salt: &[u8],
    m_kib: u32,
    t: u32,
    p: u32,
) -> Result<ZeroizingBytes<32>, String> {
    let params = Params::new(m_kib.clamp(1024, 262_144), t.clamp(1, 10), p.clamp(1, 8), Some(32))
        .map_err(|e| format!("invalid Argon2id params: {e}"))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut out = ZeroizingBytes::<32>::zeroed();
    argon2
        .hash_password_into(passphrase.as_bytes(), salt, &mut *out)
        .map_err(|e| format!("Argon2id key derivation failed: {e}"))?;
    Ok(out)
}

// ============================================================================
// Portable Vault Container (`vault.enc`, `KKV1`)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortableVaultHeader {
    pub vault_id: String,
    pub revision: u64,
    pub cipher: String,
    pub keyslots: Vec<SyncKeyslotEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PortableVaultPayload {
    #[serde(default)]
    pub bookmarks: Vec<SavedHostBookmark>,
    #[serde(default)]
    pub self_hosted_relays: Vec<kuku_proto::SelfHostedRelayNode>,
    #[serde(default)]
    pub standby_self_hosted: Option<StandbySelfHostedConfig>,
    #[serde(default)]
    pub network_proxy: crate::system_proxy::NetworkProxySettings,
    #[serde(default)]
    pub port_mapping_rules_json: Option<String>,
    #[serde(default)]
    pub ui_preferences_json: Option<String>,
    #[serde(default)]
    pub cached_lease: Option<DeviceMeshLease>,
    #[serde(default)]
    pub cloud_base_url: Option<String>,
    #[serde(default)]
    pub prefs_v2: SyncPrefsV2Payload,
    #[serde(default)]
    pub sync_dek_hex: Option<String>,
    #[serde(default)]
    pub sync_revision: u64,
    #[serde(default)]
    pub deleted_tombstones: BTreeMap<String, u64>,
    #[serde(default)]
    pub updated_at_ms: u64,
}

pub fn build_piv_keyslot(
    slot_id: &str,
    piv_key_id: &str,
    piv_slot: PivSlot,
    km_pubkey_sec1: &[u8],
    context_info: &str,
    key_32: &[u8; 32],
) -> Result<SyncKeyslotEntry, String> {
    let (ephemeral_pub_hex, wrapped_sync_dek) =
        wrap_32_hex_key_piv_p256(km_pubkey_sec1, context_info, key_32)?;
    Ok(SyncKeyslotEntry {
        slot_id: slot_id.to_owned(),
        kind: SyncKeyslotKind::PivEcdhP256,
        piv_key_id: Some(piv_key_id.to_owned()),
        piv_slot: Some(piv_slot.as_str().to_owned()),
        ephemeral_pub_hex: Some(ephemeral_pub_hex),
        kdf_m_kib: None,
        kdf_t: None,
        kdf_p: None,
        kdf_salt_hex: None,
        wrapped_sync_dek,
    })
}

pub fn build_passphrase_keyslot(
    slot_id: &str,
    passphrase: &str,
    context_info: &str,
    key_32: &[u8; 32],
) -> Result<SyncKeyslotEntry, String> {
    let (m_kib, t, p, salt_hex, wrapped_sync_dek) =
        wrap_32_key_argon2id(passphrase, context_info, key_32)?;
    Ok(SyncKeyslotEntry {
        slot_id: slot_id.to_owned(),
        kind: SyncKeyslotKind::Argon2idPassphrase,
        piv_key_id: None,
        piv_slot: None,
        ephemeral_pub_hex: None,
        kdf_m_kib: Some(m_kib),
        kdf_t: Some(t),
        kdf_p: Some(p),
        kdf_salt_hex: Some(salt_hex),
        wrapped_sync_dek,
    })
}

pub fn seal_portable_vault_bytes(
    vault_id: &str,
    revision: u64,
    keyslots: Vec<SyncKeyslotEntry>,
    vmk: &[u8; 32],
    payload: &PortableVaultPayload,
) -> Result<Vec<u8>, String> {
    let header = PortableVaultHeader {
        vault_id: vault_id.to_owned(),
        revision,
        cipher: "chacha20-poly1305".to_owned(),
        keyslots,
    };
    let header_json = serde_json::to_vec(&header)
        .map_err(|e| format!("failed to serialize KKV1 header: {e}"))?;
    let mut prefix = Vec::with_capacity(8 + header_json.len());
    prefix.extend_from_slice(VAULT_MAGIC);
    prefix.extend_from_slice(&(header_json.len() as u32).to_le_bytes());
    prefix.extend_from_slice(&header_json);

    let json_bytes = ZeroizingVec::new(
        serde_json::to_vec(payload)
            .map_err(|e| format!("failed to serialize PortableVaultPayload: {e}"))?,
    );
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(&json_bytes)
        .map_err(|e| format!("zlib compress vault failed: {e}"))?;
    let compressed = ZeroizingVec::new(
        encoder
            .finish()
            .map_err(|e| format!("zlib finish vault failed: {e}"))?,
    );

    let (nonce, ct) = aead_seal_with_key(vmk, &prefix, &compressed)?;
    let mut out = Vec::with_capacity(prefix.len() + 12 + ct.len());
    out.extend_from_slice(&prefix);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    Ok(out)
}

pub fn parse_portable_vault_header(raw: &[u8]) -> Result<(PortableVaultHeader, usize), String> {
    if raw.len() < 8 || &raw[..4] != VAULT_MAGIC {
        return Err("invalid vault.enc KKV1 magic".into());
    }
    let hdr_len = u32::from_le_bytes(raw[4..8].try_into().unwrap()) as usize;
    let body_start = 8usize
        .checked_add(hdr_len)
        .ok_or_else(|| "vault header length overflow".to_owned())?;
    if body_start > raw.len() {
        return Err("truncated vault.enc header".into());
    }
    let hdr: PortableVaultHeader = serde_json::from_slice(&raw[8..body_start])
        .map_err(|e| format!("malformed KKV1 header JSON: {e}"))?;
    Ok((hdr, body_start))
}

pub fn open_portable_vault_with_vmk(
    vmk: &[u8; 32],
    raw: &[u8],
    body_start: usize,
) -> Result<PortableVaultPayload, String> {
    if raw.len() < body_start + 12 + 16 {
        return Err("truncated vault.enc ciphertext".into());
    }
    let aad = &raw[..body_start];
    let nonce: [u8; 12] = raw[body_start..body_start + 12].try_into().unwrap();
    let ct = &raw[body_start + 12..];
    let compressed = aead_open_with_key(vmk, aad, &nonce, ct)?;
    let decoder = ZlibDecoder::new(&compressed[..]);
    let mut limited = decoder.take((MAX_DECOMPRESSED_VAULT_BYTES as u64) + 1);
    let mut json_bytes = ZeroizingVec::new(Vec::new());
    limited
        .read_to_end(&mut json_bytes)
        .map_err(|e| format!("zlib decompress vault failed: {e}"))?;
    if json_bytes.len() > MAX_DECOMPRESSED_VAULT_BYTES {
        return Err("decompressed portable vault exceeds 8 MiB safety cap".into());
    }
    serde_json::from_slice(&json_bytes)
        .map_err(|e| format!("failed to parse decrypted PortableVaultPayload: {e}"))
}

// ============================================================================
// On-Card `0x5FC109` Bootstrap Envelope (`KKPB1`, <= 1536 bytes)
// ============================================================================

#[cfg(feature = "piv")]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PivBootstrapSecretPayload {
    pub cloud_base_url: String,
    #[serde(default)]
    pub fallback_cloud_urls: Vec<String>,
    #[serde(default)]
    pub fallback_relay_ws_urls: Vec<String>,
    #[serde(default)]
    pub sync_root_hint: String,
    #[serde(default)]
    pub updated_at_ms: u64,
}

#[cfg(feature = "piv")]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct PivBootstrapWireEnvelope {
    pub magic: String,
    pub key_id: String,
    pub km_slot: String,
    pub ephemeral_pub_hex: String,
    pub nonce_hex: String,
    pub ct_hex: String,
}

#[cfg(feature = "piv")]
pub(crate) fn piv_bootstrap_aad(key_id: &str, km_slot: PivSlot) -> String {
    format!("kuku-piv-boot-v1|{key_id}|{}", km_slot.as_str())
}

#[cfg(feature = "piv")]
pub fn seal_piv_bootstrap_envelope(
    key_id: &str,
    km_slot: PivSlot,
    km_pubkey_sec1: &[u8],
    secret: &PivBootstrapSecretPayload,
) -> Result<Vec<u8>, String> {
    if km_pubkey_sec1.len() != 65 || km_pubkey_sec1[0] != 0x04 {
        return Err("invalid 9D/83 public key for bootstrap envelope".into());
    }
    if key_id.trim().is_empty() {
        return Err("bootstrap envelope key_id must not be empty".into());
    }
    let aad_str = piv_bootstrap_aad(key_id, km_slot);
    let rng = SystemRandom::new();
    let epk = EphemeralPrivateKey::generate(&ECDH_P256, &rng)
        .map_err(|_| "failed to generate ephemeral key".to_owned())?;
    let epk_pub = epk
        .compute_public_key()
        .map_err(|_| "failed to get ephemeral pubkey".to_owned())?;
    let kek = agree_ephemeral(
        epk,
        &UnparsedPublicKey::new(&ECDH_P256, km_pubkey_sec1),
        |shared| hkdf_derive_32(shared, epk_pub.as_ref(), aad_str.as_bytes()),
    )
    .map_err(|_| "ECDH bootstrap wrap failed".to_owned())??;

    let plain = ZeroizingVec::new(
        serde_json::to_vec(secret)
            .map_err(|e| format!("serialize PivBootstrapSecretPayload failed: {e}"))?,
    );
    let (nonce, ct) = aead_seal_with_key(&kek, aad_str.as_bytes(), &plain)?;

    let env = PivBootstrapWireEnvelope {
        magic: String::from_utf8_lossy(BOOTSTRAP_MAGIC).into_owned(),
        key_id: key_id.to_owned(),
        km_slot: km_slot.as_str().to_owned(),
        ephemeral_pub_hex: hex_encode(epk_pub.as_ref()),
        nonce_hex: hex_encode(&nonce),
        ct_hex: hex_encode(&ct),
    };
    let encoded = serde_json::to_vec(&env)
        .map_err(|e| format!("serialize PivBootstrapWireEnvelope failed: {e}"))?;
    if encoded.len() > MAX_BOOTSTRAP_BYTES {
        return Err(format!(
            "bootstrap envelope {} bytes exceeds {} byte hardware cap",
            encoded.len(),
            MAX_BOOTSTRAP_BYTES
        ));
    }
    Ok(encoded)
}

pub fn sha256_hex_bytes(data: &[u8]) -> String {
    hex_encode(&Sha256::digest(data))
}
