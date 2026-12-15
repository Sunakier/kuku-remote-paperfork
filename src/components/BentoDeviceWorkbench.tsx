import { Item, ItemActions, ItemContent, ItemDescription, ItemGroup, ItemMedia, ItemTitle } from "@/components/ui/item";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { ArrowUpRight, FolderCog, List, Plus, Search } from "lucide-react";
import { Table, TableBody, TableCell, TableHeader, TableHead, TableRow } from "@/components/ui/table";
import { Skeleton } from "@/components/ui/skeleton";
import { Empty, EmptyHeader, EmptyMedia, EmptyTitle, EmptyDescription } from "@/components/ui/empty";
import { useEffect, useMemo, useRef, useState } from "react";
import { remoteApi } from "../api/remote";
import {
  BookOpen, Camera, ChevronRight, CircleHelp, Copy, Download, Ellipsis, Eye, EyeOff,
  FolderOpen, History, Info, LayoutGrid, LoaderCircle, Lock, Monitor, MonitorOff,
  MonitorUp, Network, PackagePlus, ShieldCheck, Pencil, Power, RefreshCw, RotateCcw,
  SquareTerminal, Star, Trash2, Unplug, Upload, Video, Webhook,
} from "lucide-react";
import { DevicePicture } from "./DevicePicture";
import { DeviceBadge, DeviceGlyph } from "./DeviceGlyph";
import { markerForDevice, markerCaption, isBrowserMarker, isHandheldMarker } from "../utils/deviceMarker";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Progress } from "@/components/ui/progress";
import { Separator } from "@/components/ui/separator";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator,
  DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader,
  DialogTitle } from "@/components/ui/dialog";
import { AlertDialog, AlertDialogCancel, AlertDialogContent, AlertDialogDescription,
  AlertDialogFooter, AlertDialogHeader, AlertDialogTitle } from "@/components/ui/alert-dialog";
import { supportsCaptureExcludedPrivacyBlackout } from "../types/remote";
import type {
  ConnectedHostView,
  MeshNodeSummary,
  PublicChangelogEntry,
  RemoteAppEntry,
  RemoteNodeKind,
  RemoteSystemTelemetry,
  RemoteTargetSummary,
} from "../types/remote";
import {
  formatBytesHuman,
  formatRateBytesPerSec,
  formatRelativeOfflineAgo,
  type DeviceUserMetaMap,
} from "../utils/deviceMetadata";
import { KukuLogo } from "./Icons";
import {
  formatCleanPeerAddr,
  isHostOnLan,
  resolveHostTransportSummary,
} from "../utils/lanTransport";
import { localizeRemoteError } from "../utils/errorLocalizer";
import {
  DEVICE_ROUTE_OVERRIDE_EVENT,
  getDeviceRouteModeOverride,
  setDeviceRouteModeOverride,
  type DeviceRouteModeOverride,
} from "../utils/deviceRouteOverride";
import {
  DEVICE_POWER_WEBHOOK_EVENT,
  getDevicePowerWebhook,
  hasActiveDevicePowerWebhook,
  validateDevicePowerWebhook,
} from "../utils/devicePowerWebhook";
import {
  canShowWakeButtonForCloudNode,
  isNodeWolConfigured,
} from "../utils/wolVisibility";
import { PowerWebhookModal } from "./PowerWebhookModal";
import {
  isDesktopTargetSecondDisplayEligible,
  isMeshNodeSecondDisplayEligible,
} from "./WirelessSecondDisplayModal";

export type WorkbenchPlatformKind =
  | "windows"
  | "macos"
  | "linux"
  | "android"
  | "ios"
  | "harmony"
  | "web"
  | "vm";

export type WorkbenchDeviceItem =
  | {
      key: string;
      deviceId: string;
      group: "my" | "vm";
      kind: "connected";
      host: ConnectedHostView;
      target: RemoteTargetSummary;
      platformKind: WorkbenchPlatformKind;
      rawTitle: string;
      displayTitle: string;
      remark?: string;
      favorite: boolean;
      online: boolean;
      controlledBySelf: boolean;
      lastSeenMs?: number;
    }
  | {
      key: string;
      deviceId: string;
      group: "my" | "vm";
      kind: "cloud";
      node: MeshNodeSummary;
      target: RemoteTargetSummary | null;
      platformKind: WorkbenchPlatformKind;
      rawTitle: string;
      displayTitle: string;
      remark?: string;
      favorite: boolean;
      online: boolean;
      hostDisabled: boolean;
      lastSeenMs?: number;
    };

/**
 * Safely saves a `data:image/png;base64,...` screenshot to local disk without 0-byte WebKit/Firefox
 * revocation races (`blob-download-anchor-revoke` standard: append to `document.body` -> click -> 2s delayed revoke).
 */
function downloadDataUrlScreenshot(dataUrl: string, fileName: string): boolean {
  if (typeof document === "undefined" || !dataUrl.startsWith("data:image/")) return false;
  try {
    const commaIdx = dataUrl.indexOf(",");
    if (commaIdx < 0) return false;
    const b64 = dataUrl.slice(commaIdx + 1);
    const bin = window.atob(b64);
    if (bin.length === 0) return false;
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i += 1) {
      bytes[i] = bin.charCodeAt(i);
    }
    const blob = new Blob([bytes], { type: "image/png" });
    const blobUrl = URL.createObjectURL(blob);
    const anchor = document.createElement("a");
    anchor.href = blobUrl;
    anchor.download = fileName;
    anchor.style.display = "none";
    document.body.appendChild(anchor);
    anchor.click();
    window.setTimeout(() => {
      anchor.remove();
      URL.revokeObjectURL(blobUrl);
    }, 2000);
    return true;
  } catch {
    return false;
  }
}

const WOL_MAC_REGEX = /^([0-9A-Fa-f]{2}[:-]?){5}[0-9A-Fa-f]{2}$/;

export function parseAndNormalizeWolMacInput(raw: string): { valid: string[]; invalid: string[] } {
  const tokens = raw
    .split(/[\s,;]+/)
    .map((s) => s.trim())
    .filter(Boolean);
  const valid: string[] = [];
  const invalid: string[] = [];
  const seen = new Set<string>();
  for (const tok of tokens) {
    if (!WOL_MAC_REGEX.test(tok)) {
      invalid.push(tok);
      continue;
    }
    const hex = tok.replace(/[:-]/g, "").toUpperCase();
    const formatted = hex.match(/.{2}/g)?.join(":") ?? "";
    if (
      formatted.length !== 17 ||
      formatted === "00:00:00:00:00:00" ||
      formatted === "FF:FF:FF:FF:FF:FF"
    ) {
      invalid.push(tok);
      continue;
    }
    if (!seen.has(formatted)) {
      seen.add(formatted);
      valid.push(formatted);
    }
  }
  return { valid, invalid };
}

export async function dispatchWakeOnLanWithFeedback(params: {
  t: (key: string, params?: Record<string, string | number>) => string;
  deviceId: string;
  macs?: string[];
  broadcastAddrs?: string[];
  onShowToast: (msg: string) => void;
  onWakeSuccess?: (deviceId: string) => void;
}): Promise<boolean> {
  const { t, deviceId, macs, broadcastAddrs, onShowToast, onWakeSuccess } = params;
  const rawWebhook = getDevicePowerWebhook(deviceId);
  const validatedWebhook = rawWebhook?.enabled ? validateDevicePowerWebhook(rawWebhook) : null;
  const activeWebhook = validatedWebhook?.ok ? validatedWebhook.payload : null;

  if (activeWebhook?.triggerMode === "webhook_only") {
    try {
      const whRes = await remoteApi.triggerCustomPowerWebhook({
        url: activeWebhook.url,
        method: activeWebhook.method,
        headers: activeWebhook.headers,
        body: activeWebhook.body,
        timeoutMs: 10_000,
      });
      if (whRes.ok) {
        onShowToast(t("bento.wolWebhookSentToast", { status: whRes.status }));
        onWakeSuccess?.(deviceId);
        return true;
      }
      onShowToast(
        t("bento.wolWebhookFailedToast", {
          err: `HTTP ${whRes.status}${whRes.responsePreview ? ` · ${whRes.responsePreview}` : ""}`,
        })
      );
      return false;
    } catch (err) {
      onShowToast(
        t("bento.wolWebhookFailedToast", {
          err: localizeRemoteError(err, t),
        })
      );
      return false;
    }
  }

  if (!activeWebhook) {
    const res = await remoteApi.wakeRemoteDevice(deviceId, {
      macs: macs?.length ? macs : undefined,
      broadcastAddrs: broadcastAddrs?.length ? broadcastAddrs : undefined,
    });
    const wokenMacs = res.normalized_macs.length > 0 ? res.normalized_macs : (macs ?? []);
    const macsText = wokenMacs.join(", ");
    if (wokenMacs.length === 0) {
      onShowToast(t("bento.wolMissingMacToast"));
      return false;
    }
    if (res.local_packets_sent === 0 && res.peer_forwarded_count === 0) {
      const errSuffix = res.cloud_error ? ` (${res.cloud_error})` : "";
      onShowToast(t("bento.wolNoRelayPeerToast", { macs: macsText, err: errSuffix }));
      return false;
    }
    onShowToast(
      t("bento.wolSentSummaryToast", {
        macs: macsText,
        local: res.local_packets_sent,
        peers: res.peer_forwarded_count,
      })
    );
    onWakeSuccess?.(deviceId);
    return true;
  }

  const hasMacs = Boolean(macs && macs.length > 0);
  const [wolSettled, whSettled] = await Promise.allSettled([
    hasMacs
      ? remoteApi.wakeRemoteDevice(deviceId, {
          macs,
          broadcastAddrs: broadcastAddrs?.length ? broadcastAddrs : undefined,
        })
      : Promise.resolve(null),
    remoteApi.triggerCustomPowerWebhook({
      url: activeWebhook.url,
      method: activeWebhook.method,
      headers: activeWebhook.headers,
      body: activeWebhook.body,
      timeoutMs: 10_000,
    }),
  ]);

  const wolRes = wolSettled.status === "fulfilled" ? wolSettled.value : null;
  const wolSucceeded = Boolean(
    wolRes && (wolRes.local_packets_sent > 0 || wolRes.peer_forwarded_count > 0)
  );
  const wokenMacs = wolRes
    ? wolRes.normalized_macs.length > 0
      ? wolRes.normalized_macs
      : (macs ?? [])
    : (macs ?? []);
  const macsText = wokenMacs.join(", ");

  let webhookSucceeded = false;
  let webhookStatus = 0;
  let webhookErr = "";
  if (whSettled.status === "fulfilled") {
    webhookStatus = whSettled.value.status;
    if (whSettled.value.ok) {
      webhookSucceeded = true;
    } else {
      webhookErr = `HTTP ${whSettled.value.status}${
        whSettled.value.responsePreview ? ` · ${whSettled.value.responsePreview}` : ""
      }`;
    }
  } else {
    webhookErr = localizeRemoteError(whSettled.reason, t);
  }

  if (wolSucceeded && webhookSucceeded) {
    onShowToast(
      t("bento.wolAndWebhookSentToast", {
        macs: macsText,
        local: wolRes?.local_packets_sent ?? 0,
        peers: wolRes?.peer_forwarded_count ?? 0,
        status: webhookStatus,
      })
    );
    onWakeSuccess?.(deviceId);
    return true;
  }
  if (webhookSucceeded) {
    onShowToast(t("bento.wolWebhookSentToast", { status: webhookStatus }));
    onWakeSuccess?.(deviceId);
    return true;
  }
  if (wolSucceeded && wolRes) {
    onShowToast(
      t("bento.wolOkWebhookFailedToast", {
        macs: macsText,
        local: wolRes.local_packets_sent,
        peers: wolRes.peer_forwarded_count,
        err: webhookErr,
      })
    );
    onWakeSuccess?.(deviceId);
    return true;
  }

  const wolErr =
    wolSettled.status === "rejected"
      ? localizeRemoteError(wolSettled.reason, t)
      : wolRes?.cloud_error || "";
  onShowToast(
    t("bento.wolWebhookFailedToast", {
      err: wolErr ? `${webhookErr}; WoL: ${wolErr}` : webhookErr,
    })
  );
  return false;
}

