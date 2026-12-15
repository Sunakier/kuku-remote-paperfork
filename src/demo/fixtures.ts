/**
 * README demo fixtures — fictional account, devices and content used only by the
 * build-gated screenshot runtime (`VITE_KUKU_DEMO=1` + `?demo=1`).
 *
 * Everything here is invented sample data (names, IDs, addresses, emails).
 */
import type {
  AccountSessionView,
  AgentHostStatusView,
  BuildFlavorInfo,
  ClientAnnouncementItem,
  ConnectedHostView,
  EntitlementPolicy,
  MeshNodeSummary,
  PublicChangelogEntry,
  RemoteFileEntry,
  RemoteNodeKind,
  RemoteSystemTelemetry,
  RemoteTargetSummary,
  TargetCapabilities,
  TransportPathKind,
} from "../types/remote";
import type { DemoSceneKind } from "./syntheticDesktop";
import demoStrings from "./demoStrings.json";

export type DemoLocale = "en" | "zh";

export function demoLocale(): DemoLocale {
  if (typeof window === "undefined") return "en";
  const q = (new URLSearchParams(window.location.search).get("lang") || "").toLowerCase();
  return q.startsWith("zh") ? "zh" : "en";
}

export function pick(en: string, zh: string): string {
  return demoLocale() === "zh" ? zh : en;
}

export const DEMO_APP_VERSION = "0.1.9.001";
export const DEMO_CLOUD_URL = "https://control-remote.example.com";
export const DEMO_SELF_DEVICE_ID = "731664208";
export const DEMO_SELF_NAME = "Alex's Mac Studio";
export const DEMO_DYNAMIC_CODE = "k7m4q2";
export const DEMO_USER_ID = "usr_demo_alex";

export const DEMO_POLICY: EntitlementPolicy = {
  plan_id: "pro",
  badge_label: "Pro",
  max_bound_nodes: 50,
  max_concurrent_streams: 9,
  max_lan_fps: 144,
  max_wan_height_px: 2160,
  max_wan_fps: 144,
  max_stream_bitrate_kbps: 150_000,
  relay_rate_limit_kbps: 100_000,
  max_desktop_shortcuts: null,
  max_apk_upload_mb: 4096,
  allow_cross_device_sync: true,
  allow_self_hosted_relay: true,
};

export function demoAccount(): AccountSessionView {
  return {
    signed_in: true,
    email: "alex.chen@example.com",
    display_name: "Alex Chen",
    avatar: "preset:astral-cat",
    client_prefs_json: null,
    cloud_url: DEMO_CLOUD_URL,
    device_id: DEMO_SELF_DEVICE_ID,
    policy: DEMO_POLICY,
    cloud_online: true,
    cloud_error: null,
    trust_mode: "trusted",
    temp_idle_timeout_mins: 30,
  };
}

export function demoBuildFlavor(): BuildFlavorInfo {
  return {
    app_version: DEMO_APP_VERSION,
    flavor: "full",
    application_id: "com.kukuvm.remote",
    supports_controller_ui: true,
    supports_agent_target: true,
    supports_trackpad_gestures: true,
    os_platform: "macos",
    cpu_arch: "aarch64",
    policy: DEMO_POLICY,
    is_community_build: false,
  };
}

// ---------------------------------------------------------------------------
// Devices
// ---------------------------------------------------------------------------

export interface DemoDevice {
  id: string;
  name: string;
  osPlatform: string;
  osLabel: string;
  nodeKind: RemoteNodeKind;
  online: boolean;
  connected: boolean;
  transport: TransportPathKind;
  isLan: boolean;
  addr: string;
  lanAddrs: string[];
  rttMs: number;
  lastSeenAgoMs: number;
  scene: DemoSceneKind;
  targets: RemoteTargetSummary[];
  telemetry?: RemoteSystemTelemetry;
}

const GB = 1024 * 1024 * 1024;

