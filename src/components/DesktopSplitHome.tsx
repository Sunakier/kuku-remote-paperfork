import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { AlertDialog, AlertDialogCancel, AlertDialogContent, AlertDialogDescription,
  AlertDialogFooter, AlertDialogHeader, AlertDialogTitle } from "@/components/ui/alert-dialog";
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { markerForDevice } from "../utils/deviceMarker";
import { DeviceBadge } from "./DeviceGlyph";
import { ConnectionPanel } from "./ConnectionPanel";
import { remoteApi } from "../api/remote";
import { FirstConnection, HostForm, WorkspaceHeader, WorkspaceRail } from "./WorkspaceChrome";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { Separator } from "@/components/ui/separator";
import { Plus, Search, ShieldAlert, Trash2 } from "lucide-react";
import {
  dedupeBookmarks,
  extractBookmarkPeerCode,
  formatBookmarkAddressLabel,
} from "../types/remote";
import type {
  AccountSessionView,
  AgentHostStatusView,
  ConnectedHostView,
  DesktopPermissionStatus,
  DiscoveredPeer,
  MeshNodeSummary,
  PrivateCloudStatusView,
  RemoteAppEntry,
  RemoteNodeKind,
  RemoteTargetSummary,
  SavedHostBookmark,
} from "../types/remote";
import {
  isDeviceOnScreenWall,
  type PersistedWallItem,
} from "../utils/screenWallEngine";
import { DeviceGroupManagerModal } from "./DeviceGroupManagerModal";
import {
  useCustomDeviceGroups,
  type AssignableDeviceSummary,
} from "../utils/deviceGroups";
import { GroupFolderIcon, KukuLogo, WirelessSecondDisplayIcon } from "./Icons";
import {
  resolveHostTransportSummary,
  resolveIncomingControllerTransport,
} from "../utils/lanTransport";
import { isDesktopTargetSecondDisplayEligible, isMeshNodeSecondDisplayEligible } from "./WirelessSecondDisplayModal";
import {
  BentoDeviceHomeView,
  WorkbenchDeviceManagerView,
  WorkbenchToolboxView,
  dispatchWakeOnLanWithFeedback,
  type WorkbenchDeviceItem,
  type WorkbenchPlatformKind,
} from "./BentoDeviceWorkbench";
import { hasActiveDevicePowerWebhook } from "../utils/devicePowerWebhook";
import { isNodeWolConfigured } from "../utils/wolVisibility";
import { localizeRemoteError } from "../utils/errorLocalizer";
import type { DeviceRouteModeOverride } from "../utils/deviceRouteOverride";
import type { ThemePreferencesV2 } from "../theme/themeEngine";
import {
  formatRelativeOfflineAgo,
  type DeviceUserMetaMap,
} from "../utils/deviceMetadata";
import type { SettingsMenuSection } from "./SettingsCenterView";

export interface DesktopSplitHomeProps {
  t: (key: string, params?: Record<string, string | number>) => string;
  language?: string;
  theme: "dark" | "light";
  onToggleTheme: () => void;
  themePrefs: ThemePreferencesV2;
  deviceMetaMap: DeviceUserMetaMap;
  onSetDeviceRemark: (deviceId: string, remark: string) => void;
  onToggleDeviceFavorite: (deviceId: string) => void;
  onOpenChangelog?: () => void;
  announcementsButton: ReactNode;
  onStartControlWithRecording?: (hostId: string, target: RemoteTargetSummary) => void;
  displayVersion: string;
  activeSection:
    | "devices"
    | "wall"
    | "stage"
    | "apps"
    | "transfer"
    | "settings"
    | "terminal"
    | "assist";
  onChangeSection: (sec: "devices" | "wall" | "stage" | "transfer" | "terminal") => void;
  transferSubView?: ReactNode;
  account: AccountSessionView | null;
  privateCloud: PrivateCloudStatusView | null;
  hosts: ConnectedHostView[];
  cloudNodes: MeshNodeSummary[];
  cloudNodesLoading?: boolean;
  discovered: DiscoveredPeer[];
  bookmarks: SavedHostBookmark[];
  thumbnails: Record<string, string>;
  agentHostStatus: AgentHostStatusView | null;
  desktopPermissions?: DesktopPermissionStatus | null;
  onRequestCapturePerm?: () => void;
  onOpenA11yWizard?: () => void;
  wallCount: number;
  wallPinnedItems: PersistedWallItem[];
  searchQuery: string;
  setSearchQuery: (q: string) => void;
  scanning: boolean;
  connecting: boolean;
  onScanLan: () => void;
  onRefreshSync: () => void;
  onOpenAddModal: () => void;
  onOpenAuthModal: (mode: "qr" | "login" | "register" | "private") => void;
  onOpenSettings: (
    section?: SettingsMenuSection | "announcements",
    opts?: { toggleIfActive?: boolean }
  ) => void;
  onOpenFeedback: () => void;
  onSaveDeviceName?: (deviceName: string | null) => void;
  onSignOut?: () => void;
  onEnterVmControl: (hostId: string, target: RemoteTargetSummary, viewOnly?: boolean) => void;
  onEnterCloudTarget: (
    node: MeshNodeSummary,
    targetId: string,
    dest: "window" | "transfer" | "terminal",
    viewOnly?: boolean
  ) => void;
  onToggleWallPin: (item: {
    hostId: string;
    targetId: string;
    label: string;
    platform: string;
    nodeKind?: RemoteNodeKind;
    savedAddr?: string | null;
  }) => void;
  onOpenTransferForTarget: (hostId: string, targetId: string) => void;
  onOpenTerminalForTarget: (hostId: string, targetId: string) => void;
  onConnectCloudNode: (node: MeshNodeSummary, targetId?: string, viewOnly?: boolean) => void;
  onConnectAddr: (
    label: string,
    addr: string,
    requiresPin: boolean,
    savedPin?: string | null
  ) => void;
  onConnectAssistInput: (partnerIdOrAddr: string, verifyCode: string) => void;
  onControlTarget: (
    hostId: string,
    targetId: string,
    action: "start" | "stop" | "clone" | "blackout_on" | "blackout_off"
  ) => void;
  onRefreshHostTargets: (hostId: string) => void;
  onDisconnectHost: (hostId: string) => void;
  onToggleLocalHosting: (enable: boolean) => void;
  onDisconnectAllControllers: () => void;
  onUpdateHostPreferences?: (opts: {
    rememberHostingState?: boolean;
    launchAtLogin?: boolean;
    closeToTray?: boolean;
    silentAutostart?: boolean;
    lanOnlyMode?: boolean;
    guardBannerMode?: string;
  }) => void;
  onShowToast: (msg: string) => void;
  pendingConnect?: {
    label: string;
    subtitle?: string;
    hostId?: string;
    dest: "window" | "wall" | "transfer" | "terminal" | "none";
  } | null;
  onCancelPendingConnect?: () => void;
  onRemoveBookmark?: (hostId: string, addr: string, label: string) => void;
  onRemoveCloudDevice?: (deviceId: string, lanAddrs: string[], displayName: string) => void;
  localAvatar?: string;
  onOpenAvatarPicker?: () => void;
  hasWirelessSecondDisplayTarget?: boolean;
  onOpenWirelessSecondDisplay?: (preferredHostId?: string) => void;
  onOpenPortMapping?: (deviceId?: string) => void;
  portMappingActiveCountByDevice?: Record<string, number>;
  portMappingTotalActiveCount?: number;
  effectiveSelfHostedRelayId?: string | null;
  selectedOfficialNodeId?: string | null;
  onWakeSuccess?: (deviceId: string) => void;
  onReconnectWithRouteMode?: (deviceId: string, nextMode: DeviceRouteModeOverride) => void;
  /** Host currently shown in the inline terminal section (highlights its sidebar device cell). */
  terminalHostId?: string | null;
  terminalTargetId?: string | null;
}

type SidebarItem = WorkbenchDeviceItem;

function detectPlatformKind(
  osPlatform: string,
  nodeKind?: string | null,
  isVm = false,
  displayName = ""
): WorkbenchPlatformKind {
  if (isVm || nodeKind === "kuku_vm_instance") return "vm";
  const p = `${osPlatform} ${displayName}`.toLowerCase();
  if (p.includes("kuku web") || p.includes("(edge)") || p.includes("(chrome)") || p.includes("(safari)")) {
    return "web";
  }
  if (p.includes("iphone") || p.includes("ipad") || p.includes("ios")) {
    return "ios";
  }
  if (
    nodeKind === "harmony_os_mobile" ||
    nodeKind === "harmony_os_desktop" ||
    p.includes("harmony") ||
    p.includes("ohos")
  ) {
    return "harmony";
  }
  if (nodeKind === "windows_desktop" || p.includes("win")) return "windows";
  if (nodeKind === "mac_os_desktop" || p.includes("mac") || p.includes("darwin")) return "macos";
  if (nodeKind === "linux_desktop" || nodeKind === "linux_server" || p.includes("linux"))
    return "linux";
  return "android";
}

function isVmEntry(targets: RemoteTargetSummary[], nodeKind?: string | null): boolean {
  if (nodeKind === "kuku_vm_instance") return true;
  return targets.some(
    (tg) =>
      tg.capabilities.node_kind === "kuku_vm_instance" ||
      Boolean(tg.capabilities.android?.supports_vm_lifecycle)
  );
}

function formatDurationShort(connectedAtMs: number, nowMs: number): string {
  const secs = Math.max(0, Math.floor((nowMs - connectedAtMs) / 1000));
  const mm = String(Math.floor(secs / 60)).padStart(2, "0");
  const ss = String(secs % 60).padStart(2, "0");
  return `${mm}:${ss}`;
}

