//! Multi-Keyslot `KKV1` encrypted portable vault (`vault.enc`), `KKPB1` on-card bootstrap
//! envelope (`0x5FC109`), and P-256 ECDH / Argon2id key wrapping (`docs/22` §4.3 & §5.2).
//!
//! Pure-software container & wrapping primitives live in `crate::piv_software` so mobile
//! builds (`--no-default-features`) can use `sync` without hardware PIV/PC-SC dependencies.

use kuku_proto::{SyncKeyslotKind, hex_decode_vec};

use super::apdu::{PivCardTransport, ecdh_agree_p256};
use crate::piv_software::{
    PivBootstrapWireEnvelope, aead_open_with_key, hkdf_derive_32, parse_enc_v1, piv_bootstrap_aad,
};
use crate::vault::{ZeroizingBytes, ZeroizingVec};

pub use crate::piv_software::{
    BOOTSTRAP_MAGIC, MAX_BOOTSTRAP_BYTES, PivBootstrapSecretPayload, PortableVaultHeader,
    PortableVaultPayload, PivSlot, VAULT_MAGIC, build_passphrase_keyslot, build_piv_keyslot,
    open_portable_vault_with_vmk, parse_portable_vault_header, seal_piv_bootstrap_envelope,
    seal_portable_vault_bytes, sha256_hex_bytes, unwrap_32_key_argon2id, wrap_32_hex_key_piv_p256,
    wrap_32_key_argon2id,
};

pub fn unwrap_32_hex_key_piv_ecdh(
    card: &mut dyn PivCardTransport,
    km_slot: PivSlot,
    context_info: &str,
    epk_pub_hex: &str,
    wrapped: &str,
) -> Result<[u8; 32], String> {
    let epk_pub = hex_decode_vec(epk_pub_hex.trim())
        .map_err(|e| format!("invalid ephemeral pubkey hex: {e}"))?;
    let shared = ZeroizingBytes::new(ecdh_agree_p256(card, km_slot, &epk_pub)?);
    let kek = hkdf_derive_32(shared.as_ref(), &epk_pub, context_info.as_bytes())?;
    drop(shared);

    let (nonce, ct) = parse_enc_v1(wrapped)?;
    let plain = aead_open_with_key(&kek, context_info.as_bytes(), &nonce, &ct)?;
    drop(kek);
    if plain.len() != 32 {
        return Err("unwrapped key is not 32 bytes".into());
    }
    let mut out = ZeroizingBytes::<32>::zeroed();
    out.copy_from_slice(&plain);
    Ok(out.into_inner())
}

pub fn open_portable_vault_with_piv(
    card: &mut dyn PivCardTransport,
    key_id: &str,
    default_km_slot: PivSlot,
    raw: &[u8],
) -> Result<([u8; 32], PortableVaultHeader, PortableVaultPayload), String> {
    let key_id_trimmed = key_id.trim();
    if key_id_trimmed.is_empty() {
        return Err("PIV key_id must not be empty".into());
    }
    let (hdr, body_start) = parse_portable_vault_header(raw)?;
    let context_info = format!("kuku-vmk-v1|{}", hdr.vault_id);
    let slot_entry = hdr
        .keyslots
        .iter()
        .find(|ks| {
            ks.kind == SyncKeyslotKind::PivEcdhP256
                && ks.piv_key_id.as_deref() == Some(key_id_trimmed)
        })
        .ok_or_else(|| "vault.enc 中没有匹配当前安全密钥的 PIV 密钥槽".to_owned())?;

    let km_slot = slot_entry
        .piv_slot
        .as_deref()
        .and_then(PivSlot::parse_str)
        .unwrap_or(default_km_slot);
    let epk_hex = slot_entry
        .ephemeral_pub_hex
        .as_deref()
        .ok_or_else(|| "PIV keyslot missing ephemeral_pub_hex".to_owned())?;
    let vmk = ZeroizingBytes::new(unwrap_32_hex_key_piv_ecdh(
        card,
        km_slot,
        &context_info,
        epk_hex,
        &slot_entry.wrapped_sync_dek,
    )?);

    let payload = open_portable_vault_with_vmk(&vmk, raw, body_start)?;
    Ok((vmk.into_inner(), hdr, payload))
}

pub fn open_piv_bootstrap_envelope(
    card: &mut dyn PivCardTransport,
    raw: &[u8],
) -> Result<(String, PivBootstrapSecretPayload), String> {
    let env: PivBootstrapWireEnvelope = serde_json::from_slice(raw)
        .map_err(|e| format!("malformed KKPB1 bootstrap envelope: {e}"))?;
    if env.magic != "KKPB1" {
        return Err("unexpected bootstrap envelope magic".into());
    }
    if env.key_id.trim().is_empty() {
        return Err("bootstrap envelope missing key_id".into());
    }
    let km_slot = PivSlot::parse_str(&env.km_slot)
        .ok_or_else(|| format!("invalid bootstrap km_slot: {}", env.km_slot))?;
    let epk_pub = hex_decode_vec(&env.ephemeral_pub_hex)
        .map_err(|e| format!("invalid bootstrap epk hex: {e}"))?;
    let nonce_vec = hex_decode_vec(&env.nonce_hex)
        .map_err(|e| format!("invalid bootstrap nonce hex: {e}"))?;
    if nonce_vec.len() != 12 {
        return Err("invalid bootstrap nonce length".into());
    }
    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&nonce_vec);
    let ct = hex_decode_vec(&env.ct_hex)
        .map_err(|e| format!("invalid bootstrap ct hex: {e}"))?;

    let aad_str = piv_bootstrap_aad(&env.key_id, km_slot);
    let shared = ZeroizingBytes::new(ecdh_agree_p256(card, km_slot, &epk_pub)?);
    let kek = hkdf_derive_32(shared.as_ref(), &epk_pub, aad_str.as_bytes())?;
    drop(shared);
    let plain: ZeroizingVec = aead_open_with_key(&kek, aad_str.as_bytes(), &nonce, &ct)?;
    drop(kek);
    let secret: PivBootstrapSecretPayload = serde_json::from_slice(&plain)
        .map_err(|e| format!("failed to parse decrypted bootstrap secret: {e}"))?;
    Ok((env.key_id, secret))
}
