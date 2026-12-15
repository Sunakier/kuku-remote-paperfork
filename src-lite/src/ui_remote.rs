//! Remote Controller (`主控端`) Device Hub & Live Screen Viewer for `kuku-remote-lite`.

use std::sync::Arc;

use cpui::{Color, IconName, Place, Rect, Side, Sizing, Ui};
use kuku_proto::{MeshNodeSummary, NavActionCode, StreamQualityPreset, TransportPathKind};
use kuku_remote::{DirectNetwork, DiscoveredPeer, SavedHostBookmark};
use kuku_remote_backend::ops;

use crate::remote_session::{
    self, ALL_REMOTE_KEYS, CodecPref, REMOTE_SCREEN_TAG, ScaleMode,
};
use crate::state::{short_id, ConnectMode, DeviceFilter, Lang, LiteAppState, LiteMsg, Tab};

pub fn render_remote_tab(state: &mut LiteAppState, ui: &mut Ui<'_>) {
    if state.active_remote.is_some() {
        render_active_viewer(state, ui);
    } else {
        render_device_hub(state, ui);
    }
}

fn os_icon_for_platform(os: &str) -> IconName {
    let lower = os.to_ascii_lowercase();
    if lower.contains("android") || lower.contains("ios") || lower.contains("harmony") {
        IconName::Smartphone
    } else if lower.contains("mac") || lower.contains("darwin") {
        IconName::Laptop
    } else if lower.contains("linux") {
        IconName::Server
    } else {
        IconName::Monitor
    }
}