const telemetryMemoryCache = new Map<string, RemoteSystemTelemetry>();

export interface BentoDeviceHomeViewProps {
  t: (key: string, params?: Record<string, string | number>) => string;
  language: string;
  displayVersion: string;
  selectedItem: WorkbenchDeviceItem;
  allItems: WorkbenchDeviceItem[];
  deviceMetaMap: DeviceUserMetaMap;
  thumbnails: Record<string, string>;
  onWall: boolean;
  connecting: boolean;
  nowMs: number;
  remoteApps: RemoteAppEntry[];
  loadingApps: boolean;
  apkInstalling: boolean;
  onSelectDevice: (itemKey: string) => void;
  onJumpToDeviceManager: () => void;
  onPrimaryEnter: (
    item: WorkbenchDeviceItem,
    viewOnly?: boolean,
    preferredTarget?: RemoteTargetSummary
  ) => void;
  onEnterDisplayTarget: (
    item: WorkbenchDeviceItem,
    target: RemoteTargetSummary,
    viewOnly?: boolean
  ) => void;
  onToggleWallPin: () => void;
  onOpenTransfer: (item: WorkbenchDeviceItem) => void;
  onOpenTerminal: (item: WorkbenchDeviceItem) => void;
  onRefreshDevice: (item: WorkbenchDeviceItem) => void;
  onDisconnectHost: (hostId: string) => void;
  onControlTarget: (
    hostId: string,
    targetId: string,
    action: "start" | "stop" | "clone" | "blackout_on" | "blackout_off"
  ) => void;
  onInstallApkQuick: () => void;
  onLaunchAndroidApp: (hostId: string, target: RemoteTargetSummary, pkg: string) => void;
  onOpenWirelessSecondDisplay?: (preferredHostId?: string) => void;
  onOpenPortMapping?: (deviceId?: string) => void;
  portMappingActiveCountByDevice?: Record<string, number>;
  onSetDeviceRemark: (deviceId: string, remark: string) => void;
  onToggleDeviceFavorite: (deviceId: string) => void;
  onOpenChangelogModal: () => void;
  onOpenFaqFeedbackModal: () => void;
  onShowToast: (msg: string) => void;
  onStartControlWithRecording?: (
    item: WorkbenchDeviceItem,
    preferredTarget?: RemoteTargetSummary
  ) => void;
  canDeleteDevice?: (item: WorkbenchDeviceItem) => boolean;
  onRequestDeleteDevice?: (item: WorkbenchDeviceItem) => void;
  matchedCloudNode?: MeshNodeSummary | null;
  onWakeSuccess?: (deviceId: string) => void;
  onReconnectWithRouteMode?: (deviceId: string, nextMode: DeviceRouteModeOverride) => void;
  effectiveSelfHostedRelayId?: string | null;
  selectedOfficialNodeId?: string | null;
}

