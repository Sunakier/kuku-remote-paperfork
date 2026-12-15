//! Dual-Transport QR Code Login (`扫码登录`) for HarmonyOS NEXT (`phone` / `tablet` / `2in1`).
//!
//! Supports both:
//! - **Scanner role (HarmonyOS NEXT phone/tablet)**: `scan_qr_login_uri` & `confirm_qr_login_uri`
//!   authorizing a desktop PC/Mac over Cloud `/v1/auth/qr/*` + 0ms local LAN HTTP `/qr/confirm`.
//! - **Display role (HarmonyOS PC `2in1` / tablet)**: `start_desktop_qr_login` & `poll_desktop_qr_login`
//!   generating a `kukuremote://qrlogin?...` challenge with dual Cloud + LAN listeners.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kuku_proto::{
    CloudLoginResponse, CloudQrConfirmRequest, CloudQrCreateRequest, CloudQrStatusResponse,
    DEFAULT_OFFICIAL_CLOUD_URL, DeviceMeshLease, DeviceTrustMode, EntitlementPolicy,
    MeshDeviceRegistration, RemoteNodeKind, percent_decode, percent_encode,
};
use kuku_remote::{CloudClient, detect_local_lan_ips, now_epoch_ms};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::watch;

use crate::{AccountSessionView, OhosRemoteRuntime};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopQrLoginChallengeView {
    pub qr_id: String,
    pub qr_uri: String,
    pub expires_at_ms: u64,
    pub status: String,
    pub scanner_email: Option<String>,
    pub scanner_name: Option<String>,
    pub trust_mode: String,
    pub idle_timeout_mins: u32,
    pub session: Option<AccountSessionView>,
    #[serde(default)]
    pub lan_only: bool,
    #[serde(default)]
    pub cloud_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScannedQrLoginInfo {
    pub qr_uri: String,
    pub qr_id: String,
    pub desktop_device_id: String,
    pub desktop_name: String,
    pub os_platform: String,
    pub lan_addrs: Vec<String>,
    pub cloud_qr_id: Option<String>,
    pub cloud_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LanQrScanBody {
    id: String,
    nonce: String,
    scanner_email: Option<String>,
    scanner_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LanQrConfirmBody {
    id: String,
    nonce: String,
    trust_mode: DeviceTrustMode,
    idle_timeout_mins: u32,
    login: CloudLoginResponse,
    cloud_url: Option<String>,
}

pub struct ActiveOhosQrChallenge {
    pub qr_id: String,
    pub nonce: String,
    pub qr_uri: String,
    pub expires_at_ms: u64,
    pub cloud_url: String,
    pub cloud_qr_id: Option<String>,
    pub cloud_secret: Option<String>,
    pub status: String,
    pub scanner_email: Option<String>,
    pub scanner_name: Option<String>,
    pub trust_mode: DeviceTrustMode,
    pub idle_timeout_mins: u32,
    pub confirmed_login: Option<(CloudLoginResponse, Option<String>)>,
    pub cloud_error: Option<String>,
    pub shutdown_tx: watch::Sender<bool>,
}

fn parse_query_map(query: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(percent_decode(k), percent_decode(v));
        }
    }
    map
}

fn is_official_default_cloud_origin(url: &str) -> bool {
    let trimmed = url.trim().trim_end_matches('/');
    trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case(DEFAULT_OFFICIAL_CLOUD_URL.trim_end_matches('/'))
        || trimmed.eq_ignore_ascii_case("https://api.kukuvm.com")
        || trimmed.eq_ignore_ascii_case("https://cloud.kukuvm.com")
        || trimmed.eq_ignore_ascii_case("https://control-remote.kukuvm.com")
}

pub fn parse_qr_login_uri(raw: &str) -> Result<(ScannedQrLoginInfo, String, String), String> {
    let trimmed = raw.trim();
    let query = if let Some((_, q)) = trimmed.split_once("qrlogin?") {
        q
    } else if trimmed.contains("cid=") || (trimmed.contains("id=") && trimmed.contains("dev=")) {
        trimmed.trim_start_matches('?')
    } else {
        return Err("无效的 KuKu 远程登录二维码".into());
    };
    let map = parse_query_map(query);
    let cloud_qr_id = map
        .get("cid")
        .cloned()
        .filter(|s| !s.is_empty())
        .or_else(|| map.get("id").filter(|s| s.starts_with("qr_")).cloned());
    let qr_id = map
        .get("id")
        .cloned()
        .filter(|s| !s.is_empty() && s != "1")
        .or_else(|| cloud_qr_id.clone())
        .ok_or_else(|| "二维码缺少会话标识".to_owned())?;
    let nonce = map.get("n").cloned().unwrap_or_default();
    let desktop_device_id = map
        .get("dev")
        .cloned()
        .filter(|s| !s.is_empty() && s != "w")
        .or_else(|| cloud_qr_id.as_ref().map(|_| "cloud".to_owned()))
        .ok_or_else(|| "二维码缺少目标设备标识".to_owned())?;
    let os_platform = map
        .get("os")
        .cloned()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "macos".into());
    let default_name = if os_platform.eq_ignore_ascii_case("linux_server") {
        "KuKu Linux Server"
    } else {
        "KuKu Desktop"
    };
    let desktop_name = map
        .get("name")
        .cloned()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default_name.into());
    let pubkey_hex = map.get("pk").cloned().unwrap_or_default();
    let lan_addrs: Vec<String> = map
        .get("lan")
        .map(|s| {
            s.split(',')
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let cloud_url = map
        .get("cloud")
        .cloned()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_OFFICIAL_CLOUD_URL.to_owned());

    Ok((
        ScannedQrLoginInfo {
            qr_uri: trimmed.to_owned(),
            qr_id,
            desktop_device_id,
            desktop_name,
            os_platform,
            lan_addrs,
            cloud_qr_id,
            cloud_url,
        },
        nonce,
        pubkey_hex,
    ))
}