fn matches_query(query: &str, fields: &[&str]) -> bool {
    let q = query.trim();
    if q.is_empty() {
        return true;
    }
    let q_lower = q.to_ascii_lowercase();
    fields
        .iter()
        .any(|f| f.to_ascii_lowercase().contains(&q_lower))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceStatus {
    LocalSelf,
    OnlineReady,
    OnlineHostPaused,
    Offline,
}

pub fn classify_mesh_device(
    node: &MeshNodeSummary,
    is_self: bool,
    lan_peers: &[DiscoveredPeer],
) -> (DeviceStatus, Option<String>) {
    let live_lan_addr = lan_peers
        .iter()
        .find(|p| p.beacon.host_id == node.device_id)
        .map(|p| p.addr.clone());

    let status = if is_self {
        DeviceStatus::LocalSelf
    } else if live_lan_addr.is_some()
        || (node.online && (node.krp_port > 0 || !node.targets.is_empty()))
    {
        DeviceStatus::OnlineReady
    } else if node.online {
        DeviceStatus::OnlineHostPaused
    } else {
        DeviceStatus::Offline
    };
    (status, live_lan_addr)
}

fn format_last_seen_ago(last_seen_ms: u64, lang: Lang) -> String {
    if last_seen_ms == 0 {
        return lang
            .pick("暂无在线记录", "Never seen online")
            .to_owned();
    }
    let now_ms = kuku_remote::now_epoch_ms();
    let elapsed_sec = now_ms.saturating_sub(last_seen_ms) / 1000;
    if elapsed_sec < 60 {
        lang.pick("刚刚离线", "Just went offline").to_owned()
    } else if elapsed_sec < 3600 {
        let m = elapsed_sec / 60;
        if lang == Lang::Zh {
            format!("{m} 分钟前在线")
        } else {
            format!("{m}m ago")
        }
    } else if elapsed_sec < 86_400 {
        let h = elapsed_sec / 3600;
        if lang == Lang::Zh {
            format!("{h} 小时前在线")
        } else {
            format!("{h}h ago")
        }
    } else {
        let d = elapsed_sec / 86_400;
        if lang == Lang::Zh {
            format!("{d} 天前在线")
        } else {
            format!("{d}d ago")
        }
    }
}

/// Reusable non-clipping Mesh / Private-Cloud device row with unmistakable Online vs Offline status.
pub fn render_mesh_device_row(
    state: &mut LiteAppState,
    ui: &mut Ui<'_>,
    node: MeshNodeSummary,
    is_self: bool,
    connecting: bool,
) {
    let lang = state.lang;
    let t = ui.theme();
    let icon = os_icon_for_platform(&node.os_platform);
    let (status, live_lan_addr) = classify_mesh_device(&node, is_self, &state.lan_peers);

    let (dot_color, icon_color, row_opacity, is_surface) = match status {
        DeviceStatus::OnlineReady => (Color::hex(0x22c55e), Color::hex(0x16a34a), 1.0, true),
        DeviceStatus::LocalSelf => (t.accent, t.accent, 1.0, true),
        DeviceStatus::OnlineHostPaused => (Color::hex(0xf59e0b), Color::hex(0xd97706), 0.92, true),
        DeviceStatus::Offline => (Color::hex(0x64748b), t.muted_foreground, 0.62, false),
    };

    let subtitle = match status {
        DeviceStatus::Offline => format!(
            "{}  ·  ID {}",
            format_last_seen_ago(node.last_seen_ms, lang),
            short_id(&node.device_id)
        ),
        DeviceStatus::OnlineHostPaused => format!(
            "{}  ·  ID {}",
            lang.pick("对方已登录但未开启被控", "Signed in · Host paused"),
            short_id(&node.device_id)
        ),
        DeviceStatus::OnlineReady | DeviceStatus::LocalSelf => {
            let lan_hint = live_lan_addr
                .as_ref()
                .map(|a| format!("  ·  LAN {a}"))
                .or_else(|| node.lan_addrs.first().map(|a| format!("  ·  {a}")))
                .unwrap_or_default();
            format!("ID {}{lan_hint}", short_id(&node.device_id))
        }
    };

    let mut row = ui.row().w_fill().px(12).py(10).gap(12).items_center().rounded_md();
    row = if is_surface {
        row.bg_surface().bordered()
    } else {
        row.bg_muted()
    };
    if row_opacity < 1.0 {
        row = row.opacity(row_opacity);
    }

    row.children(|ui| {
        // Platform icon tile
        ui.row()
            .size(34, 34)
            .bg(t.muted)
            .rounded_md()
            .center()
            .children(|ui| {
                ui.icon(icon).size(18).text_color(icon_color);
            });

        // Truncated device name + status indicator + metadata
        ui.column().w_fill().min_w(0).gap(3).children(|ui| {
            ui.row().w_fill().min_w(0).gap(6).items_center().children(|ui| {
                ui.row().size(8, 8).rounded(4).bg(dot_color);
                let title_el = ui.text(&node.display_name).font_semibold();
                if status == DeviceStatus::Offline {
                    title_el.text_color(t.muted_foreground).truncate();
                } else {
                    title_el.truncate();
                }
                ui.badge(&node.os_platform);
                match status {
                    DeviceStatus::LocalSelf => {
                        ui.badge(lang.pick("本机", "This Device")).primary();
                    }
                    DeviceStatus::OnlineReady => {
                        ui.badge(lang.pick("在线", "Online")).success();
                        if live_lan_addr.is_some() {
                            ui.badge("LAN").success();
                        }
                    }
                    DeviceStatus::OnlineHostPaused => {
                        ui.badge(lang.pick("未开被控", "Host Paused")).warning();
                    }
                    DeviceStatus::Offline => {
                        ui.badge(lang.pick("离线", "Offline"));
                    }
                }
            });
            ui.text(&subtitle).text_sm().muted().mono().truncate();
        });

        // Action buttons
        ui.row().gap(6).items_center().children(|ui| {
            match status {
                DeviceStatus::LocalSelf => {
                    ui.button(lang.pick("当前本机", "Local Host"))
                        .outline()
                        .small()
                        .disabled(true);
                }
                DeviceStatus::OnlineReady => {
                    if ui
                        .button(lang.pick("连接控制", "Connect"))
                        .icon(IconName::Play)
                        .primary()
                        .small()
                        .loading(connecting)
                        .clicked()
                    {
                        if let Some(addr) = live_lan_addr.clone()
                            && !node.online
                        {
                            state.connect_direct_addr(addr, None);
                        } else {
                            state.connect_mesh_node(node.clone());
                        }
                    }
                }
                DeviceStatus::OnlineHostPaused => {
                    ui.button(lang.pick("未开被控", "Paused"))
                        .outline()
                        .small()
                        .disabled(true);
                }
                DeviceStatus::Offline => {
                    if node.is_wol_ready() {
                        let waking = state.is_busy("wake_device");
                        if ui
                            .button(lang.pick("远程开机 (WoL)", "Wake (WoL)"))
                            .icon(IconName::Power)
                            .outline()
                            .small()
                            .loading(waking)
                            .clicked()
                            && !waking
                        {
                            let b = Arc::clone(&state.backend);
                            let did = node.device_id.clone();
                            let macs = node.wol_macs.clone();
                            let bcasts = node.wol_broadcast_addrs.clone();
                            state.set_busy("wake_device", true);
                            state.spawn_backend(async move {
                                LiteMsg::WakeDeviceResult(
                                    kuku_remote_backend::ops::wake_remote_device(
                                        &b,
                                        did,
                                        Some(macs),
                                        Some(bcasts),
                                    )
                                    .await,
                                )
                            });
                        }
                    } else {
                        ui.button(lang.pick("设备离线", "Offline"))
                            .outline()
                            .small()
                            .disabled(true);
                    }
                }
            }

            if ui
                .button(lang.pick("复制ID", "Copy ID"))
                .icon(IconName::Copy)
                .icon_only()
                .tooltip(lang.pick("复制完整设备 ID", "Copy full Device ID"))
                .outline()
                .small()
                .clicked()
            {
                ui.copy_text(&node.device_id);
                state.toast(lang.pick("已复制设备 ID", "Device ID copied"), false);
            }
        });
    });
}

/// Renders a list of mesh devices partitioned cleanly into Online and Offline groups.
pub fn render_grouped_mesh_devices(
    state: &mut LiteAppState,
    ui: &mut Ui<'_>,
    nodes: Vec<MeshNodeSummary>,
    connecting: bool,
) {
    let lang = state.lang;
    let self_id = state.backend.device_id.clone();

    let mut online_nodes = Vec::new();
    let mut offline_nodes = Vec::new();
    for node in nodes {
        let is_self = node.device_id == self_id;
        let (status, _) = classify_mesh_device(&node, is_self, &state.lan_peers);
        if matches!(status, DeviceStatus::Offline) {
            offline_nodes.push((node, is_self));
        } else {
            online_nodes.push((node, is_self));
        }
    }

    let has_online = !online_nodes.is_empty();
    if has_online {
        ui.row().w_fill().gap(6).items_center().children(|ui| {
            ui.row().size(8, 8).rounded(4).bg(Color::hex(0x22c55e));
            ui.text(format!(
                "{} ({})",
                lang.pick("在线设备", "Online Devices"),
                online_nodes.len()
            ))
            .text_sm()
            .font_semibold();
        });
        for (node, is_self) in online_nodes {
            render_mesh_device_row(state, ui, node, is_self, connecting);
        }
    }

    if !offline_nodes.is_empty() {
        if has_online {
            ui.separator();
        }
        ui.row().w_fill().gap(6).items_center().children(|ui| {
            ui.row().size(8, 8).rounded(4).bg(Color::hex(0x64748b));
            ui.text(format!(
                "{} ({})",
                lang.pick("离线设备", "Offline Devices"),
                offline_nodes.len()
            ))
            .text_sm()
            .muted()
            .font_semibold();
        });
        for (node, is_self) in offline_nodes {
            render_mesh_device_row(state, ui, node, is_self, connecting);
        }
    }
}

fn render_quick_relay_bar(state: &mut LiteAppState, ui: &mut Ui<'_>) {
    let lang = state.lang;
    let theme = ui.theme();
    let probing = state.is_busy("relay_probe");
    let effective_sh_id = state.effective_self_hosted_relay_id();
    let has_sh_or_private =
        !state.self_hosted_relays.is_empty() || state.private_cloud.enabled;

    let mut opts: Vec<(String, String)> = vec![(
        "official:".to_owned(),
        lang.pick("官方中继 · 自动选优", "Official · Auto Best")
            .to_owned(),
    )];
    for node in &state.official_relays {
        let rtt_txt = match state.relay_rtts.get(&node.node_id) {
            Some(Some(ms)) => format!(" · {ms} ms"),
            Some(None) => format!(" · {}", lang.pick("超时", "Timeout")),
            None => String::new(),
        };
        opts.push((
            format!("official:{}", node.node_id),
            format!(
                "{}: {} ({}){rtt_txt}",
                lang.pick("官方", "Official"),
                node.display_name,
                node.region
            ),
        ));
    }
    for sh in &state.self_hosted_relays {
        let rtt_txt = match state.relay_rtts.get(&sh.id) {
            Some(Some(ms)) => format!(" · {ms} ms"),
            Some(None) => format!(" · {}", lang.pick("超时", "Timeout")),
            None => String::new(),
        };
        opts.push((
            format!("sh:{}", sh.id),
            format!("{}: {}{rtt_txt}", lang.pick("自建", "Self-Hosted"), sh.name),
        ));
    }
    if state.private_cloud.enabled {
        let rtt_txt = match state.relay_rtts.get("private-cloud") {
            Some(Some(ms)) => format!(" · {ms} ms"),
            Some(None) => format!(" · {}", lang.pick("超时", "Timeout")),
            None => String::new(),
        };
        opts.push((
            "sh:private-cloud".to_owned(),
            format!("{}{rtt_txt}", lang.pick("私有云节点", "Private Cloud")),
        ));
    }

    let current_val = if !effective_sh_id.is_empty()
        && effective_sh_id != kuku_remote::OFFICIAL_RELAY_OVERRIDE_ID
    {
        format!("sh:{effective_sh_id}")
    } else if !state.preferred_official_relay_id.is_empty() {
        let val = format!("official:{}", state.preferred_official_relay_id);
        if !opts.iter().any(|(k, _)| k == &val) {
            opts.push((
                val.clone(),
                format!(
                    "{}: {}",
                    lang.pick("官方", "Official"),
                    state.preferred_official_relay_id
                ),
            ));
        }
        val
    } else {
        "official:".to_owned()
    };

    let mut picked = current_val;
    ui.row()
        .w_fill()
        .px(10)
        .py(6)
        .gap(8)
        .bg_muted()
        .rounded_md()
        .items_center()
        .flex_wrap()
        .children(|ui| {
            ui.icon(IconName::Globe).size(15).text_color(theme.accent);
            ui.text(lang.pick("中继节点", "Relay Node"))
                .text_sm()
                .font_semibold();
            if ui.select(&mut picked, &opts).changed() {
                if let Some(sh_id) = picked.strip_prefix("sh:") {
                    state.select_preferred_self_hosted_relay(sh_id.to_owned());
                } else if let Some(off_id) = picked.strip_prefix("official:") {
                    if has_sh_or_private {
                        state.select_preferred_self_hosted_relay(
                            kuku_remote::OFFICIAL_RELAY_OVERRIDE_ID.to_owned(),
                        );
                    }
                    state.select_preferred_official_relay(off_id.to_owned());
                }
            }
            ui.spacer();
            if ui
                .button(lang.pick("测速", "Ping"))
                .icon(IconName::Zap)
                .outline()
                .small()
                .loading(probing)
                .clicked()
            {
                state.probe_all_relay_rtts();
            }
            if ui
                .button(lang.pick("中继设置", "Relay Settings"))
                .outline()
                .small()
                .clicked()
            {
                state.tab = Tab::Relay;
            }
        });
}

fn render_device_hub(state: &mut LiteAppState, ui: &mut Ui<'_>) {
    let lang = state.lang;
    let backend = Arc::clone(&state.backend);
    #[cfg(feature = "readme-demo")]
    let is_demo = state.demo_active;
    #[cfg(not(feature = "readme-demo"))]
    let is_demo = false;
    if !is_demo {
        state.bookmarks = ops::list_bookmarks(&backend);
    }
    let connecting = state.is_busy("remote_connect");
    let theme = ui.theme();

    ui.column().w_fill().gap(14).children(|ui| {
        // Card 1: Quick Remote Connect (Direct IP:Port or Self-Hosted Relay Peer Code)
        ui.card().w_fill().children(|ui| {
            ui.column().w_fill().gap(10).children(|ui| {
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    ui.icon(IconName::Zap).size(18).text_color(theme.accent);
                    ui.heading(lang.pick("快速发起控制", "Quick Connect"));
                    ui.spacer();
                    ui.segmented(&mut state.connect_mode)
                        .small()
                        .children(|g| {
                            g.item(ConnectMode::Direct, lang.pick("IP 直连", "Direct IP"))
                                .icon(IconName::Link);
                            g.item(ConnectMode::Relay, lang.pick("中继识别码", "Relay Code"))
                                .icon(IconName::Globe);
                        });
                });

                match state.connect_mode {
                    ConnectMode::Direct => {
                        ui.row().w_fill().gap(8).items_center().children(|ui| {
                            ui.text_input(&mut state.direct_addr_input)
                                .icon(IconName::Link)
                                .placeholder("192.168.1.100:19850")
                                .w_fill();
                            ui.text_input(&mut state.direct_pin_input)
                                .placeholder(lang.pick("安全码 (可选)", "PIN (opt)"))
                                .password()
                                .revealable()
                                .w(165);
                            if ui
                                .button(lang.pick("连接控制", "Connect"))
                                .icon(IconName::Play)
                                .primary()
                                .loading(connecting)
                                .clicked()
                                && !connecting
                            {
                                let addr = state.direct_addr_input.clone();
                                state.connect_direct_addr(addr, None);
                            }
                            if ui
                                .button(lang.pick("收藏", "Save"))
                                .icon(IconName::Bookmark)
                                .icon_only()
                                .tooltip(lang.pick("保存为常用书签", "Save as bookmark"))
                                .outline()
                                .clicked()
                            {
                                let addr = state.direct_addr_input.trim().to_owned();
                                if !addr.is_empty() {
                                    let pin = (!state.direct_pin_input.trim().is_empty())
                                        .then(|| state.direct_pin_input.trim().to_owned());
                                    if !state.bookmarks.iter().any(|b| b.addr == addr) {
                                        let bm = SavedHostBookmark {
                                            host_id: format!("direct-{addr}"),
                                            host_name: addr.clone(),
                                            addr,
                                            security_pin: pin,
                                            host_identity_pubkey_hex: None,
                                            ..Default::default()
                                        };
                                        match ops::upsert_bookmark(bm, &backend) {
                                            Ok(list) => {
                                                state.bookmarks = list;
                                                state.toast(
                                                    lang.pick("已保存至常用主机", "Bookmark saved"),
                                                    false,
                                                );
                                            }
                                            Err(err) => state.toast(err, true),
                                        }
                                    }
                                }
                            }
                        });
                    }
                    ConnectMode::Relay => {
                        let mut relays = state.self_hosted_relays.clone();
                        if state.private_cloud.enabled
                            && !state.private_cloud.ws_url.trim().is_empty()
                            && !relays.iter().any(|r| r.id == "private-cloud")
                            && let Some(cfg) = backend
                                .standby_sh_config
                                .read()
                                .ok()
                                .and_then(|g| g.clone())
                        {
                            relays.push(kuku_remote_backend::ops::standby_cfg_to_relay_node(cfg));
                        }
                        if relays.is_empty() {
                            ui.row()
                                .w_fill()
                                .p(10)
                                .gap(10)
                                .items_center()
                                .bg_muted()
                                .rounded_md()
                                .children(|ui| {
                                    ui.text(lang.pick(
                                        "尚未配置自建中继或私有云节点，请先在「中继与网络」添加节点或导入分享码。",
                                        "No self-hosted relays or private cloud configured yet. Add one in Relays & Network.",
                                    ))
                                    .text_sm()
                                    .muted();
                                    ui.spacer();
                                    if ui
                                        .button(lang.pick("去配置中继", "Configure Relays"))
                                        .outline()
                                        .small()
                                        .clicked()
                                    {
                                        state.tab = Tab::Relay;
                                    }
                                });
                        } else {
                            if state.selected_relay_idx >= relays.len() {
                                state.selected_relay_idx = 0;
                            }
                            let relay_opts: Vec<(usize, String)> = relays
                                .iter()
                                .enumerate()
                                .map(|(i, r)| (i, format!("{} ({})", r.name, r.ws_url)))
                                .collect();
                            ui.row().w_fill().gap(8).items_center().children(|ui| {
                                ui.select(&mut state.selected_relay_idx, &relay_opts);
                                ui.text_input(&mut state.peer_code_input)
                                    .placeholder(lang.pick("输入 9 位识别码 / 房间号", "Peer code"))
                                    .w_fill();
                                ui.text_input(&mut state.direct_pin_input)
                                    .placeholder(lang.pick("安全码 (可选)", "PIN (opt)"))
                                    .password()
                                    .revealable()
                                    .w(150);
                                if ui
                                    .button(lang.pick("中继连接", "Connect"))
                                    .icon(IconName::Play)
                                    .primary()
                                    .loading(connecting)
                                    .clicked()
                                    && !connecting
                                {
                                    let relay = relays[state.selected_relay_idx].clone();
                                    let code = state.peer_code_input.clone();
                                    let pin = (!state.direct_pin_input.trim().is_empty())
                                        .then(|| state.direct_pin_input.clone());
                                    let b = Arc::clone(&backend);
                                    let ui_port = Arc::clone(&state.ui_port);
                                    let tx = state.tx.clone();
                                    kuku_proto::record_diag(
                                        kuku_proto::DiagLevel::Info,
                                        "lite.remote",
                                        &format!(
                                            "connect_self_hosted_peer start relay={} code={}",
                                            relay.name,
                                            code.trim()
                                        ),
                                    );
                                    state.busy_flags.insert("remote_connect", true);
                                    state.spawn_backend(async move {
                                        LiteMsg::RemoteConnected(
                                            remote_session::connect_self_hosted_peer(
                                                relay, code, pin, b, ui_port, tx,
                                            )
                                            .await,
                                        )
                                    });
                                }
                            });
                        }
                    }
                }
            });
        });

        // Search & online filter bar
        ui.row().w_fill().gap(8).items_center().children(|ui| {
            ui.text_input(&mut state.device_search_input)
                .icon(IconName::Search)
                .clearable()
                .placeholder(lang.pick(
                    "筛选设备名称、系统、IP 或识别码...",
                    "Filter devices by name, OS, IP, or ID...",
                ))
                .w_fill();
            ui.segmented(&mut state.device_filter)
                .small()
                .children(|g| {
                    g.item(DeviceFilter::All, lang.pick("全部设备", "All"));
                    g.item(DeviceFilter::Online, lang.pick("仅在线", "Online"));
                });
        });

        // Card 2: Account & Private Cloud Devices
        let mut cloud_devices = state.mesh_nodes.clone();
        for p in &state.private_cloud_peers {
            if !cloud_devices.iter().any(|n| n.device_id == p.device_id) {
                cloud_devices.push(p.clone());
            }
        }
        cloud_devices.sort_by(|a, b| {
            let a_self = a.device_id == backend.device_id;
            let b_self = b.device_id == backend.device_id;
            let (a_st, _) = classify_mesh_device(a, a_self, &state.lan_peers);
            let (b_st, _) = classify_mesh_device(b, b_self, &state.lan_peers);
            let tier = |s: DeviceStatus| match s {
                DeviceStatus::OnlineReady => 0u8,
                DeviceStatus::LocalSelf => 1u8,
                DeviceStatus::OnlineHostPaused => 2u8,
                DeviceStatus::Offline => 3u8,
            };
            tier(a_st)
                .cmp(&tier(b_st))
                .then_with(|| b.last_seen_ms.cmp(&a.last_seen_ms))
                .then_with(|| a.display_name.cmp(&b.display_name))
        });

        let query = state.device_search_input.clone();
        let online_only = state.device_filter == DeviceFilter::Online;
        let filtered_cloud: Vec<MeshNodeSummary> = cloud_devices
            .iter()
            .filter(|n| {
                if !online_only {
                    return true;
                }
                let is_self = n.device_id == backend.device_id;
                let (st, _) = classify_mesh_device(n, is_self, &state.lan_peers);
                !matches!(st, DeviceStatus::Offline)
            })
            .filter(|n| {
                matches_query(
                    &query,
                    &[
                        &n.display_name,
                        &n.os_platform,
                        &n.device_id,
                        &n.lan_addrs.join(" "),
                    ],
                )
            })
            .cloned()
            .collect();

        ui.card().w_fill().children(|ui| {
            ui.column().w_fill().gap(10).children(|ui| {
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    ui.icon(IconName::Cloud).size(18).text_color(theme.accent);
                    ui.heading(format!(
                        "{} ({})",
                        lang.pick("账号与私有云设备", "Account & Cloud Devices"),
                        filtered_cloud.len()
                    ));
                    ui.spacer();
                    if !state.account.signed_in
                        && ui
                            .button(lang.pick("登录同步设备", "Sign In"))
                            .icon(IconName::LogIn)
                            .outline()
                            .small()
                            .clicked()
                    {
                        state.tab = Tab::Account;
                    }
                    if ui
                        .button(lang.pick("刷新", "Refresh"))
                        .icon(IconName::Refresh)
                        .outline()
                        .small()
                        .clicked()
                    {
                        state.refresh_devices();
                    }
                });
                render_quick_relay_bar(state, ui);

                if cloud_devices.is_empty() {
                    ui.column()
                        .w_fill()
                        .py(18)
                        .gap(8)
                        .items_center()
                        .children(|ui| {
                            ui.icon(IconName::Monitor)
                                .size(28)
                                .text_color(theme.muted_foreground);
                            ui.text(if state.account.signed_in {
                                lang.pick("当前账号下暂无远控设备", "No devices in this account yet")
                            } else {
                                lang.pick(
                                    "尚未登录账号，登录后可一键连接名下所有设备",
                                    "Sign in to sync and connect your devices in one click",
                                )
                            })
                            .font_medium();
                            ui.text(lang.pick(
                                "也可以使用上方「快速发起控制」或下方「局域网发现」进行直连。",
                                "You can also connect directly via Quick Connect above or LAN discovery below.",
                            ))
                            .text_sm()
                            .muted();
                            ui.row().gap(8).children(|ui| {
                                if !state.account.signed_in
                                    && ui
                                        .button(lang.pick("前往登录账号", "Go to Account"))
                                        .icon(IconName::LogIn)
                                        .primary()
                                        .small()
                                        .clicked()
                                {
                                    state.tab = Tab::Account;
                                }
                                if ui
                                    .button(lang.pick("扫描局域网设备", "Scan LAN"))
                                    .icon(IconName::Wifi)
                                    .outline()
                                    .small()
                                    .clicked()
                                {
                                    state.scan_lan();
                                }
                            });
                        });
                } else if filtered_cloud.is_empty() {
                    ui.text(lang.pick(
                        "没有符合筛选条件的设备，请清空搜索词或切换为「全部设备」。",
                        "No devices match your current search or filter.",
                    ))
                    .text_sm()
                    .muted();
                } else {
                    render_grouped_mesh_devices(state, ui, filtered_cloud, connecting);
                }
            });
        });

        // Card 3: LAN Discovered Devices
        let filtered_lan: Vec<_> = state
            .lan_peers
            .iter()
            .filter(|p| {
                matches_query(
                    &query,
                    &[&p.beacon.host_name, &p.beacon.platform, &p.addr, &p.beacon.host_id],
                )
            })
            .cloned()
            .collect();

        ui.card().w_fill().children(|ui| {
            ui.column().w_fill().gap(10).children(|ui| {
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    ui.icon(IconName::Wifi).size(18).text_color(theme.success);
                    ui.heading(format!(
                        "{} ({})",
                        lang.pick("局域网发现设备", "LAN Discovered Hosts"),
                        filtered_lan.len()
                    ));
                    ui.spacer();
                    if ui
                        .button(lang.pick("扫描局域网", "Scan LAN"))
                        .icon(IconName::Wifi)
                        .outline()
                        .small()
                        .clicked()
                    {
                        state.scan_lan();
                    }
                });

                if filtered_lan.is_empty() {
                    ui.text(lang.pick(
                        "暂未发现同局域网内正在监听的 KuKu 被控端。",
                        "No active KuKu hosts detected on the local network yet.",
                    ))
                    .text_sm()
                    .muted();
                } else {
                    for peer in filtered_lan {
                        let t = ui.theme();
                        let icon = os_icon_for_platform(&peer.beacon.platform);
                        ui.row()
                            .w_fill()
                            .px(12)
                            .py(10)
                            .gap(12)
                            .items_center()
                            .bg_muted()
                            .rounded_md()
                            .children(|ui| {
                                ui.row()
                                    .size(34, 34)
                                    .bg_surface()
                                    .bordered()
                                    .rounded_md()
                                    .center()
                                    .children(|ui| {
                                        ui.icon(icon).size(18).text_color(t.success);
                                    });
                                ui.column().w_fill().min_w(0).gap(3).children(|ui| {
                                    ui.row().w_fill().min_w(0).gap(6).items_center().children(
                                        |ui| {
                                            ui.text(&peer.beacon.host_name)
                                                .font_semibold()
                                                .truncate();
                                            ui.badge(&peer.beacon.platform);
                                            ui.badge("LAN").success();
                                        },
                                    );
                                    ui.text(format!(
                                        "{}  ·  ID {}",
                                        peer.addr,
                                        short_id(&peer.beacon.host_id)
                                    ))
                                    .text_sm()
                                    .muted()
                                    .mono()
                                    .truncate();
                                });
                                ui.row().gap(6).items_center().children(|ui| {
                                    if ui
                                        .button(lang.pick("局域网连接", "Connect"))
                                        .icon(IconName::Play)
                                        .primary()
                                        .small()
                                        .loading(connecting)
                                        .clicked()
                                    {
                                        state.connect_direct_addr(peer.addr.clone(), None);
                                    }
                                    if ui
                                        .button(lang.pick("收藏", "Bookmark"))
                                        .icon(IconName::Bookmark)
                                        .icon_only()
                                        .tooltip(lang.pick("收藏到常用主机", "Save bookmark"))
                                        .outline()
                                        .small()
                                        .clicked()
                                        && !state.bookmarks.iter().any(|b| b.addr == peer.addr)
                                    {
                                        let bm = SavedHostBookmark {
                                            host_id: peer.beacon.host_id.clone(),
                                            host_name: peer.beacon.host_name.clone(),
                                            addr: peer.addr.clone(),
                                            security_pin: None,
                                            host_identity_pubkey_hex: None,
                                            peer_code: Some(kuku_proto::derive_peer_code(
                                                &peer.beacon.host_id,
                                            )),
                                            updated_at_ms: kuku_remote::now_epoch_ms(),
                                        };
                                        match ops::upsert_bookmark(bm, &backend) {
                                            Ok(list) => {
                                                state.bookmarks = list;
                                                state.toast(
                                                    lang.pick("已添加至常用书签", "Bookmark saved"),
                                                    false,
                                                );
                                            }
                                            Err(err) => state.toast(err, true),
                                        }
                                    }
                                });
                            });
                    }
                }
            });
        });

        // Card 4: Saved Bookmarks (when present)
        let filtered_bookmarks: Vec<_> = state
            .bookmarks
            .iter()
            .filter(|b| {
                let code = b.peer_code.as_deref().unwrap_or("");
                let fmt_code = if code.is_empty() {
                    String::new()
                } else {
                    kuku_proto::format_peer_code(code)
                };
                matches_query(
                    &query,
                    &[&b.host_name, &b.addr, &b.host_id, code, &fmt_code],
                )
            })
            .cloned()
            .collect();
        if !filtered_bookmarks.is_empty() {
            ui.card().w_fill().children(|ui| {
                ui.column().w_fill().gap(10).children(|ui| {
                    ui.row().w_fill().gap(8).items_center().children(|ui| {
                        ui.icon(IconName::Bookmark)
                            .size(18)
                            .text_color(theme.accent);
                        ui.heading(format!(
                            "{} ({})",
                            lang.pick("常用地址书签", "Saved Bookmarks"),
                            filtered_bookmarks.len()
                        ));
                    });
                    for bm in filtered_bookmarks {
                        let subtitle = match bm
                            .peer_code
                            .as_deref()
                            .map(str::trim)
                            .filter(|c| !c.is_empty())
                        {
                            Some(code) => {
                                format!("{}  ·  ID {}", bm.addr, kuku_proto::format_peer_code(code))
                            }
                            None => bm.addr.clone(),
                        };
                        ui.row()
                            .w_fill()
                            .px(12)
                            .py(10)
                            .gap(12)
                            .items_center()
                            .bg_muted()
                            .rounded_md()
                            .children(|ui| {
                                ui.column().w_fill().min_w(0).gap(3).children(|ui| {
                                    ui.text(&bm.host_name).font_semibold().truncate();
                                    ui.text(&subtitle).text_sm().muted().mono().truncate();
                                });
                                ui.row().gap(6).items_center().children(|ui| {
                                    if ui
                                        .button(lang.pick("连接控制", "Connect"))
                                        .icon(IconName::Play)
                                        .primary()
                                        .small()
                                        .loading(connecting)
                                        .clicked()
                                        && !connecting
                                    {
                                        if is_demo {
                                            state.connect_direct_addr(
                                                bm.addr.clone(),
                                                bm.security_pin.clone(),
                                            );
                                        } else {
                                            let bm_c = bm.clone();
                                            let pref_off = (!state
                                                .preferred_official_relay_id
                                                .trim()
                                                .is_empty())
                                            .then(|| {
                                                state.preferred_official_relay_id.trim().to_owned()
                                            });
                                            let b = Arc::clone(&backend);
                                            let ui_port = Arc::clone(&state.ui_port);
                                            let tx = state.tx.clone();
                                            state.busy_flags.insert("remote_connect", true);
                                            state.spawn_backend(async move {
                                                LiteMsg::RemoteConnected(
                                                    remote_session::connect_bookmark(
                                                        bm_c, pref_off, b, ui_port, tx,
                                                    )
                                                    .await,
                                                )
                                            });
                                        }
                                    }
                                    if ui
                                        .button(lang.pick("删除", "Remove"))
                                        .icon(IconName::Trash)
                                        .icon_only()
                                        .tooltip(lang.pick("删除书签", "Remove bookmark"))
                                        .danger()
                                        .small()
                                        .clicked()
                                    {
                                        match ops::remove_bookmark(&bm.host_id, &backend) {
                                            Ok(list) => state.bookmarks = list,
                                            Err(err) => state.toast(err, true),
                                        }
                                    }
                                });
                            });
                    }
                });
            });
        }
    });
}

