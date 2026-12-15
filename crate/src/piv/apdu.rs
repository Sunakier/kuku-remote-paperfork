//! Pure-Rust ISO 7816-4 / NIST SP 800-73-4 PIV APDU codec, canonical BER-TLV parser, compact DER
//! X.509 v3 KuKu certificate parser/builder, FIPS 46-3 3DES-ECB `9B` management key mutual auth,
//! PIN retry guard, and corporate-slot fallback (`docs/22` §4).

use std::io::Read;

use flate2::read::GzDecoder;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::vault::{ZeroizingBytes, ZeroizingVec};

pub use crate::piv_software::PivSlot;

pub const PIV_AID: [u8; 11] = [
    0xA0, 0x00, 0x00, 0x03, 0x08, 0x00, 0x00, 0x10, 0x00, 0x01, 0x00,
];

pub const PRINTED_INFO_OBJ: [u8; 3] = [0x5F, 0xC1, 0x09];
pub const PIV_ALG_3DES_ECB: u8 = 0x03;
pub const PIV_ALG_ECC_P256: u8 = 0x11;
pub const PIV_KEY_PIN: u8 = 0x80;
pub const PIV_KEY_MGMT: u8 = 0x9B;

/// YubiKey PIV default factory 24-byte 3DES management key (`0102030405060708` x 3).
pub const DEFAULT_FACTORY_MANAGEMENT_KEY_9B: [u8; 24] = [
    0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07,
    0x08, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08,
];

/// YubiKey vendor PIV `0xAA` PIN policy (`0x02` = Once per session).
pub const YUBIKEY_PIN_POLICY_ONCE: u8 = 0x02;
/// YubiKey vendor PIV `0xAB` touch policy (`0x03` = Cached 15s).
pub const YUBIKEY_TOUCH_POLICY_CACHED: u8 = 0x03;

const MAX_GET_RESPONSE_CHUNKS: usize = 64;
const MAX_GET_RESPONSE_BYTES: usize = 65_536;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PivSlotPair {
    pub auth_slot: PivSlot,
    pub km_slot: PivSlot,
}

impl Default for PivSlotPair {
    fn default() -> Self {
        Self {
            auth_slot: PivSlot::Slot9A,
            km_slot: PivSlot::Slot9D,
        }
    }
}

pub const CANDIDATE_SLOT_PAIRS: [PivSlotPair; 3] = [
    PivSlotPair {
        auth_slot: PivSlot::Slot9A,
        km_slot: PivSlot::Slot9D,
    },
    PivSlotPair {
        auth_slot: PivSlot::Slot82,
        km_slot: PivSlot::Slot83,
    },
    PivSlotPair {
        auth_slot: PivSlot::Slot84,
        km_slot: PivSlot::Slot85,
    },
];

pub trait PivCardTransport {
    fn reader_name(&self) -> &str;
    fn atr_hex(&self) -> String;
    fn transmit_apdu(&mut self, apdu: &[u8]) -> Result<Vec<u8>, String>;

    /// Begins an exclusive PC/SC transaction when supported by the underlying transport.
    fn begin_transaction(&mut self) -> Result<(), String> {
        Ok(())
    }

    /// Ends a previously begun PC/SC transaction.
    fn end_transaction(&mut self) {}

    /// Signs `message` using the card's PIV private key (default hashes with SHA-256 and
    /// issues `GENERAL AUTHENTICATE 0x87`; software test mocks may override to sign `message`
    /// directly via `ring::signature::EcdsaKeyPair`).
    fn sign_piv_message(&mut self, slot: PivSlot, message: &[u8]) -> Result<Vec<u8>, String> {
        let d = Sha256::digest(message);
        let mut digest_32 = [0u8; 32];
        digest_32.copy_from_slice(&d);
        sign_digest_p256(self, slot, &digest_32)
    }
}

struct PivTxGuard<'a, T: PivCardTransport + ?Sized> {
    card: &'a mut T,
    active: bool,
}

impl<'a, T: PivCardTransport + ?Sized> PivTxGuard<'a, T> {
    fn begin(card: &'a mut T) -> Self {
        let active = card.begin_transaction().is_ok();
        Self { card, active }
    }
}