fn node_kind_from_os(os: &str) -> RemoteNodeKind {
    match os.trim().to_ascii_lowercase().as_str() {
        "macos" => RemoteNodeKind::MacOsDesktop,
        "linux_server" => RemoteNodeKind::LinuxServer,
        "linux" => RemoteNodeKind::LinuxDesktop,
        "windows" => RemoteNodeKind::WindowsDesktop,
        "harmonyos_desktop" | "harmonyos_2in1" | "ohos_2in1" => RemoteNodeKind::HarmonyOsDesktop,
        "harmonyos" | "ohos" | "harmonyos_mobile" => RemoteNodeKind::HarmonyOsMobile,
        _ => RemoteNodeKind::MacOsDesktop,
    }
}

async fn write_http_json(stream: &mut tokio::net::TcpStream, status: u16, body: &str) {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        _ => "Error",
    };
    let resp = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: POST, OPTIONS\r\nAccess-Control-Allow-Headers: content-type\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes()).await;
    let _ = stream.flush().await;
}

pub async fn start_qr_challenge(
    rt: &OhosRemoteRuntime,
    cloud_url: Option<String>,
) -> Result<DesktopQrLoginChallengeView, String> {
    if let Ok(mut slot) = rt.qr_challenge.lock()
        && let Some(prev) = slot.take()
    {
        let _ = prev.shutdown_tx.send(true);
    }

    let resolved_cloud = cloud_url
        .map(|s| s.trim().trim_end_matches('/').to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| rt.active_cloud_url());

    let qr_id = format!("kqr_{}", &uuid::Uuid::new_v4().simple().to_string()[..20]);
    let nonce = uuid::Uuid::new_v4().simple().to_string();
    let now = now_epoch_ms();
    let expires_at_ms = now + 180_000;
    let device_id = rt.current_device_id();
    let pubkey_hex = rt.current_device_pubkey_hex();
    let device_name = rt.current_device_name();
    let os_label = rt.os_platform_tag();
    let node_kind = rt.node_kind();

    let listener = TcpListener::bind("0.0.0.0:0")
        .await
        .map_err(|e| format!("unable to bind local QR auth listener: {e}"))?;
    let local_port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    let lan_addrs: Vec<String> = detect_local_lan_ips(local_port)
        .into_iter()
        .take(3)
        .collect();

    let create_req = CloudQrCreateRequest {
        device_id: device_id.clone(),
        device_name: device_name.clone(),
        os_platform: os_label.clone(),
        node_kind,
        apk_flavor: None,
        public_key_hex: pubkey_hex.clone(),
    };
    let (cloud_qr_id, cloud_secret, cloud_create_err) = match tokio::time::timeout(
        Duration::from_millis(12_000),
        CloudClient::new(&resolved_cloud).qr_create(&create_req),
    )
    .await
    {
        Ok(Ok(c)) => (Some(c.qr_id), Some(c.secret), None),
        Ok(Err(e)) => (None, None, Some(e)),
        Err(_) => (None, None, Some("cloud qr_create timed out".to_owned())),
    };

    let cloud_tail = if is_official_default_cloud_origin(&resolved_cloud) {
        String::new()
    } else {
        format!("&cloud={}", percent_encode(&resolved_cloud))
    };
    let qr_uri = if let Some(ref cid) = cloud_qr_id
        && !cid.is_empty()
    {
        format!(
            "kukuremote://qrlogin?id=1&dev=w&os={}&cid={}{cloud_tail}",
            percent_encode(&os_label),
            percent_encode(cid),
        )
    } else {
        let ipv4_lan: Vec<&str> = lan_addrs
            .iter()
            .map(String::as_str)
            .filter(|a| !a.starts_with('['))
            .collect();
        let lan_csv = if ipv4_lan.is_empty() {
            lan_addrs.join(",")
        } else {
            ipv4_lan.join(",")
        };
        format!(
            "kukuremote://qrlogin?v=1&id={}&n={}&dev={}&name={}&os={}&pk={}&lan={}{cloud_tail}",
            percent_encode(&qr_id),
            percent_encode(&nonce),
            percent_encode(&device_id),
            percent_encode(&device_name),
            percent_encode(&os_label),
            percent_encode(&pubkey_hex),
            percent_encode(&lan_csv),
        )
    };

    let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
    let shared_slot: Arc<Mutex<Option<ActiveOhosQrChallenge>>> = Arc::clone(&rt.qr_challenge);
    let expected_id = qr_id.clone();
    let expected_nonce = nonce.clone();

    let is_lan_only = cloud_qr_id.as_ref().map(|c| c.is_empty()).unwrap_or(true);
    let initial_cloud_error = if is_lan_only {
        cloud_create_err.clone()
    } else {
        None
    };

    if let Ok(mut slot) = shared_slot.lock() {
        *slot = Some(ActiveOhosQrChallenge {
            qr_id: qr_id.clone(),
            nonce,
            qr_uri: qr_uri.clone(),
            expires_at_ms,
            cloud_url: resolved_cloud,
            cloud_qr_id,
            cloud_secret,
            status: "pending".into(),
            scanner_email: None,
            scanner_name: None,
            trust_mode: DeviceTrustMode::Trusted,
            idle_timeout_mins: 30,
            confirmed_login: None,
            cloud_error: initial_cloud_error.clone(),
            shutdown_tx,
        });
    }

    let slot_bg = Arc::clone(&shared_slot);
    tokio::spawn(async move {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(185);
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
                _ = tokio::time::sleep_until(deadline) => break,
                acc = listener.accept() => {
                    let Ok((mut sock, _)) = acc else { continue; };
                    let slot_conn = Arc::clone(&slot_bg);
                    let exp_id = expected_id.clone();
                    let exp_nonce = expected_nonce.clone();
                    tokio::spawn(async move {
                        let mut buf = vec![0u8; 32 * 1024];
                        let mut read_len = 0usize;
                        let mut header_end = None;
                        let mut content_len = 0usize;
                        let read_res = tokio::time::timeout(Duration::from_secs(4), async {
                            loop {
                                let n = sock.read(&mut buf[read_len..]).await.ok()?;
                                if n == 0 {
                                    break;
                                }
                                read_len += n;
                                if header_end.is_none()
                                    && let Some(pos) = buf[..read_len].windows(4).position(|w| w == b"\r\n\r\n")
                                {
                                    let hdr_str = String::from_utf8_lossy(&buf[..pos]);
                                    for line in hdr_str.lines() {
                                        if let Some((k, v)) = line.split_once(':')
                                            && k.trim().eq_ignore_ascii_case("content-length")
                                        {
                                            content_len = v.trim().parse::<usize>().unwrap_or(0);
                                        }
                                    }
                                    header_end = Some(pos + 4);
                                }
                                if let Some(he) = header_end
                                    && (read_len >= he + content_len || read_len >= buf.len())
                                {
                                    break;
                                }
                            }
                            Some(())
                        }).await;
                        if read_res.is_err() || header_end.is_none() {
                            return;
                        }
                        let he = header_end.unwrap();
                        let req_head = String::from_utf8_lossy(&buf[..he]).into_owned();
                        let first_line = req_head.lines().next().unwrap_or("");
                        if first_line.starts_with("OPTIONS ") {
                            write_http_json(&mut sock, 204, "").await;
                            return;
                        }
                        let body_slice = &buf[he..read_len.min(he + content_len)];
                        if first_line.starts_with("POST /qr/scan") {
                            let Ok(parsed) = serde_json::from_slice::<LanQrScanBody>(body_slice) else {
                                write_http_json(&mut sock, 400, r#"{"error":"bad json"}"#).await;
                                return;
                            };
                            if parsed.id != exp_id || parsed.nonce != exp_nonce {
                                write_http_json(&mut sock, 401, r#"{"error":"invalid qr nonce"}"#).await;
                                return;
                            }
                            if let Ok(mut g) = slot_conn.lock()
                                && let Some(ref mut ch) = *g
                                && ch.qr_id == exp_id
                                && ch.status == "pending"
                            {
                                ch.status = "scanned".into();
                                ch.scanner_email = parsed.scanner_email;
                                ch.scanner_name = parsed.scanner_name;
                            }
                            write_http_json(&mut sock, 200, r#"{"ok":true}"#).await;
                        } else if first_line.starts_with("POST /qr/confirm") {
                            let Ok(parsed) = serde_json::from_slice::<LanQrConfirmBody>(body_slice) else {
                                write_http_json(&mut sock, 400, r#"{"error":"bad json"}"#).await;
                                return;
                            };
                            if parsed.id != exp_id || parsed.nonce != exp_nonce {
                                write_http_json(&mut sock, 401, r#"{"error":"invalid qr nonce"}"#).await;
                                return;
                            }
                            let mut accepted = false;
                            if let Ok(mut g) = slot_conn.lock()
                                && let Some(ref mut ch) = *g
                                && ch.qr_id == exp_id
                                && ch.expires_at_ms > now_epoch_ms()
                            {
                                ch.status = "confirmed".into();
                                ch.trust_mode = parsed.trust_mode;
                                ch.idle_timeout_mins = parsed.idle_timeout_mins.clamp(5, 720);
                                ch.confirmed_login = Some((parsed.login, parsed.cloud_url));
                                accepted = true;
                            }
                            if accepted {
                                write_http_json(&mut sock, 200, r#"{"ok":true}"#).await;
                            } else {
                                write_http_json(&mut sock, 400, r#"{"error":"qr expired"}"#).await;
                            }
                        } else {
                            write_http_json(&mut sock, 404, r#"{"error":"not found"}"#).await;
                        }
                    });
                }
            }
        }
    });

    Ok(DesktopQrLoginChallengeView {
        qr_id,
        qr_uri,
        expires_at_ms,
        status: "pending".into(),
        scanner_email: None,
        scanner_name: None,
        trust_mode: "trusted".into(),
        idle_timeout_mins: 30,
        session: None,
        lan_only: is_lan_only,
        cloud_error: initial_cloud_error,
    })
}

pub async fn poll_qr_challenge(
    qr_id: &str,
    rt: &OhosRemoteRuntime,
) -> Result<DesktopQrLoginChallengeView, String> {
    let now = now_epoch_ms();
    let (
        qr_uri,
        expires_at_ms,
        mut status,
        mut scanner_email,
        mut scanner_name,
        mut trust_mode,
        mut idle_timeout_mins,
        mut ready_login,
        cloud_poll_info,
        lan_only,
        cloud_error,
    ) = {
        let Ok(mut g) = rt.qr_challenge.lock() else {
            return Err("qr lock poisoned".into());
        };
        let Some(ref mut ch) = *g else {
            return Ok(DesktopQrLoginChallengeView {
                qr_id: qr_id.to_owned(),
                qr_uri: String::new(),
                expires_at_ms: 0,
                status: "expired".into(),
                scanner_email: None,
                scanner_name: None,
                trust_mode: "trusted".into(),
                idle_timeout_mins: 30,
                session: None,
                lan_only: false,
                cloud_error: None,
            });
        };
        if ch.qr_id != qr_id || ch.expires_at_ms <= now {
            let uri_copy = ch.qr_uri.clone();
            let exp_copy = ch.expires_at_ms;
            if ch.expires_at_ms <= now {
                let _ = ch.shutdown_tx.send(true);
                *g = None;
            }
            return Ok(DesktopQrLoginChallengeView {
                qr_id: qr_id.to_owned(),
                qr_uri: uri_copy,
                expires_at_ms: exp_copy,
                status: "expired".into(),
                scanner_email: None,
                scanner_name: None,
                trust_mode: "trusted".into(),
                idle_timeout_mins: 30,
                session: None,
                lan_only: false,
                cloud_error: None,
            });
        }
        let cp = match (&ch.cloud_qr_id, &ch.cloud_secret) {
            (Some(cid), Some(csec)) if ch.confirmed_login.is_none() => {
                Some((ch.cloud_url.clone(), cid.clone(), csec.clone()))
            }
            _ => None,
        };
        (
            ch.qr_uri.clone(),
            ch.expires_at_ms,
            ch.status.clone(),
            ch.scanner_email.clone(),
            ch.scanner_name.clone(),
            ch.trust_mode,
            ch.idle_timeout_mins,
            ch.confirmed_login.take(),
            cp,
            ch.cloud_qr_id.is_none(),
            ch.cloud_error.clone(),
        )
    };

    if ready_login.is_none()
        && let Some((c_url, cid, csec)) = cloud_poll_info
        && let Ok(Ok(CloudQrStatusResponse {
            status: c_st,
            scanner_email: c_em,
            scanner_name: c_nm,
            trust_mode: c_tm,
            idle_timeout_mins: c_idle,
            login: c_login,
        })) = tokio::time::timeout(
            Duration::from_millis(5_000),
            CloudClient::new(&c_url).qr_status(&cid, &csec),
        )
        .await
    {
        if c_st == "scanned" && status == "pending" {
            status = "scanned".into();
            scanner_email = c_em.clone();
            scanner_name = c_nm.clone();
            if let Ok(mut g) = rt.qr_challenge.lock()
                && let Some(ref mut ch) = *g
                && ch.qr_id == qr_id
            {
                ch.status = "scanned".into();
                ch.scanner_email = c_em;
                ch.scanner_name = c_nm;
            }
        } else if c_st == "confirmed"
            && let Some(lg) = c_login
        {
            status = "confirmed".into();
            trust_mode = c_tm;
            idle_timeout_mins = c_idle.clamp(5, 720);
            ready_login = Some((lg, Some(c_url)));
        }
    }

    let tm_str = match trust_mode {
        DeviceTrustMode::Temporary => "temporary",
        DeviceTrustMode::Trusted => "trusted",
        DeviceTrustMode::PivPortable => "piv_portable",
    }
    .to_owned();

    if let Some((login_resp, login_cloud_url)) = ready_login {
        if let Ok(mut g) = rt.qr_challenge.lock()
            && let Some(prev) = g.take()
        {
            let _ = prev.shutdown_tx.send(true);
        }
        let session =
            rt.activate_login_response(login_resp, login_cloud_url, trust_mode, idle_timeout_mins);
        return Ok(DesktopQrLoginChallengeView {
            qr_id: qr_id.to_owned(),
            qr_uri,
            expires_at_ms,
            status: "confirmed".into(),
            scanner_email,
            scanner_name,
            trust_mode: tm_str,
            idle_timeout_mins,
            session: Some(session),
            lan_only: false,
            cloud_error: None,
        });
    }

    Ok(DesktopQrLoginChallengeView {
        qr_id: qr_id.to_owned(),
        qr_uri,
        expires_at_ms,
        status,
        scanner_email,
        scanner_name,
        trust_mode: tm_str,
        idle_timeout_mins,
        session: None,
        lan_only,
        cloud_error,
    })
}

async fn post_lan_json<T: Serialize>(addr: &str, path: &str, body: &T, timeout_ms: u64) -> bool {
    let Ok(payload) = serde_json::to_vec(body) else {
        return false;
    };
    let fut = async {
        let mut stream = tokio::net::TcpStream::connect(addr).await.ok()?;
        let req = format!(
            "POST {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            payload.len()
        );
        stream.write_all(req.as_bytes()).await.ok()?;
        stream.write_all(&payload).await.ok()?;
        stream.flush().await.ok()?;
        let mut resp = [0u8; 256];
        let n = stream.read(&mut resp).await.ok()?;
        if n == 0 {
            return None;
        }
        let head = String::from_utf8_lossy(&resp[..n]);
        let first = head.lines().next().unwrap_or("");
        if first.contains(" 200 ") || first.contains(" 204 ") {
            Some(())
        } else {
            None
        }
    };
    tokio::time::timeout(Duration::from_millis(timeout_ms), fut)
        .await
        .ok()
        .flatten()
        .is_some()
}

pub async fn scan_qr_login_uri(
    qr_uri: &str,
    rt: &OhosRemoteRuntime,
) -> Result<ScannedQrLoginInfo, String> {
    let (mut info, nonce, _) = parse_qr_login_uri(qr_uri)?;
    let acc = rt.snapshot_account();
    if !acc.signed_in {
        return Err("请先在鸿蒙端登录 KuKu 账号后再扫码授权电脑登录".into());
    }

    if let (Some(cid), Some(tok)) = (info.cloud_qr_id.clone(), acc.access_token.as_deref()) {
        let c_url = acc
            .cloud_url
            .as_deref()
            .unwrap_or(&info.cloud_url)
            .to_owned();
        match tokio::time::timeout(
            Duration::from_millis(8_000),
            CloudClient::new(&c_url).qr_scan(tok, &cid),
        )
        .await
        {
            Ok(Ok(val)) => {
                if let Some(nm) = val
                    .get("device_name")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    info.desktop_name = nm.to_owned();
                }
                if let Some(os) = val
                    .get("os_platform")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    info.os_platform = os.to_owned();
                }
                if let Some(did) = val
                    .get("device_id")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    info.desktop_device_id = did.to_owned();
                }
            }
            Ok(Err(err))
                if info.lan_addrs.is_empty()
                    && (err.contains("qr_scan_404") || err.contains("qr_scan_410")) =>
            {
                return Err("二维码已过期或无效，请刷新后重新扫码".into());
            }
            _ => {}
        }
    }

    let mut lan_ok = false;
    if !info.lan_addrs.is_empty() && !nonce.is_empty() {
        let body = LanQrScanBody {
            id: info.qr_id.clone(),
            nonce,
            scanner_email: acc.email.clone(),
            scanner_name: acc.display_name.clone(),
        };
        for addr in &info.lan_addrs {
            if post_lan_json(addr, "/qr/scan", &body, 900).await {
                lan_ok = true;
                break;
            }
        }
    }

    if info.cloud_qr_id.is_none() && !lan_ok {
        return Err("该二维码为仅局域网模式（远程电脑生成二维码时未能连接云端），当前鸿蒙设备与电脑不在同一局域网无法完成扫码。请检查远程电脑网络并刷新二维码后重试。".into());
    }

    Ok(info)
}

pub async fn confirm_qr_login_uri(
    qr_uri: &str,
    trust_mode: &str,
    idle_timeout_mins: u32,
    rt: &OhosRemoteRuntime,
) -> Result<(), String> {
    let (info, nonce, desktop_pk) = parse_qr_login_uri(qr_uri)?;
    let self_did = rt.current_device_id();
    if info.desktop_device_id != "cloud"
        && info.desktop_device_id != "w"
        && info.desktop_device_id == self_did
    {
        return Err("不能使用当前设备为自身扫码登录".into());
    }
    if let Ok(g) = rt.qr_challenge.lock()
        && let Some(ref active) = *g
        && (active.qr_id == info.qr_id
            || (active.cloud_qr_id.is_some() && active.cloud_qr_id == info.cloud_qr_id))
    {
        return Err("不能使用当前设备为自身扫码登录".into());
    }
    let acc = rt.snapshot_account();
    if !acc.signed_in {
        return Err("请先在鸿蒙端登录账号".into());
    }

    let mode_enum = if trust_mode.trim().eq_ignore_ascii_case("temporary") {
        DeviceTrustMode::Temporary
    } else {
        DeviceTrustMode::Trusted
    };
    let clamped_idle = idle_timeout_mins.clamp(5, 720);

    let mut cloud_confirmed = false;
    let mut cloud_err: Option<String> = None;
    if let (Some(cid), Some(tok)) = (info.cloud_qr_id.as_deref(), acc.access_token.as_deref()) {
        let c_url = acc.cloud_url.as_deref().unwrap_or(&info.cloud_url);
        match tokio::time::timeout(
            Duration::from_millis(10_000),
            CloudClient::new(c_url).qr_confirm(
                tok,
                cid,
                &CloudQrConfirmRequest {
                    trust_mode: mode_enum,
                    idle_timeout_mins: clamped_idle,
                },
            ),
        )
        .await
        {
            Ok(Ok(())) => {
                cloud_confirmed = true;
            }
            Ok(Err(err)) => {
                cloud_err = Some(err);
            }
            Err(_) => {
                cloud_err = Some("qr_confirm timed out".to_owned());
            }
        }
    }

    let mut lan_confirmed = false;
    if !info.lan_addrs.is_empty() && !nonce.is_empty() && !desktop_pk.is_empty() {
        let login_payload_opt: Option<(CloudLoginResponse, Option<String>)> =
            if let (Some(c_url), Some(tok), Some(phone_lease)) = (
                acc.cloud_url.clone(),
                acc.access_token.clone(),
                acc.lease.clone(),
            ) {
                let cli = CloudClient::new(&c_url);
                let reg = MeshDeviceRegistration {
                    device_id: info.desktop_device_id.clone(),
                    display_name: info.desktop_name.clone(),
                    os_platform: info.os_platform.clone(),
                    node_kind: node_kind_from_os(&info.os_platform),
                    apk_flavor: None,
                    public_key_hex: desktop_pk.clone(),
                    krp_port: 0,
                    lan_addrs: Vec::new(),
                    wan_addrs: Vec::new(),
                    wol_enabled: false,
                    wol_macs: Vec::new(),
                    wol_broadcast_addrs: Vec::new(),
                    requires_pin: false,
                    targets: Vec::new(),
                    ext: kuku_proto::KrpExtBag::new(),
                };
                let _ = cli.register_mesh_device_http(&tok, &reg).await;
                let (minted_lease, fresh_name, fresh_avatar, fresh_policy) = match cli
                    .refresh_policy(&tok, &info.desktop_device_id)
                    .await
                {
                    Ok(r) => (
                        r.lease,
                        if r.display_name.trim().is_empty() {
                            acc.display_name
                                .clone()
                                .unwrap_or(phone_lease.display_name.clone())
                        } else {
                            r.display_name
                        },
                        r.avatar,
                        r.policy,
                    ),
                    Err(_) => (
                        DeviceMeshLease {
                            device_id: info.desktop_device_id.clone(),
                            node_kind: node_kind_from_os(&info.os_platform),
                            apk_flavor: None,
                            display_name: info.desktop_name.clone(),
                            os_platform: info.os_platform.clone(),
                            public_key_hex: desktop_pk,
                            ..phone_lease.clone()
                        },
                        acc.display_name
                            .clone()
                            .unwrap_or(phone_lease.display_name.clone()),
                        acc.avatar.clone().unwrap_or_default(),
                        acc.policy.clone(),
                    ),
                };
                Some((
                    CloudLoginResponse {
                        user_id: phone_lease.user_id,
                        email: acc.email.clone().unwrap_or(phone_lease.email),
                        display_name: fresh_name,
                        avatar: fresh_avatar,
                        access_token: tok,
                        refresh_token: String::new(),
                        policy: fresh_policy,
                        lease: minted_lease,
                    },
                    Some(c_url),
                ))
            } else if let Some(email) = acc.email.clone() {
                let now = now_epoch_ms();
                let lease = DeviceMeshLease {
                    lease_id: format!("lan-qr-{}", uuid::Uuid::new_v4().simple()),
                    user_id: email.clone(),
                    email: email.clone(),
                    device_id: info.desktop_device_id.clone(),
                    node_kind: node_kind_from_os(&info.os_platform),
                    apk_flavor: None,
                    display_name: info.desktop_name.clone(),
                    os_platform: info.os_platform.clone(),
                    public_key_hex: desktop_pk,
                    policy: EntitlementPolicy::pioneer_free(),
                    issued_at_ms: now,
                    expires_at_ms: now + 7 * 86_400_000,
                    signature_hex: "lan-local".into(),
                };
                Some((
                    CloudLoginResponse {
                        user_id: email.clone(),
                        email: email.clone(),
                        display_name: acc.display_name.unwrap_or(email),
                        avatar: acc.avatar.unwrap_or_default(),
                        access_token: String::new(),
                        refresh_token: String::new(),
                        policy: EntitlementPolicy::pioneer_free(),
                        lease,
                    },
                    None,
                ))
            } else {
                None
            };

        if let Some((login, c_url_opt)) = login_payload_opt {
            let body = LanQrConfirmBody {
                id: info.qr_id.clone(),
                nonce,
                trust_mode: mode_enum,
                idle_timeout_mins: clamped_idle,
                login,
                cloud_url: c_url_opt,
            };
            for addr in &info.lan_addrs {
                if post_lan_json(addr, "/qr/confirm", &body, 1500).await {
                    lan_confirmed = true;
                    break;
                }
            }
        }
    }

    if !cloud_confirmed && !lan_confirmed {
        if let Some(ref err) = cloud_err {
            return Err(format!(
                "扫码确认失败（{err}），请确保鸿蒙设备与云端连接正常，并在电脑端刷新二维码重试"
            ));
        }
        return Err(
            "该二维码为仅局域网模式（远程电脑生成二维码时未能连接云端），当前鸿蒙设备与电脑不在同一局域网。请检查远程电脑网络并刷新二维码后重试。"
                .into(),
        );
    }
    Ok(())
}