struct HudBarActions {
    target_changed: bool,
    codec_or_fps_changed: bool,
    quality_changed: bool,
    disconnect_now: bool,
    toggle_fullscreen: bool,
}

pub(crate) fn hud_hover_hide_y(measured_bottom_px: Option<f32>) -> f32 {
    match measured_bottom_px {
        Some(bottom) if bottom.is_finite() && bottom > 0.0 => bottom + 8.0,
        _ => 88.0,
    }
}

pub(crate) fn should_hide_revealed_hud(
    area_hovered: bool,
    pointer: Option<(f32, f32)>,
    measured_bottom_px: Option<f32>,
) -> bool {
    area_hovered && pointer.is_some_and(|(_, py)| py > hud_hover_hide_y(measured_bottom_px))
}

#[allow(clippy::too_many_arguments)]
fn render_hud_bar(
    state: &mut LiteAppState,
    session: &mut crate::remote_session::ActiveRemoteSession,
    ui: &mut Ui<'_>,
    latest_frame: &Option<crate::video_decoder::SharedVideoFrame>,
    fps_measured: u32,
    rtt: u32,
    out: &mut HudBarActions,
) -> Rect {
    let lang = state.lang;
    let (_, resp) = ui
        .row()
        .w_fill()
        .bg_surface()
        .bordered()
        .rounded_md()
        .px(10)
        .py(6)
        .gap(8)
        .items_center()
        .flex_wrap()
        .children_with_response(|ui| {
            let transport = match session.transport_kind {
                TransportPathKind::DirectP2p => match session.client.direct_network() {
                    Some(DirectNetwork::Lan) => lang.pick("局域网 P2P · 同子网", "LAN P2P · Same subnet"),
                    Some(DirectNetwork::RoutedLan) => lang.pick("局域网 P2P · 跨子网", "LAN P2P · Routed"),
                    Some(DirectNetwork::Wan) => lang.pick("公网 P2P", "WAN P2P"),
                    Some(DirectNetwork::Other) => lang.pick("跨网 P2P", "Off-LAN P2P"),
                    None => lang.pick("P2P · 未确认", "P2P · Unknown"),
                },
                _ => session.transport_label(),
            };
            ui.badge(transport).success();
            match session.client.effective_encryption_mode {
                kuku_proto::DirectCipherMode::Full => {
                    ui.badge(lang.pick("完全加密", "Full E2EE")).primary();
                }
                kuku_proto::DirectCipherMode::Weak => {
                    ui.badge(lang.pick("弱加密", "Light Enc"));
                }
                kuku_proto::DirectCipherMode::None => {
                    ui.badge(lang.pick("不加密", "Unencrypted")).warning();
                }
            }
            ui.text(format!(
                "{} [{}] · {} ms",
                session.host_name, session.host_platform, rtt
            ))
            .font_semibold()
            .truncate();
            if let Some(ref f) = *latest_frame {
                ui.badge(format!(
                    "{}x{} · {}fps · {}",
                    f.width, f.height, fps_measured, f.codec_label
                ))
                .primary();
            } else {
                ui.badge(lang.pick("等待画面...", "Waiting frame..."))
                    .warning();
            }
            ui.spacer();

            if session.targets.len() > 1 {
                let target_opts: Vec<(String, String)> = session
                    .targets
                    .iter()
                    .map(|t| (t.id.clone(), t.name.clone()))
                    .collect();
                if ui.select(&mut session.selected_target_id, &target_opts).changed() {
                    out.target_changed = true;
                }
            }

            let quality_opts = [
                (StreamQualityPreset::Original, lang.pick("原画", "Original")),
                (StreamQualityPreset::Ultra, lang.pick("超清", "Ultra")),
                (StreamQualityPreset::Balanced, lang.pick("均衡", "Balanced")),
                (StreamQualityPreset::Smooth, lang.pick("流畅", "Smooth")),
                (StreamQualityPreset::Auto, lang.pick("自动", "Auto")),
            ];
            if ui.select(&mut session.quality_preset, &quality_opts).changed() {
                out.quality_changed = true;
            }

            let codec_opts = [
                (CodecPref::AutoH264, "H.264 / Auto"),
                (CodecPref::LosslessZlib, "Zlib RGBA"),
            ];
            if ui.select(&mut session.codec_pref, &codec_opts).changed() {
                out.codec_or_fps_changed = true;
            }

            let fps_opts = [(30u32, "30 FPS"), (60u32, "60 FPS")];
            if ui.select(&mut session.max_fps, &fps_opts).changed() {
                out.codec_or_fps_changed = true;
            }

            if ui
                .button(match session.scale_mode {
                    ScaleMode::Fit => lang.pick("适应", "Fit"),
                    ScaleMode::OneToOne => "1:1",
                })
                .outline()
                .small()
                .clicked()
            {
                session.scale_mode = match session.scale_mode {
                    ScaleMode::Fit => ScaleMode::OneToOne,
                    ScaleMode::OneToOne => ScaleMode::Fit,
                };
            }

            if ui
                .button(lang.pick("取剪贴板", "Pull Clip"))
                .icon(IconName::Clipboard)
                .outline()
                .small()
                .clicked()
            {
                let cli = Arc::clone(&session.client);
                let tid = session.selected_target_id.clone();
                state.spawn_backend(async move {
                    LiteMsg::RemoteClipboardPulled(cli.get_clipboard(&tid).await)
                });
            }

            if ui
                .button(lang.pick("推剪贴板", "Push Clip"))
                .icon(IconName::Upload)
                .outline()
                .small()
                .clicked()
                && let Some(clip) = ui.clipboard_text()
            {
                let cli = Arc::clone(&session.client);
                let tid = session.selected_target_id.clone();
                state.rt.spawn(async move {
                    let _ = cli.set_clipboard(&tid, &clip).await;
                });
                state.toast(lang.pick("已推送本机剪贴板", "Clipboard sent"), false);
            }

            if ui.button("Ctrl+Alt+Del").outline().small().clicked() {
                let cli = Arc::clone(&session.client);
                let tid = session.selected_target_id.clone();
                state.rt.spawn(async move {
                    let _ = cli.send_key_combo(&tid, "ctrl+alt+del").await;
                });
            }

            if ui
                .button(lang.pick("返回键", "Back"))
                .outline()
                .small()
                .clicked()
            {
                let _ = session.client.send_nav_action(NavActionCode::Back);
            }

            if state.remote_hud_hidden {
                if ui
                    .button(lang.pick("固定顶栏", "Pin Bar"))
                    .icon(IconName::Pin)
                    .outline()
                    .small()
                    .clicked()
                {
                    state.remote_hud_hidden = false;
                    state.remote_hud_hover_revealed = false;
                    state.remote_hud_bottom_px = None;
                }
            } else if ui
                .button(lang.pick("隐藏顶栏", "Hide Bar"))
                .icon(IconName::EyeOff)
                .outline()
                .small()
                .clicked()
            {
                state.remote_hud_hidden = true;
                state.remote_hud_hover_revealed = false;
                state.remote_hud_bottom_px = None;
                state.toast(
                    lang.pick(
                        "已隐藏顶栏：将鼠标移至屏幕顶部边缘可随时呼出",
                        "Top bar hidden — move mouse to top edge to reveal",
                    ),
                    false,
                );
            }

            if ui
                .button(if state.remote_fullscreen {
                    lang.pick("窗口", "Window")
                } else {
                    lang.pick("全屏", "Full")
                })
                .icon(if state.remote_fullscreen {
                    IconName::Shrink
                } else {
                    IconName::Expand
                })
                .outline()
                .small()
                .clicked()
            {
                out.toggle_fullscreen = true;
            }

            if ui
                .button(lang.pick("断开", "Disconnect"))
                .icon(IconName::Close)
                .danger()
                .small()
                .clicked()
            {
                out.disconnect_now = true;
            }
        });
    resp.rect()
}