function desktopCaps(
  kind: RemoteNodeKind,
  hz: number,
  opts: { monitors?: number; uac?: boolean; virtual?: boolean } = {}
): TargetCapabilities {
  return {
    node_kind: kind,
    media: {
      codecs: ["h264", "hevc", "rgba"],
      supports_yuv444: true,
      supports_audio_capture: true,
      max_refresh_rate: hz,
    },
    input: {
      multitouch_slots: 10,
      hid_keyboard: true,
      gamepad: true,
      relative_mouse: true,
      cursor_shape_sync: true,
      trackpad_gestures: true,
    },
    transfer: { clipboard_sync: true, chunked_file_transfer: true },
    android: null,
    desktop: {
      monitor_count: opts.monitors ?? 1,
      supports_session_lock: true,
      supports_uac_elevation: Boolean(opts.uac),
      is_virtual: Boolean(opts.virtual),
      supports_virtual_display: true,
      supports_hide_host_cursor: true,
      virtual_display_ready: true,
      supports_power_control: true,
      supports_multi_display_streams: true,
    },
    terminal: terminalCaps(kind === "windows_desktop" ? "conpty" : "unix_pty", kind),
    mcp: {
      mcp_allowed: true,
      allow_terminal_exec: true,
      allow_file_read: true,
      allow_file_write: true,
      allow_screen_capture: true,
      allow_gui_input: true,
      supports_input_ack: true,
      supports_a11y_tree: true,
      supports_system_lock: true,
      supports_unlock_channel: true,
      supports_action_sequence: true,
    },
    port_mapping: {
      supported: true,
      scope: "loopback_and_lan",
      supports_probe: true,
      supports_socks5_via_tcp: true,
      max_concurrent_streams: 64,
    },
  };
}

function terminalCaps(backend: string, kind: RemoteNodeKind) {
  const win = kind === "windows_desktop";
  return {
    pty_backend: backend,
    available_shells: win ? ["pwsh", "powershell", "cmd", "wsl"] : ["zsh", "bash", "fish"],
    default_shell: win ? "pwsh" : kind === "mac_os_desktop" ? "zsh" : "bash",
    supports_session_persistence: true,
    supports_exec_command: true,
    supports_loopback_tunnel: true,
    filesystem_scope: "user_home",
    mux_available: !win,
    mux_version: win ? null : "tmux 3.4",
    supports_local_co_view: true,
    supports_tcp_tunnel: true,
    tcp_tunnel_scope: "loopback",
    known_paths: win
      ? {
          home: "C:\\Users\\alex",
          desktop: "C:\\Users\\alex\\Desktop",
          downloads: "C:\\Users\\alex\\Downloads",
          documents: "C:\\Users\\alex\\Documents",
          temp: "C:\\Users\\alex\\AppData\\Local\\Temp",
        }
      : {
          home: kind === "mac_os_desktop" ? "/Users/alex" : "/home/alex",
          desktop: kind === "mac_os_desktop" ? "/Users/alex/Desktop" : "/home/alex/Desktop",
          downloads: kind === "mac_os_desktop" ? "/Users/alex/Downloads" : "/home/alex/Downloads",
          documents: null,
          temp: "/tmp",
        },
  };
}

function androidCaps(kind: RemoteNodeKind, hz: number, vm: boolean): TargetCapabilities {
  return {
    node_kind: kind,
    media: {
      codecs: ["h264", "hevc", "rgba"],
      supports_yuv444: false,
      supports_audio_capture: true,
      max_refresh_rate: hz,
    },
    input: {
      multitouch_slots: 10,
      hid_keyboard: true,
      gamepad: true,
      relative_mouse: false,
      cursor_shape_sync: false,
    },
    transfer: { clipboard_sync: true, chunked_file_transfer: true },
    android: {
      silent_apk_install: true,
      split_apks_install: true,
      launch_package: true,
      supports_root_su: vm,
      supports_vm_lifecycle: vm,
      supports_vm_hardware_ctl: vm,
      supports_amoled_blackout_keepawake: !vm,
    },
    desktop: null,
    terminal: null,
    mcp: null,
    port_mapping: null,
  };
}