export function BentoDeviceHomeView(props: BentoDeviceHomeViewProps) {
  const {
    t,
    language,
    displayVersion,
    selectedItem,
    allItems,
    thumbnails,
    onWall,
    connecting,
    nowMs,
    remoteApps,
    loadingApps,
    apkInstalling,
    onSelectDevice,
    onJumpToDeviceManager,
    onPrimaryEnter,
    onEnterDisplayTarget,
    onToggleWallPin,
    onOpenTransfer,
    onOpenTerminal,
    onRefreshDevice,
    onDisconnectHost,
    onControlTarget,
    onInstallApkQuick,
    onLaunchAndroidApp,
    onOpenWirelessSecondDisplay,
    onOpenPortMapping,
    portMappingActiveCountByDevice,
    onSetDeviceRemark,
    onToggleDeviceFavorite,
    onOpenChangelogModal,
    onOpenFaqFeedbackModal,
    onShowToast,
    onStartControlWithRecording,
    canDeleteDevice,
    onRequestDeleteDevice,
    matchedCloudNode = null,
    onWakeSuccess,
    onReconnectWithRouteMode,
    effectiveSelfHostedRelayId = null,
    selectedOfficialNodeId = null,
  } = props;

  const routeDeviceId =
    selectedItem.kind === "connected"
      ? selectedItem.host.host_id
      : selectedItem.node.device_id;
  const [telemetry, setTelemetry] = useState<RemoteSystemTelemetry | null>(
    () => telemetryMemoryCache.get(selectedItem.deviceId) ?? null
  );
  const [telemetryLoading, setTelemetryLoading] = useState(false);
  const [routeModeOverride, setRouteModeOverride] = useState<DeviceRouteModeOverride>(() =>
    getDeviceRouteModeOverride(routeDeviceId)
  );

  useEffect(() => {
    setRouteModeOverride(getDeviceRouteModeOverride(routeDeviceId));
    const handler = (ev: Event) => {
      const detail = (ev as CustomEvent<{ deviceId?: string; mode?: DeviceRouteModeOverride }>)
        .detail;
      if (detail?.deviceId === routeDeviceId && detail.mode) {
        setRouteModeOverride(detail.mode);
      }
    };
    window.addEventListener(DEVICE_ROUTE_OVERRIDE_EVENT, handler);
    return () => window.removeEventListener(DEVICE_ROUTE_OVERRIDE_EVENT, handler);
  }, [routeDeviceId]);
  const [selectedMonitorIdx, setSelectedMonitorIdx] = useState(0);
  const [remarkModalOpen, setRemarkModalOpen] = useState(false);
  const [remarkDraft, setRemarkDraft] = useState(selectedItem.remark ?? "");
  const [powerConfirmAction, setPowerConfirmAction] = useState<"reboot" | "shutdown" | null>(null);
  const [powerBusy, setPowerBusy] = useState(false);
  const [quickBusyLabel, setQuickBusyLabel] = useState<string | null>(null);
  const [guideModalOpen, setGuideModalOpen] = useState(false);
  const [maskIp, setMaskIp] = useState(false);
  const [wolBusy, setWolBusy] = useState(false);
  const [webhookModalOpen, setWebhookModalOpen] = useState(false);
  const [webhookActive, setWebhookActive] = useState(() => hasActiveDevicePowerWebhook(routeDeviceId));

  useEffect(() => {
    setWebhookActive(hasActiveDevicePowerWebhook(routeDeviceId));
    const handler = (ev: Event) => {
      const detail = (ev as CustomEvent<{ deviceId?: string }>).detail;
      if (!detail?.deviceId || detail.deviceId === routeDeviceId) {
        setWebhookActive(hasActiveDevicePowerWebhook(routeDeviceId));
      }
    };
    window.addEventListener(DEVICE_POWER_WEBHOOK_EVENT, handler);
    return () => window.removeEventListener(DEVICE_POWER_WEBHOOK_EVENT, handler);
  }, [routeDeviceId]);
  const [latestChangelog, setLatestChangelog] = useState<PublicChangelogEntry | null>(null);
  const quickSendFileRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    setSelectedMonitorIdx(0);
    setTelemetry(telemetryMemoryCache.get(selectedItem.deviceId) ?? null);
    setRemarkDraft(selectedItem.remark ?? "");
  }, [selectedItem.deviceId, selectedItem.remark]);

  useEffect(() => {
    let cancelled = false;
    void remoteApi
      .fetchAppChangelogs()
      .then((list) => {
        if (!cancelled && Array.isArray(list) && list.length > 0) {
          setLatestChangelog(list[0]);
        }
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, []);


  // Low-overhead 3s on-demand telemetry polling ONLY while connected & visible on Home
  useEffect(() => {
    if (selectedItem.kind !== "connected" || !selectedItem.online) {
      return;
    }
    const hostId = selectedItem.host.host_id;
    const targetId = selectedItem.target.id;
    const devId = selectedItem.deviceId;
    let cancelled = false;

    const sampleOnce = async (isPeriodic = false) => {
      if (
        typeof document !== "undefined" &&
        (document.hidden ||
          document.visibilityState === "hidden" ||
          (isPeriodic && !document.hasFocus()))
      ) {
        return;
      }
      try {
        const res = await remoteApi.getRemoteSystemTelemetry(hostId, targetId);
        if (!cancelled && res) {
          telemetryMemoryCache.set(devId, res);
          setTelemetry(res);
        }
      } catch {
        // Legacy/mobile host without system telemetry: silently keep null
      }
    };

    void sampleOnce(false);
    const timer = window.setInterval(() => {
      void sampleOnce(true);
    }, 3000);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [
    selectedItem.deviceId,
    selectedItem.kind,
    selectedItem.online,
    selectedItem.kind === "connected" ? selectedItem.host.host_id : "",
    selectedItem.kind === "connected" ? selectedItem.target.id : "",
  ]);

  const displays = useMemo<RemoteTargetSummary[]>(() => {
    if (selectedItem.kind === "connected") {
      return selectedItem.host.targets.length > 0
        ? selectedItem.host.targets
        : [selectedItem.target];
    }
    if (selectedItem.node.targets.length > 0) {
      return selectedItem.node.targets;
    }
    const fallbackKind: RemoteNodeKind = selectedItem.node.node_kind || "windows_desktop";
    return [
      {
        id: "display-0",
        name: selectedItem.displayTitle,
        status: selectedItem.online ? "online" : "stopped",
        resolution: [1920, 1080],
        refresh_rate: 60,
        android_api: null,
        capabilities: {
          node_kind: fallbackKind,
          media: {
            codecs: ["h264"],
            supports_yuv444: false,
            supports_audio_capture: false,
            max_refresh_rate: 60,
          },
          input: {
            multitouch_slots: 0,
            hid_keyboard: true,
            gamepad: false,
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
    ];
  }, [selectedItem]);

  useEffect(() => {
    if (selectedMonitorIdx >= displays.length) {
      setSelectedMonitorIdx(Math.max(0, displays.length - 1));
    }
  }, [displays.length, selectedMonitorIdx]);

  const effectiveMonitorIdx =
    selectedMonitorIdx >= 0 && selectedMonitorIdx < displays.length ? selectedMonitorIdx : 0;
  const activeDisplay = displays[effectiveMonitorIdx] ?? displays[0];
  const resTuple = activeDisplay?.resolution ?? [1920, 1080];
  const fpsVal = activeDisplay?.refresh_rate ?? 60;
  const isHeadless =
    (selectedItem.kind === "connected" &&
      (selectedItem.target.capabilities.node_kind === "linux_server" || resTuple[0] === 0)) ||
    (selectedItem.kind === "cloud" && selectedItem.node.node_kind === "linux_server");
  const isVm = selectedItem.platformKind === "vm";
  const isAndroidOrVm =
    selectedItem.platformKind === "android" || selectedItem.platformKind === "vm";
  const isDesktop =
    selectedItem.platformKind === "windows" ||
    selectedItem.platformKind === "macos" ||
    selectedItem.platformKind === "linux" ||
    selectedItem.platformKind === "harmony";

  const preferredMonitorTarget =
    !isHeadless && !isAndroidOrVm && effectiveMonitorIdx > 0 ? activeDisplay : undefined;

  const handleHeroEnter = (viewOnly = false) => {
    if (preferredMonitorTarget) {
      onEnterDisplayTarget(selectedItem, preferredMonitorTarget, viewOnly);
      return;
    }
    onPrimaryEnter(selectedItem, viewOnly);
  };

  const marker = markerForDevice(selectedItem);
  const wolSourceNode =
    selectedItem.kind === "cloud" ? selectedItem.node : matchedCloudNode;
  const hasConfiguredWol = isNodeWolConfigured(wolSourceNode);
  const canWakeOnLan =
    selectedItem.kind === "cloud" &&
    canShowWakeButtonForCloudNode(selectedItem.node, marker, {
      hasActiveWebhook: webhookActive,
    });
  const knownWolMacs = hasConfiguredWol ? wolSourceNode?.wol_macs ?? [] : [];
  const knownWolBroadcasts = hasConfiguredWol
    ? wolSourceNode?.wol_broadcast_addrs ?? []
    : [];

  const triggerWolSend = async () => {
    if (wolBusy || selectedItem.kind !== "cloud") return;
    if (knownWolMacs.length === 0 && !hasActiveDevicePowerWebhook(selectedItem.node.device_id)) {
      onShowToast(t("hostWol.hostNotConfiguredToast"));
      return;
    }
    setWolBusy(true);
    try {
      await dispatchWakeOnLanWithFeedback({
        t,
        deviceId: selectedItem.node.device_id,
        macs: knownWolMacs,
        broadcastAddrs: knownWolBroadcasts,
        onShowToast,
        onWakeSuccess,
      });
    } catch (e) {
      onShowToast(localizeRemoteError(e, t));
    } finally {
      setWolBusy(false);
    }
  };

  const osBaseLabel = telemetry?.os_name || markerCaption(
    marker,
    selectedItem.kind === "connected" ? selectedItem.host.host_platform : selectedItem.node.os_platform,
  );

  const rawIpAddr = useMemo(() => {
    if (selectedItem.kind === "connected") {
      const addr = selectedItem.host.addr || "";
      const clean = formatCleanPeerAddr(addr);
      if (
        clean &&
        !addr.toLowerCase().includes("/v1/relay") &&
        !addr.toLowerCase().includes("/v1/self-relay") &&
        !clean.includes("kukuvm.com") &&
        !clean.startsWith("relay")
      ) {
        return clean.startsWith("[")
          ? clean.slice(1, clean.indexOf("]") > 1 ? clean.indexOf("]") : undefined)
          : clean.split(":")[0] || clean;
      }
      return selectedItem.host.transport_kind === "direct_p2p"
        ? isHostOnLan(selectedItem.host)
          ? t("hosts.pathLanDirect")
          : t("hosts.pathDirectP2p")
        : selectedItem.host.transport_kind === "self_hosted_relay"
        ? t("hosts.pathSelfHosted")
        : t("hosts.pathOfficialRelay");
    }
    return selectedItem.node.lan_addrs[0] || selectedItem.node.wan_addrs?.[0] || "Cloud Mesh";
  }, [selectedItem, t]);

  const displayIpAddr = useMemo(() => {
    if (!maskIp) return rawIpAddr;
    if (/^\d+\.\d+\.\d+\.\d+$/.test(rawIpAddr)) {
      const parts = rawIpAddr.split(".");
      return `${parts[0]}.${parts[1]}.*.*`;
    }
    return "•••.•••.•••";
  }, [maskIp, rawIpAddr]);

  const thumbUrl =
    selectedItem.kind === "connected"
      ? thumbnails[`${selectedItem.host.host_id}:${activeDisplay.id}`] ??
        thumbnails[`${selectedItem.host.host_id}:${selectedItem.target.id}`]
      : undefined;

  const offlineAgoText = !selectedItem.online
    ? formatRelativeOfflineAgo(selectedItem.lastSeenMs, nowMs, t)
    : "";

  const supportsTerminal =
    isDesktop ||
    isHeadless ||
    (selectedItem.kind === "connected" && Boolean(selectedItem.target.capabilities.terminal));

  const supportsSecondDisplay =
    isDesktop &&
    Boolean(onOpenWirelessSecondDisplay) &&
    (selectedItem.kind === "connected"
      ? isDesktopTargetSecondDisplayEligible(selectedItem.target)
      : isMeshNodeSecondDisplayEligible(selectedItem.node));

  const isDeviceConnected =
    selectedItem.kind === "connected" && Boolean(selectedItem.host.connected);

  const supportsPowerControl =
    selectedItem.kind === "connected"
      ? Boolean(selectedItem.target.capabilities.desktop?.supports_power_control)
      : isDesktop;

  // Favorite & Recently Used Devices (Top 3 excluding currently selected if >1 device exists)
  const favoriteCards = useMemo(() => {
    const others = allItems.filter((i) => i.key !== selectedItem.key);
    const pool = others.length > 0 ? others : allItems;
    const starred = pool.filter((i) => i.favorite);
    if (starred.length >= 3) return starred.slice(0, 3);
    const unstarred = pool
      .filter((i) => !i.favorite)
      .sort((a, b) => Number(b.online) - Number(a.online));
    return [...starred, ...unstarred].slice(0, 3);
  }, [allItems, selectedItem.key]);

  // Helper: ensure connected host (auto-connects mesh node on demand via Smart Connect!)
  const ensureConnectedHostAndTarget = async (): Promise<{
    hostId: string;
    targetId: string;
  } | null> => {
    if (selectedItem.kind === "connected") {
      return {
        hostId: selectedItem.host.host_id,
        targetId: activeDisplay?.id ?? selectedItem.target.id,
      };
    }
    if (!selectedItem.online || selectedItem.hostDisabled) {
      onShowToast(t("bento.deviceOfflineHint"));
      return null;
    }
    try {
      setTelemetryLoading(true);
      const savedBookmarks = await remoteApi.listSavedBookmarks().catch(() => []);
      const savedPin =
        savedBookmarks.find((b) => b.host_id === selectedItem.node.device_id)?.security_pin ??
        null;
      const connected = await remoteApi.smartConnectMeshNode(
        selectedItem.node,
        savedPin,
        effectiveSelfHostedRelayId ?? null,
        selectedOfficialNodeId || null
      );
      onRefreshDevice(selectedItem);
      const firstTg = connected.targets[0]?.id ?? activeDisplay?.id ?? "display-0";
      return { hostId: connected.host_id, targetId: firstTg };
    } catch (e) {
      onShowToast(localizeRemoteError(e, t));
      return null;
    } finally {
      setTelemetryLoading(false);
    }
  };

  const handleQuickScreenshot = async () => {
    if (quickBusyLabel) return;
    setQuickBusyLabel("screenshot");
    try {
      const conn = await ensureConnectedHostAndTarget();
      if (!conn) return;
      const pngDataUrl = await remoteApi.captureTargetThumbnail(conn.hostId, conn.targetId, 1920);
      const safeName = selectedItem.displayTitle.replace(/[^a-zA-Z0-9\u4e00-\u9fa5_-]+/g, "_");
      const stamp = new Date().toISOString().replace(/[:.]/g, "-").slice(0, 19);
      const saved = downloadDataUrlScreenshot(pngDataUrl, `KuKu_${safeName}_${stamp}.png`);
      if (saved) {
        onShowToast(t("bento.screenshotSavedToast"));
      } else {
        onShowToast(t("bento.screenshotFailedToast"));
      }
    } catch (e) {
      onShowToast(localizeRemoteError(e, t));
    } finally {
      setQuickBusyLabel(null);
    }
  };

  const handleQuickLockScreen = async () => {
    if (quickBusyLabel) return;
    setQuickBusyLabel("lock");
    try {
      const conn = await ensureConnectedHostAndTarget();
      if (!conn) return;
      await remoteApi.sendRemoteKeyCombo(conn.hostId, conn.targetId, "lock_screen");
      onShowToast(t("bento.lockScreenSentToast"));
    } catch (e) {
      onShowToast(localizeRemoteError(e, t));
    } finally {
      setQuickBusyLabel(null);
    }
  };

  const handleQuickSendFilePicked = async (file: File) => {
    setQuickBusyLabel("send_file");
    try {
      const conn = await ensureConnectedHostAndTarget();
      if (!conn) return;
      onShowToast(t("bento.sendingFileToast", { name: file.name }));
      const stagedPath = await remoteApi.stageLocalPackageFile(file);
      const outcome = await remoteApi.pushLocalFileToRemote(
        conn.hostId,
        conn.targetId,
        stagedPath,
        null
      );
      onShowToast(
        t("bento.sentFileDoneToast", {
          name: file.name,
          detail: outcome.detail || "",
        })
      );
    } catch (e) {
      onShowToast(localizeRemoteError(e, t));
    } finally {
      setQuickBusyLabel(null);
    }
  };

  const handleConfirmPowerControl = async () => {
    if (!powerConfirmAction || powerBusy) return;
    setPowerBusy(true);
    try {
      const conn = await ensureConnectedHostAndTarget();
      if (!conn) return;
      const msg = await remoteApi.hostPowerControl(
        conn.hostId,
        conn.targetId,
        powerConfirmAction
      );
      onShowToast(msg || t("bento.powerCommandSentToast"));
      setPowerConfirmAction(null);
    } catch (e) {
      onShowToast(localizeRemoteError(e, t));
    } finally {
      setPowerBusy(false);
    }
  };

  const handleProbeTelemetryNow = async () => {
    if (telemetryLoading) return;
    const conn = await ensureConnectedHostAndTarget();
    if (!conn) return;
    setTelemetryLoading(true);
    try {
      const snap = await remoteApi.getRemoteSystemTelemetry(conn.hostId, conn.targetId);
      telemetryMemoryCache.set(selectedItem.deviceId, snap);
      setTelemetry(snap);
    } catch (e) {
      onShowToast(localizeRemoteError(e, t));
    } finally {
      setTelemetryLoading(false);
    }
  };

  const cpuPct = telemetry ? Math.round(Math.max(0, Math.min(100, telemetry.cpu_usage_pct))) : null;
  const memPct =
    telemetry && telemetry.mem_total_bytes > 0
      ? Math.round(
          Math.max(0, Math.min(100, (telemetry.mem_used_bytes / telemetry.mem_total_bytes) * 100))
        )
      : null;
  const diskUsedBytes =
    telemetry && telemetry.disk_total_bytes > 0
      ? Math.max(0, telemetry.disk_total_bytes - telemetry.disk_free_bytes)
      : 0;
  const diskPct =
    telemetry && telemetry.disk_total_bytes > 0
      ? Math.round(Math.max(0, Math.min(100, (diskUsedBytes / telemetry.disk_total_bytes) * 100)))
      : null;

  const changelogSubText = latestChangelog
    ? `v${latestChangelog.version} ${
        language.startsWith("zh")
          ? latestChangelog.title_zh || latestChangelog.title_en
          : latestChangelog.title_en || latestChangelog.title_zh
      }`
    : `v${displayVersion} ${t("bento.changelogDefaultSub")}`;

  const requestReboot = () => {
    if (isVm && selectedItem.kind === "connected") {
      onControlTarget(selectedItem.host.host_id, selectedItem.target.id, "stop");
      window.setTimeout(
        () =>
          onControlTarget(
            selectedItem.host.host_id,
            selectedItem.target.id,
            "start"
          ),
        1200
      );
      return;
    }
    if (selectedItem.kind === "connected" && !supportsPowerControl) {
      onShowToast(t("bento.powerUpgradeHostHint"));
      return;
    }
    setPowerConfirmAction("reboot");
  };
  const requestShutdown = () => {
    if (isVm && selectedItem.kind === "connected") {
      onControlTarget(
        selectedItem.host.host_id,
        selectedItem.target.id,
        selectedItem.online ? "stop" : "start"
      );
      return;
    }
    if (selectedItem.kind === "connected" && !supportsPowerControl) {
      onShowToast(t("bento.powerUpgradeHostHint"));
      return;
    }
    setPowerConfirmAction("shutdown");
  };
  const paused = selectedItem.kind === "cloud" && selectedItem.hostDisabled;
  const unavailable = !selectedItem.online || paused;
  const disabled = (!selectedItem.online && !isVm) || paused || connecting;
  const hasAddress = selectedItem.kind === "connected" ||
    Boolean(selectedItem.node.lan_addrs.length || selectedItem.node.wan_addrs?.length);
  const transport = selectedItem.kind === "connected"
    ? resolveHostTransportSummary(t,selectedItem.host,{compact:false,includeRtt:false}).label : null;
  const morePorts = portMappingActiveCountByDevice?.[selectedItem.deviceId] ?? 0;
  const favoriteLabel = selectedItem.favorite ? t("desk.unstar") : t("bento.setFavoriteBtn");
  const title = isVm && !selectedItem.online ? t("proHome.bootVmBtn") : isHeadless
    ? t("terminal.enterTerminalBtn") : isHandheldMarker(marker) ? t("proHome.enterPhoneBtn")
    : isBrowserMarker(marker) || marker === "unknown" || marker === "harmony"
    ? t("desk.connectNow") : t("proHome.enterDesktopBtn");
  const editRemark = () => { setRemarkDraft(selectedItem.remark || ""); setRemarkModalOpen(true); };
  const saveRemark = (value:string) => { onSetDeviceRemark(selectedItem.deviceId, value); setRemarkModalOpen(false); };
  const status = paused ? t("desk.hostPaused") : !selectedItem.online ? t("proHome.statusOffline") :
    isDeviceConnected ? t("bento.deviceConnectedTag") : t("proHome.statusOnline");
  const wallpaperLabel = t("desk.display", {index:effectiveMonitorIdx+1});
  const sendDisabled = !selectedItem.online || Boolean(quickBusyLabel);

  return (
    <div className="ku-device ku-page">
      <input
        ref={quickSendFileRef}
        type="file"
        hidden
        onChange={(e) => {
          const f = e.target.files?.[0];
          e.target.value = "";
          if (f) void handleQuickSendFilePicked(f);
        }}
      />
      <header className="ku-device-title">
        <div className="flex min-w-0 flex-1 flex-wrap items-center gap-x-3 gap-y-1">
          <h2 className="truncate" title={selectedItem.displayTitle}>{selectedItem.displayTitle}</h2>
          <span role="status" className="ku-status">
            <span className={unavailable ? "bg-muted-foreground/65" : "bg-emerald-600 dark:bg-emerald-400"} />
            {status}{!selectedItem.online && offlineAgoText && " · " + offlineAgoText}
          </span>
        </div>
        <div className="flex items-center gap-1">
          <Button variant="ghost" size="icon-sm" title={favoriteLabel} aria-label={favoriteLabel}
            aria-pressed={selectedItem.favorite} onClick={() => onToggleDeviceFavorite(selectedItem.deviceId)}>
            <Star fill={selectedItem.favorite?"currentColor":"none"} />
          </Button>
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button variant="ghost" size="icon-sm" aria-label={t("desk.more")} title={t("desk.more")}><Ellipsis /></Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="w-56">
              <DropdownMenuItem onSelect={editRemark}><Pencil />{t("bento.remarkBtn")}</DropdownMenuItem>
              <DropdownMenuItem onSelect={() => onRefreshDevice(selectedItem)}><RefreshCw />{t("desk.refresh")}</DropdownMenuItem>
              {hasAddress && <DropdownMenuItem onSelect={() => {
                if (!navigator.clipboard) return onShowToast(t("desk.copyFailed"));
                void navigator.clipboard.writeText(rawIpAddr).then(() => onShowToast(t("desk.copied")), () => onShowToast(t("desk.copyFailed")));
              }}><Copy />{t("bento.copyDeviceAddr")}</DropdownMenuItem>}
              <DropdownMenuSeparator />
              <DropdownMenuItem onSelect={() => setGuideModalOpen(true)}><BookOpen />{t("desk.helpFirst")}</DropdownMenuItem>
              <DropdownMenuItem title={changelogSubText} onSelect={onOpenChangelogModal}><History />{t("bento.changelogCardTitle")}</DropdownMenuItem>
              <DropdownMenuItem onSelect={onOpenFaqFeedbackModal}><CircleHelp />{t("bento.faqCardTitle")}</DropdownMenuItem>
              {supportsSecondDisplay && onOpenWirelessSecondDisplay && (
                <DropdownMenuItem onSelect={() => onOpenWirelessSecondDisplay(selectedItem.deviceId)}>
                  <MonitorUp />{t("secondDisplay.shortBtn")}
                </DropdownMenuItem>
              )}
              {selectedItem.kind === "connected" && (
                <DropdownMenuItem variant="destructive" onSelect={() => onDisconnectHost(selectedItem.host.host_id)}>
                  <Unplug />{t("proHome.moreDisconnect")}
                </DropdownMenuItem>
              )}
              {onRequestDeleteDevice && (!canDeleteDevice || canDeleteDevice(selectedItem)) && <>
                <DropdownMenuSeparator />
                <DropdownMenuItem variant="destructive" onSelect={() => onRequestDeleteDevice(selectedItem)}>
                  <Trash2 />{t("desk.removeDevice")}
                </DropdownMenuItem>
              </>}
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </header>
      {unavailable && !isVm && <Alert>
        <Info/><AlertDescription className="flex flex-row flex-wrap items-center justify-between gap-3">
          <span>{paused?t("desk.pausedHint"):t("desk.offlineHint")}</span>
          <div className="flex flex-wrap items-center gap-2">
            {canWakeOnLan && (
              <Button size="sm" variant="default" disabled={wolBusy} onClick={() => void triggerWolSend()}>
                {wolBusy ? <LoaderCircle className="animate-spin" /> : <Power />}
                {wolBusy ? t("bento.wolWakingBtn") : t("bento.wolWakeBtn")}
              </Button>
            )}
            <Button size="sm" variant="outline" onClick={() => onRefreshDevice(selectedItem)}><RefreshCw />{t("desk.refresh")}</Button>
          </div>
        </AlertDescription>
      </Alert>}
      <Card className="ku-device-card">
        <div className="ku-screen">
          <Button className="ku-preview-action" variant="ghost" aria-label={title} disabled={disabled}
            onClick={() => { if (activeDisplay) onEnterDisplayTarget(selectedItem,activeDisplay,false); else handleHeroEnter(false); }}>
            <DevicePicture image={thumbUrl} marker={marker} terminal={isHeadless}
              label={thumbUrl ? wallpaperLabel : t("desk.preview")} />
          </Button>
          {displays.length > 1 && !isAndroidOrVm && !isHeadless && (
            <Select value={String(effectiveMonitorIdx)} onValueChange={(val)=>setSelectedMonitorIdx(Number(val))}>
              <SelectTrigger className="absolute bottom-4 left-4 bg-background" size="sm" aria-label={t("desk.displayInfo")}>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>{displays.map((d,idx) =>
                <SelectItem key={d.id} value={String(idx)}>{t("desk.display", {index:idx+1})}</SelectItem>)}</SelectContent>
            </Select>
          )}
        </div>
        <div className="ku-device-actions">
          <Button className="h-11 w-full" size="lg" disabled={disabled} onClick={() => handleHeroEnter(false)}>
            {connecting ? <LoaderCircle className="animate-spin" /> : isHeadless ? <SquareTerminal /> : <DeviceGlyph marker={marker} size={16}/>}
            {connecting?t("desk.connecting"):title}
          </Button>
          {canWakeOnLan && (
            <div className="flex flex-wrap items-center gap-2">
              <Button className="flex-1" variant="default" disabled={wolBusy} onClick={() => void triggerWolSend()}>
                {wolBusy ? <LoaderCircle className="animate-spin" /> : <Power />}
                {wolBusy ? t("bento.wolWakingBtn") : t("bento.wolWakeBtn")}
              </Button>
              <Button variant="outline" size="sm" disabled={wolBusy} onClick={() => setWebhookModalOpen(true)}>
                <Webhook />
                {t("powerWebhook.entryBtn")}
                {webhookActive && <Badge variant="secondary" className="ml-1 px-1.5 py-0 text-[10px]">{t("powerWebhook.enabledBadge")}</Badge>}
              </Button>
            </div>
          )}
          {selectedItem.kind === "connected" && <Button variant="destructive" disabled={!isDeviceConnected}
            onClick={()=>onDisconnectHost(selectedItem.host.host_id)}><Unplug />{t("kuku.disconnectNow")}</Button>}
          <Separator className="my-2.5" />
          {!isHeadless && <Button variant="ghost" disabled={unavailable || connecting} onClick={() => handleHeroEnter(true)}>
            <Eye />{t("desk.homeView")}<ChevronRight />
          </Button>}
          <Button variant="ghost" disabled={!selectedItem.online || connecting} onClick={() => onOpenTransfer(selectedItem)}>
            <FolderOpen />{t("proHome.toolbarTransfer")}<ChevronRight />
          </Button>
          {supportsTerminal && !isHeadless && <Button variant="ghost" disabled={!selectedItem.online || connecting} onClick={()=>onOpenTerminal(selectedItem)}>
            <SquareTerminal />{t("bento.toolOpenTerminal")}<ChevronRight />
          </Button>}
          {isAndroidOrVm && <Button variant="ghost" disabled={selectedItem.kind !== "connected" || apkInstalling} onClick={onInstallApkQuick}>
            <PackagePlus />{t("proHome.toolInstallApk")}<ChevronRight />
          </Button>}
          {!isHeadless && <Button variant="ghost" aria-pressed={onWall} onClick={onToggleWallPin}>
            <LayoutGrid />{onWall?t("desk.removeWall"):t("proHome.toolMultiScreen")}<ChevronRight />
          </Button>}
        </div>
      </Card>
      {isAndroidOrVm && (loadingApps || (selectedItem.kind==="connected" && remoteApps.length>0)) && <>
        <h3 className="font-medium">{t("desk.moreApps")}</h3>
        <div className="flex flex-wrap gap-3">
          {loadingApps && <span role="status">{t("drawer.loadingApps")}</span>}
          {selectedItem.kind === "connected" && remoteApps.slice(0,8).map(app =>
            <Button key={app.package_name} variant="outline" className="max-w-48"
              onClick={()=>onLaunchAndroidApp(selectedItem.host.host_id, selectedItem.target, app.package_name)}>
              {app.icon_data_url ? <img src={app.icon_data_url} alt="" className="size-5"/>:<KukuLogo size={21}/>}
              <span className="truncate">{app.label}</span>
            </Button>)}
        </div>
      </>}
      <Tabs defaultValue="info" className="ku-device-tabs">
        <TabsList variant="line" className="ku-tabbar">
          <TabsTrigger value="info">{t("bento.deviceInfoTitle")}</TabsTrigger>
          <TabsTrigger value="tools">{t("desk.tools")}</TabsTrigger>
          <TabsTrigger value="stats">{t("desk.readerStatus")}</TabsTrigger>
          <TabsTrigger value="favorites">{t("bento.favoriteDevicesTitle")}</TabsTrigger>
        </TabsList>
        <TabsContent value="info">
          <dl className="ku-specs">
            <div><dt>{t("desk.os")}</dt><dd>{osBaseLabel || "—"}</dd></div>
            {selectedItem.remark && <div><dt>{t("kuku.deviceNameLabel")}</dt><dd>{selectedItem.rawTitle}</dd></div>}
            {isHeadless ? <div><dt>{t("desk.displayInfo")}</dt><dd>{t("bento.headlessPty")}</dd></div> : <>
              <div><dt>{t("bento.specResolution")}</dt><dd>{activeDisplay && selectedItem.target
                ? resTuple[0]+" × "+resTuple[1] : "—"}</dd></div>
              <div><dt>{t("bento.specRefreshRate")}</dt><dd>{activeDisplay && selectedItem.target && fpsVal ? fpsVal+" Hz" : "—"}</dd></div>
            </>}
            {hasAddress ? <div><dt>{t("bento.specNetworkAddr")}</dt><dd>
              <Button variant="ghost" size="sm" className="-mx-2 font-normal" title={t("bento.toggleIpMaskTitle")}
                aria-pressed={maskIp} onClick={()=>setMaskIp(v=>!v)}>{displayIpAddr}{maskIp?<Eye/>:<EyeOff/>}</Button>
            </dd></div> : <div><dt>{t("desk.currentConnection")}</dt><dd>{t("desk.cloud")}</dd></div>}
            {(hasConfiguredWol || (isDesktop && !isVm && !isHandheldMarker(marker) && !isBrowserMarker(marker))) && (
              <div>
                <dt>{t("bento.specMacAddr")}</dt>
                <dd className="flex flex-wrap items-center gap-2">
                  {hasConfiguredWol ? (
                    <>
                      <span className="font-mono text-xs">{knownWolMacs.join(", ")}</span>
                      <Badge variant="secondary" className="text-[10px]">{t("hostWol.readyShortBadge")}</Badge>
                    </>
                  ) : (
                    <span className="text-xs text-muted-foreground">
                      {t("hostWol.unconfiguredReadonlyHint")}
                    </span>
                  )}
                </dd>
              </div>
            )}
            {isDesktop && !isVm && !isHandheldMarker(marker) && !isBrowserMarker(marker) && (
              <div>
                <dt>{t("powerWebhook.entryBtn")}</dt>
                <dd className="flex flex-wrap items-center gap-2">
                  <Button type="button" variant="outline" size="sm" className="h-6 px-2 text-xs" onClick={() => setWebhookModalOpen(true)}>
                    <Webhook className="size-3" />
                    {webhookActive ? t("powerWebhook.configuredActionBtn") : t("powerWebhook.configureActionBtn")}
                  </Button>
                  {webhookActive && <Badge variant="secondary" className="text-[10px]">{t("powerWebhook.enabledBadge")}</Badge>}
                </dd>
              </div>
            )}
            {transport && <div><dt>{t("desk.currentConnection")}</dt><dd>{transport}
              {selectedItem.kind==="connected" && selectedItem.host.rtt_ms>0 && " · "+selectedItem.host.rtt_ms+" ms"}</dd></div>}
            <div>
              <dt>{t("bento.routeModeLabel")}</dt>
              <dd>
                <div className="inline-flex flex-wrap items-center gap-1">
                  {(
                    [
                      { mode: "inherit" as DeviceRouteModeOverride, label: t("bento.routeModeInherit") },
                      { mode: "p2p_first" as DeviceRouteModeOverride, label: t("bento.routeModeP2p") },
                      { mode: "force_relay" as DeviceRouteModeOverride, label: t("bento.routeModeForceRelay") },
                    ] as const
                  ).map((opt) => (
                    <Button
                      key={opt.mode}
                      type="button"
                      size="sm"
                      variant={routeModeOverride === opt.mode ? "default" : "outline"}
                      className="h-6 px-2 text-xs"
                      aria-pressed={routeModeOverride === opt.mode}
                      onClick={() => {
                        setDeviceRouteModeOverride(routeDeviceId, opt.mode);
                        setRouteModeOverride(opt.mode);
                        if (selectedItem.kind === "connected" && onReconnectWithRouteMode) {
                          onReconnectWithRouteMode(routeDeviceId, opt.mode);
                        } else {
                          onShowToast(
                            selectedItem.kind === "connected"
                              ? t("bento.routeModeSavedReconnectToast")
                              : t("bento.routeModeSavedToast")
                          );
                        }
                      }}
                    >
                      {opt.label}
                    </Button>
                  ))}
                </div>
              </dd>
            </div>
          </dl>
        </TabsContent>
        <TabsContent value="tools">
          <div className="ku-tool-actions">
            {isHeadless && <Button variant="outline" disabled={!selectedItem.online || connecting} onClick={()=>onOpenTerminal(selectedItem)}>
              <SquareTerminal />{t("bento.toolOpenTerminal")}</Button>}
            <Button variant="outline" disabled={sendDisabled} onClick={() => quickSendFileRef.current?.click()}>
              <Upload />{t("bento.toolSendFile")}</Button>
            <Button variant="outline" disabled={!selectedItem.online || connecting} onClick={() => onOpenTransfer(selectedItem)}>
              <Download />{t("bento.toolReceiveFile")}</Button>
            {!isHeadless && <>
              <Button variant="outline" disabled={sendDisabled} onClick={() => void handleQuickScreenshot()}>
                <Camera />{quickBusyLabel==="screenshot"?"…":t("bento.toolScreenshot")}</Button>
              <Button variant="outline" disabled={!selectedItem.online || connecting}
                onClick={() => onStartControlWithRecording ? onStartControlWithRecording(selectedItem,preferredMonitorTarget) : handleHeroEnter(false)}>
                <Video />{t("bento.toolRecordScreen")}</Button>
            </>}
            {supportsSecondDisplay && onOpenWirelessSecondDisplay && <Button variant="outline" disabled={!selectedItem.online}
              onClick={() => onOpenWirelessSecondDisplay(selectedItem.deviceId)}><MonitorUp />{t("secondDisplay.shortBtn")}</Button>}
            {onOpenPortMapping && <Button variant="outline" onClick={() => onOpenPortMapping(selectedItem.deviceId)}>
              <Network />{t("portMapping.entryBtn")}{morePorts>0 && <Badge variant="secondary">{morePorts}</Badge>}</Button>}
          </div>
          <Separator className="my-4" />
          <div className="ku-tool-actions">
            {canWakeOnLan && (
              <Button variant="default" disabled={wolBusy} onClick={() => void triggerWolSend()}>
                {wolBusy ? <LoaderCircle className="animate-spin" /> : <Power />}
                {wolBusy ? t("bento.wolWakingBtn") : t("bento.wolWakeBtn")}
              </Button>
            )}
            {!isHeadless && <Button variant="outline" disabled={sendDisabled} onClick={() => void handleQuickLockScreen()}>
              <Lock />{t("bento.toolLockScreen")}</Button>}
            {selectedItem.platformKind==="android" ? (
              supportsCaptureExcludedPrivacyBlackout(
                selectedItem.target,
                selectedItem.kind === "connected" ? selectedItem.host : null
              ) ? (
                <Button variant="outline" disabled={selectedItem.kind!=="connected" || !selectedItem.online}
                  onClick={() => {if (selectedItem.kind==="connected") onControlTarget(selectedItem.host.host_id,selectedItem.target.id,"blackout_on");}}>
                  <MonitorOff />{t("bento.toolBlackout")}</Button>
              ) : null
            ) : <>
              <Button variant="destructive" disabled={sendDisabled} title={!supportsPowerControl && !isVm ? t("bento.powerUpgradeHostHint") : t("bento.toolReboot")} onClick={requestReboot}><RotateCcw />{t("bento.toolReboot")}</Button>
              <Button variant="destructive" disabled={(!selectedItem.online && !isVm) || Boolean(quickBusyLabel)} onClick={requestShutdown}>
                <Power />{t("bento.toolShutdown")}</Button>
            </>}
          </div>
        </TabsContent>
        <TabsContent value="stats">
          {telemetry ? <div className="grid gap-5 md:grid-cols-2">
            {[
              {label:"CPU",pct:cpuPct,detail:""},
              {label:t("bento.metricMemory"),pct:memPct,detail:formatBytesHuman(telemetry.mem_used_bytes)+" / "+formatBytesHuman(telemetry.mem_total_bytes)},
              {label:t("bento.metricDisk")+" "+(telemetry.disk_label||""),pct:diskPct,detail:formatBytesHuman(diskUsedBytes)+" / "+formatBytesHuman(telemetry.disk_total_bytes)},
            ].map(m=><div key={m.label} className="grid gap-1.5">
              <div className="flex items-center justify-between text-sm"><span>{m.label}</span><span className="text-muted-foreground">
                {m.detail} {m.pct===null?"—":m.pct+"%"}</span></div>
              <Progress value={m.pct??0} aria-label={m.label} />
            </div>)}
            <div className="flex justify-between text-sm"><span>{t("bento.metricNetwork")}</span>
              <span>↑ {formatRateBytesPerSec(telemetry.net_tx_bps)}　↓ {formatRateBytesPerSec(telemetry.net_rx_bps)}</span></div>
          </div> : <p className="text-sm text-muted-foreground" role="status">
            {telemetryLoading ? t("desk.loading") : isDeviceConnected ? t("desk.noTelemetry") : t("desk.telemetryHint")}
          </p>}
          {selectedItem.online && selectedItem.kind==="cloud" && <Button className="mt-4" size="sm" variant="outline"
            disabled={telemetryLoading} onClick={() => void handleProbeTelemetryNow()}>
            <RefreshCw className={telemetryLoading?"animate-spin":""}/>{t("desk.statusCheck")}</Button>}
        </TabsContent>
        <TabsContent value="favorites">
          <div className="flex flex-wrap gap-3">
            {!favoriteCards.length && <p className="self-center text-muted-foreground">{t("bento.favoriteEmptyHint")}</p>}
            {favoriteCards.map(fav=><div key={fav.key} className="inline-flex max-w-full items-center rounded-lg border">
              <Button variant="ghost" className="min-w-0" onClick={() => onSelectDevice(fav.key)}
                onDoubleClick={() => onPrimaryEnter(fav, false)}>
                <span className={fav.online ? "size-1.5 rounded-full bg-emerald-600" : "size-1.5 rounded-full bg-muted-foreground"}
                  role="img" aria-label={fav.online ? t("proHome.statusOnline") : t("desk.offline")} />
                <DeviceBadge marker={markerForDevice(fav)} size={22} /><span className="truncate">{fav.displayTitle}</span></Button>
              <Button variant="ghost" size="icon-sm" aria-pressed={fav.favorite} aria-label={fav.favorite?t("desk.unstar"):t("bento.setFavoriteBtn")}
                onClick={() => onToggleDeviceFavorite(fav.deviceId)}><Star fill={fav.favorite?"currentColor":"none"} /></Button>
            </div>)}
            <Button variant="link" onClick={onJumpToDeviceManager}>{t("bento.viewMoreBtn")}<ChevronRight/></Button>
          </div>
        </TabsContent>
      </Tabs>
      <Dialog open={remarkModalOpen} onOpenChange={setRemarkModalOpen}>
        <DialogContent showCloseButton={false}>
          <DialogHeader><DialogTitle>{t("bento.remarkModalTitle")}</DialogTitle>
            <DialogDescription>{selectedItem.rawTitle}</DialogDescription></DialogHeader>
          <form onSubmit={e=>{e.preventDefault();saveRemark(remarkDraft)}} className="grid gap-5">
            <Input autoFocus maxLength={48} value={remarkDraft} aria-label={t("bento.remarkModalTitle")}
              placeholder={t("bento.remarkPlaceholder")} onChange={e => setRemarkDraft(e.target.value)} />
            <DialogFooter>
              {selectedItem.remark && <Button type="button" variant="ghost" className="mr-auto" onClick={()=>saveRemark("")}>{t("bento.remarkClearBtn")}</Button>}
              <Button type="button" variant="outline" onClick={()=>setRemarkModalOpen(false)}>{t("bento.cancelBtn")}</Button>
              <Button type="submit">{t("bento.saveBtn")}</Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
      <AlertDialog open={Boolean(powerConfirmAction)} onOpenChange={v=>{if (!v && !powerBusy) setPowerConfirmAction(null)}}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{powerConfirmAction==="reboot"?t("bento.confirmRebootTitle"):t("bento.confirmShutdownTitle")}</AlertDialogTitle>
            <AlertDialogDescription>{powerConfirmAction==="reboot"
              ? t("bento.confirmRebootDesc",{name:selectedItem.displayTitle})
              : t("bento.confirmShutdownDesc",{name:selectedItem.displayTitle})}</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel disabled={powerBusy}>{t("bento.cancelBtn")}</AlertDialogCancel>
            <Button variant="destructive" disabled={powerBusy} onClick={()=>void handleConfirmPowerControl()}>
              {powerBusy?"…":powerConfirmAction==="reboot"?t("bento.toolReboot"):t("bento.toolShutdown")}
            </Button>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
      <Dialog open={guideModalOpen} onOpenChange={setGuideModalOpen}>
        <DialogContent showCloseButton={false}>
          <DialogHeader><DialogTitle>{t("bento.guideModalTitle")}</DialogTitle>
            <DialogDescription asChild>
              <ol className="grid list-decimal gap-3 pl-4">
                <li>{t("bento.guideStep1")}</li><li>{t("bento.guideStep2")}</li><li>{t("bento.guideStep3")}</li>
              </ol>
            </DialogDescription>
          </DialogHeader>
          <DialogFooter><Button onClick={()=>setGuideModalOpen(false)}>{t("bento.gotItBtn")}</Button></DialogFooter>
        </DialogContent>
      </Dialog>
      <PowerWebhookModal
        open={webhookModalOpen}
        onOpenChange={setWebhookModalOpen}
        t={t}
        deviceId={routeDeviceId}
        deviceName={selectedItem.displayTitle}
        onShowToast={onShowToast}
        onSaved={() => setWebhookActive(hasActiveDevicePowerWebhook(routeDeviceId))}
      />
    </div>
  );
}

export function WorkbenchDeviceManagerView({
  t,
  items,
  layout, setLayout,
  searchQuery, setSearchQuery, loading,
  nowMs,
  onSelectAndGoHome,
  onPrimaryEnter,
  onOpenTransfer,
  onOpenAddModal,
  onOpenGroupModal,
  onToggleFavorite,
  onSetRemark,
  canDeleteDevice,
  onRequestDeleteDevice,
  onWakeDevice,
  wakingDeviceId = null,
}: {
  t: (key: string, params?: Record<string, string | number>) => string;
  items: WorkbenchDeviceItem[];
  layout: "list" | "cards"; setLayout: (layout: "list" | "cards") => void;
  searchQuery: string; setSearchQuery:(value:string)=>void; loading:boolean;
  nowMs: number;
  onSelectAndGoHome: (key: string) => void;
  onPrimaryEnter: (item: WorkbenchDeviceItem) => void;
  onOpenTransfer: (item: WorkbenchDeviceItem) => void;
  onOpenAddModal: () => void;
  onOpenGroupModal: () => void;
  onToggleFavorite: (deviceId: string) => void;
  onSetRemark: (deviceId: string, currentRemark: string, rawTitle: string) => void;
  canDeleteDevice?: (item: WorkbenchDeviceItem) => boolean;
  onRequestDeleteDevice?: (item: WorkbenchDeviceItem) => void;
  onWakeDevice?: (item: WorkbenchDeviceItem) => void;
  wakingDeviceId?: string | null;
  effectiveSelfHostedRelayId?: string | null;
  selectedOfficialNodeId?: string | null;
}) {
  const [filter, setFilter] = useState("all");
  const [, setWebhookTick] = useState(0);
  useEffect(() => {
    const handler = () => setWebhookTick((v) => v + 1);
    window.addEventListener(DEVICE_POWER_WEBHOOK_EVENT, handler);
    return () => window.removeEventListener(DEVICE_POWER_WEBHOOK_EVENT, handler);
  }, []);
  const visible = items.filter(item => filter === "online" ? item.online :
    filter === "offline" ? !item.online : filter === "fav" ? item.favorite : true);
  const filters = [
    ["all", t("desk.all"), items.length],
    ["online", t("proHome.statusOnline"), items.filter(i=>i.online).length],
    ["offline", t("desk.offline"), items.filter(i=>!i.online).length],
    ["fav", t("desk.stars"), items.filter(i=>i.favorite).length],
  ] as const;
  const noDevices = !items.length && !searchQuery.trim();
  // Both layouts project the same device state and actions. Switching layouts cannot
  // alter filters, change the selected device, or grant additional permissions.
  function renderDevice(item: WorkbenchDeviceItem) {
    const ago = !item.online ? formatRelativeOfflineAgo(item.lastSeenMs,nowMs,t):"";
    const paused = item.kind==="cloud" && item.hostDisabled;
    const marker = markerForDevice(item);
    const platform = item.kind==="connected" ? item.host.host_platform : item.node.os_platform;
    const os = markerCaption(marker, platform);
    const canEnter = (item.online || item.platformKind==="vm") && !paused;
    const itemCanWake =
      item.kind === "cloud" &&
      canShowWakeButtonForCloudNode(item.node, marker, {
        hasActiveWebhook: hasActiveDevicePowerWebhook(item.deviceId),
      });
    const isItemWaking = wakingDeviceId === item.deviceId;
    const primary = item.platformKind==="vm" && !item.online ? t("proHome.bootVmBtn") : t("desk.connectNow");
    const status = paused ? t("desk.hostPaused") : item.kind==="connected" && item.online ?
      t("bento.deviceConnectedTag") : item.online ? t("proHome.statusOnline") : t("desk.offline");
    const help = paused ? t("desk.pausedHint") : !item.online ? t("desk.offlineHint") :
      item.kind==="connected" ? resolveHostTransportSummary(t,item.host,{compact:true,includeRtt:true}).label : undefined;
    const favorite = (
      <Button variant="ghost" size="icon-sm" aria-pressed={item.favorite}
        aria-label={(item.favorite?t("desk.unstar"):t("bento.setFavoriteBtn"))+" · "+item.displayTitle}
        onClick={()=>onToggleFavorite(item.deviceId)}>
        <Star className={item.favorite?"fill-foreground":"text-muted-foreground/65"}/>
      </Button>
    );
    const name = (
      <Button variant="ghost" className="h-auto min-w-0 shrink justify-start gap-2.5 px-1.5 py-0.5"
        title={item.displayTitle} onClick={()=>onSelectAndGoHome(item.key)}>
        <DeviceBadge marker={marker} size={32}/>
        <span className="truncate">{item.displayTitle}</span>
      </Button>
    );
    const state = (
      <div className="flex min-w-0 flex-col gap-0.5" title={help}>
        <span className="ku-status">
          <span className={item.online&&!paused?"bg-emerald-600 dark:bg-emerald-400":"bg-muted-foreground/65"} />{status}
        </span>
        {ago && <span className="pl-3.5 text-xs text-muted-foreground">{ago}</span>}
        {item.kind === "connected" && help && <span className="truncate pl-3.5 text-xs text-muted-foreground">{help}</span>}
      </div>
    );
    const action = (
      <div className="flex items-center gap-1.5">
        {itemCanWake && onWakeDevice && (
          <Button size="sm" variant="outline" disabled={isItemWaking}
            onClick={() => onWakeDevice(item)}>
            {isItemWaking ? <LoaderCircle className="size-3.5 animate-spin" /> : <Power className="size-3.5" />}
            {isItemWaking ? t("bento.wolWakingBtn") : t("bento.wolWakeBtn")}
          </Button>
        )}
        <Button size="sm" variant="outline" aria-label={(canEnter?primary:t("bento.detailBtn"))+" · "+item.displayTitle}
          onClick={()=>canEnter?onPrimaryEnter(item):onSelectAndGoHome(item.key)}>
          {canEnter?primary:t("bento.detailBtn")}
          {canEnter && <ArrowUpRight className="size-3.5" />}
        </Button>
      </div>
    );
    const menu = (
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button size="icon-sm" variant="ghost" aria-label={t("desk.hiddenMenu",{device:item.displayTitle})}><Ellipsis /></Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" className="w-48">
          <DropdownMenuItem onSelect={()=>onSelectAndGoHome(item.key)}><Monitor />{t("desk.deviceHelp")}</DropdownMenuItem>
          {itemCanWake && onWakeDevice && (
            <DropdownMenuItem disabled={isItemWaking} onSelect={() => onWakeDevice(item)}>
              <Power />{t("bento.wolWakeBtn")}
            </DropdownMenuItem>
          )}
          <DropdownMenuItem onSelect={()=>onSetRemark(item.deviceId,item.remark??"",item.rawTitle)}>
            <Pencil />{t("bento.remarkBtn")}</DropdownMenuItem>
          <DropdownMenuItem disabled={!item.online} onSelect={()=>onOpenTransfer(item)}>
            <FolderOpen />{t("proHome.toolbarTransfer")}</DropdownMenuItem>
          {onRequestDeleteDevice && (!canDeleteDevice || canDeleteDevice(item)) && <>
            <DropdownMenuSeparator />
            <DropdownMenuItem variant="destructive" onSelect={()=>onRequestDeleteDevice(item)}>
              <Trash2 />{t("desk.removeDevice")}
            </DropdownMenuItem>
          </>}
        </DropdownMenuContent>
      </DropdownMenu>
    );
    if (layout === "cards") return (
      <Card key={item.key} size="sm" className="ku-manager-card min-w-0 gap-4 p-4" role="listitem">
        <div className="-mx-1.5 flex min-w-0 items-center justify-between gap-1">{name}{favorite}</div>
        <div className="min-w-0 flex-1 truncate text-[13px] text-muted-foreground" title={os}>{os || "—"}</div>
        <div className="flex flex-wrap items-center justify-between gap-2 border-t pt-3">
          {state}
          <div className="-mr-1 flex items-center gap-1">{action}{menu}</div>
        </div>
      </Card>
    );
    return (
      <TableRow key={item.key}>
        <TableCell><div className="flex min-w-0 items-center gap-1">{favorite}{name}</div></TableCell>
        <TableCell><span className="block truncate text-muted-foreground" title={os}>{os || "—"}</span></TableCell>
        <TableCell>{state}</TableCell>
        <TableCell><div className="flex items-center justify-end gap-2">{action}{menu}</div></TableCell>
      </TableRow>
    );
  }

  return (
    <section className="ku-page ku-manager">
      <div className="ku-manager-head">
        <div className="relative min-w-0 flex-1">
          <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" />
          <Input type="search" className="h-10 w-full max-w-sm pl-9" value={searchQuery}
            placeholder={t("desk.searchHint")} aria-label={t("proHome.sidebarSearch")}
            onChange={e=>setSearchQuery(e.target.value)} />
        </div>
        <Button variant="outline" onClick={onOpenGroupModal}><FolderCog />{t("desk.groups")}</Button>
        <Button onClick={onOpenAddModal}><Plus />{t("mobile.addDeviceBtn")}</Button>
        <Separator orientation="vertical" className="mx-1 data-vertical:h-6" />
        <ToggleGroup type="single" variant="outline" spacing={0} aria-label={t("desk.viewMode")} value={layout}
          onValueChange={value => { if (value === "list" || value === "cards") setLayout(value); }}>
          <ToggleGroupItem value="list" aria-label={t("desk.listMode")} title={t("desk.listMode")}><List /></ToggleGroupItem>
          <ToggleGroupItem value="cards" aria-label={t("desk.cardsMode")} title={t("desk.cardsMode")}><LayoutGrid /></ToggleGroupItem>
        </ToggleGroup>
      </div>
      <Tabs value={filter} onValueChange={setFilter}>
        <TabsList className="ku-tabbar" variant="line" aria-label={t("bento.navDeviceMgr")}>
          {filters.map(([key,label,n]) => <TabsTrigger key={key} value={key}>{label}
            <span className="ml-0.5 text-xs font-normal tabular-nums text-muted-foreground">{n}</span>
          </TabsTrigger>)}
        </TabsList>
        <TabsContent value={filter} key={filter} className="pt-3">
          {loading && !items.length ? <div role="status">
            <span className="sr-only">{t("desk.loading")}</span>
            {[0,1,2].map(i=><Skeleton key={i} className="my-3 h-12" />)}
          </div> : !visible.length ?
            <Empty className="my-8 min-h-60">
              <EmptyHeader>
                <EmptyMedia variant="icon">{filter==="fav" ? <Star/> : <Monitor/>}</EmptyMedia>
                <EmptyTitle>{noDevices ? t("desk.empty") : t("desk.noFilter")}</EmptyTitle>
                {noDevices ? <EmptyDescription>{t("desk.emptyHint")}</EmptyDescription>
                  : filter==="fav" && !searchQuery.trim() && <EmptyDescription>{t("desk.noFav")}</EmptyDescription>}
              </EmptyHeader>
              {!noDevices && <Button variant="outline" onClick={()=>{setSearchQuery("");setFilter("all")}}>
                {t("desk.clearFilter")}
              </Button>}
            </Empty>
            : layout === "cards" ? (
              <div className="ku-manager-cards" role="list" aria-label={t("desk.devices")}>{visible.map(renderDevice)}</div>
            ) : <Table className="ku-devices">
              <TableHeader>
                <TableRow>
                  <TableHead>{t("desk.devices")}</TableHead>
                  <TableHead>{t("desk.os")}</TableHead>
                  <TableHead>{t("desk.status")}</TableHead>
                  <TableHead className="text-right">{t("desk.actions")}</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {visible.map(renderDevice)}
              </TableBody>
            </Table>}
        </TabsContent>
      </Tabs>
    </section>
  );
}

export function WorkbenchToolboxView({
  t,
  selectedItem,
  hasSecondDisplay,
  onOpenTerminal,
  onOpenTransfer,
  onOpenWall,
  onOpenSecondDisplay,
  onInstallApk,
  onOpenSettings,
  onOpenPortMapping,
  portMappingTotalActiveCount = 0,
}: {
  t: (key: string, params?: Record<string, string | number>) => string;
  selectedItem: WorkbenchDeviceItem | null;
  hasSecondDisplay: boolean;
  onOpenTerminal: () => void;
  onOpenTransfer: () => void;
  onOpenWall: () => void;
  onOpenSecondDisplay: () => void;
  onInstallApk: () => void;
  onOpenSettings: () => void;
  onOpenPortMapping?: (deviceId?: string) => void;
  portMappingTotalActiveCount?: number;
  portMappingActiveCountByDevice?: Record<string, number>;
}) {
  const apkReady = selectedItem?.kind === "connected"
    && (selectedItem.platformKind === "android" || selectedItem.platformKind === "vm");
  const groups = [
    {
      label: t("desk.deviceTools"),
      target: selectedItem?.displayTitle,
      tools: [
        { id: "transfer", title: t("proHome.toolFileTransfer"), desc: t("desk.sendFile"),
          icon: FolderOpen, onClick: onOpenTransfer, disabled: false },
        { id: "terminal", title: t("terminal.toolRemoteTerminal"),
          desc: selectedItem?.online ? t("desk.terminalIntro") : t("desk.needOnline"),
          icon: SquareTerminal, onClick: onOpenTerminal, disabled: !selectedItem?.online },
        { id: "apk", title: t("proHome.toolInstallApk"), desc: apkReady ? t("desk.apkIntro") : t("desk.apkSupport"),
          icon: PackagePlus, onClick: onInstallApk, disabled: !apkReady },
      ],
    },
    {
      label: t("desk.displayTools"),
      tools: [
        { id: "wall", title: t("proHome.toolbarWall"), desc: t("desk.viewWall"),
          icon: LayoutGrid, onClick: onOpenWall, disabled: false },
        { id: "second-display", title: t("secondDisplay.title"),
          desc: hasSecondDisplay ? t("desk.viewSecond") : t("desk.needScreen"),
          icon: MonitorUp, onClick: onOpenSecondDisplay, disabled: !hasSecondDisplay },
      ],
    },
    {
      label: t("desk.moreTools"),
      tools: [
        { id: "security", title: t("desk.securityTools"), desc: t("desk.manageAccess"),
          icon: ShieldCheck, onClick: onOpenSettings, disabled: false },
        { id: "ports", title: t("portMapping.entryBtn"), desc: t("desk.mapPorts"),
          icon: Network, onClick: () => onOpenPortMapping?.(selectedItem?.deviceId), disabled: false },
      ],
    },
  ];

  return (
    <section className="ku-page ku-toolbox">
      {groups.map(group => (
        <section key={group.label}>
          <header className="mb-2 flex items-center justify-between gap-3">
            <h3 className="shrink-0 text-sm font-semibold">{group.label}</h3>
            {group.target && <span className="truncate text-[13px] text-muted-foreground">
              {t("desk.onDevice", {device:group.target})}
            </span>}
          </header>
          <ItemGroup className="gap-0 rounded-xl border">
            {group.tools.map(({id, title, desc, icon: Icon, onClick, disabled}) => (
              <Item key={id} role="listitem" className="ku-tool" data-tool={id}>
                <ItemMedia className="ku-tool-icon"><Icon className="size-[19px]" /></ItemMedia>
                <ItemContent>
                  <ItemTitle>{title}</ItemTitle>
                  <ItemDescription id={"ku-tool-" + id} className="text-[13px]">{desc}</ItemDescription>
                </ItemContent>
                <ItemActions>
                  {id === "ports" && portMappingTotalActiveCount > 0 &&
                    <Badge variant="secondary">{t("desk.activeMaps", {count: portMappingTotalActiveCount})}</Badge>}
                  {!disabled && <ChevronRight className="size-4 text-muted-foreground" />}
                </ItemActions>
                <Button type="button" variant="ghost" className="absolute inset-0 size-full hover:bg-transparent"
                  aria-label={title} aria-describedby={"ku-tool-" + id} disabled={disabled} onClick={onClick} />
              </Item>
            ))}
          </ItemGroup>
        </section>
      ))}
    </section>
  );
}