fn render_active_viewer(state: &mut LiteAppState, ui: &mut Ui<'_>) {
    let lang = state.lang;
    let Some(mut session) = state.active_remote.take() else {
        return;
    };

    let latest_frame = session.video_buf.latest();
    let video_rev = session.video_buf.revision();
    let fps_measured = session.video_buf.fps();
    let rtt = session.client.live_rtt_ms();
    let decode_err = session.video_buf.last_error();

    let mut hud_out = HudBarActions {
        target_changed: false,
        codec_or_fps_changed: false,
        quality_changed: false,
        disconnect_now: false,
        toggle_fullscreen: false,
    };

    let edge_to_edge = state.remote_fullscreen || state.remote_hud_hidden;
    ui.column()
        .w_fill()
        .h_fill()
        .gap(if edge_to_edge { 0 } else { 6 })
        .children(|ui| {
            if !state.remote_hud_hidden {
                let _ = render_hud_bar(
                    state,
                    &mut session,
                    ui,
                    &latest_frame,
                    fps_measured,
                    rtt,
                    &mut hud_out,
                );
            }

            if let Some(ref reject_note) = session.last_input_reject_note {
                ui.row().w_fill().gap(8).items_center().px(6).children(|ui| {
                    ui.badge(lang.pick("输入未生效", "Input Rejected")).danger();
                    ui.text(reject_note).text_sm();
                });
            }
            if let Some(ref err) = decode_err {
                ui.text(format!("{}: {err}", lang.pick("解码提示", "Decoder note")))
                    .text_sm()
                    .muted();
            }

            // Interactive framebuffer custom area painted directly by App::paint()
            let area = ui
                .custom_area(REMOTE_SCREEN_TAG, Sizing::FILL, Sizing::FILL)
                .revision(video_rev)
                .opaque()
                .focusable()
                .ime()
                .keys(ALL_REMOTE_KEYS)
                .response();
            let viewport = area.rect();
            remote_session::handle_remote_input(
                &mut session,
                &area,
                ui,
                viewport,
                &mut state.prev_mouse_buttons,
                &mut state.prev_mouse_norm,
                &mut state.remote_needs_focus,
            );

            if state.remote_hud_hidden {
                let pointer = ui.input().pointer;
                if !state.remote_hud_hover_revealed
                    && state.prev_mouse_buttons == 0
                    && pointer.is_some_and(|(_, py)| py <= 8.0)
                {
                    state.remote_hud_hover_revealed = true;
                } else if state.remote_hud_hover_revealed
                    && should_hide_revealed_hud(
                        area.hovered(),
                        pointer,
                        state.remote_hud_bottom_px,
                    )
                {
                    state.remote_hud_hover_revealed = false;
                }
                if state.remote_hud_hover_revealed {
                    let bar_rect = ui
                        .overlay(Place::Edge(Side::Top))
                        .w_fill()
                        .p(6)
                        .children(|ui| {
                            render_hud_bar(
                                state,
                                &mut session,
                                ui,
                                &latest_frame,
                                fps_measured,
                                rtt,
                                &mut hud_out,
                            )
                        });
                    if bar_rect.h > 0.0 {
                        state.remote_hud_bottom_px = Some(bar_rect.bottom());
                    }
                }
            }

            // `cpui` suppresses `CursorMoved` redraws while hovered with no button held; keep a 60 Hz
            // repaint cadence over the remote screen so cursor hover moves reach static remote hosts.
            if area.hovered() || state.prev_mouse_buttons != 0 {
                ui.request_repaint_after(std::time::Duration::from_millis(16));
            } else {
                ui.request_repaint_after(std::time::Duration::from_millis(250));
            }
        });

    if hud_out.toggle_fullscreen {
        state.remote_fullscreen = !state.remote_fullscreen;
        ui.set_fullscreen(state.remote_fullscreen);
        if state.remote_fullscreen {
            state.remote_hud_hidden = true;
            state.remote_hud_hover_revealed = false;
            state.remote_hud_bottom_px = None;
            state.toast(
                lang.pick(
                    "已进入全屏并隐藏顶栏：将鼠标移至屏幕顶部边缘可呼出工具栏",
                    "Fullscreen active — move mouse to top edge to reveal toolbar",
                ),
                false,
            );
        } else {
            state.remote_hud_hidden = false;
            state.remote_hud_hover_revealed = false;
            state.remote_hud_bottom_px = None;
        }
    }

    if hud_out.target_changed {
        session
            .client
            .ensure_input_target_bound(Some(&session.selected_target_id));
    }
    if hud_out.target_changed || hud_out.codec_or_fps_changed || hud_out.quality_changed {
        let cli = Arc::clone(&session.client);
        let tid = session.selected_target_id.clone();
        let fps = session.max_fps;
        let codecs = session.codec_pref.codecs();
        let quality = session.quality_preset;
        let resubscribe = hud_out.target_changed || hud_out.codec_or_fps_changed;
        state.rt.spawn(async move {
            if resubscribe {
                let _ = cli.subscribe_stream_with_codecs(&tid, fps, codecs).await;
            }
            let _ = cli
                .set_stream_quality(&tid, quality, Some(fps), None, None)
                .await;
            let _ = cli.request_keyframe();
        });
    }

    if hud_out.disconnect_now {
        session.shutdown();
        if state.remote_fullscreen {
            state.remote_fullscreen = false;
            ui.set_fullscreen(false);
        }
        state.remote_hud_hidden = false;
        state.remote_hud_hover_revealed = false;
        state.remote_hud_bottom_px = None;
        state.prev_mouse_buttons = 0;
        state.prev_mouse_norm = None;
        state.remote_needs_focus = false;
        state.toast(lang.pick("已断开远程控制", "Disconnected"), false);
    } else {
        state.active_remote = Some(session);
    }
}