function serverCaps(): TargetCapabilities {
  return {
    node_kind: "linux_server",
    media: { codecs: [], supports_yuv444: false, supports_audio_capture: false, max_refresh_rate: 0 },
    input: {
      multitouch_slots: 0,
      hid_keyboard: false,
      gamepad: false,
      relative_mouse: false,
      cursor_shape_sync: false,
    },
    transfer: { clipboard_sync: true, chunked_file_transfer: true },
    android: null,
    desktop: null,
    terminal: terminalCaps("unix_pty", "linux_server"),
    mcp: {
      mcp_allowed: true,
      allow_terminal_exec: true,
      allow_file_read: true,
      allow_file_write: true,
      allow_screen_capture: false,
      allow_gui_input: false,
    },
    port_mapping: {
      supported: true,
      scope: "loopback_and_lan",
      supports_probe: true,
      supports_socks5_via_tcp: true,
      max_concurrent_streams: 64,
    },
  };
}

function target(
  id: string,
  name: string,
  res: [number, number],
  hz: number,
  caps: TargetCapabilities,
  extra: Partial<RemoteTargetSummary> = {}
): RemoteTargetSummary {
  return {
    id,
    name,
    status: "running",
    resolution: res,
    refresh_rate: hz,
    android_api: null,
    capabilities: caps,
    ...extra,
  };
}

const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;

function telemetry(
  osName: string,
  arch: string,
  host: string,
  cores: number,
  cpu: number,
  memTotalGb: number,
  memUsedGb: number,
  diskTotalGb: number,
  diskFreeGb: number,
  uptimeH: number,
  diskLabel: string,
  rxMbps: number,
  txMbps: number
): RemoteSystemTelemetry {
  return {
    os_name: osName,
    arch,
    hostname: host,
    uptime_secs: Math.round(uptimeH * 3600),
    cpu_cores: cores,
    cpu_usage_pct: cpu,
    mem_total_bytes: Math.round(memTotalGb * GB),
    mem_used_bytes: Math.round(memUsedGb * GB),
    disk_total_bytes: Math.round(diskTotalGb * GB),
    disk_free_bytes: Math.round(diskFreeGb * GB),
    active_terminals: 2,
    screen_locked: false,
    net_rx_bps: Math.round((rxMbps * 1_000_000) / 8),
    net_tx_bps: Math.round((txMbps * 1_000_000) / 8),
    disk_label: diskLabel,
  };
}

