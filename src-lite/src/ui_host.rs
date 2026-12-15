//! Controlled Host (`本机被控`) & Security Management view for `kuku-remote-lite`.

use std::sync::Arc;

use cpui::{IconName, Ui};
use kuku_remote_backend::ops;

use crate::state::{short_id, LiteAppState, LiteMsg};

pub fn render_host_tab(state: &mut LiteAppState, ui: &mut Ui<'_>) {
    let lang = state.lang;
    let st = state.host_status.clone();
    let backend = Arc::clone(&state.backend);
    let theme = ui.theme();
    let allow_host_mode = kuku_remote::portable::portable_allow_host_mode();

    ui.column().w_fill().gap(14).children(|ui| {
        if !allow_host_mode {
            ui.card().w_fill().children(|ui| {
                ui.column().w_fill().gap(6).children(|ui| {
                    ui.row().w_fill().gap(8).items_center().children(|ui| {
                        ui.icon(IconName::ShieldCheck)
                            .size(18)
                            .text_color(theme.accent);
                        ui.heading(lang.pick(
                            "便携模式 · 仅主控端策略（已禁用本机被控）",
                            "Portable Controller-Only Policy (Host Mode Disabled)",
                        ));
                        ui.spacer();
                        ui.badge(lang.pick("仅主控", "Controller Only")).warning();
                    });
                    ui.text(lang.pick(
                        "当前处于绿色便携安全策略（kuku-portable.toml: portable_allow_host_mode = false），本机不会监听入站被控连接或暴露宿主机桌面，仅用于安全主控远程设备。",
                        "Portable security policy (portable_allow_host_mode = false) disables inbound hosting so this USB instance operates strictly as a controller.",
                    ))
                    .text_sm()
                    .muted();
                });
            });
        }
        // OS Permission & Elevation Alert Banner (macOS TCC / Windows UIPI)
        if let Some(ref perm) = state.permissions {
            let needs_screen = !perm.screen_capture_granted;
            let needs_input = !perm.input_control_granted;
            let needs_admin = cfg!(target_os = "windows") && !perm.is_elevated;
            if needs_screen || needs_input || needs_admin {
                ui.card().w_fill().children(|ui| {
                    ui.column().w_fill().gap(8).children(|ui| {
                        ui.row().w_fill().gap(8).items_center().children(|ui| {
                            ui.icon(IconName::Warning).size(18).text_color(theme.warning);
                            ui.heading(lang.pick(
                                "系统权限或提权未就绪（可能无法点击/操作本机）",
                                "OS Permissions or Elevation Required",
                            ));
                        });
                        if needs_screen || needs_input {
                            ui.text(lang.pick(
                                "KuKu Remote Lite (com.kukuvm.remote.lite) 需单独授权系统录屏与辅助功能/输入控制权限，否则远控连接后无法看到画面或无法点击/键盘操作。",
                                "KuKu Remote Lite requires separate Screen Recording and Accessibility/Input Control permissions; otherwise remote clicks and keyboard input will be blocked.",
                            ))
                            .text_sm()
                            .muted();
                        }
                        if needs_admin {
                            ui.text(lang.pick(
                                "当前以普通用户权限运行（asInvoker），受 Windows UIPI 限制将无法点击任务管理器、UAC 弹窗及管理员窗口。",
                                "Running without Administrator privileges (asInvoker); Windows UIPI blocks remote clicks on Task Manager, UAC prompts, and elevated windows.",
                            ))
                            .text_sm()
                            .muted();
                        }
                        ui.row().gap(8).flex_wrap().children(|ui| {
                            if needs_screen
                                && ui
                                    .button(lang.pick("请求录屏权限", "Grant Screen"))
                                    .primary()
                                    .small()
                                    .clicked()
                            {
                                let b = Arc::clone(&backend);
                                state.spawn_backend(async move {
                                    LiteMsg::DesktopPermissions(
                                        ops::request_desktop_permission("screen".to_owned(), &b)
                                            .await,
                                    )
                                });
                            }
                            if needs_input
                                && ui
                                    .button(lang.pick("请求辅助输入权限", "Grant Input"))
                                    .primary()
                                    .small()
                                    .clicked()
                            {
                                let b = Arc::clone(&backend);
                                state.spawn_backend(async move {
                                    LiteMsg::DesktopPermissions(
                                        ops::request_desktop_permission(
                                            "accessibility".to_owned(),
                                            &b,
                                        )
                                        .await,
                                    )
                                });
                            }
                            if needs_admin
                                && ui
                                    .button(lang.pick("以管理员权限重启", "Restart as Admin"))
                                    .primary()
                                    .small()
                                    .clicked()
                            {
                                let b = Arc::clone(&backend);
                                state.spawn_backend(async move {
                                    LiteMsg::DesktopPermissions(
                                        ops::request_desktop_permission("admin".to_owned(), &b)
                                            .await,
                                    )
                                });
                            }
                            if ui
                                .button(lang.pick("刷新权限状态", "Refresh Status"))
                                .outline()
                                .small()
                                .clicked()
                            {
                                state.spawn_backend(async move {
                                    LiteMsg::DesktopPermissions(ops::get_desktop_permissions().await)
                                });
                            }
                        });
                    });
                });
            }
        }

        // Pending manual incoming control approval alert
        if let Some(pending) = st.pending_approval.clone() {
            ui.card().w_fill().children(|ui| {
                ui.column().w_fill().gap(8).children(|ui| {
                    ui.row().w_fill().gap(8).items_center().children(|ui| {
                        ui.badge(lang.pick("等待接收确认", "Incoming Control Request"))
                            .warning();
                        ui.heading(format!(
                            "{} ({})",
                            pending.client_name, pending.client_platform
                        ));
                    });
                    ui.text(format!(
                        "{}: {}",
                        lang.pick("来源地址", "Peer Address"),
                        pending.peer_addr
                    ))
                    .text_sm()
                    .muted();
                    ui.row().gap(8).children(|ui| {
                        if ui
                            .button(lang.pick("允许控制", "Approve"))
                            .icon(IconName::Check)
                            .primary()
                            .clicked()
                        {
                            let req_id = pending.request_id.clone();
                            let b = Arc::clone(&backend);
                            state.spawn_backend(async move {
                                LiteMsg::HostStatus(
                                    ops::resolve_incoming_control_approval(req_id, true, &b).await,
                                )
                            });
                        }
                        if ui
                            .button(lang.pick("拒绝", "Reject"))
                            .icon(IconName::Close)
                            .danger()
                            .clicked()
                        {
                            let req_id = pending.request_id.clone();
                            let b = Arc::clone(&backend);
                            state.spawn_backend(async move {
                                LiteMsg::HostStatus(
                                    ops::resolve_incoming_control_approval(req_id, false, &b).await,
                                )
                            });
                        }
                    });
                });
            });
        }

        // Card 1: Hero Host Credentials (Host ID + 6-Digit Dynamic Code)
        ui.card().w_fill().children(|ui| {
            ui.column().w_fill().gap(12).children(|ui| {
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    ui.icon(IconName::ShieldCheck)
                        .size(18)
                        .text_color(theme.accent);
                    ui.heading(lang.pick("本机被控状态与识别码", "Host Identity & Status"));
                    ui.spacer();
                    if !allow_host_mode {
                        ui.badge(lang.pick("便携策略禁用被控", "Portable: Host Disabled"))
                            .warning();
                    } else if !st.supported {
                        ui.badge(lang.pick("不支持被控", "Unsupported")).warning();
                    } else if st.listening && !st.shield_paused {
                        ui.badge(lang.pick("被控在线 · 就绪", "Hosting Ready")).success();
                    } else {
                        ui.badge(lang.pick("已暂停被控", "Hosting Paused")).warning();
                    }
                });

                // Two-column credential grid
                ui.row().w_fill().gap(12).children(|ui| {
                    // Box 1: Host ID & Endpoints
                    ui.column()
                        .w_fill()
                        .min_w(0)
                        .p(12)
                        .gap(6)
                        .bg_muted()
                        .rounded_md()
                        .children(|ui| {
                            ui.row().w_fill().items_center().children(|ui| {
                                ui.text(lang.pick("本机识别码 (Host ID)", "Host ID"))
                                    .text_sm()
                                    .muted();
                                ui.spacer();
                                if ui
                                    .button(lang.pick("复制", "Copy"))
                                    .icon(IconName::Copy)
                                    .outline()
                                    .small()
                                    .clicked()
                                {
                                    ui.copy_text(&st.host_id);
                                    state.toast(
                                        lang.pick("已复制本机 ID", "Host ID copied"),
                                        false,
                                    );
                                }
                            });
                            ui.text(short_id(&st.host_id))
                                .text_size(18)
                                .mono()
                                .font_bold()
                                .truncate();
                            let lan_str = if st.local_lan_ips.is_empty() {
                                "-".to_owned()
                            } else {
                                st.local_lan_ips.join(", ")
                            };
                            ui.text(format!(
                                "KRP :{}  ·  LAN {lan_str}",
                                st.krp_port
                            ))
                            .text_sm()
                            .muted()
                            .mono()
                            .truncate();
                        });

                    // Box 2: Dynamic 6-digit Security Code
                    ui.column()
                        .w_fill()
                        .min_w(0)
                        .p(12)
                        .gap(6)
                        .bg_muted()
                        .rounded_md()
                        .children(|ui| {
                            ui.row().w_fill().items_center().gap(6).children(|ui| {
                                ui.text(lang.pick("5 分钟动态安全码", "5-Min Dynamic Code"))
                                    .text_sm()
                                    .muted();
                                ui.spacer();
                                if let Some(ref tok) = st.dynamic_token {
                                    if ui
                                        .button(lang.pick("复制", "Copy"))
                                        .icon(IconName::Copy)
                                        .outline()
                                        .small()
                                        .clicked()
                                    {
                                        ui.copy_text(tok);
                                        state.toast(
                                            lang.pick(
                                                "动态验证码已复制",
                                                "Dynamic code copied",
                                            ),
                                            false,
                                        );
                                    }
                                    if ui
                                        .button(lang.pick("换一个", "Rotate"))
                                        .icon(IconName::Refresh)
                                        .outline()
                                        .small()
                                        .clicked()
                                    {
                                        let b = Arc::clone(&backend);
                                        state.spawn_backend(async move {
                                            LiteMsg::HostStatus(
                                                ops::rotate_agent_dynamic_token(&b).await,
                                            )
                                        });
                                    }
                                }
                            });
                            if let Some(ref tok) = st.dynamic_token {
                                ui.text(tok)
                                    .text_size(22)
                                    .mono()
                                    .font_bold()
                                    .text_color(theme.accent);
                            } else {
                                ui.text(lang.pick("已关闭动态安全码", "Dynamic code disabled"))
                                    .text_size(16)
                                    .muted();
                            }
                            ui.text(lang.pick(
                                "将本机识别码或 LAN IP 与安全码提供给主控端即可连接",
                                "Share Host ID or LAN IP together with this code to connect",
                            ))
                            .text_sm()
                            .muted()
                            .truncate();
                        });
                });

                // Editable Host Name & Hosting Actions
                ui.row().w_fill().gap(8).items_center().flex_wrap().children(|ui| {
                    ui.text(lang.pick("设备备注名:", "Device Name:")).text_sm().muted();
                    ui.text_input(&mut state.device_name_input)
                        .placeholder(lang.pick("输入设备名称", "Device alias"))
                        .w(220);
                    if ui
                        .button(lang.pick("保存名称", "Save Name"))
                        .outline()
                        .small()
                        .clicked()
                    {
                        let name = Some(state.device_name_input.clone());
                        let b = Arc::clone(&backend);
                        state.spawn_backend(async move {
                            LiteMsg::HostStatus(ops::set_local_device_name(name, &b).await)
                        });
                    }
                    ui.spacer();
                    if st.listening && !st.shield_paused {
                        if ui
                            .button(lang.pick("暂停全部被控", "Pause Hosting"))
                            .icon(IconName::Pause)
                            .danger()
                            .small()
                            .clicked()
                        {
                            let b = Arc::clone(&backend);
                            state.spawn_backend(async move {
                                LiteMsg::HostStatus(
                                    ops::stop_all_agent_sessions(
                                        Some("lite_user_pause".to_owned()),
                                        &b,
                                    )
                                    .await,
                                )
                            });
                        }
                    } else if ui
                        .button(lang.pick("开启本机被控", "Start Hosting"))
                        .icon(IconName::Play)
                        .primary()
                        .small()
                        .disabled(!allow_host_mode)
                        .clicked()
                    {
                        let b = Arc::clone(&backend);
                        state.spawn_backend(async move {
                            LiteMsg::HostStatus(ops::resume_agent_hosting(&b).await)
                        });
                    }

                    if !st.active_controllers.is_empty()
                        && ui
                            .button(lang.pick("断开全部主控", "Disconnect All"))
                            .outline()
                            .small()
                            .clicked()
                    {
                        let b = Arc::clone(&backend);
                        state.spawn_backend(async move {
                            LiteMsg::HostStatus(
                                ops::disconnect_active_agent_sessions(
                                    Some("lite_user_disconnect".to_owned()),
                                    &b,
                                )
                                .await,
                            )
                        });
                    }
                });
            });
        });

        // Card 2: Security Verification
        ui.card().w_fill().children(|ui| {
            ui.column().w_fill().gap(10).children(|ui| {
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    ui.icon(IconName::Lock).size(18).text_color(theme.accent);
                    ui.heading(lang.pick("安全验证与访问控制", "Security & Access Verification"));
                });

                let mut security_changed = false;
                ui.row().w_fill().gap(16).flex_wrap().children(|ui| {
                    if ui
                        .switch(
                            &mut state.dynamic_token_toggle,
                            lang.pick("启用 6 位动态安全码", "6-digit dynamic code"),
                        )
                        .changed()
                    {
                        security_changed = true;
                    }
                    if ui
                        .switch(
                            &mut state.manual_approval_toggle,
                            lang.pick("连接前弹窗手动确认", "Manual approval prompt"),
                        )
                        .changed()
                    {
                        security_changed = true;
                    }
                    if ui
                        .switch(
                            &mut state.same_account_verify_toggle,
                            lang.pick("同账号免密（关闭=始终校验）", "Verify same-account"),
                        )
                        .changed()
                    {
                        security_changed = true;
                    }
                    if ui
                        .switch(
                            &mut state.lan_only_toggle,
                            lang.pick("仅允许局域网 (LAN Only)", "LAN-only mode"),
                        )
                        .changed()
                    {
                        security_changed = true;
                    }
                    if ui
                        .switch(
                            &mut state.require_piv_hardware_controller_toggle,
                            lang.pick(
                                "要求主控端通过硬件安全密钥 PIV 鉴权",
                                "Require controller hardware PIV auth",
                            ),
                        )
                        .changed()
                    {
                        security_changed = true;
                    }
                    ui.text(lang.pick(
                        "被控直连最低加密门槛（仅对连入本机的局域网/P2P 生效，中继始终完全加密）",
                        "Host Minimum Direct Encryption Floor (Inbound LAN/P2P; Relays always Full E2EE)",
                    ))
                    .text_sm()
                    .muted();
                    let mut next_floor: Option<&'static str> = None;
                    ui.row().gap(6).flex_wrap().children(|ui| {
                        for (code, zh, en) in [
                            ("none", "允许不加密（默认）", "Allow Unencrypted (Default)"),
                            ("weak", "最低弱加密", "Min Light Enc"),
                            ("full", "强制完全加密", "Require Full E2EE"),
                        ] {
                            let active = state.host_min_direct_encryption_mode == code;
                            let btn = if active {
                                ui.button(lang.pick(zh, en)).primary().small()
                            } else {
                                ui.button(lang.pick(zh, en)).outline().small()
                            };
                            if btn.clicked() && !active {
                                next_floor = Some(code);
                            }
                        }
                    });
                    if let Some(chosen) = next_floor {
                        state.host_min_direct_encryption_mode = chosen.to_owned();
                        ops::sync_ui_preferences_patch(
                            kuku_remote_backend::UiPreferencesPatch {
                                host_min_direct_encryption_mode: Some(chosen),
                                ..Default::default()
                            },
                            &backend,
                        );
                        state.toast(
                            lang.pick(
                                "被控直连最低加密门槛已保存",
                                "Host minimum direct encryption saved",
                            ),
                            false,
                        );
                    }
                });

                if security_changed {
                    let dyn_tok = Some(state.dynamic_token_toggle);
                    let man = Some(state.manual_approval_toggle);
                    let same_acc = Some(state.same_account_verify_toggle);
                    let lan = Some(state.lan_only_toggle);
                    let req_piv = Some(state.require_piv_hardware_controller_toggle);
                    let b = Arc::clone(&backend);
                    state.spawn_backend(async move {
                        LiteMsg::HostStatus(
                            ops::set_agent_security_options(
                                dyn_tok,
                                man,
                                same_acc,
                                lan,
                                None,
                                req_piv,
                                &b,
                            )
                            .await,
                        )
                    });
                }

                ui.separator();
                // Permanent security PIN
                ui.row().w_fill().gap(8).items_center().flex_wrap().children(|ui| {
                    ui.text(if st.has_static_pin {
                        lang.pick("固定安全密码 (已设置):", "Permanent PIN (Set):")
                    } else {
                        lang.pick("固定安全密码 (未设置):", "Permanent PIN (Unset):")
                    })
                    .text_sm()
                    .muted();
                    ui.text_input(&mut state.static_pin_input)
                        .placeholder(lang.pick("输入 4~32 位固定密码", "4-32 char PIN"))
                        .password()
                        .revealable()
                        .w(210);
                    if ui
                        .button(lang.pick("设置密码", "Set PIN"))
                        .outline()
                        .small()
                        .clicked()
                    {
                        let pin = state.static_pin_input.trim().to_owned();
                        if !pin.is_empty() {
                            state.static_pin_input.clear();
                            let b = Arc::clone(&backend);
                            state.spawn_backend(async move {
                                LiteMsg::HostStatus(
                                    ops::set_agent_security_pin(Some(pin), &b).await,
                                )
                            });
                        }
                    }
                    if st.has_static_pin
                        && ui
                            .button(lang.pick("清除密码", "Clear PIN"))
                            .danger()
                            .small()
                            .clicked()
                    {
                        let b = Arc::clone(&backend);
                        state.spawn_backend(async move {
                            LiteMsg::HostStatus(ops::set_agent_security_pin(None, &b).await)
                        });
                    }
                });
            });
        });

        // Card 3: Capabilities (Terminal / Power / MCP)
        ui.card().w_fill().children(|ui| {
            ui.column().w_fill().gap(10).children(|ui| {
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    ui.icon(IconName::Terminal)
                        .size(18)
                        .text_color(theme.accent);
                    ui.heading(lang.pick("远程能力授权", "Remote Capabilities & MCP"));
                });
                let mut cap_changed = false;
                ui.row().w_fill().gap(16).flex_wrap().children(|ui| {
                    if ui
                        .switch(
                            &mut state.allow_terminal_toggle,
                            lang.pick("允许远程终端 (PTY)", "Remote Terminal"),
                        )
                        .changed()
                    {
                        cap_changed = true;
                    }
                    if ui
                        .switch(
                            &mut state.allow_power_toggle,
                            lang.pick("允许远程锁屏/关机", "Power Control"),
                        )
                        .changed()
                    {
                        cap_changed = true;
                    }
                    if ui
                        .switch(
                            &mut state.mcp_allowed_toggle,
                            lang.pick("允许远程 MCP 网关", "Remote MCP Gateway"),
                        )
                        .changed()
                    {
                        cap_changed = true;
                    }
                });
                if state.mcp_allowed_toggle {
                    ui.row().w_fill().gap(16).flex_wrap().children(|ui| {
                        if ui
                            .switch(&mut state.mcp_exec_toggle, lang.pick("MCP 命令执行", "MCP Exec"))
                            .changed()
                        {
                            cap_changed = true;
                        }
                        if ui
                            .switch(&mut state.mcp_read_toggle, lang.pick("MCP 文件读取", "MCP Read"))
                            .changed()
                        {
                            cap_changed = true;
                        }
                        if ui
                            .switch(&mut state.mcp_write_toggle, lang.pick("MCP 文件写入", "MCP Write"))
                            .changed()
                        {
                            cap_changed = true;
                        }
                    });
                }
                if cap_changed {
                    let b = Arc::clone(&backend);
                    let rt = Some(state.allow_terminal_toggle);
                    let rp = Some(state.allow_power_toggle);
                    let ma = Some(state.mcp_allowed_toggle);
                    let me = Some(state.mcp_exec_toggle);
                    let mr = Some(state.mcp_read_toggle);
                    let mw = Some(state.mcp_write_toggle);
                    state.spawn_backend(async move {
                        LiteMsg::HostStatus(
                            ops::set_agent_terminal_and_mcp_options(
                                rt, rp, ma, me, mr, mw, None, None, &b,
                            )
                            .await,
                        )
                    });
                }
            });
        });

        // Card 3.5: Controlled-Host Wake-on-LAN (WoL) Configuration & Verification Gate
        ui.card().w_fill().children(|ui| {
            ui.column().w_fill().gap(10).children(|ui| {
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    ui.icon(IconName::Power)
                        .size(18)
                        .text_color(theme.accent);
                    ui.heading(lang.pick(
                        "远程开机 (Wake-on-LAN) 被控端配置",
                        "Controlled-Host Wake-on-LAN (WoL)",
                    ));
                    if st.wol_enabled {
                        ui.badge(lang.pick("已验证并开启", "Verified & Enabled"))
                            .success();
                    } else {
                        ui.badge(lang.pick("未开启 · 按钮隐藏", "Off · Hidden"));
                    }
                    ui.spacer();
                    if ui
                        .button(lang.pick("重新检测", "Re-check"))
                        .icon(IconName::Refresh)
                        .outline()
                        .small()
                        .clicked()
                    {
                        let b = Arc::clone(&backend);
                        let sel = Some(state.wol_selected_macs.clone());
                        state.spawn_backend(async move {
                            LiteMsg::WolReadiness(ops::inspect_local_wol_readiness(sel, &b).await)
                        });
                    }
                });

                ui.text(lang.pick(
                    "默认对所有设备隐藏 WoL 按钮。需在本机完成网卡选择、系统检测、可用性自检与 BIOS/供电确认后才可开启。",
                    "WoL buttons stay hidden by default until this host passes NIC selection, OS checks, availability verification, and BIOS/power confirmation.",
                ))
                .text_sm()
                .muted();

                let readiness_opt = state.wol_readiness.clone();
                if let Some(ref rep) = readiness_opt {
                    if rep.adapters.is_empty() {
                        ui.text(lang.pick(
                            "未检测到可用的物理有线/无线网卡。",
                            "No physical network adapter detected.",
                        ))
                        .text_sm()
                        .text_color(theme.danger);
                    } else {
                        let mut toggled_mac: Option<String> = None;
                        for ad in &rep.adapters {
                            let mut checked = state.wol_selected_macs.contains(&ad.mac);
                            let kind_tag = if ad.is_wireless { "Wi-Fi" } else { "Wired" };
                            let label = format!(
                                "{} [{}] — {} ({})",
                                ad.display_name, kind_tag, ad.mac, ad.os_detail
                            );
                            if ui.switch(&mut checked, label).changed() {
                                toggled_mac = Some(ad.mac.clone());
                            }
                        }
                        if let Some(mac) = toggled_mac {
                            if state.wol_selected_macs.contains(&mac) {
                                state.wol_selected_macs.retain(|m| m != &mac);
                            } else {
                                state.wol_selected_macs.push(mac);
                            }
                            state.wol_verify_result = None;
                            let b = Arc::clone(&backend);
                            let sel = state.wol_selected_macs.clone();
                            let disable_if_on = st.wol_enabled;
                            let bios_ok = state.wol_bios_confirmed;
                            state.spawn_backend(async move {
                                if disable_if_on {
                                    let _ = ops::set_agent_wol_config(
                                        false,
                                        sel.clone(),
                                        Vec::new(),
                                        bios_ok,
                                        &b,
                                    )
                                    .await;
                                }
                                LiteMsg::WolReadiness(
                                    ops::inspect_local_wol_readiness(Some(sel), &b).await,
                                )
                            });
                        }
                    }

                    for chk in &rep.checks {
                        let badge_label = match chk.status.as_str() {
                            "pass" => lang.pick("通过", "Pass"),
                            "warn" => lang.pick("提示", "Warn"),
                            _ => lang.pick("未通过", "Fail"),
                        };
                        ui.row().w_fill().gap(8).items_center().children(|ui| {
                            let bdg = ui.badge(badge_label);
                            match chk.status.as_str() {
                                "pass" => {
                                    bdg.success();
                                }
                                "warn" => {
                                    bdg.warning();
                                }
                                _ => {
                                    bdg.danger();
                                }
                            }
                            ui.column().w_fill().min_w(0).gap(2).children(|ui| {
                                let title_txt = match (chk.key.as_str(), chk.status.as_str()) {
                                    ("platform_support", _) => lang.pick(
                                        "当前系统不支持作为远程开机被控端",
                                        chk.title.as_str(),
                                    ),
                                    ("nic_available", "pass") => {
                                        lang.pick("已选择有效物理网卡", chk.title.as_str())
                                    }
                                    ("nic_available", _) => {
                                        lang.pick("未选择可用的物理网卡", chk.title.as_str())
                                    }
                                    ("nic_link_up", "pass") => {
                                        lang.pick("所选网卡物理链路已连接", chk.title.as_str())
                                    }
                                    ("nic_link_up", "warn") => lang.pick(
                                        "部分所选网卡当前未连接网线或已断开",
                                        chk.title.as_str(),
                                    ),
                                    ("nic_link_up", _) => {
                                        lang.pick("所选网卡当前均未连接网络", chk.title.as_str())
                                    }
                                    ("wired_nic", "pass") => {
                                        lang.pick("已选择有线以太网卡", chk.title.as_str())
                                    }
                                    ("wired_nic", _) => lang.pick(
                                        "当前包含无线网卡（Wi-Fi 唤醒依赖硬件/BIOS 支持）",
                                        chk.title.as_str(),
                                    ),
                                    ("os_wol_setting", "pass") => {
                                        lang.pick("系统与网卡 WoL 唤醒已开启", chk.title.as_str())
                                    }
                                    ("os_wol_setting", "warn") => {
                                        lang.pick("部分系统网卡 WoL 状态待人工确认", chk.title.as_str())
                                    }
                                    ("os_wol_setting", _) => {
                                        lang.pick("系统或网卡 WoL 唤醒未就绪", chk.title.as_str())
                                    }
                                    ("fast_startup", "pass") => lang.pick(
                                        "Windows 快速启动已关闭（兼容冷关机唤醒）",
                                        chk.title.as_str(),
                                    ),
                                    ("fast_startup", "warn") => lang.pick(
                                        "未能读取 Windows 快速启动注册表状态",
                                        chk.title.as_str(),
                                    ),
                                    ("fast_startup", _) => lang.pick(
                                        "Windows 快速启动处于开启状态（可能阻止冷关机唤醒）",
                                        chk.title.as_str(),
                                    ),
                                    _ => chk.title.as_str(),
                                };
                                ui.text(title_txt).text_sm().font_semibold();
                                ui.text(&chk.detail).text_sm().muted();
                                if let Some(ref hint) = chk.fix_hint {
                                    let hint_txt = match chk.key.as_str() {
                                        "nic_available" => lang.pick(
                                            "请先接入物理有线或无线网卡并在上方勾选至少一张网卡。",
                                            hint.as_str(),
                                        ),
                                        "nic_link_up" => lang.pick(
                                            "请插入网线或保持至少一张所选有线网卡处于连接状态。",
                                            hint.as_str(),
                                        ),
                                        "wired_nic" => lang.pick(
                                            "建议优先选择有线 RJ45 以太网卡，稳定支持休眠/关机唤醒。",
                                            hint.as_str(),
                                        ),
                                        "os_wol_setting" => lang.pick(
                                            "可点击“一键配置系统 WoL”或按下方命令在系统/终端中开启 Wake-on-LAN。",
                                            hint.as_str(),
                                        ),
                                        "fast_startup" => lang.pick(
                                            "点击“一键配置系统 WoL”或前往 控制面板 -> 电源选项 关闭“启用快速启动”。",
                                            hint.as_str(),
                                        ),
                                        _ => hint.as_str(),
                                    };
                                    ui.text(hint_txt).text_sm().text_color(theme.warning);
                                }
                            });
                        });
                    }

                    let bcasts_for_sel: Vec<String> = rep
                        .adapters
                        .iter()
                        .filter(|a| state.wol_selected_macs.contains(&a.mac))
                        .filter_map(|a| a.broadcast_addr.clone())
                        .collect();
                    let os_ready = rep.supported && rep.os_ready;
                    let verified_ok = state
                        .wol_verify_result
                        .as_ref()
                        .is_some_and(|v| v.ok && v.verified_macs == state.wol_selected_macs)
                        || (st.wol_verified_at_ms > 0
                            && st.wol_verified_os_ready
                            && !state.wol_selected_macs.is_empty()
                            && st.wol_verified_macs == state.wol_selected_macs);

                    ui.row().w_fill().gap(8).flex_wrap().children(|ui| {
                        if rep.can_auto_configure_os
                            && !os_ready
                            && ui
                                .button(if rep.platform == "macos" {
                                    lang.pick("打开系统电源设置", "Open Energy Settings")
                                } else {
                                    lang.pick("一键配置系统 WoL", "Auto-Configure OS WoL")
                                })
                                .outline()
                                .small()
                                .clicked()
                        {
                            let adapter_ids: Vec<String> = rep
                                .adapters
                                .iter()
                                .filter(|a| state.wol_selected_macs.contains(&a.mac))
                                .map(|a| a.id.clone())
                                .collect();
                            let b = Arc::clone(&backend);
                            let _ = &b;
                            state.spawn_backend(async move {
                                LiteMsg::WolOsSetup(
                                    ops::apply_local_wol_os_setup(adapter_ids, true, &b).await,
                                )
                            });
                        }

                        let verify_btn = ui
                            .button(lang.pick("执行可用性检测", "Run Availability Check"))
                            .icon(IconName::ShieldCheck)
                            .small()
                            .disabled(state.wol_selected_macs.is_empty() || !os_ready);
                        if verify_btn.clicked() {
                            let b = Arc::clone(&backend);
                            let macs = state.wol_selected_macs.clone();
                            let bcasts = bcasts_for_sel.clone();
                            state.spawn_backend(async move {
                                LiteMsg::WolVerify(
                                    ops::verify_local_wol_availability(macs, Some(bcasts), &b)
                                        .await,
                                )
                            });
                        }
                    });

                    if let Some(ref setup) = state.wol_setup_result
                        && !setup.applied
                        && !setup.manual_commands.is_empty()
                    {
                        ui.text(format!(
                            "{}: {}",
                            lang.pick("管理员命令", "Admin command"),
                            setup.manual_commands.join(" ; ")
                        ))
                        .text_sm()
                        .mono();
                    }

                    if ui
                        .switch(
                            &mut state.wol_bios_confirmed,
                            lang.pick(
                                "已确认主板 BIOS/UEFI 开启 WoL 且主机接通交流电源",
                                "Confirmed BIOS/UEFI WoL & AC power readiness",
                            ),
                        )
                        .changed()
                        && !state.wol_bios_confirmed
                        && st.wol_enabled
                    {
                        let b = Arc::clone(&backend);
                        let macs = state.wol_selected_macs.clone();
                        let bcasts = bcasts_for_sel.clone();
                        state.spawn_backend(async move {
                            LiteMsg::HostStatus(
                                ops::set_agent_wol_config(false, macs, bcasts, false, &b).await,
                            )
                        });
                    }

                    let can_enable =
                        !state.wol_selected_macs.is_empty()
                            && os_ready
                            && verified_ok
                            && state.wol_bios_confirmed;
                    let mut toggle_val = st.wol_enabled;
                    if ui
                        .switch(
                            &mut toggle_val,
                            lang.pick(
                                "启用本机远程开机 (WoL)",
                                "Enable Wake-on-LAN for This Host",
                            ),
                        )
                        .changed()
                    {
                        if toggle_val && !can_enable {
                            state.toast(
                                lang.pick(
                                    "请先完成网卡选择、系统检测、可用性自检与 BIOS/供电确认后再开启",
                                    "Complete NIC selection, OS checks, availability check, and BIOS confirmation first",
                                ),
                                true,
                            );
                        } else {
                            let b = Arc::clone(&backend);
                            let macs = state.wol_selected_macs.clone();
                            let bcasts = bcasts_for_sel;
                            let bios_ok = state.wol_bios_confirmed;
                            state.spawn_backend(async move {
                                LiteMsg::HostStatus(
                                    ops::set_agent_wol_config(
                                        toggle_val,
                                        macs,
                                        bcasts,
                                        bios_ok,
                                        &b,
                                    )
                                    .await,
                                )
                            });
                        }
                    }
                }
            });
        });

        // Card 4: Active Remote Sessions & Trusted Controllers
        ui.card().w_fill().children(|ui| {
            ui.column().w_fill().gap(10).children(|ui| {
                ui.heading(format!(
                    "{} ({})",
                    lang.pick("当前连接主控端", "Active Controllers"),
                    st.active_controllers.len()
                ));
                if st.active_controllers.is_empty() {
                    ui.text(lang.pick("暂无正在控制本机的主控端。", "No active remote controllers."))
                        .text_sm()
                        .muted();
                } else {
                    for sess in &st.active_controllers {
                        ui.row()
                            .w_fill()
                            .px(10)
                            .py(8)
                            .gap(8)
                            .items_center()
                            .bg_muted()
                            .rounded_md()
                            .children(|ui| {
                                ui.badge(if sess.is_lan {
                                    "LAN"
                                } else if sess.is_relay {
                                    "Relay"
                                } else {
                                    "P2P"
                                })
                                .success();
                                ui.text(format!(
                                    "{} ({}) — {}",
                                    sess.client_name, sess.client_platform, sess.peer_addr
                                ))
                                .truncate();
                            });
                    }
                }

                ui.separator();
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    ui.heading(format!(
                        "{} ({})",
                        lang.pick("已信任设备免验证列表", "Trusted Controllers"),
                        state.trusted_controllers.len()
                    ));
                    ui.spacer();
                    if !state.trusted_controllers.is_empty()
                        && ui
                            .button(lang.pick("全部撤销", "Revoke All"))
                            .danger()
                            .small()
                            .clicked()
                    {
                        let _ = ops::clear_trusted_controllers(&backend);
                        state.trusted_controllers = ops::list_trusted_controllers(&backend);
                        state.toast(
                            lang.pick("已清空信任列表", "Cleared trusted controllers"),
                            false,
                        );
                    }
                });
                if state.trusted_controllers.is_empty() {
                    ui.text(lang.pick("暂无免密信任记录。", "No trusted controllers recorded."))
                        .text_sm()
                        .muted();
                } else {
                    let items = state.trusted_controllers.clone();
                    for entry in items {
                        ui.row()
                            .w_fill()
                            .px(10)
                            .py(8)
                            .gap(8)
                            .items_center()
                            .bg_muted()
                            .rounded_md()
                            .children(|ui| {
                                ui.column().w_fill().min_w(0).gap(2).children(|ui| {
                                    ui.text(format!(
                                        "{} ({})",
                                        entry.display_name, entry.platform
                                    ))
                                    .font_semibold()
                                    .truncate();
                                    ui.text(&entry.pubkey_fingerprint)
                                        .text_sm()
                                        .muted()
                                        .mono()
                                        .truncate();
                                });
                                if ui
                                    .button(lang.pick("撤销", "Revoke"))
                                    .outline()
                                    .small()
                                    .clicked()
                                    && let Ok(updated) = ops::revoke_trusted_controller(
                                        entry.pubkey_hex.clone(),
                                        &backend,
                                    )
                                {
                                    state.trusted_controllers = updated;
                                }
                            });
                    }
                }
            });
        });
    });
}
