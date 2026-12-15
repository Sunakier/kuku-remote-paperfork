//! Controlled-host Wake-on-LAN (WoL) inspection, OS configuration, and availability self-test.
//!
//! By design, KuKu Remote never advertises WoL capability or renders wake buttons for a device
//! until the controlled host has:
//! 1. Explicitly selected one or more physical NICs,
//! 2. Passed OS/NIC WoL readiness checks (NIC Wake-on-Magic-Packet enabled, Windows Fast Startup
//!    disabled, macOS `pmset womp=1`, Linux `ethtool wol g`),
//! 3. Passed a live Magic Packet send availability verification test, and
//! 4. Confirmed BIOS/UEFI + AC power readiness.

use serde::{Deserialize, Serialize};

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
use crate::discovery::{PhysicalNicWolCandidate, collect_physical_nic_wol_candidates};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalWolAdapterInfo {
    pub id: String,
    pub display_name: String,
    pub mac: String,
    pub ipv4: Option<String>,
    pub broadcast_addr: Option<String>,
    pub is_wireless: bool,
    pub is_up: bool,
    pub os_wol_supported: Option<bool>,
    pub os_wol_enabled: Option<bool>,
    pub os_detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalWolCheckItem {
    pub key: String,
    /// One of `"pass"`, `"warn"`, `"fail"`, `"pending"`.
    pub status: String,
    pub blocking: bool,
    pub title: String,
    pub detail: String,
    pub fix_hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalWolReadinessReport {
    pub platform: String,
    pub supported: bool,
    pub can_auto_configure_os: bool,
    pub fast_startup_enabled: Option<bool>,
    pub macos_womp_enabled: Option<bool>,
    pub adapters: Vec<LocalWolAdapterInfo>,
    pub checks: Vec<LocalWolCheckItem>,
    pub os_ready: bool,
    pub recommended_macs: Vec<String>,
    pub recommended_broadcast_addrs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalWolVerifyResult {
    pub ok: bool,
    pub verified_at_ms: u64,
    pub verified_macs: Vec<String>,
    pub broadcast_addrs: Vec<String>,
    pub packets_sent: usize,
    pub destinations_tried: usize,
    pub online_lan_peer_count: usize,
    pub readiness: LocalWolReadinessReport,
    pub failure_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalWolOsSetupResult {
    pub applied: bool,
    pub requires_elevation: bool,
    pub message: String,
    pub manual_commands: Vec<String>,
    pub readiness: LocalWolReadinessReport,
}

fn current_epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(any(target_os = "macos", test))]
pub(crate) fn parse_macos_pmset_womp(stdout: &str) -> Option<bool> {
    for line in stdout.lines() {
        let mut parts = line.split_whitespace();
        if let (Some(k), Some(v)) = (parts.next(), parts.next())
            && k.eq_ignore_ascii_case("womp")
        {
            match v.trim() {
                "1" => return Some(true),
                "0" => return Some(false),
                _ => {}
            }
        }
    }
    None
}

#[cfg(any(target_os = "linux", test))]
pub(crate) fn parse_linux_ethtool_wol(stdout: &str) -> (Option<bool>, Option<bool>) {
    let mut supports_magic: Option<bool> = None;
    let mut enabled_magic: Option<bool> = None;
    for line in stdout.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Supports Wake-on:") {
            let flags = rest.trim().to_ascii_lowercase();
            if !flags.is_empty() {
                supports_magic = Some(flags.contains('g'));
            }
        } else if let Some(rest) = trimmed.strip_prefix("Wake-on:") {
            let flags = rest.trim().to_ascii_lowercase();
            if !flags.is_empty() {
                enabled_magic = Some(flags.contains('g'));
            }
        }
    }
    (supports_magic, enabled_magic)
}

#[cfg(any(target_os = "windows", test))]
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WinNetAdapterPowerMgmtRow {
    name: Option<String>,
    mac_address: Option<String>,
    wake_on_magic_packet: Option<serde_json::Value>,
}

#[cfg(any(target_os = "windows", test))]
type WinWolProbeMap = std::collections::HashMap<String, (Option<bool>, Option<bool>, String)>;

#[cfg(any(target_os = "windows", test))]
fn parse_windows_wol_probe_json(raw: &str) -> (WinWolProbeMap, Option<bool>) {
    let mut adapter_map = WinWolProbeMap::new();
    let mut fast_startup: Option<bool> = None;
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw.trim()) else {
        return (adapter_map, fast_startup);
    };
    if let Some(hb) = val.get("hiberboot").and_then(|v| v.as_i64()) {
        fast_startup = Some(hb != 0);
    }
    if let Some(arr) = val.get("adapters").and_then(|v| v.as_array()) {
        for item in arr {
            if let Ok(row) = serde_json::from_value::<WinNetAdapterPowerMgmtRow>(item.clone()) {
                let raw_state = row
                    .wake_on_magic_packet
                    .as_ref()
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                let state = if raw_state == "enabled" {
                    (Some(true), Some(true), "WakeOnMagicPacket = Enabled".to_owned())
                } else if raw_state == "disabled" {
                    (Some(true), Some(false), "WakeOnMagicPacket = Disabled".to_owned())
                } else if raw_state.contains("unsupported") {
                    (Some(false), Some(false), "WakeOnMagicPacket = Unsupported".to_owned())
                } else {
                    (
                        None,
                        None,
                        if raw_state.is_empty() {
                            "Unknown".to_owned()
                        } else {
                            raw_state
                        },
                    )
                };
                if let Some(mac) = row
                    .mac_address
                    .as_deref()
                    .and_then(kuku_proto::cloud::parse_unicast_wol_mac)
                    .map(kuku_proto::cloud::format_wol_mac)
                {
                    adapter_map.insert(format!("mac:{mac}"), state.clone());
                }
                if let Some(name) = row.name {
                    adapter_map.insert(format!("name:{}", name.to_ascii_lowercase()), state);
                }
            }
        }
    }
    (adapter_map, fast_startup)
}