export const DEMO_DEVICES: DemoDevice[] = [
  {
    id: "482913075",
    name: "Alex-Workstation",
    osPlatform: "Windows 11 Pro",
    osLabel: "Windows 11 Pro 24H2",
    nodeKind: "windows_desktop",
    online: true,
    connected: true,
    transport: "direct_p2p",
    isLan: false,
    addr: "203.0.113.24:17589",
    lanAddrs: ["192.168.1.24"],
    rttMs: 6,
    lastSeenAgoMs: 0,
    scene: "windows",
    targets: [
      target("display-0", "Display 1 (Primary)", [2560, 1440], 144, desktopCaps("windows_desktop", 144, { monitors: 2, uac: true })),
      target("display-1", "Display 2", [1920, 1080], 60, desktopCaps("windows_desktop", 60, { monitors: 2, uac: true })),
    ],
    telemetry: telemetry("Windows 11 Pro 24H2", "x86_64", "ALEX-WORKSTATION", 24, 23, 32, 18.4, 1863, 1104, 76.4, "C:", 86, 4.2),
  },
  {
    id: "615402398",
    name: "Alex's MacBook Pro",
    osPlatform: "macOS 15",
    osLabel: "macOS 15 Sequoia",
    nodeKind: "mac_os_desktop",
    online: true,
    connected: true,
    transport: "direct_p2p",
    isLan: true,
    addr: "192.168.1.36:17589",
    lanAddrs: ["192.168.1.36"],
    rttMs: 2,
    lastSeenAgoMs: 0,
    scene: "macos",
    targets: [
      target("display-0", "Built-in Retina Display", [3024, 1964], 120, desktopCaps("mac_os_desktop", 120)),
    ],
    telemetry: telemetry("macOS 15.2 Sequoia", "aarch64", "Alexs-MacBook-Pro", 12, 14, 36, 21.7, 994, 512, 31.2, "Macintosh HD", 12, 1.8),
  },
  {
    id: "907318264",
    name: "build-server-01",
    osPlatform: "Ubuntu 24.04 LTS",
    osLabel: "Ubuntu 24.04 LTS",
    nodeKind: "linux_server",
    online: true,
    connected: true,
    transport: "direct_p2p",
    isLan: true,
    addr: "192.168.1.50:17589",
    lanAddrs: ["192.168.1.50"],
    rttMs: 3,
    lastSeenAgoMs: 0,
    scene: "server",
    targets: [target("shell", "build-server-01", [0, 0], 0, serverCaps())],
    telemetry: telemetry("Ubuntu 24.04.1 LTS", "x86_64", "build-server-01", 32, 61, 64, 27.9, 3726, 2410, 412.5, "/", 148, 22),
  },
  {
    id: "358106742",
    name: "Pixel 9 Pro",
    osPlatform: "Android 15",
    osLabel: "Android 15",
    nodeKind: "android_device",
    online: true,
    connected: true,
    transport: "official_relay",
    isLan: false,
    addr: "relay-sgp-02.example.net:443",
    lanAddrs: [],
    rttMs: 38,
    lastSeenAgoMs: 0,
    scene: "android",
    targets: [
      target("display-0", "Pixel 9 Pro", [1280, 2856], 120, androidCaps("android_device", 120, false), {
        android_api: 35,
        battery_percent: 82,
      }),
    ],
  },
  {
    id: "260871539",
    name: "KuKuVM · Android 15",
    osPlatform: "Android 15",
    osLabel: "KuKuVM · Android 15",
    nodeKind: "kuku_vm_instance",
    online: true,
    connected: true,
    transport: "direct_p2p",
    isLan: true,
    addr: "192.168.1.36:17600",
    lanAddrs: ["192.168.1.36"],
    rttMs: 1,
    lastSeenAgoMs: 0,
    scene: "vm",
    targets: [
      target("vm-1", "KuKuVM · Android 15", [2400, 1080], 144, androidCaps("kuku_vm_instance", 144, true), {
        android_api: 35,
      }),
    ],
  },
  {
    id: "529047316",
    name: "Design-iMac",
    osPlatform: "macOS 14",
    osLabel: "macOS 14 Sonoma",
    nodeKind: "mac_os_desktop",
    online: true,
    connected: false,
    transport: "direct_p2p",
    isLan: true,
    addr: "192.168.1.41:17589",
    lanAddrs: ["192.168.1.41"],
    rttMs: 4,
    lastSeenAgoMs: 0,
    scene: "macos",
    targets: [target("display-0", "iMac Display", [4480, 2520], 60, desktopCaps("mac_os_desktop", 60))],
  },
  {
    id: "174602983",
    name: "Living-Room-PC",
    osPlatform: "Windows 10",
    osLabel: "Windows 10 Home",
    nodeKind: "windows_desktop",
    online: false,
    connected: false,
    transport: "direct_p2p",
    isLan: true,
    addr: "192.168.1.18:17589",
    lanAddrs: ["192.168.1.18"],
    rttMs: 0,
    lastSeenAgoMs: 3 * DAY + 2 * HOUR,
    scene: "windows",
    targets: [target("display-0", "Display 1 (Primary)", [3840, 2160], 60, desktopCaps("windows_desktop", 60))],
  },
  {
    id: "803519627",
    name: "KuKu Web (Chrome · Windows)",
    osPlatform: "web",
    osLabel: "Web",
    nodeKind: "windows_desktop",
    online: false,
    connected: false,
    transport: "official_relay",
    isLan: false,
    addr: "",
    lanAddrs: [],
    rttMs: 0,
    lastSeenAgoMs: 2 * HOUR,
    scene: "windows",
    targets: [],
  },
  {
    id: "946213058",
    name: "nas-edge",
    osPlatform: "Debian 12",
    osLabel: "Debian 12",
    nodeKind: "linux_server",
    online: false,
    connected: false,
    transport: "direct_p2p",
    isLan: true,
    addr: "192.168.1.60:17589",
    lanAddrs: ["192.168.1.60"],
    rttMs: 0,
    lastSeenAgoMs: 9 * HOUR,
    scene: "server",
    targets: [target("shell", "nas-edge", [0, 0], 0, serverCaps())],
  },
];

