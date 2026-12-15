//! Active remote control session management, video stream pumping, and input forwarding.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use cpui::{Key, KeyCode, Mods, Rect, Response, Shortcut, Ui};
use kuku_proto::{
    InputAckStatus, MeshNodeSummary, RemoteTargetSummary, SelfHostedRelayNode,
    StreamQualityPreset, TransportPathKind, VideoFrameAck, VideoFrameCodec,
};
use kuku_remote::{
    CloudClient, KrpRemoteClient, SELF_HOSTED_FALLBACK_CONSENT_PREFIX,
    smart_connect_mesh_node_with_options, smart_connect_self_hosted_peer,
};
use kuku_remote_backend::RemoteAppState;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::watch;

use crate::state::{LiteMsg, LiteUiPort};
use crate::video_decoder::{RemoteVideoBuffer, SoftwareVideoDecoder};

static LAST_INPUT_ERR_DIAG_MS: AtomicU64 = AtomicU64::new(0);

fn record_input_send_error_throttled(op: &str, err: &str) {
    let now = kuku_remote::now_epoch_ms();
    let prev = LAST_INPUT_ERR_DIAG_MS.load(Ordering::Relaxed);
    if now.saturating_sub(prev) >= 2_000
        && LAST_INPUT_ERR_DIAG_MS
            .compare_exchange(prev, now, Ordering::SeqCst, Ordering::Relaxed)
            .is_ok()
    {
        kuku_proto::record_diag(
            kuku_proto::DiagLevel::Warn,
            "lite.input",
            &format!("{op} failed: {err}"),
        );
    }
}

pub const REMOTE_SCREEN_TAG: u32 = 0x4B55_4B55;

pub const ALL_REMOTE_KEYS: &[Key] = &[
    Key::Backspace,
    Key::Delete,
    Key::Insert,
    Key::Left,
    Key::Right,
    Key::Up,
    Key::Down,
    Key::WordLeft,
    Key::WordRight,
    Key::SelectAll,
    Key::Copy,
    Key::Cut,
    Key::Undo,
    Key::Redo,
    Key::Home,
    Key::End,
    Key::Enter,
    Key::Tab,
    Key::Space,
    Key::Escape,
    Key::PageUp,
    Key::PageDown,
    Key::F1,
    Key::F2,
    Key::F3,
    Key::F4,
    Key::F5,
    Key::F6,
    Key::F7,
    Key::F8,
    Key::F9,
    Key::F10,
    Key::F11,
    Key::F12,
];

