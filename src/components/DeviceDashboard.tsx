import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { ChevronDown, Ellipsis, LoaderCircle, Power, RefreshCw, Search, SearchX, Webhook, X } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import {
  DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuLabel,
  DropdownMenuRadioGroup, DropdownMenuRadioItem, DropdownMenuSeparator, DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Empty, EmptyHeader, EmptyMedia, EmptyTitle } from "@/components/ui/empty";
import { Input } from "@/components/ui/input";
import { useEffect, useMemo, useState } from "react";
import { copyTextSafe, triggerHapticSafe } from "../api/remote";
import {
  dedupeBookmarks,
  extractBookmarkPeerCode,
  formatBookmarkAddressLabel,
  supportsCaptureExcludedPrivacyBlackout,
} from "../types/remote";
import type {
  AccountSessionView,
  AgentHostStatusView,
  ConnectedHostView,
  DiscoveredPeer,
  MeshNodeSummary,
  PrivateCloudStatusView,
  RemoteNodeKind,
  RemoteTargetSummary,
  SavedHostBookmark,
  TransportPathKind,
} from "../types/remote";
import { DeviceGroupManagerModal } from "./DeviceGroupManagerModal";
import {
  useCustomDeviceGroups,
  useDeviceLocalMeta,
  type AssignableDeviceSummary,
} from "../utils/deviceGroups";
import type { DeviceUserMetaMap } from "../utils/deviceMetadata";
import { isHostOnLan, resolveHostTransportSummary } from "../utils/lanTransport";
import { DeviceGlyph } from "./DeviceGlyph";
import {
  deviceMarker,
  markerCaption,
  markerForDevice,
} from "../utils/deviceMarker";
import { dispatchWakeOnLanWithFeedback } from "./BentoDeviceWorkbench";
import {
  DEVICE_POWER_WEBHOOK_EVENT,
  hasActiveDevicePowerWebhook,
} from "../utils/devicePowerWebhook";
import {
  canShowWakeButtonForCloudNode,
  isNodeWolConfigured,
} from "../utils/wolVisibility";
import { PowerWebhookModal } from "./PowerWebhookModal";
import { localizeRemoteError } from "../utils/errorLocalizer";
import { SwipeableDeviceRow } from "./SwipeableDeviceRow";
import {
  GroupFolderIcon,
  KukuLogo,
  OfflineScreenArt,
  RemoteAssistPlusIcon,
  SearchIcon,
  WirelessSecondDisplayIcon,
} from "./Icons";
import { isDesktopTargetSecondDisplayEligible, isMeshNodeSecondDisplayEligible } from "./WirelessSecondDisplayModal";

export type DeviceFilterKind = "all" | "vm" | "desktop" | "phone" | "history" | string;

interface DeviceDashboardProps {
  t: (key: string, params?: Record<string, string | number>) => string;
  isMobile: boolean;
  account: AccountSessionView | null;
  privateCloud: PrivateCloudStatusView | null;
  hosts: ConnectedHostView[];
  cloudNodes: MeshNodeSummary[];
  discovered: DiscoveredPeer[];
  bookmarks: SavedHostBookmark[];
  thumbnails: Record<string, string>;
  agentHostStatus: AgentHostStatusView | null;
  deviceFilter: DeviceFilterKind;
  setDeviceFilter: (f: DeviceFilterKind) => void;
  searchQuery: string;
  setSearchQuery: (q: string) => void;
  collapsedGroups: Record<string, boolean>;
  toggleGroupCollapse: (groupId: string, defaultCollapsed?: boolean) => void;
  scanning: boolean;
  connecting: boolean;
  activeHostId: string | null;
  activeTargetId: string | null;
  onScanLan: () => void;
  onRefreshSync: () => void;
  onOpenAddModal: () => void;
  onOpenAuthModal: (mode: "qr" | "login" | "register" | "private") => void;
  onOpenAgentSettings: () => void;
  onEnterVmControl: (hostId: string, target: RemoteTargetSummary, viewOnly?: boolean) => void;
  onEnterCloudTarget: (
    node: MeshNodeSummary,
    targetId: string,
    dest: "window" | "transfer" | "terminal",
    viewOnly?: boolean
  ) => void;
  onSelectConnectedTarget: (
    host: ConnectedHostView,
    target: RemoteTargetSummary,
    dest: "stage" | "transfer" | "terminal",
    viewOnly?: boolean
  ) => void;
  onConnectCloudNode: (node: MeshNodeSummary, targetId?: string, viewOnly?: boolean) => void;
  onConnectAddr: (label: string, addr: string, requiresPin: boolean, savedPin?: string | null) => void;
  onConnectPeerId?: (peerCode: string, savedPin?: string | null) => void;
  onPromptPasswordConnect?: (params: {
    label: string;
    meshNode?: MeshNodeSummary;
    addr?: string;
  }) => void;
  onControlTarget: (
    hostId: string,
    targetId: string,
    action: "start" | "stop" | "clone" | "blackout_on" | "blackout_off"
  ) => void;
  onRefreshHostTargets: (hostId: string) => void;
  onDisconnectHost: (hostId: string) => void;
  onRemoveCloudDevice?: (deviceId: string, lanAddrs: string[], displayName: string) => void;
  onRemoveBookmark?: (hostId: string, addr: string, label: string) => void;
  onShowToast?: (msg: string) => void;
  deviceMetaMap?: DeviceUserMetaMap;
  onSetDeviceRemark?: (deviceId: string, remark: string) => void;
  hasWirelessSecondDisplayTarget?: boolean;
  onOpenWirelessSecondDisplay?: (preferredHostId?: string) => void;
  onOpenPortMapping?: (deviceId?: string) => void;
  portMappingActiveCountByDevice?: Record<string, number>;
  portMappingTotalActiveCount?: number;
  onWakeSuccess?: (nodeId: string) => void;
}

function PortMappingIcon({ size = 14 }: { size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.9"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <polyline points="17 2 21 6 17 10" />
      <path d="M3 6h18" />
      <polyline points="7 14 3 18 7 22" />
      <path d="M21 18H3" />
    </svg>
  );
}

function renderPortMappingBadge(count: number) {
  if (count <= 0) return null;
  return (
    <span
      style={{
        display: "inline-flex",
        alignItems: "center",
        justifyContent: "center",
        minWidth: 16,
        height: 16,
        padding: "0 4px",
        borderRadius: 999,
        fontSize: 10.5,
        fontWeight: 700,
        lineHeight: 1,
        background: "var(--online-soft)",
        color: "var(--online-text)",
        border: "1px solid var(--online-border)",
      }}
    >
      {count}
    </span>
  );
}

function isDesktopHostNode(
  targets: RemoteTargetSummary[],
  nodeKind?: string | null
): boolean {
  if (
    nodeKind === "windows_desktop" ||
    nodeKind === "mac_os_desktop" ||
    nodeKind === "linux_desktop" ||
    nodeKind === "linux_server" ||
    nodeKind === "harmony_os_desktop"
  ) {
    return true;
  }
  return targets.some(
    (tg) =>
      Boolean(tg.capabilities.desktop) ||
      tg.capabilities.node_kind === "windows_desktop" ||
      tg.capabilities.node_kind === "mac_os_desktop" ||
      tg.capabilities.node_kind === "linux_desktop" ||
      tg.capabilities.node_kind === "linux_server" ||
      tg.capabilities.node_kind === "harmony_os_desktop"
  );
}

function isVmHostNode(
  targets: RemoteTargetSummary[],
  osPlatform: string,
  nodeKind?: string | null
): boolean {
  if (isDesktopHostNode(targets, nodeKind)) return false;
  if (nodeKind === "kuku_vm_instance") return true;
  if (targets.some((tg) => tg.capabilities.node_kind === "kuku_vm_instance")) return true;
  if (targets.some((tg) => tg.capabilities.android?.supports_vm_lifecycle)) return true;
  return targets.length === 0 && osPlatform.toLowerCase().includes("mac");
}

function isDesktopPeerPlatform(osPlatform: string): boolean {
  const p = osPlatform.toLowerCase();
  return (
    p.includes("mac") ||
    p.includes("darwin") ||
    p.includes("windows") ||
    p.includes("win32") ||
    p.includes("win64") ||
    p.includes("linux") ||
    p.includes("ubuntu") ||
    p.includes("debian") ||
    p.includes("fedora")
  );
}

function transportBadgeText(
  t: (k: string) => string,
  kind: TransportPathKind,
  rttMs: number,
  onlyRtt = false,
  isLan = false
): string {
  const ms = Math.max(1, rttMs);
  if (onlyRtt) {
    return `${ms}ms`;
  }
  const lbl =
    kind === "self_hosted_relay"
      ? t("hosts.pathSelfHosted")
      : kind === "official_relay"
      ? t("hosts.pathOfficialRelay")
      : isLan
      ? t("hosts.pathLanDirect")
      : t("hosts.pathDirectP2p");
  return `${lbl} · ${ms}ms`;
}