export function findDemoDevice(id: string | null | undefined): DemoDevice | undefined {
  if (!id) return undefined;
  return DEMO_DEVICES.find((d) => d.id === id);
}

export function demoMeshNodes(): MeshNodeSummary[] {
  const now = Date.now();
  return DEMO_DEVICES.map((d) => ({
    device_id: d.id,
    user_id: DEMO_USER_ID,
    display_name: d.name,
    os_platform: d.osPlatform,
    node_kind: d.nodeKind,
    apk_flavor: d.nodeKind === "android_device" ? "full" : null,
    public_key_hex: null,
    online: d.online,
    krp_port: 17589,
    lan_addrs: d.lanAddrs,
    wan_addrs: d.transport === "direct_p2p" && !d.isLan ? ["203.0.113.24"] : [],
    requires_pin: false,
    targets: d.targets,
    last_seen_ms: now - d.lastSeenAgoMs,
  }));
}

export function demoConnectedHost(d: DemoDevice): ConnectedHostView {
  return {
    host_id: d.id,
    host_name: d.name,
    host_platform: d.osPlatform,
    addr: d.addr,
    connected: true,
    transport_kind: d.transport,
    rtt_ms: d.rttMs,
    policy: DEMO_POLICY,
    targets: d.targets,
    host_app_version: DEMO_APP_VERSION,
    supports_remote_ota: true,
    is_lan: d.isLan,
    effective_encryption_mode: d.transport === "direct_p2p" ? "weak" : "full",
  };
}

export function demoTelemetryFor(hostId: string): RemoteSystemTelemetry {
  const d = findDemoDevice(hostId);
  const base =
    d?.telemetry ??
    telemetry("Linux", "x86_64", d?.name ?? "host", 8, 12, 16, 6.2, 512, 300, 12, "/", 4, 1);
  // Gentle jitter so live charts move.
  const t = Date.now() / 1000;
  const wobble = Math.sin(t / 2.3) * 3 + Math.sin(t / 0.9) * 1.5;
  return {
    ...base,
    cpu_usage_pct: Math.max(2, Math.min(98, Math.round((base.cpu_usage_pct + wobble) * 10) / 10)),
    net_rx_bps: base.net_rx_bps ? Math.round(base.net_rx_bps * (0.85 + 0.3 * Math.abs(Math.sin(t / 1.7)))) : base.net_rx_bps,
  };
}

export function demoAgentStatus(): AgentHostStatusView {
  return {
    supported: true,
    host_id: DEMO_SELF_DEVICE_ID,
    host_name: DEMO_SELF_NAME,
    listening: true,
    shield_paused: false,
    krp_port: 17589,
    lan_only_mode: false,
    guard_banner_mode: "lan_silent",
    local_lan_ips: ["192.168.1.12"],
    hosting_remembered: true,
    remember_hosting_state: true,
    launch_at_login: true,
    close_to_tray: true,
    silent_autostart: true,
    headless_virtual_display: false,
    active_controllers: [],
    requires_pin: true,
    has_static_pin: true,
    has_custom_password: true,
    dynamic_token_enabled: true,
    dynamic_token: DEMO_DYNAMIC_CODE,
    dynamic_token_expires_at_ms: Date.now() + 25 * MIN,
    manual_approval_enabled: false,
    require_verify_for_same_account: false,
    self_hosted_security_enforced: true,
    pending_approval: null,
    pending_approvals: [],
    screen_capture_granted: true,
    input_control_granted: true,
    bound_account_user_id: DEMO_USER_ID,
    blackout_enabled: true,
    emergency_revoked_count: 0,
    last_disconnect_reason: null,
    input_events_received: 0,
    launched_packages: [],
    allow_remote_terminal: true,
    allow_guest_power_control: false,
    mcp_allowed: true,
    mcp_allow_terminal_exec: true,
    mcp_allow_file_read: true,
    mcp_allow_file_write: false,
    mcp_allow_screen_capture: true,
    mcp_allow_gui_input: false,
    active_pty_sessions: 0,
    host_identity_pubkey_hex: "4c1f9e7a2b3d6e8f0a1b2c3d4e5f60718293a4b5c6d7e8f9a0b1c2d3e4f5a6b7",
    trusted_controller_count: 3,
    allow_port_mapping: true,
    port_mapping_scope: "loopback_and_lan",
    active_port_mapping_streams: 0,
    custom_p2p_port: 0,
    external_wan_host: null,
    external_wan_port: 0,
    enable_local_upnp: true,
    upnp_mapped_addr: null,
  };
}