pub fn sync_clipboard_msg(state: &mut LiteAppState, res: Result<String, String>) -> Option<String> {
    match res {
        Ok(text) => {
            state.toast(
                state
                    .lang
                    .pick("已获取远程剪贴板并准备写入本机", "Pulled remote clipboard"),
                false,
            );
            Some(text)
        }
        Err(err) => {
            state.toast(err, true);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{hud_hover_hide_y, should_hide_revealed_hud};

    #[test]
    fn hud_hover_hide_adapts_to_single_and_wrapped_hud_heights() {
        // Fallback before the first measured overlay frame
        assert_eq!(hud_hover_hide_y(None), 88.0);
        assert_eq!(hud_hover_hide_y(Some(0.0)), 88.0);

        // Single-row HUD (~44px bottom) hides right below 52px
        let one_row_bottom = Some(44.0);
        assert!(!should_hide_revealed_hud(true, Some((500.0, 50.0)), one_row_bottom));
        assert!(should_hide_revealed_hud(true, Some((500.0, 53.0)), one_row_bottom));

        // Wrapped 2-row HUD (~85px bottom) must NOT hide at y=80 (old 76px cutoff bug)
        let two_row_bottom = Some(85.0);
        assert!(!should_hide_revealed_hud(true, Some((500.0, 80.0)), two_row_bottom));
        assert!(!should_hide_revealed_hud(true, Some((500.0, 92.0)), two_row_bottom));
        assert!(should_hide_revealed_hud(true, Some((500.0, 94.0)), two_row_bottom));

        // Never hides while pointer is not hovering the underlying remote area (e.g. open Select menu)
        assert!(!should_hide_revealed_hud(false, Some((500.0, 150.0)), two_row_bottom));
    }
}