/// Converts `cpui` scroll deltas into KRP wire wheel scroll parameters `(line_units, dx, dy)`,
/// returning `None` when both axes are effectively zero.
pub fn compute_remote_wheel_scroll(
    scroll_x: f32,
    scroll_y: f32,
    scroll_notches: bool,
) -> Option<(bool, f32, f32)> {
    let has_x = scroll_x.is_finite() && scroll_x.abs() > 0.01;
    let has_y = scroll_y.is_finite() && scroll_y.abs() > 0.01;
    if !has_x && !has_y {
        return None;
    }
    let mult = if scroll_notches || cfg!(target_os = "windows") {
        2.2
    } else {
        4.2
    };
    let dx = if has_x {
        (-scroll_x * mult).clamp(-480.0, 480.0)
    } else {
        0.0
    };
    let dy = if has_y {
        (-scroll_y * mult).clamp(-480.0, 480.0)
    } else {
        0.0
    };
    Some((false, dx, dy))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecPref {
    AutoH264,
    LosslessZlib,
}

impl CodecPref {
    pub fn codecs(self) -> Vec<VideoFrameCodec> {
        match self {
            CodecPref::AutoH264 => vec![
                VideoFrameCodec::H264AnnexB,
                VideoFrameCodec::ZlibRgb565Delta,
                VideoFrameCodec::ZlibRgb565,
                VideoFrameCodec::ZlibRgba,
                VideoFrameCodec::RawRgba,
            ],
            CodecPref::LosslessZlib => vec![
                VideoFrameCodec::ZlibRgb565Delta,
                VideoFrameCodec::ZlibRgb565,
                VideoFrameCodec::ZlibRgba,
                VideoFrameCodec::RawRgba,
            ],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaleMode {
    Fit,
    OneToOne,
}

#[derive(Clone)]
struct ClientRegistryGuard {
    clients: Arc<std::sync::Mutex<std::collections::HashMap<String, Arc<KrpRemoteClient>>>>,
    host_id: String,
    client: Arc<KrpRemoteClient>,
}

impl ClientRegistryGuard {
    fn unregister(&self) {
        if let Ok(mut g) = self.clients.lock()
            && g.get(&self.host_id).is_some_and(|c| Arc::ptr_eq(c, &self.client))
        {
            g.remove(&self.host_id);
        }
    }
}

impl Drop for ClientRegistryGuard {
    fn drop(&mut self) {
        self.unregister();
    }
}

#[derive(Clone)]
pub struct ActiveRemoteSession {
    pub host_id: String,
    pub host_name: String,
    pub host_platform: String,
    pub addr: String,
    pub transport_kind: TransportPathKind,
    pub targets: Vec<RemoteTargetSummary>,
    pub selected_target_id: String,
    pub client: Arc<KrpRemoteClient>,
    pub video_buf: Arc<RemoteVideoBuffer>,
    pub stop_tx: watch::Sender<bool>,
    registry_guard: Arc<ClientRegistryGuard>,
    pub codec_pref: CodecPref,
    pub quality_preset: StreamQualityPreset,
    pub max_fps: u32,
    pub scale_mode: ScaleMode,
    pub first_click_logged: bool,
    pub first_key_logged: bool,
    pub first_ack_logged: bool,
    pub last_input_ack_gen: u64,
    pub last_input_reject_note: Option<String>,
}

impl std::fmt::Debug for ActiveRemoteSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ActiveRemoteSession")
            .field("host_id", &self.host_id)
            .field("host_name", &self.host_name)
            .field("addr", &self.addr)
            .field("selected_target_id", &self.selected_target_id)
            .finish()
    }
}

impl ActiveRemoteSession {
    pub fn transport_label(&self) -> &'static str {
        if self.client.is_local_lan_session() {
            "LAN"
        } else {
            match self.transport_kind {
                TransportPathKind::DirectP2p => "Direct P2P",
                TransportPathKind::OfficialRelay => "Official Relay",
                TransportPathKind::SelfHostedRelay => "Self-Hosted Relay",
            }
        }
    }

    pub fn shutdown(&self) {
        let _ = self.stop_tx.send(true);
        self.client.release_held_inputs_now();
        self.client.disconnect();
        self.registry_guard.unregister();
    }
}

pub async fn connect_direct(
    addr: String,
    pin: Option<String>,
    backend: Arc<RemoteAppState>,
    ui_port: Arc<LiteUiPort>,
    tx: UnboundedSender<LiteMsg>,
) -> Result<ActiveRemoteSession, String> {
    let clean_addr = addr.trim().to_owned();
    if clean_addr.is_empty() {
        return Err("Host address (IP:port) is required".to_owned());
    }
    kuku_remote_backend::ops::ensure_active_cloud_lease_synced(&backend);
    let clean_pin = pin.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    let (tok, uid, lease_opt, piv_client_id) = account_credentials(&backend);
    let client_name = kuku_remote_backend::resolve_local_device_name(&backend.data_dir);
    let os_label = kuku_remote_backend::current_os_label();

    let client = if let Some(ref cid) = piv_client_id {
        KrpRemoteClient::connect_probe_with_handoff(
            &clean_addr,
            None,
            cid,
            &client_name,
            clean_pin.as_deref(),
            tok.as_deref(),
            uid.as_deref(),
            lease_opt.as_ref(),
            true,
            None,
            15,
        )
        .await
        .map_err(|e| e.to_string())?
    } else {
        KrpRemoteClient::connect_with_account(
            &clean_addr,
            &client_name,
            os_label,
            clean_pin.clone(),
            tok,
            uid,
        )
        .await?
    };

    let transport_kind = client.transport_kind;
    let bookmark_pin = (!client.trusted_device_enrolled)
        .then_some(clean_pin.as_deref())
        .flatten()
        .map(str::to_owned);
    let derived_code = kuku_proto::derive_peer_code(&client.host_id);
    let session = setup_session_after_connect(client, transport_kind, &backend, ui_port, tx).await?;
    kuku_remote_backend::ops::record_connected_host_bookmark(
        &backend,
        &session.host_id,
        &session.host_name,
        &clean_addr,
        Some(&derived_code),
        bookmark_pin.as_deref(),
        session.client.host_identity_pubkey_hex.as_deref(),
    );
    Ok(session)
}

pub async fn connect_mesh_node(
    node: MeshNodeSummary,
    pin: Option<String>,
    preferred_official_node_id: Option<String>,
    backend: Arc<RemoteAppState>,
    ui_port: Arc<LiteUiPort>,
    tx: UnboundedSender<LiteMsg>,
) -> Result<ActiveRemoteSession, String> {
    kuku_remote_backend::ops::ensure_active_cloud_lease_synced(&backend);
    let clean_pin = pin.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    let clean_official = preferred_official_node_id
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let (cloud_url, tok, uid) = {
        let g = backend
            .account
            .read()
            .map_err(|_| "account lock poisoned".to_owned())?;
        (
            g.cloud_url.clone(),
            g.access_token.clone(),
            g.lease.as_ref().map(|l| l.user_id.clone()),
        )
    };
    let cloud_client = cloud_url.as_deref().map(CloudClient::new);
    let self_device_id = effective_local_device_id(&backend);
    let self_name = kuku_remote_backend::resolve_local_device_name(&backend.data_dir);
    let self_os = kuku_remote_backend::current_os_label();
    let preferred_sh = kuku_remote_backend::ops::resolve_preferred_self_hosted_relay(&backend, None);
    let effective_uid = if cloud_client.is_none() {
        uid.or_else(|| {
            preferred_sh
                .as_ref()
                .map(|sh| kuku_proto::private_node_scope_id(sh.access_token.as_deref()))
        })
    } else {
        uid
    };

    let (client, transport_kind) = smart_connect_mesh_node_with_options(
        cloud_client.as_ref(),
        tok.as_deref(),
        effective_uid.as_deref(),
        &self_device_id,
        &self_name,
        self_os,
        &node,
        clean_pin.clone(),
        preferred_sh.as_ref(),
        clean_official.as_deref(),
        false,
        None,
        None,
    )
    .await
    .map_err(|err| {
        if let Some(rest) = err.strip_prefix(SELF_HOSTED_FALLBACK_CONSENT_PREFIX) {
            let mut parts = rest.trim_start_matches('|').splitn(2, '|');
            let sh_label = parts.next().unwrap_or("Self-Hosted Relay");
            let detail = parts.next().unwrap_or("unavailable");
            format!(
                "Self-hosted relay '{sh_label}' failed ({detail}). Switch the relay selector to Official Relay if you want to route via official nodes."
            )
        } else {
            err
        }
    })?;

    let derived_code = kuku_proto::derive_peer_code(&client.host_id);
    let bm_addr = if transport_kind == TransportPathKind::DirectP2p
        && !client.addr.trim().is_empty()
        && !client.addr.starts_with("ws")
        && !client.addr.starts_with("peer:")
    {
        client.addr.clone()
    } else {
        format!("peer:{derived_code}")
    };
    let bookmark_pin = (!client.trusted_device_enrolled)
        .then_some(clean_pin.as_deref())
        .flatten()
        .map(str::to_owned);
    let session =
        setup_session_after_connect(client, transport_kind, &backend, ui_port, tx).await?;
    kuku_remote_backend::ops::record_connected_host_bookmark(
        &backend,
        &session.host_id,
        &session.host_name,
        &bm_addr,
        Some(&derived_code),
        bookmark_pin.as_deref(),
        session.client.host_identity_pubkey_hex.as_deref(),
    );
    Ok(session)
}

pub async fn connect_self_hosted_peer(
    relay: SelfHostedRelayNode,
    peer_code_or_room: String,
    pin: Option<String>,
    backend: Arc<RemoteAppState>,
    ui_port: Arc<LiteUiPort>,
    tx: UnboundedSender<LiteMsg>,
) -> Result<ActiveRemoteSession, String> {
    let clean_code = peer_code_or_room.trim().to_owned();
    if clean_code.is_empty() {
        return Err("Peer code or host ID is required".to_owned());
    }
    kuku_remote_backend::ops::ensure_active_cloud_lease_synced(&backend);
    let clean_pin = pin.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    let self_device_id = effective_local_device_id(&backend);
    let self_name = kuku_remote_backend::resolve_local_device_name(&backend.data_dir);
    let self_os = kuku_remote_backend::current_os_label();

    let (client, transport_kind) = smart_connect_self_hosted_peer(
        &relay.ws_url,
        &clean_code,
        relay.access_token.as_deref(),
        relay.server_pubkey_hex.as_deref(),
        &self_device_id,
        &self_name,
        self_os,
        clean_pin.clone(),
    )
    .await?;

    let norm_code = kuku_proto::normalize_peer_code(&clean_code);
    let effective_code = if norm_code.len() == 9 && norm_code.chars().all(|c| c.is_ascii_digit()) {
        norm_code
    } else {
        kuku_proto::derive_peer_code(&client.host_id)
    };
    let bm_addr = if transport_kind == TransportPathKind::DirectP2p
        && !client.addr.trim().is_empty()
        && !client.addr.starts_with("ws")
        && !client.addr.starts_with("peer:")
    {
        client.addr.clone()
    } else {
        format!("peer:{effective_code}")
    };
    let bookmark_pin = (!client.trusted_device_enrolled)
        .then_some(clean_pin.as_deref())
        .flatten()
        .map(str::to_owned);
    let session =
        setup_session_after_connect(client, transport_kind, &backend, ui_port, tx).await?;
    kuku_remote_backend::ops::record_connected_host_bookmark(
        &backend,
        &session.host_id,
        &session.host_name,
        &bm_addr,
        Some(&effective_code),
        bookmark_pin.as_deref(),
        session.client.host_identity_pubkey_hex.as_deref(),
    );
    Ok(session)
}

async fn connect_by_peer_id(
    bm: &kuku_remote::SavedHostBookmark,
    peer_code: &str,
    pin: Option<String>,
    preferred_official_node_id: Option<String>,
    backend: Arc<RemoteAppState>,
    ui_port: Arc<LiteUiPort>,
    tx: UnboundedSender<LiteMsg>,
) -> Result<ActiveRemoteSession, String> {
    let clean_code = kuku_proto::normalize_peer_code(peer_code);
    if clean_code.is_empty() {
        return Err("Peer ID is empty".to_owned());
    }

    let (cloud_url, tok) = backend
        .account
        .read()
        .map(|g| (g.cloud_url.clone(), g.access_token.clone()))
        .unwrap_or((None, None));
    if let (Some(c_url), Some(c_tok)) = (
        cloud_url.filter(|s| !s.trim().is_empty()),
        tok.filter(|s| !s.trim().is_empty()),
    ) {
        let cloud_client = CloudClient::new(&c_url);
        if let Ok(matched) = cloud_client.resolve_mesh_peer(&c_tok, &clean_code).await {
            return connect_mesh_node(
                matched,
                pin,
                preferred_official_node_id,
                backend,
                ui_port,
                tx,
            )
            .await;
        }
    }

    if let Some(relay) = kuku_remote_backend::ops::resolve_preferred_self_hosted_relay(&backend, None)
        .or_else(|| {
            kuku_remote_backend::ops::list_self_hosted_relays(&backend)
                .into_iter()
                .next()
        })
    {
        return connect_self_hosted_peer(relay, clean_code, pin, backend, ui_port, tx).await;
    }

    let hints: Vec<String> = [bm.addr.trim()]
        .into_iter()
        .filter(|s| !s.is_empty() && !s.starts_with("peer:"))
        .map(str::to_owned)
        .collect();
    let lan_peers = kuku_remote::discovery::scan_lan_peers_with_hints(
        kuku_proto::DEFAULT_DISCOVERY_UDP_PORT,
        600,
        &hints,
    )
    .await;
    let host_id_hint = bm.host_id.trim();
    if let Some(p) = lan_peers.into_iter().find(|p| {
        kuku_proto::derive_peer_code(&p.beacon.host_id) == clean_code
            || (!host_id_hint.is_empty() && p.beacon.host_id == host_id_hint)
    }) {
        return connect_direct(p.addr, pin, backend, ui_port, tx).await;
    }

    Err("No signed-in cloud account, self-hosted relay, or LAN peer found for this Peer ID".to_owned())
}

pub async fn connect_bookmark(
    bm: kuku_remote::SavedHostBookmark,
    preferred_official_node_id: Option<String>,
    backend: Arc<RemoteAppState>,
    ui_port: Arc<LiteUiPort>,
    tx: UnboundedSender<LiteMsg>,
) -> Result<ActiveRemoteSession, String> {
    let pin = bm
        .security_pin
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let peer_code = bm
        .peer_code
        .as_deref()
        .map(kuku_proto::normalize_peer_code)
        .filter(|c| !c.is_empty())
        .or_else(|| {
            bm.addr
                .trim()
                .strip_prefix("peer:")
                .map(kuku_proto::normalize_peer_code)
                .filter(|c| !c.is_empty())
        })
        .or_else(|| {
            let hid = bm.host_id.trim();
            (!hid.is_empty() && !hid.starts_with("direct-") && !hid.starts_with("peer-"))
                .then(|| kuku_proto::derive_peer_code(hid))
        });

    let clean_addr = bm.addr.trim();
    if clean_addr.starts_with("peer:") || clean_addr.is_empty() {
        let code = peer_code.ok_or_else(|| "Bookmark has no Peer ID or address".to_owned())?;
        return connect_by_peer_id(
            &bm,
            &code,
            pin,
            preferred_official_node_id,
            backend,
            ui_port,
            tx,
        )
        .await;
    }

    match connect_direct(
        clean_addr.to_owned(),
        pin.clone(),
        Arc::clone(&backend),
        Arc::clone(&ui_port),
        tx.clone(),
    )
    .await
    {
        Ok(session) => Ok(session),
        Err(direct_err) => {
            if let Some(code) = peer_code {
                kuku_proto::record_diag(
                    kuku_proto::DiagLevel::Info,
                    "lite.remote",
                    &format!(
                        "bookmark direct connect to {clean_addr} failed ({direct_err}); falling back to peer_code={code}"
                    ),
                );
                match connect_by_peer_id(
                    &bm,
                    &code,
                    pin,
                    preferred_official_node_id,
                    backend,
                    ui_port,
                    tx,
                )
                .await
                {
                    Ok(session) => Ok(session),
                    Err(peer_err) => Err(format!("{direct_err} (Peer ID fallback: {peer_err})")),
                }
            } else {
                Err(direct_err)
            }
        }
    }
}

async fn setup_session_after_connect(
    client: Arc<KrpRemoteClient>,
    transport_kind: TransportPathKind,
    backend: &Arc<RemoteAppState>,
    ui_port: Arc<LiteUiPort>,
    tx: UnboundedSender<LiteMsg>,
) -> Result<ActiveRemoteSession, String> {
    let host_id = client.host_id.clone();
    if let Ok(mut g) = backend.clients.lock() {
        g.insert(host_id.clone(), Arc::clone(&client));
    }
    let registry_guard = Arc::new(ClientRegistryGuard {
        clients: Arc::clone(&backend.clients),
        host_id,
        client: Arc::clone(&client),
    });

    let targets = client
        .targets
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();
    let selected_target_id = targets
        .first()
        .map(|t| t.id.clone())
        .unwrap_or_else(|| "host-desktop".to_owned());

    let quality_preset = if client.is_local_lan_session() {
        StreamQualityPreset::Original
    } else if transport_kind == TransportPathKind::DirectP2p {
        StreamQualityPreset::Ultra
    } else {
        StreamQualityPreset::Balanced
    };
    let codec_pref = CodecPref::AutoH264;
    let max_fps = 60u32;
    client
        .subscribe_stream_with_codecs(&selected_target_id, max_fps, codec_pref.codecs())
        .await?;
    let _ = client
        .set_stream_quality(&selected_target_id, quality_preset, Some(max_fps), None, None)
        .await;
    let _ = client.request_keyframe();
    kuku_proto::record_diag(
        kuku_proto::DiagLevel::Info,
        "lite.video",
        &format!(
            "stream subscribed host={} target={} quality={:?} fps={max_fps}",
            client.host_id, selected_target_id, quality_preset
        ),
    );

    let video_buf = Arc::new(RemoteVideoBuffer::new());
    let (stop_tx, stop_rx) = watch::channel(false);

    let session = ActiveRemoteSession {
        host_id: client.host_id.clone(),
        host_name: if client.host_name.is_empty() {
            client.host_id.clone()
        } else {
            client.host_name.clone()
        },
        host_platform: client.host_platform.clone(),
        addr: client.addr.clone(),
        transport_kind,
        targets,
        selected_target_id,
        client,
        video_buf,
        stop_tx,
        registry_guard,
        codec_pref,
        quality_preset,
        max_fps,
        scale_mode: ScaleMode::Fit,
        first_click_logged: false,
        first_key_logged: false,
        first_ack_logged: false,
        last_input_ack_gen: 0,
        last_input_reject_note: None,
    };

    spawn_video_pump(&session, stop_rx, ui_port, tx);
    Ok(session)
}

fn effective_local_device_id(backend: &RemoteAppState) -> String {
    if let Ok(acc) = backend.account.read()
        && acc.signed_in
        && acc.trust_mode == "piv_portable"
        && !acc.device_id.trim().is_empty()
    {
        return acc.device_id.trim().to_owned();
    }
    backend.device_id.clone()
}

type DirectAccountCredentials = (
    Option<String>,
    Option<String>,
    Option<kuku_proto::DeviceMeshLease>,
    Option<String>,
);

fn account_credentials(backend: &RemoteAppState) -> DirectAccountCredentials {
    backend
        .account
        .read()
        .map(|g| {
            let piv_client_id = (g.signed_in
                && g.trust_mode == "piv_portable"
                && !g.device_id.trim().is_empty())
            .then(|| g.device_id.trim().to_owned());
            (
                g.access_token.clone(),
                g.lease.as_ref().map(|l| l.user_id.clone()),
                g.lease.clone(),
                piv_client_id,
            )
        })
        .unwrap_or((None, None, None, None))
}

enum DecodeJob {
    H264 {
        seq: u32,
        annex_b: Arc<Vec<u8>>,
        reset_decoder: bool,
    },
    Raw(kuku_remote::DecodedRemoteFrame),
}

fn spawn_video_pump(
    session: &ActiveRemoteSession,
    mut stop_rx: watch::Receiver<bool>,
    ui_port: Arc<LiteUiPort>,
    tx: UnboundedSender<LiteMsg>,
) {
    let client = Arc::clone(&session.client);
    let video_buf = Arc::clone(&session.video_buf);
    let host_id = session.host_id.clone();

    // Bounded sync_channel(16): preserves contiguous H.264 P-frame sequences while capping decode backlog.
    let (dec_tx, dec_rx) = std::sync::mpsc::sync_channel::<DecodeJob>(16);
    let dec_buf = Arc::clone(&video_buf);
    let dec_ui_port = Arc::clone(&ui_port);
    let dec_client = Arc::clone(&client);
    let dec_ready = Arc::new(tokio::sync::Notify::new());
    let dec_ready_worker = Arc::clone(&dec_ready);
    let dec_host_id = host_id.clone();
    std::thread::Builder::new()
        .name("kuku-lite-vdec".to_owned())
        .spawn(move || {
            let mut decoder = SoftwareVideoDecoder::new();
            let mut first_h264_logged = false;
            let mut first_raw_logged = false;
            let mut last_dims: Option<(u32, u32)> = None;
            let mut last_err_diag = Instant::now() - Duration::from_secs(10);
            let mut last_pli_req = Instant::now() - Duration::from_secs(10);
            let mut consecutive_h264_errs: u32 = 0;
            let mut consecutive_h264_none: u32 = 0;
            while let Ok(job) = dec_rx.recv() {
                let t0 = Instant::now();
                match job {
                    DecodeJob::H264 {
                        seq,
                        annex_b,
                        reset_decoder,
                    } => {
                        if reset_decoder {
                            decoder.reset();
                            consecutive_h264_errs = 0;
                            consecutive_h264_none = 0;
                        }
                        match decoder.decode_h264_annex_b(&annex_b, 0) {
                            Ok(Some(frame)) => {
                                consecutive_h264_errs = 0;
                                consecutive_h264_none = 0;
                                let render_delay_ms =
                                    t0.elapsed().as_millis().min(u16::MAX as u128) as u16;
                                let dims = (frame.width, frame.height);
                                if !first_h264_logged || last_dims != Some(dims) {
                                    first_h264_logged = true;
                                    last_dims = Some(dims);
                                    kuku_proto::record_diag(
                                        kuku_proto::DiagLevel::Info,
                                        "lite.video",
                                        &format!(
                                            "decoded frame host={} seq={seq} size={}x{} codec={} decode_ms={render_delay_ms}",
                                            dec_host_id, frame.width, frame.height, frame.codec_label
                                        ),
                                    );
                                }
                                dec_buf.publish(frame);
                                dec_ui_port.wake();
                                let _ = dec_client.send_video_ack(VideoFrameAck {
                                    acked_seq: seq,
                                    flags: 0,
                                    render_delay_ms,
                                    ..Default::default()
                                });
                            }
                            Ok(None) => {
                                consecutive_h264_none = consecutive_h264_none.saturating_add(1);
                                let _ = dec_client.send_video_ack(VideoFrameAck {
                                    acked_seq: seq,
                                    flags: 0,
                                    render_delay_ms: 0,
                                    ..Default::default()
                                });
                                if consecutive_h264_none == 6 {
                                    kuku_proto::record_diag(
                                        kuku_proto::DiagLevel::Warn,
                                        "lite.video",
                                        &format!(
                                            "h264 decoder returned None 6x in a row host={} seq={seq} bytes={}; requesting keyframe",
                                            dec_host_id,
                                            annex_b.len()
                                        ),
                                    );
                                }
                                if consecutive_h264_none >= 6
                                    && last_pli_req.elapsed() >= Duration::from_millis(500)
                                {
                                    let _ = dec_client.request_keyframe_with_loss_hint();
                                    last_pli_req = Instant::now();
                                }
                            }
                            Err(err) => {
                                consecutive_h264_errs = consecutive_h264_errs.saturating_add(1);
                                consecutive_h264_none = 0;
                                if last_err_diag.elapsed() >= Duration::from_secs(2) {
                                    last_err_diag = Instant::now();
                                    kuku_proto::record_diag(
                                        kuku_proto::DiagLevel::Warn,
                                        "lite.video",
                                        &format!(
                                            "h264 decode error seq={seq} bytes={}: {err}",
                                            annex_b.len()
                                        ),
                                    );
                                }
                                dec_buf.set_error(err);
                                dec_ui_port.wake();
                                if consecutive_h264_errs >= 3 {
                                    consecutive_h264_errs = 0;
                                    decoder.reset();
                                }
                                if last_pli_req.elapsed() >= Duration::from_millis(500) {
                                    let _ = dec_client.request_keyframe_with_loss_hint();
                                    last_pli_req = Instant::now();
                                }
                            }
                        }
                    }
                    DecodeJob::Raw(raw_frame) => {
                        let seq = raw_frame.seq;
                        if let Some(frame) = decoder.convert_raw_frame(raw_frame) {
                            let render_delay_ms =
                                t0.elapsed().as_millis().min(u16::MAX as u128) as u16;
                            let dims = (frame.width, frame.height);
                            if !first_raw_logged || last_dims != Some(dims) {
                                first_raw_logged = true;
                                last_dims = Some(dims);
                                kuku_proto::record_diag(
                                    kuku_proto::DiagLevel::Info,
                                    "lite.video",
                                    &format!(
                                        "decoded frame host={} seq={seq} size={}x{} codec={} decode_ms={render_delay_ms}",
                                        dec_host_id, frame.width, frame.height, frame.codec_label
                                    ),
                                );
                            }
                            dec_buf.publish(frame);
                            dec_ui_port.wake();
                            let _ = dec_client.send_video_ack(VideoFrameAck {
                                acked_seq: seq,
                                flags: 0,
                                render_delay_ms,
                                ..Default::default()
                            });
                        }
                    }
                }
                dec_ready_worker.notify_one();
            }
        })
        .ok();

    kuku_remote_backend::spawn_bg(async move {
        let active_frames = Arc::clone(&client.frames);
        let mut seq_rx = active_frames.subscribe_seq();
        let mut disc_rx = client.subscribe_disconnect();
        let mut last_h264_seq = 0u32;
        let mut last_raw_seq = 0u32;
        let mut observed_epoch = active_frames.stream_epoch();
        let mut last_kf_req = Instant::now() - Duration::from_secs(5);
        let mut tick = tokio::time::interval(Duration::from_millis(200));

        loop {
            if *stop_rx.borrow() {
                break;
            }
            if !client.is_connected() || *disc_rx.borrow() {
                let _ = tx.send(LiteMsg::RemoteDisconnected {
                    host_id,
                    reason: "Connection closed by remote host".to_owned(),
                });
                ui_port.wake();
                break;
            }

            let cur_epoch = active_frames.stream_epoch();
            let mut reset_decoder = false;
            if cur_epoch != observed_epoch {
                observed_epoch = cur_epoch;
                last_h264_seq = 0;
                last_raw_seq = 0;
                reset_decoder = true;
            }

            if active_frames.has_h264_frames() {
                for _ in 0..8 {
                    let (parts_opt, next_seq, needs_kf) =
                        active_frames.next_magic_h264_parts(last_h264_seq);
                    if needs_kf {
                        if last_kf_req.elapsed() >= Duration::from_millis(220) {
                            if last_h264_seq == 0 {
                                let _ = client.request_keyframe();
                            } else {
                                let _ = client.request_keyframe_with_loss_hint();
                            }
                            last_kf_req = Instant::now();
                        }
                        break;
                    }
                    let Some((hdr, annex_b)) = parts_opt else {
                        break;
                    };
                    let flags = u32::from_le_bytes([hdr[16], hdr[17], hdr[18], hdr[19]]);
                    let is_hevc = (flags & 0x02) != 0;
                    if is_hevc {
                        last_h264_seq = next_seq;
                        video_buf.set_error("Host sent HEVC; switch to Lossless Zlib or H.264");
                        continue;
                    }
                    if dec_tx
                        .try_send(DecodeJob::H264 {
                            seq: next_seq,
                            annex_b,
                            reset_decoder,
                        })
                        .is_err()
                    {
                        break;
                    }
                    // Advance seq ONLY after queuing succeeds so contiguous P-frames are never dropped.
                    last_h264_seq = next_seq;
                    reset_decoder = false;
                }
            } else if let Some(raw_frame) = active_frames.latest()
                && raw_frame.seq != last_raw_seq
            {
                let seq = raw_frame.seq;
                if dec_tx.try_send(DecodeJob::Raw(raw_frame)).is_ok() {
                    last_raw_seq = seq;
                }
            } else if last_h264_seq == 0 && last_raw_seq == 0 && last_kf_req.elapsed() >= Duration::from_millis(500) {
                let _ = client.request_keyframe();
                last_kf_req = Instant::now();
            }

            tokio::select! {
                biased;
                _ = stop_rx.changed() => {
                    if *stop_rx.borrow() {
                        break;
                    }
                }
                _ = disc_rx.changed() => {}
                _ = dec_ready.notified() => {}
                _ = seq_rx.changed() => {}
                _ = tick.tick() => {}
            }
        }
    });
}

/// Computes the exact letterboxed destination rectangle inside `viewport` used by BOTH
/// `App::paint` blitting and pointer coordinate mapping so cursor alignment stays pixel-accurate.
pub fn compute_video_dst_rect(
    viewport: Rect,
    frame_w: u32,
    frame_h: u32,
    scale_mode: ScaleMode,
) -> Rect {
    if viewport.w <= 1.0 || viewport.h <= 1.0 || frame_w == 0 || frame_h == 0 {
        return viewport;
    }
    let fw = frame_w as f32;
    let fh = frame_h as f32;
    let (draw_w, draw_h) = match scale_mode {
        ScaleMode::OneToOne if fw <= viewport.w && fh <= viewport.h => (fw, fh),
        ScaleMode::Fit | ScaleMode::OneToOne => {
            let scale = (viewport.w / fw).min(viewport.h / fh);
            (fw * scale, fh * scale)
        }
    };
    let dx = viewport.x + (viewport.w - draw_w) * 0.5;
    let dy = viewport.y + (viewport.h - draw_h) * 0.5;
    Rect::new(dx, dy, draw_w, draw_h)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PointerAction {
    pub buttons: u8,
    pub nx: i32,
    pub ny: i32,
}

#[allow(clippy::too_many_arguments)]
pub fn compute_remote_pointer_actions(
    hovered: bool,
    pointer: Option<(f32, f32)>,
    dst: Rect,
    pressed: bool,
    released: bool,
    down: bool,
    secondary: bool,
    middle_pressed: bool,
    middle_released: bool,
    middle_down: bool,
    prev_buttons: &mut u8,
    prev_norm: &mut Option<(i32, i32)>,
) -> Vec<PointerAction> {
    let mut actions = Vec::new();
    if (hovered || *prev_buttons != 0)
        && let Some((px, py)) = pointer
        && dst.w > 1.0
        && dst.h > 1.0
    {
        let u = ((px - dst.x) / dst.w).clamp(0.0, 1.0);
        let v = ((py - dst.y) / dst.h).clamp(0.0, 1.0);
        let nx = (u * 65_535.0).round() as i32;
        let ny = (v * 65_535.0).round() as i32;

        let mut buttons = 0u8;
        if down {
            buttons |= 0x01;
        }
        if middle_down {
            buttons |= 0x04;
        }

        // Single-frame tap / quick click: press and release arrived in the same frame so `down` is already false.
        let quick_left = pressed && released && !down;
        let quick_middle = middle_pressed && middle_released && !middle_down;
        let mut pulse_bits = 0u8;
        if quick_left {
            pulse_bits |= 0x01;
        }
        if secondary {
            pulse_bits |= 0x02;
        }
        if quick_middle {
            pulse_bits |= 0x04;
        }

        // Fast double-click can release and re-press in the same frame while `down` stays true.
        let mut repress_bits = 0u8;
        if pressed && released && down && (*prev_buttons & 0x01) != 0 {
            repress_bits |= 0x01;
        }
        if middle_pressed && middle_released && middle_down && (*prev_buttons & 0x04) != 0 {
            repress_bits |= 0x04;
        }
        if repress_bits != 0 {
            actions.push(PointerAction {
                buttons: buttons & !repress_bits,
                nx,
                ny,
            });
        }

        if pulse_bits != 0 {
            actions.push(PointerAction {
                buttons: buttons | pulse_bits,
                nx,
                ny,
            });
            actions.push(PointerAction { buttons, nx, ny });
        } else if repress_bits != 0 || *prev_norm != Some((nx, ny)) || *prev_buttons != buttons {
            actions.push(PointerAction { buttons, nx, ny });
        }
        *prev_buttons = buttons;
        *prev_norm = Some((nx, ny));
    } else if *prev_buttons != 0 {
        if let Some((nx, ny)) = *prev_norm {
            actions.push(PointerAction { buttons: 0, nx, ny });
        }
        *prev_buttons = 0;
    }
    actions
}

pub fn handle_remote_input(
    session: &mut ActiveRemoteSession,
    area: &Response,
    ui: &mut Ui<'_>,
    viewport: Rect,
    prev_buttons: &mut u8,
    prev_norm: &mut Option<(i32, i32)>,
    needs_focus: &mut bool,
) {
    if let Some((ack_gen, ack)) = session.client.latest_input_ack()
        && ack_gen > session.last_input_ack_gen
    {
        session.last_input_ack_gen = ack_gen;
        match ack.status {
            InputAckStatus::Acked => {
                session.last_input_reject_note = None;
                if !session.first_ack_logged {
                    session.first_ack_logged = true;
                    kuku_proto::record_diag(
                        kuku_proto::DiagLevel::Info,
                        "lite.input",
                        &format!(
                            "host acked remote input host={} target={} native_ms={:.1}",
                            session.host_id,
                            session.selected_target_id,
                            f32::from(ack.native_tenths_ms) / 10.0,
                        ),
                    );
                }
            }
            InputAckStatus::RejectedPaused => {
                let note = "Host paused remote control (shield paused)".to_owned();
                session.last_input_reject_note = Some(note.clone());
                record_input_send_error_throttled("host_input_ack", &note);
            }
            InputAckStatus::RejectedPermission => {
                let note =
                    "Host rejected input permission (check host scope / accessibility / UAC)"
                        .to_owned();
                session.last_input_reject_note = Some(note.clone());
                record_input_send_error_throttled("host_input_ack", &note);
            }
            InputAckStatus::Unsupported => {
                let note = "Host reported input packet unsupported".to_owned();
                session.last_input_reject_note = Some(note.clone());
                record_input_send_error_throttled("host_input_ack", &note);
            }
        }
    }

    if *needs_focus || area.pressed() || area.clicked() || area.secondary_clicked() {
        *needs_focus = false;
        ui.focus(area);
    }

    let latest = session.video_buf.latest();
    let dst = match latest {
        Some(ref f) => compute_video_dst_rect(viewport, f.width, f.height, session.scale_mode),
        None => viewport,
    };

    session
        .client
        .ensure_input_target_bound(Some(&session.selected_target_id));

    let input = ui.input();
    let pointer_active = area.hovered()
        || area.pressed()
        || area.clicked()
        || area.secondary_clicked()
        || area.middle_clicked();
    let actions = compute_remote_pointer_actions(
        pointer_active,
        input.pointer,
        dst,
        input.pressed,
        input.released,
        input.down,
        input.secondary,
        input.middle_pressed,
        input.middle_released,
        input.middle_down,
        prev_buttons,
        prev_norm,
    );
    for act in actions {
        if act.buttons != 0 && !session.first_click_logged {
            session.first_click_logged = true;
            kuku_proto::record_diag(
                kuku_proto::DiagLevel::Info,
                "lite.input",
                &format!(
                    "first pointer click sent host={} target={} buttons=0x{:02x} norm=({},{}) udp_active={}",
                    session.host_id,
                    session.selected_target_id,
                    act.buttons,
                    act.nx,
                    act.ny,
                    session.client.is_udp_active(),
                ),
            );
        }
        if let Err(err) = session
            .client
            .send_pointer_mouse(false, act.buttons, act.nx, act.ny)
        {
            record_input_send_error_throttled("send_pointer_mouse", &err);
        }
    }

    if pointer_active
        && let Some((line_units, dx, dy)) =
            compute_remote_wheel_scroll(input.scroll_x, input.scroll, input.scroll_notches)
        && let Err(err) = session.client.send_wheel_scroll(line_units, dx, dy)
    {
        record_input_send_error_throttled("send_wheel_scroll", &err);
    }

    if !area.focused() {
        return;
    }

    let shortcuts = input.shortcuts.clone();
    let remote_is_macos = {
        let p = session.host_platform.to_ascii_lowercase();
        p.contains("mac") || p.contains("darwin")
    };
    let space_key_pressed = ui.key_pressed_on(area, Key::Space);

    if let Some(ime) = ui.ime_on(area) {
        let text = ime.text();
        if !(text.is_empty() || (space_key_pressed && text == " ")) {
            if !session.first_key_logged {
                session.first_key_logged = true;
                kuku_proto::record_diag(
                    kuku_proto::DiagLevel::Info,
                    "lite.input",
                    &format!(
                        "first text commit sent host={} target={} bytes={}",
                        session.host_id,
                        session.selected_target_id,
                        text.len(),
                    ),
                );
            }
            if let Err(err) = session.client.send_text_commit(text) {
                record_input_send_error_throttled("send_text_commit", &err);
            }
        }
    }

    let mut handled_named_with_mods: Vec<Key> = Vec::new();
    for sc in &shortcuts {
        if let Some((handled_key, usage, mask)) = dispatch_cpui_shortcut(&session.client, *sc) {
            if !session.first_key_logged {
                session.first_key_logged = true;
                kuku_proto::record_diag(
                    kuku_proto::DiagLevel::Info,
                    "lite.input",
                    &format!(
                        "first shortcut sent host={} target={} hid=0x{:02x} mods=0x{:02x}",
                        session.host_id, session.selected_target_id, usage, mask,
                    ),
                );
            }
            if let Some(k) = handled_key {
                handled_named_with_mods.push(k);
            }
        }
    }

    for &key in ALL_REMOTE_KEYS {
        if handled_named_with_mods.contains(&key) {
            continue;
        }
        if ui.key_pressed_on(area, key)
            && let Some((usage, mods)) = dispatch_cpui_key(&session.client, key, remote_is_macos)
            && !session.first_key_logged
        {
            session.first_key_logged = true;
            kuku_proto::record_diag(
                kuku_proto::DiagLevel::Info,
                "lite.input",
                &format!(
                    "first key sent host={} target={} hid=0x{:02x} mods=0x{:02x}",
                    session.host_id, session.selected_target_id, usage, mods,
                ),
            );
        }
    }
}

fn mods_to_hid_mask(mods: Mods) -> u8 {
    let mut mask = 0u8;
    if mods.ctrl {
        mask |= 0x01;
    }
    if mods.shift {
        mask |= 0x02;
    }
    if mods.alt {
        mask |= 0x04;
    }
    if mods.cmd {
        mask |= 0x08;
    }
    mask
}

fn named_key_to_hid_usage(key: Key) -> Option<u16> {
    Some(match key {
        Key::Backspace => 0x2A,
        Key::Delete => 0x4C,
        Key::Insert => 0x49,
        Key::Left => 0x50,
        Key::Right => 0x4F,
        Key::Up => 0x52,
        Key::Down => 0x51,
        Key::Home => 0x4A,
        Key::End => 0x4D,
        Key::Enter => 0x28,
        Key::Tab => 0x2B,
        Key::Space => 0x2C,
        Key::Escape => 0x29,
        Key::PageUp => 0x4B,
        Key::PageDown => 0x4E,
        Key::F1 => 0x3A,
        Key::F2 => 0x3B,
        Key::F3 => 0x3C,
        Key::F4 => 0x3D,
        Key::F5 => 0x3E,
        Key::F6 => 0x3F,
        Key::F7 => 0x40,
        Key::F8 => 0x41,
        Key::F9 => 0x42,
        Key::F10 => 0x43,
        Key::F11 => 0x44,
        Key::F12 => 0x45,
        _ => return None,
    })
}

pub fn char_to_hid_usage(ch: char) -> Option<u16> {
    let c = ch.to_ascii_lowercase();
    match c {
        'a'..='z' => Some(0x04 + (c as u16 - b'a' as u16)),
        '1'..='9' => Some(0x1E + (c as u16 - b'1' as u16)),
        '0' => Some(0x27),
        '-' | '_' => Some(0x2D),
        '=' | '+' => Some(0x2E),
        '[' | '{' => Some(0x2F),
        ']' | '}' => Some(0x30),
        '\\' | '|' => Some(0x31),
        ';' | ':' => Some(0x33),
        '\'' | '"' => Some(0x34),
        '`' | '~' => Some(0x35),
        ',' | '<' => Some(0x36),
        '.' | '>' => Some(0x37),
        '/' | '?' => Some(0x38),
        _ => None,
    }
}

fn is_builtin_editing_or_paste_shortcut(sc: Shortcut) -> bool {
    let command = if cfg!(target_os = "macos") {
        sc.mods.cmd
    } else {
        sc.mods.ctrl
    };
    let word = if cfg!(target_os = "macos") {
        sc.mods.alt
    } else {
        sc.mods.ctrl
    };
    match sc.key {
        KeyCode::Char('a' | 'c' | 'x' | 'v' | 'z') => command && !sc.mods.alt,
        KeyCode::Char('y') => command && !sc.mods.alt && !cfg!(target_os = "macos"),
        KeyCode::Named(Key::Left | Key::Right) => {
            word || (cfg!(target_os = "macos") && sc.mods.cmd)
        }
        KeyCode::Named(Key::Insert) => !cfg!(target_os = "macos") && (sc.mods.ctrl || sc.mods.shift),
        KeyCode::Named(Key::Delete) => !cfg!(target_os = "macos") && sc.mods.shift && !sc.mods.ctrl,
        _ => false,
    }
}

pub fn resolve_cpui_shortcut_hid(sc: Shortcut) -> Option<(u16, u8, Option<Key>)> {
    let mask = mods_to_hid_mask(sc.mods);
    if mask == 0 || is_builtin_editing_or_paste_shortcut(sc) {
        return None;
    }
    match sc.key {
        KeyCode::Char(c) if sc.mods.ctrl || sc.mods.cmd || sc.mods.alt => {
            char_to_hid_usage(c).map(|usage| (usage, mask, None))
        }
        KeyCode::Named(k) => named_key_to_hid_usage(k).map(|usage| (usage, mask, Some(k))),
        _ => None,
    }
}

fn dispatch_cpui_shortcut(
    client: &KrpRemoteClient,
    sc: Shortcut,
) -> Option<(Option<Key>, u16, u8)> {
    let (usage, mask, handled_named) = resolve_cpui_shortcut_hid(sc)?;
    if let Err(err) = client.send_hid_key_with_modifiers(usage, true, mask) {
        record_input_send_error_throttled("send_hid_shortcut_down", &err);
    }
    if let Err(err) = client.send_hid_key_with_modifiers(usage, false, 0) {
        record_input_send_error_throttled("send_hid_shortcut_up", &err);
    }
    Some((handled_named, usage, mask))
}

pub fn resolve_cpui_key_hid(key: Key, remote_is_macos: bool) -> Option<(u16, u8)> {
    let cmd_or_ctrl = if remote_is_macos { 0x08 } else { 0x01 };
    let word_mod = if remote_is_macos { 0x04 } else { 0x01 };
    let (usage, mods): (u16, u8) = match key {
        Key::WordLeft => (0x50, word_mod),
        Key::WordRight => (0x4F, word_mod),
        Key::SelectAll => (0x04, cmd_or_ctrl),
        Key::Copy => (0x06, cmd_or_ctrl),
        Key::Cut => (0x1B, cmd_or_ctrl),
        Key::Undo => (0x1D, cmd_or_ctrl),
        Key::Redo => {
            if remote_is_macos {
                (0x1D, 0x08 | 0x02) // Cmd+Shift+Z
            } else {
                (0x1C, 0x01) // Ctrl+Y
            }
        }
        other => (named_key_to_hid_usage(other)?, 0),
    };
    Some((usage, mods))
}

fn dispatch_cpui_key(
    client: &KrpRemoteClient,
    key: Key,
    remote_is_macos: bool,
) -> Option<(u16, u8)> {
    let (usage, mods) = resolve_cpui_key_hid(key, remote_is_macos)?;
    if let Err(err) = client.send_hid_key_with_modifiers(usage, true, mods) {
        record_input_send_error_throttled("send_hid_key_down", &err);
    }
    if let Err(err) = client.send_hid_key_with_modifiers(usage, false, 0) {
        record_input_send_error_throttled("send_hid_key_up", &err);
    }
    Some((usage, mods))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpui::{App, Context, Offscreen, Sizing, Theme, Ui};

    #[test]
    fn single_frame_left_and_middle_click_emit_down_then_up() {
        let dst = Rect::new(100.0, 50.0, 400.0, 200.0);
        let mut prev_buttons = 0u8;
        let mut prev_norm = None;

        // Single-frame left click (`pressed=true, released=true, down=false`)
        let left_actions = compute_remote_pointer_actions(
            true,
            Some((300.0, 150.0)),
            dst,
            true,
            true,
            false,
            false,
            false,
            false,
            false,
            &mut prev_buttons,
            &mut prev_norm,
        );
        assert_eq!(
            left_actions,
            vec![
                PointerAction {
                    buttons: 0x01,
                    nx: 32_768,
                    ny: 32_768,
                },
                PointerAction {
                    buttons: 0x00,
                    nx: 32_768,
                    ny: 32_768,
                },
            ]
        );
        assert_eq!(prev_buttons, 0);

        // Single-frame middle click (`middle_pressed=true, middle_released=true, middle_down=false`)
        let middle_actions = compute_remote_pointer_actions(
            true,
            Some((300.0, 150.0)),
            dst,
            false,
            false,
            false,
            false,
            true,
            true,
            false,
            &mut prev_buttons,
            &mut prev_norm,
        );
        assert_eq!(
            middle_actions,
            vec![
                PointerAction {
                    buttons: 0x04,
                    nx: 32_768,
                    ny: 32_768,
                },
                PointerAction {
                    buttons: 0x00,
                    nx: 32_768,
                    ny: 32_768,
                },
            ]
        );

        // Secondary (right) click
        let right_actions = compute_remote_pointer_actions(
            true,
            Some((300.0, 150.0)),
            dst,
            false,
            false,
            false,
            true,
            false,
            false,
            false,
            &mut prev_buttons,
            &mut prev_norm,
        );
        assert_eq!(
            right_actions,
            vec![
                PointerAction {
                    buttons: 0x02,
                    nx: 32_768,
                    ny: 32_768,
                },
                PointerAction {
                    buttons: 0x00,
                    nx: 32_768,
                    ny: 32_768,
                },
            ]
        );
    }

    #[test]
    fn drag_continues_outside_hovered_area_until_release() {
        let dst = Rect::new(100.0, 50.0, 400.0, 200.0);
        let mut prev_buttons = 0u8;
        let mut prev_norm = None;

        // Press inside viewport
        let start = compute_remote_pointer_actions(
            true,
            Some((200.0, 100.0)),
            dst,
            true,
            false,
            true,
            false,
            false,
            false,
            false,
            &mut prev_buttons,
            &mut prev_norm,
        );
        assert_eq!(start.len(), 1);
        assert_eq!(start[0].buttons, 0x01);
        assert_eq!(prev_buttons, 0x01);

        // Move past the bottom-right edge (`hovered = false` while `down = true`)
        let drag_out = compute_remote_pointer_actions(
            false,
            Some((600.0, 400.0)),
            dst,
            false,
            false,
            true,
            false,
            false,
            false,
            false,
            &mut prev_buttons,
            &mut prev_norm,
        );
        assert_eq!(
            drag_out,
            vec![PointerAction {
                buttons: 0x01,
                nx: 65_535,
                ny: 65_535,
            }]
        );
        assert_eq!(prev_buttons, 0x01);

        // Release while outside (`down = false`)
        let release_out = compute_remote_pointer_actions(
            false,
            Some((600.0, 400.0)),
            dst,
            false,
            true,
            false,
            false,
            false,
            false,
            false,
            &mut prev_buttons,
            &mut prev_norm,
        );
        assert_eq!(
            release_out,
            vec![PointerAction {
                buttons: 0x00,
                nx: 65_535,
                ny: 65_535,
            }]
        );
        assert_eq!(prev_buttons, 0);
    }

    #[test]
    fn shortcut_hid_mapping_covers_ctrl_and_macos_cmd() {
        // Ctrl+S
        let ctrl_s = Shortcut {
            mods: Mods {
                ctrl: true,
                ..Mods::default()
            },
            key: KeyCode::Char('s'),
        };
        assert_eq!(resolve_cpui_shortcut_hid(ctrl_s), Some((0x16, 0x01, None)));

        // Alt+F4
        let alt_f4 = Shortcut {
            mods: Mods {
                alt: true,
                ..Mods::default()
            },
            key: KeyCode::Named(Key::F4),
        };
        assert_eq!(
            resolve_cpui_shortcut_hid(alt_f4),
            Some((0x3D, 0x04, Some(Key::F4)))
        );

        // Editing shortcuts adapt modifier bit to remote host OS
        assert_eq!(resolve_cpui_key_hid(Key::SelectAll, false), Some((0x04, 0x01)));
        assert_eq!(resolve_cpui_key_hid(Key::SelectAll, true), Some((0x04, 0x08)));
        assert_eq!(resolve_cpui_key_hid(Key::Copy, false), Some((0x06, 0x01)));
        assert_eq!(resolve_cpui_key_hid(Key::Copy, true), Some((0x06, 0x08)));
    }

    #[test]
    fn compute_remote_wheel_scroll_scales_and_clamps_axes() {
        assert_eq!(compute_remote_wheel_scroll(0.0, 0.0, true), None);
        assert_eq!(compute_remote_wheel_scroll(0.005, -0.009, false), None);

        let notched = compute_remote_wheel_scroll(0.0, 40.0, true).expect("notched y");
        assert!(!notched.0);
        assert_eq!(notched.1, 0.0);
        assert!((notched.2 - (-88.0)).abs() < 0.01);

        let expected_smooth_mult = if cfg!(target_os = "windows") { 2.2 } else { 4.2 };
        let smooth = compute_remote_wheel_scroll(-10.0, 20.0, false).expect("smooth xy");
        assert!(!smooth.0);
        assert!((smooth.1 - 10.0 * expected_smooth_mult).abs() < 0.01);
        assert!((smooth.2 - (-20.0 * expected_smooth_mult)).abs() < 0.01);

        let clamped = compute_remote_wheel_scroll(-500.0, 500.0, true).expect("clamped");
        assert_eq!(clamped, (false, 480.0, -480.0));
    }

    #[test]
    fn cpui_offscreen_button_and_custom_area_receive_clicks() {
        struct Harness {
            button_clicks: u32,
            area_actions: Vec<PointerAction>,
            prev_buttons: u8,
            prev_norm: Option<(i32, i32)>,
            area_rect: Rect,
            button_rect: Rect,
        }

        impl App for Harness {
            fn ui(&mut self, ui: &mut Ui<'_>) {
                ui.column().fill().p(12).gap(10).children(|ui| {
                    let btn = ui.button("Connect").response();
                    if btn.rect().w > 0.0 {
                        self.button_rect = btn.rect();
                    }
                    if btn.clicked() {
                        self.button_clicks += 1;
                    }
                    let area = ui
                        .custom_area(REMOTE_SCREEN_TAG, Sizing::FILL, Sizing::FILL)
                        .focusable()
                        .ime()
                        .keys(ALL_REMOTE_KEYS)
                        .response();
                    if area.rect().w > 0.0 {
                        self.area_rect = area.rect();
                    }
                    let input = ui.input();
                    let acts = compute_remote_pointer_actions(
                        area.hovered(),
                        input.pointer,
                        area.rect(),
                        input.pressed,
                        input.released,
                        input.down,
                        input.secondary,
                        input.middle_pressed,
                        input.middle_released,
                        input.middle_down,
                        &mut self.prev_buttons,
                        &mut self.prev_norm,
                    );
                    self.area_actions.extend(acts);
                });
            }
        }

        let mut target = Offscreen::new(640.0, 480.0, 1.0).expect("offscreen");
        let mut ctx = Context::new(Theme::dark());
        let mut app = Harness {
            button_clicks: 0,
            area_actions: Vec::new(),
            prev_buttons: 0,
            prev_norm: None,
            area_rect: Rect::default(),
            button_rect: Rect::default(),
        };

        // Frame 1: initial layout
        ctx.frame(&mut target, &mut app);
        assert!(app.button_rect.w > 0.0 && app.button_rect.h > 0.0);
        assert!(app.area_rect.w > 10.0 && app.area_rect.h > 10.0);

        // Single-frame click on the button
        let bx = app.button_rect.x + app.button_rect.w * 0.5;
        let by = app.button_rect.y + app.button_rect.h * 0.5;
        ctx.input.pointer = Some((bx, by));
        ctx.input.pressed = true;
        ctx.input.released = true;
        ctx.input.down = false;
        ctx.frame(&mut target, &mut app);
        assert_eq!(app.button_clicks, 1);

        // Single-frame click on the remote custom area
        let ax = app.area_rect.x + app.area_rect.w * 0.5;
        let ay = app.area_rect.y + app.area_rect.h * 0.5;
        ctx.input.pointer = Some((ax, ay));
        ctx.frame(&mut target, &mut app); // hover update
        ctx.input.pressed = true;
        ctx.input.released = true;
        ctx.input.down = false;
        ctx.frame(&mut target, &mut app);
        assert!(
            app.area_actions.iter().any(|a| a.buttons == 0x01)
                && app.area_actions.iter().any(|a| a.buttons == 0x00),
            "expected down+up pointer actions on custom_area, got {:?}",
            app.area_actions
        );
    }

    #[test]
    fn end_to_end_lite_viewer_clicks_and_keys_reach_krp_host() {
        use std::path::{Path, PathBuf};
        use std::sync::Mutex;

        use cpui::{App, Context, Offscreen, Sizing, Theme, Ui};
        use kuku_proto::{KrpInputPacket, RemoteAppEntry, TargetCapabilities};
        use kuku_remote::{RemoteHostBackend, spawn_krp_host_server};

        struct MockWindowsHost {
            staging: PathBuf,
            received: Arc<Mutex<Vec<(String, KrpInputPacket)>>>,
        }

        impl RemoteHostBackend for MockWindowsHost {
            fn host_identity(&self) -> (String, String, String) {
                (
                    "win-host-e2e".into(),
                    "Win11 Test Host".into(),
                    "windows".into(),
                )
            }
            fn requires_pin(&self) -> bool {
                true
            }
            fn verify_pin(&self, pin: Option<&str>) -> bool {
                pin == Some("654321")
            }
            fn verify_pin_channel_bound(
                &self,
                transcript_id: &[u8; 32],
                proof: &str,
            ) -> Option<bool> {
                Some(kuku_remote::verify_exact_pin_channel_binding(
                    transcript_id,
                    proof,
                    "654321",
                ))
            }
            fn staging_dir(&self) -> PathBuf {
                self.staging.clone()
            }
            fn list_targets(&self) -> Vec<RemoteTargetSummary> {
                vec![RemoteTargetSummary {
                    id: "display-0".into(),
                    name: "Primary Monitor".into(),
                    status: "online".into(),
                    resolution: (1920, 1080),
                    refresh_rate: 60,
                    android_api: None,
                    capabilities: TargetCapabilities::for_desktop_host(
                        kuku_proto::RemoteNodeKind::WindowsDesktop,
                        1,
                        60,
                    ),
                    battery_percent: None,
                }]
            }
            fn start_target(&self, _t: &str) -> Result<(), String> {
                Ok(())
            }
            fn stop_target(&self, _t: &str) -> Result<(), String> {
                Ok(())
            }
            fn clone_target(&self, _t: &str, _n: Option<&str>) -> Result<String, String> {
                Err("unsupported".into())
            }
            fn list_apps(&self, _t: &str) -> Result<Vec<RemoteAppEntry>, String> {
                Ok(Vec::new())
            }
            fn launch_app(
                &self,
                _t: &str,
                _p: &str,
                _a: bool,
                _o: Option<&str>,
            ) -> Result<String, String> {
                Ok("ok".into())
            }
            fn install_staged_package(
                &self,
                _t: &str,
                _p: &Path,
                _a: bool,
            ) -> Result<(Option<String>, String), String> {
                Ok((None, "ok".into()))
            }
            fn get_clipboard(&self, _t: &str) -> Result<String, String> {
                Ok(String::new())
            }
            fn set_clipboard(&self, _t: &str, _text: &str) -> Result<(), String> {
                Ok(())
            }
            fn latest_frame_seq(&self, _t: &str) -> Option<u32> {
                None
            }
            fn latest_rgba_frame(&self, _t: &str) -> Option<(u32, u32, u32, u16, Arc<Vec<u8>>)> {
                None
            }
            fn send_key_combo(&self, _t: &str, combo: &str) -> Result<String, String> {
                Ok(format!("combo:{combo}"))
            }
            fn dispatch_input(&self, target_id: &str, packet: KrpInputPacket) -> Result<(), String> {
                self.received
                    .lock()
                    .unwrap()
                    .push((target_id.to_owned(), packet));
                Ok(())
            }
        }

        let tmp_dir = std::env::temp_dir().join(format!(
            "kuku-lite-e2e-input-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let staging_dir = tmp_dir.join("staging");
        let data_dir = tmp_dir.join("data");
        std::fs::create_dir_all(&staging_dir).expect("create staging");
        std::fs::create_dir_all(&data_dir).expect("create data");

        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("build test tokio runtime");
        kuku_remote_backend::register_runtime_handle(rt.handle().clone());

        let received = Arc::new(Mutex::new(Vec::new()));
        let mock_host = Arc::new(MockWindowsHost {
            staging: staging_dir,
            received: Arc::clone(&received),
        });
        let (stop_tx, stop_rx) = watch::channel(false);
        let port = rt
            .block_on(async {
                spawn_krp_host_server(
                    "127.0.0.1:0",
                    Arc::clone(&mock_host) as Arc<dyn RemoteHostBackend>,
                    stop_rx,
                )
            })
            .expect("spawn_krp_host_server");

        let backend = Arc::new(RemoteAppState::with_data_dir_headless_mcp(data_dir));
        let (msg_tx, _msg_rx) = tokio::sync::mpsc::unbounded_channel::<LiteMsg>();
        let ui_port = Arc::new(LiteUiPort::new(msg_tx.clone(), false));

        let session = rt
            .block_on(connect_direct(
                format!("127.0.0.1:{port}"),
                Some("654321".to_owned()),
                Arc::clone(&backend),
                ui_port,
                msg_tx,
            ))
            .expect("connect_direct to mock windows host");

        struct ViewerHarness {
            session: ActiveRemoteSession,
            prev_buttons: u8,
            prev_norm: Option<(i32, i32)>,
            needs_focus: bool,
            area_rect: Rect,
        }

        impl App for ViewerHarness {
            fn ui(&mut self, ui: &mut Ui<'_>) {
                let area = ui
                    .custom_area(REMOTE_SCREEN_TAG, Sizing::FILL, Sizing::FILL)
                    .focusable()
                    .ime()
                    .keys(ALL_REMOTE_KEYS)
                    .response();
                if area.rect().w > 0.0 {
                    self.area_rect = area.rect();
                }
                handle_remote_input(
                    &mut self.session,
                    &area,
                    ui,
                    area.rect(),
                    &mut self.prev_buttons,
                    &mut self.prev_norm,
                    &mut self.needs_focus,
                );
            }
        }

        let mut target = Offscreen::new(800.0, 600.0, 1.0).expect("offscreen");
        let mut ctx = Context::new(Theme::dark());
        let mut harness = ViewerHarness {
            session,
            prev_buttons: 0,
            prev_norm: None,
            needs_focus: true,
            area_rect: Rect::default(),
        };

        // Initial frame to establish layout & focus
        ctx.frame(&mut target, &mut harness);
        assert!(harness.area_rect.w > 100.0 && harness.area_rect.h > 100.0);

        let cx = harness.area_rect.x + harness.area_rect.w * 0.5;
        let cy = harness.area_rect.y + harness.area_rect.h * 0.5;

        // 1. Hover move
        ctx.input.pointer = Some((cx, cy));
        ctx.frame(&mut target, &mut harness);

        // 2. Normal press + release click across two frames
        ctx.input.pointer = Some((cx + 20.0, cy + 10.0));
        ctx.input.pressed = true;
        ctx.input.down = true;
        ctx.frame(&mut target, &mut harness);

        ctx.input.pointer = Some((cx + 20.0, cy + 10.0));
        ctx.input.released = true;
        ctx.input.down = false;
        ctx.frame(&mut target, &mut harness);

        // 3. Single-frame quick click (tap-to-click)
        ctx.input.pointer = Some((cx - 10.0, cy - 10.0));
        ctx.input.pressed = true;
        ctx.input.released = true;
        ctx.input.down = false;
        ctx.frame(&mut target, &mut harness);

        // 4. Right click
        ctx.input.pointer = Some((cx, cy));
        ctx.input.secondary = true;
        ctx.frame(&mut target, &mut harness);

        // 5. Enter key press
        ctx.input.keys.push(Key::Enter);
        ctx.frame(&mut target, &mut harness);

        let mut all_arrived = false;
        for _ in 0..100 {
            // Pump one more viewer frame so ack is polled into `last_input_ack_gen`
            ctx.frame(&mut target, &mut harness);
            let packets = received.lock().unwrap();
            let has_left_down = packets.iter().filter(|(_, p)| {
                matches!(p, KrpInputPacket::PointerMouse { relative: false, buttons, .. } if *buttons == 0x01)
            }).count() >= 2;
            let has_right_down = packets.iter().any(|(_, p)| {
                matches!(p, KrpInputPacket::PointerMouse { relative: false, buttons, .. } if *buttons == 0x02)
            });
            let has_left_up = packets.iter().filter(|(_, p)| {
                matches!(p, KrpInputPacket::PointerMouse { relative: false, buttons, .. } if *buttons == 0x00)
            }).count() >= 2;
            let has_enter_down = packets.iter().any(|(_, p)| {
                matches!(p, KrpInputPacket::HidKey { usb_hid_usage: 0x28, pressed: true, .. })
            });
            let acked = matches!(
                harness.session.client.latest_input_ack(),
                Some((_, ack)) if ack.status == InputAckStatus::Acked
            );
            if has_left_down && has_right_down && has_left_up && has_enter_down && acked {
                all_arrived = true;
                break;
            }
            drop(packets);
            std::thread::sleep(Duration::from_millis(20));
        }

        let captured = received.lock().unwrap().clone();
        assert!(
            all_arrived,
            "expected left down+up (normal + single-frame), right click, Enter key, and InputAckStatus::Acked; got packets={captured:?}, ack={:?}",
            harness.session.client.latest_input_ack()
        );

        harness.session.shutdown();
        let _ = stop_tx.send(true);
        drop(rt);
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