// ---------------------------------------------------------------------------
// Announcements & changelogs
// ---------------------------------------------------------------------------

export function demoAnnouncements(): ClientAnnouncementItem[] {
  const now = Date.now();
  const mk = (
    id: string,
    daysAgo: number,
    titleEn: string,
    titleZh: string,
    sumEn: string,
    sumZh: string,
    pinned = false
  ): ClientAnnouncementItem => {
    const at = now - daysAgo * DAY;
    return {
      id,
      slug: id,
      kind: "text",
      product_scope: "kuku-remote",
      title_zh: titleZh,
      title_en: titleEn,
      summary_zh: sumZh,
      summary_en: sumEn,
      body_text_zh: sumZh,
      body_text_en: sumEn,
      body_html_zh: "",
      body_html_en: "",
      poster_image_url: "",
      target_url: "",
      canonical_web_url: "",
      popup_on_launch: false,
      pinned,
      published_at_ms: at,
      published_date: new Date(at).toISOString().slice(0, 10),
    };
  };
  return [
    mk(
      "demo-ann-lite",
      0,
      "KuKu Remote 0.1.9 is here: multi-tab stage & Lite desktop client",
      demoStrings.announcements.lite.titleZh,
      "Drag stage tabs out into their own windows, use the new Boss Key, pin a custom P2P port, and try KuKu Remote Lite on Windows 7, macOS 11 and older Linux.",
      demoStrings.announcements.lite.summaryZh,
      true
    ),
    mk(
      "demo-ann-relay",
      3,
      "New community relay nodes in Singapore and Frankfurt",
      demoStrings.announcements.relay.titleZh,
      "Two more contributed relays joined the pool. Clients pick the fastest route automatically; nothing to configure.",
      demoStrings.announcements.relay.summaryZh
    ),
    mk(
      "demo-ann-maint",
      9,
      "Scheduled maintenance window completed",
      demoStrings.announcements.maint.titleZh,
      "Signalling servers were upgraded with zero downtime for active sessions. Thank you for your patience.",
      demoStrings.announcements.maint.summaryZh
    ),
  ];
}

export function demoChangelogs(): PublicChangelogEntry[] {
  return [
    {
      version: "0.1.9.001",
      date: "2026-12-14",
      product: "kuku-remote",
      title_zh: demoStrings.changelogs.v019.titleZh,
      title_en: "Multi-tab stage, Boss Key, custom P2P port & KuKu Remote Lite",
      items_zh: demoStrings.changelogs.v019.itemsZh,
      items_en: [
        "Chrome-style multi-tab remote stage with drag-to-detach and drag-to-merge windows.",
        "Cross-platform Boss Key: global hotkey, temporary remote audio mute, optional tray hide.",
        "Custom bidirectional P2P port pinning with optional WAN IP / DDNS / UPnP mapping.",
        "Global and per-device Force Relay plus pure multi-lane TCP/WSS mode against ISP QoS.",
        "New KuKu Remote Lite desktop client for Windows 7 SP1, macOS 11 and Linux with glibc ≤ 2.31.",
      ],
    },
    {
      version: "0.1.8.0090",
      date: "2026-12-02",
      product: "kuku-remote",
      title_zh: demoStrings.changelogs.v018.titleZh,
      title_en: "Zero-SSH terminal split view, 3×3 screen wall & 2K stability",
      items_zh: demoStrings.changelogs.v018.itemsZh,
      items_en: [
        "Remote terminal split view with persistent tmux sessions and automatic resume.",
        "Screen Wall 3×3 / 4×4 layouts with headless server terminal tiles.",
        "Fixed occasional resolution oscillation on 2K displays in 1:1 fullscreen.",
      ],
    },
  ];
}