#[cfg(target_os = "windows")]
fn run_powershell_hidden(script: &str) -> Result<(bool, String, String), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let utf8_script = format!(
        "[Console]::InputEncoding = [System.Text.Encoding]::UTF8; [Console]::OutputEncoding = [System.Text.Encoding]::UTF8; {script}"
    );
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &utf8_script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("failed to launch powershell.exe: {e}"))?;
    Ok((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    ))
}

#[cfg(target_os = "windows")]
fn probe_windows_wol_state() -> (WinWolProbeMap, Option<bool>) {
    let script = concat!(
        "$macs = @{}; ",
        "Get-NetAdapter -ErrorAction SilentlyContinue | ForEach-Object { $macs[$_.Name] = \"$($_.MacAddress)\" }; ",
        "$pm = @(Get-NetAdapterPowerManagement -ErrorAction SilentlyContinue | Select-Object Name, @{Name='MacAddress';Expression={$macs[$_.Name]}}, @{Name='WakeOnMagicPacket';Expression={\"$($_.WakeOnMagicPacket)\"}}); ",
        "$hb = $null; ",
        "try { $hb = (Get-ItemProperty -Path 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Power' -Name HiberbootEnabled -ErrorAction SilentlyContinue).HiberbootEnabled } catch {}; ",
        "@{ adapters = $pm; hiberboot = $hb } | ConvertTo-Json -Depth 4 -Compress"
    );
    if let Ok((true, stdout, _)) = run_powershell_hidden(script) {
        return parse_windows_wol_probe_json(&stdout);
    }
    (WinWolProbeMap::new(), None)
}