export function DesktopSplitHome(props: DesktopSplitHomeProps) {
  const {
    t,
    language = "zh-CN",
    themePrefs,
    deviceMetaMap,
    onSetDeviceRemark,
    onToggleDeviceFavorite,
    onOpenChangelog,
    onStartControlWithRecording,
    displayVersion,
    activeSection,
    onChangeSection,
    transferSubView,
    account,
    privateCloud,
    hosts,
    cloudNodes,
    cloudNodesLoading = false,
    discovered,
    bookmarks,
    thumbnails,
    agentHostStatus,
    desktopPermissions = null,
    onRequestCapturePerm,
    onOpenA11yWizard,
    wallPinnedItems,
    searchQuery,
    setSearchQuery,
    connecting,
    onRefreshSync,
    onOpenAddModal,
    onOpenAuthModal,
    onOpenSettings,
    onOpenFeedback,
    onEnterVmControl,
    onEnterCloudTarget,
    onToggleWallPin,
    onOpenTransferForTarget,
    onOpenTerminalForTarget,
    onConnectCloudNode,
    onConnectAssistInput,
    onControlTarget,
    onRefreshHostTargets,
    onDisconnectHost,
    onDisconnectAllControllers,
    onShowToast,
    pendingConnect = null,
    onCancelPendingConnect,
    onRemoveCloudDevice,
    hasWirelessSecondDisplayTarget = false,
    onOpenWirelessSecondDisplay,
    onOpenPortMapping,
    portMappingActiveCountByDevice,
    portMappingTotalActiveCount = 0,
    effectiveSelfHostedRelayId = null,
    selectedOfficialNodeId = null,
    onWakeSuccess,
    onReconnectWithRouteMode,
    terminalHostId = null,
    terminalTargetId = null,
  } = props;

  const [paneMode, setPaneMode] = useState<"device" | "manager" | "assist" | "toolbox">("device");
  const [mgrRemarkModal, setMgrRemarkModal] = useState<{
    deviceId: string;
    rawTitle: string;
    draft: string;
  } | null>(null);
  const [deleteConfirmTarget, setDeleteConfirmTarget] = useState<{
    deviceId: string;
    lanAddrs: string[];
    displayName: string;
  } | null>(null);
  const [deviceLayout, setDeviceLayout] = useState<"list" | "cards">("list");
  const [connectionSide, setConnectionSide] = useState("send");
  const [selectedItemKey, setSelectedItemKey] = useState<string | null>(null);
  const [collapsedSec, setCollapsedSec] = useState<Record<string, boolean>>({});
  const [groupModalOpen, setGroupModalOpen] = useState(false);
  const {
    groups: customGroups,
    createGroup,
    renameGroup,
    deleteGroup,
    toggleDeviceInGroup,
    isDeviceInGroup,
  } = useCustomDeviceGroups();
  const [moreMenuOpen, setMoreMenuOpen] = useState(false);
  const [macPermDismissed, setMacPermDismissed] = useState(false);
  const [partnerIdInput, setPartnerIdInput] = useState("");
  const [partnerCodeInput, setPartnerCodeInput] = useState("");
  const [remoteApps, setRemoteApps] = useState<RemoteAppEntry[]>([]);
  const [loadingApps, setLoadingApps] = useState(false);
  const [apkInstalling, setApkInstalling] = useState(false);
  const [wakingDeviceId, setWakingDeviceId] = useState<string | null>(null);
  const apkPickerRef = useRef<HTMLInputElement | null>(null);
  const moreMenuRef = useRef<HTMLDivElement | null>(null);
  const [nowTickMs, setNowTickMs] = useState(() => Date.now());

  useEffect(() => {
    if (!moreMenuOpen) return;
    const onPointerDown = (ev: PointerEvent) => {
      const target = ev.target as Node | null;
      if (moreMenuOpen && moreMenuRef.current && target && !moreMenuRef.current.contains(target)) {
        setMoreMenuOpen(false);
      }
    };
    window.addEventListener("pointerdown", onPointerDown, true);
    return () => window.removeEventListener("pointerdown", onPointerDown, true);
  }, [moreMenuOpen]);

  useEffect(() => {
    const intervalMs = (agentHostStatus?.active_controllers?.length ?? 0) > 0 ? 1000 : 30_000;
    const id = window.setInterval(() => setNowTickMs(Date.now()), intervalMs);
    return () => window.clearInterval(id);
  }, [agentHostStatus?.active_controllers?.length]);

  const selfDeviceId =
    agentHostStatus?.host_id || account?.device_id || privateCloud?.device_id || "";
  const q = searchQuery.trim().toLowerCase();

  const cloudNodeMap = useMemo(
    () => new Map(cloudNodes.map((n) => [n.device_id, n])),
    [cloudNodes]
  );

  const resolveRemovableDevice = useCallback(
    (item: WorkbenchDeviceItem): { deviceId: string; lanAddrs: string[]; displayName: string } | null => {
      if (!onRemoveCloudDevice) return null;
      if (item.kind === "cloud") {
        return {
          deviceId: item.node.device_id,
          lanAddrs: item.node.lan_addrs ?? [],
          displayName: item.platformKind === "vm" ? item.node.display_name : item.displayTitle,
        };
      }
      const matched = cloudNodeMap.get(item.host.host_id);
      if (matched) {
        return {
          deviceId: item.host.host_id,
          lanAddrs: matched.lan_addrs?.length ? matched.lan_addrs : [item.host.addr],
          displayName: item.platformKind === "vm" ? item.host.host_name : item.displayTitle,
        };
      }
      return null;
    },
    [cloudNodeMap, onRemoveCloudDevice]
  );

  const sidebarItems = useMemo<SidebarItem[]>(() => {
    const out: SidebarItem[] = [];
    const liveHosts = hosts.filter(
      (h) => h.connected && (!selfDeviceId || h.host_id !== selfDeviceId)
    );
    const connectedIds = new Set(liveHosts.map((h) => h.host_id));

    for (const h of liveHosts) {
      const vmHost = isVmEntry(h.targets);
      if (vmHost) {
        for (const tg of h.targets) {
          const devId = `${h.host_id}:${tg.id}`;
          const meta = deviceMetaMap[devId] ?? deviceMetaMap[h.host_id];
          const rawTitle = tg.name || h.host_name;
          out.push({
            key: `dev:${h.host_id}:${tg.id}`,
            deviceId: devId,
            group: "vm",
            kind: "connected",
            host: h,
            target: tg,
            platformKind: "vm",
            rawTitle,
            displayTitle: meta?.remark || rawTitle,
            remark: meta?.remark,
            favorite: Boolean(meta?.favorite),
            online: tg.status === "running" || tg.status === "online",
            controlledBySelf: true,
          });
        }
      } else {
        const primary: RemoteTargetSummary = h.targets[0] ?? {
          id: "display-0",
          name: h.host_name,
          status: "online",
          resolution: [1920, 1080] as [number, number],
          refresh_rate: 60,
          android_api: null,
          capabilities: {
            node_kind: "windows_desktop",
            media: {
              codecs: ["h264"],
              supports_yuv444: false,
              supports_audio_capture: false,
              max_refresh_rate: 60,
            },
            input: {
              multitouch_slots: 0,
              hid_keyboard: true,
              gamepad: true,
              relative_mouse: true,
              cursor_shape_sync: true,
            },
            transfer: {
              clipboard_sync: true,
              chunked_file_transfer: true,
            },
            android: null,
            desktop: {
              monitor_count: 1,
              supports_session_lock: true,
              supports_uac_elevation: false,
            },
          },
        };
        const meta = deviceMetaMap[h.host_id];
        out.push({
          key: `dev:${h.host_id}:primary`,
          deviceId: h.host_id,
          group: "my",
          kind: "connected",
          host: h,
          target: primary,
          platformKind: detectPlatformKind(
            h.host_platform,
            primary.capabilities.node_kind,
            false,
            h.host_name
          ),
          rawTitle: h.host_name,
          displayTitle: meta?.remark || h.host_name,
          remark: meta?.remark,
          favorite: Boolean(meta?.favorite),
          online: true,
          controlledBySelf: true,
        });
      }
    }

    for (const n of cloudNodes) {
      if (
        connectedIds.has(n.device_id) ||
        (selfDeviceId && n.device_id === selfDeviceId) ||
        n.device_id === account?.device_id
      ) {
        continue;
      }
      const vmHost = isVmEntry(n.targets, n.node_kind);
      if (vmHost && n.targets.length > 0) {
        for (const tg of n.targets) {
          const devId = `${n.device_id}:${tg.id}`;
          const meta = deviceMetaMap[devId] ?? deviceMetaMap[n.device_id];
          const rawTitle = tg.name || n.display_name;
          out.push({
            key: `dev:${n.device_id}:${tg.id}`,
            deviceId: devId,
            group: "vm",
            kind: "cloud",
            node: n,
            target: tg,
            platformKind: "vm",
            rawTitle,
            displayTitle: meta?.remark || rawTitle,
            remark: meta?.remark,
            favorite: Boolean(meta?.favorite),
            online: n.online && (tg.status === "running" || tg.status === "online"),
            hostDisabled: false,
            lastSeenMs: n.last_seen_ms,
          });
        }
      } else {
        const pKind = detectPlatformKind(n.os_platform, n.node_kind, vmHost, n.display_name);
        const meta = deviceMetaMap[n.device_id];
        out.push({
          key: `dev:${n.device_id}:primary`,
          deviceId: n.device_id,
          group: vmHost ? "vm" : "my",
          kind: "cloud",
          node: n,
          target: n.targets[0] ?? null,
          platformKind: pKind,
          rawTitle: n.display_name,
          displayTitle: meta?.remark || n.display_name,
          remark: meta?.remark,
          favorite: Boolean(meta?.favorite),
          online: n.online,
          hostDisabled: n.online && n.krp_port <= 0 && pKind !== "vm",
          lastSeenMs: n.last_seen_ms,
        });
      }
    }

    return out;
  }, [hosts, cloudNodes, selfDeviceId, account?.device_id, deviceMetaMap]);

  const filteredItems = useMemo(
    () =>
      sidebarItems.filter((item) => {
        if (!q) return true;
        const ipTxt =
          item.kind === "connected"
            ? item.host.addr
            : item.node.lan_addrs.join(" ");
        return (
          item.displayTitle.toLowerCase().includes(q) ||
          item.rawTitle.toLowerCase().includes(q) ||
          ipTxt.toLowerCase().includes(q)
        );
      }),
    [sidebarItems, q]
  );

  const myDevices = filteredItems.filter((i) => i.group === "my");
  const vmDevices = filteredItems.filter((i) => i.group === "vm");

  const assignableDevices = useMemo<AssignableDeviceSummary[]>(() => {
    const seen = new Set<string>();
    const list: AssignableDeviceSummary[] = [];
    for (const item of sidebarItems) {
      const id = item.kind === "connected" ? item.host.host_id : item.node.device_id;
      if (!seen.has(id)) {
        seen.add(id);
        list.push({ id, name: item.displayTitle });
      }
    }
    return list;
  }, [sidebarItems]);

  // Auto-select first available device so NowDevice is immediately populated,
  // while keeping the same device selected when its key transitions across connect/disconnect.
  useEffect(() => {
    if (sidebarItems.length === 0) {
      setSelectedItemKey(null);
      return;
    }
    if (selectedItemKey && sidebarItems.some((i) => i.key === selectedItemKey)) {
      return;
    }
    if (selectedItemKey?.startsWith("dev:")) {
      const rest = selectedItemKey.slice(4);
      const sepIdx = rest.lastIndexOf(":");
      const devId = sepIdx > 0 ? rest.slice(0, sepIdx) : rest;
      const sameDev = sidebarItems.find((i) => i.key.startsWith(`dev:${devId}:`));
      if (sameDev) {
        setSelectedItemKey(sameDev.key);
        return;
      }
    }
    const preferred = sidebarItems.find((i) => i.group === "my") ?? sidebarItems[0];
    setSelectedItemKey(preferred.key);
  }, [sidebarItems, selectedItemKey]);

  const selectedItem = useMemo(
    () => sidebarItems.find((i) => i.key === selectedItemKey) ?? sidebarItems[0] ?? null,
    [sidebarItems, selectedItemKey]
  );

  // In the inline terminal section, highlight the device whose shell is open instead of a rail link.
  const isTerminalFocus = (item: SidebarItem): boolean => {
    if (activeSection !== "terminal" || !terminalHostId) return false;
    if (item.platformKind === "vm" && item.deviceId.includes(":")) {
      return item.deviceId === `${terminalHostId}:${terminalTargetId ?? ""}`;
    }
    return item.deviceId === terminalHostId;
  };

  const selectedAndroidCapable = Boolean(
    selectedItem &&
      (selectedItem.platformKind === "vm" || selectedItem.platformKind === "android")
  );

  // Load Quick Launch apps automatically when a connected Android / KuKuVM target is selected
  useEffect(() => {
    if (
      !selectedItem ||
      selectedItem.kind !== "connected" ||
      !selectedAndroidCapable ||
      !selectedItem.online
    ) {
      setRemoteApps([]);
      return;
    }
    let cancelled = false;
    setLoadingApps(true);
    void remoteApi
      .listRemoteApps(selectedItem.host.host_id, selectedItem.target.id)
      .then((list) => {
        if (!cancelled) setRemoteApps(list.slice(0, 16));
      })
      .catch(() => {
        if (!cancelled) setRemoteApps([]);
      })
      .finally(() => {
        if (!cancelled) setLoadingApps(false);
      });
    return () => {
      cancelled = true;
    };
  }, [
    selectedItem?.key,
    selectedItem?.kind,
    selectedItem?.online,
    selectedAndroidCapable,
  ]);

  const unconnectedDiscovered = useMemo(() => {
    const connIds = new Set(hosts.filter((h) => h.connected).map((h) => h.host_id));
    return discovered.filter(
      (p) => (!selfDeviceId || p.beacon.host_id !== selfDeviceId) && !connIds.has(p.beacon.host_id)
    );
  }, [discovered, hosts, selfDeviceId]);

  const unconnectedBookmarks = useMemo(() => {
    const connIds = new Set(hosts.filter((h) => h.connected).map((h) => h.host_id));
    const cloudIds = new Set(cloudNodes.map((n) => n.device_id));
    return dedupeBookmarks(bookmarks)
      .filter(
        (bm) =>
          (!selfDeviceId || bm.host_id !== selfDeviceId) &&
          !connIds.has(bm.host_id) &&
          !cloudIds.has(bm.host_id)
      )
      .sort((a, b) => (b.updated_at_ms ?? 0) - (a.updated_at_ms ?? 0));
  }, [bookmarks, hosts, cloudNodes, selfDeviceId]);

  const filteredBookmarks = useMemo(
    () =>
      unconnectedBookmarks.filter((bm) => {
        if (!q) return true;
        const remark = deviceMetaMap[bm.host_id]?.remark ?? "";
        const formatted = formatBookmarkAddressLabel(bm);
        return (
          remark.toLowerCase().includes(q) ||
          bm.host_name.toLowerCase().includes(q) ||
          bm.addr.toLowerCase().includes(q) ||
          (bm.peer_code ?? "").toLowerCase().includes(q) ||
          formatted.toLowerCase().includes(q)
        );
      }),
    [unconnectedBookmarks, q, deviceMetaMap]
  );

  const connectSavedBookmark = useCallback(
    (bm: SavedHostBookmark) => {
      const displayName = deviceMetaMap[bm.host_id]?.remark?.trim() || bm.host_name;
      const peerCode = extractBookmarkPeerCode(bm);
      if (peerCode && (bm.addr.startsWith("peer:") || !bm.addr.trim())) {
        onConnectAssistInput(peerCode, bm.security_pin ?? "");
        return;
      }
      props.onConnectAddr(displayName, bm.addr, false, bm.security_pin);
    },
    [deviceMetaMap, onConnectAssistInput, props]
  );

  const handlePrimaryEnter = (
    item: SidebarItem,
    viewOnly = false,
    preferredTarget?: RemoteTargetSummary
  ) => {
    if (item.kind === "connected") {
      const chosenTarget = preferredTarget ?? item.target;
      if (
        item.platformKind === "vm" &&
        !item.online &&
        chosenTarget.capabilities.android?.supports_vm_lifecycle
      ) {
        onControlTarget(item.host.host_id, chosenTarget.id, "start");
        return;
      }
      if (
        chosenTarget.capabilities.node_kind === "linux_server" ||
        chosenTarget.resolution[0] === 0
      ) {
        onOpenTerminalForTarget(item.host.host_id, chosenTarget.id);
        return;
      }
      onEnterVmControl(item.host.host_id, chosenTarget, viewOnly);
      return;
    }
    if (!item.online || item.hostDisabled || connecting) return;
    if (item.node.node_kind === "linux_server") {
      onEnterCloudTarget(
        item.node,
        preferredTarget?.id ?? item.target?.id ?? "primary",
        "terminal",
        false
      );
      return;
    }
    const cloudTargetId = preferredTarget?.id ?? item.target?.id;
    if (cloudTargetId) {
      onEnterCloudTarget(item.node, cloudTargetId, "window", viewOnly);
    } else {
      onConnectCloudNode(item.node, undefined, viewOnly);
    }
  };

  const handleInstallApkQuick = () => {
    if (!selectedItem || selectedItem.kind !== "connected" || apkInstalling) return;
    apkPickerRef.current?.click();
  };

  const handlePickedApkFile = async (file: File) => {
    if (!selectedItem || selectedItem.kind !== "connected" || apkInstalling) return;
    try {
      setApkInstalling(true);
      const staged = await remoteApi.stageLocalPackageFile(file);
      const outcome = await remoteApi.installLocalPackageToRemote(
        selectedItem.host.host_id,
        selectedItem.target.id,
        staged,
        true
      );
      onShowToast(
        outcome.instant_dedup_hit
          ? t("drawer.installDedupHit", { pkg: outcome.package_name ?? "APK" })
          : t("drawer.installSuccess", {
              pkg: outcome.package_name ?? "APK",
              detail: outcome.detail,
            })
      );
      const list = await remoteApi
        .listRemoteApps(selectedItem.host.host_id, selectedItem.target.id)
        .catch(() => []);
      setRemoteApps(list.slice(0, 16));
    } catch (e) {
      onShowToast(String(e));
    } finally {
      setApkInstalling(false);
    }
  };

  const userTitle = account?.signed_in
    ? account.display_name || account.email || "KuKu"
    : privateCloud?.enabled
    ? t("hosts.privateCloudHeaderLabel")
    : t("app.signInBtn");

  const connectForm = <HostForm t={t} peerId={partnerIdInput} changeId={setPartnerIdInput}
    code={partnerCodeInput} changeCode={setPartnerCodeInput} busy={connecting} connect={onConnectAssistInput} />;

  return (
    <div className="ku-workspace">
      <input
        ref={apkPickerRef}
        type="file"
        accept=".apk,.apks"
        style={{ display: "none" }}
        onChange={(e) => {
          const f = e.target.files?.[0];
          e.target.value = "";
          if (f) void handlePickedApkFile(f);
        }}
      />
      <WorkspaceRail model={props} pane={paneMode} setPane={setPaneMode} userTitle={userTitle}>
        {!(activeSection === "devices" && paneMode === "manager") && (sidebarItems.length > 0 || customGroups.length > 0 || unconnectedBookmarks.length > 0) && <>
          <div className="mx-4 my-1"><Separator /></div>
          <div className="relative mx-4 mt-4 mb-2">
            <Search className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground" />
            <Input type="search" className="h-8 bg-background pl-8 text-[13px]" value={searchQuery}
              onChange={e => setSearchQuery(e.target.value)} aria-label={t("proHome.sidebarSearch")}
              placeholder={t("proHome.sidebarSearch")} />
          </div>
          {q && !filteredItems.length && !filteredBookmarks.length && <p role="status" className="px-5 py-3 text-sm text-muted-foreground">{t("desk.noMatches")}</p>}
          <div className="kr-pro-sidebar-list">
            {/* Group 1: My Devices */}
            <div className="kr-pro-sec">
              <div className="kr-pro-sec-header">
                <Button variant="ghost"
                  type="button"
                  className="kr-pro-sec-toggle"
                  onClick={() =>
                    setCollapsedSec((p) => ({ ...p, my: !p.my }))
                  }
                >
                  <span>{collapsedSec.my ? "▸" : "▾"}</span>
                  <span>
                    {t("proHome.sectionMyDevices")} ({myDevices.length})
                  </span>
                </Button>
                <div style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
                  <Button variant="ghost"
                    type="button"
                    className="kr-pro-sec-plus"
                    title={t("mobile.groupModalTitle")}
                    onClick={() => setGroupModalOpen(true)}
                  >
                    <GroupFolderIcon size={13} />
                  </Button>
                  <Button variant="ghost"
                    type="button"
                    className="kr-pro-sec-plus"
                    title={t("mobile.addDeviceBtn")}
                    onClick={onOpenAddModal}
                  >
                    <Plus className="size-3.5" />
                  </Button>
                </div>
              </div>

              {customGroups.map((grp) => {
                const grpItems = filteredItems.filter((item) => {
                  const devId = item.kind === "connected" ? item.host.host_id : item.node.device_id;
                  return isDeviceInGroup(devId, grp.id);
                });
                const secKey = `custom_${grp.id}`;
                return (
                  <div key={grp.id} style={{ marginBottom: 4 }}>
                    <Button variant="ghost"
                      type="button"
                      className="kr-pro-sec-toggle"
                      style={{ padding: "4px 8px", width: "100%" }}
                      onClick={() => setCollapsedSec((p) => ({ ...p, [secKey]: !p[secKey] }))}
                    >
                      <span>{collapsedSec[secKey] ? "▸" : "▾"}</span>
                      <span>
                        {grp.name} ({grpItems.length})
                      </span>
                    </Button>
                    {!collapsedSec[secKey] &&
                      grpItems.map((item) => {
                        const selected =
                          (activeSection === "devices" &&
                            paneMode === "device" &&
                            selectedItem?.key === item.key) ||
                          isTerminalFocus(item);
                        return (
                          <Button variant="ghost"
                            key={`${grp.id}:${item.key}`}
                            type="button"
                            aria-current={selected ? "true" : undefined} className={`kr-pro-dev-cell${selected ? " selected" : ""}`}
                            onClick={() => {
                              onChangeSection("devices");
                              setPaneMode("device");
                              setSelectedItemKey(item.key);
                            }}
                            onContextMenu={(e) => {
                              e.preventDefault();
                              setMgrRemarkModal({
                                deviceId: item.deviceId,
                                rawTitle: item.rawTitle,
                                draft: item.remark ?? "",
                              });
                            }}
                            onDoubleClick={() => handlePrimaryEnter(item, false)}
                          >
                            <DeviceBadge marker={markerForDevice(item)} size={30} />
                            <div className="kr-pro-dev-cell-meta">
                              <div className="kr-pro-dev-cell-name">{item.displayTitle}</div>
                            </div>
                          </Button>
                        );
                      })}
                  </div>
                );
              })}

              {!collapsedSec.my &&
                cloudNodesLoading &&
                myDevices.length === 0 && (
                  <div
                    style={{
                      padding: "10px 12px",
                      fontSize: 12,
                      color: "var(--text-secondary)",
                    }}
                  >
                    {t("drawer.loadingApps")}
                  </div>
                )}

              {!collapsedSec.my &&
                myDevices.map((item) => {
                  const selected =
                    (activeSection === "devices" &&
                      paneMode === "device" &&
                      selectedItem?.key === item.key) ||
                    isTerminalFocus(item);
                  const isControlledSelf = item.kind === "connected" && item.controlledBySelf;
                  const offlineAgo = !item.online
                    ? formatRelativeOfflineAgo(item.lastSeenMs, nowTickMs, t)
                    : "";
                  return (
                    <Button variant="ghost"
                      key={item.key}
                      type="button"
                      aria-current={selected ? "true" : undefined} className={`kr-pro-dev-cell${selected ? " selected" : ""}${
                        isControlledSelf ? " controlled" : ""
                      }`}
                      onClick={() => {
                        onChangeSection("devices");
                        setPaneMode("device");
                        setSelectedItemKey(item.key);
                      }}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        setMgrRemarkModal({
                          deviceId: item.deviceId,
                          rawTitle: item.rawTitle,
                          draft: item.remark ?? "",
                        });
                      }}
                      onDoubleClick={() => handlePrimaryEnter(item, false)}
                    >
                      <DeviceBadge marker={markerForDevice(item)} size={32} />
                      <div className="kr-pro-dev-cell-meta">
                        <div
                          className="kr-pro-dev-cell-name"
                          style={{ display: "flex", alignItems: "center", gap: 4 }}
                        >
                          <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                            {item.displayTitle}
                          </span>
                          {item.favorite && (
                            <span style={{ color: "#f59e0b", fontSize: 11, flexShrink: 0 }}>★</span>
                          )}
                        </div>
                        <div className="kr-pro-dev-cell-sub">
                          <span
                            className={`kr-pro-state-dot ${
                              isControlledSelf
                                ? "controlled"
                                : item.online
                                ? "online"
                                : "offline"
                            }`}
                          />
                          <span>
                            {isControlledSelf
                              ? `${t("proHome.statusOnline")} · ${t("bento.deviceConnectedTag")}`
                              : item.kind === "cloud" && item.hostDisabled
                              ? t("proHome.statusNoHost")
                              : item.online
                              ? t("proHome.statusOnline")
                              : offlineAgo
                              ? `${t("proHome.statusOffline")} · ${offlineAgo}`
                              : t("proHome.statusOffline")}
                          </span>
                          {item.kind === "connected" && (() => {
                            const chip = resolveHostTransportSummary(t, item.host, {
                              compact: true,
                            });
                            return (
                              <span
                                className={`kr-pro-transport-chip ${chip.tone}`}
                                style={{ height: 16, fontSize: 10, padding: "0 5px", marginLeft: 4 }}
                              >
                                {chip.shortLabel}
                              </span>
                            );
                          })()}
                        </div>
                      </div>
                    </Button>
                  );
                })}
            </div>

            {/* Group 2: Virtual Devices (KuKuVM) */}
            {vmDevices.length > 0 && (
              <div className="kr-pro-sec">
                <div className="kr-pro-sec-header">
                  <Button variant="ghost"
                    type="button"
                    className="kr-pro-sec-toggle"
                    onClick={() =>
                      setCollapsedSec((p) => ({ ...p, vm: !p.vm }))
                    }
                  >
                    <span>{collapsedSec.vm ? "▸" : "▾"}</span>
                    <span>
                      {t("proHome.sectionVmDevices")} ({vmDevices.length})
                    </span>
                  </Button>
                </div>

                {!collapsedSec.vm &&
                  vmDevices.map((item) => {
                    const selected =
                      (activeSection === "devices" &&
                        paneMode === "device" &&
                        selectedItem?.key === item.key) ||
                      isTerminalFocus(item);
                    return (
                      <Button variant="ghost"
                        key={item.key}
                        type="button"
                        aria-current={selected ? "true" : undefined} className={`kr-pro-dev-cell${selected ? " selected" : ""}`}
                        onClick={() => {
                          onChangeSection("devices");
                          setPaneMode("device");
                          setSelectedItemKey(item.key);
                        }}
                        onContextMenu={(e) => {
                          e.preventDefault();
                          setMgrRemarkModal({
                            deviceId: item.deviceId,
                            rawTitle: item.rawTitle,
                            draft: item.remark ?? "",
                          });
                        }}
                        onDoubleClick={() => handlePrimaryEnter(item, false)}
                      >
                        <DeviceBadge marker="vm" size={32} />
                        <div className="kr-pro-dev-cell-meta">
                          <div className="kr-pro-dev-cell-name">{item.displayTitle}</div>
                          <div className="kr-pro-dev-cell-sub">
                            <span
                              className={`kr-pro-state-dot ${item.online ? "online" : "offline"}`}
                            />
                            <span>
                              {item.online
                                ? t("proHome.statusOnline")
                                : t("proHome.statusOffline")}
                            </span>
                            {item.kind === "connected" && (() => {
                              const chip = resolveHostTransportSummary(t, item.host, {
                                compact: true,
                              });
                              return (
                                <span
                                  className={`kr-pro-transport-chip ${chip.tone}`}
                                  style={{ height: 16, fontSize: 10, padding: "0 5px", marginLeft: 4 }}
                                >
                                  {chip.shortLabel}
                                </span>
                              );
                            })()}
                          </div>
                        </div>
                      </Button>
                    );
                  })}
              </div>
            )}

            {/* Group 3: Recent / Saved Bookmarks (Peer ID & direct saved hosts not in cloudNodes) */}
            {filteredBookmarks.length > 0 && (
              <div className="kr-pro-sec">
                <div className="kr-pro-sec-header">
                  <Button variant="ghost"
                    type="button"
                    className="kr-pro-sec-toggle"
                    onClick={() =>
                      setCollapsedSec((p) => ({ ...p, saved: !p.saved }))
                    }
                  >
                    <span>{collapsedSec.saved ? "▸" : "▾"}</span>
                    <span>
                      {t("hosts.recentSavedTitle")} ({filteredBookmarks.length})
                    </span>
                  </Button>
                </div>

                {!collapsedSec.saved &&
                  filteredBookmarks.map((bm) => {
                    const displayBmName =
                      deviceMetaMap[bm.host_id]?.remark?.trim() || bm.host_name;
                    const addrLabel = formatBookmarkAddressLabel(bm);
                    return (
                      <Button variant="ghost"
                        key={`bm:${bm.host_id}:${bm.addr}`}
                        type="button"
                        className="kr-pro-dev-cell"
                        disabled={connecting}
                        onClick={() => connectSavedBookmark(bm)}
                      >
                        <DeviceBadge marker="unknown" size={32} />
                        <div className="kr-pro-dev-cell-meta">
                          <div className="kr-pro-dev-cell-name">{displayBmName}</div>
                          <div className="kr-pro-dev-cell-sub">
                            <span className="truncate">{addrLabel}</span>
                          </div>
                        </div>
                      </Button>
                    );
                  })}
              </div>
            )}

          </div>
        </>}
      </WorkspaceRail>
      <div className="ku-canvas">
        <WorkspaceHeader model={props} pane={paneMode}
          showAdd={activeSection === "devices" && paneMode === "device"}
          showRefresh={activeSection === "devices" && (paneMode === "device" || paneMode === "manager")} />
        <div className="kr-pro-split-body">
          {(activeSection === "wall" || activeSection === "settings") && transferSubView ? transferSubView :
        <main className="kr-pro-content kr-scroll">
          {(() => {
            const macScreenGranted = Boolean(
              desktopPermissions?.screen_capture_granted ||
                agentHostStatus?.screen_capture_granted
            );
            const macInputGranted = Boolean(
              desktopPermissions?.input_control_granted ||
                agentHostStatus?.input_control_granted
            );
            if (
              desktopPermissions?.platform !== "macos" ||
              !desktopPermissions.supported ||
              (macScreenGranted && macInputGranted) ||
              macPermDismissed ||
              activeSection === "transfer" ||
              activeSection === "apps" ||
              activeSection === "terminal" ||
              (paneMode === "assist" && connectionSide === "receive")
            ) {
              return null;
            }
            const titleKey =
              !macScreenGranted && !macInputGranted
                ? "macosPerm.homeBannerBothTitle"
                : !macScreenGranted
                ? "macosPerm.homeBannerScreenTitle"
                : "macosPerm.homeBannerA11yTitle";
            const descKey =
              !macScreenGranted && !macInputGranted
                ? "macosPerm.homeBannerBothDesc"
                : !macScreenGranted
                ? "macosPerm.homeBannerScreenDesc"
                : "macosPerm.homeBannerA11yDesc";
            return (
              <div
                role="alert"
                className="mx-6 mt-3 rounded-xl border border-amber-500/40 bg-amber-500/10 px-4 py-3"
              >
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <div className="flex min-w-0 flex-1 items-start gap-2.5">
                    <ShieldAlert className="mt-0.5 size-4 shrink-0 text-amber-500" />
                    <div className="min-w-0 flex-1 space-y-1">
                      <div className="text-[13px] font-semibold">{t(titleKey)}</div>
                      <p className="text-xs leading-relaxed text-muted-foreground">{t(descKey)}</p>
                    </div>
                  </div>
                  <div className="flex flex-wrap items-center gap-2">
                    {!macInputGranted && onOpenA11yWizard && (
                      <Button type="button" size="sm" onClick={onOpenA11yWizard}>
                        {t("macosPerm.openA11yBtn")}
                      </Button>
                    )}
                    {!macScreenGranted && onRequestCapturePerm && (
                      <Button
                        type="button"
                        variant={macInputGranted ? "default" : "outline"}
                        size="sm"
                        onClick={onRequestCapturePerm}
                      >
                        {t("macosPerm.openScreenBtn")}
                      </Button>
                    )}
                    <Button
                      type="button"
                      variant="ghost"
                      size="sm"
                      onClick={() => setMacPermDismissed(true)}
                    >
                      {t("macosPerm.laterBtn")}
                    </Button>
                  </div>
                </div>
              </div>
            );
          })()}
          {(activeSection === "transfer" ||
            activeSection === "apps" ||
            activeSection === "terminal") &&
          transferSubView ? (
            transferSubView
          ) : paneMode === "manager" ? (
            <WorkbenchDeviceManagerView
              layout={deviceLayout} setLayout={setDeviceLayout}
              t={t}
              items={filteredItems}
              searchQuery={searchQuery} setSearchQuery={setSearchQuery} loading={cloudNodesLoading}
              nowMs={nowTickMs}
              onSelectAndGoHome={(key) => {
                setSelectedItemKey(key);
                setPaneMode("device");
              }}
              onPrimaryEnter={(item) => handlePrimaryEnter(item, false)}
              onOpenTransfer={(item) => {
                if (item.kind === "connected") {
                  onOpenTransferForTarget(item.host.host_id, item.target.id);
                } else if (item.online && !item.hostDisabled) {
                  onEnterCloudTarget(item.node, item.target?.id ?? "display-0", "transfer");
                }
              }}
              onOpenAddModal={onOpenAddModal}
              onOpenGroupModal={() => setGroupModalOpen(true)}
              onToggleFavorite={onToggleDeviceFavorite}
              onSetRemark={(deviceId, currentRemark, rawTitle) =>
                setMgrRemarkModal({ deviceId, rawTitle, draft: currentRemark })
              }
              canDeleteDevice={(item) => Boolean(resolveRemovableDevice(item))}
              onRequestDeleteDevice={(item) => {
                const target = resolveRemovableDevice(item);
                if (target) setDeleteConfirmTarget(target);
              }}
              wakingDeviceId={wakingDeviceId}
              onWakeDevice={(item) => {
                if (item.kind !== "cloud" || wakingDeviceId) return;
                const wolReady = isNodeWolConfigured(item.node);
                const macs = wolReady ? item.node.wol_macs ?? [] : [];
                if (!wolReady && !hasActiveDevicePowerWebhook(item.node.device_id)) {
                  onShowToast(t("hostWol.hostNotConfiguredToast"));
                  return;
                }
                setWakingDeviceId(item.deviceId);
                void dispatchWakeOnLanWithFeedback({
                  t,
                  deviceId: item.node.device_id,
                  macs,
                  broadcastAddrs: item.node.wol_broadcast_addrs ?? [],
                  onShowToast,
                  onWakeSuccess,
                })
                  .catch((e) => onShowToast(localizeRemoteError(e, t)))
                  .finally(() => setWakingDeviceId(null));
              }}
            />
          ) : paneMode === "toolbox" ? (
            <WorkbenchToolboxView
              t={t}
              selectedItem={selectedItem}
              hasSecondDisplay={hasWirelessSecondDisplayTarget}
              onOpenTerminal={() => {
                if (!selectedItem) return;
                if (selectedItem.kind === "connected") {
                  onOpenTerminalForTarget(selectedItem.host.host_id, selectedItem.target.id);
                } else if (selectedItem.online && !selectedItem.hostDisabled) {
                  onEnterCloudTarget(
                    selectedItem.node,
                    selectedItem.target?.id ?? "primary",
                    "terminal"
                  );
                }
              }}
              onOpenTransfer={() => onChangeSection("transfer")}
              onOpenWall={() => onChangeSection("wall")}
              onOpenSecondDisplay={() => onOpenWirelessSecondDisplay?.(selectedItem?.deviceId)}
              onInstallApk={() => void handleInstallApkQuick()}
              onOpenSettings={() => onOpenSettings("security")}
              onOpenPortMapping={onOpenPortMapping}
              portMappingTotalActiveCount={portMappingTotalActiveCount}
              portMappingActiveCountByDevice={portMappingActiveCountByDevice}
            />
          ) : paneMode === "assist" ? (
            <ConnectionPanel model={props} peers={unconnectedDiscovered} form={connectForm}
              side={connectionSide} changeSide={setConnectionSide} editRemark={setMgrRemarkModal} />
          ) : selectedItem ? (
            /* KuKu Pro Selected Device Detail Page (`NowDevice`: Wallpaper + Hero Card + Toolbar + Quick Launch + Controlling Card) */
            (() => {
              const thumbUrl =
                selectedItem.kind === "connected"
                  ? thumbnails[`${selectedItem.host.host_id}:${selectedItem.target.id}`]
                  : undefined;
              const resTuple =
                selectedItem.kind === "connected"
                  ? selectedItem.target.resolution
                  : selectedItem.target?.resolution ?? [1920, 1080];
              const fpsVal =
                selectedItem.kind === "connected"
                  ? selectedItem.target.refresh_rate
                  : selectedItem.target?.refresh_rate ?? 60;
              const osLabel =
                selectedItem.kind === "connected"
                  ? selectedItem.host.host_platform
                  : selectedItem.node.os_platform;
              const isVm = selectedItem.platformKind === "vm";
              const isDesktop =
                selectedItem.platformKind === "windows" ||
                selectedItem.platformKind === "macos" ||
                selectedItem.platformKind === "linux";
              const onWall =
                selectedItem.kind === "connected"
                  ? isDeviceOnScreenWall(
                      wallPinnedItems,
                      selectedItem.host.host_id,
                      selectedItem.target.id
                    )
                  : isDeviceOnScreenWall(
                      wallPinnedItems,
                      selectedItem.node.device_id,
                      selectedItem.target?.id ?? "primary"
                    );

              const toggleSelectedWallPin = () => {
                if (selectedItem.kind === "connected") {
                  onToggleWallPin({
                    hostId: selectedItem.host.host_id,
                    targetId: selectedItem.target.id,
                    label: selectedItem.displayTitle,
                    platform: selectedItem.host.host_platform,
                    nodeKind: selectedItem.target.capabilities.node_kind,
                    savedAddr: selectedItem.host.addr || null,
                  });
                } else {
                  onToggleWallPin({
                    hostId: selectedItem.node.device_id,
                    targetId: selectedItem.target?.id ?? "primary",
                    label: selectedItem.displayTitle,
                    platform: selectedItem.node.os_platform,
                    nodeKind: selectedItem.node.node_kind,
                    savedAddr: selectedItem.node.lan_addrs[0]
                      ? `${selectedItem.node.lan_addrs[0]}:${selectedItem.node.krp_port}`
                      : null,
                  });
                }
              };

              if (themePrefs.homeLayout !== "classic") {
                return (
                  <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
                    {(agentHostStatus?.active_controllers?.length ?? 0) > 0 && (
                      <div
                        style={{
                          padding: "0 24px 20px",
                          width: "100%",
                          maxWidth: 1340,
                          margin: "0 auto",
                        }}
                      >
                        <div className="kr-pro-controlling-card" style={{ width: "100%" }}>
                          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12 }}>
                            <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                              <span className="kr-pro-state-dot controlled" />
                              <span style={{ fontSize: 13.5, fontWeight: 700, color: "var(--text-strong)" }}>
                                {t("proHome.controllingBadge")} ·{" "}
                                {t("proHome.controllingCountDesc", {
                                  count: agentHostStatus!.active_controllers!.length,
                                })}
                              </span>
                              {(() => {
                                const primaryCtrl = agentHostStatus!.active_controllers![0];
                                if (!primaryCtrl) return null;
                                const chip = resolveIncomingControllerTransport(t, primaryCtrl);
                                return (
                                  <span className={`kr-pro-transport-chip ${chip.tone}`}>
                                    {chip.label}
                                  </span>
                                );
                              })()}
                            </div>
                            <Button variant="destructive" size="sm"
                              type="button"
                              className="kr-btn danger"
                              style={{ height: 30, fontSize: 12 }}
                              onClick={onDisconnectAllControllers}
                            >
                              {t("proHome.controllingDisconnectAll")}
                            </Button>
                          </div>
                        </div>
                      </div>
                    )}
                    <BentoDeviceHomeView
                      t={t}
                      language={language}
                      displayVersion={displayVersion}
                      selectedItem={selectedItem}
                      allItems={sidebarItems}
                      deviceMetaMap={deviceMetaMap}
                      thumbnails={thumbnails}
                      effectiveSelfHostedRelayId={effectiveSelfHostedRelayId}
                      selectedOfficialNodeId={selectedOfficialNodeId}
                      onWall={onWall}
                      connecting={connecting}
                      nowMs={nowTickMs}
                      remoteApps={remoteApps}
                      loadingApps={loadingApps}
                      apkInstalling={apkInstalling}
                      onSelectDevice={(key) => setSelectedItemKey(key)}
                      onJumpToDeviceManager={() => setPaneMode("manager")}
                      onPrimaryEnter={(item, viewOnly, preferredTarget) =>
                        handlePrimaryEnter(item, viewOnly, preferredTarget)
                      }
                      onEnterDisplayTarget={(item, disp, viewOnly) => {
                        const vo = viewOnly ?? false;
                        if (item.kind === "connected") {
                          if (
                            disp.capabilities.node_kind === "linux_server" ||
                            disp.resolution[0] === 0
                          ) {
                            onOpenTerminalForTarget(item.host.host_id, disp.id);
                            return;
                          }
                          onEnterVmControl(item.host.host_id, disp, vo);
                        } else if (item.online && !item.hostDisabled) {
                          if (item.node.node_kind === "linux_server") {
                            onEnterCloudTarget(item.node, disp.id, "terminal", false);
                            return;
                          }
                          onEnterCloudTarget(item.node, disp.id, "window", vo);
                        }
                      }}
                      onToggleWallPin={toggleSelectedWallPin}
                      onOpenTransfer={(item) => {
                        if (item.kind === "connected") {
                          onOpenTransferForTarget(item.host.host_id, item.target.id);
                        } else if (item.online && !item.hostDisabled) {
                          onEnterCloudTarget(
                            item.node,
                            item.target?.id ?? "display-0",
                            "transfer"
                          );
                        }
                      }}
                      onOpenTerminal={(item) => {
                        if (item.kind === "connected") {
                          onOpenTerminalForTarget(item.host.host_id, item.target.id);
                        } else if (item.online && !item.hostDisabled) {
                          onEnterCloudTarget(
                            item.node,
                            item.target?.id ?? "primary",
                            "terminal"
                          );
                        }
                      }}
                      onRefreshDevice={(item) => {
                        if (item.kind === "connected") {
                          onRefreshHostTargets(item.host.host_id);
                        } else {
                          onRefreshSync();
                        }
                      }}
                      onDisconnectHost={onDisconnectHost}
                      onControlTarget={onControlTarget}
                      onInstallApkQuick={() => void handleInstallApkQuick()}
                      onLaunchAndroidApp={(hostId, target, pkg) => {
                        void remoteApi
                          .launchRemoteApp(hostId, target.id, pkg, true, null)
                          .then(() => onEnterVmControl(hostId, target, false))
                          .catch((e) => onShowToast(String(e)));
                      }}
                      onOpenWirelessSecondDisplay={onOpenWirelessSecondDisplay}
                      onOpenPortMapping={onOpenPortMapping}
                      portMappingActiveCountByDevice={portMappingActiveCountByDevice}
                      onSetDeviceRemark={onSetDeviceRemark}
                      onToggleDeviceFavorite={onToggleDeviceFavorite}
                      onOpenChangelogModal={() => {
                        if (onOpenChangelog) {
                          onOpenChangelog();
                        } else {
                          onOpenFeedback();
                        }
                      }}
                      onOpenFaqFeedbackModal={onOpenFeedback}
                      onShowToast={onShowToast}
                      onStartControlWithRecording={
                        onStartControlWithRecording
                          ? (item, preferredTarget) => {
                              if (item.kind === "connected") {
                                onStartControlWithRecording(
                                  item.host.host_id,
                                  preferredTarget ?? item.target
                                );
                              } else {
                                handlePrimaryEnter(item, false, preferredTarget);
                              }
                            }
                          : undefined
                      }
                      canDeleteDevice={(item) => Boolean(resolveRemovableDevice(item))}
                      onRequestDeleteDevice={(item) => {
                        const target = resolveRemovableDevice(item);
                        if (target) setDeleteConfirmTarget(target);
                      }}
                      matchedCloudNode={
                        selectedItem.kind === "connected"
                          ? cloudNodeMap.get(selectedItem.host.host_id) ?? null
                          : selectedItem.node
                      }
                      onWakeSuccess={onWakeSuccess}
                      onReconnectWithRouteMode={onReconnectWithRouteMode}
                    />

                  </div>
                );
              }

              return (
                <div className="kr-pro-nowdevice ku-classic">
                  {/* Wallpaper Surface + Hero Device Card (`NowDeviceDesktopView`) */}
                  <div className="kr-pro-wallpaper-stage">
                    {thumbUrl && (
                      <div className="kr-pro-wallpaper-bg" aria-hidden="true">
                        <img
                          src={thumbUrl}
                          alt=""
                          aria-hidden="true"
                          className="kr-pro-wallpaper-blur"
                        />
                      </div>
                    )}
                    <div className="kr-pro-hero-card">
                      <div style={{ display: "flex", alignItems: "center", gap: 14, minWidth: 0 }}>
                        <DeviceBadge marker={markerForDevice(selectedItem)} size={44} />
                        <div style={{ minWidth: 0 }}>
                          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                            <span className="kr-pro-hero-title">{selectedItem.displayTitle}</span>
                            {selectedItem.remark && selectedItem.remark !== selectedItem.rawTitle && (
                              <span style={{ fontSize: 11.5, color: "var(--text-secondary)" }}>
                                ({selectedItem.rawTitle})
                              </span>
                            )}
                            <Button variant="outline" size="sm"
                              type="button"
                              className="ku-classic-aux"
                              title={t("bento.remarkModalTitle")}
                              aria-label={t("bento.remarkBtn")}
                              style={{ height: 24, minHeight: 24, padding: "0 8px", fontSize: 11.5, gap: 4 }}
                              onClick={() =>
                                setMgrRemarkModal({
                                  deviceId: selectedItem.deviceId,
                                  rawTitle: selectedItem.rawTitle,
                                  draft: selectedItem.remark ?? "",
                                })
                              }
                            >
                              <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                                <path d="M12 20h9" />
                                <path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z" />
                              </svg>
                              <span>{t("bento.remarkBtn")}</span>
                            </Button>
                            <span
                              className={`kr-pro-hero-pill ${
                                selectedItem.online ? "online" : "offline"
                              }`}
                            >
                              {selectedItem.online
                                ? t("proHome.statusOnline")
                                : t("proHome.statusOffline")}
                            </span>
                          </div>
                          <div className="kr-pro-hero-specs">
                            <span>{osLabel}</span>
                            <span>·</span>
                            <span>
                              {resTuple[0]}×{resTuple[1]} · {fpsVal}Hz
                            </span>
                            {selectedItem.kind === "connected" && (() => {
                              const chip = resolveHostTransportSummary(t, selectedItem.host, {
                                compact: false,
                                includeRtt: true,
                              });
                              return (
                                <>
                                  <span>·</span>
                                  <span className={`kr-pro-transport-chip ${chip.tone}`}>
                                    {chip.label}
                                  </span>
                                </>
                              );
                            })()}
                          </div>
                        </div>
                      </div>

                      <div style={{ display: "flex", alignItems: "center", gap: 8, flexShrink: 0 }}>
                        <Button variant="default" size="sm"
                          type="button"
                          className="ku-classic-primary"
                          style={{ height: 38, padding: "0 20px", fontSize: 13.5 }}
                          disabled={
                            (!selectedItem.online && !isVm) ||
                            (selectedItem.kind === "cloud" && selectedItem.hostDisabled) ||
                            connecting
                          }
                          onClick={() => handlePrimaryEnter(selectedItem, false)}
                        >
                          {isVm && !selectedItem.online
                            ? t("proHome.bootVmBtn")
                            : (selectedItem.kind === "connected" &&
                                (selectedItem.target.capabilities.node_kind === "linux_server" ||
                                  selectedItem.target.resolution[0] === 0)) ||
                              (selectedItem.kind === "cloud" &&
                                selectedItem.node.node_kind === "linux_server")
                            ? t("terminal.enterTerminalBtn")
                            : isDesktop
                            ? t("proHome.enterDesktopBtn")
                            : t("proHome.enterPhoneBtn")}
                        </Button>
                      </div>
                    </div>

                    {/* Horizontal Tool Bar (`NowDeviceToolBarView`) */}
                    <div className="kr-pro-device-toolbar">
                      {(isDesktop ||
                        (selectedItem.kind === "connected" &&
                          Boolean(selectedItem.target.capabilities.terminal))) && (
                        <Button variant="ghost" size="xs"
                          type="button"
                          className="kr-pro-tool-btn"
                          disabled={
                            connecting ||
                            !selectedItem.online ||
                            (selectedItem.kind === "cloud" && selectedItem.hostDisabled)
                          }
                          onClick={() => {
                            if (selectedItem.kind === "connected") {
                              onOpenTerminalForTarget(
                                selectedItem.host.host_id,
                                selectedItem.target.id
                              );
                            } else if (selectedItem.online && !selectedItem.hostDisabled) {
                              onEnterCloudTarget(
                                selectedItem.node,
                                selectedItem.target?.id ?? "primary",
                                "terminal"
                              );
                            }
                          }}
                        >
                          <svg
                            width="16"
                            height="16"
                            viewBox="0 0 24 24"
                            fill="none"
                            stroke="currentColor"
                            strokeWidth="1.85"
                            strokeLinecap="round"
                            strokeLinejoin="round"
                          >
                            <polyline points="4 17 10 11 4 5" />
                            <line x1="12" y1="19" x2="20" y2="19" />
                          </svg>
                          <span>{t("terminal.toolRemoteTerminal")}</span>
                        </Button>
                      )}

                      {isDesktop &&
                        onOpenWirelessSecondDisplay &&
                        (selectedItem.kind === "connected"
                          ? isDesktopTargetSecondDisplayEligible(selectedItem.target)
                          : isMeshNodeSecondDisplayEligible(selectedItem.node)) && (
                          <Button variant="ghost" size="xs"
                            type="button"
                            className="kr-pro-tool-btn"
                            disabled={
                              !selectedItem.online ||
                              (selectedItem.kind === "cloud" && selectedItem.hostDisabled)
                            }
                            onClick={() =>
                              onOpenWirelessSecondDisplay(
                                selectedItem.kind === "connected"
                                  ? selectedItem.host.host_id
                                  : selectedItem.node.device_id
                              )
                            }
                          >
                            <WirelessSecondDisplayIcon size={16} />
                            <span>{t("secondDisplay.shortBtn")}</span>
                          </Button>
                        )}

                      {onOpenPortMapping && (() => {
                        const devId = selectedItem.deviceId;
                        const deviceActiveCount = portMappingActiveCountByDevice?.[devId] ?? 0;
                        const badgeCount =
                          deviceActiveCount > 0
                            ? deviceActiveCount
                            : portMappingTotalActiveCount;
                        return (
                          <Button variant="outline" size="xs"
                            type="button"
                            className={`kr-pro-tool-btn${deviceActiveCount > 0 ? " selected" : ""}`}
                            onClick={() => onOpenPortMapping(devId)}
                          >
                            <svg
                              width="16"
                              height="16"
                              viewBox="0 0 24 24"
                              fill="none"
                              stroke="currentColor"
                              strokeWidth="1.85"
                              strokeLinecap="round"
                              strokeLinejoin="round"
                            >
                              <polyline points="17 2 21 6 17 10" />
                              <path d="M3 6h18" />
                              <polyline points="7 14 3 18 7 22" />
                              <path d="M21 18H3" />
                            </svg>
                            <span>{t("portMapping.entryBtn")}</span>
                            {badgeCount > 0 && (
                              <span
                                style={{
                                  display: "inline-flex",
                                  alignItems: "center",
                                  justifyContent: "center",
                                  minWidth: 18,
                                  height: 18,
                                  padding: "0 5px",
                                  borderRadius: 999,
                                  fontSize: 11,
                                  fontWeight: 700,
                                  lineHeight: 1,
                                  background: "var(--online-soft)",
                                  color: "var(--online-text)",
                                  border: "1px solid var(--online-border)",
                                }}
                              >
                                {badgeCount}
                              </span>
                            )}
                          </Button>
                        );
                      })()}

                      <Button variant="ghost" size="xs"
                        type="button"
                        className="kr-pro-tool-btn"
                        disabled={!selectedItem.online}
                        onClick={() => {
                          if (selectedItem.kind === "connected") {
                            onOpenTransferForTarget(
                              selectedItem.host.host_id,
                              selectedItem.target.id
                            );
                          } else if (selectedItem.online && !selectedItem.hostDisabled) {
                            onEnterCloudTarget(
                              selectedItem.node,
                              selectedItem.target?.id ?? "display-0",
                              "transfer"
                            );
                          }
                        }}
                      >
                        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round">
                          <path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z" />
                        </svg>
                        <span>{t("proHome.toolFileTransfer")}</span>
                      </Button>

                      <Button variant="ghost" size="xs"
                        type="button"
                        className="kr-pro-tool-btn"
                        disabled={
                          !selectedItem.online ||
                          (selectedItem.kind === "cloud" && selectedItem.hostDisabled)
                        }
                        onClick={() => handlePrimaryEnter(selectedItem, true)}
                      >
                        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round">
                          <path d="M1 12s4-7 11-7 11 7 11 7-4 7-11 7-11-7-11-7z" />
                          <circle cx="12" cy="12" r="3" />
                        </svg>
                        <span>{t("proHome.toolViewMode")}</span>
                      </Button>

                      <Button variant="ghost" size="xs"
                        type="button"
                        className={`kr-pro-tool-btn${onWall ? " selected" : ""}`}
                        onClick={toggleSelectedWallPin}
                      >
                        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round">
                          <rect x="3" y="3" width="8" height="8" rx="1.5" />
                          <rect x="13" y="3" width="8" height="8" rx="1.5" />
                          <rect x="3" y="13" width="8" height="8" rx="1.5" />
                          <rect x="13" y="13" width="8" height="8" rx="1.5" />
                        </svg>
                        <span>
                          {onWall ? t("proHome.toolOnScreenWall") : t("proHome.toolMultiScreen")}
                        </span>
                      </Button>

                      {selectedAndroidCapable && (
                        <Button variant="ghost" size="xs"
                          type="button"
                          className="kr-pro-tool-btn"
                          disabled={selectedItem.kind !== "connected" || apkInstalling}
                          onClick={() => void handleInstallApkQuick()}
                        >
                          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round">
                            <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
                            <polyline points="7 10 12 15 17 10" />
                            <line x1="12" y1="15" x2="12" y2="3" />
                          </svg>
                          <span>{t("proHome.toolInstallApk")}</span>
                        </Button>
                      )}

                      {isVm &&
                        selectedItem.kind === "connected" &&
                        selectedItem.target.capabilities.android?.supports_vm_lifecycle && (
                          <Button variant="ghost" size="xs"
                            type="button"
                            className="kr-pro-tool-btn"
                            onClick={() =>
                              onControlTarget(
                                selectedItem.host.host_id,
                                selectedItem.target.id,
                                selectedItem.online ? "stop" : "start"
                              )
                            }
                          >
                            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round">
                              <path d="M18.36 6.64a9 9 0 1 1-12.73 0" />
                              <line x1="12" y1="2" x2="12" y2="12" />
                            </svg>
                            <span>
                              {selectedItem.online
                                ? t("proHome.stopVmBtn")
                                : t("proHome.bootVmBtn")}
                            </span>
                          </Button>
                        )}

                      <Button variant="ghost" size="xs"
                        type="button"
                        className="kr-pro-tool-btn"
                        onClick={() => {
                          if (selectedItem.kind === "connected") {
                            onRefreshHostTargets(selectedItem.host.host_id);
                          } else {
                            onRefreshSync();
                          }
                        }}
                      >
                        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
                          <path d="M21 12a9 9 0 1 1-2.64-6.36" />
                          <polyline points="21 3 21 9 15 9" />
                        </svg>
                        <span>{t("proHome.toolRefresh")}</span>
                      </Button>

                      {(() => {
                        const removableSelected = resolveRemovableDevice(selectedItem);
                        if (selectedItem.kind !== "connected" && !removableSelected) return null;
                        return (
                          <div ref={moreMenuRef} style={{ position: "relative", zIndex: 32 }}>
                            <Button variant="ghost" size="xs"
                              type="button"
                              className={`kr-pro-tool-btn${moreMenuOpen ? " selected" : ""}`}
                              aria-expanded={moreMenuOpen}
                              onClick={() => setMoreMenuOpen((v) => !v)}
                            >
                              <span>⋯ {t("proHome.toolMore")}</span>
                            </Button>

                            {moreMenuOpen && (
                              <div
                                className="kr-pro-dropdown"
                                style={{ right: 0, top: 40, minWidth: 176, zIndex: 50 }}
                              >
                                {selectedItem.kind === "connected" && (
                                  <>
                                    <Button variant="ghost" size="xs"
                                      type="button"
                                      className="kr-pro-dropdown-item"
                                      onClick={() => {
                                        setMoreMenuOpen(false);
                                        handlePrimaryEnter(selectedItem, false);
                                      }}
                                    >
                                      {t("proHome.moreEnterDesktop")}
                                    </Button>
                                    <Button variant="destructive" size="xs"
                                      type="button"
                                      className="kr-pro-dropdown-item danger"
                                      onClick={() => {
                                        setMoreMenuOpen(false);
                                        onDisconnectHost(selectedItem.host.host_id);
                                      }}
                                    >
                                      {t("proHome.moreDisconnect")}
                                    </Button>
                                  </>
                                )}
                                {removableSelected && (
                                  <Button variant="destructive" size="xs"
                                    type="button"
                                    className="kr-pro-dropdown-item danger"
                                    onClick={() => {
                                      setMoreMenuOpen(false);
                                      setDeleteConfirmTarget(removableSelected);
                                    }}
                                  >
                                    {t("hosts.deleteDeviceBtn")}
                                  </Button>
                                )}
                              </div>
                            )}
                          </div>
                        );
                      })()}
                    </div>
                  </div>

                  {/* Quick Launch Section (`NowDeviceAppListView`) */}
                  <div className="kr-pro-section-block">
                    <div className="kr-pro-section-head">
                      <span>
                        {selectedAndroidCapable
                          ? t("proHome.quickLaunchTitle")
                          : t("proHome.quickLaunchDisplaysTitle")}
                      </span>
                      {selectedAndroidCapable && selectedItem.kind === "connected" && (
                        <div style={{ display: "flex", gap: 8 }}>
                          <Button variant="outline" size="sm"
                            type="button"
                            className="ku-classic-aux"
                            style={{ height: 28, fontSize: 12 }}
                            disabled={loadingApps}
                            onClick={() => {
                              setLoadingApps(true);
                              void remoteApi
                                .listRemoteApps(
                                  selectedItem.host.host_id,
                                  selectedItem.target.id
                                )
                                .then((l) => setRemoteApps(l.slice(0, 16)))
                                .finally(() => setLoadingApps(false));
                            }}
                          >
                            {t("proHome.quickLaunchRefresh")}
                          </Button>
                          <Button variant="outline" size="sm"
                            type="button"
                            className="ku-classic-aux"
                            style={{ height: 28, fontSize: 12 }}
                            disabled={apkInstalling}
                            onClick={() => void handleInstallApkQuick()}
                          >
                            + {t("proHome.quickLaunchAddApk")}
                          </Button>
                        </div>
                      )}
                    </div>

                    {selectedAndroidCapable ? (
                      selectedItem.kind === "connected" && remoteApps.length > 0 ? (
                        <div className="kr-pro-app-grid">
                          {remoteApps.map((app) => (
                            <Button type="button" variant="outline"
                              key={app.package_name}
                              className="kr-pro-app-tile"
                              onClick={() => {
                                void remoteApi
                                  .launchRemoteApp(
                                    selectedItem.host.host_id,
                                    selectedItem.target.id,
                                    app.package_name,
                                    true,
                                    null
                                  )
                                  .then(() =>
                                    onEnterVmControl(
                                      selectedItem.host.host_id,
                                      selectedItem.target,
                                      false
                                    )
                                  )
                                  .catch((e) => onShowToast(String(e)));
                              }}
                            >
                              {app.icon_data_url ? (
                                <img
                                  src={app.icon_data_url}
                                  alt={app.label}
                                  style={{ width: 38, height: 38, borderRadius: 9 }}
                                />
                              ) : (
                                <KukuLogo size={38} />
                              )}
                              <span className="kr-pro-app-name">{app.label}</span>
                            </Button>
                          ))}
                          <Button variant="ghost" size="xs"
                            type="button"
                            className="kr-pro-app-tile add"
                            onClick={() => void handleInstallApkQuick()}
                          >
                            <span style={{ fontSize: 22, lineHeight: 1 }}>+</span>
                            <span className="kr-pro-app-name">
                              {t("proHome.quickLaunchAddApk")}
                            </span>
                          </Button>
                        </div>
                      ) : (
                        <div className="kr-pro-empty-inline">
                          {loadingApps ? t("drawer.loadingApps") : t("proHome.quickLaunchEmpty")}
                        </div>
                      )
                    ) : (
                      /* Desktop Displays Grid (`显示屏 1`, `显示屏 2`, etc.) */
                      <div className="kr-pro-display-grid">
                        {(selectedItem.kind === "connected"
                          ? selectedItem.host.targets
                          : selectedItem.node.targets.length > 0
                          ? selectedItem.node.targets
                          : ([
                              {
                                id: "display-0",
                                name: selectedItem.displayTitle,
                                status: selectedItem.online ? "online" : "stopped",
                                resolution: [1920, 1080] as [number, number],
                                refresh_rate: 60,
                                android_api: null,
                                capabilities: {
                                  node_kind: "windows_desktop",
                                  media: {
                                    codecs: ["h264"],
                                    supports_yuv444: false,
                                    supports_audio_capture: false,
                                    max_refresh_rate: 60,
                                  },
                                  input: {
                                    multitouch_slots: 0,
                                    hid_keyboard: true,
                                    gamepad: true,
                                    relative_mouse: true,
                                    cursor_shape_sync: true,
                                  },
                                  transfer: {
                                    clipboard_sync: true,
                                    chunked_file_transfer: true,
                                  },
                                  android: null,
                                  desktop: null,
                                },
                              },
                            ] as RemoteTargetSummary[])
                        ).map((disp, idx) => (
                          <Button type="button" variant="outline"
                            key={disp.id}
                            className="kr-pro-display-card"
                            disabled={selectedItem.kind !== "connected" && (!selectedItem.online || selectedItem.hostDisabled)}
                            onClick={() => {
                              if (selectedItem.kind === "connected") {
                                onEnterVmControl(selectedItem.host.host_id, disp, false);
                              } else if (selectedItem.online && !selectedItem.hostDisabled) {
                                onEnterCloudTarget(selectedItem.node, disp.id, "window", false);
                              }
                            }}
                          >
                            <DeviceBadge marker={markerForDevice(selectedItem)} size={34} />
                            <div style={{ flex: 1, minWidth: 0 }}>
                              <div style={{ fontSize: 13, fontWeight: 600, color: "var(--text-strong)" }}>
                                {disp.id === "desktop-all"
                                  ? `${t("stage.allDisplaysTab")} · ${selectedItem.displayTitle}`
                                  : t("stage.proDisplayTabLabel", {
                                      index: idx + 1,
                                      host: selectedItem.displayTitle,
                                    })}
                              </div>
                              <div style={{ fontSize: 11.5, color: "var(--text-secondary)" }}>
                                {disp.resolution[0]}×{disp.resolution[1]} · {disp.refresh_rate}Hz
                              </div>
                            </div>
                            <span style={{ fontSize: 12, color: "var(--accent)", fontWeight: 600 }}>
                              {t("proHome.enterDesktopBtn")} ›
                            </span>
                          </Button>
                        ))}
                      </div>
                    )}
                  </div>

                  {/* Being-Controlled Status Card (`NowDeviceControllingListView`, §4.4) */}
                  {(agentHostStatus?.active_controllers?.length ?? 0) > 0 && (
                    <div className="kr-pro-controlling-card">
                      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12 }}>
                        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                          <span className="kr-pro-state-dot controlled" />
                          <span style={{ fontSize: 13.5, fontWeight: 700, color: "var(--text-strong)" }}>
                            {t("proHome.controllingBadge")} ·{" "}
                            {t("proHome.controllingCountDesc", {
                              count: agentHostStatus!.active_controllers!.length,
                            })}
                          </span>
                        </div>
                        <Button variant="destructive" size="sm"
                          type="button"
                          className="kr-btn danger"
                          style={{ height: 30, fontSize: 12 }}
                          onClick={onDisconnectAllControllers}
                        >
                          {t("proHome.controllingDisconnectAll")}
                        </Button>
                      </div>

                      <div style={{ display: "flex", flexDirection: "column", gap: 6, marginTop: 10 }}>
                        {agentHostStatus!.active_controllers!.map((ctrl) => {
                          const ctrlChip = resolveIncomingControllerTransport(t, ctrl);
                          return (
                            <div key={ctrl.session_id} className="kr-pro-ctrl-row">
                              <span style={{ display: "inline-flex", alignItems: "center", gap: 6, fontWeight: 600, color: "var(--text-strong)" }}>
                                <span>{ctrl.client_name} ({ctrl.client_platform})</span>
                                <span className={`kr-pro-transport-chip ${ctrlChip.tone}`}>
                                  {ctrlChip.label}
                                </span>
                              </span>
                              <span style={{ fontSize: 11.5, color: "var(--text-secondary)" }}>
                                {account?.signed_in
                                  ? t("proHome.controllingSameAccount")
                                  : t("proHome.controllingExternal")}
                                {" · "}
                                {t("proHome.controllingDuration", {
                                  time: formatDurationShort(ctrl.connected_at_ms, nowTickMs),
                                })}
                              </span>
                            </div>
                          );
                        })}
                      </div>
                    </div>
                  )}
                </div>
              );
            })()
          ) : (
            /* KuKu Pro Clean Empty State (`DeviceEmptyViewController`) */
            <div className="kr-pro-empty-state">
              {(agentHostStatus?.active_controllers?.length ?? 0) > 0 && (
                <div className="kr-pro-controlling-card" style={{ width: "100%", maxWidth: 620, marginBottom: 18 }}>
                  <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12 }}>
                    <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                      <span className="kr-pro-state-dot controlled" />
                      <span style={{ fontSize: 13.5, fontWeight: 700, color: "var(--text-strong)" }}>
                        {t("proHome.controllingBadge")} ·{" "}
                        {t("proHome.controllingCountDesc", {
                          count: agentHostStatus!.active_controllers!.length,
                        })}
                      </span>
                    </div>
                    <Button variant="destructive" size="sm"
                      type="button"
                      className="kr-btn danger"
                      style={{ height: 30, fontSize: 12 }}
                      onClick={onDisconnectAllControllers}
                    >
                      {t("proHome.controllingDisconnectAll")}
                    </Button>
                  </div>
                </div>
              )}
              {cloudNodesLoading ? (
                <div role="status" className="mx-auto grid w-full max-w-md gap-5 py-20">
                  <Skeleton className="mx-auto h-16 w-36" />
                  <p className="text-center text-sm text-muted-foreground">{t("desk.loading")}</p>
                  <Skeleton className="h-10" /><Skeleton className="h-10" />
                </div>
              ) : (
                <>
                  <FirstConnection t={t} form={connectForm}
                    login={account?.signed_in ? undefined : () => onOpenAuthModal("qr")}
                    receive={() => { setConnectionSide("receive"); setPaneMode("assist"); }} />
                  {unconnectedBookmarks.length > 0 && (
                    <section className="mx-auto mt-6 w-full max-w-lg rounded-xl border bg-card/60 p-4">
                      <div className="mb-2 flex items-center justify-between">
                        <h3 className="text-xs font-semibold text-muted-foreground">
                          {t("hosts.recentSavedTitle")} ({unconnectedBookmarks.length})
                        </h3>
                      </div>
                      <div className="divide-y">
                        {unconnectedBookmarks.map((bm) => {
                          const displayBmName =
                            deviceMetaMap[bm.host_id]?.remark?.trim() || bm.host_name;
                          const addrLabel = formatBookmarkAddressLabel(bm);
                          return (
                            <div
                              key={`empty-bm:${bm.host_id}:${bm.addr}`}
                              className="flex items-center gap-3 py-2.5 first:pt-1 last:pb-1"
                            >
                              <DeviceBadge marker="unknown" size={28} />
                              <div className="min-w-0 flex-1">
                                <div className="truncate text-sm font-medium">{displayBmName}</div>
                                <div className="truncate text-xs text-muted-foreground">
                                  {addrLabel}
                                  {bm.security_pin ? ` · ${t("proHome.assistFavHasPin")}` : ""}
                                </div>
                              </div>
                              <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                disabled={connecting}
                                onClick={() => connectSavedBookmark(bm)}
                              >
                                {t("desk.connectNow")}
                              </Button>
                              {props.onRemoveBookmark && (
                                <Button
                                  type="button"
                                  size="icon-sm"
                                  variant="ghost"
                                  aria-label={t("hosts.deleteAction")}
                                  onClick={() =>
                                    props.onRemoveBookmark?.(bm.host_id, bm.addr, displayBmName)
                                  }
                                >
                                  <Trash2 className="size-3.5 text-muted-foreground" />
                                </Button>
                              )}
                            </div>
                          );
                        })}
                      </div>
                    </section>
                  )}
                </>
              )}
            </div>
          )}
        </main>}
        </div>
      </div>
      {pendingConnect && pendingConnect.dest === "window" && (
        <div
          style={{
            position: "fixed",
            bottom: 20,
            right: 20,
            zIndex: 80,
            width: 320,
            padding: "14px 16px",
            borderRadius: 14,
            background: "var(--bg-elevated)",
            border: "1px solid var(--border-strong)",
            boxShadow: "var(--shadow-lg)",
            display: "flex",
            flexDirection: "column",
            gap: 10,
          }}
        >
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10 }}>
            <div style={{ minWidth: 0 }}>
              <div
                style={{
                  fontSize: 13.5,
                  fontWeight: 700,
                  color: "var(--text-strong)",
                  overflow: "hidden",
                  textOverflow: "ellipsis",
                  whiteSpace: "nowrap",
                }}
              >
                {pendingConnect.label}
              </div>
              <div style={{ fontSize: 11.5, color: "var(--text-secondary)", marginTop: 2 }}>
                {t("stage.fastConnectingHint")}
              </div>
            </div>
            {onCancelPendingConnect && (
              <Button variant="outline" size="sm"
                type="button"
                className="kr-btn"
                style={{ height: 28, padding: "0 10px", fontSize: 11.5, flexShrink: 0 }}
                onClick={onCancelPendingConnect}
              >
                {t("stage.cancelConnectBtn")}
              </Button>
            )}
          </div>
          <div className="kr-stage-progress-track" style={{ width: "100%" }}>
            <div className="kr-stage-progress-fill" />
          </div>
        </div>
      )}

      {mgrRemarkModal && <Dialog open onOpenChange={open=>{if(!open)setMgrRemarkModal(null)}}>
        <DialogContent showCloseButton={false}>
          <DialogHeader><DialogTitle>{t("bento.remarkModalTitle")}</DialogTitle>
            <DialogDescription>{mgrRemarkModal.rawTitle}</DialogDescription></DialogHeader>
          <form className="grid gap-5" onSubmit={e=>{
            e.preventDefault();onSetDeviceRemark(mgrRemarkModal.deviceId,mgrRemarkModal.draft);setMgrRemarkModal(null);
          }}>
            <Input maxLength={48} autoFocus value={mgrRemarkModal.draft} aria-label={t("bento.remarkModalTitle")}
              placeholder={t("bento.remarkPlaceholder")}
              onChange={e=>setMgrRemarkModal({...mgrRemarkModal,draft:e.target.value})} />
            <DialogFooter>
              {(mgrRemarkModal.draft.trim() || deviceMetaMap[mgrRemarkModal.deviceId]?.remark) && <Button
                type="button" variant="ghost" className="mr-auto"
                onClick={()=>{ onSetDeviceRemark(mgrRemarkModal.deviceId,""); setMgrRemarkModal(null) }}>
                {t("bento.remarkClearBtn")}</Button>}
              <Button type="button" variant="outline" onClick={()=>setMgrRemarkModal(null)}>{t("bento.cancelBtn")}</Button>
              <Button type="submit">{t("bento.saveBtn")}</Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>}
      {deleteConfirmTarget && <AlertDialog open onOpenChange={open=>{if(!open)setDeleteConfirmTarget(null)}}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{t("hosts.deleteDeviceBtn")}</AlertDialogTitle>
            <AlertDialogDescription>{t("hosts.confirmDeleteDeviceHint", {name:deleteConfirmTarget.displayName})}</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>{t("common.cancel")}</AlertDialogCancel>
            <Button variant="destructive" onClick={()=>{
              const target=deleteConfirmTarget;
              setDeleteConfirmTarget(null);
              onRemoveCloudDevice?.(target.deviceId,target.lanAddrs,target.displayName);
            }}>{t("hosts.confirmDeleteBtn")}</Button>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>}
      <DeviceGroupManagerModal
        open={groupModalOpen}
        onClose={() => setGroupModalOpen(false)}
        t={t}
        groups={customGroups}
        devices={assignableDevices}
        isDeviceInGroup={isDeviceInGroup}
        onCreateGroup={createGroup}
        onRenameGroup={renameGroup}
        onDeleteGroup={deleteGroup}
        onToggleDeviceInGroup={toggleDeviceInGroup}
      />
    </div>
  );
}