// ---------------------------------------------------------------------------
// File listings
// ---------------------------------------------------------------------------

function fileEntries(base: string, sep: string, rows: Array<[string, boolean, number, number]>): RemoteFileEntry[] {
  const now = Date.now();
  return rows.map(([name, isDir, size, agoH]) => ({
    name,
    path: base.endsWith(sep) ? base + name : base + sep + name,
    is_dir: isDir,
    size_bytes: size,
    modified_ms: now - agoH * HOUR,
  }));
}

const MB = 1024 * 1024;

export function demoLocalFiles(path: string | null | undefined) {
  const cur = path && path.trim() ? path : "/Users/alex";
  const entries = fileEntries(cur, "/", [
    ["Desktop", true, 0, 2],
    ["Documents", true, 0, 20],
    ["Downloads", true, 0, 1],
    ["Projects", true, 0, 0.5],
    ["Movies", true, 0, 72],
    ["Pictures", true, 0, 30],
    ["kuku-remote-0.1.9-arm64.dmg", false, 38.6 * MB, 3],
    ["design-review.key", false, 24.1 * MB, 26],
    ["Screenshot 2026-12-14 at 10.24.51.png", false, 2.4 * MB, 4],
    ["notes.md", false, 12_400, 6],
  ]);
  return {
    target_id: "local",
    current_path: cur,
    parent_path: cur === "/" ? null : cur.split("/").slice(0, -1).join("/") || "/",
    entries,
  };
}

export function demoRemoteFiles(hostId: string, targetId: string, path: string | null | undefined) {
  const d = findDemoDevice(hostId);
  const win = d?.nodeKind === "windows_desktop";
  const sep = win ? "\\" : "/";
  const home = win ? "C:\\Users\\alex" : d?.nodeKind === "mac_os_desktop" ? "/Users/alex" : "/home/alex";
  const cur = path && path.trim() ? path : home;
  const entries = fileEntries(cur, sep, [
    ["Desktop", true, 0, 1],
    ["Documents", true, 0, 50],
    ["Downloads", true, 0, 0.3],
    ["Projects", true, 0, 0.2],
    ["Videos", true, 0, 120],
    ["build-artifacts", true, 0, 5],
    ["kuku-remote-full-0.1.9.apk", false, 25.3 * MB, 2],
    ["release-notes-0.1.9.pdf", false, 1.2 * MB, 8],
    ["scene-capture-4k.mp4", false, 812 * MB, 30],
    ["project-backup-2026-12.zip", false, 1.86 * 1024 * MB, 18],
    ["Screenshot_20261214_102233.png", false, 3.1 * MB, 3],
    ["todo.txt", false, 2_380, 1],
  ]);
  const parts = cur.split(sep);
  return {
    target_id: targetId,
    current_path: cur,
    parent_path: parts.length > 1 ? parts.slice(0, -1).join(sep) || sep : null,
    entries,
  };
}

// ---------------------------------------------------------------------------
// Local storage seed values
// ---------------------------------------------------------------------------

export function demoDeviceMeta(): Record<string, { remark?: string; favorite?: boolean; lastConnectedAtMs?: number }> {
  const now = Date.now();
  return {
    "482913075": { remark: pick("Studio PC", demoStrings.remarks.studioPc), favorite: true, lastConnectedAtMs: now - 5 * MIN },
    "615402398": { favorite: true, lastConnectedAtMs: now - 2 * HOUR },
    "907318264": { remark: pick("CI builder", demoStrings.remarks.ciBuilder), lastConnectedAtMs: now - 30 * MIN },
    "358106742": { lastConnectedAtMs: now - 1 * DAY },
    "260871539": { favorite: true, lastConnectedAtMs: now - 3 * HOUR },
    "174602983": { remark: pick("Living room", demoStrings.remarks.livingRoom), lastConnectedAtMs: now - 3 * DAY },
  };
}