#[cfg(target_os = "windows")]
fn ps_single_quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
fn candidate_to_adapter_info(
    c: PhysicalNicWolCandidate,
    os_wol_supported: Option<bool>,
    os_wol_enabled: Option<bool>,
    os_detail: String,
) -> LocalWolAdapterInfo {
    LocalWolAdapterInfo {
        id: c.id,
        display_name: c.display_name,
        mac: c.mac,
        ipv4: c.ipv4,
        broadcast_addr: c.broadcast_addr,
        is_wireless: c.is_wireless,
        is_up: c.is_up,
        os_wol_supported,
        os_wol_enabled,
        os_detail,
    }
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux", test))]
fn evaluate_checks(
    platform: &str,
    supported: bool,
    adapters: &[LocalWolAdapterInfo],
    selected_macs: &[String],
    fast_startup_enabled: Option<bool>,
    macos_womp_enabled: Option<bool>,
) -> (Vec<LocalWolCheckItem>, bool, Vec<String>, Vec<String>) {
    let mut checks = Vec::new();
    let normalized_selected = kuku_proto::cloud::normalize_wol_mac_list(selected_macs);

    let recommended_macs: Vec<String> = adapters
        .iter()
        .filter(|a| a.is_up && !a.is_wireless)
        .map(|a| a.mac.clone())
        .chain(
            adapters
                .iter()
                .filter(|a| a.is_up && a.is_wireless)
                .map(|a| a.mac.clone()),
        )
        .chain(adapters.iter().filter(|a| !a.is_up).map(|a| a.mac.clone()))
        .fold(Vec::new(), |mut acc, mac| {
            if !acc.contains(&mac) {
                acc.push(mac);
            }
            acc
        });

    let effective_macs: Vec<String> = if normalized_selected.is_empty() {
        recommended_macs.iter().take(1).cloned().collect()
    } else {
        normalized_selected.clone()
    };

    let selected_adapters: Vec<&LocalWolAdapterInfo> = adapters
        .iter()
        .filter(|a| effective_macs.contains(&a.mac))
        .collect();

    let recommended_broadcast_addrs: Vec<String> = selected_adapters
        .iter()
        .filter_map(|a| a.broadcast_addr.clone())
        .collect();

    if !supported {
        checks.push(LocalWolCheckItem {
            key: "platform_support".into(),
            status: "fail".into(),
            blocking: true,
            title: "Host OS does not support Wake-on-LAN target mode".into(),
            detail: format!("Platform '{platform}' cannot be woken via IEEE 802.3 Magic Packet."),
            fix_hint: None,
        });
        return (checks, false, recommended_macs, recommended_broadcast_addrs);
    }

    // 1. Physical NIC selection check
    if adapters.is_empty() || selected_adapters.is_empty() {
        checks.push(LocalWolCheckItem {
            key: "nic_available".into(),
            status: "fail".into(),
            blocking: true,
            title: "No valid physical network adapter selected".into(),
            detail: if adapters.is_empty() {
                "No physical Ethernet/Wi-Fi adapter with a valid unicast MAC address was detected."
                    .into()
            } else {
                "The selected MAC address does not match any active physical adapter on this host."
                    .into()
            },
            fix_hint: Some("Connect a physical Ethernet/Wi-Fi NIC and select it above.".into()),
        });
    } else {
        let names = selected_adapters
            .iter()
            .map(|a| format!("{} ({})", a.display_name, a.mac))
            .collect::<Vec<_>>()
            .join(", ");
        checks.push(LocalWolCheckItem {
            key: "nic_available".into(),
            status: "pass".into(),
            blocking: true,
            title: "Physical network adapter selected".into(),
            detail: names,
            fix_hint: None,
        });
    }

    // 2. Physical link status check (blocking if all selected NICs are currently down)
    if !selected_adapters.is_empty() {
        let up_count = selected_adapters.iter().filter(|a| a.is_up).count();
        if up_count == 0 {
            checks.push(LocalWolCheckItem {
                key: "nic_link_up".into(),
                status: "fail".into(),
                blocking: true,
                title: "Selected network adapter link is currently down".into(),
                detail: selected_adapters
                    .iter()
                    .map(|a| format!("{} ({})", a.display_name, a.mac))
                    .collect::<Vec<_>>()
                    .join(", "),
                fix_hint: Some("Connect the network cable / bring the selected NIC up, or select an online adapter.".into()),
            });
        } else if up_count < selected_adapters.len() {
            checks.push(LocalWolCheckItem {
                key: "nic_link_up".into(),
                status: "warn".into(),
                blocking: false,
                title: "Some selected network adapters have no active link".into(),
                detail: selected_adapters
                    .iter()
                    .filter(|a| !a.is_up)
                    .map(|a| format!("{} ({})", a.display_name, a.mac))
                    .collect::<Vec<_>>()
                    .join(", "),
                fix_hint: Some("Keep at least one selected wired adapter connected for Magic Packet wake.".into()),
            });
        } else {
            checks.push(LocalWolCheckItem {
                key: "nic_link_up".into(),
                status: "pass".into(),
                blocking: true,
                title: "Selected network adapter link is active".into(),
                detail: selected_adapters
                    .iter()
                    .map(|a| a.ipv4.as_deref().unwrap_or(&a.id).to_owned())
                    .collect::<Vec<_>>()
                    .join(", "),
                fix_hint: None,
            });
        }
    }

    // 3. Wired vs Wi-Fi advisory (non-blocking warning on Wi-Fi)
    if !selected_adapters.is_empty() {
        let any_wireless = selected_adapters.iter().any(|a| a.is_wireless);
        checks.push(LocalWolCheckItem {
            key: "wired_nic".into(),
            status: if any_wireless { "warn" } else { "pass" }.into(),
            blocking: false,
            title: if any_wireless {
                "Wireless adapter selected (WoWLAN depends on NIC/BIOS support)".into()
            } else {
                "Wired Ethernet adapter selected".into()
            },
            detail: if any_wireless {
                "Most desktop/laptop Wi-Fi cards do not support cold-boot Wake-on-LAN; wired Ethernet is strongly recommended.".into()
            } else {
                "Wired Ethernet offers reliable Magic Packet wake from sleep/shutdown.".into()
            },
            fix_hint: if any_wireless {
                Some("Prefer a wired RJ45 Ethernet interface if available.".into())
            } else {
                None
            },
        });
    }

    // 3. OS/NIC WoL setting check
    if !selected_adapters.is_empty() {
        match platform {
            "windows" => {
                let unsupported = selected_adapters
                    .iter()
                    .filter(|a| a.os_wol_supported == Some(false))
                    .map(|a| a.display_name.as_str())
                    .collect::<Vec<_>>();
                let disabled = selected_adapters
                    .iter()
                    .filter(|a| a.os_wol_supported != Some(false) && a.os_wol_enabled == Some(false))
                    .map(|a| a.display_name.as_str())
                    .collect::<Vec<_>>();
                let unknown = selected_adapters
                    .iter()
                    .filter(|a| a.os_wol_enabled.is_none())
                    .map(|a| a.display_name.as_str())
                    .collect::<Vec<_>>();
                if !unsupported.is_empty() {
                    checks.push(LocalWolCheckItem {
                        key: "os_wol_setting".into(),
                        status: "fail".into(),
                        blocking: true,
                        title: "Adapter driver reports Wake-on-Magic-Packet unsupported".into(),
                        detail: unsupported.join(", "),
                        fix_hint: Some("Check Device Manager NIC Advanced/Power Management properties or select another wired NIC.".into()),
                    });
                } else if !disabled.is_empty() {
                    checks.push(LocalWolCheckItem {
                        key: "os_wol_setting".into(),
                        status: "fail".into(),
                        blocking: true,
                        title: "Windows NIC Wake-on-Magic-Packet is disabled".into(),
                        detail: format!("Disabled on: {}", disabled.join(", ")),
                        fix_hint: Some("Click 'Auto-Configure OS WoL' or enable 'Wake on Magic Packet' in Device Manager.".into()),
                    });
                } else if !unknown.is_empty() {
                    checks.push(LocalWolCheckItem {
                        key: "os_wol_setting".into(),
                        status: "fail".into(),
                        blocking: true,
                        title: "Unable to verify Windows NIC Wake-on-Magic-Packet status".into(),
                        detail: format!("Unknown status on: {}", unknown.join(", ")),
                        fix_hint: Some("Run 'Auto-Configure OS WoL' as Administrator to verify and enable NIC power management.".into()),
                    });
                } else {
                    checks.push(LocalWolCheckItem {
                        key: "os_wol_setting".into(),
                        status: "pass".into(),
                        blocking: true,
                        title: "Windows NIC Wake-on-Magic-Packet enabled".into(),
                        detail: selected_adapters
                            .iter()
                            .map(|a| format!("{}: {}", a.id, a.os_detail))
                            .collect::<Vec<_>>()
                            .join("; "),
                        fix_hint: None,
                    });
                }

                match fast_startup_enabled {
                    Some(true) => {
                        checks.push(LocalWolCheckItem {
                            key: "fast_startup".into(),
                            status: "fail".into(),
                            blocking: true,
                            title: "Windows Fast Startup (Hiberboot) is enabled".into(),
                            detail: "Fast Startup puts the PC into hybrid hibernation (S4) where many NICs ignore WoL Magic Packets.".into(),
                            fix_hint: Some("Click 'Auto-Configure OS WoL' or disable 'Turn on fast startup' in Control Panel -> Power Options.".into()),
                        });
                    }
                    Some(false) => {
                        checks.push(LocalWolCheckItem {
                            key: "fast_startup".into(),
                            status: "pass".into(),
                            blocking: true,
                            title: "Windows Fast Startup is disabled".into(),
                            detail: "HiberbootEnabled = 0 (clean shutdown / sleep WoL compatible).".into(),
                            fix_hint: None,
                        });
                    }
                    None => {
                        checks.push(LocalWolCheckItem {
                            key: "fast_startup".into(),
                            status: "warn".into(),
                            blocking: false,
                            title: "Windows Fast Startup state could not be read".into(),
                            detail: "Ensure 'Turn on fast startup' is unchecked in Windows Power Options if cold-boot WoL fails.".into(),
                            fix_hint: None,
                        });
                    }
                }
            }
            "macos" => match macos_womp_enabled {
                Some(true) => {
                    checks.push(LocalWolCheckItem {
                        key: "os_wol_setting".into(),
                        status: "pass".into(),
                        blocking: true,
                        title: "macOS 'Wake for network access' (womp = 1) is enabled".into(),
                        detail: "Note: macOS supports Wake-from-Sleep only (not wake from full Shut Down).".into(),
                        fix_hint: None,
                    });
                }
                Some(false) => {
                    checks.push(LocalWolCheckItem {
                        key: "os_wol_setting".into(),
                        status: "fail".into(),
                        blocking: true,
                        title: "macOS 'Wake for network access' (womp) is disabled".into(),
                        detail: "pmset reports womp = 0; Magic Packets will not wake this Mac from sleep.".into(),
                        fix_hint: Some("Enable 'Wake for network access' in System Settings -> Energy/Battery, or run: sudo pmset -a womp 1".into()),
                    });
                }
                None => {
                    checks.push(LocalWolCheckItem {
                        key: "os_wol_setting".into(),
                        status: "fail".into(),
                        blocking: true,
                        title: "Failed to read macOS pmset womp state".into(),
                        detail: "Could not inspect `pmset -g` output.".into(),
                        fix_hint: Some("Run `sudo pmset -a womp 1` and re-check.".into()),
                    });
                }
            },
            "linux" => {
                let unsupported = selected_adapters
                    .iter()
                    .filter(|a| a.os_wol_supported == Some(false))
                    .map(|a| a.id.as_str())
                    .collect::<Vec<_>>();
                let disabled = selected_adapters
                    .iter()
                    .filter(|a| a.os_wol_supported != Some(false) && a.os_wol_enabled == Some(false))
                    .map(|a| a.id.as_str())
                    .collect::<Vec<_>>();
                let unknown = selected_adapters
                    .iter()
                    .filter(|a| a.os_wol_enabled.is_none())
                    .map(|a| a.id.as_str())
                    .collect::<Vec<_>>();
                if !unsupported.is_empty() {
                    checks.push(LocalWolCheckItem {
                        key: "os_wol_setting".into(),
                        status: "fail".into(),
                        blocking: true,
                        title: "NIC reports Wake-on-LAN unsupported (missing 'g' flag)".into(),
                        detail: unsupported.join(", "),
                        fix_hint: Some("Check ethtool / driver / BIOS settings or choose another Ethernet NIC.".into()),
                    });
                } else if !disabled.is_empty() {
                    let cmds = disabled
                        .iter()
                        .map(|id| format!("sudo ethtool -s {id} wol g"))
                        .collect::<Vec<_>>()
                        .join(" && ");
                    checks.push(LocalWolCheckItem {
                        key: "os_wol_setting".into(),
                        status: "fail".into(),
                        blocking: true,
                        title: "Linux NIC Wake-on-LAN ('wol g') is disabled".into(),
                        detail: format!("Disabled on: {}", disabled.join(", ")),
                        fix_hint: Some(format!("Run `{cmds}` (and persist via NetworkManager / systemd-networkd).")),
                    });
                } else if !unknown.is_empty() {
                    checks.push(LocalWolCheckItem {
                        key: "os_wol_setting".into(),
                        status: "warn".into(),
                        blocking: false,
                        title: "Linux NIC WoL status requires ethtool/root to inspect".into(),
                        detail: format!("Could not read ethtool Wake-on flag for: {}", unknown.join(", ")),
                        fix_hint: Some("Verify `sudo ethtool <iface>` shows `Wake-on: g`.".into()),
                    });
                } else {
                    checks.push(LocalWolCheckItem {
                        key: "os_wol_setting".into(),
                        status: "pass".into(),
                        blocking: true,
                        title: "Linux NIC Wake-on-LAN ('wol g') enabled".into(),
                        detail: selected_adapters
                            .iter()
                            .map(|a| format!("{}: {}", a.id, a.os_detail))
                            .collect::<Vec<_>>()
                            .join("; "),
                        fix_hint: None,
                    });
                }
            }
            _ => {}
        }
    }

    let os_ready = supported
        && !selected_adapters.is_empty()
        && checks
            .iter()
            .all(|c| !c.blocking || c.status == "pass");
    (checks, os_ready, recommended_macs, recommended_broadcast_addrs)
}

/// Inspects this controlled host's physical NICs and OS-level Wake-on-LAN readiness.
pub fn inspect_local_wol_readiness(selected_macs: &[String]) -> LocalWolReadinessReport {
    #[cfg(target_os = "windows")]
    let platform = "windows";
    #[cfg(target_os = "macos")]
    let platform = "macos";
    #[cfg(target_os = "linux")]
    let platform = "linux";
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    let platform = std::env::consts::OS;

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = selected_macs;
        LocalWolReadinessReport {
            platform: platform.to_owned(),
            supported: false,
            can_auto_configure_os: false,
            fast_startup_enabled: None,
            macos_womp_enabled: None,
            adapters: Vec::new(),
            checks: vec![LocalWolCheckItem {
                key: "platform_support".into(),
                status: "fail".into(),
                blocking: true,
                title: "Wake-on-LAN host mode is only supported on Windows, macOS, and Linux".into(),
                detail: format!("Current OS '{platform}' cannot act as a Wake-on-LAN target."),
                fix_hint: None,
            }],
            os_ready: false,
            recommended_macs: Vec::new(),
            recommended_broadcast_addrs: Vec::new(),
        }
    }

    #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
    {
        let candidates = collect_physical_nic_wol_candidates();

        #[cfg(target_os = "windows")]
        let (adapters, fast_startup_enabled, macos_womp_enabled): (
            Vec<LocalWolAdapterInfo>,
            Option<bool>,
            Option<bool>,
        ) = {
            let (win_pm, hb) = probe_windows_wol_state();
            let list = candidates
                .into_iter()
                .map(|c| {
                    let (sup, en, detail) = win_pm
                        .get(&format!("mac:{}", c.mac))
                        .or_else(|| win_pm.get(&format!("name:{}", c.id.to_ascii_lowercase())))
                        .cloned()
                        .unwrap_or((None, None, "Power management state unavailable".into()));
                    candidate_to_adapter_info(c, sup, en, detail)
                })
                .collect();
            (list, hb, None)
        };

        #[cfg(target_os = "macos")]
        let (adapters, fast_startup_enabled, macos_womp_enabled): (
            Vec<LocalWolAdapterInfo>,
            Option<bool>,
            Option<bool>,
        ) = {
            let womp = std::process::Command::new("pmset")
                .arg("-g")
                .output()
                .ok()
                .filter(|o| o.status.success())
                .and_then(|o| parse_macos_pmset_womp(&String::from_utf8_lossy(&o.stdout)));
            let detail = match womp {
                Some(true) => "pmset womp = 1".to_owned(),
                Some(false) => "pmset womp = 0".to_owned(),
                None => "pmset womp unknown".to_owned(),
            };
            let list = candidates
                .into_iter()
                .map(|c| candidate_to_adapter_info(c, Some(true), womp, detail.clone()))
                .collect();
            (list, None, womp)
        };

        #[cfg(target_os = "linux")]
        let (adapters, fast_startup_enabled, macos_womp_enabled): (
            Vec<LocalWolAdapterInfo>,
            Option<bool>,
            Option<bool>,
        ) = {
            let list = candidates
                .into_iter()
                .map(|c| {
                    let ethtool_res = std::process::Command::new("ethtool")
                        .arg(&c.id)
                        .output()
                        .ok()
                        .filter(|o| o.status.success())
                        .map(|o| parse_linux_ethtool_wol(&String::from_utf8_lossy(&o.stdout)));
                    let (sup, en, detail) = if let Some((sup, en)) = ethtool_res {
                        let d = match (sup, en) {
                            (Some(false), _) => "ethtool: Wake-on MagicPacket unsupported".into(),
                            (_, Some(true)) => "ethtool: Wake-on g".into(),
                            (_, Some(false)) => "ethtool: Wake-on disabled".into(),
                            _ => "ethtool: state unknown".into(),
                        };
                        (sup, en, d)
                    } else {
                        let sys_wakeup = std::fs::read_to_string(format!(
                            "/sys/class/net/{}/device/power/wakeup",
                            c.id
                        ))
                        .ok()
                        .map(|s| s.trim().to_ascii_lowercase());
                        match sys_wakeup.as_deref() {
                            Some("enabled") => {
                                (None, Some(true), "sysfs power/wakeup = enabled".into())
                            }
                            Some("disabled") => {
                                (None, Some(false), "sysfs power/wakeup = disabled".into())
                            }
                            _ => (None, None, "ethtool unavailable / permission required".into()),
                        }
                    };
                    candidate_to_adapter_info(c, sup, en, detail)
                })
                .collect();
            (list, None, None)
        };

        let (checks, os_ready, recommended_macs, recommended_broadcast_addrs) = evaluate_checks(
            platform,
            true,
            &adapters,
            selected_macs,
            fast_startup_enabled,
            macos_womp_enabled,
        );

        LocalWolReadinessReport {
            platform: platform.to_owned(),
            supported: true,
            can_auto_configure_os: true,
            fast_startup_enabled,
            macos_womp_enabled,
            adapters,
            checks,
            os_ready,
            recommended_macs,
            recommended_broadcast_addrs,
        }
    }
}