impl<T: PivCardTransport + ?Sized> Drop for PivTxGuard<'_, T> {
    fn drop(&mut self) {
        if self.active {
            self.card.end_transaction();
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedKukuPivCert {
    pub cloud_url: String,
    pub key_id: String,
    pub user_hash_hex: String,
    pub km_slot: String,
    pub subject_pub_sec1_hex: String,
    pub pub_fp_hex: String,
    pub der_len: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotOccupancy {
    Empty,
    KukuManaged(ParsedKukuPivCert),
    ForeignCorporateCert,
}

pub fn split_sw(resp: &[u8]) -> Result<(&[u8], u8, u8), String> {
    if resp.len() < 2 {
        return Err("PIV APDU response shorter than 2 status bytes".into());
    }
    let n = resp.len();
    Ok((&resp[..n - 2], resp[n - 2], resp[n - 1]))
}

/// Transmits an ISO 7816-4 short-APDU command with optional command chaining (`CLA | 0x10`),
/// Case 3/4 `Le` control (`expect_response`), `SW1=6C` exact-Le retry, and bounded `SW1=61`
/// `GET RESPONSE` chaining (capped at 64 chunks / 65536 bytes), zeroizing all buffers on error.
pub fn transmit_apdu_chained<T: PivCardTransport + ?Sized>(
    card: &mut T,
    cla: u8,
    ins: u8,
    p1: u8,
    p2: u8,
    data: &[u8],
    expect_response: bool,
) -> Result<Vec<u8>, String> {
    const MAX_CHUNK: usize = 240;
    let tx = PivTxGuard::begin(card);
    let mut full_resp = ZeroizingVec::default();
    let chunks: Vec<&[u8]> = if data.is_empty() {
        vec![&[][..]]
    } else {
        data.chunks(MAX_CHUNK).collect()
    };

    for (idx, chunk) in chunks.iter().enumerate() {
        let is_last = idx + 1 == chunks.len();
        let cmd_cla = if is_last { cla } else { cla | 0x10 };
        let mut apdu = ZeroizingVec::with_capacity(6 + chunk.len());
        apdu.extend_from_slice(&[cmd_cla, ins, p1, p2]);
        if !chunk.is_empty() {
            apdu.push(chunk.len() as u8);
            apdu.extend_from_slice(chunk);
        }
        if is_last && expect_response {
            apdu.push(0x00); // Le = 256
        }

        let mut raw = ZeroizingVec::new(tx.card.transmit_apdu(&apdu)?);
        let (_body, sw1, sw2) = split_sw(&raw)?;
        if !is_last {
            if sw1 != 0x90 || sw2 != 0x00 {
                return Err(format!("PIV chained command failed: SW={sw1:02X}{sw2:02X}"));
            }
            continue;
        }

        if sw1 == 0x6C {
            if expect_response {
                if let Some(last) = apdu.last_mut() {
                    *last = sw2;
                }
            } else {
                apdu.push(sw2);
            }
            raw = ZeroizingVec::new(tx.card.transmit_apdu(&apdu)?);
        }

        let (body, mut cur_sw1, mut cur_sw2) = split_sw(&raw)?;
        if full_resp.len().saturating_add(body.len()) > MAX_GET_RESPONSE_BYTES {
            return Err("PIV APDU response exceeds 65536 byte safety cap".into());
        }
        full_resp.extend_from_slice(body);

        let mut chunk_count = 0usize;
        while cur_sw1 == 0x61 {
            chunk_count += 1;
            if chunk_count > MAX_GET_RESPONSE_CHUNKS {
                return Err("PIV GET RESPONSE exceeded 64 chunk safety cap".into());
            }
            let le = if cur_sw2 == 0 { 0x00 } else { cur_sw2 };
            let next_raw = ZeroizingVec::new(tx.card.transmit_apdu(&[0x00, 0xC0, 0x00, 0x00, le])?);
            let (next_body, n1, n2) = split_sw(&next_raw)?;
            if full_resp.len().saturating_add(next_body.len()) > MAX_GET_RESPONSE_BYTES {
                return Err("PIV GET RESPONSE exceeded 65536 byte safety cap".into());
            }
            full_resp.extend_from_slice(next_body);
            cur_sw1 = n1;
            cur_sw2 = n2;
        }
        if cur_sw1 != 0x90 || cur_sw2 != 0x00 {
            return Err(format!(
                "PIV APDU {ins:02X} failed: SW={cur_sw1:02X}{cur_sw2:02X}"
            ));
        }
    }
    Ok(full_resp.into_inner())
}

/// Backward-compatible wrapper defaulting `expect_response = true`.
pub fn transmit_chained_get_response<T: PivCardTransport + ?Sized>(
    card: &mut T,
    cla: u8,
    ins: u8,
    p1: u8,
    p2: u8,
    data: &[u8],
) -> Result<Vec<u8>, String> {
    transmit_apdu_chained(card, cla, ins, p1, p2, data, true)
}

pub fn select_piv_applet(card: &mut dyn PivCardTransport) -> Result<Vec<u8>, String> {
    transmit_apdu_chained(card, 0x00, 0xA4, 0x04, 0x00, &PIV_AID, true)
}

/// Probes remaining PIN retries (`0x00 0x20 0x00 0x80`) without consuming an attempt.
/// Returns `Some(retries)` when the card reports `63 Cx` or `69 83` (`0`).
pub fn probe_pin_retries(card: &mut dyn PivCardTransport) -> Result<Option<u8>, String> {
    let raw = card.transmit_apdu(&[0x00, 0x20, 0x00, PIV_KEY_PIN])?;
    let (_, sw1, sw2) = split_sw(&raw)?;
    if sw1 == 0x63 && (sw2 & 0xF0) == 0xC0 {
        Ok(Some(sw2 & 0x0F))
    } else if sw1 == 0x69 && sw2 == 0x83 {
        Ok(Some(0))
    } else if sw1 == 0x90 && sw2 == 0x00 {
        Ok(Some(3))
    } else {
        Ok(None)
    }
}

/// Verifies the user PIV PIN inside the hardware token, enforcing the anti-lockout threshold
/// (`retries <= guard_threshold` refuses automatic attempts unless `force` is set).
pub fn verify_pin(
    card: &mut dyn PivCardTransport,
    pin: &str,
    guard_threshold: u8,
    force: bool,
) -> Result<u8, String> {
    let trimmed = pin.trim();
    if trimmed.is_empty() || trimmed.len() > 8 {
        return Err("PIV PIN 长度必须为 1–8 个字符".into());
    }
    if !force && let Some(rem) = probe_pin_retries(card)? {
        if rem == 0 {
            return Err("安全密钥 PIV PIN 已被锁定，请使用 PUK 解锁后再试".into());
        }
        if rem <= guard_threshold {
            return Err(format!(
                "安全密钥 PIN 仅剩 {rem} 次重试机会（触发防锁卡保护 <= {guard_threshold}），请确认无误后手动强制重试"
            ));
        }
    }
    let mut padded = ZeroizingBytes::<8>::new([0xFFu8; 8]);
    let bytes = trimmed.as_bytes();
    padded[..bytes.len()].copy_from_slice(bytes);
    let mut apdu = ZeroizingVec::with_capacity(13);
    apdu.extend_from_slice(&[0x00, 0x20, 0x00, PIV_KEY_PIN, 0x08]);
    apdu.extend_from_slice(padded.as_ref());
    drop(padded);

    let raw = card.transmit_apdu(&apdu)?;
    drop(apdu);
    let (_, sw1, sw2) = split_sw(&raw)?;
    if sw1 == 0x90 && sw2 == 0x00 {
        return Ok(3);
    }
    if sw1 == 0x63 && (sw2 & 0xF0) == 0xC0 {
        let rem = sw2 & 0x0F;
        return Err(format!("安全密钥 PIN 错误，剩余 {rem} 次重试机会"));
    }
    if sw1 == 0x69 && sw2 == 0x83 {
        return Err("安全密钥 PIN 重试次数耗尽，已被锁定".into());
    }
    Err(format!("PIV VERIFY PIN 失败: SW={sw1:02X}{sw2:02X}"))
}

// ============================================================================
// Canonical BER-TLV Codec (Multi-Byte Tags & Up to 0xFFFFFF Lengths)
// ============================================================================

pub fn push_der_len(out: &mut Vec<u8>, len: usize) -> Result<(), String> {
    if len < 0x80 {
        out.push(len as u8);
    } else if len <= 0xFF {
        out.push(0x81);
        out.push(len as u8);
    } else if len <= 0xFFFF {
        out.push(0x82);
        out.push((len >> 8) as u8);
        out.push(len as u8);
    } else if len <= 0xFF_FFFF {
        out.push(0x83);
        out.push((len >> 16) as u8);
        out.push((len >> 8) as u8);
        out.push(len as u8);
    } else {
        return Err(format!("DER/BER length {len} exceeds 0xFFFFFF maximum"));
    }
    Ok(())
}

pub fn encode_tlv(tag: u8, val: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(5 + val.len());
    out.push(tag);
    push_der_len(&mut out, val.len())?;
    out.extend_from_slice(val);
    Ok(out)
}

pub fn encode_ber_tlv(tag: u32, val: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(8 + val.len());
    if tag <= 0xFF {
        out.push(tag as u8);
    } else if tag <= 0xFFFF {
        out.push((tag >> 8) as u8);
        out.push(tag as u8);
    } else if tag <= 0xFF_FFFF {
        out.push((tag >> 16) as u8);
        out.push((tag >> 8) as u8);
        out.push(tag as u8);
    } else {
        out.extend_from_slice(&tag.to_be_bytes());
    }
    push_der_len(&mut out, val.len())?;
    out.extend_from_slice(val);
    Ok(out)
}

pub fn parse_tlv_tag(buf: &[u8], offset: usize) -> Result<(u32, usize), String> {
    let b0 = *buf.get(offset).ok_or_else(|| "TLV truncated tag".to_owned())?;
    if (b0 & 0x1F) != 0x1F {
        return Ok((u32::from(b0), offset + 1));
    }
    let mut tag = u32::from(b0);
    let mut idx = offset + 1;
    for _ in 0..3 {
        let bi = *buf
            .get(idx)
            .ok_or_else(|| "TLV truncated multi-byte tag".to_owned())?;
        tag = (tag << 8) | u32::from(bi);
        idx += 1;
        if (bi & 0x80) == 0 {
            return Ok((tag, idx));
        }
    }
    Err("BER-TLV tag exceeds 4 bytes".into())
}

pub fn parse_tlv_len(buf: &[u8], offset: usize) -> Result<(usize, usize), String> {
    let first = *buf.get(offset).ok_or_else(|| "TLV truncated length".to_owned())?;
    if first < 0x80 {
        Ok((first as usize, offset + 1))
    } else if first == 0x81 {
        let b = *buf.get(offset + 1).ok_or_else(|| "TLV truncated 0x81".to_owned())?;
        Ok((b as usize, offset + 2))
    } else if first == 0x82 {
        let hi = *buf.get(offset + 1).ok_or_else(|| "TLV truncated 0x82 hi".to_owned())?;
        let lo = *buf.get(offset + 2).ok_or_else(|| "TLV truncated 0x82 lo".to_owned())?;
        Ok((((hi as usize) << 8) | (lo as usize), offset + 3))
    } else if first == 0x83 {
        let b0 = *buf.get(offset + 1).ok_or_else(|| "TLV truncated 0x83[0]".to_owned())?;
        let b1 = *buf.get(offset + 2).ok_or_else(|| "TLV truncated 0x83[1]".to_owned())?;
        let b2 = *buf.get(offset + 3).ok_or_else(|| "TLV truncated 0x83[2]".to_owned())?;
        Ok((((b0 as usize) << 16) | ((b1 as usize) << 8) | (b2 as usize), offset + 4))
    } else {
        Err("unsupported DER/BER length".into())
    }
}

pub fn read_ber_tlv_at(buf: &[u8], offset: usize) -> Option<(u32, &[u8], usize)> {
    let (tag, len_off) = parse_tlv_tag(buf, offset).ok()?;
    let (len, start) = parse_tlv_len(buf, len_off).ok()?;
    let end = start.checked_add(len)?;
    if end > buf.len() {
        return None;
    }
    Some((tag, &buf[start..end], end))
}

pub fn iter_ber_tlvs(buf: &[u8]) -> Result<Vec<(u32, &[u8])>, String> {
    let mut items = Vec::new();
    let mut offset = 0usize;
    while offset < buf.len() {
        let (tag, len_off) = parse_tlv_tag(buf, offset)?;
        let (len, start) = parse_tlv_len(buf, len_off)?;
        let end = start
            .checked_add(len)
            .ok_or_else(|| "BER-TLV length overflow".to_owned())?;
        if end > buf.len() {
            return Err("truncated BER-TLV value".into());
        }
        items.push((tag, &buf[start..end]));
        offset = end;
    }
    Ok(items)
}

pub fn parse_ber_tlv_find(buf: &[u8], target_tag: u32) -> Option<Vec<u8>> {
    let mut offset = 0usize;
    while offset < buf.len() {
        let (tag, val, next) = read_ber_tlv_at(buf, offset)?;
        if tag == target_tag {
            return Some(val.to_vec());
        }
        offset = next;
    }
    None
}

// ============================================================================
// PIV Data Objects, Keypair Generation, Sign, ECDH & 9B 3DES Mutual Auth
// ============================================================================

pub fn get_piv_data_object(
    card: &mut dyn PivCardTransport,
    obj_id: [u8; 3],
) -> Result<Option<Vec<u8>>, String> {
    let tag_list = encode_tlv(0x5C, &obj_id)?;
    match transmit_apdu_chained(card, 0x00, 0xCB, 0x3F, 0xFF, &tag_list, true) {
        Ok(raw) => Ok(parse_ber_tlv_find(&raw, 0x53).or(Some(raw))),
        Err(err) if err.contains("6A82") => Ok(None),
        Err(err) => Err(err),
    }
}

pub fn put_piv_data_object(
    card: &mut dyn PivCardTransport,
    obj_id: [u8; 3],
    payload: &[u8],
) -> Result<(), String> {
    let mut data = encode_tlv(0x5C, &obj_id)?;
    data.extend_from_slice(&encode_tlv(0x53, payload)?);
    let _ = transmit_apdu_chained(card, 0x00, 0xDB, 0x3F, 0xFF, &data, false)?;
    Ok(())
}

/// Reads the certificate stored in a PIV slot (`0x70` certificate inside `0x53` wrapper,
/// transparently decompressing `CertInfo 0x71 == 0x01` GZIP payloads capped at 65536 bytes).
pub fn read_slot_cert_der(
    card: &mut dyn PivCardTransport,
    slot: PivSlot,
) -> Result<Option<Vec<u8>>, String> {
    let Some(obj) = get_piv_data_object(card, slot.cert_object_id())? else {
        return Ok(None);
    };
    if let Some(cert_bytes) = parse_ber_tlv_find(&obj, 0x70) {
        if cert_bytes.is_empty() {
            return Ok(None);
        }
        let is_gzip = parse_ber_tlv_find(&obj, 0x71)
            .is_some_and(|info| info.first().copied() == Some(0x01));
        if is_gzip {
            let dec = GzDecoder::new(&cert_bytes[..]);
            let mut limited = dec.take(65536 + 1);
            let mut out = Vec::new();
            limited
                .read_to_end(&mut out)
                .map_err(|e| format!("PIV slot {slot} GZIP certificate decompress failed: {e}"))?;
            if out.len() > 65536 {
                return Err(format!("PIV slot {slot} GZIP certificate exceeds 65536 byte cap"));
            }
            if out.is_empty() {
                return Ok(None);
            }
            Ok(Some(out))
        } else {
            Ok(Some(cert_bytes))
        }
    } else if obj.first() == Some(&0x30) {
        Ok(Some(obj))
    } else {
        Ok(None)
    }
}

pub fn write_slot_cert_der(
    card: &mut dyn PivCardTransport,
    slot: PivSlot,
    cert_der: &[u8],
) -> Result<(), String> {
    let mut inner = encode_tlv(0x70, cert_der)?;
    inner.extend_from_slice(&[0x71, 0x01, 0x00]); // CertInfo: uncompressed
    inner.extend_from_slice(&[0xFE, 0x00]); // LRC
    put_piv_data_object(card, slot.cert_object_id(), &inner)
}

/// Generates an on-chip P-256 keypair inside `slot` with optional YubiKey `0xAA` PIN policy
/// and `0xAB` touch policy tags, falling back without vendor tags on `SW=6A80`.
pub fn generate_p256_keypair_with_policy(
    card: &mut dyn PivCardTransport,
    slot: PivSlot,
    pin_policy: Option<u8>,
    touch_policy: Option<u8>,
) -> Result<Vec<u8>, String> {
    let mut ac_body = vec![0x80, 0x01, PIV_ALG_ECC_P256];
    if let Some(p) = pin_policy {
        ac_body.extend_from_slice(&[0xAA, 0x01, p]);
    }
    if let Some(t) = touch_policy {
        ac_body.extend_from_slice(&[0xAB, 0x01, t]);
    }
    let tmpl = encode_tlv(0xAC, &ac_body)?;
    let resp = match transmit_apdu_chained(card, 0x00, 0x47, 0x00, slot.key_ref(), &tmpl, true) {
        Ok(r) => r,
        Err(err)
            if (pin_policy.is_some() || touch_policy.is_some()) && err.contains("SW=6A80") =>
        {
            let plain_tmpl = encode_tlv(0xAC, &[0x80, 0x01, PIV_ALG_ECC_P256])?;
            transmit_apdu_chained(
                card,
                0x00,
                0x47,
                0x00,
                slot.key_ref(),
                &plain_tmpl,
                true,
            )?
        }
        Err(err) => return Err(err),
    };
    let outer = parse_ber_tlv_find(&resp, 0x7F49).unwrap_or(resp);
    let pub_point = parse_ber_tlv_find(&outer, 0x86)
        .ok_or_else(|| "PIV GENERATE ASYMMETRIC KEY PAIR missing 0x86 public point".to_owned())?;
    if pub_point.len() != 65 || pub_point[0] != 0x04 {
        return Err(format!(
            "unexpected PIV P-256 public key length {}",
            pub_point.len()
        ));
    }
    Ok(pub_point)
}

/// Generates an on-chip P-256 keypair inside `slot`, trying YubiKey `PIN=Once / Touch=Cached`
/// vendor policy tags and automatically falling back without vendor tags on `SW=6A80`.
pub fn generate_p256_keypair(
    card: &mut dyn PivCardTransport,
    slot: PivSlot,
) -> Result<Vec<u8>, String> {
    generate_p256_keypair_with_policy(
        card,
        slot,
        Some(YUBIKEY_PIN_POLICY_ONCE),
        Some(YUBIKEY_TOUCH_POLICY_CACHED),
    )
}

/// Signs a 32-byte SHA-256 digest using PIV `GENERAL AUTHENTICATE` on `slot`, returning ASN.1 DER ECDSA signature.
pub fn sign_digest_p256<T: PivCardTransport + ?Sized>(
    card: &mut T,
    slot: PivSlot,
    digest_32: &[u8; 32],
) -> Result<Vec<u8>, String> {
    let mut inner = Vec::with_capacity(4 + 34);
    inner.extend_from_slice(&[0x82, 0x00]); // Empty response field
    inner.extend_from_slice(&encode_tlv(0x81, digest_32)?);
    let body = encode_tlv(0x7C, &inner)?;
    let resp = transmit_apdu_chained(
        card,
        0x00,
        0x87,
        PIV_ALG_ECC_P256,
        slot.key_ref(),
        &body,
        true,
    )?;
    let dyn_auth = parse_ber_tlv_find(&resp, 0x7C).unwrap_or(resp);
    parse_ber_tlv_find(&dyn_auth, 0x82)
        .ok_or_else(|| "PIV GENERAL AUTHENTICATE sign response missing 0x82".to_owned())
}

/// Performs hardware ECDH P-256 key agreement on `slot` (`9D`/`83`) against a 65-byte SEC1 peer ephemeral public key.
pub fn ecdh_agree_p256(
    card: &mut dyn PivCardTransport,
    slot: PivSlot,
    ephemeral_pub_sec1: &[u8],
) -> Result<[u8; 32], String> {
    if ephemeral_pub_sec1.len() != 65 || ephemeral_pub_sec1[0] != 0x04 {
        return Err("invalid SEC1 P-256 ephemeral public key".into());
    }
    let mut inner = ZeroizingVec::with_capacity(4 + 67);
    inner.extend_from_slice(&[0x82, 0x00]);
    inner.extend_from_slice(&encode_tlv(0x85, ephemeral_pub_sec1)?);
    let body = ZeroizingVec::new(encode_tlv(0x7C, &inner)?);
    let resp = ZeroizingVec::new(transmit_apdu_chained(
        card,
        0x00,
        0x87,
        PIV_ALG_ECC_P256,
        slot.key_ref(),
        &body,
        true,
    )?);
    let dyn_auth = ZeroizingVec::new(parse_ber_tlv_find(&resp, 0x7C).unwrap_or_else(|| resp.to_vec()));
    let shared = ZeroizingVec::new(
        parse_ber_tlv_find(&dyn_auth, 0x82)
            .ok_or_else(|| "PIV ECDH response missing 0x82 shared secret".to_owned())?,
    );
    if shared.len() != 32 {
        return Err(format!("unexpected P-256 ECDH secret length {}", shared.len()));
    }
    let mut out = ZeroizingBytes::<32>::zeroed();
    out.copy_from_slice(&shared);
    Ok(out.into_inner())
}

/// Reads KuKu's `0x01` bootstrap payload from `0x5FC109` (`Printed Information`),
/// returning `Ok(None)` if absent or if `0x53` / tag `0x01` is empty or missing.
pub fn read_printed_info(card: &mut dyn PivCardTransport) -> Result<Option<Vec<u8>>, String> {
    let Some(obj) = get_piv_data_object(card, PRINTED_INFO_OBJ)? else {
        return Ok(None);
    };
    if obj.is_empty() {
        return Ok(None);
    }
    Ok(parse_ber_tlv_find(&obj, 0x01).filter(|v| !v.is_empty()))
}

/// Writes KuKu's `0x01` payload into `0x5FC109` (`Printed Information`), preserving all existing
/// non-`0x01` TLVs (such as YubiKey `0x88` PIN-protected management key metadata and `0xFE` LRC).
pub fn write_printed_info(card: &mut dyn PivCardTransport, data: &[u8]) -> Result<(), String> {
    if data.len() > 1536 {
        return Err(format!(
            "0x5FC109 Printed Info payload {} bytes exceeds 1536 byte cap",
            data.len()
        ));
    }
    let tx = PivTxGuard::begin(card);
    let existing = get_piv_data_object(tx.card, PRINTED_INFO_OBJ)?;
    let mut inner = ZeroizingVec::default();
    let mut had_fe = false;

    if let Some(ref existing_obj) = existing
        && !existing_obj.is_empty()
        && let Ok(tlvs) = iter_ber_tlvs(existing_obj)
    {
        for (tag, val) in tlvs {
            if tag == 0x01 {
                continue;
            }
            if tag == 0xFE {
                had_fe = true;
                continue;
            }
            inner.extend_from_slice(&encode_ber_tlv(tag, val)?);
        }
    }
    inner.extend_from_slice(&encode_tlv(0x01, data)?);
    if had_fe {
        inner.extend_from_slice(&[0xFE, 0x00]);
    }
    put_piv_data_object(tx.card, PRINTED_INFO_OBJ, &inner)
}

// ============================================================================
// Pure-Rust FIPS 46-3 3DES-ECB Single-Block Cipher & `9B` Management Key Auth
// ============================================================================

#[rustfmt::skip]
const DES_IP: [u8; 64] = [
    58, 50, 42, 34, 26, 18, 10, 2,
    60, 52, 44, 36, 28, 20, 12, 4,
    62, 54, 46, 38, 30, 22, 14, 6,
    64, 56, 48, 40, 32, 24, 16, 8,
    57, 49, 41, 33, 25, 17, 9,  1,
    59, 51, 43, 35, 27, 19, 11, 3,
    61, 53, 45, 37, 29, 21, 13, 5,
    63, 55, 47, 39, 31, 23, 15, 7,
];

#[rustfmt::skip]
const DES_FP: [u8; 64] = [
    40, 8, 48, 16, 56, 24, 64, 32,
    39, 7, 47, 15, 55, 23, 63, 31,
    38, 6, 46, 14, 54, 22, 62, 30,
    37, 5, 45, 13, 53, 21, 61, 29,
    36, 4, 44, 12, 52, 20, 60, 28,
    35, 3, 43, 11, 51, 19, 59, 27,
    34, 2, 42, 10, 50, 18, 58, 26,
    33, 1, 41, 9,  49, 17, 57, 25,
];

#[rustfmt::skip]
const DES_E: [u8; 48] = [
    32, 1,  2,  3,  4,  5,
    4,  5,  6,  7,  8,  9,
    8,  9,  10, 11, 12, 13,
    12, 13, 14, 15, 16, 17,
    16, 17, 18, 19, 20, 21,
    20, 21, 22, 23, 24, 25,
    24, 25, 26, 27, 28, 29,
    28, 29, 30, 31, 32, 1,
];

#[rustfmt::skip]
const DES_P: [u8; 32] = [
    16, 7,  20, 21, 29, 12, 28, 17,
    1,  15, 23, 26, 5,  18, 31, 10,
    2,  8,  24, 14, 32, 27, 3,  9,
    19, 13, 30, 6,  22, 11, 4,  25,
];

#[rustfmt::skip]
const DES_PC1: [u8; 56] = [
    57, 49, 41, 33, 25, 17, 9,
    1,  58, 50, 42, 34, 26, 18,
    10, 2,  59, 51, 43, 35, 27,
    19, 11, 3,  60, 52, 44, 36,
    63, 55, 47, 39, 31, 23, 15,
    7,  62, 54, 46, 38, 30, 22,
    14, 6,  61, 53, 45, 37, 29,
    21, 13, 5,  28, 20, 12, 4,
];

#[rustfmt::skip]
const DES_PC2: [u8; 48] = [
    14, 17, 11, 24, 1,  5,
    3,  28, 15, 6,  21, 10,
    23, 19, 12, 4,  26, 8,
    16, 7,  27, 20, 13, 2,
    41, 52, 31, 37, 47, 55,
    30, 40, 51, 45, 33, 48,
    44, 49, 39, 56, 34, 53,
    46, 42, 50, 36, 29, 32,
];

const DES_SHIFTS: [u32; 16] = [1, 1, 2, 2, 2, 2, 2, 2, 1, 2, 2, 2, 2, 2, 2, 1];

#[rustfmt::skip]
const DES_SBOX: [[u8; 64]; 8] = [
    [
        14, 4, 13, 1, 2, 15, 11, 8, 3, 10, 6, 12, 5, 9, 0, 7,
        0, 15, 7, 4, 14, 2, 13, 1, 10, 6, 12, 11, 9, 5, 3, 8,
        4, 1, 14, 8, 13, 6, 2, 11, 15, 12, 9, 7, 3, 10, 5, 0,
        15, 12, 8, 2, 4, 9, 1, 7, 5, 11, 3, 14, 10, 0, 6, 13,
    ],
    [
        15, 1, 8, 14, 6, 11, 3, 4, 9, 7, 2, 13, 12, 0, 5, 10,
        3, 13, 4, 7, 15, 2, 8, 14, 12, 0, 1, 10, 6, 9, 11, 5,
        0, 14, 7, 11, 10, 4, 13, 1, 5, 8, 12, 6, 9, 3, 2, 15,
        13, 8, 10, 1, 3, 15, 4, 2, 11, 6, 7, 12, 0, 5, 14, 9,
    ],
    [
        10, 0, 9, 14, 6, 3, 15, 5, 1, 13, 12, 7, 11, 4, 2, 8,
        13, 7, 0, 9, 3, 4, 6, 10, 2, 8, 5, 14, 12, 11, 15, 1,
        13, 6, 4, 9, 8, 15, 3, 0, 11, 1, 2, 12, 5, 10, 14, 7,
        1, 10, 13, 0, 6, 9, 8, 7, 4, 15, 14, 3, 11, 5, 2, 12,
    ],
    [
        7, 13, 14, 3, 0, 6, 9, 10, 1, 2, 8, 5, 11, 12, 4, 15,
        13, 8, 11, 5, 6, 15, 0, 3, 4, 7, 2, 12, 1, 10, 14, 9,
        10, 6, 9, 0, 12, 11, 7, 13, 15, 1, 3, 14, 5, 2, 8, 4,
        3, 15, 0, 6, 10, 1, 13, 8, 9, 4, 5, 11, 12, 7, 2, 14,
    ],
    [
        2, 12, 4, 1, 7, 10, 11, 6, 8, 5, 3, 15, 13, 0, 14, 9,
        14, 11, 2, 12, 4, 7, 13, 1, 5, 0, 15, 10, 3, 9, 8, 6,
        4, 2, 1, 11, 10, 13, 7, 8, 15, 9, 12, 5, 6, 3, 0, 14,
        11, 8, 12, 7, 1, 14, 2, 13, 6, 15, 0, 9, 10, 4, 5, 3,
    ],
    [
        12, 1, 10, 15, 9, 2, 6, 8, 0, 13, 3, 4, 14, 7, 5, 11,
        10, 15, 4, 2, 7, 12, 9, 5, 6, 1, 13, 14, 0, 11, 3, 8,
        9, 14, 15, 5, 2, 8, 12, 3, 7, 0, 4, 10, 1, 13, 11, 6,
        4, 3, 2, 12, 9, 5, 15, 10, 11, 14, 1, 7, 6, 0, 8, 13,
    ],
    [
        4, 11, 2, 14, 15, 0, 8, 13, 3, 12, 9, 7, 5, 10, 6, 1,
        13, 0, 11, 7, 4, 9, 1, 10, 14, 3, 5, 12, 2, 15, 8, 6,
        1, 4, 11, 13, 12, 3, 7, 14, 10, 15, 6, 8, 0, 5, 9, 2,
        6, 11, 13, 8, 1, 4, 10, 7, 9, 5, 0, 15, 14, 2, 3, 12,
    ],
    [
        13, 2, 8, 4, 6, 15, 11, 1, 10, 9, 3, 14, 5, 0, 12, 7,
        1, 15, 13, 8, 10, 3, 7, 4, 12, 5, 6, 11, 0, 14, 9, 2,
        7, 11, 4, 1, 9, 12, 14, 2, 0, 6, 10, 13, 15, 3, 5, 8,
        2, 1, 14, 7, 4, 10, 8, 13, 15, 12, 9, 0, 3, 5, 6, 11,
    ],
];

#[inline]
fn permute(val: u64, in_bits: u32, table: &[u8]) -> u64 {
    let mut out = 0u64;
    for &pos in table {
        let bit = (val >> (in_bits - u32::from(pos))) & 1;
        out = (out << 1) | bit;
    }
    out
}

struct DesSubkeys([u64; 16]);

impl Drop for DesSubkeys {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        self.0.zeroize();
    }
}

fn des_key_schedule(key_8: &[u8; 8]) -> DesSubkeys {
    let k64 = u64::from_be_bytes(*key_8);
    let k56 = permute(k64, 64, &DES_PC1);
    let mut c = ((k56 >> 28) & 0x0FFF_FFFF) as u32;
    let mut d = (k56 & 0x0FFF_FFFF) as u32;
    let mut subkeys = [0u64; 16];
    for (i, &shift) in DES_SHIFTS.iter().enumerate() {
        c = ((c << shift) | (c >> (28 - shift))) & 0x0FFF_FFFF;
        d = ((d << shift) | (d >> (28 - shift))) & 0x0FFF_FFFF;
        let cd = ((u64::from(c)) << 28) | u64::from(d);
        subkeys[i] = permute(cd, 56, &DES_PC2);
    }
    DesSubkeys(subkeys)
}

fn des_feistel(r: u32, subkey48: u64) -> u32 {
    let expanded = permute(u64::from(r), 32, &DES_E) ^ subkey48;
    let mut s_out = 0u32;
    for (box_idx, sbox) in DES_SBOX.iter().enumerate() {
        let chunk = ((expanded >> (42 - box_idx * 6)) & 0x3F) as usize;
        let row = ((chunk & 0x20) >> 4) | (chunk & 0x01);
        let col = (chunk >> 1) & 0x0F;
        let val = u32::from(sbox[row * 16 + col]);
        s_out = (s_out << 4) | val;
    }
    permute(u64::from(s_out), 32, &DES_P) as u32
}

fn des_ecb_block(key_8: &[u8; 8], block: &[u8; 8], encrypt: bool) -> [u8; 8] {
    let subkeys = des_key_schedule(key_8);
    let inp = u64::from_be_bytes(*block);
    let ip = permute(inp, 64, &DES_IP);
    let mut l = (ip >> 32) as u32;
    let mut r = ip as u32;
    for round in 0..16 {
        let sk = if encrypt {
            subkeys.0[round]
        } else {
            subkeys.0[15 - round]
        };
        let next_r = l ^ des_feistel(r, sk);
        l = r;
        r = next_r;
    }
    let pre = (u64::from(r) << 32) | u64::from(l);
    permute(pre, 64, &DES_FP).to_be_bytes()
}

pub(crate) fn tdes_ecb_encrypt_block(key_24: &[u8; 24], block: &[u8; 8]) -> [u8; 8] {
    let k1: &[u8; 8] = key_24[0..8].try_into().unwrap();
    let k2: &[u8; 8] = key_24[8..16].try_into().unwrap();
    let k3: &[u8; 8] = key_24[16..24].try_into().unwrap();
    let s1 = des_ecb_block(k1, block, true);
    let s2 = des_ecb_block(k2, &s1, false);
    des_ecb_block(k3, &s2, true)
}

pub(crate) fn tdes_ecb_decrypt_block(key_24: &[u8; 24], block: &[u8; 8]) -> [u8; 8] {
    let k1: &[u8; 8] = key_24[0..8].try_into().unwrap();
    let k2: &[u8; 8] = key_24[8..16].try_into().unwrap();
    let k3: &[u8; 8] = key_24[16..24].try_into().unwrap();
    let s1 = des_ecb_block(k3, block, false);
    let s2 = des_ecb_block(k2, &s1, true);
    des_ecb_block(k1, &s2, false)
}

/// Mutual authentication against PIV Management Key slot `0x9B` via `GENERAL AUTHENTICATE`
/// (`00 87 03 9B`) witness/challenge protocol (NIST SP 800-73-4 Part 2 §3.2.4).
pub fn authenticate_management_key_9b(
    card: &mut dyn PivCardTransport,
    mgmt_key_24: &[u8],
) -> Result<(), String> {
    if mgmt_key_24.len() != 24 {
        return Err(format!(
            "PIV 9B management key must be 24 bytes (got {})",
            mgmt_key_24.len()
        ));
    }
    let mut key_copy = ZeroizingBytes::<24>::zeroed();
    key_copy.copy_from_slice(mgmt_key_24);

    let tx = PivTxGuard::begin(card);

    // Step 1: Request 8-byte encrypted witness from card (`7C 02 80 00`)
    let req_witness = encode_tlv(0x7C, &[0x80, 0x00])?;
    let resp1 = ZeroizingVec::new(transmit_apdu_chained(
        tx.card,
        0x00,
        0x87,
        PIV_ALG_3DES_ECB,
        PIV_KEY_MGMT,
        &req_witness,
        true,
    )?);
    let dyn1 = ZeroizingVec::new(parse_ber_tlv_find(&resp1, 0x7C).unwrap_or_else(|| resp1.to_vec()));
    let enc_witness = ZeroizingVec::new(
        parse_ber_tlv_find(&dyn1, 0x80)
            .ok_or_else(|| "PIV 9B GENERAL AUTHENTICATE step 1 missing 0x80 witness".to_owned())?,
    );
    if enc_witness.len() != 8 {
        return Err(format!(
            "PIV 9B witness length must be 8 bytes (got {})",
            enc_witness.len()
        ));
    }
    let enc_w_block: [u8; 8] = (*enc_witness).as_slice().try_into().unwrap();
    let witness = ZeroizingBytes::new(tdes_ecb_decrypt_block(&key_copy, &enc_w_block));

    // Step 2: Send decrypted witness (0x80) + host challenge (0x81)
    let mut challenge = ZeroizingBytes::<8>::zeroed();
    rand::rng().fill_bytes(&mut *challenge);
    let expected_resp = ZeroizingBytes::new(tdes_ecb_encrypt_block(&key_copy, &challenge));

    let mut inner2 = ZeroizingVec::with_capacity(20);
    inner2.extend_from_slice(&encode_tlv(0x80, witness.as_ref())?);
    inner2.extend_from_slice(&encode_tlv(0x81, challenge.as_ref())?);
    let body2 = ZeroizingVec::new(encode_tlv(0x7C, &inner2)?);

    let resp2 = ZeroizingVec::new(transmit_apdu_chained(
        tx.card,
        0x00,
        0x87,
        PIV_ALG_3DES_ECB,
        PIV_KEY_MGMT,
        &body2,
        true,
    )?);
    let dyn2 = ZeroizingVec::new(parse_ber_tlv_find(&resp2, 0x7C).unwrap_or_else(|| resp2.to_vec()));
    let card_resp = ZeroizingVec::new(
        parse_ber_tlv_find(&dyn2, 0x82)
            .ok_or_else(|| "PIV 9B GENERAL AUTHENTICATE step 2 missing 0x82 response".to_owned())?,
    );
    if card_resp.len() != 8 || card_resp.as_slice().ct_eq(expected_resp.as_ref()).unwrap_u8() != 1 {
        return Err("PIV 9B management key mutual authentication failed (response mismatch)".into());
    }
    Ok(())
}

// ============================================================================
// Compact KuKu X.509 v3 Certificate Codec (OIDs 1.3.6.1.4.1.62990.1.1..4)
// ============================================================================

const OID_KUKU_CLOUD_URL: [u8; 10] = [0x2B, 0x06, 0x01, 0x04, 0x01, 0x83, 0xEC, 0x0E, 0x01, 0x01];
const OID_KUKU_KEY_ID: [u8; 10] = [0x2B, 0x06, 0x01, 0x04, 0x01, 0x83, 0xEC, 0x0E, 0x01, 0x02];
const OID_KUKU_USER_HASH: [u8; 10] = [0x2B, 0x06, 0x01, 0x04, 0x01, 0x83, 0xEC, 0x0E, 0x01, 0x03];
const OID_KUKU_KM_SLOT: [u8; 10] = [0x2B, 0x06, 0x01, 0x04, 0x01, 0x83, 0xEC, 0x0E, 0x01, 0x04];

const OID_EC_PUBLIC_KEY: [u8; 7] = [0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x02, 0x01];
const OID_PRIME256V1: [u8; 8] = [0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x03, 0x01, 0x07];

fn der_wrap(tag: u8, body: &[u8]) -> Result<Vec<u8>, String> {
    encode_tlv(tag, body)
}

fn encode_positive_der_int(raw: &[u8]) -> Result<Vec<u8>, String> {
    let mut trimmed = raw;
    while trimmed.len() > 1 && trimmed[0] == 0x00 {
        trimmed = &trimmed[1..];
    }
    let mut body = Vec::with_capacity(trimmed.len() + 1);
    if trimmed.is_empty() {
        body.push(0x01);
    } else {
        if trimmed[0] & 0x80 != 0 {
            body.push(0x00);
        }
        body.extend_from_slice(trimmed);
    }
    der_wrap(0x02, &body)
}

fn der_extension(oid: &[u8], raw_extn_value: &[u8]) -> Result<Vec<u8>, String> {
    let mut body = der_wrap(0x06, oid)?;
    body.extend_from_slice(&der_wrap(0x04, raw_extn_value)?);
    der_wrap(0x30, &body)
}

/// Builds a compact DER-encoded X.509 v3 KuKu PIV Identity certificate (`<= 650 bytes`)
/// embedding `cloud_url`, `key_id`, `user_id_hash`, and paired key-management slot.
pub fn build_compact_kuku_x509_cert(
    cloud_url: &str,
    key_id: &str,
    user_id: &str,
    km_slot: PivSlot,
    subject_pub_sec1: &[u8],
    serial_bytes: &[u8],
) -> Result<Vec<u8>, String> {
    if subject_pub_sec1.len() != 65 || subject_pub_sec1[0] != 0x04 {
        return Err("subject P-256 public key must be 65-byte uncompressed SEC1".into());
    }
    let user_hash = Sha256::digest(format!("{}|{}", user_id.trim(), key_id.trim()).as_bytes());
    let cn_val = format!("kuku-piv:{}", key_id.trim());

    let serial_der = encode_positive_der_int(serial_bytes)?;

    // Version [0] EXPLICIT INTEGER 2 (v3)
    let version = der_wrap(0xA0, &der_wrap(0x02, &[0x02])?)?;
    // AlgId: ecdsa-with-SHA256 (1.2.840.10045.4.3.2)
    let ecdsa_sha256_oid = [0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x04, 0x03, 0x02];
    let sig_alg = der_wrap(0x30, &der_wrap(0x06, &ecdsa_sha256_oid)?)?;
    // Name: CN=<cn_val>
    let cn_oid = [0x55, 0x04, 0x03];
    let mut atv = der_wrap(0x06, &cn_oid)?;
    atv.extend_from_slice(&der_wrap(0x0C, cn_val.as_bytes())?);
    let rdn = der_wrap(0x31, &der_wrap(0x30, &atv)?)?;
    let name = der_wrap(0x30, &rdn)?;
    // Validity: 2026-01-01 to 2046-01-01 UTCTime
    let mut val_body = der_wrap(0x17, b"260101000000Z")?;
    val_body.extend_from_slice(&der_wrap(0x17, b"460101000000Z")?);
    let validity = der_wrap(0x30, &val_body)?;

    // SubjectPublicKeyInfo: ecPublicKey (1.2.840.10045.2.1) + prime256v1 (1.2.840.10045.3.1.7)
    let mut spki_alg_body = der_wrap(0x06, &OID_EC_PUBLIC_KEY)?;
    spki_alg_body.extend_from_slice(&der_wrap(0x06, &OID_PRIME256V1)?);
    let spki_alg = der_wrap(0x30, &spki_alg_body)?;
    let mut bit_str = Vec::with_capacity(66);
    bit_str.push(0x00);
    bit_str.extend_from_slice(subject_pub_sec1);
    let mut spki_body = spki_alg;
    spki_body.extend_from_slice(&der_wrap(0x03, &bit_str)?);
    let spki = der_wrap(0x30, &spki_body)?;

    // Extensions [3] EXPLICIT SEQUENCE OF Extension
    let km_ref = km_slot.key_ref();
    let km_int_bytes: &[u8] = if km_ref >= 0x80 { &[0x00, km_ref] } else { &[km_ref] };

    let mut exts_body = Vec::new();
    exts_body.extend_from_slice(&der_extension(
        &OID_KUKU_CLOUD_URL,
        &der_wrap(0x0C, cloud_url.trim().as_bytes())?,
    )?);
    exts_body.extend_from_slice(&der_extension(
        &OID_KUKU_KEY_ID,
        &der_wrap(0x0C, key_id.trim().as_bytes())?,
    )?);
    exts_body.extend_from_slice(&der_extension(
        &OID_KUKU_USER_HASH,
        &der_wrap(0x04, &user_hash[..16])?,
    )?);
    exts_body.extend_from_slice(&der_extension(
        &OID_KUKU_KM_SLOT,
        &der_wrap(0x02, km_int_bytes)?,
    )?);
    let extensions = der_wrap(0xA3, &der_wrap(0x30, &exts_body)?)?;

    let mut tbs_body = Vec::new();
    tbs_body.extend_from_slice(&version);
    tbs_body.extend_from_slice(&serial_der);
    tbs_body.extend_from_slice(&sig_alg);
    tbs_body.extend_from_slice(&name);
    tbs_body.extend_from_slice(&validity);
    tbs_body.extend_from_slice(&name);
    tbs_body.extend_from_slice(&spki);
    tbs_body.extend_from_slice(&extensions);
    let tbs = der_wrap(0x30, &tbs_body)?;

    // Self-contained structural ECDSA DER signature placeholder: SEQUENCE { INTEGER r, INTEGER s }
    let r_digest = Sha256::digest(&tbs);
    let mut s_input = Vec::with_capacity(tbs.len() + 4);
    s_input.extend_from_slice(&tbs);
    s_input.extend_from_slice(b":sig");
    let s_digest = Sha256::digest(&s_input);

    let mut ecdsa_sig_body = encode_positive_der_int(&r_digest)?;
    ecdsa_sig_body.extend_from_slice(&encode_positive_der_int(&s_digest)?);
    let ecdsa_sig_der = der_wrap(0x30, &ecdsa_sig_body)?;

    let mut sig_bits = Vec::with_capacity(1 + ecdsa_sig_der.len());
    sig_bits.push(0x00);
    sig_bits.extend_from_slice(&ecdsa_sig_der);

    let mut cert_body = tbs;
    cert_body.extend_from_slice(&sig_alg);
    cert_body.extend_from_slice(&der_wrap(0x03, &sig_bits)?);
    der_wrap(0x30, &cert_body)
}

/// Parses a compact KuKu X.509 v3 DER certificate by walking its canonical ASN.1 DER structure.
pub fn parse_kuku_x509_cert(cert_der: &[u8]) -> Option<ParsedKukuPivCert> {
    let (cert_tag, cert_body, cert_end) = read_ber_tlv_at(cert_der, 0)?;
    if cert_tag != 0x30 || cert_end != cert_der.len() {
        return None;
    }
    let cert_children = iter_ber_tlvs(cert_body).ok()?;
    let (tbs_tag, tbs_body) = *cert_children.first()?;
    if tbs_tag != 0x30 {
        return None;
    }
    let tbs_children = iter_ber_tlvs(tbs_body).ok()?;

    // Locate SPKI and `[3] EXPLICIT extensions` sequentially inside TBSCertificate:
    // optional [0] version, serial (0x02), sigAlg (0x30), issuer (0x30), validity (0x30), subject (0x30), spki (0x30), ..., [3] (0xA3)
    let mut idx = 0usize;
    if tbs_children.get(idx).is_some_and(|(t, _)| *t == 0xA0) {
        idx += 1;
    }
    // serialNumber, signature, issuer, validity, subject
    if tbs_children.get(idx)?.0 != 0x02 {
        return None;
    }
    idx += 1;
    for _ in 0..4 {
        if tbs_children.get(idx)?.0 != 0x30 {
            return None;
        }
        idx += 1;
    }
    let (spki_tag, spki_body) = *tbs_children.get(idx)?;
    if spki_tag != 0x30 {
        return None;
    }
    idx += 1;

    let spki_children = iter_ber_tlvs(spki_body).ok()?;
    let subject_pub_sec1_hex = if spki_children.len() >= 2
        && spki_children[0].0 == 0x30
        && spki_children[1].0 == 0x03
    {
        let alg_children = iter_ber_tlvs(spki_children[0].1).ok()?;
        let is_p256 = alg_children.len() >= 2
            && alg_children[0] == (0x06, &OID_EC_PUBLIC_KEY[..])
            && alg_children[1] == (0x06, &OID_PRIME256V1[..]);
        let bits = spki_children[1].1;
        if is_p256 && bits.len() == 66 && bits[0] == 0x00 && bits[1] == 0x04 {
            kuku_proto::hex_encode(&bits[1..])
        } else {
            String::new()
        }
    } else {
        String::new()
    };

    // Find `[3] EXPLICIT extensions` (`0xA3`) among remaining TBSCertificate fields
    let exts_wrapper = tbs_children[idx..]
        .iter()
        .find(|(t, _)| *t == 0xA3)
        .map(|(_, body)| *body)?;
    let exts_seq = iter_ber_tlvs(exts_wrapper).ok()?;
    let (seq_tag, exts_body) = *exts_seq.first()?;
    if seq_tag != 0x30 {
        return None;
    }
    let ext_entries = iter_ber_tlvs(exts_body).ok()?;

    let mut cloud_url_val: Option<&[u8]> = None;
    let mut key_id_val: Option<&[u8]> = None;
    let mut user_hash_val: Option<&[u8]> = None;
    let mut km_slot_val: Option<&[u8]> = None;

    for (ext_tag, ext_body) in ext_entries {
        if ext_tag != 0x30 {
            continue;
        }
        let fields = iter_ber_tlvs(ext_body).ok()?;
        let (oid_tag, oid_bytes) = *fields.first()?;
        if oid_tag != 0x06 {
            continue;
        }
        let val_idx = if fields.get(1).is_some_and(|(t, _)| *t == 0x01) {
            2
        } else {
            1
        };
        let (val_tag, extn_value) = *fields.get(val_idx)?;
        if val_tag != 0x04 {
            continue;
        }
        if oid_bytes == OID_KUKU_CLOUD_URL {
            cloud_url_val = Some(extn_value);
        } else if oid_bytes == OID_KUKU_KEY_ID {
            key_id_val = Some(extn_value);
        } else if oid_bytes == OID_KUKU_USER_HASH {
            user_hash_val = Some(extn_value);
        } else if oid_bytes == OID_KUKU_KM_SLOT {
            km_slot_val = Some(extn_value);
        }
    }

    let (_, url_bytes, _) = read_ber_tlv_at(cloud_url_val?, 0)?;
    let cloud_url = std::str::from_utf8(url_bytes).ok()?.to_owned();

    let (_, kid_bytes, _) = read_ber_tlv_at(key_id_val?, 0)?;
    let key_id = std::str::from_utf8(kid_bytes).ok()?.to_owned();

    let (_, uh_bytes, _) = read_ber_tlv_at(user_hash_val?, 0)?;
    let user_hash_hex = kuku_proto::hex_encode(uh_bytes);

    let km_slot = if let Some(km_der) = km_slot_val
        && let Some((0x02, km_bytes, _)) = read_ber_tlv_at(km_der, 0)
        && let Some(&b) = km_bytes.last()
    {
        format!("{b:02X}")
    } else {
        "9D".to_owned()
    };

    let pub_fp_hex = if !subject_pub_sec1_hex.is_empty()
        && let Ok(raw_pub) = kuku_proto::hex_decode_vec(&subject_pub_sec1_hex)
    {
        kuku_proto::hex_encode(&Sha256::digest(&raw_pub))
    } else {
        String::new()
    };

    Some(ParsedKukuPivCert {
        cloud_url,
        key_id,
        user_hash_hex,
        km_slot,
        subject_pub_sec1_hex,
        pub_fp_hex,
        der_len: cert_der.len(),
    })
}

pub fn inspect_slot_occupancy(
    card: &mut dyn PivCardTransport,
    slot: PivSlot,
) -> Result<SlotOccupancy, String> {
    let Some(der) = read_slot_cert_der(card, slot)? else {
        return Ok(SlotOccupancy::Empty);
    };
    if let Some(parsed) = parse_kuku_x509_cert(&der) {
        Ok(SlotOccupancy::KukuManaged(parsed))
    } else {
        Ok(SlotOccupancy::ForeignCorporateCert)
    }
}

/// Inspects candidate PIV slot pairs (`9A/9D` -> `82/83` -> `84/85`), automatically avoiding
/// overwriting foreign corporate smartcard certificates (`docs/22` §1.1 & §4.2).
pub fn select_available_piv_slot_pair(
    card: &mut dyn PivCardTransport,
) -> Result<(PivSlotPair, bool), String> {
    let mut skipped_corporate = false;
    for pair in CANDIDATE_SLOT_PAIRS {
        let auth_occ = inspect_slot_occupancy(card, pair.auth_slot)?;
        let km_occ = inspect_slot_occupancy(card, pair.km_slot)?;
        if matches!(auth_occ, SlotOccupancy::ForeignCorporateCert)
            || matches!(km_occ, SlotOccupancy::ForeignCorporateCert)
        {
            skipped_corporate = true;
            continue;
        }
        return Ok((pair, skipped_corporate));
    }
    Err("安全密钥上可用 PIV 槽位（9A/9D、82/83、84/85）均已被非 KuKu 证书占用".into())
}

/// Scans `9A`, `82`, `84` for an existing KuKu PIV Identity certificate.
pub fn find_enrolled_kuku_slot(
    card: &mut dyn PivCardTransport,
) -> Result<Option<(PivSlotPair, ParsedKukuPivCert)>, String> {
    for pair in CANDIDATE_SLOT_PAIRS {
        if let SlotOccupancy::KukuManaged(parsed) = inspect_slot_occupancy(card, pair.auth_slot)? {
            let km_slot = PivSlot::parse_str(&parsed.km_slot).unwrap_or(pair.km_slot);
            return Ok(Some((
                PivSlotPair {
                    auth_slot: pair.auth_slot,
                    km_slot,
                },
                parsed,
            )));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fips_46_3_des_and_3des_ecb_nist_kat_pass() {
        // FIPS 46-3 / NIST SP 800-20 single-DES KAT (equivalent to 3DES with K1=K2=K3)
        let key1 = [0x01, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF];
        let pt1 = *b"Now is t";
        let ct1 = des_ecb_block(&key1, &pt1, true);
        assert_eq!(ct1, [0x3F, 0xA4, 0x0E, 0x8A, 0x98, 0x4D, 0x48, 0x15]);
        assert_eq!(des_ecb_block(&key1, &ct1, false), pt1);

        let mut key24_same = [0u8; 24];
        key24_same[0..8].copy_from_slice(&key1);
        key24_same[8..16].copy_from_slice(&key1);
        key24_same[16..24].copy_from_slice(&key1);
        assert_eq!(tdes_ecb_encrypt_block(&key24_same, &pt1), ct1);
        assert_eq!(tdes_ecb_decrypt_block(&key24_same, &ct1), pt1);

        // 3-Key TDEA (EDE) KAT vectors (K1 != K2 != K3, cross-verified against OpenSSL des-ede3-ecb)
        let tdea_key: [u8; 24] = [
            0x01, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF,
            0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF, 0x01,
            0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF, 0x01, 0x23,
        ];
        let tdea_pt = *b"The quic";
        let expected_ct = [0x1C, 0xCF, 0x23, 0x86, 0x9D, 0x09, 0x33, 0x3E];
        let got_ct = tdes_ecb_encrypt_block(&tdea_key, &tdea_pt);
        assert_eq!(got_ct, expected_ct);
        assert_eq!(tdes_ecb_decrypt_block(&tdea_key, &got_ct), tdea_pt);

        let tdea_key2: [u8; 24] = [
            0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08,
            0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18,
            0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28,
        ];
        let tdea_pt2 = [0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77];
        let expected_ct2 = [0x57, 0xB7, 0xEC, 0x16, 0x1B, 0xFE, 0xB4, 0xFD];
        let got_ct2 = tdes_ecb_encrypt_block(&tdea_key2, &tdea_pt2);
        assert_eq!(got_ct2, expected_ct2);
        assert_eq!(tdes_ecb_decrypt_block(&tdea_key2, &got_ct2), tdea_pt2);
    }

    #[test]
    fn multi_byte_ber_tlv_and_0x83_lengths_roundtrip() {
        let mut buf = Vec::new();
        push_der_len(&mut buf, 0x1_2345).unwrap();
        assert_eq!(buf, vec![0x83, 0x01, 0x23, 0x45]);
        assert_eq!(parse_tlv_len(&buf, 0).unwrap(), (0x1_2345, 4));
        assert!(push_der_len(&mut buf, 0x100_0000).is_err());

        let tlv_a = encode_ber_tlv(0x7F49, &[0x86, 0x02, 0xAA, 0xBB]).unwrap();
        let tlv_b = encode_ber_tlv(0x5FC109, &[0x01, 0x02]).unwrap();
        let mut combined = Vec::new();
        combined.extend_from_slice(&tlv_a);
        combined.extend_from_slice(&tlv_b);
        assert_eq!(
            parse_ber_tlv_find(&combined, 0x7F49).unwrap(),
            vec![0x86, 0x02, 0xAA, 0xBB]
        );
        assert_eq!(
            parse_ber_tlv_find(&combined, 0x5FC109).unwrap(),
            vec![0x01, 0x02]
        );
    }

    #[test]
    fn compact_x509_cert_oid_62990_positive_der_int_and_ecdsa_sig_structure() {
        let mut fake_pub = vec![0x04u8];
        fake_pub.extend_from_slice(&[0x11u8; 64]);
        let der = build_compact_kuku_x509_cert(
            "https://api.kukuvm.com",
            "pivk_test_62990",
            "usr_1",
            PivSlot::Slot9D,
            &fake_pub,
            &[0x80, 0x01],
        )
        .unwrap();
        assert!(der.len() <= 650, "cert len {} > 650", der.len());
        // Verify exact OID 62990 encoding bytes (`83 EC 0E`), NOT `83 EC 1E`
        assert!(der.windows(3).any(|w| w == [0x83, 0xEC, 0x0E]));
        assert!(!der.windows(3).any(|w| w == [0x83, 0xEC, 0x1E]));

        // Verify signatureValue BIT STRING wraps a valid DER SEQUENCE { INTEGER r, INTEGER s }
        let (_, cert_body, _) = read_ber_tlv_at(&der, 0).unwrap();
        let top = iter_ber_tlvs(cert_body).unwrap();
        assert_eq!(top.len(), 3);
        assert_eq!(top[2].0, 0x03);
        let sig_bits = top[2].1;
        assert_eq!(sig_bits[0], 0x00);
        let (sig_seq_tag, sig_seq_body, sig_end) = read_ber_tlv_at(&sig_bits[1..], 0).unwrap();
        assert_eq!(sig_seq_tag, 0x30);
        assert_eq!(sig_end, sig_bits.len() - 1);
        let rs = iter_ber_tlvs(sig_seq_body).unwrap();
        assert_eq!(rs.len(), 2);
        assert_eq!(rs[0].0, 0x02);
        assert_eq!(rs[1].0, 0x02);
        assert_eq!(rs[0].1[0] & 0x80, 0, "r must be positive DER INTEGER");
        assert_eq!(rs[1].1[0] & 0x80, 0, "s must be positive DER INTEGER");

        let parsed = parse_kuku_x509_cert(&der).unwrap();
        assert_eq!(parsed.km_slot, "9D");
        assert_eq!(parsed.key_id, "pivk_test_62990");
    }
}