export function DeviceDashboard(props: DeviceDashboardProps) {
  const {
    t,
    isMobile,
    account,
    privateCloud,
    hosts,
    cloudNodes,
    discovered,
    bookmarks,
    thumbnails,
    agentHostStatus,
    deviceFilter,
    setDeviceFilter,
    searchQuery,
    setSearchQuery,
    collapsedGroups,
    toggleGroupCollapse,
    scanning: _scanning,
    connecting,
    activeHostId,
    activeTargetId,
    onScanLan: _onScanLan,
    onRefreshSync,
    onOpenAddModal,
    onOpenAuthModal,
    onOpenAgentSettings,
    onEnterVmControl,
    onEnterCloudTarget,
    onSelectConnectedTarget,
    onConnectCloudNode,
    onConnectAddr,
    onConnectPeerId,
    onPromptPasswordConnect,
    onControlTarget,
    onRefreshHostTargets,
    onDisconnectHost,
    onRemoveCloudDevice,
    onRemoveBookmark,
    onShowToast,
    deviceMetaMap,
    onSetDeviceRemark,
    hasWirelessSecondDisplayTarget = false,
    onOpenWirelessSecondDisplay,
    onOpenPortMapping,
    portMappingActiveCountByDevice,
    portMappingTotalActiveCount = 0,
    onWakeSuccess,
  } = props;

  type MobileDeviceSheetTarget =
    | { kind: "connected"; host: ConnectedHostView; target: RemoteTargetSummary; isDesktop: boolean }
    | { kind: "cloud"; node: MeshNodeSummary; isDesktop: boolean }
    | { kind: "discovered"; peer: DiscoveredPeer; isDesktop: boolean }
    | { kind: "bookmark"; bookmark: SavedHostBookmark };

  const [mobileDetail, setMobileDetail] = useState<MobileDeviceSheetTarget | null>(null);
  const [sheetDeleteConfirm, setSheetDeleteConfirm] = useState(false);
  const [aliasDraft, setAliasDraft] = useState("");
  const [swipedRowKey, setSwipedRowKey] = useState<string | null>(null);
  const [deletingRowKey, setDeletingRowKey] = useState<string | null>(null);
  const [groupModalOpen, setGroupModalOpen] = useState(false);
  const [wakingDeviceId, setWakingDeviceId] = useState<string | null>(null);
  const [webhookModalTarget, setWebhookModalTarget] = useState<{
    deviceId: string;
    displayName: string;
  } | null>(null);
  const [, setWebhookRefreshTick] = useState(0);

  useEffect(() => {
    const handler = () => setWebhookRefreshTick((n) => n + 1);
    window.addEventListener(DEVICE_POWER_WEBHOOK_EVENT, handler);
    return () => window.removeEventListener(DEVICE_POWER_WEBHOOK_EVENT, handler);
  }, []);
  const {
    groups: customGroups,
    createGroup,
    renameGroup,
    deleteGroup,
    toggleDeviceInGroup,
    isDeviceInGroup,
  } = useCustomDeviceGroups();
  const {
    aliases: deviceAliases,
    hiddenKeys: hiddenDeviceKeys,
    setAlias: saveAlias,
    hideDevice: hideLanDevice,
    clearHiddenDevices,
  } = useDeviceLocalMeta();

  const resolveDisplayName = (key: string, original: string) => {
    const cloudRemark = deviceMetaMap?.[key]?.remark?.trim();
    if (cloudRemark) return cloudRemark;
    const aliased = deviceAliases[key]?.trim();
    return aliased || original;
  };

  const openManageSheet = (target: MobileDeviceSheetTarget, promptDelete = false) => {
    const devKey =
      target.kind === "connected"
        ? target.host.host_id
        : target.kind === "cloud"
        ? target.node.device_id
        : target.kind === "discovered"
        ? target.peer.beacon.host_id
        : target.bookmark.host_id;
    setAliasDraft(deviceMetaMap?.[devKey]?.remark ?? deviceAliases[devKey] ?? "");
    setSheetDeleteConfirm(promptDelete);
    setMobileDetail(target);
  };

  const executeAnimatedDelete = (target: MobileDeviceSheetTarget) => {
    const rowKey =
      target.kind === "connected"
        ? `conn:${target.host.host_id}`
        : target.kind === "cloud"
        ? `cloud:${target.node.device_id}`
        : target.kind === "discovered"
        ? `lan:${target.peer.beacon.host_id}`
        : `bm:${target.bookmark.host_id}`;
    setMobileDetail(null);
    setSheetDeleteConfirm(false);
    setDeletingRowKey(rowKey);
    window.setTimeout(() => {
      setDeletingRowKey((cur) => (cur === rowKey ? null : cur));
      if (target.kind === "connected") {
        onDisconnectHost(target.host.host_id);
      } else if (target.kind === "cloud") {
        onRemoveCloudDevice?.(
          target.node.device_id,
          target.node.lan_addrs ?? [],
          resolveDisplayName(target.node.device_id, target.node.display_name)
        );
      } else if (target.kind === "discovered") {
        hideLanDevice(target.peer.beacon.host_id);
        onShowToast?.(
          t("hosts.deviceRemovedToast", {
            name: resolveDisplayName(target.peer.beacon.host_id, target.peer.beacon.host_name),
          })
        );
      } else {
        onRemoveBookmark?.(
          target.bookmark.host_id,
          target.bookmark.addr,
          resolveDisplayName(target.bookmark.host_id, target.bookmark.host_name)
        );
      }
    }, 220);
  };

  const selfDeviceId =
    agentHostStatus?.host_id || account?.device_id || privateCloud?.device_id || "";
  const q = searchQuery.trim().toLowerCase();
  const liveHosts = hosts.filter(
    (h) => h.connected && (!selfDeviceId || h.host_id !== selfDeviceId)
  );
  const connectedIds = new Set(liveHosts.map((h) => h.host_id));
  const cloudNodeIds = new Set(
    cloudNodes.map((n) => n.device_id)
  );
  const discoveredById = new Map(discovered.map((p) => [p.beacon.host_id, p]));

  // Merge connected hosts + unconnected Cloud Mesh nodes cleanly without duplicates
  type HostBucket = "vm" | "desktop" | "phone";
  type UnifiedHostGroup =
    | { kind: "connected"; host: ConnectedHostView; bucket: HostBucket }
    | { kind: "cloud"; node: MeshNodeSummary; bucket: HostBucket };

  const canWakeCloudNode = (node: MeshNodeSummary): boolean => {
    const marker = markerForDevice({ kind: "cloud", node });
    return canShowWakeButtonForCloudNode(node, marker, {
      hasActiveWebhook: hasActiveDevicePowerWebhook(node.device_id),
    });
  };

  const triggerWolForNode = async (node: MeshNodeSummary) => {
    if (wakingDeviceId) return;
    const configuredMacs = isNodeWolConfigured(node) ? node.wol_macs ?? [] : [];
    const configuredBcasts = isNodeWolConfigured(node) ? node.wol_broadcast_addrs ?? [] : [];
    if (configuredMacs.length === 0 && !hasActiveDevicePowerWebhook(node.device_id)) {
      onShowToast?.(t("hostWol.hostNotConfiguredToast"));
      return;
    }
    setWakingDeviceId(node.device_id);
    try {
      await dispatchWakeOnLanWithFeedback({
        t,
        deviceId: node.device_id,
        macs: configuredMacs,
        broadcastAddrs: configuredBcasts,
        onShowToast: (msg) => onShowToast?.(msg),
        onWakeSuccess,
      });
    } catch (e) {
      onShowToast?.(localizeRemoteError(e, t));
    } finally {
      setWakingDeviceId(null);
    }
  };

  const classifyBucket = (
    targets: RemoteTargetSummary[],
    osPlatform: string,
    nodeKind?: string | null,
    wolReady?: boolean
  ): HostBucket => {
    if (isDesktopHostNode(targets, nodeKind)) return "desktop";
    if (
      nodeKind === "kuku_vm_instance" ||
      targets.some(
        (tg) =>
          tg.capabilities.node_kind === "kuku_vm_instance" ||
          Boolean(tg.capabilities.android?.supports_vm_lifecycle)
      )
    ) {
      return "vm";
    }
    if (nodeKind === "android_device" || nodeKind === "harmony_os_mobile") {
      return "phone";
    }
    const marker = deviceMarker(osPlatform, (nodeKind as RemoteNodeKind) ?? undefined);
    if (
      marker === "windows" ||
      marker === "macos" ||
      marker === "linux" ||
      marker === "server" ||
      marker === "harmonyDesktop"
    ) {
      return "desktop";
    }
    if (isDesktopPeerPlatform(osPlatform) || wolReady) {
      return "desktop";
    }
    if (isVmHostNode(targets, osPlatform, nodeKind)) return "vm";
    return "phone";
  };

  const allHostEntries: UnifiedHostGroup[] = [
    ...liveHosts.map((host) => ({
      kind: "connected" as const,
      host,
      bucket: classifyBucket(host.targets, host.host_platform, host.targets[0]?.capabilities.node_kind),
    })),
    ...cloudNodes
      .filter(
        (n) =>
          !connectedIds.has(n.device_id) &&
          (!selfDeviceId || n.device_id !== selfDeviceId) &&
          n.device_id !== account?.device_id &&
          (n.krp_port > 0 ||
            isDesktopHostNode(n.targets, n.node_kind) ||
            isDesktopPeerPlatform(n.os_platform) ||
            isNodeWolConfigured(n))
      )
      .map((node) => ({
        kind: "cloud" as const,
        node,
        bucket: classifyBucket(node.targets, node.os_platform, node.node_kind, isNodeWolConfigured(node)),
      })),
  ];

  const vmHostEntries = allHostEntries.filter((e) => e.bucket === "vm");
  const desktopHostEntries = allHostEntries.filter((e) => e.bucket === "desktop");
  const phoneHostEntries = allHostEntries.filter((e) => e.bucket === "phone");

  const hiddenKeySet = useMemo(() => new Set(hiddenDeviceKeys), [hiddenDeviceKeys]);
  const unconnectedDiscovered = discovered.filter(
    (p) =>
      (!selfDeviceId || p.beacon.host_id !== selfDeviceId) &&
      !connectedIds.has(p.beacon.host_id) &&
      !cloudNodeIds.has(p.beacon.host_id) &&
      !hiddenKeySet.has(p.beacon.host_id)
  );
  const unconnectedBookmarks = dedupeBookmarks(bookmarks)
    .filter(
      (bm) =>
        (!selfDeviceId || bm.host_id !== selfDeviceId) &&
        !connectedIds.has(bm.host_id) &&
        !cloudNodeIds.has(bm.host_id)
    )
    .sort((a, b) => (b.updated_at_ms ?? 0) - (a.updated_at_ms ?? 0));

  const totalVms = vmHostEntries.reduce(
    (acc, e) => acc + (e.kind === "connected" ? e.host.targets.length : e.node.targets.length),
    0
  );
  const totalDesktops = desktopHostEntries.length;
  const totalPhones =
    phoneHostEntries.length +
    unconnectedDiscovered.filter((d) => !isDesktopPeerPlatform(d.beacon.platform)).length;
  const totalDevices =
    totalVms +
    totalDesktops +
    phoneHostEntries.length +
    unconnectedDiscovered.length +
    unconnectedBookmarks.length;
  const onlineDevices =
    vmHostEntries.reduce((acc, e) => {
      if (e.kind === "connected") {
        return acc + e.host.targets.filter((tg) => tg.status === "running" || tg.status === "online").length;
      }
      return acc + (e.node.online ? Math.max(e.node.targets.length, 1) : 0);
    }, 0) +
    desktopHostEntries.filter((e) => e.kind === "connected" || e.node.online).length +
    phoneHostEntries.filter((e) => e.kind === "connected" || e.node.online).length +
    unconnectedDiscovered.length;

  const matchesQuery = (text: string) => !q || text.toLowerCase().includes(q);

  const isCustomGroupFilter =
    deviceFilter.startsWith("grp_") && customGroups.some((g) => g.id === deviceFilter);
  const effectiveFilter =
    deviceFilter.startsWith("grp_") && !isCustomGroupFilter ? "all" : deviceFilter;

  const matchesGroupFilter = (deviceId: string) =>
    !isCustomGroupFilter || isDeviceInGroup(deviceId, effectiveFilter);

  const assignableDevices = useMemo<AssignableDeviceSummary[]>(() => {
    const seen = new Set<string>();
    const list: AssignableDeviceSummary[] = [];
    for (const entry of allHostEntries) {
      const id = entry.kind === "connected" ? entry.host.host_id : entry.node.device_id;
      const name = entry.kind === "connected" ? entry.host.host_name : entry.node.display_name;
      const sub = entry.kind === "connected" ? entry.host.host_platform : entry.node.os_platform;
      if (!seen.has(id)) {
        seen.add(id);
        list.push({ id, name, subtitle: sub });
      }
    }
    for (const p of unconnectedDiscovered) {
      if (!seen.has(p.beacon.host_id)) {
        seen.add(p.beacon.host_id);
        list.push({ id: p.beacon.host_id, name: p.beacon.host_name, subtitle: p.addr });
      }
    }
    for (const bm of unconnectedBookmarks) {
      if (!seen.has(bm.host_id)) {
        seen.add(bm.host_id);
        list.push({
          id: bm.host_id,
          name: bm.host_name,
          subtitle: formatBookmarkAddressLabel(bm),
        });
      }
    }
    return list;
  }, [allHostEntries, unconnectedDiscovered, unconnectedBookmarks]);

  const showVmSection =
    effectiveFilter === "all" || effectiveFilter === "vm" || isCustomGroupFilter;
  const showDesktopSection =
    effectiveFilter === "all" || effectiveFilter === "desktop" || isCustomGroupFilter;
  const showPhoneSection =
    effectiveFilter === "all" || effectiveFilter === "phone" || isCustomGroupFilter;
  const showHistorySection =
    effectiveFilter === "all" || effectiveFilter === "history" || isCustomGroupFilter;

  const connectSavedBookmark = (bm: SavedHostBookmark, displayBmName: string) => {
    const peerCode = extractBookmarkPeerCode(bm);
    if (peerCode && (bm.addr.startsWith("peer:") || !bm.addr.trim())) {
      if (onConnectPeerId) {
        onConnectPeerId(peerCode, bm.security_pin);
        return;
      }
      onConnectAddr(displayBmName, `peer:${peerCode}`, false, bm.security_pin);
      return;
    }
    onConnectAddr(displayBmName, bm.addr, false, bm.security_pin);
  };

  const filteredUnconnectedBookmarks = unconnectedBookmarks.filter(
    (bm) =>
      matchesGroupFilter(bm.host_id) &&
      (matchesQuery(resolveDisplayName(bm.host_id, bm.host_name)) ||
        matchesQuery(bm.host_name) ||
        matchesQuery(bm.addr) ||
        matchesQuery(bm.peer_code ?? "") ||
        matchesQuery(formatBookmarkAddressLabel(bm)))
  );

  const mobileFilters = isMobile ? [
    { id: "all", name: t("mobile.filterAll"), count: totalDevices },
    ...customGroups.map(group => ({
      id: group.id, name: group.name,
      count: assignableDevices.filter(device => isDeviceInGroup(device.id, group.id)).length,
    })),
    { id: "vm", name: t("mobile.filterVm"), count: vmHostEntries.length },
    { id: "desktop", name: t("mobile.filterDesktop"), count: totalDesktops },
    { id: "phone", name: t("mobile.filterPhone"), count: totalPhones },
    { id: "history", name: t("mobile.filterHistory"), count: unconnectedDiscovered.length + unconnectedBookmarks.length },
  ] : [];
  const currentFilter = mobileFilters.find(filter => filter.id === effectiveFilter);

  return (
    <div className="kr-devices-layout">
      {/* Desktop Middle Filter Column (matches Desktop prototype) */}
      <aside className="kr-filter-col">
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", padding: "0 6px 8px" }}>
            <span style={{ fontSize: 16, fontWeight: 700, color: "var(--text-strong)" }}>
              {t("mobile.filterTitle")}
            </span>
            <Button variant="outline" size="sm"
              type="button"
              className="kr-btn"
              style={{ height: 26, minHeight: 26, padding: "0 8px", fontSize: 11.5 }}
              onClick={() => setGroupModalOpen(true)}
            >
              <GroupFolderIcon size={13} />
              <span>{t("mobile.groupEditBtn")}</span>
            </Button>
          </div>

          <Button variant="ghost" size="sm"
            className={`kr-filter-btn ${effectiveFilter === "all" ? "active" : ""}`}
            onClick={() => setDeviceFilter("all")}
          >
            <span style={{ fontSize: 13.5, fontWeight: 600 }}>{t("mobile.filterAll")}</span>
            <span style={{ fontSize: 11, color: "var(--text-muted)" }}>
              {t("mobile.filterAllSub", { total: totalDevices, online: onlineDevices })}
            </span>
          </Button>

          {customGroups.map((grp) => {
            const grpCount = assignableDevices.filter((d) => isDeviceInGroup(d.id, grp.id)).length;
            return (
              <Button variant="ghost" size="sm"
                key={grp.id}
                className={`kr-filter-btn ${effectiveFilter === grp.id ? "active" : ""}`}
                onClick={() => setDeviceFilter(grp.id)}
              >
                <span style={{ fontSize: 13.5, fontWeight: 600 }}>{grp.name}</span>
                <span style={{ fontSize: 11, color: "var(--text-muted)" }}>({grpCount})</span>
              </Button>
            );
          })}

          <Button variant="ghost" size="sm"
            className={`kr-filter-btn ${effectiveFilter === "vm" ? "active" : ""}`}
            onClick={() => setDeviceFilter("vm")}
          >
            <span style={{ fontSize: 13.5, fontWeight: 600 }}>{t("mobile.filterVm")}</span>
            <span style={{ fontSize: 11, color: "var(--text-muted)" }}>
              {t("mobile.filterVmSub", { hosts: vmHostEntries.length, vms: totalVms })}
            </span>
          </Button>

          <Button variant="ghost" size="sm"
            className={`kr-filter-btn ${effectiveFilter === "desktop" ? "active" : ""}`}
            onClick={() => setDeviceFilter("desktop")}
          >
            <span style={{ fontSize: 13.5, fontWeight: 600 }}>{t("mobile.filterDesktop")}</span>
            <span style={{ fontSize: 11, color: "var(--text-muted)" }}>
              {t("mobile.filterDesktopSub", { pcs: totalDesktops })}
            </span>
          </Button>

          <Button variant="ghost" size="sm"
            className={`kr-filter-btn ${effectiveFilter === "phone" ? "active" : ""}`}
            onClick={() => setDeviceFilter("phone")}
          >
            <span style={{ fontSize: 13.5, fontWeight: 600 }}>{t("mobile.filterPhone")}</span>
            <span style={{ fontSize: 11, color: "var(--text-muted)" }}>
              {t("mobile.filterPhoneSub", { phones: totalPhones })}
            </span>
          </Button>

          <Button variant="ghost" size="sm"
            className={`kr-filter-btn ${effectiveFilter === "history" ? "active" : ""}`}
            onClick={() => setDeviceFilter("history")}
          >
            <span style={{ fontSize: 13.5, fontWeight: 600 }}>{t("mobile.filterHistory")}</span>
            <span style={{ fontSize: 11, color: "var(--text-muted)" }}>
              {t("mobile.filterHistorySub", {
                nodes: unconnectedDiscovered.length + unconnectedBookmarks.length,
              })}
            </span>
          </Button>
        </div>

        <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
          <Button variant="default" size="sm" className="kr-btn primary" style={{ width: "100%", height: 38 }} onClick={onOpenAddModal}>
            + {t("mobile.addDeviceBtn")}
          </Button>
        </div>
      </aside>

      {/* Main Content Area (Desktop & Mobile unified cards) */}
      <section className={"kr-dashboard kr-scroll" + (isMobile ? " ku-mobile-dashboard" : "")}>
        {/* Mobile Horizontal Filter Chips (matches Mobile prototype top pill strip) */}
        {isMobile ? (
          <div className="ku-mobile-device-bar">
            <div className="flex min-w-0 items-center gap-2">
              <div className="relative min-w-0 flex-1">
                <Search className="pointer-events-none absolute left-3 top-3 size-4 text-muted-foreground" aria-hidden="true" />
                <Input type="search" className="h-10 pl-9" value={searchQuery}
                  onChange={event => setSearchQuery(event.target.value)}
                  placeholder={t("desk.mobileSearch")} aria-label={t("mobile.searchPlaceholder")} />
              </div>
              <Button type="button" className="h-10 gap-1" aria-label={t("mobile.addDeviceBtn")} onClick={onOpenAddModal}>
                <RemoteAssistPlusIcon size={16} />
                {t("mobile.addDeviceShortBtn")}
              </Button>
              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <Button type="button" variant="outline" size="icon" className="size-10"
                    data-device-actions aria-label={t("desk.deviceActions")}>
                    <Ellipsis aria-hidden="true" />{onOpenPortMapping && renderPortMappingBadge(portMappingTotalActiveCount)}
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end" className="ku-mobile-popover min-w-48">
                  <DropdownMenuItem onSelect={() => onRefreshSync()}>
                    <RefreshCw />{t("desk.mobileRefresh")}
                  </DropdownMenuItem>
                  <DropdownMenuItem onSelect={() => setGroupModalOpen(true)}>
                    <GroupFolderIcon size={16} />{t("mobile.groupEditBtn")}
                  </DropdownMenuItem>
                  {(hasWirelessSecondDisplayTarget && onOpenWirelessSecondDisplay || onOpenPortMapping) &&
                    <DropdownMenuSeparator />}
                  {hasWirelessSecondDisplayTarget && onOpenWirelessSecondDisplay && (
                    <DropdownMenuItem onSelect={() => onOpenWirelessSecondDisplay(undefined)}>
                      <WirelessSecondDisplayIcon size={16} />{t("secondDisplay.title")}
                    </DropdownMenuItem>
                  )}
                  {onOpenPortMapping && (
                    <DropdownMenuItem onSelect={() => onOpenPortMapping(undefined)}>
                      <PortMappingIcon size={16} />{t("portMapping.panelTitle")}
                      {renderPortMappingBadge(portMappingTotalActiveCount)}
                    </DropdownMenuItem>
                  )}
                </DropdownMenuContent>
              </DropdownMenu>
            </div>
            <div className="flex min-w-0 flex-wrap items-center justify-between gap-x-2 gap-y-1">
              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <Button type="button" variant="ghost" data-device-filter
                    className="h-10 min-w-0 max-w-full gap-1.5 px-1.5 text-sm"
                    aria-label={t("desk.filterMobile") + ": " + currentFilter?.name}>
                    <span className="truncate">{currentFilter?.name}</span>
                    <span className="tabular-nums text-muted-foreground">{currentFilter?.count}</span>
                    <ChevronDown aria-hidden="true" />
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="start" className="ku-mobile-popover min-w-60">
                  <DropdownMenuLabel>{t("desk.filterMobile")}</DropdownMenuLabel>
                  <DropdownMenuRadioGroup value={effectiveFilter} onValueChange={setDeviceFilter}>
                    {mobileFilters.map(({id, name, count}) => (
                      <DropdownMenuRadioItem key={id} value={id}>
                        <span className="min-w-0 flex-1 break-words">{name}</span>
                        <span className="tabular-nums text-muted-foreground">{count}</span>
                      </DropdownMenuRadioItem>
                    ))}
                  </DropdownMenuRadioGroup>
                </DropdownMenuContent>
              </DropdownMenu>
              {agentHostStatus?.supported && (
                <Button type="button" variant="ghost" size="sm" data-host-privacy
                  title={t("mobile.agentQuickManage")} className="h-auto min-h-10 max-w-full gap-1.5 whitespace-normal px-1 text-xs font-normal text-muted-foreground"
                  onClick={onOpenAgentSettings}>
                  <span className={"size-2 shrink-0 rounded-full " + (agentHostStatus.listening ? "bg-emerald-600" : "bg-muted-foreground/60")} />
                  {agentHostStatus.listening
                    ? t("mobile.agentQuickReady", { port: agentHostStatus.krp_port })
                    : t("mobile.agentQuickPaused")}
                  <span aria-hidden="true">›</span>
                </Button>
              )}
            </div>
          </div>
        ) : (
          <div className="kr-toolbar" style={{ flexWrap: "wrap" }}>
            <div style={{ flex: "1 1 160px", minWidth: 140, position: "relative", display: "flex", alignItems: "center" }}>
              <span style={{ position: "absolute", left: 11, color: "var(--text-muted)", pointerEvents: "none", display: "flex" }}>
                <SearchIcon size={15} />
              </span>
              <Input
                className="kr-input"
                style={{ paddingLeft: 34 }}
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                placeholder={t("mobile.searchPlaceholder")}
              />
            </div>
            <Button variant="default" size="sm"
              type="button"
              className="kr-btn primary"
              title={t("mobile.addDeviceBtn")}
              aria-label={t("mobile.addDeviceBtn")}
              onClick={onOpenAddModal}
              style={{ height: 36, padding: "0 10px", gap: 4, flexShrink: 0 }}
            >
              <RemoteAssistPlusIcon size={14} />
              <span>{t("mobile.addDeviceShortBtn")}</span>
            </Button>
            {hasWirelessSecondDisplayTarget && onOpenWirelessSecondDisplay && (
              <Button variant="outline" size="sm"
                type="button"
                className="kr-btn"
                title={t("secondDisplay.title")}
                aria-label={t("secondDisplay.title")}
                onClick={() => onOpenWirelessSecondDisplay(undefined)}
                style={{ height: 36, padding: "0 10px", gap: 5, flexShrink: 0 }}
              >
                <WirelessSecondDisplayIcon size={15} />
                <span className="kr-hide-mobile">{t("secondDisplay.shortBtn")}</span>
              </Button>
            )}
            {onOpenPortMapping && (
              <Button variant="outline" size="sm"
                type="button"
                className="kr-btn"
                title={t("portMapping.panelTitle")}
                aria-label={t("portMapping.panelTitle")}
                onClick={() => onOpenPortMapping(undefined)}
                style={{ height: 36, padding: "0 10px", gap: 5, flexShrink: 0 }}
              >
                <PortMappingIcon size={14} />
                <span>{t("portMapping.entryBtn")}</span>
                {renderPortMappingBadge(portMappingTotalActiveCount)}
              </Button>
            )}
            <Button variant="outline" size="sm"
              type="button"
              className="kr-btn"
              onClick={() => setGroupModalOpen(true)}
              style={{ height: 36, padding: "0 10px", gap: 5, flexShrink: 0 }}
            >
              <GroupFolderIcon size={14} />
              <span>{t("mobile.groupEditBtn")}</span>
            </Button>
            <Button variant="outline" size="sm" type="button" className="kr-btn" onClick={onRefreshSync} style={{ height: 36, padding: "0 10px", flexShrink: 0 }}>
              {t("mobile.batchControlsBtn")}
            </Button>
          </div>
        )}

        {/* Cloud Auto-Discovery Hero Banner if neither signed in nor Private Cloud configured */}
        {!account?.signed_in && !privateCloud?.enabled && (
          <Card className="gap-4 p-4">
            <div>
              <h3 className="text-sm font-semibold">{t(isMobile ? "desk.guestDevices" : "hosts.signInPromptTitle")}</h3>
              <p className="mt-1 text-sm leading-5 text-muted-foreground">{t(isMobile ? "desk.guestOptions" : "hosts.signInPromptDesc")}</p>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              {!isMobile && (
                <Button type="button" onClick={() => onOpenAuthModal("qr")}>{t("kuku.modeQrTab")}</Button>
              )}
              <Button type="button" variant={isMobile ? "default" : "outline"} onClick={() => onOpenAuthModal("login")}>
                {t("app.modeLogin")}
              </Button>
              <Button type="button" variant="outline" onClick={() => onOpenAuthModal("register")}>
                {t("app.modeRegister")}
              </Button>
              <Button type="button" variant="ghost" onClick={() => onOpenAuthModal("private")}>
                {t("app.modePrivate")}
              </Button>
            </div>
          </Card>
        )}

        {/* Section 1: Grouped KuKuVM Emulator Hosts */}
        {showVmSection &&
          vmHostEntries
            .filter((entry) => {
              const id = entry.kind === "connected" ? entry.host.host_id : entry.node.device_id;
              if (!matchesGroupFilter(id)) return false;
              const name = entry.kind === "connected" ? entry.host.host_name : entry.node.display_name;
              const targets = entry.kind === "connected" ? entry.host.targets : entry.node.targets;
              return matchesQuery(name) || targets.some((tg) => matchesQuery(tg.name));
            })
            .map((entry) => {
              const groupId = entry.kind === "connected" ? entry.host.host_id : entry.node.device_id;
              const hostName = entry.kind === "connected" ? entry.host.host_name : entry.node.display_name;
              const subLine =
                entry.kind === "connected"
                  ? transportBadgeText(
                      t,
                      entry.host.transport_kind,
                      entry.host.rtt_ms,
                      isMobile,
                      isHostOnLan(entry.host)
                    )
                  : entry.node.online
                  ? t("hosts.targetsCount", { count: entry.node.targets.length })
                  : t("hosts.nodeOffline");
              const targets = entry.kind === "connected" ? entry.host.targets : entry.node.targets;
              const onlineCount = targets.filter((tg) => tg.status === "running" || tg.status === "online").length;
              const isHostOffline = entry.kind === "cloud" && !entry.node.online;
              const isCollapsed = collapsedGroups[groupId] ?? isHostOffline;

              return (
                <div key={groupId} className="kr-host-group">
                  <div
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: 10,
                      cursor: "pointer",
                    }}
                    onClick={() => toggleGroupCollapse(groupId, isHostOffline)}
                  >
                    <div style={{ display: "flex", alignItems: "center", gap: 10, minWidth: 0 }}>
                      <KukuLogo size={32} />
                      <div style={{ minWidth: 0 }}>
                        <div style={{ fontSize: 14, fontWeight: 700, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                          {hostName}
                        </div>
                        <div style={{ fontSize: 11.5, color: "var(--text-secondary)" }}>{subLine}</div>
                      </div>
                    </div>
                    <div style={{ display: "flex", alignItems: "center", gap: 8, flexShrink: 0 }}>
                      {discoveredById.has(groupId) && (
                        <span className="kr-status-pill online">{t("hosts.lanReadyBadge")}</span>
                      )}
                      <span className={`kr-status-pill ${onlineCount > 0 ? "online" : "offline"}`}>
                        {t("mobile.hostGroupOnline", { online: onlineCount, total: targets.length })}
                      </span>
                      <span style={{ fontSize: 13, color: "var(--text-secondary)" }}>{isCollapsed ? "▸" : "▾"}</span>
                    </div>
                  </div>

                  {!isCollapsed && (
                    <>
                      <div className="kr-vm-grid">
                        {targets
                          .filter((tg) => matchesQuery(hostName) || matchesQuery(tg.name))
                          .map((tg) => {
                            const isLive = tg.status === "running" || tg.status === "online";
                            const thumb =
                              entry.kind === "connected"
                                ? thumbnails[`${entry.host.host_id}:${tg.id}`]
                                : undefined;
                            const openTargetFromCard = () => {
                              if (entry.kind === "connected") {
                                onEnterVmControl(entry.host.host_id, tg);
                              } else if (entry.node.online) {
                                onEnterCloudTarget(entry.node, tg.id, "window");
                              } else {
                                triggerHapticSafe("light");
                                onShowToast?.(t("hosts.offlineTapManageHint"));
                                openManageSheet({ kind: "cloud", node: entry.node, isDesktop: false });
                              }
                            };

                            const vmRowKey =
                              entry.kind === "connected"
                                ? `vm:${entry.host.host_id}:${tg.id}`
                                : `vmcloud:${entry.node.device_id}:${tg.id}`;
                            return (
                              <SwipeableDeviceRow
                                key={tg.id}
                                rowKey={vmRowKey}
                                openKey={swipedRowKey}
                                onOpenKeyChange={setSwipedRowKey}
                                deleting={deletingRowKey === vmRowKey}
                                manageLabel={t("hosts.manageAction")}
                                deleteLabel={
                                  entry.kind === "connected"
                                    ? t("hosts.disconnectBtn")
                                    : t("hosts.deleteAction")
                                }
                                onManage={() => {
                                  if (entry.kind === "connected") {
                                    openManageSheet({
                                      kind: "connected",
                                      host: entry.host,
                                      target: tg,
                                      isDesktop: false,
                                    });
                                  } else {
                                    openManageSheet({
                                      kind: "cloud",
                                      node: entry.node,
                                      isDesktop: false,
                                    });
                                  }
                                }}
                                onDelete={() => {
                                  if (entry.kind === "connected") {
                                    openManageSheet(
                                      {
                                        kind: "connected",
                                        host: entry.host,
                                        target: tg,
                                        isDesktop: false,
                                      },
                                      true
                                    );
                                  } else {
                                    openManageSheet(
                                      {
                                        kind: "cloud",
                                        node: entry.node,
                                        isDesktop: false,
                                      },
                                      true
                                    );
                                  }
                                }}
                                onTap={openTargetFromCard}
                              >
                              <div className="kr-vm-card kr-mobile-direct-card">
                                <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                                  <div style={{ display: "flex", alignItems: "center", gap: 9, minWidth: 0 }}>
                                    <span className="kr-show-mobile" style={{ flexShrink: 0 }}>
                                      <KukuLogo size={26} />
                                    </span>
                                    <div style={{ minWidth: 0 }}>
                                      <div style={{ fontSize: 13.5, fontWeight: 600, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                                        {tg.name}
                                      </div>
                                      <div className="kr-show-mobile" style={{ fontSize: 11, color: "var(--text-muted)" }}>
                                        {tg.resolution[0]}×{tg.resolution[1]} · {tg.refresh_rate}Hz
                                      </div>
                                    </div>
                                  </div>
                                  <div style={{ display: "flex", alignItems: "center", gap: 6, flexShrink: 0 }}>
                                    <span className={`kr-status-pill ${isLive ? "online" : "offline"}`}>
                                      {isLive ? t("hosts.onlineLabel") : t("hosts.nodeOffline")}
                                    </span>
                                    <span className="kr-show-mobile" style={{ fontSize: 14, color: "var(--text-muted)" }}>
                                      ›
                                    </span>
                                  </div>
                                </div>

                                <div
                                  role="button"
                                  tabIndex={0}
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    openTargetFromCard();
                                  }}
                                  onKeyDown={(e) => {
                                    if (e.key === "Enter" || e.key === " ") {
                                      e.preventDefault();
                                      openTargetFromCard();
                                    }
                                  }}
                                  className={`kr-vm-preview kr-hide-mobile ${isLive && thumb ? "has-thumb" : isLive ? "" : "offline"}`}
                                  style={{ cursor: "pointer" }}
                                >
                                  {isLive && thumb ? (
                                    <img src={thumb} alt={tg.name} className="kr-vm-thumb-img" />
                                  ) : isLive ? (
                                    <div
                                      style={{
                                        width: "100%",
                                        height: "100%",
                                        display: "flex",
                                        alignItems: "center",
                                        justifyContent: "center",
                                      }}
                                    >
                                      <KukuLogo size={38} />
                                    </div>
                                  ) : (
                                    <div
                                      style={{
                                        width: "100%",
                                        height: "100%",
                                        display: "flex",
                                        alignItems: "center",
                                        justifyContent: "center",
                                      }}
                                    >
                                      <OfflineScreenArt size={42} />
                                    </div>
                                  )}
                                </div>

                                {/* Desktop Only: Remote Control + Outer Boot/Stop Buttons (hidden on mobile per UX spec) */}
                                <div className="kr-hide-mobile" style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                                  {entry.kind === "connected" ? (
                                    <>
                                      <Button variant="default" size="sm"
                                        className="kr-btn primary"
                                        style={{ flex: 1 }}
                                        onClick={() => onEnterVmControl(entry.host.host_id, tg)}
                                      >
                                        {t("hosts.watchStream")}
                                      </Button>
                                      {tg.capabilities.android?.supports_vm_lifecycle && (
                                        <Button variant="outline" size="sm"
                                          className="kr-btn"
                                          onClick={() =>
                                            onControlTarget(entry.host.host_id, tg.id, isLive ? "stop" : "start")
                                          }
                                        >
                                          {isLive ? t("hosts.stopTarget") : t("hosts.startTarget")}
                                        </Button>
                                      )}
                                    </>
                                  ) : (
                                    <Button variant="default" size="sm"
                                      className="kr-btn primary"
                                      style={{ width: "100%" }}
                                      disabled={!entry.node.online || connecting}
                                      onClick={() => onEnterCloudTarget(entry.node, tg.id, "window")}
                                    >
                                      {t("hosts.watchStream")}
                                    </Button>
                                  )}
                                </div>
                              </div>
                              </SwipeableDeviceRow>
                            );
                          })}
                      </div>

                      {entry.kind === "connected" && (
                        <div style={{ display: "flex", justifyContent: "flex-end", gap: 10, fontSize: 11.5 }}>
                          <Button variant="outline" size="sm" className="kr-btn" onClick={() => onRefreshHostTargets(entry.host.host_id)}>
                            {t("hosts.refreshBtn")}
                          </Button>
                          <Button variant="destructive" size="sm" className="kr-btn danger" onClick={() => onDisconnectHost(entry.host.host_id)}>
                            {t("hosts.disconnectBtn")}
                          </Button>
                        </div>
                      )}
                    </>
                  )}
                </div>
              );
            })}

        {/* Section 1.5: Windows & macOS Controlled Desktop PCs */}
        {showDesktopSection && desktopHostEntries.length > 0 && (
          <div className="kr-phone-grid">
            {desktopHostEntries
              .filter((entry) => {
                const id = entry.kind === "connected" ? entry.host.host_id : entry.node.device_id;
                if (!matchesGroupFilter(id)) return false;
                const lbl = entry.kind === "connected" ? entry.host.host_name : entry.node.display_name;
                return matchesQuery(lbl);
              })
              .map((entry) => {
                if (entry.kind === "connected") {
                  const targets = entry.host.targets;
                  const primaryTarget = targets[0];
                  const thumb = primaryTarget
                    ? thumbnails[`${entry.host.host_id}:${primaryTarget.id}`]
                    : undefined;
                  const connRowKey = `conn:${entry.host.host_id}`;
                  const displayHostName = resolveDisplayName(entry.host.host_id, entry.host.host_name);
                  return (
                    <SwipeableDeviceRow
                      key={entry.host.host_id}
                      rowKey={connRowKey}
                      openKey={swipedRowKey}
                      onOpenKeyChange={setSwipedRowKey}
                      deleting={deletingRowKey === connRowKey}
                      manageLabel={t("hosts.manageAction")}
                      deleteLabel={t("hosts.disconnectBtn")}
                      onManage={() => {
                        if (primaryTarget) {
                          openManageSheet({
                            kind: "connected",
                            host: entry.host,
                            target: primaryTarget,
                            isDesktop: true,
                          });
                        }
                      }}
                      onDelete={() => {
                        if (primaryTarget) {
                          openManageSheet(
                            {
                              kind: "connected",
                              host: entry.host,
                              target: primaryTarget,
                              isDesktop: true,
                            },
                            true
                          );
                        } else {
                          onDisconnectHost(entry.host.host_id);
                        }
                      }}
                      onTap={() => {
                        if (primaryTarget) onEnterVmControl(entry.host.host_id, primaryTarget);
                      }}
                    >
                    <div className="kr-phone-card kr-mobile-direct-card">
                      <div
                        className="kr-phone-thumb kr-hide-mobile"
                        style={{ overflow: "hidden", cursor: primaryTarget ? "pointer" : "default" }}
                        onClick={() => {
                          if (primaryTarget) onEnterVmControl(entry.host.host_id, primaryTarget);
                        }}
                      >
                        {thumb ? (
                          <img
                            src={thumb}
                            alt={displayHostName}
                            style={{ width: "100%", height: "100%", objectFit: "cover", display: "block" }}
                          />
                        ) : (
                          <DeviceGlyph marker={markerForDevice(entry)} size={26} />
                        )}
                      </div>
                      <span className="kr-mobile-device-badge kr-show-mobile">
                        <DeviceGlyph marker={markerForDevice(entry)} size={20} />
                      </span>
                      <div style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column", gap: 6 }}>
                        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 6, minWidth: 0 }}>
                          <span style={{ flex: "1 1 auto", minWidth: 0, fontSize: 13.5, fontWeight: 700, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                            {displayHostName}
                          </span>
                          <div style={{ display: "flex", alignItems: "center", gap: 5, flexShrink: 0 }}>
                            {(() => {
                              const chip = resolveHostTransportSummary(t, entry.host, {
                                compact: true,
                                includeRtt: true,
                              });
                              return (
                                <span className={`kr-pro-transport-chip ${chip.tone}`}>
                                  {chip.label}
                                </span>
                              );
                            })()}
                            <Button variant="ghost" size="sm"
                              type="button"
                              className="kr-show-mobile ku-row-more" aria-label={t("desk.mobileManage")}
                              onClick={(e) => {
                                e.stopPropagation();
                                if (primaryTarget) {
                                  openManageSheet({
                                    kind: "connected",
                                    host: entry.host,
                                    target: primaryTarget,
                                    isDesktop: true,
                                  });
                                }
                              }}
                            >
                              <Ellipsis aria-hidden="true" />
                            </Button>
                          </div>
                        </div>
                        <div className="kr-show-mobile" style={{ fontSize: 11.5, color: "var(--text-secondary)", alignItems: "center", justifyContent: "space-between" }}>
                          <span>{t("hosts.bgKeepaliveHint")}</span>
                          <span style={{ color: "var(--accent-text)", fontWeight: 600 }}>{t("hosts.tapToControl")} ›</span>
                        </div>
                        <div className="kr-hide-mobile" style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                          {targets.map((tg) => (
                            <Button variant="default" size="sm"
                              key={tg.id}
                              className="kr-btn primary"
                              onClick={() => onEnterVmControl(entry.host.host_id, tg)}
                            >
                              {targets.length > 1 ? tg.name : t("hosts.watchStream")}
                            </Button>
                          ))}
                          {primaryTarget && (
                            <>
                              {isDesktopTargetSecondDisplayEligible(primaryTarget) &&
                                onOpenWirelessSecondDisplay && (
                                  <Button variant="outline" size="sm"
                                    className="kr-btn"
                                    onClick={() => onOpenWirelessSecondDisplay(entry.host.host_id)}
                                  >
                                    {t("secondDisplay.shortBtn")}
                                  </Button>
                                )}
                              {onOpenPortMapping && (
                                <Button variant="outline" size="sm"
                                  type="button"
                                  className="kr-btn"
                                  style={{ gap: 5 }}
                                  onClick={() => onOpenPortMapping(entry.host.host_id)}
                                >
                                  <span>{t("portMapping.entryBtn")}</span>
                                  {renderPortMappingBadge(
                                    portMappingActiveCountByDevice?.[entry.host.host_id] ?? 0
                                  )}
                                </Button>
                              )}
                              <Button variant="outline" size="sm"
                                className="kr-btn"
                                onClick={() => onSelectConnectedTarget(entry.host, primaryTarget, "terminal")}
                              >
                                {t("terminal.toolRemoteTerminal")}
                              </Button>
                              <Button variant="outline" size="sm"
                                className="kr-btn"
                                onClick={() => onSelectConnectedTarget(entry.host, primaryTarget, "transfer")}
                              >
                                {t("mobile.tabTools")}
                              </Button>
                            </>
                          )}
                          <Button variant="destructive" size="sm" className="kr-btn danger" onClick={() => onDisconnectHost(entry.host.host_id)}>
                            {t("hosts.disconnectBtn")}
                          </Button>
                        </div>
                      </div>
                    </div>
                    </SwipeableDeviceRow>
                  );
                }

                const n = entry.node;
                const canStreamDesktop = n.online && n.krp_port > 0;
                const cloudRowKey = `cloud:${n.device_id}`;
                const displayNodeName = resolveDisplayName(n.device_id, n.display_name);
                return (
                  <SwipeableDeviceRow
                    key={n.device_id}
                    rowKey={cloudRowKey}
                    openKey={swipedRowKey}
                    onOpenKeyChange={setSwipedRowKey}
                    deleting={deletingRowKey === cloudRowKey}
                    manageLabel={t("hosts.manageAction")}
                    deleteLabel={t("hosts.deleteAction")}
                    onManage={() => openManageSheet({ kind: "cloud", node: n, isDesktop: true })}
                    onDelete={() => openManageSheet({ kind: "cloud", node: n, isDesktop: true }, true)}
                    onTap={() => {
                      if (canStreamDesktop) {
                        onConnectCloudNode(n, n.targets[0]?.id);
                      } else {
                        triggerHapticSafe("light");
                        onShowToast?.(
                          n.online ? t("hosts.hostPausedTapHint") : t("hosts.offlineTapManageHint")
                        );
                        openManageSheet({ kind: "cloud", node: n, isDesktop: true });
                      }
                    }}
                  >
                  <div className="kr-phone-card kr-mobile-direct-card">
                    <div className="kr-phone-thumb kr-hide-mobile">
                      {n.online ? <DeviceGlyph marker={markerForDevice(entry)} size={26} /> : <OfflineScreenArt size={26} />}
                    </div>
                    <span className="kr-mobile-device-badge kr-show-mobile">
                      <DeviceGlyph marker={markerForDevice(entry)} size={20} />
                    </span>
                    <div style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column", gap: 6 }}>
                      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 6 }}>
                        <span className="grid min-w-0 gap-0.5">
<span style={{ fontSize: 13.5, fontWeight: 700, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                          {displayNodeName}
                        </span>
                            <span className="kr-show-mobile truncate text-xs text-muted-foreground">{markerCaption(markerForDevice(entry), n.os_platform)}</span>
                          </span>
                        <div style={{ display: "flex", alignItems: "center", gap: 6, flexShrink: 0 }}>
                          <span className={`kr-status-pill ${n.online ? "online" : "offline"}`}>
                            {n.online ? t("hosts.onlineLabel") : t("hosts.nodeOffline")}
                          </span>
                          <Button variant="ghost" size="sm"
                            type="button"
                            className="kr-show-mobile ku-row-more" aria-label={t("desk.mobileManage")}
                            onClick={(e) => {
                              e.stopPropagation();
                              openManageSheet({
                                kind: "cloud",
                                node: n,
                                isDesktop: true,
                              });
                            }}
                          >
                            <Ellipsis aria-hidden="true" />
                          </Button>
                        </div>
                      </div>
                      {n.online && n.krp_port <= 0 && (
                        <div style={{ fontSize: 11.5, color: "var(--text-muted)" }}>
                          {t("kuku.desktopSignedInNoHost")}
                        </div>
                      )}
                      <div className="kr-hide-mobile" style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                        {canWakeCloudNode(n) ? (
                          <Button
                            type="button"
                            variant="default"
                            size="sm"
                            className="kr-btn primary"
                            disabled={wakingDeviceId === n.device_id}
                            onClick={() => void triggerWolForNode(n)}
                          >
                            {wakingDeviceId === n.device_id ? (
                              <LoaderCircle className="size-3.5 animate-spin" aria-hidden="true" />
                            ) : (
                              <Power className="size-3.5" aria-hidden="true" />
                            )}
                            <span>
                              {wakingDeviceId === n.device_id
                                ? t("bento.wolWakingBtn")
                                : t("bento.wolWakeBtn")}
                            </span>
                          </Button>
                        ) : (
                          <Button variant="default" size="sm"
                            className="kr-btn primary"
                            disabled={!canStreamDesktop || connecting}
                            onClick={() => onConnectCloudNode(n, n.targets[0]?.id)}
                          >
                            {t("hosts.watchStream")}
                          </Button>
                        )}
                        {canStreamDesktop &&
                          isMeshNodeSecondDisplayEligible(n) &&
                          onOpenWirelessSecondDisplay && (
                            <Button variant="outline" size="sm"
                              className="kr-btn"
                              disabled={connecting}
                              onClick={() => onOpenWirelessSecondDisplay(n.device_id)}
                            >
                              {t("secondDisplay.shortBtn")}
                            </Button>
                          )}
                        {onOpenPortMapping && (
                          <Button variant="outline" size="sm"
                            type="button"
                            className="kr-btn"
                            disabled={connecting}
                            style={{ gap: 5 }}
                            onClick={() => onOpenPortMapping(n.device_id)}
                          >
                            <span>{t("portMapping.entryBtn")}</span>
                            {renderPortMappingBadge(
                              portMappingActiveCountByDevice?.[n.device_id] ?? 0
                            )}
                          </Button>
                        )}
                      </div>
                    </div>
                  </div>
                  </SwipeableDeviceRow>
                );
              })}
          </div>
        )}

        {/* Section 2: Physical Android Phones & Tablets + LAN / Saved Peers */}
        {(showPhoneSection || showHistorySection) && (
          <div className="kr-phone-grid">
            {showPhoneSection &&
              phoneHostEntries
                .filter((entry) => {
                  const id = entry.kind === "connected" ? entry.host.host_id : entry.node.device_id;
                  if (!matchesGroupFilter(id)) return false;
                  const lbl = entry.kind === "connected" ? entry.host.host_name : entry.node.display_name;
                  return matchesQuery(lbl);
                })
                .map((entry) => {
                  if (entry.kind === "connected") {
                    const tg = entry.host.targets[0];
                    const isActive = activeHostId === entry.host.host_id && activeTargetId === tg?.id;
                    const canBlackout = supportsCaptureExcludedPrivacyBlackout(tg, entry.host);
                    const phoneThumb = tg ? thumbnails[`${entry.host.host_id}:${tg.id}`] : undefined;

                    const connPhoneRowKey = `conn:${entry.host.host_id}`;
                    const displayPhoneHost = resolveDisplayName(entry.host.host_id, entry.host.host_name);
                    return (
                      <SwipeableDeviceRow
                        key={entry.host.host_id}
                        rowKey={connPhoneRowKey}
                        openKey={swipedRowKey}
                        onOpenKeyChange={setSwipedRowKey}
                        deleting={deletingRowKey === connPhoneRowKey}
                        manageLabel={t("hosts.manageAction")}
                        deleteLabel={t("hosts.disconnectBtn")}
                        onManage={() => {
                          if (tg) {
                            openManageSheet({
                              kind: "connected",
                              host: entry.host,
                              target: tg,
                              isDesktop: false,
                            });
                          }
                        }}
                        onDelete={() => {
                          if (tg) {
                            openManageSheet(
                              {
                                kind: "connected",
                                host: entry.host,
                                target: tg,
                                isDesktop: false,
                              },
                              true
                            );
                          } else {
                            onDisconnectHost(entry.host.host_id);
                          }
                        }}
                        onTap={() => {
                          if (tg) onSelectConnectedTarget(entry.host, tg, "stage");
                        }}
                      >
                      <div className="kr-phone-card kr-mobile-direct-card">
                        <div className="kr-phone-thumb kr-hide-mobile" style={{ overflow: "hidden" }}>
                          {phoneThumb ? (
                            <img
                              src={phoneThumb}
                              alt={displayPhoneHost}
                              style={{ width: "100%", height: "100%", objectFit: "cover", display: "block" }}
                            />
                          ) : (
                            <DeviceGlyph marker={markerForDevice(entry)} size={24} />
                          )}
                        </div>
                        <span className="kr-mobile-device-badge kr-show-mobile">
                          <DeviceGlyph marker={markerForDevice(entry)} size={20} />
                        </span>
                        <div style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column", gap: 6 }}>
                          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 6 }}>
                            <span style={{ fontSize: 13.5, fontWeight: 700, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                              {displayPhoneHost}
                            </span>
                            <div style={{ display: "flex", alignItems: "center", gap: 5, flexShrink: 0 }}>
                              {(() => {
                                const chip = resolveHostTransportSummary(t, entry.host, {
                                  compact: true,
                                  includeRtt: true,
                                });
                                return (
                                  <span className={`kr-pro-transport-chip ${chip.tone}`}>
                                    {chip.label}
                                  </span>
                                );
                              })()}
                              <Button variant="ghost" size="sm"
                                type="button"
                                className="kr-show-mobile ku-row-more" aria-label={t("desk.mobileManage")}
                                onClick={(e) => {
                                  e.stopPropagation();
                                  if (tg) {
                                    openManageSheet({
                                      kind: "connected",
                                      host: entry.host,
                                      target: tg,
                                      isDesktop: false,
                                    });
                                  }
                                }}
                              >
                                <Ellipsis aria-hidden="true" />
                              </Button>
                            </div>
                          </div>
                          <div className="kr-show-mobile" style={{ fontSize: 11.5, color: "var(--text-secondary)", alignItems: "center", justifyContent: "space-between" }}>
                            <span>{t("hosts.bgKeepaliveHint")}</span>
                            <span style={{ color: "var(--accent-text)", fontWeight: 600 }}>{t("hosts.tapToControl")} ›</span>
                          </div>
                          <div className="kr-hide-mobile" style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                            {tg && (
                              <>
                                <Button variant="outline" size="sm"
                                  className={`kr-btn ${isActive ? "active" : "primary"}`}
                                  onClick={() => onSelectConnectedTarget(entry.host, tg, "stage")}
                                >
                                  {isActive ? t("hosts.watching") : t("hosts.watchStream")}
                                </Button>
                                <Button variant="outline" size="sm"
                                  className="kr-btn"
                                  onClick={() => onSelectConnectedTarget(entry.host, tg, "transfer")}
                                >
                                  {t("mobile.tabTools")}
                                </Button>
                              </>
                            )}
                            {canBlackout && tg && (
                              <Button variant="outline" size="sm"
                                className="kr-btn"
                                onClick={() => onControlTarget(entry.host.host_id, tg.id, "blackout_on")}
                              >
                                {t("hosts.blackoutOn")}
                              </Button>
                            )}
                            <Button variant="destructive" size="sm" className="kr-btn danger" onClick={() => onDisconnectHost(entry.host.host_id)}>
                              {t("hosts.disconnectBtn")}
                            </Button>
                          </div>
                        </div>
                      </div>
                      </SwipeableDeviceRow>
                    );
                  }

                  const n = entry.node;
                  const cloudPhoneRowKey = `cloud:${n.device_id}`;
                  const displayPhoneNode = resolveDisplayName(n.device_id, n.display_name);
                  return (
                    <SwipeableDeviceRow
                      key={n.device_id}
                      rowKey={cloudPhoneRowKey}
                      openKey={swipedRowKey}
                      onOpenKeyChange={setSwipedRowKey}
                      deleting={deletingRowKey === cloudPhoneRowKey}
                      manageLabel={t("hosts.manageAction")}
                      deleteLabel={t("hosts.deleteAction")}
                      onManage={() => openManageSheet({ kind: "cloud", node: n, isDesktop: false })}
                      onDelete={() => openManageSheet({ kind: "cloud", node: n, isDesktop: false }, true)}
                      onTap={() => {
                        if (n.online) {
                          onConnectCloudNode(n);
                        } else {
                          triggerHapticSafe("light");
                          onShowToast?.(t("hosts.offlineTapManageHint"));
                          openManageSheet({ kind: "cloud", node: n, isDesktop: false });
                        }
                      }}
                    >
                    <div className="kr-phone-card kr-mobile-direct-card">
                      <div className="kr-phone-thumb kr-hide-mobile">
                        {n.online ? <DeviceGlyph marker={markerForDevice(entry)} size={24} /> : <OfflineScreenArt size={26} />}
                      </div>
                      <span className="kr-mobile-device-badge kr-show-mobile">
                        <DeviceGlyph marker={markerForDevice(entry)} size={20} />
                      </span>
                      <div style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column", gap: 6 }}>
                        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 6 }}>
                          <span className="grid min-w-0 gap-0.5">
<span style={{ fontSize: 13.5, fontWeight: 700, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                            {displayPhoneNode}
                          </span>
                            <span className="kr-show-mobile truncate text-xs text-muted-foreground">{markerCaption(markerForDevice(entry), n.os_platform)}</span>
                          </span>
                          <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                            <span className={`kr-status-pill ${n.online ? "online" : "offline"}`}>
                              {n.online ? t("hosts.onlineLabel") : t("hosts.nodeOffline")}
                            </span>
                            <Button variant="ghost" size="sm"
                              type="button"
                              className="kr-show-mobile ku-row-more" aria-label={t("desk.mobileManage")}
                              onClick={(e) => {
                                e.stopPropagation();
                                openManageSheet({
                                  kind: "cloud",
                                  node: n,
                                  isDesktop: false,
                                });
                              }}
                            >
                              <Ellipsis aria-hidden="true" />
                            </Button>
                          </div>
                        </div>
                        <div className="kr-hide-mobile" style={{ display: "flex", gap: 6 }}>
                          <Button variant="default" size="sm"
                            className="kr-btn primary"
                            disabled={!n.online || connecting}
                            onClick={() => onConnectCloudNode(n)}
                          >
                            {t("hosts.watchStream")}
                          </Button>
                        </div>
                      </div>
                    </div>
                    </SwipeableDeviceRow>
                  );
                })}

            {showHistorySection &&
              unconnectedDiscovered
                .filter(
                  (p) =>
                    matchesGroupFilter(p.beacon.host_id) &&
                    (matchesQuery(resolveDisplayName(p.beacon.host_id, p.beacon.host_name)) ||
                      matchesQuery(p.beacon.host_name) ||
                      matchesQuery(p.addr))
                )
                .map((p) => {
                  const lanRowKey = `lan:${p.beacon.host_id}`;
                  const isDesk = isDesktopPeerPlatform(p.beacon.platform);
                  const displayLanName = resolveDisplayName(p.beacon.host_id, p.beacon.host_name);
                  return (
                  <SwipeableDeviceRow
                    key={p.beacon.host_id}
                    rowKey={lanRowKey}
                    openKey={swipedRowKey}
                    onOpenKeyChange={setSwipedRowKey}
                    deleting={deletingRowKey === lanRowKey}
                    manageLabel={t("hosts.manageAction")}
                    deleteLabel={t("hosts.deleteAction")}
                    onManage={() => openManageSheet({ kind: "discovered", peer: p, isDesktop: isDesk })}
                    onDelete={() => openManageSheet({ kind: "discovered", peer: p, isDesktop: isDesk }, true)}
                    onTap={() => onConnectAddr(displayLanName, p.addr, p.beacon.requires_pin)}
                  >
                  <div className="kr-phone-card kr-mobile-direct-card">
                    <div className="kr-phone-thumb kr-hide-mobile">
                      <DeviceGlyph marker={deviceMarker(p.beacon.platform, undefined, p.beacon.host_name)} size={26} />
                    </div>
                    <span className="kr-mobile-device-badge kr-show-mobile">
                      <DeviceGlyph marker={deviceMarker(p.beacon.platform, undefined, p.beacon.host_name)} size={20} />
                    </span>
                    <div style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column", gap: 6 }}>
                      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 6 }}>
                        <span style={{ fontSize: 13.5, fontWeight: 700, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                          {displayLanName}
                        </span>
                        <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                          <span className="kr-status-pill online">{t("hosts.discoveredLabel")}</span>
                          <Button variant="ghost" size="sm"
                            type="button"
                            className="kr-show-mobile ku-row-more" aria-label={t("desk.mobileManage")}
                            onClick={(e) => {
                              e.stopPropagation();
                              openManageSheet({ kind: "discovered", peer: p, isDesktop: isDesk });
                            }}
                          >
                            <Ellipsis aria-hidden="true" />
                          </Button>
                        </div>
                      </div>
                      <div style={{ fontSize: 11.5, color: "var(--text-secondary)" }}>
                        {p.addr} · {p.beacon.running_count}/{p.beacon.target_count}
                        {p.beacon.requires_pin ? ` · ${t("hosts.pinNeededBadge")}` : ""}
                      </div>
                      <div className="kr-hide-mobile" style={{ display: "flex", gap: 6 }}>
                        <Button variant="default" size="sm"
                          className="kr-btn primary"
                          disabled={connecting}
                          onClick={() => onConnectAddr(displayLanName, p.addr, p.beacon.requires_pin)}
                        >
                          {t("hosts.connectBtn")}
                        </Button>
                      </div>
                    </div>
                  </div>
                  </SwipeableDeviceRow>
                  );
                })}

          </div>
        )}

        {/* Section 3: Recent / Saved Bookmarks (including Peer-ID connections) */}
        {showHistorySection && filteredUnconnectedBookmarks.length > 0 && (
          <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", padding: "2px 2px 0" }}>
              <span style={{ fontSize: 12.5, fontWeight: 700, color: "var(--text-secondary)" }}>
                {t("hosts.recentSavedTitle")} ({filteredUnconnectedBookmarks.length})
              </span>
            </div>
            <div className="kr-phone-grid">
              {filteredUnconnectedBookmarks.map((bm) => {
                const bmRowKey = `bm:${bm.host_id}`;
                const displayBmName = resolveDisplayName(bm.host_id, bm.host_name);
                const addrLabel = formatBookmarkAddressLabel(bm);
                return (
                  <SwipeableDeviceRow
                    key={bm.host_id}
                    rowKey={bmRowKey}
                    openKey={swipedRowKey}
                    onOpenKeyChange={setSwipedRowKey}
                    deleting={deletingRowKey === bmRowKey}
                    manageLabel={t("hosts.manageAction")}
                    deleteLabel={t("hosts.deleteAction")}
                    onManage={() => openManageSheet({ kind: "bookmark", bookmark: bm })}
                    onDelete={() => openManageSheet({ kind: "bookmark", bookmark: bm }, true)}
                    onTap={() => connectSavedBookmark(bm, displayBmName)}
                  >
                  <div className="kr-phone-card kr-mobile-direct-card">
                    <div className="kr-phone-thumb kr-hide-mobile">
                      <DeviceGlyph marker="unknown" size={26} />
                    </div>
                    <span className="kr-mobile-device-badge kr-show-mobile">
                      <DeviceGlyph marker="unknown" size={20} />
                    </span>
                    <div style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column", gap: 6 }}>
                      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 6 }}>
                        <span style={{ fontSize: 13.5, fontWeight: 700, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                          {displayBmName}
                        </span>
                        <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                          <span className="kr-status-pill offline">{t("hosts.bookmarksLabel")}</span>
                          <Button variant="ghost" size="sm"
                            type="button"
                            className="kr-show-mobile ku-row-more" aria-label={t("desk.mobileManage")}
                            onClick={(e) => {
                              e.stopPropagation();
                              openManageSheet({ kind: "bookmark", bookmark: bm });
                            }}
                          >
                            <Ellipsis aria-hidden="true" />
                          </Button>
                        </div>
                      </div>
                      <div style={{ fontSize: 11.5, color: "var(--text-secondary)", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                        {addrLabel}{bm.security_pin ? ` · ${t("proHome.assistFavHasPin")}` : ""}
                      </div>
                      <div className="kr-hide-mobile" style={{ display: "flex", gap: 6 }}>
                        <Button variant="outline" size="sm"
                          className="kr-btn"
                          disabled={connecting}
                          onClick={() => connectSavedBookmark(bm, displayBmName)}
                        >
                          {t("hosts.connectBtn")}
                        </Button>
                      </div>
                    </div>
                  </div>
                  </SwipeableDeviceRow>
                );
              })}
            </div>
          </div>
        )}

        {isMobile && totalDevices > 0 && (q || effectiveFilter !== "all") && (
          <Empty className="ku-device-no-results border-none py-8">
            <EmptyHeader>
              <EmptyMedia variant="icon"><SearchX aria-hidden="true" /></EmptyMedia>
              <EmptyTitle>{t("desk.noFilter")}</EmptyTitle>
            </EmptyHeader>
            <Button type="button" variant="outline" onClick={() => { setDeviceFilter("all"); setSearchQuery(""); }}>
              {t("desk.clearFilter")}
            </Button>
          </Empty>
        )}

        {totalDevices === 0 && account?.signed_in && (
          <div className="kr-card" style={{ fontSize: 12.5, color: "var(--text-secondary)", lineHeight: 1.6 }}>
            {t("hosts.cloudEmptyOnline")}
          </div>
        )}

        {hiddenDeviceKeys.length > 0 && (
          <div style={{ display: "flex", justifyContent: "center", paddingTop: 4 }}>
            <Button variant="outline" size="sm"
              type="button"
              className="kr-btn"
              style={{ height: 30, fontSize: 12, borderRadius: 999 }}
              onClick={() => {
                clearHiddenDevices();
                onShowToast?.(t("hosts.hiddenRestoredToast"));
              }}
            >
              {t("hosts.restoreHiddenBtn", { count: hiddenDeviceKeys.length })}
            </Button>
          </div>
        )}

        {/* Unified Device Management & Delete Bottom Sheet */}
        {mobileDetail && (() => {
          const d = mobileDetail;
          const devId =
            d.kind === "connected"
              ? d.host.host_id
              : d.kind === "cloud"
              ? d.node.device_id
              : d.kind === "discovered"
              ? d.peer.beacon.host_id
              : d.bookmark.host_id;
          const originalName =
            d.kind === "connected"
              ? d.host.host_name
              : d.kind === "cloud"
              ? d.node.display_name
              : d.kind === "discovered"
              ? d.peer.beacon.host_name
              : d.bookmark.host_name;
          const displayTitle = resolveDisplayName(devId, originalName);
          const isDesktop = d.kind === "bookmark" ? true : d.isDesktop;
          const isOnline =
            d.kind === "connected"
              ? true
              : d.kind === "cloud"
              ? d.node.online
              : d.kind === "discovered"
              ? true
              : false;
          const canControl =
            d.kind === "connected"
              ? true
              : d.kind === "cloud"
              ? d.node.online && (!d.isDesktop || d.node.krp_port > 0)
              : true;
          const subline =
            d.kind === "connected"
              ? `${d.target.resolution[0]}×${d.target.resolution[1]} · ${d.target.refresh_rate}Hz`
              : d.kind === "cloud"
              ? d.node.os_platform
              : d.kind === "discovered"
              ? `${d.peer.addr} · ${d.peer.beacon.platform}`
              : formatBookmarkAddressLabel(d.bookmark);

          const closeDetail = () => {
            setMobileDetail(null);
            setSheetDeleteConfirm(false);
          };

          return (
            <Dialog open onOpenChange={open => { if (!open) closeDetail(); }}>
              <DialogContent
                className="ku-device-sheet"
                showCloseButton={false}
                onOpenAutoFocus={event => {
                  event.preventDefault();
                  (event.target as HTMLElement).querySelector<HTMLButtonElement>("[data-sheet-close]")?.focus();
                }}
              >
                <header className="flex min-w-0 items-center gap-3 border-b px-5 py-4">
                  <span className="grid size-10 shrink-0 place-items-center rounded-lg bg-muted" aria-hidden="true">
                    <DeviceGlyph marker={markerForDevice(d)} size={20} />
                  </span>
                  <div className="grid min-w-0 flex-1 gap-1">
                    <DialogTitle className="truncate text-base" title={displayTitle}>{displayTitle}</DialogTitle>
                    <DialogDescription className="flex flex-wrap items-center gap-x-2 text-xs">
                      <span className={isOnline ? "text-emerald-700 dark:text-emerald-400" : undefined}>
                        {isOnline ? t("hosts.onlineLabel") : t("hosts.nodeOffline")}
                      </span>
                      <span className="min-w-0 break-all">{subline}</span>
                      {d.kind === "connected" && (() => {
                        const chip = resolveHostTransportSummary(t, d.host, {
                          compact: false,
                          includeRtt: true,
                        });
                        return (
                          <span className={`kr-pro-transport-chip ${chip.tone}`}>
                            {chip.label}
                          </span>
                        );
                      })()}
                    </DialogDescription>
                  </div>
                  <Button type="button" variant="ghost" size="icon" data-sheet-close
                    aria-label={t("stage.mobileCloseSheet")} onClick={closeDetail}>
                    <X aria-hidden="true" />
                  </Button>
                </header>
                <div className="ku-device-sheet-body min-h-0 overflow-y-auto p-5">
                  {sheetDeleteConfirm ? (
                    <section role="alert" className="grid gap-4">
                      <p className="break-words text-sm leading-6">
                        {d.kind === "connected"
                          ? t("hosts.confirmDisconnectHint", { name: displayTitle })
                          : t("hosts.confirmDeleteDeviceHint", { name: displayTitle })}
                      </p>
                      <div className="grid grid-cols-2 gap-2">
                        <Button variant="outline" autoFocus size="default"
                          type="button"
                          onClick={() => setSheetDeleteConfirm(false)}
                        >
                          {t("common.cancel")}
                        </Button>
                        <Button variant="destructive" size="default"
                          type="button"
                          onClick={() => executeAnimatedDelete(d)}
                        >
                          {d.kind === "connected"
                            ? t("hosts.confirmDisconnectBtn")
                            : t("hosts.confirmDeleteBtn")}
                        </Button>
                      </div>
                    </section>
                  ) : (
                    <div className="grid grid-cols-1 gap-3">
                      {d.kind === "cloud" && canWakeCloudNode(d.node) ? (
                        <div className="grid gap-2.5 rounded-lg border bg-muted/40 p-3">
                          {isNodeWolConfigured(d.node) && (
                            <div className="flex items-center justify-between gap-2 text-xs text-muted-foreground">
                              <span className="shrink-0">{t("bento.specMacAddr")}</span>
                              <span className="min-w-0 truncate font-mono text-foreground">
                                {d.node.wol_macs!.join(", ")}
                              </span>
                            </div>
                          )}
                          <Button
                            type="button"
                            variant="default"
                            size="default"
                            disabled={wakingDeviceId === d.node.device_id}
                            onClick={() => void triggerWolForNode(d.node)}
                          >
                            {wakingDeviceId === d.node.device_id ? (
                              <LoaderCircle className="animate-spin" aria-hidden="true" />
                            ) : (
                              <Power aria-hidden="true" />
                            )}
                            {wakingDeviceId === d.node.device_id
                              ? t("bento.wolWakingBtn")
                              : t("bento.wolWakeBtn")}
                          </Button>
                        </div>
                      ) : d.kind === "cloud" && d.isDesktop && !d.node.online ? (
                        <div className="flex items-center justify-between gap-2 rounded-lg border bg-muted/25 px-3 py-2 text-xs text-muted-foreground">
                          <span className="shrink-0">{t("bento.specMacAddr")}</span>
                          <span className="min-w-0 text-right">
                            {t("hostWol.unconfiguredReadonlyHint")}
                          </span>
                        </div>
                      ) : null}
                      {canControl && (
                        <Button variant="default" size="default"
                          type="button"
                          onClick={() => {
                            setMobileDetail(null);
                            setSheetDeleteConfirm(false);
                            if (d.kind === "connected") {
                              if (d.isDesktop) {
                                onEnterVmControl(d.host.host_id, d.target, false);
                              } else {
                                onSelectConnectedTarget(d.host, d.target, "stage", false);
                              }
                            } else if (d.kind === "cloud") {
                              onConnectCloudNode(d.node, d.node.targets[0]?.id, false);
                            } else if (d.kind === "discovered") {
                              onConnectAddr(displayTitle, d.peer.addr, d.peer.beacon.requires_pin);
                            } else {
                              connectSavedBookmark(d.bookmark, displayTitle);
                            }
                          }}
                        >
                          {isDesktop ? t("proHome.enterDesktopBtn") : t("proHome.enterPhoneBtn")}
                        </Button>
                      )}
                      {(d.kind === "connected" || (d.kind === "cloud" && canControl)) && (
                        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
                          <Button variant="outline" size="default"
                            type="button"
                            onClick={() => {
                              setMobileDetail(null);
                              setSheetDeleteConfirm(false);
                              if (d.kind === "connected") {
                                if (d.isDesktop) {
                                  onEnterVmControl(d.host.host_id, d.target, true);
                                } else {
                                  onSelectConnectedTarget(d.host, d.target, "stage", true);
                                }
                              } else {
                                onConnectCloudNode(d.node, d.node.targets[0]?.id, true);
                              }
                            }}
                          >
                            {t("proHome.toolViewMode")}
                          </Button>

                          <Button variant="outline" size="default"
                            type="button"
                            onClick={() => {
                              setMobileDetail(null);
                              setSheetDeleteConfirm(false);
                              if (d.kind === "connected") {
                                onSelectConnectedTarget(d.host, d.target, "transfer");
                              } else {
                                onEnterCloudTarget(
                                  d.node,
                                  d.node.targets[0]?.id ?? "primary",
                                  "transfer"
                                );
                              }
                            }}
                          >
                            {t("proHome.toolFileTransfer")}
                          </Button>
                        </div>
                      )}
                      <Collapsible className="border-t pt-2">
                        <CollapsibleTrigger asChild>
                          <Button type="button" variant="ghost" className="group w-full justify-between px-1">
                            {t("desk.mobileTools")}
                            <ChevronDown className="group-data-[state=open]:rotate-180" aria-hidden="true" />
                          </Button>
                        </CollapsibleTrigger>
                        <CollapsibleContent className="grid grid-cols-1 gap-2 py-2">
                          {canControl && d.kind !== "connected" && onPromptPasswordConnect && (
                            <Button variant="outline" size="default"
                              type="button"
                              onClick={() => {
                                setMobileDetail(null);
                                setSheetDeleteConfirm(false);
                                if (d.kind === "cloud") {
                                  onPromptPasswordConnect({ label: displayTitle, meshNode: d.node });
                                } else if (d.kind === "discovered") {
                                  onPromptPasswordConnect({ label: displayTitle, addr: d.peer.addr });
                                } else if (d.kind === "bookmark") {
                                  const peerCode = extractBookmarkPeerCode(d.bookmark);
                                  onPromptPasswordConnect({
                                    label: displayTitle,
                                    addr:
                                      d.bookmark.addr ||
                                      (peerCode ? `peer:${peerCode}` : ""),
                                  });
                                }
                              }}
                            >
                              {t("hosts.connectWithPasswordAction")}
                            </Button>
                          )}
                          {isDesktop &&
                            (d.kind === "connected" || (d.kind === "cloud" && canControl)) &&
                            ((d.kind === "connected" && isDesktopTargetSecondDisplayEligible(d.target)) ||
                              (d.kind === "cloud" && isMeshNodeSecondDisplayEligible(d.node))) &&
                            onOpenWirelessSecondDisplay && (
                              <Button variant="outline" size="default"
                                type="button"
                                onClick={() => {
                                  setMobileDetail(null);
                                  setSheetDeleteConfirm(false);
                                  onOpenWirelessSecondDisplay(
                                    d.kind === "connected" ? d.host.host_id : d.node.device_id
                                  );
                                }}
                              >
                                <WirelessSecondDisplayIcon size={15} />
                                <span>{t("secondDisplay.shortBtn")}</span>
                              </Button>
                            )}

                          {(d.kind === "connected" || d.kind === "cloud") && onOpenPortMapping && (
                            <Button variant="outline" size="default"
                              type="button"
                              onClick={() => {
                                setMobileDetail(null);
                                setSheetDeleteConfirm(false);
                                onOpenPortMapping(devId);
                              }}
                            >
                              <PortMappingIcon size={15} />
                              <span>{t("portMapping.entryBtn")}</span>
                              {renderPortMappingBadge(portMappingActiveCountByDevice?.[devId] ?? 0)}
                            </Button>
                          )}

                          {isDesktop && (d.kind === "connected" || d.kind === "cloud") && (
                            <Button variant="outline" size="default"
                              type="button"
                              onClick={() => {
                                setMobileDetail(null);
                                setSheetDeleteConfirm(false);
                                setWebhookModalTarget({
                                  deviceId: devId,
                                  displayName: displayTitle,
                                });
                              }}
                            >
                              <Webhook size={15} aria-hidden="true" />
                              <span>{t("powerWebhook.entryBtn")}</span>
                              {hasActiveDevicePowerWebhook(devId) && (
                                <Badge variant="secondary" className="ml-1 px-1.5 py-0 text-[10px]">
                                  {t("powerWebhook.enabledBadge")}
                                </Badge>
                              )}
                            </Button>
                          )}

                          {isDesktop && (d.kind === "connected" || (d.kind === "cloud" && canControl)) && (
                            <Button variant="outline" size="default"
                              type="button"
                              onClick={() => {
                                setMobileDetail(null);
                                setSheetDeleteConfirm(false);
                                if (d.kind === "connected") {
                                  onSelectConnectedTarget(d.host, d.target, "terminal");
                                } else {
                                  onEnterCloudTarget(
                                    d.node,
                                    d.node.targets[0]?.id ?? "primary",
                                    "terminal"
                                  );
                                }
                              }}
                            >
                              {t("terminal.toolRemoteTerminal")}
                            </Button>
                          )}
                          <div style={{ display: "flex", gap: 8 }}>
                            <Button variant="outline" size="default"
                              type="button"
                              onClick={() => {
                                void copyTextSafe(devId).then((ok) => {
                                  if (ok) onShowToast?.(t("hosts.deviceIdCopiedToast"));
                                });
                              }}
                            >
                              {t("hosts.copyDeviceIdBtn")}
                            </Button>
                            {d.kind === "connected" && (
                              <Button variant="outline" size="default"
                                type="button"
                                onClick={() => {
                                  onRefreshHostTargets(d.host.host_id);
                                  setMobileDetail(null);
                                }}
                              >
                                {t("proHome.toolRefresh")}
                              </Button>
                            )}
                          </div>
                        </CollapsibleContent>
                      </Collapsible>
                      <Collapsible className="border-t pt-2" defaultOpen={!canControl}>
                        <CollapsibleTrigger asChild>
                          <Button type="button" variant="ghost" className="group w-full justify-between px-1">
                            {customGroups.length ? t("desk.mobileDetails") : t("desk.mobileDetailsSingle")}
                            <ChevronDown className="group-data-[state=open]:rotate-180" aria-hidden="true" />
                          </Button>
                        </CollapsibleTrigger>
                        <CollapsibleContent className="grid gap-2 py-2">
                          <label className="text-xs text-muted-foreground" htmlFor="ku-device-alias">
                            {t("hosts.deviceAliasLabel")}
                          </label>
                          <div style={{ display: "flex", gap: 8 }}>
                            <Input
                              id="ku-device-alias" className="h-10 min-w-0 flex-1"
                              value={aliasDraft}
                              maxLength={40}
                              placeholder={originalName}
                              onChange={(e) => setAliasDraft(e.target.value)}
                            />
                            <Button variant="outline" size="default"
                              type="button"
                              onClick={() => {
                                saveAlias(devId, aliasDraft);
                                onSetDeviceRemark?.(devId, aliasDraft);
                                triggerHapticSafe("light");
                                onShowToast?.(t("hosts.deviceAliasSavedToast"));
                              }}
                            >
                              {t("hosts.saveAliasBtn")}
                            </Button>
                          </div>
                          {customGroups.length > 0 && (
                            <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                              <span style={{ fontSize: 11.5, fontWeight: 600, color: "var(--text-secondary)" }}>
                                {t("mobile.groupAssignLabel")}
                              </span>
                              <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                                {customGroups.map((grp) => {
                                  const inGrp = isDeviceInGroup(devId, grp.id);
                                  return (
                                    <Button variant="ghost" size="default"
                                      key={grp.id}
                                      type="button"
                                      aria-pressed={inGrp}
                                      className={`kr-chip-pill ${inGrp ? "active" : ""}`}
                                      onClick={() => toggleDeviceInGroup(devId, grp.id)}
                                    >
                                      {inGrp ? `✓ ${grp.name}` : `+ ${grp.name}`}
                                    </Button>
                                  );
                                })}
                              </div>
                            </div>
                          )}
                        </CollapsibleContent>
                      </Collapsible>
                      <Button variant="ghost" data-removal-request className="text-destructive hover:bg-destructive/10 hover:text-destructive" size="default"
                        type="button"
                        onClick={() => {
                          triggerHapticSafe("medium");
                          setSheetDeleteConfirm(true);
                        }}
                      >
                        {d.kind === "connected"
                          ? t("hosts.disconnectBtn")
                          : t("hosts.deleteDeviceBtn")}
                      </Button>
                    </div>
                  )}
                </div>
              </DialogContent>
            </Dialog>
          );
        })()}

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
        <PowerWebhookModal
          open={Boolean(webhookModalTarget)}
          onOpenChange={(open) => {
            if (!open) setWebhookModalTarget(null);
          }}
          t={t}
          deviceId={webhookModalTarget?.deviceId ?? ""}
          deviceName={webhookModalTarget?.displayName ?? ""}
          onShowToast={onShowToast}
          onSaved={() => setWebhookRefreshTick((n) => n + 1)}
        />
      </section>
    </div>
  );
}