/// Attempts to apply OS-level Wake-on-LAN configuration for the selected adapters.
/// When admin/root privileges are required and missing, returns `requires_elevation = true`
/// along with exact copyable system commands.
pub fn apply_local_wol_os_setup(
    adapter_ids: &[String],
    disable_fast_startup: bool,
) -> LocalWolOsSetupResult {
    let initial = inspect_local_wol_readiness(&[]);
    let valid_ids: Vec<String> = initial
        .adapters
        .iter()
        .filter(|a| adapter_ids.is_empty() || adapter_ids.iter().any(|id| id == &a.id))
        .map(|a| a.id.clone())
        .collect();

    #[cfg(target_os = "windows")]
    {
        if valid_ids.is_empty() {
            return LocalWolOsSetupResult {
                applied: false,
                requires_elevation: false,
                message: "No matching physical adapter found on this host.".into(),
                manual_commands: Vec::new(),
                readiness: initial,
            };
        }
        let mut cmds = Vec::new();
        let mut ps_parts = Vec::new();
        for id in &valid_ids {
            let quoted = ps_single_quoted(id);
            ps_parts.push(format!(
                "Enable-NetAdapterPowerManagement -Name {quoted} -WakeOnMagicPacket -NoRestart -ErrorAction Stop; Set-NetAdapterAdvancedProperty -Name {quoted} -RegistryKeyword '*WakeOnMagicPacket' -RegistryValue 1 -NoRestart -ErrorAction SilentlyContinue"
            ));
            cmds.push(format!(
                "Enable-NetAdapterPowerManagement -Name {quoted} -WakeOnMagicPacket"
            ));
        }
        if disable_fast_startup {
            ps_parts.push(
                "Set-ItemProperty -Path 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Power' -Name HiberbootEnabled -Value 0 -ErrorAction Stop".into(),
            );
            cmds.push(
                "Set-ItemProperty -Path 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Power' -Name HiberbootEnabled -Value 0".into(),
            );
        }
        let script = ps_parts.join("; ");
        let (ok, _, stderr) = match run_powershell_hidden(&script) {
            Ok(res) => res,
            Err(e) => {
                return LocalWolOsSetupResult {
                    applied: false,
                    requires_elevation: true,
                    message: e,
                    manual_commands: cmds,
                    readiness: initial,
                };
            }
        };
        let selected_macs: Vec<String> = initial
            .adapters
            .iter()
            .filter(|a| valid_ids.contains(&a.id))
            .map(|a| a.mac.clone())
            .collect();
        let refreshed = inspect_local_wol_readiness(&selected_macs);
        if ok {
            LocalWolOsSetupResult {
                applied: true,
                requires_elevation: false,
                message: "Windows NIC Wake-on-Magic-Packet and power settings updated.".into(),
                manual_commands: Vec::new(),
                readiness: refreshed,
            }
        } else {
            let lower_err = stderr.to_ascii_lowercase();
            let needs_elev = lower_err.contains("access")
                || lower_err.contains("denied")
                || lower_err.contains("permission")
                || lower_err.contains("administrator")
                || lower_err.contains("requested registry access");
            LocalWolOsSetupResult {
                applied: false,
                requires_elevation: needs_elev,
                message: if stderr.trim().is_empty() {
                    "Failed to apply Windows WoL settings; Administrator privileges may be required.".into()
                } else {
                    stderr.trim().to_owned()
                },
                manual_commands: cmds,
                readiness: refreshed,
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        let _ = (disable_fast_startup, &valid_ids);
        let is_root = unsafe { libc::geteuid() == 0 };
        if is_root {
            let out = std::process::Command::new("pmset")
                .args(["-a", "womp", "1"])
                .output();
            let refreshed = inspect_local_wol_readiness(&[]);
            return match out {
                Ok(o) if o.status.success() => LocalWolOsSetupResult {
                    applied: true,
                    requires_elevation: false,
                    message: "Enabled macOS Wake for network access (`pmset -a womp 1`).".into(),
                    manual_commands: Vec::new(),
                    readiness: refreshed,
                },
                Ok(o) => LocalWolOsSetupResult {
                    applied: false,
                    requires_elevation: true,
                    message: String::from_utf8_lossy(&o.stderr).trim().to_owned(),
                    manual_commands: vec!["sudo pmset -a womp 1".into()],
                    readiness: refreshed,
                },
                Err(e) => LocalWolOsSetupResult {
                    applied: false,
                    requires_elevation: true,
                    message: e.to_string(),
                    manual_commands: vec!["sudo pmset -a womp 1".into()],
                    readiness: refreshed,
                },
            };
        }
        // Try native macOS admin authorization dialog first so GUI users don't need Terminal.
        if let Ok(osascript_out) = std::process::Command::new("osascript")
            .args([
                "-e",
                "do shell script \"pmset -a womp 1\" with administrator privileges",
            ])
            .output()
            && osascript_out.status.success()
        {
            let refreshed = inspect_local_wol_readiness(&[]);
            return LocalWolOsSetupResult {
                applied: true,
                requires_elevation: false,
                message: "Enabled macOS Wake for network access (`pmset -a womp 1`).".into(),
                manual_commands: Vec::new(),
                readiness: refreshed,
            };
        }
        let has_battery = std::process::Command::new("pmset")
            .args(["-g", "batt"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .to_ascii_lowercase()
                    .contains("internalbattery")
            })
            .unwrap_or(false);
        let settings_uri = if has_battery {
            "x-apple.systempreferences:com.apple.Battery-Settings.extension"
        } else {
            "x-apple.systempreferences:com.apple.Energy-Settings.extension"
        };
        let _ = std::process::Command::new("open").arg(settings_uri).status();
        let refreshed = inspect_local_wol_readiness(&[]);
        LocalWolOsSetupResult {
            applied: false,
            requires_elevation: true,
            message: "Opened macOS System Settings. Enable 'Wake for network access' or run `sudo pmset -a womp 1` in Terminal.".into(),
            manual_commands: vec!["sudo pmset -a womp 1".into()],
            readiness: refreshed,
        }
    }

    #[cfg(target_os = "linux")]
    {
        let _ = disable_fast_startup;
        if valid_ids.is_empty() {
            return LocalWolOsSetupResult {
                applied: false,
                requires_elevation: false,
                message: "No matching physical adapter found on this host.".into(),
                manual_commands: Vec::new(),
                readiness: initial,
            };
        }
        let mut all_ok = true;
        let mut cmds = Vec::new();
        let mut last_err = String::new();
        for id in &valid_ids {
            cmds.push(format!("sudo ethtool -s {id} wol g"));
            match std::process::Command::new("ethtool")
                .args(["-s", id, "wol", "g"])
                .output()
            {
                Ok(o) if o.status.success() => {}
                Ok(o) => {
                    all_ok = false;
                    let s = String::from_utf8_lossy(&o.stderr).trim().to_owned();
                    if !s.is_empty() {
                        last_err = s;
                    }
                }
                Err(e) => {
                    all_ok = false;
                    last_err = e.to_string();
                }
            }
        }
        let selected_macs: Vec<String> = initial
            .adapters
            .iter()
            .filter(|a| valid_ids.contains(&a.id))
            .map(|a| a.mac.clone())
            .collect();
        let refreshed = inspect_local_wol_readiness(&selected_macs);
        if all_ok {
            LocalWolOsSetupResult {
                applied: true,
                requires_elevation: false,
                message: "Enabled `wol g` on selected Linux network adapter(s).".into(),
                manual_commands: Vec::new(),
                readiness: refreshed,
            }
        } else {
            LocalWolOsSetupResult {
                applied: false,
                requires_elevation: true,
                message: if last_err.is_empty() {
                    "Root privileges or `ethtool` package are required to enable WoL on Linux.".into()
                } else {
                    last_err
                },
                manual_commands: cmds,
                readiness: refreshed,
            }
        }
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = (adapter_ids, disable_fast_startup, valid_ids);
        LocalWolOsSetupResult {
            applied: false,
            requires_elevation: false,
            message: "Wake-on-LAN host setup is not supported on this OS.".into(),
            manual_commands: Vec::new(),
            readiness: initial,
        }
    }
}

/// Runs the controlled-host Wake-on-LAN availability verification gate:
/// 1. Validates selected unicast MAC addresses against local physical NICs,
/// 2. Verifies all blocking OS/NIC WoL readiness checks pass,
/// 3. Dispatches live 102-byte Magic Packets across local subnet broadcast targets to verify
///    socket dispatch and firewall/NIC transmission capability.
pub fn verify_local_wol_availability(
    selected_macs: &[String],
    custom_broadcasts: &[String],
    online_lan_peer_count: usize,
) -> LocalWolVerifyResult {
    let normalized_macs = kuku_proto::cloud::normalize_wol_mac_list(selected_macs);
    let readiness = inspect_local_wol_readiness(&normalized_macs);

    if !readiness.supported {
        return LocalWolVerifyResult {
            ok: false,
            verified_at_ms: 0,
            verified_macs: Vec::new(),
            broadcast_addrs: Vec::new(),
            packets_sent: 0,
            destinations_tried: 0,
            online_lan_peer_count,
            readiness,
            failure_reason: Some("Wake-on-LAN host mode is only supported on Windows, macOS, and Linux.".into()),
        };
    }

    if normalized_macs.is_empty() {
        return LocalWolVerifyResult {
            ok: false,
            verified_at_ms: 0,
            verified_macs: Vec::new(),
            broadcast_addrs: Vec::new(),
            packets_sent: 0,
            destinations_tried: 0,
            online_lan_peer_count,
            readiness,
            failure_reason: Some("Select at least one physical network adapter MAC address first.".into()),
        };
    }

    let valid_selected: Vec<String> = normalized_macs
        .iter()
        .filter(|m| readiness.adapters.iter().any(|a| &a.mac == *m))
        .cloned()
        .collect();
    if valid_selected.len() != normalized_macs.len() {
        return LocalWolVerifyResult {
            ok: false,
            verified_at_ms: 0,
            verified_macs: valid_selected,
            broadcast_addrs: Vec::new(),
            packets_sent: 0,
            destinations_tried: 0,
            online_lan_peer_count,
            readiness,
            failure_reason: Some("One or more selected MAC addresses do not belong to an active physical NIC on this host.".into()),
        };
    }

    if !readiness.os_ready {
        let first_fail = readiness
            .checks
            .iter()
            .find(|c| c.blocking && c.status != "pass")
            .map(|c| format!("{}: {}", c.title, c.detail))
            .unwrap_or_else(|| "OS/NIC Wake-on-LAN readiness checks did not pass.".into());
        return LocalWolVerifyResult {
            ok: false,
            verified_at_ms: 0,
            verified_macs: valid_selected,
            broadcast_addrs: Vec::new(),
            packets_sent: 0,
            destinations_tried: 0,
            online_lan_peer_count,
            readiness,
            failure_reason: Some(first_fail),
        };
    }

    let mut raw_bcasts = custom_broadcasts.to_vec();
    for a in &readiness.adapters {
        if valid_selected.contains(&a.mac)
            && let Some(ref b) = a.broadcast_addr
        {
            raw_bcasts.push(b.clone());
        }
    }
    let effective_bcasts = kuku_proto::cloud::normalize_wol_broadcast_addrs(&raw_bcasts);

    let report = crate::discovery::send_wol_magic_packets(&valid_selected, &effective_bcasts, &[]);
    if report.packets_sent == 0 {
        return LocalWolVerifyResult {
            ok: false,
            verified_at_ms: 0,
            verified_macs: valid_selected,
            broadcast_addrs: effective_bcasts,
            packets_sent: 0,
            destinations_tried: report.destinations.len(),
            online_lan_peer_count,
            readiness,
            failure_reason: Some("Local UDP broadcast Magic Packet dispatch sent 0 packets (check OS firewall or LAN connection).".into()),
        };
    }

    LocalWolVerifyResult {
        ok: true,
        verified_at_ms: current_epoch_ms(),
        verified_macs: valid_selected,
        broadcast_addrs: effective_bcasts,
        packets_sent: report.packets_sent,
        destinations_tried: report.destinations.len(),
        online_lan_peer_count,
        readiness,
        failure_reason: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_macos_pmset_womp_correctly() {
        let on = "System-wide power settings:\nCurrently in use:\n standby              1\n womp                 1\n networkoversleep     0\n";
        assert_eq!(parse_macos_pmset_womp(on), Some(true));
        let off = " womp                 0\n";
        assert_eq!(parse_macos_pmset_womp(off), Some(false));
        assert_eq!(parse_macos_pmset_womp("hibernatemode 3"), None);
    }

    #[test]
    fn parses_linux_ethtool_wol_flags() {
        let sample = "\tSupports Wake-on: pumbg\n\tWake-on: g\n";
        assert_eq!(parse_linux_ethtool_wol(sample), (Some(true), Some(true)));
        let disabled = "\tSupports Wake-on: pumbg\n\tWake-on: d\n";
        assert_eq!(parse_linux_ethtool_wol(disabled), (Some(true), Some(false)));
        let unsupported = "\tSupports Wake-on: d\n\tWake-on: d\n";
        assert_eq!(parse_linux_ethtool_wol(unsupported), (Some(false), Some(false)));
    }

    #[test]
    fn evaluate_checks_blocks_fast_startup_and_disabled_nic_wol() {
        let adapters = vec![LocalWolAdapterInfo {
            id: "Ethernet".into(),
            display_name: "Ethernet".into(),
            mac: "AA:BB:CC:DD:EE:01".into(),
            ipv4: Some("192.168.1.50".into()),
            broadcast_addr: Some("192.168.1.255".into()),
            is_wireless: false,
            is_up: true,
            os_wol_supported: Some(true),
            os_wol_enabled: Some(false),
            os_detail: "WakeOnMagicPacket = Disabled".into(),
        }];
        let (_, ready, _, _) = evaluate_checks(
            "windows",
            true,
            &adapters,
            &["AA:BB:CC:DD:EE:01".into()],
            Some(true),
            None,
        );
        assert!(!ready);

        let adapters_ok = vec![LocalWolAdapterInfo {
            os_wol_enabled: Some(true),
            os_detail: "WakeOnMagicPacket = Enabled".into(),
            ..adapters[0].clone()
        }];
        let (_, ready_fast_on, _, _) = evaluate_checks(
            "windows",
            true,
            &adapters_ok,
            &["AA:BB:CC:DD:EE:01".into()],
            Some(true),
            None,
        );
        assert!(!ready_fast_on, "Windows Fast Startup enabled must block readiness");

        let (_, ready_all_ok, _, bcasts) = evaluate_checks(
            "windows",
            true,
            &adapters_ok,
            &["AA:BB:CC:DD:EE:01".into()],
            Some(false),
            None,
        );
        assert!(ready_all_ok);
        assert_eq!(bcasts, vec!["192.168.1.255".to_owned()]);

        let adapters_down = vec![LocalWolAdapterInfo {
            is_up: false,
            ..adapters_ok[0].clone()
        }];
        let (down_checks, ready_down, _, _) = evaluate_checks(
            "windows",
            true,
            &adapters_down,
            &["AA:BB:CC:DD:EE:01".into()],
            Some(false),
            None,
        );
        assert!(!ready_down, "down selected NIC link must block readiness");
        assert!(
            down_checks
                .iter()
                .any(|c| c.key == "nic_link_up" && c.status == "fail" && c.blocking)
        );
    }

    #[test]
    fn parses_windows_wol_probe_json_by_mac_and_name() {
        let raw = r#"{"hiberboot":0,"adapters":[{"Name":"以太网","MacAddress":"AA-BB-CC-DD-EE-01","WakeOnMagicPacket":"Enabled"},{"Name":"Ethernet 2","MacAddress":"AA-BB-CC-DD-EE-02","WakeOnMagicPacket":"Disabled"}]}"#;
        let (map, hb) = parse_windows_wol_probe_json(raw);
        assert_eq!(hb, Some(false));
        assert_eq!(
            map.get("mac:AA:BB:CC:DD:EE:01").cloned(),
            Some((Some(true), Some(true), "WakeOnMagicPacket = Enabled".to_owned()))
        );
        assert_eq!(
            map.get("name:以太网").cloned(),
            Some((Some(true), Some(true), "WakeOnMagicPacket = Enabled".to_owned()))
        );
        assert_eq!(
            map.get("mac:AA:BB:CC:DD:EE:02").cloned(),
            Some((Some(true), Some(false), "WakeOnMagicPacket = Disabled".to_owned()))
        );
    }
}
