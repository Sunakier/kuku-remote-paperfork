import { DecisionDialog } from "./components/DecisionDialog";
import { ArrowLeft, Copy, House, LoaderCircle, Monitor, MonitorOff, PanelsTopLeft, ShieldAlert, X } from "lucide-react";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Button } from "@/components/ui/button";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  capturePointerSafe,
  copyTextSafe,
  emitHostEvent,
  getCurrentWindowLabel,
  isIosClient,
  isWebControllerRuntime,
  listenHostEvent as listen,
  pasteTextSafe,
  remoteApi,
  triggerHapticSafe,
} from "./api/remote";
import { CrispFrameRenderer } from "./utils/crispCanvas";
import { logDiag } from "./utils/diagLogger";
import { localizeRemoteError, parseHostKeyChangedError } from "./utils/errorLocalizer";
import { isHostOnLan } from "./utils/lanTransport";
import {
  isRemoteHostOtaActive,
  isRemoteHostOtaDone,
  isRemoteHostOtaError,
} from "./utils/remoteHostOta";
import { isRemoteAudioPacket, RemoteAudioStreamPlayer } from "./utils/remoteAudioPlayer";
import {
  HardwareH264StreamDecoder,
  type H264CodecSupport,
  LIVE_H264_PACKET_MAGIC,
  probeWebCodecsH264,
} from "./utils/h264Decoder";
import {
  adaptHidForTargetDesktop,
  HID_LOCK_CAPS_ON,
  HID_LOCK_CAPS_SYNC,
  HID_LOCK_NUM_ON,
  HID_LOCK_NUM_SYNC,
  isPrimaryClipboardChord,
  keyboardEventLockFlags,
  keyboardEventModifiersMask,
  modifierBitForDomCode,
  normalizeModifiersForKeyUp,
  reconcileStaleHeldModifiers,
  resolveKeyboardEventHid,
  shouldSwapMacWinChords,
  SmartHybridMetaController,
} from "./utils/hidKeyMap";
import {
  applyLayoutBoxZoomToElement,
  autoPanForCursor,
  clampViewport,
  clientToRemoteNorm,
  computeTrackpadDelta,
  DEFAULT_VIEWPORT,
  isViewportPannable,
  loadDesktopTouchMode,
  normalizeDesktopWheel,
  panViewportByPixels,
  panViewportToRevealPoint,
  pinchZoomAround,
  saveDesktopTouchMode,
  type DesktopTouchMode,
  type ViewportTransform,
} from "./utils/kukuDesktopInput";

// Pre-warm WebCodecs H.264 hardware capability check at module boot so entering a session subscribes in 0ms.
void probeWebCodecsH264();
import {
  AppsLauncherIcon,
  FolderTransferIcon,
  KuKuBotLogo,
  MonitorIcon,
  MoonIcon,
  RemoteAssistPlusIcon,
  ScanConnectIcon,
  SunIcon,
  UserAvatarIcon,
  WirelessSecondDisplayIcon,
} from "./components/Icons";
import {
  buildEligibleSecondDisplayHosts,
  WirelessSecondDisplayModal,
  type WirelessDesktopHostOption,
  type WirelessSecondDisplayLaunchParams,
} from "./components/WirelessSecondDisplayModal";
import { DeviceDashboard, type DeviceFilterKind } from "./components/DeviceDashboard";
import { DesktopSplitHome } from "./components/DesktopSplitHome";
import { ScreenWallGridView } from "./components/ScreenWallGridView";
import { getSavedDisplaySystemScale } from "./utils/displaySystemScalePolicy";
import {
  loadScreenWallConfig,
  reconcileConnectedWallTargets,
  saveScreenWallConfig,
  SCREEN_WALL_STORAGE_KEY,
  toggleScreenWallItem,
  type ResolvedWallTile,
  type ScreenWallConfig,
} from "./utils/screenWallEngine";
import { HostGuardFloatingWindow, InAppHostGuardStrip } from "./components/HostGuardBanner";
import { CrashReportDialog } from "./components/CrashReportDialog";
import { RemoteStageView } from "./components/RemoteStageView";
import { RemoteTerminalView } from "./components/RemoteTerminalView";
import { TransferToolsView } from "./components/TransferToolsView";
import {
  isBossKeyRecordingActive,
  SettingsCenterView,
  type SettingsMenuSection,
} from "./components/SettingsCenterView";
import {
  PortMappingPanel,
  type PortMappingDeviceOption,
  type PortMappingPrefillRequest,
} from "./components/PortMappingPanel";
import {
  AvatarPickerModal,
  loadLocalAvatar,
  resolveEffectiveAvatar,
  UserAvatar,
} from "./components/UserAvatar";
import { AnnouncementsButton, AnnouncementsDialog } from "./components/AnnouncementsDialog";
import {
  StartupUpdateAndAnnouncementPopups,
  useOfficialAnnouncementsState,
} from "./components/UpdateAndAnnouncementCenter";
import { AboutAndFeedbackModal } from "./components/AboutAndFeedbackModal";
import {
  applyThemePreferencesToDom,
  loadThemePreferences,
  resolveEffectiveThemeMode,
  saveThemePreferences,
  THEME_V2_STORAGE_KEY,
  THEME_V2_SYNC_EVENT,
  type ThemePreferencesV2,
} from "./theme/themeEngine";
import { LOCAL_STYLE_KEY } from "./theme/shadcnPresets";
import {
  buildSyncedSelfHostedRelaysEnvelope,
  loadRelayTombstones,
  mergeDeviceUserMetaMaps,
  mergeSelfHostedRelayLists,
  parseCloudClientPreferences,
  recordRelayTombstone,
  saveDeviceUserMetaMap,
  saveRelayTombstones,
  serializeCloudClientPreferences,
  useDeviceUserMetadata,
  type DeviceUserMetaMap,
} from "./utils/deviceMetadata";
import {
  decodeRelayBundleCode,
  decodeRelayQuickCodeSync,
  isEncryptedRelayBundleCode,
  parseFallbackConsentError,
} from "./utils/relayNodeCode";
import {
  AddDeviceModal,
  type AddDeviceTab,
  HostKeyChangedModal,
  type HostKeyChangedPromptState,
  PinPromptModal,
  SelfHostedFallbackConsentModal,
  type SelfHostedFallbackPromptState,
  VmSwitchGuardModal,
  type LivePendingAuthState,
  type VmSwitchGuardState,
} from "./components/RemoteModals";
import {
  DesktopQrLoginPanel,
  MobileQrScannerModal,
} from "./components/QrLoginAndScanModals";
import { ControlCenterSsoSection } from "./components/ControlCenterSsoSection";
import { HostAntiFraudConfirmModal } from "./components/HostAntiFraudConfirmModal";
import { WebLoginPersistenceToggle } from "./components/WebLocalStateCard";
import { QuickExitController } from "./utils/quickExitDetector";
import {
  computeToggleLockHideTopBarPatch,
  cycleNextMacWinKeymapMode,
  loadHostPrivacyPreferencesMap,
  loadStageShortcutPreferences,
  resolveDesiredMobileStageOrientation,
  resolveHostPrivacyPreferences,
  resolveInitialStageDisplayPrefs,
  saveHostPrivacyPreference,
  saveStageDisplayPreferences,
  saveStageShortcutPreferences,
  STAGE_PREFS_STORAGE_KEY,
  STAGE_PREFS_SYNC_EVENT,
  STAGE_PRIVACY_PREFS_STORAGE_KEY,
  STAGE_PRIVACY_PREFS_SYNC_EVENT,
  type CssStageRotationDeg,
  type MacWinKeymapMode,
  type MobileNativeOrientationCommand,
  type MobileStageOrientationMode,
  type StageShortcutPreferences,
} from "./utils/stageViewportPreferences";
import {
  clampPhysicalScale,
  projectClientToStageNorm,
  stepCustomPhysicalScale,
  stepLockedEdgeAutoPan,
  zoomStageAtAnchor,
  type EdgePushGlowState,
  type StageViewportMetrics,
  type StageViewportState,
} from "./utils/stageViewportEngine";
import {
  AppLockSetupModal,
  loadAppLockConfig,
  MobileAppLockOverlay,
  saveAppLockConfig,
  type AppLockConfig,
} from "./components/MobileAppLockOverlay";
import {
  DEVICE_ROUTE_MODE_STORAGE_KEY,
  DEVICE_ROUTE_OVERRIDE_EVENT,
  resolveDeviceRouteModeOverrideForConnect,
  setDeviceRouteModeOverride,
  type DeviceRouteModeOverride,
} from "./utils/deviceRouteOverride";
import { useI18n } from "./i18n";
import type {
  AccountSessionView,
  AgentHostStatusView,
  AppSsoChallengeView,
  BuildFlavorInfo,
  BuiltinKeymapSummary,
  ConnectedHostView,
  ConnectionRouteMode,
  DesktopPermissionStatus,
  DiscoveredPeer,
  EphemeralTunnelInfo,
  InputDomainEvent,
  KeymapProfile,
  LocalCrashPendingReport,
  LocalClipboardFileItem,
  LocalPackagePreview,
  MeshNodeSummary,
  OfficialRelayNodeCert,
  PortMappingRuleRuntimeView,
  PrivateCloudStatusView,
  RemoteAppEntry,
  RemoteAppLaunchUri,
  RemoteAuthPendingEvent,
  RemoteClipboardFileItem,
  RemoteHostUpdateStatus,
  RemoteHostUpdatingHandoffEvent,
  RemoteMcpControlState,
  RemoteNodeKind,
  RemoteTargetSummary,
  ResolveStreamQualityOptions,
  SavedHostBookmark,
  SelfHostedRelayNode,
  StageTabDropActionResult,
  StageTabDropProbeResult,
  StageTabEntry,
  StageTabMergeHoverEvent,
  StageWindowSummary,
  StageWindowTabsPayload,
  StreamQualityPreset,
  UiPreferencesView,
} from "./types/remote";
import {
  OFFICIAL_RELAY_OVERRIDE_ID,
  resolveStreamQualityWire,
} from "./types/remote";
import {
  computeClipboardContentSignature,
  evaluateSmartClipboardEntrySync,
  formatClipboardRelativeAge,
} from "./utils/smartClipboard";

function isSameJsonArray<T>(prev: readonly T[], next: readonly T[]): boolean {
  if (prev === next) return true;
  if (prev.length === 0 && next.length === 0) return true;
  if (prev.length !== next.length) return false;
  return JSON.stringify(prev) === JSON.stringify(next);
}

function isSameJsonValue<T>(prev: T, next: T): boolean {
  if (Object.is(prev, next)) return true;
  if (prev == null || next == null) return false;
  return JSON.stringify(prev) === JSON.stringify(next);
}

function measureViewerPhysicalScreen(): { shortPx: number; longPx: number } {
  if (typeof window === "undefined") {
    return { shortPx: 0, longPx: 0 };
  }
  const dpr = Math.max(1, window.devicePixelRatio || 1);
  const scrW = window.screen?.width || 0;
  const scrH = window.screen?.height || 0;
  const winW = window.innerWidth || 0;
  const winH = window.innerHeight || 0;
  const physW = Math.round(Math.max(scrW, winW) * dpr);
  const physH = Math.round(Math.max(scrH, winH) * dpr);
  return {
    shortPx: Math.min(physW, physH),
    longPx: Math.max(physW, physH),
  };
}

type QueryWindowView =
  | { kind: "main" }
  | { kind: "settings" }
  | { kind: "host-guard" }
  | { kind: "crash" }
  | { kind: "vm"; hostId: string; targetId: string };

const CURSOR_KIND_CSS_MAP: readonly string[] = [
  "default",
  "pointer",
  "text",
  "crosshair",
  "grab",
  "grabbing",
  "ew-resize",
  "ns-resize",
  "nwse-resize",
  "nesw-resize",
  "not-allowed",
  "wait",
  "none",
];

function cursorShapeByteToCss(shape: number, visible: boolean): string {
  // Only hide the local CSS cursor when the remote host explicitly embedded the cursor inside the
  // H.264 video stream (`CursorShapeKind::EmbeddedInVideo`, `shape === 13`). When the remote OS
  // hides its own cursor (`!visible` or `CursorShapeKind::Hidden`, `shape === 12`, e.g. macOS
  // `setHiddenUntilMouseMoves` on typing or headless Mac), return `"default"` so Controller Cursor
  // mode (`showsCursor = false` on host) never leaves zero visible cursors on screen.
  if (shape === 13) return "none";
  if (!visible || shape === 12) return "default";
  return CURSOR_KIND_CSS_MAP[shape] ?? "default";
}

function isTauriRuntime(): boolean {
  return (
    typeof window !== "undefined" &&
    ("__TAURI_INTERNALS__" in window || Boolean(window.__KUKU_OHOS__))
  );
}

function blurFocusedStageControlElement(): void {
  if (typeof document === "undefined") return;
  const activeEl = document.activeElement;
  if (!(activeEl instanceof HTMLElement)) return;
  const tag = activeEl.tagName.toLowerCase();
  if (
    tag !== "body" &&
    tag !== "html" &&
    tag !== "input" &&
    tag !== "textarea" &&
    tag !== "select" &&
    !activeEl.isContentEditable
  ) {
    activeEl.blur();
  }
}

function isLocalMacClient(): boolean {
  if (typeof navigator === "undefined") return false;
  return /Mac|Macintosh/i.test(navigator.platform || navigator.userAgent) && !isIosClient();
}

function isEditableElement(el: Element | null): boolean {
  if (!el) return false;
  const htmlEl = el as HTMLElement;
  const tag = htmlEl.tagName?.toLowerCase();
  return (
    tag === "input" ||
    tag === "textarea" ||
    tag === "select" ||
    Boolean(htmlEl.isContentEditable)
  );
}

function isLocalEditableElement(el: Element | null): boolean {
  return Boolean(el && isEditableElement(el) && !el.hasAttribute("data-kuku-remote-ime"));
}

function parseQueryWindowView(): QueryWindowView {
  if (typeof window === "undefined") return { kind: "main" };
  const params = new URLSearchParams(window.location.search);
  const view = params.get("view");
  if (view === "host-guard") return { kind: "host-guard" };
  if (view === "crash") return { kind: "crash" };
  if (view === "settings") return { kind: "settings" };
  if (view === "vm") {
    const hostId = params.get("hostId") ?? "";
    const targetId = params.get("targetId") ?? "";
    if (hostId && targetId) return { kind: "vm", hostId, targetId };
  }
  return { kind: "main" };
}

function parseIsDedicatedSlotWindow(): boolean {
  if (typeof window === "undefined") return false;
  return new URLSearchParams(window.location.search).get("dedicatedSlot") === "1";
}

const HIDE_HOST_CURSOR_STORAGE_KEY = "kuku-remote-hide-host-cursor-v1";

function loadSavedHideHostCursorMap(): Record<string, boolean> {
  if (typeof window === "undefined") return {};
  try {
    const raw = window.localStorage.getItem(HIDE_HOST_CURSOR_STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as unknown;
    if (parsed && typeof parsed === "object") {
      return parsed as Record<string, boolean>;
    }
  } catch {
    // ignore storage access errors
  }
  return {};
}

function saveHideHostCursorPreference(hostId: string, hidden: boolean): void {
  if (typeof window === "undefined" || !hostId) return;
  try {
    const cur = loadSavedHideHostCursorMap();
    if (hidden) {
      cur[hostId] = true;
    } else {
      delete cur[hostId];
    }
    window.localStorage.setItem(HIDE_HOST_CURSOR_STORAGE_KEY, JSON.stringify(cur));
  } catch {
    // ignore storage access errors
  }
}

const SECOND_DISPLAY_PROVISIONING_STORAGE_KEY = "kuku-remote-second-display-provisioning";
const SECOND_DISPLAY_PENDING_SWITCH_STORAGE_KEY = "kuku-remote-second-display-pending-switch";

type SecondDisplayProvisioningState = {
  hostId: string;
  hostName: string;
  params: WirelessSecondDisplayLaunchParams;
  status: "installing" | "error";
  error?: string;
};

type SecondDisplaySwitchPayload = {
  hostId: string;
  targetId: string;
  targets: RemoteTargetSummary[];
  touchMode: DesktopTouchMode;
  hidePhysicalCursor: boolean;
  supportsHideHostCursor: boolean;
  updatedAt?: number;
};

function parseQueryLaunchUri(): RemoteAppLaunchUri | null {
  if (typeof window === "undefined") return null;
  const params = new URLSearchParams(window.location.search);
  if (params.get("view") !== "standalone") return null;
  const rawUri = params.get("uri");
  if (!rawUri) return null;
  try {
    const url = new URL(rawUri.replace("kukuremote://", "https://remote.kukuvm.com/"));
    const host = url.searchParams.get("host");
    const target = url.searchParams.get("target");
    const pkg = url.searchParams.get("pkg");
    if (!host || !target || !pkg) return null;
    return {
      host,
      target,
      package_name: pkg,
      orientation: url.searchParams.get("orientation"),
      standalone: url.searchParams.get("standalone") !== "0",
      title: url.searchParams.get("title"),
      addr: url.searchParams.get("addr"),
    };
  } catch {
    return null;
  }
}

export default function App() {
  const { t, language, setLanguage, locales } = useI18n();
  const [windowView] = useState<QueryWindowView>(() => parseQueryWindowView());
  const [isNarrowViewport, setIsNarrowViewport] = useState<boolean>(() =>
    typeof window !== "undefined" && typeof window.matchMedia === "function"
      ? window.matchMedia("(max-width: 900px)").matches
      : false
  );
  useEffect(() => {
    if (typeof window === "undefined" || typeof window.matchMedia !== "function") return;
    const mq = window.matchMedia("(max-width: 900px)");
    const onChange = (ev: MediaQueryListEvent) => setIsNarrowViewport(ev.matches);
    setIsNarrowViewport(mq.matches);
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);
  const [flavorInfo, setFlavorInfo] = useState<BuildFlavorInfo | null>(null);
  const flavorInfoRef = useRef<BuildFlavorInfo | null>(null);
  flavorInfoRef.current = flavorInfo;
  const isNativeMobilePlatform = useCallback((): boolean => {
    if (typeof window === "undefined") return false;
    const os = flavorInfoRef.current?.os_platform;
    return (
      os === "android" ||
      os === "ios" ||
      isIosClient() ||
      /android|iphone|ipad|openharmony.*(phone|tablet)|harmonyos.*mobile/i.test(navigator.userAgent)
    );
  }, []);
  const isMobileClient = useCallback((): boolean => {
    if (typeof window === "undefined") return false;
    return isNativeMobilePlatform() || window.matchMedia("(max-width: 900px)").matches;
  }, [isNativeMobilePlatform]);
  const [connectionRouteMode, setConnectionRouteMode] =
    useState<ConnectionRouteMode>("p2p_first");
  const connectionRouteModeRef = useRef<ConnectionRouteMode>("p2p_first");
  connectionRouteModeRef.current = connectionRouteMode;
  const [deviceRouteOverrideRev, setDeviceRouteOverrideRev] = useState<number>(0);
  const latestNativeWheelPhaseRef = useRef<{ phaseFlags: number; ts: number }>({
    phaseFlags: 0,
    ts: 0,
  });
  const nativeStageScrollActiveRef = useRef<boolean>(false);
  const lastNativeTrackpadEventAtRef = useRef<number>(0);
  const legacyPinchAccumRef = useRef<number>(0);
  const activeDirectTouchCountRef = useRef<number>(0);
  const [account, setAccount] = useState<AccountSessionView | null>(null);
  const [themePrefs, setThemePrefsState] = useState<ThemePreferencesV2>(() =>
    loadThemePreferences()
  );
  const [theme, setThemeState] = useState<"dark" | "light">(() =>
    resolveEffectiveThemeMode(loadThemePreferences().mode)
  );
  const cloudPrefsPushTimerRef = useRef<number | null>(null);
  const lastAppliedCloudPrefsRef = useRef<string>("");
  const [relaySyncEnabled, setRelaySyncEnabled] = useState<boolean>(false);
  const [relaySyncIncludeKeys, setRelaySyncIncludeKeys] = useState<boolean>(false);
  const [relaySyncPassphrase, setRelaySyncPassphraseState] = useState<string | null>(null);
  const [cloudE2eeNeedsUnlock, setCloudE2eeNeedsUnlock] = useState<boolean>(false);
  const [hasCloudRelaySyncEnvelope, setHasCloudRelaySyncEnvelope] = useState<boolean>(false);
  const [fallbackConsentPrompt, setFallbackConsentPrompt] =
    useState<SelfHostedFallbackPromptState | null>(null);
  const [fallbackConsentBusy, setFallbackConsentBusy] = useState<boolean>(false);
  const relaySyncEnabledRef = useRef<boolean>(false);
  relaySyncEnabledRef.current = relaySyncEnabled;
  const relaySyncIncludeKeysRef = useRef<boolean>(false);
  relaySyncIncludeKeysRef.current = relaySyncIncludeKeys;
  const relaySyncPassphraseRef = useRef<string | null>(null);
  relaySyncPassphraseRef.current = relaySyncPassphrase;
  const selfHostedNodesLatestRef = useRef<SelfHostedRelayNode[]>([]);
  const themePrefsLatestRef = useRef<ThemePreferencesV2>(themePrefs);
  themePrefsLatestRef.current = themePrefs;
  const deviceMetaLatestRef = useRef<DeviceUserMetaMap>({});
  const [portMappingRules, setPortMappingRules] = useState<PortMappingRuleRuntimeView[]>([]);
  const [ephemeralTunnels, setEphemeralTunnels] = useState<EphemeralTunnelInfo[]>([]);
  const [portMappingModalOpen, setPortMappingModalOpen] = useState<boolean>(false);
  const [portMappingDeviceId, setPortMappingDeviceId] = useState<string>("");
  const [portMappingPrefill, setPortMappingPrefill] =
    useState<PortMappingPrefillRequest | null>(null);
  const [disconnectConfirmHostId, setDisconnectConfirmHostId] = useState<string | null>(null);
  const localRelaySyncOptOutRef = useRef<boolean>(
    typeof window !== "undefined" &&
      window.localStorage.getItem("kuku-remote-relay-sync-local-optout") === "1"
  );

  const pushCloudPrefsNow = useCallback(
    async (overrides?: {
      theme?: ThemePreferencesV2;
      devices?: DeviceUserMetaMap;
      nodes?: SelfHostedRelayNode[];
      syncEnabled?: boolean;
      includeKeys?: boolean;
      passphrase?: string | null;
    }) => {
      if (!account?.signed_in || account.trust_mode === "temporary") return;
      const wantSync = overrides?.syncEnabled ?? relaySyncEnabledRef.current;
      const wantKeys = overrides?.includeKeys ?? relaySyncIncludeKeysRef.current;
      const pass =
        overrides?.passphrase !== undefined
          ? overrides.passphrase
          : relaySyncPassphraseRef.current;
      const nodesToSync = overrides?.nodes ?? selfHostedNodesLatestRef.current;
      const relayEnvelope = wantSync
        ? await buildSyncedSelfHostedRelaysEnvelope({
            enabled: true,
            includeKeys: wantKeys,
            nodes: nodesToSync,
            syncPassphrase: pass,
            deletedIds: loadRelayTombstones(),
          })
        : undefined;
      const pmSnap = await remoteApi.exportPortMappingSyncSnapshot().catch(() => null);
      const portMappingEnvelope = pmSnap
        ? {
            enabled: true,
            updatedAtMs: pmSnap.updated_at_ms || Date.now(),
            rules: pmSnap.rules,
            deletedIds: pmSnap.deleted_ids,
          }
        : undefined;
      const json = serializeCloudClientPreferences(
        overrides?.theme ?? themePrefsLatestRef.current,
        overrides?.devices ?? deviceMetaLatestRef.current,
        relayEnvelope,
        portMappingEnvelope
      );
      lastAppliedCloudPrefsRef.current = json;
      const nextAcc = await remoteApi.updateAccountProfile({ clientPrefsJson: json });
      setAccount(nextAcc);
      setHasCloudRelaySyncEnvelope(Boolean(relayEnvelope?.enabled));
    },
    [account?.signed_in, account?.trust_mode]
  );

  const scheduleCloudPrefsUpload = useCallback(
    (
      nextTheme?: ThemePreferencesV2,
      nextDevices?: DeviceUserMetaMap,
      nextNodes?: SelfHostedRelayNode[]
    ) => {
      if (typeof window === "undefined") return;
      if (nextTheme) themePrefsLatestRef.current = nextTheme;
      if (nextDevices) deviceMetaLatestRef.current = nextDevices;
      if (nextNodes) selfHostedNodesLatestRef.current = nextNodes;
      if (cloudPrefsPushTimerRef.current !== null) {
        window.clearTimeout(cloudPrefsPushTimerRef.current);
      }
      cloudPrefsPushTimerRef.current = window.setTimeout(() => {
        cloudPrefsPushTimerRef.current = null;
        void pushCloudPrefsNow().catch(() => {});
      }, 650);
    },
    [pushCloudPrefsNow]
  );

  const {
    metaMap: deviceMetaMap,
    setMetaMap: setDeviceMetaMap,
    setDeviceRemark,
    toggleDeviceFavorite,
  } = useDeviceUserMetadata((nextDevices) => {
    scheduleCloudPrefsUpload(themePrefsLatestRef.current, nextDevices);
  });
  deviceMetaLatestRef.current = deviceMetaMap;

  const handleChangeThemePrefs = useCallback(
    (next: ThemePreferencesV2) => {
      const resolved = saveThemePreferences(next);
      setThemePrefsState(next);
      setThemeState(resolved);
      scheduleCloudPrefsUpload(next, deviceMetaMap);
    },
    [deviceMetaMap, scheduleCloudPrefsUpload]
  );

  const setTheme = useCallback(
    (updater: "dark" | "light" | ((prev: "dark" | "light") => "dark" | "light")) => {
      const nextMode = typeof updater === "function" ? updater(theme) : updater;
      const nextPrefs: ThemePreferencesV2 = {
        ...themePrefs,
        mode: nextMode,
        updatedAtMs: Date.now(),
      };
      handleChangeThemePrefs(nextPrefs);
    },
    [handleChangeThemePrefs, theme, themePrefs]
  );
  const [accountModalOpen, setAccountModalOpen] = useState(false);
  const [accountManageOpen, setAccountManageOpen] = useState(false);
  const [avatarPickerOpen, setAvatarPickerOpen] = useState(false);
  const [localAvatar, setLocalAvatar] = useState<string>(() => loadLocalAvatar());
  const [authMode, setAuthMode] = useState<"qr" | "login" | "register" | "private">(() =>
    isMobileClient() ? "login" : "qr"
  );
  const [qrScannerOpen, setQrScannerOpen] = useState(false);
  const [appLockConfig, setAppLockConfig] = useState<AppLockConfig>(() => loadAppLockConfig());
  const [appLocked, setAppLocked] = useState<boolean>(
    () => isMobileClient() && loadAppLockConfig().enabled
  );
  const [appLockSetupOpen, setAppLockSetupOpen] = useState(false);
  const [biometricAvailable, setBiometricAvailable] = useState(false);
  const appHiddenAtRef = useRef<number>(0);
  const lastRemoteActiveAtRef = useRef<number>(Date.now());
  const prevHostInputEventsRef = useRef<number>(0);
  const [emailInput, setEmailInput] = useState("");
  const [passwordInput, setPasswordInput] = useState("");
  const [displayNameInput, setDisplayNameInput] = useState("");
  const [privateCloud, setPrivateCloud] = useState<PrivateCloudStatusView | null>(null);
  const [privateNodeInput, setPrivateNodeInput] = useState("");
  const [privateKeyInput, setPrivateKeyInput] = useState("");
  const [privateBusy, setPrivateBusy] = useState(false);
  const [peerIdInput, setPeerIdInput] = useState("");
  const [currentPwdInput, setCurrentPwdInput] = useState("");
  const [newPwdInput, setNewPwdInput] = useState("");
  const [forgotPasswordOpen, setForgotPasswordOpen] = useState(false);
  const [resetCodeInput, setResetCodeInput] = useState("");
  const [resetNewPwdInput, setResetNewPwdInput] = useState("");
  const [resetCooldownSecs, setResetCooldownSecs] = useState(0);
  const [resetBusy, setResetBusy] = useState(false);
  const [announcementsOpen, setAnnouncementsOpen] = useState(() => {
    if (windowView.kind !== "settings") return false;
    const params = new URLSearchParams(window.location.search);
    return params.get("section") === "announcements";
  });
  const announcementsTriggerRef = useRef<HTMLButtonElement>(null);
  const [aboutModalOpen, setAboutModalOpen] = useState(false);
  const [aboutInitialTab, setAboutInitialTab] = useState<"about" | "feedback" | "history">("about");
  const [aboutInitialCategory, setAboutInitialCategory] = useState<string | undefined>(undefined);
  const [addDeviceInitialTab, setAddDeviceInitialTab] = useState<AddDeviceTab>("peer_id");
  const [agentPinDraft, setAgentPinDraft] = useState("");
  const apkFileInputRef = useRef<HTMLInputElement | null>(null);
  const genericFileInputRef = useRef<HTMLInputElement | null>(null);
  const [authBusy, setAuthBusy] = useState(false);
  const [activeSection, setActiveSection] = useState<
    "devices" | "wall" | "stage" | "apps" | "transfer" | "settings" | "terminal" | "assist"
  >("devices");
  const [settingsMenuRequest, setSettingsMenuRequest] = useState<{
    // No explicit target means General on desktop, the Profile hub on mobile.
    section?: SettingsMenuSection;
    seq: number;
  }>({ seq: 0 });
  const prevNonSettingsSectionRef = useRef<
    "devices" | "wall" | "stage" | "apps" | "transfer" | "terminal" | "assist"
  >("devices");
  useEffect(() => {
    if (activeSection !== "settings") {
      prevNonSettingsSectionRef.current = activeSection;
    }
  }, [activeSection]);
  const [assistTargetInput, setAssistTargetInput] = useState("");
  const [assistCodeInput, setAssistCodeInput] = useState("");
  const [deviceFilter, setDeviceFilter] = useState<DeviceFilterKind>("all");
  const [searchQuery, setSearchQuery] = useState("");
  const [collapsedGroups, setCollapsedGroups] = useState<Record<string, boolean>>({});
  const [addDeviceModalOpen, setAddDeviceModalOpen] = useState(false);
  const [cloudNodes, setCloudNodes] = useState<MeshNodeSummary[]>([]);
  const [cloudNodesLoaded, setCloudNodesLoaded] = useState(false);
  const officialCloudNodesRef = useRef<MeshNodeSummary[]>([]);
  const privateCloudNodesRef = useRef<MeshNodeSummary[]>([]);
  const cloudSyncSeqRef = useRef(0);
  const cloudSyncInFlightRef = useRef(false);
  const lastCloudAccountIdentityRef = useRef<string>("");

  const applyCloudNodeSources = useCallback(
    (
      patch: { official?: MeshNodeSummary[]; private?: MeshNodeSummary[] },
      options?: { markLoaded?: boolean }
    ) => {
      if (patch.official !== undefined) {
        officialCloudNodesRef.current = patch.official;
      }
      if (patch.private !== undefined) {
        privateCloudNodesRef.current = patch.private;
      }
      const merged = new Map<string, MeshNodeSummary>();
      for (const n of officialCloudNodesRef.current) {
        merged.set(n.device_id, n);
      }
      for (const n of privateCloudNodesRef.current) {
        if (!merged.has(n.device_id)) {
          merged.set(n.device_id, n);
        }
      }
      const nextNodes = Array.from(merged.values());
      setCloudNodes((prev) => (isSameJsonArray(prev, nextNodes) ? prev : nextNodes));
      if (options?.markLoaded !== false) {
        setCloudNodesLoaded(true);
      }
    },
    []
  );

  const cloudAccountIdentity = account?.signed_in
    ? `${account.cloud_url ?? ""}|${account.email ?? ""}|${account.device_id ?? ""}`
    : "";

  useEffect(() => {
    if (lastCloudAccountIdentityRef.current === cloudAccountIdentity) return;
    const prevIdentity = lastCloudAccountIdentityRef.current;
    lastCloudAccountIdentityRef.current = cloudAccountIdentity;
    if (!cloudAccountIdentity || prevIdentity) {
      cloudSyncSeqRef.current += 1;
      setCloudNodesLoaded(false);
      applyCloudNodeSources({ official: [] }, { markLoaded: false });
    }
  }, [applyCloudNodeSources, cloudAccountIdentity]);
  const [officialNodes, setOfficialNodes] = useState<OfficialRelayNodeCert[]>([]);
  // Settings refreshes on Network entry. Recreating this callback on every
  // response re-triggers that effect, even for an unchanged empty list.
  const refreshSettingsOfficialNodes = useCallback(() => {
    void remoteApi.listOfficialRelayNodes().then(setOfficialNodes).catch(() => {});
  }, []);
  const [selectedOfficialNodeId, setSelectedOfficialNodeId] = useState<string>("");
  const [selfHostedNodes, setSelfHostedNodes] = useState<SelfHostedRelayNode[]>([]);
  selfHostedNodesLatestRef.current = selfHostedNodes;
  const [selectedSelfHostedId, setSelectedSelfHostedId] = useState<string>("");

  const handleChangeSelectedSelfHostedId = useCallback((nextId: string) => {
    setSelectedSelfHostedId(nextId);
    void remoteApi
      .syncUiPreferences({ preferredSelfHostedRelayId: nextId || "" })
      .catch(() => {});
  }, []);

  const effectiveSelfHostedRelayId = useMemo<string | null>(() => {
    if (selectedSelfHostedId === OFFICIAL_RELAY_OVERRIDE_ID) {
      return OFFICIAL_RELAY_OVERRIDE_ID;
    }
    if (selectedSelfHostedId === "private-cloud" && privateCloud?.enabled) {
      return "private-cloud";
    }
    if (
      selectedSelfHostedId &&
      selfHostedNodes.some((n) => n.id === selectedSelfHostedId)
    ) {
      return selectedSelfHostedId;
    }
    if (selfHostedNodes.length > 0) {
      const withKey = selfHostedNodes.find((n) =>
        Boolean(n.access_token && n.access_token.trim())
      );
      return withKey?.id ?? selfHostedNodes[0].id;
    }
    if (privateCloud?.enabled) {
      return "private-cloud";
    }
    return null;
  }, [selectedSelfHostedId, selfHostedNodes, privateCloud?.enabled]);
  const [shNameInput, setShNameInput] = useState("");
  const [shUrlInput, setShUrlInput] = useState("");
  const [shLinkModeInput, setShLinkModeInput] = useState<"auto" | "https_stream" | "https_poll">("auto");
  const [shKeyInput, setShKeyInput] = useState("");
  const [shPubkeyInput, setShPubkeyInput] = useState("");
  const [shRoomInput, setShRoomInput] = useState("");
  const [selfAccountAck, setSelfAccountAck] = useState(false);
  const [quickTextInput, setQuickTextInput] = useState("");
  const [agentHostStatus, setAgentHostStatus] = useState<AgentHostStatusView | null>(null);
  const [pendingEnableHostAction, setPendingEnableHostAction] = useState<(() => void) | null>(null);
  const [desktopPermissions, setDesktopPermissions] = useState<DesktopPermissionStatus | null>(null);
  const stageBoxRef = useRef<HTMLDivElement | null>(null);
  const stageWrapRef = useRef<HTMLDivElement | null>(null);
  const stageTransformDomRef = useRef<HTMLDivElement | null>(null);
  const streamDimsRef = useRef<{ w: number; h: number }>({ w: 0, h: 0 });
  const stageBackHandlerRef = useRef<(() => boolean) | null>(null);
  const lastRootBackPressRef = useRef<number>(0);
  const cachedCanvasRectRef = useRef<DOMRect | null>(null);
  const cachedStageRectRef = useRef<DOMRect | null>(null);
  const cachedWrapRectRef = useRef<DOMRect | null>(null);
  const lastStageRectSampleMsRef = useRef<number>(0);
  const hadDomPointerLockRef = useRef<boolean>(false);
  const pendingNativeWarpRef = useRef<{
    at: number;
    targetX: number;
    targetY: number;
  } | null>(null);
  const unlockedOverflowHoverRef = useRef<{
    active: boolean;
    localViewX: number;
    localViewY: number;
    buttons: number;
  }>({ active: false, localViewX: 0, localViewY: 0, buttons: 0 });
  const wakeEdgePanRef = useRef<(() => void) | null>(null);
  const lastSentSystemKeyGrabRef = useRef<boolean | null>(null);
  const lastLeakedWinKeyRecoverAtRef = useRef<number>(0);
  const lastSentTrackpadGrabRef = useRef<boolean | null>(null);
  const windowBlurredForGrabRef = useRef<boolean>(
    typeof document !== "undefined" ? document.hidden : false
  );
  const remoteDragDockRectCacheRef = useRef<{
    at: number;
    el: Element | null;
    rect: DOMRect | null;
  }>({ at: 0, el: null, rect: null });
  const heldFloatingButtonsRef = useRef<number>(0);
  const lastDesktopPosRef = useRef<{ x: number; y: number }>({ x: 32768, y: 32768 });
  const lastDesktopFocusNormRef = useRef<{ x: number; y: number }>({ x: 0.5, y: 0.5 });
  const mobileObstacleRef = useRef<{
    bottomObstaclePx: number;
    rightObstaclePx: number;
    effWrapW: number;
    effWrapH: number;
    effBoxW: number;
    effBoxH: number;
  }>({
    bottomObstaclePx: 0,
    rightObstaclePx: 0,
    effWrapW: 0,
    effWrapH: 0,
    effBoxW: 0,
    effBoxH: 0,
  });
  const pendingMouseHoverRef = useRef<{ hostId: string; buttons: number; px: number; py: number } | null>(null);
  const mouseHoverRafRef = useRef<number>(0);
  const [desktopTouchMode, setDesktopTouchMode] = useState<DesktopTouchMode>(() =>
    loadDesktopTouchMode("touch")
  );
  const [viewport, setViewport] = useState<ViewportTransform>(DEFAULT_VIEWPORT);
  const viewportRef = useRef<ViewportTransform>(DEFAULT_VIEWPORT);
  const committedViewportRef = useRef<ViewportTransform>(DEFAULT_VIEWPORT);
  committedViewportRef.current = viewport;
  const [virtualCursor, setVirtualCursor] = useState<{
    x: number;
    y: number;
    visible: boolean;
    dragging: boolean;
  }>({ x: 0.5, y: 0.5, visible: false, dragging: false });
  const virtualCursorRef = useRef({ x: 0.5, y: 0.5, visible: false, dragging: false });
  const virtualCursorDomRef = useRef<HTMLDivElement | null>(null);
  const [stickyModifiers, setStickyModifiers] = useState<number>(0);
  const stickyModifiersRef = useRef<number>(0);
  const heldHidUsagesRef = useRef<Map<string, number>>(new Map());
  const hybridMetaCtrlRef = useRef<SmartHybridMetaController>(new SmartHybridMetaController());
  const promoteHybridMetaForPointerRef = useRef<(() => void) | null>(null);
  const [initialStageDisplayPrefs] = useState(() => {
    const bootHostId =
      windowView.kind === "vm"
        ? windowView.hostId
        : parseQueryLaunchUri()?.host ?? null;
    return resolveInitialStageDisplayPrefs(bootHostId);
  });
  const [stageViewportState, setStageViewportState] = useState<StageViewportState>(() => ({
    scaleMode: initialStageDisplayPrefs.scaleMode,
    customPhysicalScale: initialStageDisplayPrefs.customPhysicalScale,
    panOffset: { x: 0, y: 0 },
  }));
  const stageViewportStateRef = useRef<StageViewportState>(stageViewportState);
  stageViewportStateRef.current = stageViewportState;
  const lastZoomKeyframeReqAtRef = useRef<number>(0);
  const stageMetricsRef = useRef<StageViewportMetrics | null>(null);
  const minimapCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const activeRendererRef = useRef<CrispFrameRenderer | null>(null);
  const wantPixelatedRef = useRef<boolean>(false);
  const wantMinimapVisibleRef = useRef<boolean>(false);
  const [handToolActive, setHandToolActive] = useState<boolean>(false);
  const handToolActiveRef = useRef<boolean>(false);
  handToolActiveRef.current = handToolActive;
  const [spacePanHeld, setSpacePanHeld] = useState<boolean>(false);
  const spacePanHeldRef = useRef<boolean>(false);
  spacePanHeldRef.current = spacePanHeld;
  const [stageShortcutPrefs, setStageShortcutPrefs] = useState<StageShortcutPreferences>(() =>
    loadStageShortcutPreferences()
  );
  const stageShortcutPrefsRef = useRef<StageShortcutPreferences>(stageShortcutPrefs);
  stageShortcutPrefsRef.current = stageShortcutPrefs;
  const macWinKeymapMode: MacWinKeymapMode = stageShortcutPrefs.macWinKeymapMode;
  const smartMacWinMap = shouldSwapMacWinChords(macWinKeymapMode);
  const manualStageOrientationSessionRef = useRef<string | null>(null);
  const lastAppliedStageOrientRef = useRef<MobileNativeOrientationCommand | null>(null);
  const nativeOrientationSupportedRef = useRef<boolean | null>(null);
  const hasObservedNativeLandscapeInSessionRef = useRef<boolean>(false);
  const lastWebTiltGammaSignRef = useRef<1 | -1>(1);
  const prevStageOrientSessionKeyRef = useRef<string>("");
  const prevMobileDefaultOrientModeRef = useRef<MobileStageOrientationMode>(
    stageShortcutPrefs.mobileDefaultOrientation
  );
  const quickExitRef = useRef<QuickExitController>(new QuickExitController());
  const [edgePushGlow, setEdgePushGlow] = useState<EdgePushGlowState>({
    left: 0,
    right: 0,
    top: 0,
    bottom: 0,
  });
  const [stageHudToast, setStageHudToast] = useState<string | null>(null);
  const stageHudToastTimerRef = useRef<number>(0);
  const [toolbarForceRevealed, setToolbarForceRevealed] = useState<boolean>(false);
  const toolbarForceTimerRef = useRef<number>(0);
  const [forceExitFullscreenNonce, setForceExitFullscreenNonce] = useState<number>(0);
  const relativeMouseLockedRef = useRef<boolean>(false);
  const intentionalUnlockRef = useRef<boolean>(false);
  const nativePointerLockActiveRef = useRef<boolean>(false);
  const relRemainderRef = useRef<{ x: number; y: number }>({ x: 0, y: 0 });
  const edgeCompRemainderRef = useRef<{ x: number; y: number }>({ x: 0, y: 0 });
  const lockedRemoteCursorNormRef = useRef<{ x: number; y: number }>({ x: 0.5, y: 0.5 });
  const heldMouseButtonsRef = useRef<number>(0);
  const lastHardwareMouseHoverRef = useRef<{ at: number; clientX: number; clientY: number }>({
    at: 0,
    clientX: -9999,
    clientY: -9999,
  });
  const hardwareTrackpadPointerIdRef = useRef<number | null>(null);
  const touchGestureRef = useRef<{
    pointers: Map<number, { x: number; y: number; startX: number; startY: number; downAt: number }>;
    moved: boolean;
    longPressTimer: number;
    longPressed: boolean;
    lastTapAt: number;
    doubleTapDragging: boolean;
    twoFingerActive: boolean;
    twoFingerMode: "undecided" | "scroll" | "pinch_pan";
    twoFingerDownAt: number;
    twoFingerMoved: number;
    initDist: number;
    initMidX: number;
    initMidY: number;
    prevDist: number;
    prevMidX: number;
    prevMidY: number;
    directDownActive: boolean;
    touchActionMode: "idle" | "pan" | "direct_drag";
    directStartNorm: { nx: number; ny: number };
  }>({
    pointers: new Map(),
    moved: false,
    longPressTimer: 0,
    longPressed: false,
    lastTapAt: 0,
    doubleTapDragging: false,
    twoFingerActive: false,
    twoFingerMode: "undecided",
    twoFingerDownAt: 0,
    twoFingerMoved: 0,
    initDist: 0,
    initMidX: 0,
    initMidY: 0,
    prevDist: 0,
    prevMidX: 0,
    prevMidY: 0,
    directDownActive: false,
    touchActionMode: "idle",
    directStartNorm: { nx: 0.5, ny: 0.5 },
  });
  const [qualityPreset, setQualityPreset] = useState<StreamQualityPreset>(
    () => initialStageDisplayPrefs.qualityPreset
  );
  const [userStreamFps, setTargetStreamFps] = useState<number | null>(
    () => initialStageDisplayPrefs.userStreamFps
  );
  const [customBitrateMbps, setCustomBitrateMbps] = useState<number | null>(
    () => initialStageDisplayPrefs.customBitrateMbps
  );
  const [viewerPhysScreen, setViewerPhysScreen] = useState<{ shortPx: number; longPx: number }>(
    () => measureViewerPhysicalScreen()
  );
  const [stageStreamHint, setStageStreamHint] = useState<{
    forceNative1To1: boolean;
    minAutoShortPx: number;
  }>({ forceNative1To1: false, minAutoShortPx: 0 });
  const [sessionTrafficBytes, setSessionTrafficBytes] = useState<number>(0);
  const [liveRttMs, setLiveRttMs] = useState<number>(0);
  const [udpFastActive, setUdpFastActive] = useState<boolean>(false);
  const [activeCodecLabel, setActiveCodecLabel] = useState<string>("HEVC / H.264");
  const [liveSpeedKbps, setLiveSpeedKbps] = useState<number>(0);
  const [autoEquilibriumTier, setAutoEquilibriumTier] = useState<number>(1);
  const [pipelineDiag, setPipelineDiag] = useState<{
    captureMs: number;
    encodeMs: number;
    pacerMs: number;
    decodeMs: number;
    fecActive: boolean;
    fecRecovered: number;
    sessionState: "connected" | "degraded" | "still";
  }>({
    captureMs: 0,
    encodeMs: 0,
    pacerMs: 0,
    decodeMs: 0,
    fecActive: false,
    fecRecovered: 0,
    sessionState: "connected",
  });
  const liveTelemetryRef = useRef<{
    decodeEmaMs: number;
    jitterEmaMs: number;
    rxKbps: number;
    rttMs: number;
    udpActive: boolean;
  }>({
    decodeEmaMs: 6,
    jitterEmaMs: 4,
    rxKbps: 0,
    rttMs: 0,
    udpActive: false,
  });
  const [pointerSpeed, setPointerSpeed] = useState<number>(() => {
    if (typeof window === "undefined") return 1.0;
    try {
      const saved = Number(window.localStorage.getItem("kuku.remote.pointerSpeed.v2"));
      if (Number.isFinite(saved) && saved >= 0.4 && saved <= 3.0) {
        return saved;
      }
    } catch {
      // ignore
    }
    return 1.0;
  });
  const [autoHideCursor, setAutoHideCursor] = useState<boolean>(() => {
    if (typeof window === "undefined") return false;
    try {
      return window.localStorage.getItem("kuku.remote.autoHideCursor.v2") === "1";
    } catch {
      return false;
    }
  });
  const autoHideCursorRef = useRef<boolean>(false);
  const cursorHideTimerRef = useRef<number>(0);
  const [viewOnlyMode, setViewOnlyMode] = useState<boolean>(() => {
    if (typeof window === "undefined") return false;
    try {
      const ts = Number(window.localStorage.getItem("kuku-remote-next-viewonly") || "0");
      if (ts > 0 && Date.now() - ts < 8000) {
        window.localStorage.removeItem("kuku-remote-next-viewonly");
        return true;
      }
    } catch {
      // ignore
    }
    return false;
  });
  const viewOnlyModeRef = useRef<boolean>(false);
  const [cssRotated90, setCssRotated90] = useState<CssStageRotationDeg>(0);
  const cssRotated90Ref = useRef<CssStageRotationDeg>(0);
  const [rightClickModeHeld, setRightClickModeHeld] = useState<boolean>(false);
  const rightClickModeHeldRef = useRef<boolean>(false);
  const heldEdgeModifiersRef = useRef<number>(0);
  const [hostMuted, setHostMuted] = useState<boolean>(false);
  const [remoteAudioEnabled, setRemoteAudioEnabled] = useState<boolean>(() => {
    if (typeof window === "undefined") return true;
    try {
      const v = window.localStorage.getItem("kuku.remote.audioEnabled.v1");
      if (v === "0") return false;
    } catch {
      // ignore
    }
    return true;
  });
  const remoteAudioEnabledRef = useRef<boolean>(remoteAudioEnabled);
  remoteAudioEnabledRef.current = remoteAudioEnabled;
  const bossMutedRef = useRef<boolean>(false);
  const activeAudioPlayerRef = useRef<RemoteAudioStreamPlayer | null>(null);
  const [restoreSoundOnExit, setRestoreSoundOnExit] = useState<boolean>(true);
  const [blackoutEnabled, setBlackoutEnabled] = useState<boolean>(false);
  const [hostPrivacyPrefsMap, setHostPrivacyPrefsMap] = useState(() =>
    loadHostPrivacyPreferencesMap()
  );
  const blackoutActiveByHostRef = useRef<Record<string, boolean>>({});
  const blackoutAutoAppliedKeyRef = useRef<Record<string, string>>({});
  const [autoUnlockMap, setAutoUnlockMap] = useState<
    Record<string, { enabled: boolean; password: string }>
  >(() => {
    if (typeof window === "undefined") return {};
    try {
      const raw = window.localStorage.getItem("kuku-remote-auto-unlock-v1");
      return raw ? JSON.parse(raw) : {};
    } catch {
      return {};
    }
  });
  const [miniPipOpen, setMiniPipOpen] = useState<boolean>(false);
  const [inSystemPip, setInSystemPip] = useState<boolean>(false);
  const inSystemPipRef = useRef<boolean>(false);
  const rebindCanvasBridgeRef = useRef<(() => void) | null>(null);
  const isAndroidMobile =
    flavorInfo?.os_platform === "android" ||
    (typeof navigator !== "undefined" && /\bAndroid\b/i.test(navigator.userAgent));
  const isIosMobile = isIosClient();
  const [relativeMouseLocked, setRelativeMouseLocked] = useState(false);
  const [remoteCursorCss, setRemoteCursorCss] = useState("default");
  const autoClipboard = stageShortcutPrefs.smartClipboardEnabled;
  const lastPushedClipSeqRef = useRef<number>(0);
  const lastLocalNicHashRef = useRef<number>(0);
  const silentUpgradeInFlightRef = useRef<boolean>(false);
  const pendingNicUpgradeRef = useRef<boolean>(false);
  const [silentUpgradeEpoch, setSilentUpgradeEpoch] = useState<number>(0);
  const stageReconnectingBusyRef = useRef<boolean>(false);
  const [gamepadConnected, setGamepadConnected] = useState(false);

  const [discovered, setDiscovered] = useState<DiscoveredPeer[]>([]);
  const [bookmarks, setBookmarks] = useState<SavedHostBookmark[]>([]);
  const [hosts, setHosts] = useState<ConnectedHostView[]>([]);
  const [thumbnails, setThumbnails] = useState<Record<string, string>>({});
  const manualDisconnectIdsRef = useRef<Set<string>>(new Set());
  const autoConnectingIdsRef = useRef<Set<string>>(new Set());
  const knownConnectedRef = useRef<
    Map<string, { addr: string; pin?: string | null; isDirect: boolean }>
  >(new Map());
  const savedAddrPinsRef = useRef<Map<string, string>>(new Map());
  const pendingReconnectRef = useRef<
    Map<string, { hostId: string; addr: string; pin?: string | null; attempts: number; lastTryAt: number }>
  >(new Map());
  const [hasPendingReconnect, setHasPendingReconnect] = useState(false);
  const [pendingStageConnect, setPendingStageConnect] = useState<{
    seq: number;
    hostId?: string;
    addr?: string;
    label: string;
    subtitle?: string;
    dest: "window" | "wall" | "transfer" | "terminal" | "none";
  } | null>(null);
  const connectSeqRef = useRef<number>(0);
  const settingsBackHandlerRef = useRef<(() => boolean) | null>(null);
  const settingsResetRootRef = useRef<(() => void) | null>(null);
  const [scanning, setScanning] = useState(false);
  const [connecting, setConnecting] = useState(false);
  const [manualAddr, setManualAddr] = useState("");
  const [pinInput, setPinInput] = useState("");

  const [selectedHostId, setSelectedHostId] = useState<string | null>(() =>
    windowView.kind === "vm" ? windowView.hostId : null
  );
  const [selectedTargetId, setSelectedTargetId] = useState<string | null>(() =>
    windowView.kind === "vm" ? windowView.targetId : null
  );
  const [stageWindowPayload, setStageWindowPayload] = useState<StageWindowTabsPayload | null>(null);
  const [stageMergeHover, setStageMergeHover] = useState<StageTabMergeHoverEvent | null>(null);
  const [mainWindowVisible, setMainWindowVisible] = useState<boolean>(true);
  const stageWindowPayloadRef = useRef<StageWindowTabsPayload | null>(null);
  stageWindowPayloadRef.current = stageWindowPayload;
  const selectedTargetIdRef = useRef<string | null>(selectedTargetId);
  selectedTargetIdRef.current = selectedTargetId;
  const releaseAllHeldKeysRef = useRef<((forceRemoteRelease?: boolean) => void) | null>(null);
  const applyStageWindowPayloadRef = useRef<((payload: StageWindowTabsPayload | null) => void) | null>(
    null
  );
  const handleSelectHostTabRef = useRef<((entry: StageTabEntry) => void) | null>(null);
  const [screenWallConfig, setScreenWallConfig] = useState<ScreenWallConfig>(() =>
    loadScreenWallConfig()
  );
  const [wallConnectingHostIds, setWallConnectingHostIds] = useState<Set<string>>(
    () => new Set()
  );
  const [vmSwitchPrompt, setVmSwitchPrompt] = useState<VmSwitchGuardState | null>(null);
  const [hostKeyChangedPrompt, setHostKeyChangedPrompt] =
    useState<HostKeyChangedPromptState | null>(null);
  const [hostKeyRetrustBusy, setHostKeyRetrustBusy] = useState(false);

  const [apps, setApps] = useState<RemoteAppEntry[]>([]);
  const [loadingApps, setLoadingApps] = useState(false);
  const [apkPathInput, setApkPathInput] = useState("");
  const [apkPreview, setApkPreview] = useState<LocalPackagePreview | null>(null);
  const [installingApk, setInstallingApk] = useState(false);
  const [genericFilePath, setGenericFilePath] = useState("");
  const [sendingFile, setSendingFile] = useState(false);
  const [presets, setPresets] = useState<BuiltinKeymapSummary[]>([]);
  const [activeKeymap, setActiveKeymap] = useState<KeymapProfile | null>(null);
  const heldKeysRef = useRef<Set<string>>(new Set());
  const [toast, setToast] = useState<string | null>(null);

  const [standaloneReq, setStandaloneReq] = useState<RemoteAppLaunchUri | null>(() =>
    parseQueryLaunchUri()
  );
  const [standaloneBooting, setStandaloneBooting] = useState(false);
  const [isDedicatedStandaloneWindow] = useState<boolean>(() => {
    if (typeof window === "undefined") return false;
    const viewParam = new URLSearchParams(window.location.search).get("view");
    if (viewParam === "vm" || viewParam === "standalone") return true;
    const lbl = getCurrentWindowLabel();
    return lbl.startsWith("remote-standalone-") || lbl.startsWith("remote-vm-");
  });
  const [isDedicatedSlotWindow] = useState<boolean>(() => parseIsDedicatedSlotWindow());
  const isDedicatedSlotWindowRef = useRef<boolean>(isDedicatedSlotWindow);
  isDedicatedSlotWindowRef.current = isDedicatedSlotWindow;
  const isStandaloneSession =
    isDedicatedStandaloneWindow || windowView.kind === "vm" || Boolean(standaloneReq);
  const isStandaloneSessionRef = useRef<boolean>(isStandaloneSession);
  isStandaloneSessionRef.current = isStandaloneSession;
  const announcements = useOfficialAnnouncementsState(
    !isStandaloneSession && (windowView.kind === "main" || windowView.kind === "settings")
  );

  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [canvasRemountKey, setCanvasRemountKey] = useState<number>(0);
  const canvasForce2dRef = useRef<boolean>(false);
  const canvasWebglRemountStreakRef = useRef<number>(0);
  const lastCanvasRemountAtRef = useRef<number>(0);
  const lastSeqRef = useRef<number>(0);
  const latestBackendFrameSeqRef = useRef<number>(0);
  const checkWedgedFrameWsRef = useRef<(() => void) | null>(null);
  const zeroFrameRelayFailoverHostRef = useRef<{
    hostId: string;
    untilMs: number;
  } | null>(null);
  const ZERO_FRAME_RELAY_FAILOVER_COOLDOWN_MS = 60_000;
  const isZeroFrameRelayFailoverActive = (hostId: string): boolean => {
    const cur = zeroFrameRelayFailoverHostRef.current;
    if (!cur || cur.hostId !== hostId) return false;
    if (Date.now() >= cur.untilMs) {
      zeroFrameRelayFailoverHostRef.current = null;
      return false;
    }
    return true;
  };
  const zeroFrameRelayFailoverPromiseRef = useRef<{
    hostId: string;
    promise: Promise<boolean>;
  } | null>(null);
  const triggerZeroFrameRelayFailoverRef = useRef<
    ((hostId: string, preferredTargetId?: string | null) => Promise<boolean>) | null
  >(null);
  const renderedFramesInSessionRef = useRef<number>(0);
  const lastStageUserInputAtRef = useRef<number>(0);
  const h264CodecRef = useRef<H264CodecSupport | null>(null);
  const h264RuntimeFailedRef = useRef<boolean>(false);
  const hevcRuntimeFailedRef = useRef<boolean>(false);
  const activePointersRef = useRef<
    Map<number, { slot: number; trackingId: number; x: number; y: number }>
  >(new Map());
  const nextTrackingIdRef = useRef<number>(1);
  const [streamStale, setStreamStale] = useState(false);
  const [hasFirstFrame, setHasFirstFrame] = useState(false);
  const hasFirstFrameRef = useRef<boolean>(false);
  hasFirstFrameRef.current = hasFirstFrame;
  const [streamReconnectNonce, setStreamReconnectNonce] = useState(0);
  const [retainedStage, setRetainedStage] = useState<{
    host: ConnectedHostView;
    target: RemoteTargetSummary;
  } | null>(null);
  const [stageReconnectStatus, setStageReconnectStatus] = useState<{
    active: boolean;
    attempt: number;
    maxAttempts: number;
    exhausted: boolean;
  } | null>(null);
  const [stageReconnectTrigger, setStageReconnectTrigger] = useState(0);
  const [handoffHoldState, setHandoffHoldState] = useState<{
    hostId: string;
    newVersion: string;
    estimatedHandoffMs: number;
    handoffToken: string;
    preferredEndpoints: string[];
    monitorId: string;
    expiresAt: number;
    reconnected: boolean;
  } | null>(null);
  const handoffHoldRef = useRef(handoffHoldState);
  handoffHoldRef.current = handoffHoldState;
  const [remoteHostUpdateStatusByHost, setRemoteHostUpdateStatusByHost] = useState<
    Record<string, RemoteHostUpdateStatus>
  >({});
  const [hostUiHotPill, setHostUiHotPill] = useState<{
    hostId: string;
    version: string;
    done: boolean;
  } | null>(null);
  const hostUiHotPillTimerRef = useRef<number>(0);
  const networkSwitchTimerRef = useRef<number>(0);
  const [pinPrompt, setPinPrompt] = useState<{
    label: string;
    addr?: string;
    meshNode?: MeshNodeSummary;
    meshTargetId?: string;
    meshDest?: "window" | "wall" | "transfer" | "terminal" | "none";
    retryWithPin?: (pin: string) => void;
    livePending?: LivePendingAuthState;
  } | null>(null);
  const [pinPromptInput, setPinPromptInput] = useState("");
  const [pinPromptSubmitting, setPinPromptSubmitting] = useState(false);
  const [pinPromptError, setPinPromptError] = useState<string | null>(null);
  const pinPromptRef = useRef(pinPrompt);
  pinPromptRef.current = pinPrompt;
  const [keyboardInsetPx, setKeyboardInsetPx] = useState(0);
  const [softKeyboardVisible, setSoftKeyboardVisible] = useState(false);
  const [streamStats, setStreamStats] = useState<{ fps: number; w: number; h: number }>({
    fps: 0,
    w: 0,
    h: 0,
  });
  const [hostCursorHidden, setHostCursorHidden] = useState(false);
  const [blackoutCursorUncloaked, setBlackoutCursorUncloaked] = useState(false);
  const hostCursorHiddenRef = useRef<boolean>(false);
  const blackoutCursorUncloakedRef = useRef<boolean>(false);
  blackoutCursorUncloakedRef.current = blackoutCursorUncloaked;
  const activeVirtualDisplayTargetsRef = useRef<Map<string, Set<string>>>(new Map());
  const [wirelessSecondDisplayOpen, setWirelessSecondDisplayOpen] = useState(false);
  const [wirelessSecondDisplayBusy, setWirelessSecondDisplayBusy] = useState(false);
  const [wirelessSecondDisplayError, setWirelessSecondDisplayError] = useState<string | null>(null);
  const [wirelessSecondDisplayHostId, setWirelessSecondDisplayHostId] = useState<string | null>(null);
  const [secondDisplayStageProvisioning, setSecondDisplayStageProvisioning] =
    useState<SecondDisplayProvisioningState | null>(null);
  const broadcastSecondDisplayProvisioning = useCallback(
    (next: SecondDisplayProvisioningState | null) => {
      setSecondDisplayStageProvisioning(next);
      try {
        if (next) {
          window.localStorage.setItem(
            SECOND_DISPLAY_PROVISIONING_STORAGE_KEY,
            JSON.stringify({ ...next, updatedAt: Date.now() })
          );
        } else {
          window.localStorage.removeItem(SECOND_DISPLAY_PROVISIONING_STORAGE_KEY);
        }
      } catch {
        // ignore storage access errors
      }
      void emitHostEvent("second-display-provisioning-state", next).catch(() => {});
    },
    []
  );
  const [secondDisplayStageErrorCopied, setSecondDisplayStageErrorCopied] = useState(false);
  const secondDisplayProvisionSeqRef = useRef(0);
  const [stageDragOver, setStageDragOver] = useState(false);
  const [stageTransferProgress, setStageTransferProgress] = useState<{
    active: boolean;
    direction?: "upload" | "download";
    doneCount: number;
    totalCount: number;
    transferredBytes: number;
    totalBytes: number;
    activeFileName: string;
    stagedLocalPaths?: string[];
    error?: string | null;
  } | null>(null);
  const stageTransferHideTimerRef = useRef<number | null>(null);
  const [activeRemoteFileDrag, setActiveRemoteFileDrag] = useState<{
    files: RemoteClipboardFileItem[];
    hovered: boolean;
  } | null>(null);
  const activeRemoteFileDragRef = useRef<{
    files: RemoteClipboardFileItem[];
    hovered: boolean;
  } | null>(null);
  activeRemoteFileDragRef.current = activeRemoteFileDrag;
  const remoteDragProbeRef = useRef<{
    active: boolean;
    downAt: number;
    startX: number;
    startY: number;
    probedCount: number;
    probeInFlight: boolean;
  }>({
    active: false,
    downAt: 0,
    startX: 0,
    startY: 0,
    probedCount: 0,
    probeInFlight: false,
  });
  const [pendingApkDropPrompt, setPendingApkDropPrompt] = useState<{
    files: Array<{ localPath: string; fileName: string; sizeBytes: number }>;
    isWebFiles?: File[];
  } | null>(null);
  const [pendingRemoteClipboardBanner, setPendingRemoteClipboardBanner] = useState<{
    files: RemoteClipboardFileItem[];
    totalBytes: number;
    targetId?: string;
    hostId?: string;
    ageLabel?: string;
  } | null>(null);
  const [pendingLocalClipboardBanner, setPendingLocalClipboardBanner] = useState<{
    files: LocalClipboardFileItem[];
    totalBytes: number;
    targetId?: string;
    hostId?: string;
    seq?: number;
    fingerprint?: string;
    ageLabel?: string;
  } | null>(null);
  const lastSyncedRemoteClipSeqRef = useRef<number>(0);
  const lastSyncedLocalClipSeqRef = useRef<number>(0);
  const remoteClipboardOwnedRef = useRef<boolean>(false);
  const lastLocalSeqAtRemoteCopyRef = useRef<number>(0);
  const lastNativeDragHoverForwardAtRef = useRef<number>(0);
  const lastLocalClipboardTextRef = useRef<string>("");
  const lastPreSyncedClipFingerprintRef = useRef<string>("");
  const lastSmartReconciledSigRef = useRef<string>("");
  const smartReconcileInFlightRef = useRef<boolean>(false);
  const lastStageBlurSnapshotRef = useRef<{ blurredAtMs: number; localSig: string } | null>(null);
  const pasteSyncInFlightRef = useRef<boolean>(false);
  const preSyncClipInFlightRef = useRef<boolean>(false);
  const autoClipboardRef = useRef<boolean>(autoClipboard);
  autoClipboardRef.current = autoClipboard;

  const desktopPermissionsRef = useRef<DesktopPermissionStatus | null>(desktopPermissions);
  desktopPermissionsRef.current = desktopPermissions;

  const desktopPermsComplete = Boolean(
    !desktopPermissions?.supported ||
      ((desktopPermissions.screen_capture_granted || agentHostStatus?.screen_capture_granted) &&
        (desktopPermissions.input_control_granted || agentHostStatus?.input_control_granted)),
  );

  const [mcpControlStates, setMcpControlStates] = useState<RemoteMcpControlState[]>([]);
  const [pendingCrashReport, setPendingCrashReport] = useState<LocalCrashPendingReport | null>(
    null
  );

  useEffect(() => {
    if (isStandaloneSession || windowView.kind !== "main") return;
    let unlisten: (() => void) | null = null;
    void remoteApi
      .getPendingCrashReport()
      .then((rep) => {
        if (rep) setPendingCrashReport(rep);
      })
      .catch(() => {});
    void listen<LocalCrashPendingReport>("kuku-crash-detected", (ev) => {
      if (ev.payload) {
        setPendingCrashReport(ev.payload);
      }
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, [isStandaloneSession, windowView.kind]);

  useEffect(() => {
    if (
      isMobileClient() ||
      windowView.kind === "host-guard" ||
      windowView.kind === "crash"
    ) {
      return;
    }
    let cancelled = false;
    const pollMcpStates = () => {
      if (isStandaloneSession || (typeof document !== "undefined" && document.hidden)) return;
      void remoteApi
        .getMcpControlStates()
        .then((list) => {
          if (!cancelled) {
            setMcpControlStates((prev) => (isSameJsonArray(prev, list) ? prev : list));
          }
        })
        .catch(() => {});
    };
    pollMcpStates();
    const timer = isStandaloneSession ? null : window.setInterval(pollMcpStates, 2000);
    const onMcpPauseChanged = () => pollMcpStates();
    window.addEventListener("kuku-mcp-pause-changed", onMcpPauseChanged);
    const onEmergencyPauseKeyDown = (ev: KeyboardEvent) => {
      if (isBossKeyRecordingActive()) return;
      if (
        (ev.ctrlKey || ev.metaKey) &&
        ev.altKey &&
        ev.shiftKey &&
        (ev.code === "KeyP" || ev.key === "P" || ev.key === "p")
      ) {
        ev.preventDefault();
        ev.stopPropagation();
        void (async () => {
          try {
            const states = await remoteApi.getMcpControlStates().catch(() => []);
            const nextPaused = !states.some((s) => s.paused);
            const targetHostIds = Array.from(
              new Set(["__global__", ...states.map((s) => s.host_id).filter(Boolean)])
            );
            await Promise.all(
              targetHostIds.map((hid) =>
                remoteApi.setMcpHumanPause(hid, nextPaused).catch(() => null)
              )
            );
            window.dispatchEvent(new CustomEvent("kuku-mcp-pause-changed"));
          } catch {
            // ignore transient IPC errors
          }
        })();
      }
    };
    window.addEventListener("keydown", onEmergencyPauseKeyDown, true);
    return () => {
      cancelled = true;
      if (timer !== null) window.clearInterval(timer);
      window.removeEventListener("kuku-mcp-pause-changed", onMcpPauseChanged);
      window.removeEventListener("keydown", onEmergencyPauseKeyDown, true);
    };
  }, [isStandaloneSession, windowView.kind]);

  useEffect(() => {
    if (isStandaloneSession || windowView.kind === "host-guard" || windowView.kind === "crash") {
      return;
    }
    let cancelled = false;
    const isSameDesktopPerms = (
      a: DesktopPermissionStatus | null,
      b: DesktopPermissionStatus
    ): boolean =>
      Boolean(
        a &&
          a.supported === b.supported &&
          a.platform === b.platform &&
          a.screen_capture_granted === b.screen_capture_granted &&
          a.input_control_granted === b.input_control_granted
      );

    const refreshFull = () => {
      if (cancelled || (typeof document !== "undefined" && document.hidden)) return;
      void remoteApi
        .getDesktopPermissions()
        .then((perms) => {
          if (cancelled) return;
          if (!isSameDesktopPerms(desktopPermissionsRef.current, perms)) {
            desktopPermissionsRef.current = perms;
            setDesktopPermissions(perms);
          }
        })
        .catch(() => {});
      void remoteApi
        .getAgentHostStatus()
        .then((st) => {
          if (!cancelled) setAgentHostStatus(st);
        })
        .catch(() => {});
      void remoteApi
        .getAccountSession()
        .then((sess) => {
          if (!cancelled) setAccount(sess);
        })
        .catch(() => {});
      void remoteApi
        .getPrivateCloudConfig()
        .then((cfg) => {
          if (!cancelled) setPrivateCloud(cfg);
        })
        .catch(() => {});
    };

    const pollMacPermissionsOnly = () => {
      if (cancelled || (typeof document !== "undefined" && document.hidden)) return;
      void remoteApi
        .getDesktopPermissions()
        .then((perms) => {
          if (cancelled) return;
          const prev = desktopPermissionsRef.current;
          if (isSameDesktopPerms(prev, perms)) return;
          const permChanged =
            !prev ||
            prev.screen_capture_granted !== perms.screen_capture_granted ||
            prev.input_control_granted !== perms.input_control_granted;
          desktopPermissionsRef.current = perms;
          setDesktopPermissions(perms);
          if (permChanged) {
            void remoteApi
              .getAgentHostStatus()
              .then((st) => {
                if (!cancelled) setAgentHostStatus(st);
              })
              .catch(() => {});
          }
        })
        .catch(() => {});
    };

    const onVisibility = () => {
      if (document.visibilityState === "visible") {
        refreshFull();
      }
    };
    refreshFull();
    window.addEventListener("focus", refreshFull);
    document.addEventListener("visibilitychange", onVisibility);
    const inSettingsView = windowView.kind === "settings" || activeSection === "settings";
    const needsMacPermPoll =
      windowView.kind === "main" &&
      desktopPermissions?.platform === "macos" &&
      !desktopPermsComplete;
    const shouldPoll = inSettingsView || needsMacPermPoll;
    const pollMs = inSettingsView
      ? desktopPermsComplete
        ? 2500
        : 750
      : 2500;
    const timer = shouldPoll
      ? window.setInterval(inSettingsView ? refreshFull : pollMacPermissionsOnly, pollMs)
      : null;
    return () => {
      cancelled = true;
      window.removeEventListener("focus", refreshFull);
      document.removeEventListener("visibilitychange", onVisibility);
      if (timer !== null) window.clearInterval(timer);
    };
  }, [
    activeSection,
    desktopPermsComplete,
    desktopPermissions?.platform,
    isStandaloneSession,
    windowView.kind,
  ]);

  useEffect(() => {
    const resolved = applyThemePreferencesToDom(themePrefs);
    if (resolved !== theme) {
      setThemeState(resolved);
    }
    if (!isStandaloneSession && windowView.kind === "main") {
      void remoteApi.syncUiPreferences(null, resolved).catch(() => {});
    }
    void remoteApi.setAndroidSystemBarTheme(resolved === "light").catch(() => {});
  }, [isStandaloneSession, theme, themePrefs, windowView.kind]);

  useEffect(() => {
    if (typeof window === "undefined" || typeof window.matchMedia !== "function") return;
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const onSystemChange = () => {
      const cur = loadThemePreferences();
      if (cur.mode === "system") {
        const resolved = applyThemePreferencesToDom(cur);
        setThemeState(resolved);
      }
    };
    mq.addEventListener("change", onSystemChange);
    return () => mq.removeEventListener("change", onSystemChange);
  }, []);

  useEffect(() => {
    const raw = account?.client_prefs_json;
    if (!account?.signed_in || account.trust_mode === "temporary" || !raw) {
      if (!account?.signed_in) {
        setCloudE2eeNeedsUnlock(false);
        setHasCloudRelaySyncEnvelope(false);
      }
      return;
    }
    if (raw === lastAppliedCloudPrefsRef.current) return;
    lastAppliedCloudPrefsRef.current = raw;
    const remotePrefs = parseCloudClientPreferences(raw);
    if (!remotePrefs) return;
    if (
      remotePrefs.theme &&
      (remotePrefs.theme.updatedAtMs ?? 0) > (themePrefs.updatedAtMs ?? 0)
    ) {
      const resolved = saveThemePreferences(remotePrefs.theme, { silentEvent: true });
      setThemePrefsState(remotePrefs.theme);
      setThemeState(resolved);
    }
    if (remotePrefs.devices) {
      const { merged, changedLocal } = mergeDeviceUserMetaMaps(
        deviceMetaMap,
        remotePrefs.devices
      );
      if (changedLocal) {
        saveDeviceUserMetaMap(merged, { silentEvent: true });
        setDeviceMetaMap(merged);
      }
    }

    if (remotePrefs.portMapping?.enabled) {
      const remotePm = remotePrefs.portMapping;
      void remoteApi
        .mergePortMappingRulesFromCloud({
          rules: remotePm.rules,
          deleted_ids: remotePm.deletedIds ?? {},
          updated_at_ms: remotePm.updatedAtMs ?? 0,
        })
        .then((res) => {
          if (res.changedLocal) {
            void remoteApi.listPortMappingRules().then(setPortMappingRules).catch(() => {});
          }
        })
        .catch(() => {});
    }

    const remoteRelayEnv = remotePrefs.selfHostedRelays;
    setHasCloudRelaySyncEnvelope(Boolean(remoteRelayEnv?.enabled));
    if (!remoteRelayEnv || !remoteRelayEnv.enabled) {
      setCloudE2eeNeedsUnlock(false);
      return;
    }

    void (async () => {
      if (remoteRelayEnv.mode === "e2ee") {
        if (!remoteRelayEnv.encryptedBundle) {
          setCloudE2eeNeedsUnlock(false);
          if (!relaySyncEnabledRef.current) return;
          const curLocal = await remoteApi
            .listSelfHostedRelays()
            .catch(() => selfHostedNodesLatestRef.current);
          const { merged, mergedDeletedIds, changedLocal } = mergeSelfHostedRelayLists(
            curLocal,
            [],
            remoteRelayEnv.deletedIds,
            loadRelayTombstones()
          );
          saveRelayTombstones(mergedDeletedIds);
          if (changedLocal) {
            const saved = await remoteApi.replaceSelfHostedRelays(merged);
            setSelfHostedNodes(saved);
          }
          return;
        }

        const pass =
          relaySyncPassphraseRef.current ??
          (await remoteApi.getRelaySyncPassphrase().catch(() => null));
        if (!pass || !pass.trim()) {
          setCloudE2eeNeedsUnlock(true);
          return;
        }
        if (!relaySyncPassphraseRef.current) {
          setRelaySyncPassphraseState(pass);
        }
        try {
          const decodedRemote = await decodeRelayBundleCode(
            remoteRelayEnv.encryptedBundle,
            pass
          );
          setCloudE2eeNeedsUnlock(false);
          if (!relaySyncEnabledRef.current && !localRelaySyncOptOutRef.current) {
            setRelaySyncEnabled(true);
            setRelaySyncIncludeKeys(true);
            void remoteApi
              .syncUiPreferences({
                relaySyncEnabled: true,
                relaySyncIncludeKeys: true,
              })
              .catch(() => {});
          }
          const curLocal = await remoteApi
            .listSelfHostedRelays()
            .catch(() => selfHostedNodesLatestRef.current);
          const { merged, mergedDeletedIds, changedLocal } = mergeSelfHostedRelayLists(
            curLocal,
            decodedRemote,
            remoteRelayEnv.deletedIds,
            loadRelayTombstones()
          );
          saveRelayTombstones(mergedDeletedIds);
          if (changedLocal) {
            const saved = await remoteApi.replaceSelfHostedRelays(merged);
            setSelfHostedNodes(saved);
          }
        } catch {
          setCloudE2eeNeedsUnlock(true);
        }
        return;
      }

      // `mode === "metadata_only"`
      setCloudE2eeNeedsUnlock(false);
      if (!relaySyncEnabledRef.current && localRelaySyncOptOutRef.current) {
        return;
      }
      if (!relaySyncEnabledRef.current) {
        setRelaySyncEnabled(true);
        setRelaySyncIncludeKeys(false);
        void remoteApi
          .syncUiPreferences({
            relaySyncEnabled: true,
            relaySyncIncludeKeys: false,
          })
          .catch(() => {});
      }
      const curLocal = await remoteApi
        .listSelfHostedRelays()
        .catch(() => selfHostedNodesLatestRef.current);
      const { merged, mergedDeletedIds, changedLocal } = mergeSelfHostedRelayLists(
        curLocal,
        (remoteRelayEnv.nodes ?? []) as SelfHostedRelayNode[],
        remoteRelayEnv.deletedIds,
        loadRelayTombstones()
      );
      saveRelayTombstones(mergedDeletedIds);
      if (changedLocal) {
        const saved = await remoteApi.replaceSelfHostedRelays(merged);
        setSelfHostedNodes(saved);
      }
    })();
  }, [
    account?.client_prefs_json,
    account?.signed_in,
    account?.trust_mode,
    deviceMetaMap,
    setDeviceMetaMap,
    themePrefs.updatedAtMs,
  ]);

  useEffect(() => {
    saveScreenWallConfig(screenWallConfig);
  }, [screenWallConfig]);

  useEffect(() => {
    if (hosts.length === 0) return;
    setScreenWallConfig((prev) => reconcileConnectedWallTargets(prev, hosts));
  }, [hosts]);

  useEffect(() => {
    if (typeof window === "undefined") return;
    const onStorage = (ev: StorageEvent) => {
      if (!ev.key || ev.key === LOCAL_STYLE_KEY) {
        applyThemePreferencesToDom(themePrefsLatestRef.current);
      }
      if (ev.key === THEME_V2_STORAGE_KEY && ev.newValue) {
        const loaded = loadThemePreferences();
        const resolved = applyThemePreferencesToDom(loaded);
        setThemePrefsState(loaded);
        setThemeState(resolved);
      } else if (ev.key === "kuku-remote-theme" && (ev.newValue === "light" || ev.newValue === "dark")) {
        const loaded = loadThemePreferences();
        const resolved = applyThemePreferencesToDom(loaded);
        setThemePrefsState(loaded);
        setThemeState(resolved);
      } else if (ev.key === SCREEN_WALL_STORAGE_KEY && ev.newValue) {
        setScreenWallConfig(loadScreenWallConfig());
      } else if (!ev.key || ev.key === STAGE_PREFS_STORAGE_KEY) {
        setStageShortcutPrefs(loadStageShortcutPreferences());
      } else if (ev.key === STAGE_PRIVACY_PREFS_STORAGE_KEY) {
        setHostPrivacyPrefsMap(loadHostPrivacyPreferencesMap());
      }
      if (!ev.key) {
        setHostPrivacyPrefsMap(loadHostPrivacyPreferencesMap());
      }
    };
    const onThemeV2Sync = () => {
      const loaded = loadThemePreferences();
      const resolved = applyThemePreferencesToDom(loaded);
      setThemePrefsState(loaded);
      setThemeState(resolved);
    };
    const onStagePrefsSync = () => {
      setStageShortcutPrefs(loadStageShortcutPreferences());
    };
    const onHostPrivacyPrefsSync = () => {
      setHostPrivacyPrefsMap(loadHostPrivacyPreferencesMap());
    };
    window.addEventListener("storage", onStorage);
    window.addEventListener(THEME_V2_SYNC_EVENT, onThemeV2Sync);
    window.addEventListener(STAGE_PREFS_SYNC_EVENT, onStagePrefsSync);
    window.addEventListener(STAGE_PRIVACY_PREFS_SYNC_EVENT, onHostPrivacyPrefsSync);
    return () => {
      window.removeEventListener("storage", onStorage);
      window.removeEventListener(THEME_V2_SYNC_EVENT, onThemeV2Sync);
      window.removeEventListener(STAGE_PREFS_SYNC_EVENT, onStagePrefsSync);
      window.removeEventListener(STAGE_PRIVACY_PREFS_SYNC_EVENT, onHostPrivacyPrefsSync);
    };
  }, []);

  useEffect(() => {
    if (windowView.kind !== "main") return;
    void remoteApi
      .syncUiPreferences(
        null,
        null,
        null,
        stageShortcutPrefs.keepConnectionOnStageExit,
        stageShortcutPrefs.mobileAutoPipOnBackground
      )
      .catch(() => {});
  }, [
    windowView.kind,
    stageShortcutPrefs.keepConnectionOnStageExit,
    stageShortcutPrefs.mobileAutoPipOnBackground,
  ]);

  useEffect(() => {
    if (typeof navigator === "undefined" || !/Android/i.test(navigator.userAgent)) return;
    const winInsets = (
      window as Window & {
        __KUKU_SAFE_INSETS__?: { top?: number; bottom?: number; left?: number; right?: number };
      }
    ).__KUKU_SAFE_INSETS__;
    if (winInsets && typeof winInsets.top === "number") {
      const rootStyle = document.documentElement.style;
      rootStyle.setProperty("--kuku-safe-top", `${winInsets.top}px`);
      if (typeof winInsets.bottom === "number") {
        rootStyle.setProperty("--kuku-safe-bottom", `${winInsets.bottom}px`);
      }
      if (typeof winInsets.left === "number") {
        rootStyle.setProperty("--kuku-safe-left", `${winInsets.left}px`);
      }
      if (typeof winInsets.right === "number") {
        rootStyle.setProperty("--kuku-safe-right", `${winInsets.right}px`);
      }
      return;
    }
    if (document.documentElement.style.getPropertyValue("--kuku-safe-top")) return;
    const probe = document.createElement("div");
    probe.style.cssText = "position:fixed;top:0;padding-top:env(safe-area-inset-top,0px);visibility:hidden;";
    document.body.appendChild(probe);
    const computedTop = parseFloat(getComputedStyle(probe).paddingTop || "0");
    document.body.removeChild(probe);
    if ((!Number.isFinite(computedTop) || computedTop < 8) && window.innerHeight >= window.innerWidth) {
      document.documentElement.style.setProperty("--kuku-safe-top", "40px");
    }
  }, []);

  useEffect(() => {
    type KukuImeWin = Window & {
      __KUKU_ROOT_HEIGHT__?: number;
      __KUKU_WEBVIEW_TOP__?: number;
      __KUKU_WIN_HEIGHT__?: number;
      __KUKU_IME_RAW__?: number;
      __KUKU_IME_OVERLAP__?: number;
      __KUKU_IME_BOTTOM__?: number;
    };
    const w = window as KukuImeWin;
    const vv = window.visualViewport;
    let fullHeight = window.innerHeight;
    let lastOrient = window.innerWidth > window.innerHeight;

    const recomputeInset = () => {
      const curOrient = window.innerWidth > window.innerHeight;
      const nativeRaw = Number(w.__KUKU_IME_RAW__ ?? w.__KUKU_IME_BOTTOM__ ?? 0) || 0;
      const hasNativeBridge = typeof w.__KUKU_IME_OVERLAP__ === "number" || typeof w.__KUKU_ROOT_HEIGHT__ === "number";

      if (curOrient !== lastOrient) {
        lastOrient = curOrient;
        fullHeight = window.innerHeight;
      } else if (nativeRaw <= 0 && window.innerHeight > fullHeight) {
        fullHeight = window.innerHeight;
      }

      const vvBottom = vv ? vv.offsetTop + vv.height : window.innerHeight;
      const vvImeRaw = vv
        ? Math.max(0, Math.round(Math.max(fullHeight, window.innerHeight) - vvBottom))
        : 0;
      const rawImePx = Math.max(nativeRaw, vvImeRaw);
      const imeOpen = rawImePx > 48;
      setSoftKeyboardVisible(imeOpen);

      if (!imeOpen) {
        setKeyboardInsetPx(0);
        return;
      }

      const shellEl =
        (document.querySelector(".kr-shell") as HTMLElement | null) ??
        document.getElementById("root");
      const shellBottom = shellEl ? shellEl.getBoundingClientRect().bottom : window.innerHeight;

      if (hasNativeBridge && nativeRaw > 48) {
        // Invariant screen-coordinate formula on Android:
        // `imeTopInCss = (rootScreenHeight - imeRawHeight) - webViewTop` NEVER depends on whether
        // `adjustResize` or `100dvh` has shrunk `webView.height` yet!
        // - If `.kr-shell` ALREADY shrank to `imeTopInCss`, `shellBottom - imeTopInCss == 0px` (zero double-gap!).
        // - If `.kr-shell` stayed full-screen, `shellBottom - imeTopInCss == 1x imeRawHeight`.
        const rootH = Number(w.__KUKU_ROOT_HEIGHT__ ?? 0) || 0;
        const wvTop = Number(w.__KUKU_WEBVIEW_TOP__ ?? 0) || 0;
        const nativeOverlap = Number(w.__KUKU_IME_OVERLAP__ ?? 0) || 0;
        const imeTopInCss =
          rootH > nativeRaw
            ? rootH - nativeRaw - wvTop
            : window.innerHeight - nativeOverlap;
        const uncompensated = Math.max(
          0,
          Math.min(nativeRaw, Math.round(shellBottom - imeTopInCss))
        );
        setKeyboardInsetPx(uncompensated > 8 ? uncompensated : 0);
        return;
      }

      // iOS / standard browser visualViewport path
      const uncompensated = Math.max(0, Math.round(shellBottom - vvBottom));
      setKeyboardInsetPx(uncompensated > 8 ? uncompensated : 0);
    };

    const onNativeIme = () => {
      recomputeInset();
    };

    recomputeInset();
    let ro: ResizeObserver | null = null;
    let insetRaf = 0;
    const scheduleRecomputeInset = () => {
      if (insetRaf) return;
      insetRaf = window.requestAnimationFrame(() => {
        insetRaf = 0;
        recomputeInset();
      });
    };
    if (typeof ResizeObserver !== "undefined") {
      ro = new ResizeObserver(scheduleRecomputeInset);
      const rootEl = document.getElementById("root");
      if (rootEl) ro.observe(rootEl);
      ro.observe(document.documentElement);
    }
    window.addEventListener("kuku-ime-inset", onNativeIme);
    window.addEventListener("resize", recomputeInset, { passive: true });
    vv?.addEventListener("resize", recomputeInset);
    vv?.addEventListener("scroll", recomputeInset);
    return () => {
      if (insetRaf) window.cancelAnimationFrame(insetRaf);
      ro?.disconnect();
      window.removeEventListener("kuku-ime-inset", onNativeIme);
      window.removeEventListener("resize", recomputeInset);
      vv?.removeEventListener("resize", recomputeInset);
      vv?.removeEventListener("scroll", recomputeInset);
    };
  }, []);

  const handleCancelPinPrompt = useCallback(() => {
    const cur = pinPromptRef.current;
    setPinPrompt(null);
    setPinPromptError(null);
    setPinPromptSubmitting(false);
    if (cur?.livePending) {
      void remoteApi.cancelPendingConnectAuth({
        attemptId: cur.livePending.attemptId,
        hostId: cur.livePending.hostId,
      });
      connectSeqRef.current += 1;
      setPendingStageConnect(null);
      setConnecting(false);
      setActiveSection((sec) => (sec === "stage" ? "devices" : sec));
    }
  }, []);

  useEffect(() => {
    if (!accountModalOpen && !pinPrompt && !addDeviceModalOpen && !accountManageOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setAccountModalOpen(false);
        setAccountManageOpen(false);
        setAddDeviceModalOpen(false);
        setSelfAccountAck(false);
        if (pinPromptRef.current) {
          handleCancelPinPrompt();
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [accountModalOpen, accountManageOpen, addDeviceModalOpen, pinPrompt, handleCancelPinPrompt]);

  const showStageHudToast = useCallback((msg: string, durationMs = 650) => {
    if (stageHudToastTimerRef.current) {
      window.clearTimeout(stageHudToastTimerRef.current);
      stageHudToastTimerRef.current = 0;
    }
    setStageHudToast(msg);
    stageHudToastTimerRef.current = window.setTimeout(() => {
      stageHudToastTimerRef.current = 0;
      setStageHudToast(null);
    }, durationMs);
  }, []);

  const revealStageToolbarTemporarily = useCallback((durationMs = 3200) => {
    if (toolbarForceTimerRef.current) {
      window.clearTimeout(toolbarForceTimerRef.current);
      toolbarForceTimerRef.current = 0;
    }
    setToolbarForceRevealed(true);
    toolbarForceTimerRef.current = window.setTimeout(() => {
      toolbarForceTimerRef.current = 0;
      setToolbarForceRevealed(false);
    }, durationMs);
  }, []);

  useEffect(() => {
    return () => {
      if (stageHudToastTimerRef.current) window.clearTimeout(stageHudToastTimerRef.current);
      if (toolbarForceTimerRef.current) window.clearTimeout(toolbarForceTimerRef.current);
    };
  }, []);

  const showToast = useCallback((msg: string) => {
    setToast(msg);
    window.setTimeout(() => {
      setToast((cur) => (cur === msg ? null : cur));
    }, 4000);
  }, []);

  // Android / Mobile In-App Back Navigation: swiping Back closes open sheets/modals first,
  // then returns from Stage/Settings/Transfer to the Device List instead of exiting to launcher!
  const androidBackImplRef = useRef<() => "handled" | "minimize">(() => "minimize");
  androidBackImplRef.current = () => {
    if (announcementsOpen) {
      setAnnouncementsOpen(false);
      return "handled";
    }
    if (pendingStageConnect) {
      connectSeqRef.current += 1;
      setPendingStageConnect(null);
      setConnecting(false);
      if (activeSection === "stage" && (!activeHost || !activeTarget)) {
        setActiveSection("devices");
      }
      return "handled";
    }
    if (activeSection === "stage" && stageBackHandlerRef.current?.()) {
      return "handled";
    }
    if (activeSection === "settings" && settingsBackHandlerRef.current?.()) {
      return "handled";
    }
    if (pinPrompt) {
      handleCancelPinPrompt();
      return "handled";
    }
    if (qrScannerOpen) {
      setQrScannerOpen(false);
      return "handled";
    }
    if (vmSwitchPrompt) {
      setVmSwitchPrompt(null);
      return "handled";
    }
    if (appLockSetupOpen) {
      setAppLockSetupOpen(false);
      return "handled";
    }
    if (accountModalOpen) {
      setAccountModalOpen(false);
      setSelfAccountAck(false);
      return "handled";
    }
    if (accountManageOpen) {
      setAccountManageOpen(false);
      return "handled";
    }
    if (avatarPickerOpen) {
      setAvatarPickerOpen(false);
      return "handled";
    }
    if (addDeviceModalOpen) {
      setAddDeviceModalOpen(false);
      return "handled";
    }
    if (miniPipOpen) {
      setMiniPipOpen(false);
      if (!stageShortcutPrefsRef.current.keepConnectionOnStageExit && activeHost) {
        disconnectHostCleanly(activeHost.host_id);
      }
      return "handled";
    }
    if (activeSection !== "devices") {
      const leavingStage = activeSection === "stage";
      setCssRotated90(0);
      if (leavingStage && !stageShortcutPrefsRef.current.keepConnectionOnStageExit && activeHost) {
        disconnectHostCleanly(activeHost.host_id);
      }
      setActiveSection("devices");
      return "handled";
    }
    const now = Date.now();
    if (now - lastRootBackPressRef.current > 2000) {
      lastRootBackPressRef.current = now;
      showToast(t("kuku.pressBackAgainToast"));
      return "handled";
    }
    lastRootBackPressRef.current = 0;
    return "minimize";
  };

  useEffect(() => {
    if (typeof window === "undefined") return;
    const w = window as Window & { __kukuHandleAndroidBack?: () => "handled" | "minimize" };
    w.__kukuHandleAndroidBack = () => androidBackImplRef.current();
    return () => {
      delete w.__kukuHandleAndroidBack;
    };
  }, []);

  const isRateLimitedAuthError = useCallback((err: unknown): boolean => {
    const s = String(err ?? "");
    return /AUTH_COOLDOWN|rate_limited|auth_brute_force_locked|\u9632\u7206\u7834|\u4fdd\u62a4\u9501\u5b9a|\u9519\u8bef\u6b21\u6570\u8fc7\u591a/i.test(
      s
    );
  }, []);

  const isPinAuthError = useCallback((err: unknown): boolean => {
    const s = String(err ?? "");
    if (/AUTH_COOLDOWN|rate_limited|auth_brute_force_locked|\u9632\u7206\u7834|\u4fdd\u62a4\u9501\u5b9a/i.test(s)) {
      return false;
    }
    return /pin_or_token_required|invalid_pin_or_token|unauthorized|\u5b89\u5168\u7801|\u5b89\u5168\u5bc6\u7801|\u5b89\u5168\u4ee4\u724c|\u8fde\u63a5\u5bc6\u7801|\u52a8\u6001\u53e3\u4ee4|security pin|security code/i.test(
      s
    );
  }, []);

  // Mobile Biometrics check + App Lock background re-lock (> 15s in background)
  useEffect(() => {
    if (!isMobileClient()) return;
    void remoteApi
      .checkMobileBiometric()
      .then(setBiometricAvailable)
      .catch(() => {});
    const onVis = () => {
      if (document.hidden) {
        appHiddenAtRef.current = Date.now();
      } else if (
        appLockConfig.enabled &&
        appHiddenAtRef.current > 0 &&
        Date.now() - appHiddenAtRef.current >= 15_000
      ) {
        appHiddenAtRef.current = 0;
        setAppLocked(true);
      }
    };
    document.addEventListener("visibilitychange", onVis);
    return () => document.removeEventListener("visibilitychange", onVis);
  }, [appLockConfig.enabled]);

  // Listen for real-time Tauri host approval requests, guard updates, tray navigation & remote sign-out
  const mobileHostAutoRestoreTriedRef = useRef(false);
  const lastHandledSsoTicketRef = useRef<string>("");
  const prevSignedInForModalRef = useRef<boolean>(false);

  useEffect(() => {
    const nowSignedIn = Boolean(account?.signed_in);
    if (!prevSignedInForModalRef.current && nowSignedIn && accountModalOpen && authMode !== "private") {
      setAccountModalOpen(false);
      setSelfAccountAck(false);
      setPasswordInput("");
    }
    prevSignedInForModalRef.current = nowSignedIn;
  }, [account?.signed_in, accountModalOpen, authMode]);

  useEffect(() => {
    let unlistenApproval: (() => void) | undefined;
    let unlistenGuard: (() => void) | undefined;
    let unlistenAuthPending: (() => void) | undefined;
    let unlistenNavSection: (() => void) | undefined;
    let unlistenSignOut: (() => void) | undefined;
    let unlistenProfileUpdated: (() => void) | undefined;
    let unlistenFeedbackUpdated: (() => void) | undefined;
    let unlistenUiPrefs: (() => void) | undefined;
    let unlistenSsoApproved: (() => void) | undefined;
    let unlistenCloudNodes: (() => void) | undefined;
    let unlistenConnectedHosts: (() => void) | undefined;
    void listen("incoming-control-approval", () => {
      if (isStandaloneSessionRef.current) return;
      void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
    }).then((fn) => {
      unlistenApproval = fn;
    });
    void listen("agent-host-guard-updated", () => {
      if (isStandaloneSessionRef.current) return;
      void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
    }).then((fn) => {
      unlistenGuard = fn;
    });
    void listen<RemoteAuthPendingEvent>("remote-auth-pending", (ev) => {
      const p = ev.payload;
      if (!p) return;
      const timeoutSecs = Math.max(5, Number(p.timeout_secs) || 60);
      setPinPromptInput("");
      setPinPromptError(null);
      setPinPromptSubmitting(false);
      setPinPrompt({
        label: p.host_name || p.host_id,
        livePending: {
          attemptId: p.attempt_id,
          hostId: p.host_id,
          hostName: p.host_name || p.host_id,
          requestId: p.request_id,
          timeoutSecs,
          expiresAtMs: Date.now() + timeoutSecs * 1000,
          credentialAccepted: Boolean(p.credential_accepted),
          manualApprovalActive: Boolean(p.manual_approval_active),
        },
      });
    }).then((fn) => {
      unlistenAuthPending = fn;
    });
    void listen<string>("navigate-main-section", (ev) => {
      if (ev.payload === "prompt-enable-hosting") {
        setSettingsMenuRequest((prev) => ({
          section: "security",
          seq: prev.seq + 1,
        }));
        setActiveSection("settings");
        setPendingEnableHostAction(() => () => {
          void remoteApi
            .resumeAgentHosting()
            .then((st) => {
              setAgentHostStatus(st);
              showToast(t("agentShield.resumedToast", { port: st.krp_port }));
            })
            .catch((e) => {
              void remoteApi.getDesktopPermissions().then(setDesktopPermissions).catch(() => {});
              void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
              showToast(String(e));
            });
        });
      } else if (ev.payload === "settings-announcements") {
        setAnnouncementsOpen(true);
      } else if (ev.payload === "settings-security") {
        setSettingsMenuRequest((prev) => ({
          section: "security",
          seq: prev.seq + 1,
        }));
        setActiveSection("settings");
      } else if (
        ev.payload === "devices" ||
        ev.payload === "wall" ||
        ev.payload === "stage" ||
        ev.payload === "apps" ||
        ev.payload === "transfer" ||
        ev.payload === "settings" ||
        ev.payload === "terminal"
      ) {
        if (ev.payload === "settings") {
          setSettingsMenuRequest((prev) => ({ seq: prev.seq + 1 }));
        }
        setActiveSection(ev.payload);
      }
    }).then((fn) => {
      unlistenNavSection = fn;
    });
    void listen<{ by?: string }>("account-remotely-signed-out", (ev) => {
      void remoteApi.getAccountSession().then(setAccount).catch(() => {});
      cloudSyncSeqRef.current += 1;
      setCloudNodesLoaded(false);
      applyCloudNodeSources({ official: [] }, { markLoaded: false });
      setOfficialNodes([]);
      setHosts([]);
      setRetainedStage(null);
      setStageReconnectStatus(null);
      setSelectedHostId(null);
      setSelectedTargetId(null);
      void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
      showToast(
        ev.payload?.by === "local_user"
          ? t("proHome.signedOutToast")
          : t("kuku.remoteSignedOutToast")
      );
    }).then((fn) => {
      unlistenSignOut = fn;
    });
    void listen<AccountSessionView>("account-profile-updated", (ev) => {
      if (ev.payload) {
        setAccount(ev.payload);
      }
    }).then((fn) => {
      unlistenProfileUpdated = fn;
    });
    void listen<{ event?: string; status?: string }>("feedback-updated", (ev) => {
      const kind = ev.payload?.event;
      if (kind === "admin_reply") {
        showToast(t("app.fbLiveReplyToast"));
      } else if (kind === "status_changed") {
        showToast(t("app.fbLiveStatusToast"));
      }
    }).then((fn) => {
      unlistenFeedbackUpdated = fn;
    });
    void listen<UiPreferencesView>("kuku-ui-preferences-updated", (ev) => {
      const prefs = ev.payload;
      if (!prefs) return;
      if (prefs.preferred_self_hosted_relay_id !== undefined) {
        setSelectedSelfHostedId(prefs.preferred_self_hosted_relay_id ?? "");
      }
      if (typeof prefs.relay_sync_enabled === "boolean") {
        setRelaySyncEnabled(prefs.relay_sync_enabled);
      }
      if (typeof prefs.relay_sync_include_keys === "boolean") {
        setRelaySyncIncludeKeys(prefs.relay_sync_include_keys);
      }
      if (prefs.connection_route_mode !== undefined) {
        setConnectionRouteMode(
          prefs.connection_route_mode === "force_relay" ? "force_relay" : "p2p_first"
        );
      }
    }).then((fn) => {
      unlistenUiPrefs = fn;
    });
    void listen<AppSsoChallengeView>("account-sso-approved", (ev) => {
      const res = ev.payload;
      if (!res || res.status !== "approved" || !res.session) return;
      const sess = res.session;
      setAccount(sess);
      manualDisconnectIdsRef.current.clear();
      setAccountModalOpen(false);
      setSelfAccountAck(false);
      setPasswordInput("");
      if (sess.cloud_url) {
        void remoteApi
          .listCloudMeshNodes()
          .then((nodes) => applyCloudNodeSources({ official: nodes }))
          .catch(() => {});
        void remoteApi.listOfficialRelayNodes().then(setOfficialNodes).catch(() => {});
      }
      void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
      if (res.ticket_id && lastHandledSsoTicketRef.current !== res.ticket_id) {
        lastHandledSsoTicketRef.current = res.ticket_id;
        showToast(
          res.trust_mode === "temporary"
            ? t("kuku.trustBadgeTemp", { mins: sess.temp_idle_timeout_mins ?? 30 })
            : t("app.ssoLoginSuccessToast")
        );
      }
    }).then((fn) => {
      unlistenSsoApproved = fn;
    });
    void listen<MeshNodeSummary[]>("cloud-nodes-updated", (ev) => {
      if (!Array.isArray(ev.payload)) return;
      if (!accountLatestRef.current?.signed_in) return;
      const nextNodes = ev.payload;
      applyCloudNodeSources({ official: nextNodes });
      const nameMap = new Map<string, string>();
      for (const n of nextNodes) {
        const trimmed = n.display_name?.trim();
        if (trimmed) nameMap.set(n.device_id, trimmed);
      }
      if (nameMap.size > 0) {
        setHosts((prev) =>
          prev.map((h) => {
            const nextName = nameMap.get(h.host_id);
            return nextName && nextName !== h.host_name ? { ...h, host_name: nextName } : h;
          })
        );
        setBookmarks((prev) =>
          prev.map((b) => {
            const nextName = nameMap.get(b.host_id);
            return nextName && nextName !== b.host_name ? { ...b, host_name: nextName } : b;
          })
        );
        setRetainedStage((prev) => {
          if (!prev) return prev;
          const nextName = nameMap.get(prev.host.host_id);
          if (!nextName || nextName === prev.host.host_name) return prev;
          return { ...prev, host: { ...prev.host, host_name: nextName } };
        });
      }
    }).then((fn) => {
      unlistenCloudNodes = fn;
    });
    void listen("connected-hosts-updated", () => {
      void remoteApi
        .listConnectedHosts()
        .then((list) => {
          const filtered = list.filter(
            (h) => h.connected && (!selfDeviceIdRef.current || h.host_id !== selfDeviceIdRef.current)
          );
          setHosts(filtered);
          setRetainedStage((prev) => {
            if (!prev) return prev;
            const fresh = filtered.find((h) => h.host_id === prev.host.host_id);
            if (!fresh || fresh.host_name === prev.host.host_name) return prev;
            return { ...prev, host: { ...prev.host, host_name: fresh.host_name } };
          });
        })
        .catch(() => {});
      void remoteApi.listSavedBookmarks().then(setBookmarks).catch(() => {});
    }).then((fn) => {
      unlistenConnectedHosts = fn;
    });
    return () => {
      unlistenApproval?.();
      unlistenGuard?.();
      unlistenAuthPending?.();
      unlistenNavSection?.();
      unlistenSignOut?.();
      unlistenProfileUpdated?.();
      unlistenFeedbackUpdated?.();
      unlistenUiPrefs?.();
      unlistenSsoApproved?.();
      unlistenCloudNodes?.();
      unlistenConnectedHosts?.();
    };
  }, [applyCloudNodeSources, showToast, t]);

  // Mobile Android: auto-restore remembered host state on launch (if Accessibility is already on)
  useEffect(() => {
    if (
      !isMobileClient() ||
      windowView.kind !== "main" ||
      mobileHostAutoRestoreTriedRef.current ||
      !agentHostStatus?.supported ||
      agentHostStatus.listening ||
      !agentHostStatus.hosting_remembered ||
      agentHostStatus.remember_hosting_state === false
    ) {
      return;
    }
    mobileHostAutoRestoreTriedRef.current = true;
    if (agentHostStatus.screen_capture_granted && agentHostStatus.input_control_granted) {
      void remoteApi.resumeAgentHosting().then(setAgentHostStatus).catch(() => {});
    } else if (agentHostStatus.input_control_granted && !agentHostStatus.screen_capture_granted) {
      void remoteApi
        .requestAndroidCapturePermission()
        .then(() => remoteApi.resumeAgentHosting())
        .then(setAgentHostStatus)
        .catch(() => {});
    }
  }, [
    agentHostStatus?.supported,
    agentHostStatus?.listening,
    agentHostStatus?.hosting_remembered,
    agentHostStatus?.remember_hosting_state,
    agentHostStatus?.screen_capture_granted,
    agentHostStatus?.input_control_granted,
    windowView.kind,
  ]);

  // Temporary Device Idle Watchdog (Desktop: auto-expire after XX mins with zero remote session)
  useEffect(() => {
    if (
      isMobileClient() ||
      isStandaloneSession ||
      windowView.kind !== "main" ||
      !account?.signed_in ||
      account.trust_mode !== "temporary"
    ) {
      return;
    }
    const timeoutMs = Math.max(1, account.temp_idle_timeout_mins ?? 30) * 60_000;
    lastRemoteActiveAtRef.current = Date.now();
    const timer = window.setInterval(() => {
      const hasOutgoingSession = hosts.some((h) => h.connected);
      const curHostEvents = agentHostStatus?.input_events_received ?? 0;
      const hadIncomingActivity = curHostEvents > prevHostInputEventsRef.current;
      prevHostInputEventsRef.current = curHostEvents;
      if (hasOutgoingSession || hadIncomingActivity) {
        lastRemoteActiveAtRef.current = Date.now();
        return;
      }
      if (Date.now() - lastRemoteActiveAtRef.current >= timeoutMs) {
        void remoteApi
          .expireTemporarySession()
          .then((fresh) => {
            setAccount(fresh);
            cloudSyncSeqRef.current += 1;
            setCloudNodesLoaded(false);
            applyCloudNodeSources({ official: [] }, { markLoaded: false });
            setOfficialNodes([]);
            setHosts([]);
            setSelectedHostId(null);
            setSelectedTargetId(null);
            void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
            showToast(t("kuku.tempDeviceExpiredToast"));
          })
          .catch(() => {});
      }
    }, 5000);
    return () => window.clearInterval(timer);
  }, [
    account?.signed_in,
    account?.trust_mode,
    account?.temp_idle_timeout_mins,
    hosts,
    agentHostStatus?.input_events_received,
    isStandaloneSession,
    windowView.kind,
    showToast,
    t,
  ]);

  const selfDeviceId =
    agentHostStatus?.host_id || account?.device_id || privateCloud?.device_id || "";
  const selfDeviceIdRef = useRef(selfDeviceId);
  selfDeviceIdRef.current = selfDeviceId;
  const selectedHostIdRef = useRef<string | null>(selectedHostId);
  selectedHostIdRef.current = selectedHostId;
  const pendingConnectRef = useRef(pendingStageConnect);
  pendingConnectRef.current = pendingStageConnect;
  const activeSectionRef = useRef(activeSection);
  activeSectionRef.current = activeSection;
  const refreshHostsRef = useRef<(() => Promise<void>) | null>(null);

  const refreshHosts = useCallback(async () => {
    try {
      const list = (await remoteApi.listConnectedHosts()).filter(
        (h) => h.connected && (!selfDeviceIdRef.current || h.host_id !== selfDeviceIdRef.current)
      );
      setHosts((prev) => (isSameJsonArray(prev, list) ? prev : list));
      setRetainedStage((prev) => {
        if (!prev) return prev;
        const fresh = list.find((h) => h.host_id === prev.host.host_id);
        if (!fresh) return prev;
        const matchedTarget =
          fresh.targets.find((tg) => tg.id === prev.target.id) ??
          fresh.targets[0] ??
          prev.target;
        if (
          fresh.host_name === prev.host.host_name &&
          isSameJsonArray(fresh.targets, prev.host.targets) &&
          matchedTarget.id === prev.target.id
        ) {
          return prev;
        }
        return {
          host: { ...prev.host, host_name: fresh.host_name, targets: fresh.targets },
          target: matchedTarget,
        };
      });

      const liveIds = new Set(list.map((h) => h.host_id));
      let queuedAny = false;
      for (const h of list) {
        pendingReconnectRef.current.delete(h.host_id);
        knownConnectedRef.current.set(h.host_id, {
          addr: h.addr,
          pin: savedAddrPinsRef.current.get(h.addr) ?? null,
          isDirect: h.transport_kind === "direct_p2p",
        });
      }
      for (const [hostId, meta] of knownConnectedRef.current.entries()) {
        if (liveIds.has(hostId) || manualDisconnectIdsRef.current.has(hostId)) {
          continue;
        }
        if (
          handoffHoldRef.current &&
          handoffHoldRef.current.hostId === hostId &&
          Date.now() < handoffHoldRef.current.expiresAt
        ) {
          continue;
        }
        knownConnectedRef.current.delete(hostId);
        if (
          !stageContextActiveRef.current &&
          selectedHostIdRef.current === hostId &&
          meta.addr
        ) {
          pendingReconnectRef.current.set(hostId, {
            hostId,
            addr: meta.addr,
            pin: meta.pin,
            attempts: 0,
            lastTryAt: 0,
          });
          queuedAny = true;
        }
      }
      setHasPendingReconnect(pendingReconnectRef.current.size > 0);
      if (queuedAny && !isStandaloneSessionRef.current) {
        void remoteApi
          .scanLanHosts(450)
          .then((d) => setDiscovered((prev) => (isSameJsonArray(prev, d) ? prev : d)))
          .catch(() => {});
      }

      if (
        !isStandaloneSessionRef.current &&
        windowView.kind !== "vm" &&
        list.length > 0 &&
        !selectedHostIdRef.current &&
        !pendingConnectRef.current &&
        activeSectionRef.current !== "stage"
      ) {
        selectedHostIdRef.current = list[0].host_id;
        setSelectedHostId(list[0].host_id);
        if (list[0].targets.length > 0) {
          setSelectedTargetId(list[0].targets[0].id);
        }
      }
    } catch {
      // ignore in pure web preview
    }
  }, [windowView.kind]);

  const applyHostTargetsUpdate = useCallback(
    (hostId: string, nextTargets: RemoteTargetSummary[]) => {
      if (!hostId || !Array.isArray(nextTargets) || nextTargets.length === 0) return;
      setHosts((prev) =>
        prev.some((h) => h.host_id === hostId)
          ? prev.map((h) => (h.host_id === hostId ? { ...h, targets: nextTargets } : h))
          : prev
      );
      setRetainedStage((prev) => {
        if (!prev || prev.host.host_id !== hostId) return prev;
        const matched = nextTargets.find((tg) => tg.id === prev.target.id) ?? nextTargets[0];
        return {
          host: { ...prev.host, targets: nextTargets },
          target: matched,
        };
      });
      if (selectedHostIdRef.current === hostId) {
        setSelectedTargetId((prevTargetId) =>
          !prevTargetId || !nextTargets.some((tg) => tg.id === prevTargetId)
            ? nextTargets[0].id
            : prevTargetId
        );
      }
    },
    []
  );

  const disconnectEventHandlersRef = useRef({ refreshHosts, showToast, t, windowView });
  disconnectEventHandlersRef.current = { refreshHosts, showToast, t, windowView };

  useEffect(() => {
    let cancelled = false;
    let unlistenManualDisc: (() => void) | undefined;
    let unlistenKicked: (() => void) | undefined;
    let unlistenDropped: (() => void) | undefined;
    let unlistenTargetsUpdated: (() => void) | undefined;
    void listen<{ host_id?: string }>("remote-host-transport-dropped", (ev) => {
      if (cancelled) return;
      const hid = ev.payload?.host_id;
      if (!hid) return;
      if (
        handoffHoldRef.current &&
        handoffHoldRef.current.hostId === hid &&
        Date.now() < handoffHoldRef.current.expiresAt
      ) {
        return;
      }
      void disconnectEventHandlersRef.current.refreshHosts();
    }).then((fn) => {
      if (cancelled) {
        fn();
      } else {
        unlistenDropped = fn;
      }
    });
    void listen<{ host_id?: string }>("remote-host-manually-disconnected", (ev) => {
      if (cancelled) return;
      const hid = ev.payload?.host_id;
      if (!hid) return;
      const cur = disconnectEventHandlersRef.current;
      manualDisconnectIdsRef.current.add(hid);
      knownConnectedRef.current.delete(hid);
      pendingReconnectRef.current.delete(hid);
      setHasPendingReconnect(pendingReconnectRef.current.size > 0);
      setHosts((prev) => prev.filter((h) => h.host_id !== hid));
      setRetainedStage((prev) => (prev?.host.host_id === hid ? null : prev));
      setStageReconnectStatus(null);
      if (handoffHoldRef.current?.hostId === hid) {
        handoffHoldRef.current = null;
        setHandoffHoldState(null);
      }
      void cur.refreshHosts();
      if (cur.windowView.kind === "vm") {
        const tabs = stageWindowPayloadRef.current?.tabs ?? [];
        if (tabs.length > 1) {
          if (tabs.some((tb) => tb.hostId === hid)) {
            void remoteApi
              .closeStageWindowTab(hid, null, false)
              .then((next) => applyStageWindowPayloadRef.current?.(next))
              .catch(() => {});
          }
        } else if (
          tabs.length === 1
            ? tabs[0]?.hostId === hid
            : selectedHostIdRef.current === hid || cur.windowView.hostId === hid
        ) {
          void remoteApi.closeCurrentRemoteWindow(hid, false).catch(() => {});
        }
      }
    }).then((fn) => {
      if (cancelled) {
        fn();
      } else {
        unlistenManualDisc = fn;
      }
    });
    void listen<{ host_id?: string; reason?: string }>("remote-host-kicked-by-peer", (ev) => {
      if (cancelled) return;
      const hid = ev.payload?.host_id;
      if (!hid) return;
      const cur = disconnectEventHandlersRef.current;
      manualDisconnectIdsRef.current.add(hid);
      knownConnectedRef.current.delete(hid);
      pendingReconnectRef.current.delete(hid);
      setHasPendingReconnect(pendingReconnectRef.current.size > 0);
      setHosts((prev) => prev.filter((h) => h.host_id !== hid));
      setRetainedStage((prev) => (prev?.host.host_id === hid ? null : prev));
      setStageReconnectStatus(null);
      if (handoffHoldRef.current?.hostId === hid) {
        handoffHoldRef.current = null;
        setHandoffHoldState(null);
      }
      void cur.refreshHosts();
      if (cur.windowView.kind === "vm") {
        const tabs = stageWindowPayloadRef.current?.tabs ?? [];
        if (tabs.length > 1) {
          if (tabs.some((tb) => tb.hostId === hid)) {
            void remoteApi
              .closeStageWindowTab(hid, null, false)
              .then((next) => applyStageWindowPayloadRef.current?.(next))
              .catch(() => {});
          }
        } else if (
          tabs.length === 1
            ? tabs[0]?.hostId === hid
            : selectedHostIdRef.current === hid || cur.windowView.hostId === hid
        ) {
          void remoteApi.closeCurrentRemoteWindow(hid, false).catch(() => {});
        }
      } else if (cur.windowView.kind === "main") {
        setActiveSection("devices");
        cur.showToast(cur.t("kuku.kickedByHostToast"));
      }
    }).then((fn) => {
      if (cancelled) {
        fn();
      } else {
        unlistenKicked = fn;
      }
    });
    void listen<{ host_id?: string; targets?: RemoteTargetSummary[] }>(
      "remote-host-targets-updated",
      (ev) => {
        if (cancelled) return;
        const hid = ev.payload?.host_id;
        const nextTargets = ev.payload?.targets;
        if (!hid || !Array.isArray(nextTargets) || nextTargets.length === 0) return;
        applyHostTargetsUpdate(hid, nextTargets);
      }
    ).then((fn) => {
      if (cancelled) {
        fn();
      } else {
        unlistenTargetsUpdated = fn;
      }
    });
    return () => {
      cancelled = true;
      unlistenDropped?.();
      unlistenManualDisc?.();
      unlistenKicked?.();
      unlistenTargetsUpdated?.();
    };
  }, [applyHostTargetsUpdate]);

  useEffect(() => {
    if (windowView.kind !== "vm") return;
    let cancelled = false;
    let unlistenTabs: (() => void) | undefined;
    let unlistenHover: (() => void) | undefined;
    let unlistenMainVis: (() => void) | undefined;
    void remoteApi
      .isMainWindowVisible()
      .then((visible) => {
        if (!cancelled) {
          setMainWindowVisible(Boolean(visible));
        }
      })
      .catch(() => {});
    void remoteApi
      .getStageWindowTabs()
      .then((payload) => {
        if (!cancelled) {
          applyStageWindowPayloadRef.current?.(payload);
        }
      })
      .catch(() => {});
    void listen<StageWindowTabsPayload>("stage-window-tabs-updated", (ev) => {
      if (!cancelled) {
        applyStageWindowPayloadRef.current?.(ev.payload);
      }
    }).then((fn) => {
      if (cancelled) fn();
      else unlistenTabs = fn;
    });
    void listen<StageTabMergeHoverEvent>("stage-tab-merge-hover", (ev) => {
      if (cancelled) return;
      const payload = ev.payload;
      setStageMergeHover(payload?.active ? payload : null);
    }).then((fn) => {
      if (cancelled) fn();
      else unlistenHover = fn;
    });
    void listen<{ visible?: boolean }>("main-window-visibility-changed", (ev) => {
      if (!cancelled) {
        setMainWindowVisible(Boolean(ev.payload?.visible));
      }
    }).then((fn) => {
      if (cancelled) fn();
      else unlistenMainVis = fn;
    });
    return () => {
      cancelled = true;
      unlistenTabs?.();
      unlistenHover?.();
      unlistenMainVis?.();
    };
  }, [windowView.kind]);

  useEffect(() => {
    if (windowView.kind !== "vm") return;
    let cancelled = false;
    void remoteApi
      .getStageWindowTabs()
      .then((payload) => {
        if (!cancelled) {
          applyStageWindowPayloadRef.current?.(payload);
        }
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [windowView.kind, hosts.length]);

  useEffect(() => {
    if (windowView.kind !== "vm") return;
    const vmHostId = selectedHostId ?? windowView.hostId;
    const applySwitchPayload = (payload: SecondDisplaySwitchPayload | null | undefined) => {
      if (!payload || payload.hostId !== vmHostId || !payload.targetId) return;
      if (Array.isArray(payload.targets) && payload.targets.length > 0) {
        applyHostTargetsUpdate(payload.hostId, payload.targets);
      }
      setSelectedHostId(payload.hostId);
      setSelectedTargetId(payload.targetId);
      setDesktopTouchMode(payload.touchMode);
      saveDesktopTouchMode(payload.touchMode);
      virtualCursorRef.current = {
        ...virtualCursorRef.current,
        visible: payload.touchMode === "trackpad",
        dragging: false,
      };
      setVirtualCursor(virtualCursorRef.current);
      const shouldHide = Boolean(payload.hidePhysicalCursor && payload.supportsHideHostCursor);
      setHostCursorHidden(shouldHide);
      hostCursorHiddenRef.current = shouldHide;
      saveHideHostCursorPreference(payload.hostId, shouldHide);
      void remoteApi
        .setRemoteHostCursorHidden(payload.targetId, shouldHide, payload.hostId)
        .catch(() => {});
      setSecondDisplayStageProvisioning(null);
      showToast(t("secondDisplay.connectedToast", { name: payload.hostId }));
    };

    try {
      const rawProv = window.localStorage.getItem(SECOND_DISPLAY_PROVISIONING_STORAGE_KEY);
      if (rawProv) {
        const parsed = JSON.parse(rawProv) as SecondDisplayProvisioningState & {
          updatedAt?: number;
        };
        if (
          parsed?.hostId === vmHostId &&
          (!parsed.updatedAt || Date.now() - parsed.updatedAt < 180_000)
        ) {
          setSecondDisplayStageProvisioning({
            hostId: parsed.hostId,
            hostName: parsed.hostName,
            params: parsed.params,
            status: parsed.status,
            error: parsed.error,
          });
        }
      }
      const rawSwitch = window.localStorage.getItem(SECOND_DISPLAY_PENDING_SWITCH_STORAGE_KEY);
      if (rawSwitch) {
        const parsed = JSON.parse(rawSwitch) as SecondDisplaySwitchPayload;
        if (
          parsed?.hostId === vmHostId &&
          (!parsed.updatedAt || Date.now() - parsed.updatedAt < 30_000)
        ) {
          window.localStorage.removeItem(SECOND_DISPLAY_PENDING_SWITCH_STORAGE_KEY);
          applySwitchPayload(parsed);
        }
      }
    } catch {
      // ignore storage access errors
    }

    let cancelled = false;
    let unlistenProv: (() => void) | undefined;
    let unlistenSwitch: (() => void) | undefined;
    void listen<SecondDisplayProvisioningState | null>(
      "second-display-provisioning-state",
      (ev) => {
        if (cancelled) return;
        const next = ev.payload;
        if (next === null || next.hostId === vmHostId) {
          setSecondDisplayStageProvisioning(next);
        }
      }
    ).then((fn) => {
      if (cancelled) fn();
      else unlistenProv = fn;
    });
    void listen<SecondDisplaySwitchPayload>("second-display-switch-target", (ev) => {
      if (cancelled) return;
      try {
        window.localStorage.removeItem(SECOND_DISPLAY_PENDING_SWITCH_STORAGE_KEY);
      } catch {
        // ignore
      }
      applySwitchPayload(ev.payload);
    }).then((fn) => {
      if (cancelled) fn();
      else unlistenSwitch = fn;
    });
    return () => {
      cancelled = true;
      unlistenProv?.();
      unlistenSwitch?.();
    };
  }, [applyHostTargetsUpdate, selectedHostId, showToast, t, windowView]);

  useEffect(() => {
    if (typeof window === "undefined") return;
    if (isStandaloneSession) {
      if (!selectedHostId) return;
      const onStandaloneFocus = () => {
        void remoteApi
          .refreshHostTargets(selectedHostId)
          .then((fresh) => {
            applyHostTargetsUpdate(selectedHostId, fresh);
          })
          .catch(() => {});
      };
      window.addEventListener("focus", onStandaloneFocus);
      return () => window.removeEventListener("focus", onStandaloneFocus);
    }
    if (windowView.kind !== "main") return;
    const onFocus = () => {
      void refreshHosts();
      const focusSeq = cloudSyncSeqRef.current;
      void remoteApi
        .getPrivateCloudConfig()
        .then((pc) => {
          setPrivateCloud(pc);
          if (pc.enabled) {
            void remoteApi
              .listPrivateCloudPeers()
              .then((nodes) => {
                if (focusSeq === cloudSyncSeqRef.current) {
                  applyCloudNodeSources({ private: nodes });
                }
              })
              .catch(() => {});
          } else if (focusSeq === cloudSyncSeqRef.current) {
            applyCloudNodeSources({ private: [] }, { markLoaded: false });
          }
        })
        .catch(() => {});
      void remoteApi
        .getAccountSession()
        .then((sess) => {
          setAccount(sess);
          if (sess.signed_in && sess.cloud_url) {
            void remoteApi
              .listCloudMeshNodes()
              .then((nodes) => {
                if (focusSeq === cloudSyncSeqRef.current) {
                  applyCloudNodeSources({ official: nodes });
                }
              })
              .catch(() => {});
          } else if (focusSeq === cloudSyncSeqRef.current) {
            setCloudNodesLoaded(false);
            applyCloudNodeSources({ official: [] }, { markLoaded: false });
          }
        })
        .catch(() => {});
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [applyCloudNodeSources, applyHostTargetsUpdate, isStandaloneSession, refreshHosts, selectedHostId, windowView.kind]);

  useEffect(() => {
    if (
      typeof window === "undefined" ||
      isStandaloneSession ||
      windowView.kind !== "main" ||
      !privateCloud?.enabled ||
      account?.signed_in
    ) {
      return;
    }
    const timer = window.setInterval(() => {
      if (document.hidden) return;
      void remoteApi
        .listPrivateCloudPeers()
        .then((nodes) => applyCloudNodeSources({ private: nodes }))
        .catch(() => {});
    }, 5000);
    return () => window.clearInterval(timer);
  }, [applyCloudNodeSources, privateCloud?.enabled, account?.signed_in, isStandaloneSession, windowView.kind]);

  const handleScanLan = useCallback(async () => {
    setScanning(true);
    try {
      const peers = await remoteApi.scanLanHosts(600);
      setDiscovered(peers);
    } catch (err) {
      showToast(String(err));
    } finally {
      setScanning(false);
    }
  }, [showToast]);

  const startTargetDirect = useCallback(
    (hostId: string, target: RemoteTargetSummary) => {
      showToast(t("hosts.autoStartingToast", { name: target.name }));
      void remoteApi
        .controlRemoteTarget(hostId, target.id, "start")
        .then(refreshHosts)
        .catch((e) => showToast(String(e)));
    },
    [refreshHosts, showToast, t]
  );

  const startTargetIfNeeded = useCallback(
    (host: ConnectedHostView, target: RemoteTargetSummary) => {
      if (
        (target.status !== "stopped" && target.status !== "failed") ||
        !target.capabilities.android?.supports_vm_lifecycle
      ) {
        return;
      }
      const runningOthers = host.targets.filter(
        (tg) =>
          tg.id !== target.id &&
          tg.capabilities.android?.supports_vm_lifecycle &&
          (tg.status === "running" || tg.status === "starting" || tg.status === "online")
      );
      if (runningOthers.length > 0) {
        setVmSwitchPrompt({ host, target, runningOthers });
        return;
      }
      startTargetDirect(host.host_id, target);
    },
    [startTargetDirect]
  );

  const handleUpdateThumbnail = useCallback(
    (hostId: string, targetId: string, dataUrl: string) => {
      setThumbnails((prev) => {
        const k = `${hostId}:${targetId}`;
        if (prev[k] === dataUrl) return prev;
        return { ...prev, [k]: dataUrl };
      });
    },
    []
  );

  const formatConnectError = useCallback(
    (err: unknown): string => {
      const keyChanged = parseHostKeyChangedError(err);
      if (keyChanged) {
        const label =
          cloudNodes.find((n) => n.device_id === keyChanged.hostId)?.display_name ??
          bookmarks.find((b) => b.host_id === keyChanged.hostId)?.host_name ??
          keyChanged.hostId;
        setHostKeyChangedPrompt({ ...keyChanged, hostLabel: label || keyChanged.hostId });
      }
      return localizeRemoteError(err, t);
    },
    [bookmarks, cloudNodes, t]
  );

  const activateConnectedHost = useCallback(
    async (
      view: ConnectedHostView,
      preferredTargetId?: string,
      dest: "window" | "wall" | "transfer" | "terminal" | "none" = "none"
    ) => {
      setPinPrompt(null);
      setPinPromptError(null);
      setPinPromptSubmitting(false);
      manualDisconnectIdsRef.current.delete(view.host_id);
      pendingReconnectRef.current.delete(view.host_id);
      setHasPendingReconnect(pendingReconnectRef.current.size > 0);
      if (dest !== "wall") {
        selectedHostIdRef.current = view.host_id;
        setSelectedHostId(view.host_id);
      }
      const hostTargets = Array.isArray(view.targets) ? view.targets : [];
      const chosen =
        hostTargets.length > 0
          ? (preferredTargetId
              ? hostTargets.find((tg) => tg.id === preferredTargetId)
              : undefined) ??
            hostTargets.find((tg) => tg.status === "running" || tg.status === "online") ??
            hostTargets[0]
          : null;
      if (chosen && dest !== "wall") {
        setSelectedTargetId(chosen.id);
        setRetainedStage({ host: view, target: chosen });
      }
      if (dest === "terminal") {
        // Optimistically upsert the newly connected host so `selectedHostObj` is populated immediately
        // without flashing `terminal.noActiveHost`, then sync the full list asynchronously.
        setHosts((prev) =>
          prev.some((h) => h.host_id === view.host_id)
            ? prev.map((h) => (h.host_id === view.host_id ? view : h))
            : [...prev, view]
        );
        void refreshHosts();
      } else {
        await refreshHosts();
      }
      if (dest !== "wall") {
        selectedHostIdRef.current = view.host_id;
        setSelectedHostId(view.host_id);
      }
      if (chosen) {
        if (dest !== "wall") {
          setSelectedTargetId(chosen.id);
        }
        if (chosen.capabilities.node_kind === "harmony_os_mobile" && dest !== "wall") {
          setViewOnlyMode(true);
          showToast(t("kuku.harmonyMobileAssistHint"));
        }
        const isHeadlessOnly =
          chosen.capabilities.node_kind === "linux_server" || chosen.resolution[0] === 0;
        if (dest === "terminal" || (dest === "window" && isHeadlessOnly)) {
          setActiveSection("terminal");
        } else if (dest === "window") {
          if (isNativeMobilePlatform()) {
            setActiveSection("stage");
          } else {
            await remoteApi
              .openVmRemoteWindow(
                view.host_id,
                chosen.id,
                chosen.name,
                chosen.resolution[0],
                chosen.resolution[1],
                false,
                stageShortcutPrefsRef.current.desktopStageWindowMode === "tabs",
                !stageShortcutPrefsRef.current.desktopSeparateStageWindow
              )
              .catch(() => {
                setActiveSection("stage");
              });
          }
        } else if (dest === "transfer") {
          setActiveSection("transfer");
        }
      }
    },
    [refreshHosts, showToast, t]
  );

  const cancelPendingConnect = useCallback(() => {
    triggerHapticSafe("light");
    const cur = pinPromptRef.current;
    if (cur?.livePending) {
      setPinPrompt(null);
      setPinPromptError(null);
      setPinPromptSubmitting(false);
      void remoteApi.cancelPendingConnectAuth({
        attemptId: cur.livePending.attemptId,
        hostId: cur.livePending.hostId,
      });
    }
    connectSeqRef.current += 1;
    setPendingStageConnect(null);
    setConnecting(false);
    setActiveSection((curSec) => (curSec === "stage" ? "devices" : curSec));
  }, []);

  const handleConnect = useCallback(
    async (addr: string, pin?: string | null, labelOverride?: string) => {
      if (!addr.trim()) return;
      const cleanAddr = addr.trim();
      triggerHapticSafe("light");
      const mySeq = ++connectSeqRef.current;
      setConnecting(true);
      setPendingStageConnect({
        seq: mySeq,
        addr: cleanAddr,
        label: labelOverride?.trim() || cleanAddr,
        dest: "window",
      });
      if (isNativeMobilePlatform()) {
        selectedHostIdRef.current = null;
        setSelectedHostId(null);
        setSelectedTargetId(null);
        setActiveSection("stage");
      }
      try {
        const view = await remoteApi.connectRemoteHost(cleanAddr, pin ?? null, true);
        if (mySeq !== connectSeqRef.current) {
          void remoteApi.disconnectRemoteHost(view.host_id).catch(() => {});
          return;
        }
        manualDisconnectIdsRef.current.delete(view.host_id);
        pendingReconnectRef.current.delete(view.host_id);
        setHasPendingReconnect(pendingReconnectRef.current.size > 0);
        setPendingStageConnect(null);
        await activateConnectedHost(view, undefined, "window");
        const bms = await remoteApi.listSavedBookmarks();
        setBookmarks(bms);
      } catch (err) {
        if (mySeq !== connectSeqRef.current) return;
        setPendingStageConnect(null);
        if (isNativeMobilePlatform()) {
          setActiveSection((cur) => (cur === "stage" ? "devices" : cur));
        }
        if (isPinAuthError(err) || isRateLimitedAuthError(err)) {
          savedAddrPinsRef.current.delete(cleanAddr);
          setPinInput("");
        }
        if (isPinAuthError(err)) {
          setPinPromptInput("");
          setPinPromptError(null);
          setPinPrompt({ label: labelOverride?.trim() || cleanAddr, addr: cleanAddr });
        } else if (pinPromptRef.current?.livePending) {
          setPinPrompt(null);
          setPinPromptError(null);
          setPinPromptSubmitting(false);
        }
        showToast(formatConnectError(err));
      } finally {
        if (mySeq === connectSeqRef.current) {
          setConnecting(false);
        }
      }
    },
    [activateConnectedHost, formatConnectError, isPinAuthError, isRateLimitedAuthError, showToast]
  );

  const hasTransitioningTarget = useMemo(
    () =>
      hosts.some((h) =>
        h.targets.some((tg) => tg.status === "starting" || tg.status === "stopping")
      ),
    [hosts]
  );

  // Periodic health poll while connected or reconnecting (1.2s while booting/reconnecting, 2.5s active in home).
  // Inside standalone remote stage windows, steady-state sessions rely on `pollRemoteLiveMeta` (`targets_hash`
  // + error wakeup) so 100% of IPC & main-thread budget stays dedicated to 144Hz video, input, and live meta.
  useEffect(() => {
    if (hosts.length === 0 && !hasPendingReconnect) return;
    if (isStandaloneSession && hosts.length > 0 && !hasTransitioningTarget && !hasPendingReconnect) {
      return;
    }
    const intervalMs = hasTransitioningTarget || hasPendingReconnect ? 1200 : 2500;
    const timer = window.setInterval(() => {
      void refreshHosts();
    }, intervalMs);
    return () => window.clearInterval(timer);
  }, [hosts.length, hasTransitioningTarget, hasPendingReconnect, isStandaloneSession, refreshHosts]);

  // Silently auto-reconnect dropped direct/LAN peers once the VM host comes back online (up to ~2 min).
  useEffect(() => {
    if (isStandaloneSession || windowView.kind !== "main" || !hasPendingReconnect) return;
    const tryReconnectPending = () => {
      const now = Date.now();
      for (const [hostId, entry] of pendingReconnectRef.current.entries()) {
        if (
          stageContextActiveRef.current &&
          retainedStageLatestRef.current?.host.host_id === hostId
        ) {
          pendingReconnectRef.current.delete(hostId);
          setHasPendingReconnect(pendingReconnectRef.current.size > 0);
          continue;
        }
        if (manualDisconnectIdsRef.current.has(hostId) || autoConnectingIdsRef.current.has(hostId)) {
          continue;
        }
        if (entry.attempts >= 24) {
          pendingReconnectRef.current.delete(hostId);
          setHasPendingReconnect(pendingReconnectRef.current.size > 0);
          continue;
        }
        if (entry.lastTryAt > 0 && now - entry.lastTryAt < 4500) {
          continue;
        }
        const discoveredMatch = discovered.find((d) => d.beacon.host_id === hostId);
        const meshMatch = cloudNodesLatestRef.current.find((n) => n.device_id === hostId);
        entry.attempts += 1;
        entry.lastTryAt = now;
        autoConnectingIdsRef.current.add(hostId);
        const reconnectPromise = discoveredMatch
          ? remoteApi.connectRemoteHost(discoveredMatch.addr, entry.pin ?? null, false, true)
          : meshMatch
          ? remoteApi.smartConnectMeshNode(
              meshMatch,
              entry.pin ?? null,
              selectedSelfHostedLatestRef.current || null,
              selectedOfficialLatestRef.current || null,
              false,
              true
            )
          : !entry.addr.startsWith("ws://") && !entry.addr.startsWith("wss://")
          ? remoteApi.connectRemoteHost(entry.addr, entry.pin ?? null, false, true)
          : Promise.reject(new Error("relay_session_expired"));
        void reconnectPromise
          .then((reconnected) => {
            if (manualDisconnectIdsRef.current.has(hostId)) {
              void remoteApi.disconnectRemoteHost(reconnected.host_id).catch(() => {});
              return;
            }
            pendingReconnectRef.current.delete(hostId);
            setHasPendingReconnect(pendingReconnectRef.current.size > 0);
            return refreshHosts();
          })
          .catch((err) => {
            if (
              /kicked_by_host_user|agent_shield_paused|manual_rejected|MANUAL_APPROVAL_REJECTED|MANUAL_APPROVAL_TIMEOUT|HOST_UNCONFIGURED_SECURITY|remote_control_disabled/i.test(
                String(err)
              )
            ) {
              manualDisconnectIdsRef.current.add(hostId);
              pendingReconnectRef.current.delete(hostId);
              setHasPendingReconnect(pendingReconnectRef.current.size > 0);
              setRetainedStage(null);
              setStageReconnectStatus(null);
              setActiveSection("devices");
              showToast(localizeRemoteError(err, t));
              return;
            }
            if (isPinAuthError(err) || isRateLimitedAuthError(err)) {
              // Never hammer the host in a background loop with an expired/rejected credential!
              savedAddrPinsRef.current.delete(entry.addr);
              pendingReconnectRef.current.delete(hostId);
              setHasPendingReconnect(pendingReconnectRef.current.size > 0);
              return;
            }
            if (entry.attempts % 2 === 0) {
              void remoteApi
                .scanLanHosts(450)
                .then((d) => setDiscovered((prev) => (isSameJsonArray(prev, d) ? prev : d)))
                .catch(() => {});
            }
          })
          .finally(() => {
            autoConnectingIdsRef.current.delete(hostId);
          });
      }
    };
    tryReconnectPending();
    const timer = window.setInterval(tryReconnectPending, 2000);
    return () => window.clearInterval(timer);
  }, [hasPendingReconnect, discovered, isStandaloneSession, refreshHosts, showToast, t, windowView.kind]);

  // Initial bootstrap: lean path for standalone stage (`?view=vm` / `?view=standalone`) & `?view=settings`, full sync for main window.
  useEffect(() => {
    if (windowView.kind === "host-guard" || windowView.kind === "crash") {
      return;
    }
    void refreshHosts();
    void remoteApi.getBuildFlavorInfo().then(setFlavorInfo).catch(() => {});
    void remoteApi.getRemoteFrameWsPort().catch(() => {});
    if (isStandaloneSession) {
      void remoteApi
        .getAccountSession()
        .then(setAccount)
        .catch(() => {});
      void remoteApi
        .getUiPreferences()
        .then((prefs) => {
          setConnectionRouteMode(
            prefs?.connection_route_mode === "force_relay" ? "force_relay" : "p2p_first"
          );
        })
        .catch(() => {});
      void remoteApi.listBuiltinKeymapPresets().then(setPresets).catch(() => {});
      return;
    }
    if (windowView.kind === "settings") {
      const bootSeq = cloudSyncSeqRef.current;
      void remoteApi.getDesktopPermissions().then(setDesktopPermissions).catch(() => {});
      void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
      void remoteApi
        .getPrivateCloudConfig()
        .then((pc) => {
          setPrivateCloud(pc);
          if (pc.enabled) {
            void remoteApi
              .listPrivateCloudPeers()
              .then((nodes) => {
                if (bootSeq === cloudSyncSeqRef.current) {
                  applyCloudNodeSources({ private: nodes });
                }
              })
              .catch(() => {});
          } else if (bootSeq === cloudSyncSeqRef.current) {
            applyCloudNodeSources({ private: [] }, { markLoaded: false });
          }
        })
        .catch(() => {});
      void remoteApi
        .getAccountSession()
        .then(async (acc) => {
          if (!acc.signed_in && acc.cloud_url) {
            try {
              acc = await remoteApi.refreshCloudSession();
            } catch {
              // refresh token expired; keep signed-out prompt
            }
          }
          setAccount(acc);
          if (acc.signed_in && acc.cloud_url) {
            void remoteApi
              .listCloudMeshNodes()
              .then((nodes) => {
                if (bootSeq === cloudSyncSeqRef.current) {
                  applyCloudNodeSources({ official: nodes });
                }
              })
              .catch(() => {});
          } else if (bootSeq === cloudSyncSeqRef.current) {
            setCloudNodesLoaded(false);
            applyCloudNodeSources({ official: [] }, { markLoaded: false });
          }
        })
        .catch(() => {});
      void remoteApi
        .getUiPreferences()
        .then((prefs) => {
          if (prefs?.preferred_self_hosted_relay_id) {
            setSelectedSelfHostedId(prefs.preferred_self_hosted_relay_id);
          }
          setRelaySyncEnabled(Boolean(prefs?.relay_sync_enabled));
          setRelaySyncIncludeKeys(Boolean(prefs?.relay_sync_include_keys));
          setConnectionRouteMode(
            prefs?.connection_route_mode === "force_relay" ? "force_relay" : "p2p_first"
          );
        })
        .catch(() => {});
      void remoteApi
        .getRelaySyncPassphrase()
        .then((pass) => setRelaySyncPassphraseState(pass))
        .catch(() => {});
      void remoteApi.listSelfHostedRelays().then(setSelfHostedNodes).catch(() => {});
      void remoteApi.listOfficialRelayNodes().then(setOfficialNodes).catch(() => {});
      return;
    }

    void remoteApi
      .getAgentHostStatus()
      .then((next) => setAgentHostStatus((prev) => (isSameJsonValue(prev, next) ? prev : next)))
      .catch(() => {});
    const agentPoll = window.setInterval(() => {
      if (typeof document !== "undefined" && document.hidden) return;
      void remoteApi
        .getAgentHostStatus()
        .then((next) => setAgentHostStatus((prev) => (isSameJsonValue(prev, next) ? prev : next)))
        .catch(() => {});
    }, 3000);
    const mainBootSeq = cloudSyncSeqRef.current;
    void remoteApi
      .getPrivateCloudConfig()
      .then((pc) => {
        setPrivateCloud(pc);
        if (pc.enabled) {
          void remoteApi
            .listPrivateCloudPeers()
            .then((nodes) => {
              if (mainBootSeq === cloudSyncSeqRef.current) {
                applyCloudNodeSources({ private: nodes });
              }
            })
            .catch(() => {});
        } else if (mainBootSeq === cloudSyncSeqRef.current) {
          applyCloudNodeSources({ private: [] }, { markLoaded: false });
        }
      })
      .catch(() => {});
    void remoteApi
      .getAccountSession()
      .then(async (acc) => {
        if (!acc.signed_in && acc.cloud_url) {
          try {
            acc = await remoteApi.refreshCloudSession();
          } catch {
            // refresh token expired; keep signed-out prompt
          }
        }
        setAccount(acc);
        if (acc.signed_in && acc.cloud_url) {
          void remoteApi
            .listCloudMeshNodes()
            .then((nodes) => {
              if (mainBootSeq === cloudSyncSeqRef.current) {
                applyCloudNodeSources({ official: nodes });
              }
            })
            .catch((e) => showToast(String(e)));
          void remoteApi.listOfficialRelayNodes().then(setOfficialNodes).catch(() => {});
        } else if (mainBootSeq === cloudSyncSeqRef.current) {
          setCloudNodesLoaded(false);
          applyCloudNodeSources({ official: [] }, { markLoaded: false });
        }
      })
      .catch(() => {});
    void remoteApi
      .getUiPreferences()
      .then((prefs) => {
        if (prefs?.preferred_self_hosted_relay_id) {
          setSelectedSelfHostedId(prefs.preferred_self_hosted_relay_id);
        }
        setRelaySyncEnabled(Boolean(prefs?.relay_sync_enabled));
        setRelaySyncIncludeKeys(Boolean(prefs?.relay_sync_include_keys));
        setConnectionRouteMode(
          prefs?.connection_route_mode === "force_relay" ? "force_relay" : "p2p_first"
        );
      })
      .catch(() => {});
    void remoteApi
      .getRelaySyncPassphrase()
      .then((pass) => setRelaySyncPassphraseState(pass))
      .catch(() => {});
    void remoteApi.listSelfHostedRelays().then(setSelfHostedNodes).catch(() => {});
    void remoteApi.listSavedBookmarks().then(setBookmarks).catch(() => {});
    void remoteApi.listBuiltinKeymapPresets().then(setPresets).catch(() => {});
    void handleScanLan();

    void remoteApi
      .takePendingPackagePaths()
      .then((paths) => {
        if (paths.length > 0) {
          setApkPathInput(paths[0]);
          setActiveSection("transfer");
          void remoteApi.inspectLocalPackage(paths[0]).then(setApkPreview).catch(() => {});
        }
      })
      .catch(() => {});

    void remoteApi
      .takePendingLaunchUri()
      .then((req) => {
        if (req) setStandaloneReq(req);
      })
      .catch(() => {});

    let unlistenUri: (() => void) | undefined;
    let unlistenPkg: (() => void) | undefined;
    void listen<RemoteAppLaunchUri>("remote-launch-uri", (ev) => {
      if (ev.payload) setStandaloneReq(ev.payload);
    }).then((fn) => {
      unlistenUri = fn;
    });
    void listen<string>("remote-package-opened", (ev) => {
      if (ev.payload) {
        setApkPathInput(ev.payload);
        setActiveSection("transfer");
        void remoteApi.inspectLocalPackage(ev.payload).then(setApkPreview).catch(() => {});
      }
    }).then((fn) => {
      unlistenPkg = fn;
    });

    return () => {
      window.clearInterval(agentPoll);
      unlistenUri?.();
      unlistenPkg?.();
    };
  }, [applyCloudNodeSources, handleScanLan, isStandaloneSession, refreshHosts, showToast, windowView.kind]);

  // Periodically sync Cloud Device Mesh AND zero-login Private Cloud peers so newly online Macs & phones appear automatically.
  useEffect(() => {
    if (isStandaloneSession || windowView.kind !== "main") return;
    const useOfficialCloud = Boolean(account?.signed_in && account?.cloud_url);
    const usePrivateCloud = Boolean(privateCloud?.enabled);
    if (!useOfficialCloud && !usePrivateCloud) {
      cloudSyncSeqRef.current += 1;
      cloudSyncInFlightRef.current = false;
      applyCloudNodeSources({ official: [], private: [] }, { markLoaded: false });
      return;
    }
    const syncCloud = () => {
      if (typeof document !== "undefined" && document.hidden) return;
      if (cloudSyncInFlightRef.current) return;
      cloudSyncInFlightRef.current = true;
      const reqSeq = ++cloudSyncSeqRef.current;
      if (useOfficialCloud) {
        void remoteApi
          .getAccountSession()
          .then((next) => setAccount((prev) => (isSameJsonValue(prev, next) ? prev : next)))
          .catch(() => {});
      }
      if (usePrivateCloud) {
        void remoteApi
          .getPrivateCloudConfig()
          .then((next) => setPrivateCloud((prev) => (isSameJsonValue(prev, next) ? prev : next)))
          .catch(() => {});
      }
      type CloudFetchResult =
        | { ok: true; nodes: MeshNodeSummary[] }
        | { ok: false };
      void Promise.all([
        useOfficialCloud
          ? remoteApi
              .listCloudMeshNodes()
              .then((nodes): CloudFetchResult => ({ ok: true as const, nodes }))
              .catch((): CloudFetchResult => ({ ok: false as const }))
          : Promise.resolve<CloudFetchResult>({ ok: true as const, nodes: [] }),
        usePrivateCloud
          ? remoteApi
              .listPrivateCloudPeers()
              .then((nodes): CloudFetchResult => ({ ok: true as const, nodes }))
              .catch((): CloudFetchResult => ({ ok: false as const }))
          : Promise.resolve<CloudFetchResult>({ ok: true as const, nodes: [] }),
      ])
        .then(([officialRes, privateRes]) => {
          if (reqSeq !== cloudSyncSeqRef.current) return;
          const patch: { official?: MeshNodeSummary[]; private?: MeshNodeSummary[] } = {};
          if (!useOfficialCloud) {
            patch.official = [];
          } else if (officialRes.ok) {
            patch.official = officialRes.nodes;
          }
          if (!usePrivateCloud) {
            patch.private = [];
          } else if (privateRes.ok) {
            patch.private = privateRes.nodes;
          }
          const anySucceeded =
            (useOfficialCloud && officialRes.ok) || (usePrivateCloud && privateRes.ok);
          if (patch.official !== undefined || patch.private !== undefined) {
            applyCloudNodeSources(patch, { markLoaded: anySucceeded });
          }
        })
        .finally(() => {
          cloudSyncInFlightRef.current = false;
        });
    };
    const warmup = window.setTimeout(syncCloud, 120);
    const timer = window.setInterval(syncCloud, 5000);
    return () => {
      window.clearTimeout(warmup);
      window.clearInterval(timer);
      cloudSyncSeqRef.current += 1;
      cloudSyncInFlightRef.current = false;
    };
  }, [account?.signed_in, account?.cloud_url, applyCloudNodeSources, isStandaloneSession, privateCloud?.enabled, windowView.kind]);

  // Automatically scan LAN silently whenever Device List is open so users never need a manual LAN scan button.
  useEffect(() => {
    if (isStandaloneSession || windowView.kind !== "main" || activeSection !== "devices") return;
    let busy = false;
    const silentScan = (isPeriodic = false) => {
      if (
        busy ||
        (typeof document !== "undefined" &&
          (document.hidden ||
            document.visibilityState === "hidden" ||
            (isPeriodic && !document.hasFocus())))
      ) {
        return;
      }
      busy = true;
      void remoteApi
        .scanLanHosts(850)
        .then((list) => {
          setDiscovered((prev) => (isSameJsonArray(prev, list) ? prev : list));
        })
        .catch(() => {})
        .finally(() => {
          busy = false;
        });
    };
    silentScan(false);
    const timer = window.setInterval(() => silentScan(true), 10_000);
    return () => window.clearInterval(timer);
  }, [isStandaloneSession, windowView.kind, activeSection]);

  // Silently auto-connect online PIN-free KuKuVM hosts only (NEVER physical Desktop/Phone hosts,
  // which must only open a live KRP remote session when the user explicitly clicks to control).
  useEffect(() => {
    if (isStandaloneSession || windowView.kind !== "main") return;
    if (!account?.signed_in && !privateCloud?.enabled) return;
    const connectedIds = new Set(hosts.map((h) => h.host_id));
    for (const node of cloudNodes) {
      if (
        node.node_kind !== "kuku_vm_instance" ||
        (selfDeviceId && node.device_id === selfDeviceId) ||
        (account?.device_id && node.device_id === account.device_id) ||
        (privateCloud?.device_id && node.device_id === privateCloud.device_id) ||
        !node.online ||
        node.krp_port <= 0 ||
        node.requires_pin ||
        connectedIds.has(node.device_id) ||
        manualDisconnectIdsRef.current.has(node.device_id) ||
        autoConnectingIdsRef.current.has(node.device_id)
      ) {
        continue;
      }
      autoConnectingIdsRef.current.add(node.device_id);
      void remoteApi
        .smartConnectMeshNode(
          node,
          "",
          effectiveSelfHostedRelayId,
          selectedOfficialNodeId || null,
          false,
          true
        )
        .then(() => refreshHosts())
        .catch((err) => {
          if (/kicked_by_host_user|agent_shield_paused|manual_rejected/i.test(String(err))) {
            manualDisconnectIdsRef.current.add(node.device_id);
          }
        })
        .finally(() => {
          autoConnectingIdsRef.current.delete(node.device_id);
        });
    }
  }, [
    selfDeviceId,
    account?.signed_in,
    account?.device_id,
    privateCloud?.enabled,
    privateCloud?.device_id,
    cloudNodes,
    hosts,
    isStandaloneSession,
    effectiveSelfHostedRelayId,
    selectedOfficialNodeId,
    refreshHosts,
    windowView.kind,
  ]);

  const liveTargetSignature = useMemo(
    () =>
      hosts
        .flatMap((h) =>
          h.targets
            .filter((tg) => tg.status === "running" || tg.status === "online")
            .map((tg) => `${h.host_id}::${tg.id}`)
        )
        .join("|"),
    [hosts]
  );

  // Refresh live screen thumbnails on Device Dashboard cards at least every 5 seconds.
  useEffect(() => {
    if (isStandaloneSession || windowView.kind !== "main" || activeSection !== "devices" || !liveTargetSignature) return;
    let cancelled = false;
    const pairs = liveTargetSignature.split("|").map((pair) => {
      const idx = pair.indexOf("::");
      return [pair.slice(0, idx), pair.slice(idx + 2)] as const;
    });

    const captureAll = async () => {
      if (
        typeof document !== "undefined" &&
        (document.hidden || !document.hasFocus())
      ) {
        return;
      }
      await Promise.allSettled(
        pairs.map(async ([hostId, targetId]) => {
          if (cancelled) return;
          try {
            const dataUrl = await remoteApi.captureTargetThumbnail(hostId, targetId, 384);
            if (!cancelled && dataUrl) {
              const thumbKey = `${hostId}:${targetId}`;
              setThumbnails((prev) =>
                prev[thumbKey] === dataUrl ? prev : { ...prev, [thumbKey]: dataUrl }
              );
            }
          } catch {
            // keep last good thumbnail or fallback state
          }
        })
      );
    };

    void captureAll();
    const timer = window.setInterval(() => {
      void captureAll();
    }, 5000);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [activeSection, isStandaloneSession, liveTargetSignature, windowView.kind]);

  // Execute standalone cold-boot pipeline when launched from a desktop shortcut icon.
  useEffect(() => {
    if (!standaloneReq) return;
    let cancelled = false;
    setStandaloneBooting(true);
    void remoteApi
      .ensureRemoteAppReady(standaloneReq)
      .then(async (hostView) => {
        if (cancelled) return;
        await refreshHosts();
        setSelectedHostId(hostView.host_id);
        setSelectedTargetId(standaloneReq.target);
        setStandaloneBooting(false);
      })
      .catch((err) => {
        if (!cancelled) {
          setStandaloneBooting(false);
          showToast(localizeRemoteError(err, t));
        }
      });
    return () => {
      cancelled = true;
    };
  }, [standaloneReq, refreshHosts, showToast, t]);

  const selectedHostObj = useMemo(
    () => hosts.find((h) => h.host_id === selectedHostId) ?? null,
    [hosts, selectedHostId]
  );

  const selectedTargetObj: RemoteTargetSummary | null = useMemo(
    () =>
      selectedHostObj?.targets.find((tg) => tg.id === selectedTargetId) ??
      selectedHostObj?.targets[0] ??
      null,
    [selectedHostObj, selectedTargetId]
  );

  useEffect(() => {
    if (
      selectedHostObj &&
      selectedHostObj.targets.length > 0 &&
      selectedTargetId &&
      !selectedHostObj.targets.some((tg) => tg.id === selectedTargetId)
    ) {
      setSelectedTargetId(selectedHostObj.targets[0].id);
    }
  }, [selectedHostObj, selectedTargetId]);

  const effectiveWallConnectingIds = useMemo(() => {
    if (!pendingStageConnect?.hostId || wallConnectingHostIds.has(pendingStageConnect.hostId)) {
      return wallConnectingHostIds;
    }
    const merged = new Set(wallConnectingHostIds);
    merged.add(pendingStageConnect.hostId);
    return merged;
  }, [pendingStageConnect?.hostId, wallConnectingHostIds]);

  const selfDeviceIdSet = useMemo(() => {
    const ids = new Set<string>();
    if (agentHostStatus?.host_id) ids.add(agentHostStatus.host_id);
    if (account?.device_id) ids.add(account.device_id);
    if (privateCloud?.device_id) ids.add(privateCloud.device_id);
    return ids;
  }, [agentHostStatus?.host_id, account?.device_id, privateCloud?.device_id]);

  const isConnectingOtherHost = Boolean(
    pendingStageConnect &&
      (!selectedHostId ||
        (pendingStageConnect.hostId && pendingStageConnect.hostId !== selectedHostId))
  );

  const stageEntry = useMemo(() => {
    if (isConnectingOtherHost) {
      return null;
    }
    if (selectedHostObj && selectedTargetObj) {
      return { host: selectedHostObj, target: selectedTargetObj };
    }
    if (selectedHostObj && selectedHostObj.targets.length > 0) {
      return { host: selectedHostObj, target: selectedHostObj.targets[0] };
    }
    return null;
  }, [isConnectingOtherHost, selectedHostObj, selectedTargetObj]);

  const liveActiveHost = isConnectingOtherHost
    ? null
    : windowView.kind === "main" && !standaloneReq && (activeSection === "stage" || miniPipOpen)
    ? stageEntry?.host ?? selectedHostObj
    : selectedHostObj;

  const liveActiveTarget: RemoteTargetSummary | null = isConnectingOtherHost
    ? null
    : windowView.kind === "main" && !standaloneReq && (activeSection === "stage" || miniPipOpen)
    ? stageEntry?.target ?? selectedTargetObj
    : selectedTargetObj;

  const stageContextActive =
    windowView.kind === "vm" ||
    Boolean(standaloneReq) ||
    (windowView.kind === "main" && (activeSection === "stage" || miniPipOpen));

  useEffect(() => {
    if (
      liveActiveHost &&
      liveActiveTarget &&
      !manualDisconnectIdsRef.current.has(liveActiveHost.host_id)
    ) {
      setRetainedStage((prev) => {
        if (
          prev &&
          prev.host === liveActiveHost &&
          prev.target === liveActiveTarget
        ) {
          return prev;
        }
        return { host: liveActiveHost, target: liveActiveTarget };
      });
      if (liveActiveHost.connected) {
        setStageReconnectStatus(null);
      }
    }
  }, [liveActiveHost, liveActiveTarget]);

  const canUseRetainedStage = Boolean(
    stageContextActive &&
      !isConnectingOtherHost &&
      retainedStage &&
      (!selectedHostId || retainedStage.host.host_id === selectedHostId) &&
      !manualDisconnectIdsRef.current.has(retainedStage.host.host_id)
  );

  const activeHost: ConnectedHostView | null =
    liveActiveHost ??
    (canUseRetainedStage && retainedStage ? { ...retainedStage.host, connected: false } : null);

  const activeTarget: RemoteTargetSummary | null =
    liveActiveTarget ?? (canUseRetainedStage && retainedStage ? retainedStage.target : null);

  // Refs for network-switch & 5-attempt auto-reconnect handlers so running retry loops read fresh state
  const accountLatestRef = useRef(account);
  accountLatestRef.current = account;
  const privateCloudLatestRef = useRef(privateCloud);
  privateCloudLatestRef.current = privateCloud;
  const cloudNodesLatestRef = useRef(cloudNodes);
  cloudNodesLatestRef.current = cloudNodes;
  const selectedSelfHostedLatestRef = useRef<string | null>(effectiveSelfHostedRelayId);
  selectedSelfHostedLatestRef.current = effectiveSelfHostedRelayId;
  const selectedOfficialLatestRef = useRef(selectedOfficialNodeId);
  selectedOfficialLatestRef.current = selectedOfficialNodeId;
  const pinInputLatestRef = useRef(pinInput);
  pinInputLatestRef.current = pinInput;
  const retainedStageLatestRef = useRef(retainedStage);
  retainedStageLatestRef.current = retainedStage;
  const hostsLatestRef = useRef(hosts);
  hostsLatestRef.current = hosts;
  const bookmarksLatestRef = useRef(bookmarks);
  bookmarksLatestRef.current = bookmarks;
  const stageContextActiveRef = useRef(stageContextActive);
  stageContextActiveRef.current = stageContextActive;
  const triggerSilentDirectUpgradeRef = useRef<((nicChanged: boolean) => void) | null>(null);
  const handleSelectStageTargetRef = useRef<
    ((host: ConnectedHostView, target: RemoteTargetSummary) => void) | null
  >(null);

  // Detect cellular <-> Wi-Fi network transitions immediately (`online` + NetworkInformation `change`)
  useEffect(() => {
    if (typeof window === "undefined") return;
    const navConn = (
      navigator as Navigator & {
        connection?: EventTarget | null;
      }
    ).connection;

    const handleNetSwitch = () => {
      if (networkSwitchTimerRef.current) {
        window.clearTimeout(networkSwitchTimerRef.current);
      }
      networkSwitchTimerRef.current = window.setTimeout(() => {
        networkSwitchTimerRef.current = 0;
        const curStageHostId = stageContextActiveRef.current
          ? retainedStageLatestRef.current?.host.host_id ?? null
          : null;
        if (typeof navigator !== "undefined" && navigator.onLine === false) {
          // Offline transition: evict dead socket so stage enters 1/5..5/5 reconnect immediately
          void remoteApi
            .resetNetworkStack(curStageHostId, false)
            .then(() => refreshHosts())
            .catch(() => {});
          return;
        }
        void remoteApi
          .resetNetworkStack(curStageHostId, true)
          .then(async (nicActuallyChanged) => {
            if (!nicActuallyChanged) {
              return;
            }
            setSilentUpgradeEpoch((n) => n + 1);
            await refreshHosts();
            if (!isStandaloneSessionRef.current) {
              void remoteApi.scanLanHosts(450).then(setDiscovered).catch(() => {});
              if (accountLatestRef.current?.signed_in && accountLatestRef.current?.cloud_url) {
                void remoteApi
                  .listCloudMeshNodes()
                  .then((nodes) => applyCloudNodeSources({ official: nodes }))
                  .catch(() => {});
              }
              if (privateCloudLatestRef.current?.enabled) {
                void remoteApi
                  .listPrivateCloudPeers()
                  .then((nodes) => applyCloudNodeSources({ private: nodes }))
                  .catch(() => {});
              }
            } else {
              triggerSilentDirectUpgradeRef.current?.(true);
            }
            if (curStageHostId && !stageReconnectingBusyRef.current) {
              setStageReconnectTrigger((n) => n + 1);
            }
          })
          .catch(() => {});
      }, 600);
    };

    window.addEventListener("online", handleNetSwitch);
    window.addEventListener("offline", handleNetSwitch);
    navConn?.addEventListener?.("change", handleNetSwitch);
    return () => {
      if (networkSwitchTimerRef.current) {
        window.clearTimeout(networkSwitchTimerRef.current);
      }
      window.removeEventListener("online", handleNetSwitch);
      window.removeEventListener("offline", handleNetSwitch);
      navConn?.removeEventListener?.("change", handleNetSwitch);
    };
  }, [refreshHosts]);

  // 5-Attempt (`1/5` .. `5/5`) Stage Auto-Reconnect Loop across Wi-Fi / 5G / Relay / LAN switches (图 3)
  const handoffHoldForActiveHost = Boolean(
    handoffHoldState &&
      activeHost &&
      handoffHoldState.hostId === activeHost.host_id &&
      Date.now() < handoffHoldState.expiresAt
  );
  const needsStageAutoReconnect = Boolean(
    stageContextActive &&
      retainedStage &&
      (!liveActiveHost || !liveActiveHost.connected) &&
      !manualDisconnectIdsRef.current.has(retainedStage.host.host_id) &&
      !(
        handoffHoldState &&
        handoffHoldState.hostId === retainedStage.host.host_id &&
        Date.now() < handoffHoldState.expiresAt
      )
  );
  const retainedHostIdForReconnect = retainedStage?.host.host_id ?? null;

  useEffect(() => {
    if (!needsStageAutoReconnect || !retainedStageLatestRef.current) {
      return;
    }
    let cancelled = false;
    const MAX_ATTEMPTS = 15;
    const failoverInFlight = zeroFrameRelayFailoverPromiseRef.current;
    if (
      failoverInFlight &&
      failoverInFlight.hostId === retainedStageLatestRef.current.host.host_id
    ) {
      void failoverInFlight.promise.then((switched) => {
        if (!switched && !cancelled) {
          setStageReconnectTrigger((n) => n + 1);
        }
      });
      return () => {
        cancelled = true;
      };
    }

    const runReconnectLoop = async () => {
      if (stageReconnectingBusyRef.current) return;
      stageReconnectingBusyRef.current = true;
      try {
      const snap = retainedStageLatestRef.current;
      if (!snap) return;
      const targetHost = snap.host;
      const targetId = snap.target.id;
      const hostId = targetHost.host_id;
      if (zeroFrameRelayFailoverPromiseRef.current?.hostId === hostId) {
        return;
      }
      pendingReconnectRef.current.delete(hostId);
      setHasPendingReconnect(pendingReconnectRef.current.size > 0);
      const savedPin =
        savedAddrPinsRef.current.get(targetHost.addr) ??
        (pinInputLatestRef.current.trim() ? pinInputLatestRef.current.trim() : null);

      for (let attempt = 1; attempt <= MAX_ATTEMPTS; attempt++) {
        if (
          cancelled ||
          manualDisconnectIdsRef.current.has(hostId) ||
          zeroFrameRelayFailoverPromiseRef.current?.hostId === hostId
        ) {
          return;
        }
        setStageReconnectStatus({
          active: true,
          attempt,
          maxAttempts: MAX_ATTEMPTS,
          exhausted: false,
        });

        try {
          if (attempt >= 2) {
            await remoteApi.resetNetworkStack(hostId, false).catch(() => {});
            if (cancelled || manualDisconnectIdsRef.current.has(hostId)) return;
          }

          await new Promise((r) =>
            window.setTimeout(
              r,
              attempt === 1
                ? 80
                : attempt === 2
                ? 150
                : attempt === 3
                ? 250
                : attempt <= 5
                ? 450
                : 850
            )
          );
          if (cancelled || manualDisconnectIdsRef.current.has(hostId)) return;

          let reconnectedView: ConnectedHostView | null = null;
          let kickedOrPausedByHost: unknown = null;
          const checkHostRejected = (err: unknown): null => {
            const msg = String(err);
            if (
              /kicked_by_host_user|agent_shield_paused|manual_rejected|MANUAL_APPROVAL_REJECTED|MANUAL_APPROVAL_TIMEOUT|HOST_UNCONFIGURED_SECURITY|remote_control_disabled/i.test(
                msg
              )
            ) {
              kickedOrPausedByHost = err;
            }
            return null;
          };

          // Fast path for LAN / direct IP hosts (silent Core OTA restart or Windows login handoff):
          // Probe known `IP:port` first (<20ms on LAN) before spending 450ms–1.5s on UDP scan + Cloud API!
          if (
            targetHost.addr &&
            !targetHost.addr.startsWith("ws://") &&
            !targetHost.addr.startsWith("wss://") &&
            !targetHost.addr.startsWith("udp://")
          ) {
            reconnectedView = await remoteApi
              .connectRemoteHost(targetHost.addr, savedPin, false, true)
              .catch(checkHostRejected);
            if (cancelled || manualDisconnectIdsRef.current.has(hostId)) {
              if (reconnectedView) {
                void remoteApi.disconnectRemoteHost(reconnectedView.host_id).catch(() => {});
              }
              return;
            }
          }

          if (!reconnectedView && !kickedOrPausedByHost) {
            const [lanPeers, freshOfficial, freshPrivate] = await Promise.all([
              remoteApi.scanLanHosts(350).catch(() => [] as DiscoveredPeer[]),
              accountLatestRef.current?.signed_in && accountLatestRef.current?.cloud_url
                ? remoteApi.listCloudMeshNodes().catch(() => null)
                : Promise.resolve(null),
              privateCloudLatestRef.current?.enabled
                ? remoteApi.listPrivateCloudPeers().catch(() => null)
                : Promise.resolve(null),
            ]);
            if (cancelled || manualDisconnectIdsRef.current.has(hostId)) return;
            if (lanPeers.length > 0) setDiscovered(lanPeers);
            if (freshOfficial || freshPrivate) {
              applyCloudNodeSources({
                ...(freshOfficial ? { official: freshOfficial } : {}),
                ...(freshPrivate ? { private: freshPrivate } : {}),
              });
            }
            const freshMeshNodes = [...(freshOfficial ?? []), ...(freshPrivate ?? [])];

            const lanHit = lanPeers.find((p) => p.beacon.host_id === hostId);
            if (lanHit) {
              reconnectedView = await remoteApi
                .connectRemoteHost(lanHit.addr, savedPin, false, true)
                .catch(checkHostRejected);
              if (cancelled || manualDisconnectIdsRef.current.has(hostId)) {
                if (reconnectedView) {
                  void remoteApi.disconnectRemoteHost(reconnectedView.host_id).catch(() => {});
                }
                return;
              }
            }

            if (!reconnectedView && !kickedOrPausedByHost) {
              const meshNode =
                freshMeshNodes.find((n) => n.device_id === hostId) ??
                cloudNodesLatestRef.current.find((n) => n.device_id === hostId);
              if (meshNode) {
                reconnectedView = await remoteApi
                  .smartConnectMeshNode(
                    meshNode,
                    savedPin,
                    selectedSelfHostedLatestRef.current || null,
                    selectedOfficialLatestRef.current || null,
                    true,
                    true
                  )
                  .catch(checkHostRejected);
                if (cancelled || manualDisconnectIdsRef.current.has(hostId)) {
                  if (reconnectedView) {
                    void remoteApi.disconnectRemoteHost(reconnectedView.host_id).catch(() => {});
                  }
                  return;
                }
              }
            }
          }

          if (kickedOrPausedByHost) {
            if (!cancelled) {
              manualDisconnectIdsRef.current.add(hostId);
              pendingReconnectRef.current.delete(hostId);
              setHasPendingReconnect(pendingReconnectRef.current.size > 0);
              setRetainedStage(null);
              setStageReconnectStatus(null);
              if (windowView.kind === "vm") {
                void remoteApi.showMainAppWindow("devices").catch(() => {});
                void remoteApi
                  .closeCurrentRemoteWindow(hostId, !isDedicatedSlotWindowRef.current)
                  .catch(() => {});
              } else {
                setActiveSection("devices");
                showToast(localizeRemoteError(kickedOrPausedByHost, t));
              }
            }
            return;
          }

          if (reconnectedView && reconnectedView.connected) {
            pendingReconnectRef.current.delete(hostId);
            setHasPendingReconnect(pendingReconnectRef.current.size > 0);
            await refreshHosts();
            if (!cancelled) {
              setSelectedHostId(reconnectedView.host_id);
              const nextTarget =
                reconnectedView.targets.find((tg) => tg.id === targetId) ??
                reconnectedView.targets[0];
              if (nextTarget) {
                setSelectedTargetId(nextTarget.id);
              }
              setStageReconnectStatus(null);
              setStreamStale(false);
              setStreamReconnectNonce((n) => n + 1);
            }
            return;
          }
        } catch {
          // continue to next retry attempt
        }

        if (attempt >= 3 && attempt < MAX_ATTEMPTS && !cancelled) {
          await new Promise((r) =>
            window.setTimeout(r, attempt === 3 ? 250 : attempt <= 5 ? 500 : 1100)
          );
        }
      }

      if (!cancelled) {
        setStageReconnectStatus({
          active: false,
          attempt: MAX_ATTEMPTS,
          maxAttempts: MAX_ATTEMPTS,
          exhausted: true,
        });
      }
      } finally {
        stageReconnectingBusyRef.current = false;
      }
    };

    void runReconnectLoop();
    return () => {
      cancelled = true;
    };
  }, [
    needsStageAutoReconnect,
    retainedHostIdForReconnect,
    stageReconnectTrigger,
    refreshHosts,
  ]);

  const activeHostId = activeHost?.host_id ?? null;
  const activeHostConnected = activeHost?.connected ?? false;
  const activeTargetId = activeTarget?.id ?? null;
  const activeTargetStatus = activeTarget?.status ?? null;
  const activeTargetRefresh = activeTarget?.refresh_rate ?? 60;
  const activeTargetNativeW = activeTarget?.resolution[0] ?? 0;
  const activeTargetNativeH = activeTarget?.resolution[1] ?? 0;
  const targetStreamFps = userStreamFps ?? Math.min(144, Math.max(60, activeTargetRefresh));

  const activeHostPrivacy = useMemo(
    () => resolveHostPrivacyPreferences(activeHostId, stageShortcutPrefs),
    [
      activeHostId,
      stageShortcutPrefs.defaultPrivacyBlackoutOnConnect,
      stageShortcutPrefs.defaultLockHostOnDisconnect,
      hostPrivacyPrefsMap,
    ]
  );
  const lockHostOnExit = activeHostPrivacy.lockHostOnExit;

  useEffect(() => {
    if (!activeHostId) {
      setBlackoutEnabled(false);
      return;
    }
    if (!activeHostConnected) {
      blackoutActiveByHostRef.current[activeHostId] = false;
      delete blackoutAutoAppliedKeyRef.current[activeHostId];
      setBlackoutEnabled(false);
      return;
    }
    setBlackoutEnabled(Boolean(blackoutActiveByHostRef.current[activeHostId]));
    const isScreenStageActive = Boolean(
      activeTargetId &&
        activeTarget?.capabilities.node_kind !== "linux_server" &&
        activeTargetNativeW > 0 &&
        (windowView.kind === "vm" || activeSection === "stage")
    );
    if (!isScreenStageActive || !activeTargetId) return;
    const sessionKey = `${activeHostId}:${activeTargetId}`;
    if (blackoutAutoAppliedKeyRef.current[activeHostId] === sessionKey) return;
    blackoutAutoAppliedKeyRef.current[activeHostId] = sessionKey;
    if (activeHostPrivacy.blackoutEnabled && !blackoutActiveByHostRef.current[activeHostId]) {
      blackoutActiveByHostRef.current[activeHostId] = true;
      blackoutCursorUncloakedRef.current = false;
      setBlackoutCursorUncloaked(false);
      setBlackoutEnabled(true);
      void remoteApi
        .controlRemoteTarget(activeHostId, activeTargetId, "blackout_on")
        .then(refreshHosts)
        .catch(() => {
          blackoutActiveByHostRef.current[activeHostId] = false;
          if (selectedHostIdRef.current === activeHostId) {
            setBlackoutEnabled(false);
          }
        });
    }
  }, [
    activeHostId,
    activeHostConnected,
    activeTargetId,
    activeTarget?.capabilities.node_kind,
    activeTargetNativeW,
    windowView.kind,
    activeSection,
    activeHostPrivacy.blackoutEnabled,
  ]);

  useEffect(() => {
    if (typeof window === "undefined") return;
    const syncViewerPhys = () => {
      const next = measureViewerPhysicalScreen();
      setViewerPhysScreen((prev) =>
        prev.shortPx === next.shortPx && prev.longPx === next.longPx ? prev : next
      );
    };
    syncViewerPhys();
    window.addEventListener("resize", syncViewerPhys, { passive: true });
    return () => window.removeEventListener("resize", syncViewerPhys);
  }, []);

  const handleStageStreamHintChange = useCallback(
    (next: { forceNative1To1: boolean; minAutoShortPx: number }) => {
      setStageStreamHint((prev) =>
        prev.forceNative1To1 === next.forceNative1To1 &&
        prev.minAutoShortPx === next.minAutoShortPx
          ? prev
          : next
      );
    },
    []
  );

  const desktopScaleForce1To1 =
    !isMobileClient() &&
    (stageViewportState.scaleMode === "actual_1_1" ||
      (stageViewportState.scaleMode === "custom" &&
        stageViewportState.customPhysicalScale >= 0.75));
  const mobileZoomForce1To1 = isMobileClient() && viewport.zoom >= 1.35;
  const forceNative1To1Stream =
    desktopScaleForce1To1 || mobileZoomForce1To1 || stageStreamHint.forceNative1To1;

  const latestQualityWireOptionsRef = useRef<ResolveStreamQualityOptions>({
    forceNative1To1: forceNative1To1Stream,
    viewerPhysicalShortPx: viewerPhysScreen.shortPx,
    viewerPhysicalLongPx: viewerPhysScreen.longPx,
    targetWidthPx: activeTargetNativeW,
    targetHeightPx: activeTargetNativeH,
    minAutoShortPx: stageStreamHint.minAutoShortPx,
  });
  latestQualityWireOptionsRef.current = {
    forceNative1To1: forceNative1To1Stream,
    viewerPhysicalShortPx: viewerPhysScreen.shortPx,
    viewerPhysicalLongPx: viewerPhysScreen.longPx,
    targetWidthPx: activeTargetNativeW,
    targetHeightPx: activeTargetNativeH,
    minAutoShortPx: stageStreamHint.minAutoShortPx,
  };

  const latestQualityConfigRef = useRef<{
    qualityPreset: StreamQualityPreset;
    customBitrateMbps: number | null;
    userStreamFps: number | null;
    targetStreamFps: number;
  }>({
    qualityPreset,
    customBitrateMbps,
    userStreamFps,
    targetStreamFps,
  });
  latestQualityConfigRef.current = {
    qualityPreset,
    customBitrateMbps,
    userStreamFps,
    targetStreamFps,
  };
  const activeHostIdRef = useRef<string | null>(activeHostId);
  activeHostIdRef.current = activeHostId;
  const activeTargetIdRef = useRef<string | null>(activeTargetId);
  activeTargetIdRef.current = activeTargetId;

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    void listen<{ hidden?: boolean; muteAudio?: boolean }>("kuku-boss-key-state", (ev) => {
      if (!active) return;
      const hidden = Boolean(ev.payload?.hidden);
      const muteAudio = Boolean(ev.payload?.muteAudio);
      bossMutedRef.current = hidden && muteAudio;
      activeAudioPlayerRef.current?.setEnabled(
        remoteAudioEnabledRef.current && !bossMutedRef.current
      );
      const hid = activeHostIdRef.current;
      const tid = activeTargetIdRef.current;
      if (hidden && hid && tid) {
        void remoteApi.releaseRemoteModifiers(hid, tid).catch(() => {});
      }
    }).then((fn) => {
      if (!active) {
        fn();
      } else {
        unlisten = fn;
      }
    });
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);
  const activeTargetRefreshRef = useRef<number>(activeTargetRefresh);
  activeTargetRefreshRef.current = activeTargetRefresh;
  const targetStreamFpsRef = useRef<number>(targetStreamFps);
  targetStreamFpsRef.current = targetStreamFps;
  const activeHostObjRef = useRef(activeHost);
  activeHostObjRef.current = activeHost;
  const liveActiveHostRef = useRef(liveActiveHost);
  liveActiveHostRef.current = liveActiveHost;
  const activeTargetObjRef = useRef(activeTarget);
  activeTargetObjRef.current = activeTarget;

  const requestScaleUpgradeKeyframe = useCallback((throttleMs = 0) => {
    const hid = activeHostIdRef.current;
    if (!hid || !activeHostObjRef.current?.connected) return;
    const now = typeof performance !== "undefined" ? performance.now() : Date.now();
    if (throttleMs > 0 && now - lastZoomKeyframeReqAtRef.current < throttleMs) return;
    lastZoomKeyframeReqAtRef.current = now;
    void remoteApi.requestRemoteKeyframe(hid).catch(() => {});
  }, []);
  const smartMacWinMapRef = useRef(smartMacWinMap);
  smartMacWinMapRef.current = smartMacWinMap;
  const tFuncRef = useRef(t);

  useEffect(() => {
    lastPreSyncedClipFingerprintRef.current = "";
    lastSmartReconciledSigRef.current = "";
    lastPushedClipSeqRef.current = 0;
    lastSyncedRemoteClipSeqRef.current = 0;
    lastSyncedLocalClipSeqRef.current = 0;
    lastLocalClipboardTextRef.current = "";
    remoteClipboardOwnedRef.current = false;
    lastStageBlurSnapshotRef.current = null;
    setPendingRemoteClipboardBanner(null);
    setPendingLocalClipboardBanner(null);
  }, [activeHostId]);

  useEffect(() => {
    if (stageShortcutPrefs.clipboardFilePromptEnabled === false) {
      setPendingRemoteClipboardBanner(null);
      setPendingLocalClipboardBanner(null);
    }
  }, [stageShortcutPrefs.clipboardFilePromptEnabled]);

  const trackCreatedVirtualDisplay = useCallback((hostId: string, targetId: string) => {
    if (!hostId || !targetId) return;
    let set = activeVirtualDisplayTargetsRef.current.get(hostId);
    if (!set) {
      set = new Set<string>();
      activeVirtualDisplayTargetsRef.current.set(hostId, set);
    }
    set.add(targetId);
  }, []);

  const untrackCreatedVirtualDisplay = useCallback((hostId: string, targetId: string) => {
    activeVirtualDisplayTargetsRef.current.get(hostId)?.delete(targetId);
  }, []);

  const handleToggleHostCursorHidden = useCallback(() => {
    if (!activeHostId) return;
    const prevEffective = hostCursorHiddenRef.current;
    const prevManual = hostCursorHidden;
    const prevUncloaked = blackoutCursorUncloakedRef.current;
    const nextHidden = !prevEffective;
    const nextUncloaked = !nextHidden && blackoutEnabled;
    setHostCursorHidden(nextHidden);
    blackoutCursorUncloakedRef.current = nextUncloaked;
    setBlackoutCursorUncloaked(nextUncloaked);
    hostCursorHiddenRef.current = nextHidden;
    saveHideHostCursorPreference(activeHostId, nextHidden);
    void remoteApi
      .setRemoteHostCursorHidden(activeTargetId ?? undefined, nextHidden, activeHostId)
      .catch((err) => {
        setHostCursorHidden(prevManual);
        blackoutCursorUncloakedRef.current = prevUncloaked;
        setBlackoutCursorUncloaked(prevUncloaked);
        hostCursorHiddenRef.current = prevEffective;
        saveHideHostCursorPreference(activeHostId, prevManual);
        showToast(localizeRemoteError(err, tFuncRef.current));
      });
  }, [activeHostId, activeTargetId, blackoutEnabled, hostCursorHidden, showToast]);

  const scheduleTransferProgressDismiss = useCallback(() => {
    if (stageTransferHideTimerRef.current) {
      window.clearTimeout(stageTransferHideTimerRef.current);
    }
    stageTransferHideTimerRef.current = window.setTimeout(() => {
      stageTransferHideTimerRef.current = null;
      setStageTransferProgress((prev) => (prev && !prev.active ? null : prev));
    }, 4200);
  }, []);

  const sanitizeSubpathParts = (relativePath: string): string => {
    const normalized = relativePath.replace(/\\/g, "/");
    const lastSlash = normalized.lastIndexOf("/");
    if (lastSlash <= 0) return "";
    return normalized
      .slice(0, lastSlash)
      .split("/")
      .map((s) => s.trim())
      .filter((s) => Boolean(s) && s !== "." && s !== "..")
      .join("/");
  };

  const uploadBatchToRemote = useCallback(
    async (
      host: ConnectedHostView,
      target: RemoteTargetSummary,
      items: Array<{
        localPath: string;
        fileName: string;
        relativePath: string;
        sizeBytes: number;
        isDir?: boolean;
      }>,
      baseDirOverride?: string,
      avoidTopLevelOverwrite = false
    ): Promise<{ uploadedPaths: string[]; topLevelRemotePaths: string[] }> => {
      if (items.length === 0) return { uploadedPaths: [], topLevelRemotePaths: [] };
      const isDesktopTg = Boolean(
        target.capabilities.desktop ||
          target.capabilities.node_kind === "windows_desktop" ||
          target.capabilities.node_kind === "mac_os_desktop" ||
          target.capabilities.node_kind === "linux_desktop"
      );
      const baseDir = (
        baseDirOverride ??
        (isDesktopTg ? "@downloads/KukuShare" : "/sdcard/Download/KukuShare")
      ).replace(/\/+$/, "");

      const topRenameMap = new Map<string, string>();
      if (avoidTopLevelOverwrite) {
        try {
          const existing = await remoteApi.listRemoteFiles(host.host_id, target.id, baseDir);
          const taken = new Set(existing.entries.map((e) => e.name.toLowerCase()));
          const seenTop = new Set<string>();
          for (const it of items) {
            const normRel = it.relativePath.replace(/\\/g, "/");
            const topSeg = normRel.split("/").filter(Boolean)[0] || it.fileName;
            if (seenTop.has(topSeg)) continue;
            seenTop.add(topSeg);
            if (!taken.has(topSeg.toLowerCase())) {
              taken.add(topSeg.toLowerCase());
              topRenameMap.set(topSeg, topSeg);
            } else {
              const dotIdx = !it.isDir && !normRel.includes("/") ? topSeg.lastIndexOf(".") : -1;
              const stem = dotIdx > 0 ? topSeg.slice(0, dotIdx) : topSeg;
              const ext = dotIdx > 0 ? topSeg.slice(dotIdx) : "";
              let n = 1;
              let cand = `${stem} (${n})${ext}`;
              while (taken.has(cand.toLowerCase())) {
                n += 1;
                cand = `${stem} (${n})${ext}`;
              }
              taken.add(cand.toLowerCase());
              topRenameMap.set(topSeg, cand);
            }
          }
        } catch {
          // Directory may not exist yet; proceed with original names
        }
      }

      const remapRelative = (rel: string, fallbackName: string): string => {
        const norm = rel.replace(/\\/g, "/");
        const parts = norm.split("/").filter((s) => Boolean(s) && s !== "." && s !== "..");
        if (parts.length === 0) return fallbackName;
        const mappedTop = topRenameMap.get(parts[0]);
        if (mappedTop) {
          parts[0] = mappedTop;
        }
        return parts.join("/");
      };

      const totalBytes = items.reduce((acc, it) => acc + Math.max(0, it.sizeBytes), 0);
      let transferredBytes = 0;
      const uploadedPaths: string[] = [];
      const topLevelSet = new Set<string>();
      if (stageTransferHideTimerRef.current) {
        window.clearTimeout(stageTransferHideTimerRef.current);
        stageTransferHideTimerRef.current = null;
      }
      for (let i = 0; i < items.length; i += 1) {
        const item = items[i];
        const effRel = remapRelative(item.relativePath, item.fileName);
        const topSeg = effRel.split("/")[0] || item.fileName;
        topLevelSet.add(`${baseDir}/${topSeg}`);
        setStageTransferProgress({
          active: true,
          direction: "upload",
          doneCount: i,
          totalCount: items.length,
          transferredBytes,
          totalBytes,
          activeFileName: item.fileName,
          error: null,
        });
        if (item.isDir) {
          await remoteApi.createRemoteDir(host.host_id, target.id, `${baseDir}/${effRel}`);
          uploadedPaths.push(`${baseDir}/${effRel}`);
        } else {
          const subDir = sanitizeSubpathParts(effRel);
          const destDir = subDir ? `${baseDir}/${subDir}` : baseDir;
          const leafName = effRel.split("/").pop() || item.fileName;
          if (leafName !== item.fileName) {
            // Top-level collision rename: create clean subfolder or stage renamed copy via push
            const renamedSubDir = `${baseDir}/${topSeg.replace(/\.[^.]+$/, "")}_copy`;
            await remoteApi.pushLocalFileToRemote(host.host_id, target.id, item.localPath, renamedSubDir);
            topLevelSet.delete(`${baseDir}/${topSeg}`);
            topLevelSet.add(`${renamedSubDir}/${item.fileName}`);
            uploadedPaths.push(`${renamedSubDir}/${item.fileName}`);
          } else {
            await remoteApi.pushLocalFileToRemote(host.host_id, target.id, item.localPath, destDir);
            uploadedPaths.push(`${destDir}/${item.fileName}`);
          }
          transferredBytes += Math.max(0, item.sizeBytes);
        }
      }
      setStageTransferProgress({
        active: false,
        direction: "upload",
        doneCount: items.length,
        totalCount: items.length,
        transferredBytes: totalBytes,
        totalBytes,
        activeFileName: "",
        error: null,
      });
      scheduleTransferProgressDismiss();
      return { uploadedPaths, topLevelRemotePaths: Array.from(topLevelSet) };
    },
    [scheduleTransferProgressDismiss]
  );

  const sendTargetPasteCombo = useCallback(
    async (host: ConnectedHostView, target: RemoteTargetSummary) => {
      const isMacTarget = target.capabilities.node_kind === "mac_os_desktop";
      const combo = isMacTarget ? "cmd+v" : "ctrl+v";
      try {
        await remoteApi.sendRemoteKeyCombo(host.host_id, target.id, combo);
      } catch {
        const mod = isMacTarget ? 0x08 : 0x01;
        await remoteApi.sendRemoteHidKey(host.host_id, 0x19, true, mod, 0).catch(() => {});
        await remoteApi.sendRemoteHidKey(host.host_id, 0x19, false, mod, 0).catch(() => {});
      }
    },
    []
  );

  const handleDroppedNativePaths = useCallback(
    async (rawPaths: string[], dropNormPos?: { x: number; y: number } | null) => {
      const host = activeHostObjRef.current;
      const target = activeTargetObjRef.current;
      if (!host?.connected || !target || rawPaths.length === 0) return;
      try {
        const expanded = await remoteApi.expandLocalDropPaths(rawPaths);
        if (expanded.length === 0) return;
        const isAndroidTg =
          target.capabilities.node_kind === "android_device" ||
          Boolean(target.capabilities.android);
        const allApk = expanded.every((f) => !f.isDir && f.fileName.toLowerCase().endsWith(".apk"));
        if (isAndroidTg && allApk) {
          setPendingApkDropPrompt({
            files: expanded.map((f) => ({
              localPath: f.localPath,
              fileName: f.fileName,
              sizeBytes: f.sizeBytes,
            })),
          });
          return;
        }

        const isDesktopTg = Boolean(
          target.capabilities.desktop ||
            target.capabilities.node_kind === "windows_desktop" ||
            target.capabilities.node_kind === "mac_os_desktop" ||
            target.capabilities.node_kind === "linux_desktop"
        );
        if (isDesktopTg) {
          const dropPt = dropNormPos ?? lastDesktopPosRef.current;
          void remoteApi.sendRemotePointer(host.host_id, false, 0, dropPt.x, dropPt.y);
          const resolved = await remoteApi.resolveRemoteDropTarget(
            target.id,
            dropPt.x,
            dropPt.y,
            host.host_id
          );
          if (resolved.targetDir) {
            const { topLevelRemotePaths } = await uploadBatchToRemote(
              host,
              target,
              expanded,
              resolved.targetDir,
              true
            );
            if (topLevelRemotePaths.length > 0) {
              void remoteApi
                .stageRemoteClipboardFiles(target.id, topLevelRemotePaths, host.host_id)
                .catch(() => {});
            }
            showToast(
              tFuncRef.current("stage.dropToFolderDone", {
                count: rawPaths.length,
                dest: resolved.displayLabel || resolved.targetDir,
              })
            );
            return;
          }
          if (resolved.preferClipboardPaste) {
            const batchDir = `@downloads/KuKuClipboard/drop-${Date.now()}`;
            const { topLevelRemotePaths } = await uploadBatchToRemote(
              host,
              target,
              expanded,
              batchDir,
              false
            );
            if (topLevelRemotePaths.length > 0) {
              await remoteApi.stageRemoteClipboardFiles(
                target.id,
                topLevelRemotePaths,
                host.host_id
              );
              if (resolved.targetKind === "finder" || resolved.targetKind === "explorer") {
                await sendTargetPasteCombo(host, target);
                showToast(
                  tFuncRef.current("stage.dropToFolderDone", {
                    count: rawPaths.length,
                    dest: resolved.displayLabel || "Folder",
                  })
                );
              } else {
                showToast(
                  tFuncRef.current("stage.dropStagedForPaste", {
                    count: rawPaths.length,
                  })
                );
              }
              return;
            }
          }
          const { topLevelRemotePaths } = await uploadBatchToRemote(host, target, expanded);
          if (topLevelRemotePaths.length > 0) {
            void remoteApi
              .stageRemoteClipboardFiles(target.id, topLevelRemotePaths, host.host_id)
              .catch(() => {});
          }
          return;
        }

        await uploadBatchToRemote(host, target, expanded);
      } catch (err) {
        const msg = localizeRemoteError(err, tFuncRef.current);
        setStageTransferProgress({
          active: false,
          direction: "upload",
          doneCount: 0,
          totalCount: rawPaths.length,
          transferredBytes: 0,
          totalBytes: 0,
          activeFileName: "",
          error: msg,
        });
        scheduleTransferProgressDismiss();
        showToast(msg);
      }
    },
    [scheduleTransferProgressDismiss, sendTargetPasteCombo, showToast, uploadBatchToRemote]
  );

  const handleStageHtml5Drop = useCallback(
    async (files: File[]) => {
      const host = activeHostObjRef.current;
      const target = activeTargetObjRef.current;
      if (!host?.connected || !target || files.length === 0) return;
      const isAndroidTg =
        target.capabilities.node_kind === "android_device" ||
        Boolean(target.capabilities.android);
      const allApk = files.every((f) => f.name.toLowerCase().endsWith(".apk"));
      if (isAndroidTg && allApk) {
        setPendingApkDropPrompt({
          files: files.map((f) => ({
            localPath: "",
            fileName: f.name,
            sizeBytes: f.size,
          })),
          isWebFiles: files,
        });
        return;
      }
      try {
        const stagedItems: Array<{
          localPath: string;
          fileName: string;
          relativePath: string;
          sizeBytes: number;
        }> = [];
        for (const f of files) {
          const stagedPath = await remoteApi.stageLocalPackageFile(f);
          const rel =
            (f as File & { webkitRelativePath?: string }).webkitRelativePath || f.name;
          stagedItems.push({
            localPath: stagedPath,
            fileName: f.name,
            relativePath: rel,
            sizeBytes: f.size,
          });
        }
        await uploadBatchToRemote(host, target, stagedItems);
      } catch (err) {
        const msg = localizeRemoteError(err, tFuncRef.current);
        setStageTransferProgress({
          active: false,
          doneCount: 0,
          totalCount: files.length,
          transferredBytes: 0,
          totalBytes: 0,
          activeFileName: "",
          error: msg,
        });
        scheduleTransferProgressDismiss();
        showToast(msg);
      }
    },
    [scheduleTransferProgressDismiss, showToast, uploadBatchToRemote]
  );

  const handleResolveApkDropPrompt = useCallback(
    async (action: "install" | "share" | "cancel") => {
      const prompt = pendingApkDropPrompt;
      setPendingApkDropPrompt(null);
      if (!prompt || action === "cancel") return;
      const host = activeHostObjRef.current;
      const target = activeTargetObjRef.current;
      if (!host?.connected || !target) return;
      try {
        const resolvedFiles: Array<{
          localPath: string;
          fileName: string;
          relativePath: string;
          sizeBytes: number;
        }> = [];
        for (let i = 0; i < prompt.files.length; i += 1) {
          const item = prompt.files[i];
          let localPath = item.localPath;
          if (!localPath && prompt.isWebFiles?.[i]) {
            localPath = await remoteApi.stageLocalPackageFile(prompt.isWebFiles[i]);
          }
          if (localPath) {
            resolvedFiles.push({
              localPath,
              fileName: item.fileName,
              relativePath: item.fileName,
              sizeBytes: item.sizeBytes,
            });
          }
        }
        if (resolvedFiles.length === 0) return;
        if (action === "share") {
          await uploadBatchToRemote(host, target, resolvedFiles, "/sdcard/Download/KukuShare");
          return;
        }
        const totalBytes = resolvedFiles.reduce((acc, it) => acc + it.sizeBytes, 0);
        let transferredBytes = 0;
        for (let i = 0; i < resolvedFiles.length; i += 1) {
          const item = resolvedFiles[i];
          setStageTransferProgress({
            active: true,
            doneCount: i,
            totalCount: resolvedFiles.length,
            transferredBytes,
            totalBytes,
            activeFileName: item.fileName,
            error: null,
          });
          await remoteApi.installLocalPackageToRemote(host.host_id, target.id, item.localPath, true);
          transferredBytes += item.sizeBytes;
        }
        setStageTransferProgress({
          active: false,
          doneCount: resolvedFiles.length,
          totalCount: resolvedFiles.length,
          transferredBytes: totalBytes,
          totalBytes,
          activeFileName: "",
          error: null,
        });
        scheduleTransferProgressDismiss();
      } catch (err) {
        const msg = localizeRemoteError(err, tFuncRef.current);
        showToast(msg);
      }
    },
    [pendingApkDropPrompt, scheduleTransferProgressDismiss, showToast, uploadBatchToRemote]
  );

  const computeLocalClipFingerprint = useCallback(
    (
      hostId: string,
      bundle: {
        kind: "files" | "text" | "empty";
        text: string;
        files: Array<{ localPath: string; sizeBytes: number; isDir: boolean }>;
        seq: number;
      }
    ): string => {
      if (bundle.kind === "files" && bundle.files.length > 0) {
        const filesKey = bundle.files
          .map((f) => `${f.localPath}:${f.sizeBytes}:${f.isDir ? 1 : 0}`)
          .join("|");
        return `files::${hostId}::${bundle.seq}::${filesKey}`;
      }
      if (bundle.kind === "text" && bundle.text) {
        const txt = bundle.text;
        let h = 2166136261 >>> 0;
        const step = Math.max(1, Math.floor(txt.length / 256));
        for (let i = 0; i < txt.length; i += step) {
          h ^= txt.charCodeAt(i);
          h = Math.imul(h, 16777619) >>> 0;
        }
        return `text::${hostId}::${txt.length}::${h}`;
      }
      return "";
    },
    []
  );

  const preSyncLocalClipboardForContextMenu = useCallback(
    async (hostArg?: ConnectedHostView | null, targetArg?: RemoteTargetSummary | null) => {
      if (!autoClipboardRef.current || viewOnlyModeRef.current) return;
      const host = hostArg ?? activeHostObjRef.current;
      const target = targetArg ?? activeTargetObjRef.current;
      if (!host?.connected || !target) return;
      const isDesktopTg = Boolean(
        target.capabilities.desktop ||
          target.capabilities.node_kind === "windows_desktop" ||
          target.capabilities.node_kind === "mac_os_desktop" ||
          target.capabilities.node_kind === "linux_desktop"
      );
      if (!isDesktopTg) return;
      if (pasteSyncInFlightRef.current || preSyncClipInFlightRef.current) return;

      const MAX_CONTEXT_MENU_CLIPBOARD_BYTES = 50 * 1024 * 1024; // 50 MiB
      preSyncClipInFlightRef.current = true;
      try {
        const bundle = await remoteApi.readLocalClipboardBundle(true);
        if (bundle.kind === "empty") return;
        if (
          remoteClipboardOwnedRef.current &&
          bundle.seq > 0 &&
          bundle.seq === lastLocalSeqAtRemoteCopyRef.current
        ) {
          return;
        }
        const fp = computeLocalClipFingerprint(host.host_id, bundle);
        if (!fp || fp === lastPreSyncedClipFingerprintRef.current) {
          return;
        }
        if (
          bundle.kind === "text" &&
          bundle.text &&
          bundle.text === lastLocalClipboardTextRef.current &&
          remoteClipboardOwnedRef.current
        ) {
          lastPreSyncedClipFingerprintRef.current = fp;
          return;
        }

        if (bundle.kind === "text" && bundle.text) {
          const textBytes = new TextEncoder().encode(bundle.text).byteLength;
          if (textBytes <= MAX_CONTEXT_MENU_CLIPBOARD_BYTES) {
            lastPreSyncedClipFingerprintRef.current = fp;
            lastLocalClipboardTextRef.current = bundle.text;
            if (bundle.seq > 0) {
              lastSyncedLocalClipSeqRef.current = bundle.seq;
            }
            remoteClipboardOwnedRef.current = false;
            await remoteApi.setRemoteClipboard(host.host_id, target.id, bundle.text);
          }
        }
      } catch {
        // Non-blocking pre-sync: never interrupt user focus or right-click interaction
      } finally {
        preSyncClipInFlightRef.current = false;
      }
    },
    [computeLocalClipFingerprint]
  );

  const reconcileSmartClipboard = useCallback(
    async (hostArg?: ConnectedHostView | null, targetArg?: RemoteTargetSummary | null) => {
      if (!autoClipboardRef.current) return;
      const host = hostArg ?? activeHostObjRef.current;
      const target = targetArg ?? activeTargetObjRef.current;
      if (!host?.connected || !target) return;
      if (target.capabilities?.transfer?.clipboard_sync === false) return;
      if (
        pasteSyncInFlightRef.current ||
        preSyncClipInFlightRef.current ||
        smartReconcileInFlightRef.current
      ) {
        return;
      }

      const isDesktopTg = Boolean(
        target.capabilities.desktop ||
          target.capabilities.node_kind === "windows_desktop" ||
          target.capabilities.node_kind === "mac_os_desktop" ||
          target.capabilities.node_kind === "linux_desktop"
      );
      const supportsFileClipboard = isDesktopTg && !isMobileClient();
      const MAX_SMART_TEXT_BYTES = 4 * 1024 * 1024; // 4 MiB

      smartReconcileInFlightRef.current = true;
      try {
        const [localRes, remoteRes] = await Promise.allSettled([
          remoteApi.readLocalClipboardBundle(true),
          remoteApi.getRemoteClipboardBundle(target.id, host.host_id),
        ]);
        if (activeHostIdRef.current && activeHostIdRef.current !== host.host_id) {
          return;
        }
        const local =
          localRes.status === "fulfilled"
            ? localRes.value
            : { kind: "empty" as const, text: "", files: [], seq: 0 };
        const remote =
          remoteRes.status === "fulfilled"
            ? remoteRes.value
            : { kind: "empty", text: "", files: [], seq: 0 };

        const nowMs = Date.now();
        let inferredLocalAgeMs: number | null = null;
        const blurSnap = lastStageBlurSnapshotRef.current;
        if (blurSnap && (!local.updatedAtMs || local.updatedAtMs <= 0)) {
          const curLocalSig = computeClipboardContentSignature(local);
          if (curLocalSig !== "empty" && curLocalSig !== blurSnap.localSig) {
            inferredLocalAgeMs = Math.max(0, nowMs - blurSnap.blurredAtMs);
          }
        }

        const decision = evaluateSmartClipboardEntrySync({
          enabled: autoClipboardRef.current,
          windowMinutes: stageShortcutPrefsRef.current.smartClipboardWindowMinutes,
          viewOnly: viewOnlyModeRef.current,
          supportsFileClipboard,
          local,
          remote,
          nowMs,
          inferredLocalAgeMs,
          lastReconciledSignature: lastSmartReconciledSigRef.current,
        });

        if (decision.action === "none") {
          if (decision.reason === "already_equal" && decision.signature) {
            lastSmartReconciledSigRef.current = decision.signature;
            if (local.kind === "text" && local.text) {
              lastLocalClipboardTextRef.current = local.text;
            }
            if (local.seq > 0) {
              lastSyncedLocalClipSeqRef.current = local.seq;
            }
            if (remote.seq > 0) {
              lastSyncedRemoteClipSeqRef.current = remote.seq;
            }
          }
          return;
        }

        if (decision.action === "push_local_text") {
          const textBytes = new TextEncoder().encode(decision.text).byteLength;
          if (textBytes > MAX_SMART_TEXT_BYTES) {
            return;
          }
          const fp = computeLocalClipFingerprint(host.host_id, local);
          if (fp) {
            lastPreSyncedClipFingerprintRef.current = fp;
          }
          lastSmartReconciledSigRef.current = decision.signature;
          lastLocalClipboardTextRef.current = decision.text;
          if (local.seq > 0) {
            lastSyncedLocalClipSeqRef.current = local.seq;
          }
          remoteClipboardOwnedRef.current = false;
          setPendingLocalClipboardBanner(null);
          await remoteApi.setRemoteClipboard(host.host_id, target.id, decision.text);
          const ageLabel = formatClipboardRelativeAge(decision.ageMs, tFuncRef.current);
          showToast(
            ageLabel
              ? tFuncRef.current("stage.smartClipPushedEntryAgeToast", { age: ageLabel })
              : tFuncRef.current("stage.smartClipPushedEntryToast")
          );
          return;
        }

        if (decision.action === "pull_remote_text") {
          lastSmartReconciledSigRef.current = decision.signature;
          lastLocalClipboardTextRef.current = decision.text;
          if (remote.seq > 0) {
            lastSyncedRemoteClipSeqRef.current = remote.seq;
          }
          remoteClipboardOwnedRef.current = true;
          setPendingRemoteClipboardBanner(null);
          const ok = await copyTextSafe(decision.text);
          if (ok) {
            void remoteApi
              .readLocalClipboardBundle(false)
              .then((b) => {
                if (b.seq > 0) {
                  lastLocalSeqAtRemoteCopyRef.current = b.seq;
                  lastSyncedLocalClipSeqRef.current = b.seq;
                }
              })
              .catch(() => {});
            const ageLabel = formatClipboardRelativeAge(decision.ageMs, tFuncRef.current);
            showToast(
              ageLabel
                ? tFuncRef.current("stage.smartClipPulledEntryAgeToast", { age: ageLabel })
                : tFuncRef.current("stage.smartClipPulledEntryToast")
            );
          }
          return;
        }

        if (decision.action === "prompt_local_files") {
          lastSmartReconciledSigRef.current = decision.signature;
          if (stageShortcutPrefsRef.current.clipboardFilePromptEnabled === false) {
            return;
          }
          const ageLabel =
            formatClipboardRelativeAge(decision.ageMs, tFuncRef.current) || undefined;
          setPendingRemoteClipboardBanner(null);
          setPendingLocalClipboardBanner({
            files: decision.files,
            totalBytes: decision.totalBytes,
            targetId: target.id,
            hostId: host.host_id,
            seq: local.seq,
            fingerprint: computeLocalClipFingerprint(host.host_id, local),
            ageLabel,
          });
          return;
        }

        if (decision.action === "prompt_remote_files") {
          lastSmartReconciledSigRef.current = decision.signature;
          if (remote.seq > 0) {
            lastSyncedRemoteClipSeqRef.current = remote.seq;
          }
          if (stageShortcutPrefsRef.current.clipboardFilePromptEnabled === false) {
            return;
          }
          const ageLabel =
            formatClipboardRelativeAge(decision.ageMs, tFuncRef.current) || undefined;
          setPendingLocalClipboardBanner(null);
          setPendingRemoteClipboardBanner({
            files: decision.files,
            totalBytes: decision.totalBytes,
            targetId: target.id,
            hostId: host.host_id,
            ageLabel,
          });
        }
      } catch {
        // Non-blocking Smart Clipboard reconciliation
      } finally {
        smartReconcileInFlightRef.current = false;
      }
    },
    [computeLocalClipFingerprint, showToast]
  );

  const syncLocalClipboardBeforePaste = useCallback(
    async (
      host: ConnectedHostView,
      target: RemoteTargetSummary,
      _rawModifiers: number,
      sendPasteChord: boolean
    ) => {
      if (pasteSyncInFlightRef.current) return;
      pasteSyncInFlightRef.current = true;
      setPendingLocalClipboardBanner(null);
      let syncedFileCount = 0;
      const isDesktopTg = Boolean(
        target.capabilities.desktop ||
          target.capabilities.node_kind === "windows_desktop" ||
          target.capabilities.node_kind === "mac_os_desktop" ||
          target.capabilities.node_kind === "linux_desktop"
      );
      try {
        if (target.capabilities?.transfer?.clipboard_sync !== false) {
          const bundle = await remoteApi.readLocalClipboardBundle(true);
          const fp = computeLocalClipFingerprint(host.host_id, bundle);
          const alreadyPreSynced = Boolean(fp && fp === lastPreSyncedClipFingerprintRef.current);
          const hasFreshLocalCopy =
            !alreadyPreSynced &&
            (bundle.seq > 0
              ? bundle.seq !== lastSyncedLocalClipSeqRef.current &&
                !(
                  remoteClipboardOwnedRef.current &&
                  bundle.seq === lastLocalSeqAtRemoteCopyRef.current
                )
              : bundle.kind === "text" &&
                Boolean(bundle.text) &&
                bundle.text !== lastLocalClipboardTextRef.current);

          if (isDesktopTg && hasFreshLocalCopy && bundle.kind === "files" && bundle.files.length > 0) {
            const rawLocalPaths = bundle.files.map((f) => f.localPath).filter(Boolean);
            const expanded = await remoteApi.expandLocalDropPaths(rawLocalPaths);
            if (expanded.length > 0) {
              const batchDir = `@downloads/KuKuClipboard/batch-${bundle.seq || Date.now()}`;
              const { topLevelRemotePaths } = await uploadBatchToRemote(
                host,
                target,
                expanded,
                batchDir,
                true
              );
              if (topLevelRemotePaths.length > 0) {
                await remoteApi.stageRemoteClipboardFiles(
                  target.id,
                  topLevelRemotePaths,
                  host.host_id
                );
                if (fp) lastPreSyncedClipFingerprintRef.current = fp;
                lastSyncedLocalClipSeqRef.current = bundle.seq;
                remoteClipboardOwnedRef.current = false;
                syncedFileCount = topLevelRemotePaths.length;
              }
            }
          } else if (
            hasFreshLocalCopy &&
            bundle.kind === "text" &&
            bundle.text &&
            bundle.text !== lastLocalClipboardTextRef.current
          ) {
            if (fp) lastPreSyncedClipFingerprintRef.current = fp;
            lastLocalClipboardTextRef.current = bundle.text;
            if (bundle.seq > 0) {
              lastSyncedLocalClipSeqRef.current = bundle.seq;
            }
            remoteClipboardOwnedRef.current = false;
            await remoteApi.setRemoteClipboard(host.host_id, target.id, bundle.text);
          }
        }
      } catch {
        // Proceed with remote paste chord even if local bundle read fails
      } finally {
        pasteSyncInFlightRef.current = false;
      }
      if (sendPasteChord) {
        await sendTargetPasteCombo(host, target);
        if (syncedFileCount > 0) {
          showToast(tFuncRef.current("stage.shortcutCopiedToRemoteToast", { count: syncedFileCount }));
        }
      }
    },
    [computeLocalClipFingerprint, sendTargetPasteCombo, showToast, uploadBatchToRemote]
  );

  const triggerRemoteClipboardPollAfterCopy = useCallback(
    (host: ConnectedHostView, target: RemoteTargetSummary) => {
      if (target.capabilities?.transfer?.clipboard_sync === false) return;
      const pollOnce = async (isRetry: boolean) => {
        try {
          if (activeHostIdRef.current !== host.host_id) return;
          const rb = await remoteApi.getRemoteClipboardBundle(target.id, host.host_id);
          if (rb.seq > 0 && rb.seq <= lastSyncedRemoteClipSeqRef.current) {
            if (!isRetry) {
              window.setTimeout(() => void pollOnce(true), 360);
            }
            return;
          }
          if (rb.seq > 0) {
            lastSyncedRemoteClipSeqRef.current = rb.seq;
          }
          if (rb.files.length > 0) {
            remoteClipboardOwnedRef.current = true;
            const totalBytes = rb.files.reduce((acc, f) => acc + Math.max(0, f.sizeBytes), 0);
            if (!isMobileClient() && totalBytes <= 100 * 1024 * 1024) {
              const res = await remoteApi.syncRemoteClipboardFilesToLocal(
                target.id,
                rb.files.map((f) => f.remotePath),
                host.host_id
              );
              if (res.seq > 0) {
                lastSyncedLocalClipSeqRef.current = res.seq;
                lastLocalSeqAtRemoteCopyRef.current = res.seq;
              }
              const cnt = res.stagedPaths.length || rb.files.length;
              showToast(tFuncRef.current("stage.remoteClipboardAutoCopied", { count: cnt }));
            } else if (stageShortcutPrefsRef.current.clipboardFilePromptEnabled !== false) {
              setPendingRemoteClipboardBanner({
                files: rb.files,
                totalBytes,
                targetId: target.id,
                hostId: host.host_id,
              });
            }
          } else if (rb.text && autoClipboardRef.current) {
            remoteClipboardOwnedRef.current = true;
            lastLocalClipboardTextRef.current = rb.text;
            await copyTextSafe(rb.text);
            void remoteApi
              .readLocalClipboardBundle(false)
              .then((b) => {
                if (b.seq > 0) {
                  lastLocalSeqAtRemoteCopyRef.current = b.seq;
                  lastSyncedLocalClipSeqRef.current = b.seq;
                }
              })
              .catch(() => {});
          }
        } catch {
          // ignore transient clipboard poll error
        }
      };
      window.setTimeout(() => void pollOnce(false), 160);
    },
    [showToast]
  );

  const completeRemoteFileDragToLocal = useCallback(
    async (
      host: ConnectedHostView,
      target: RemoteTargetSummary,
      draggedFiles: RemoteClipboardFileItem[]
    ) => {
      if (draggedFiles.length === 0) return;
      if (stageTransferHideTimerRef.current) {
        window.clearTimeout(stageTransferHideTimerRef.current);
        stageTransferHideTimerRef.current = null;
      }
      const totalBytesHint = draggedFiles.reduce((acc, f) => acc + Math.max(0, f.sizeBytes), 0);
      setStageTransferProgress({
        active: true,
        direction: "download",
        doneCount: 0,
        totalCount: draggedFiles.length,
        transferredBytes: 0,
        totalBytes: totalBytesHint,
        activeFileName: draggedFiles[0]?.name ?? "",
        error: null,
      });
      try {
        const res = await remoteApi.pullRemoteDragFilesToLocal(
          target.id,
          draggedFiles.map((f) => f.remotePath),
          undefined,
          host.host_id
        );
        if (res.seq > 0) {
          lastSyncedLocalClipSeqRef.current = res.seq;
          lastLocalSeqAtRemoteCopyRef.current = res.seq;
        }
        const count = res.stagedPaths.length || draggedFiles.length;
        setStageTransferProgress({
          active: false,
          direction: "download",
          doneCount: count,
          totalCount: count,
          transferredBytes: res.totalBytes || totalBytesHint,
          totalBytes: res.totalBytes || totalBytesHint,
          activeFileName: "",
          stagedLocalPaths: res.stagedPaths,
          error: null,
        });
        stageTransferHideTimerRef.current = window.setTimeout(() => {
          stageTransferHideTimerRef.current = null;
          setStageTransferProgress((prev) => (prev && !prev.active ? null : prev));
        }, 12000);
        showToast(tFuncRef.current("stage.receivingFilesDone", { total: count }));
      } catch (err) {
        const msg = localizeRemoteError(err, tFuncRef.current);
        setStageTransferProgress({
          active: false,
          direction: "download",
          doneCount: 0,
          totalCount: draggedFiles.length,
          transferredBytes: 0,
          totalBytes: totalBytesHint,
          activeFileName: "",
          error: msg,
        });
        scheduleTransferProgressDismiss();
        showToast(msg);
      }
    },
    [scheduleTransferProgressDismiss, showToast]
  );

  const handleConfirmSyncRemoteClipboard = useCallback(async () => {
    const banner = pendingRemoteClipboardBanner;
    if (!banner) return;
    setPendingRemoteClipboardBanner(null);
    try {
      const paths = banner.files.map((f) => f.remotePath).filter(Boolean);
      const res = await remoteApi.syncRemoteClipboardFilesToLocal(
        banner.targetId,
        paths,
        banner.hostId ?? activeHostIdRef.current
      );
      remoteClipboardOwnedRef.current = true;
      if (res.seq > 0) {
        lastSyncedLocalClipSeqRef.current = res.seq;
        lastLocalSeqAtRemoteCopyRef.current = res.seq;
      }
      const count = res.stagedPaths.length || paths.length;
      showToast(tFuncRef.current("stage.remoteClipboardAutoCopied", { count }));
    } catch (err) {
      showToast(localizeRemoteError(err, tFuncRef.current));
    }
  }, [pendingRemoteClipboardBanner, showToast]);

  const handleConfirmSyncLocalClipboard = useCallback(async () => {
    const banner = pendingLocalClipboardBanner;
    const host = activeHostObjRef.current;
    const target = activeTargetObjRef.current;
    if (!banner || !host?.connected || !target) return;
    setPendingLocalClipboardBanner(null);
    try {
      const rawPaths = banner.files.map((f) => f.localPath).filter(Boolean);
      if (rawPaths.length === 0) return;
      const expanded = await remoteApi.expandLocalDropPaths(rawPaths);
      if (expanded.length === 0) return;
      const batchDir = `@downloads/KuKuClipboard/smart-${banner.seq || Date.now()}`;
      const { topLevelRemotePaths } = await uploadBatchToRemote(
        host,
        target,
        expanded,
        batchDir,
        true
      );
      if (topLevelRemotePaths.length > 0) {
        await remoteApi.stageRemoteClipboardFiles(
          target.id,
          topLevelRemotePaths,
          host.host_id
        );
        if (banner.fingerprint) {
          lastPreSyncedClipFingerprintRef.current = banner.fingerprint;
        }
        if (banner.seq && banner.seq > 0) {
          lastSyncedLocalClipSeqRef.current = banner.seq;
        }
        remoteClipboardOwnedRef.current = false;
        showToast(
          tFuncRef.current("stage.localClipboardAutoStaged", {
            count: topLevelRemotePaths.length,
          })
        );
      }
    } catch (err) {
      showToast(localizeRemoteError(err, tFuncRef.current));
    }
  }, [pendingLocalClipboardBanner, showToast, uploadBatchToRemote]);

  const handleDisableClipboardFilePrompts = useCallback(() => {
    const nextPrefs = saveStageShortcutPreferences({ clipboardFilePromptEnabled: false });
    stageShortcutPrefsRef.current = nextPrefs;
    setStageShortcutPrefs(nextPrefs);
    setPendingRemoteClipboardBanner(null);
    setPendingLocalClipboardBanner(null);
    showToast(tFuncRef.current("stage.clipboardFilePromptDisabledToast"));
  }, [showToast]);

  tFuncRef.current = t;
  const activeH264DecoderRef = useRef<HardwareH264StreamDecoder | null>(null);
  const preserveCanvasPixelsOnDisposeRef = useRef<boolean>(false);

  const applyRemoteHostUpdateStatus = useCallback(
    (status: RemoteHostUpdateStatus) => {
      if (!status || !status.host_id) return;
      setRemoteHostUpdateStatusByHost((prev) => ({
        ...prev,
        [status.host_id]: status,
      }));
      if (status.update_mode === "ui_hot" && status.host_id === activeHostIdRef.current) {
        const ver = (status.latest_version || status.current_version || "").replace(/^v/i, "");
        if (isRemoteHostOtaActive(status)) {
          if (hostUiHotPillTimerRef.current) {
            window.clearTimeout(hostUiHotPillTimerRef.current);
            hostUiHotPillTimerRef.current = 0;
          }
          setHostUiHotPill({ hostId: status.host_id, version: ver, done: false });
        } else if (isRemoteHostOtaDone(status)) {
          if (hostUiHotPillTimerRef.current) {
            window.clearTimeout(hostUiHotPillTimerRef.current);
          }
          setHostUiHotPill({ hostId: status.host_id, version: ver, done: true });
          hostUiHotPillTimerRef.current = window.setTimeout(() => {
            hostUiHotPillTimerRef.current = 0;
            setHostUiHotPill((cur) => (cur?.hostId === status.host_id ? null : cur));
          }, 3500);
        } else if (isRemoteHostOtaError(status)) {
          if (hostUiHotPillTimerRef.current) {
            window.clearTimeout(hostUiHotPillTimerRef.current);
            hostUiHotPillTimerRef.current = 0;
          }
          setHostUiHotPill((cur) => (cur?.hostId === status.host_id ? null : cur));
        }
      }
    },
    []
  );

  // Listen to Seamless In-Session Host Update events (`remote-host-updating-handoff` & `remote-host-update-status`)
  useEffect(() => {
    let cancelled = false;
    let unlistenHandoff: (() => void) | undefined;
    let unlistenStatus: (() => void) | undefined;
    let unlistenTransport: (() => void) | undefined;

    void listen<RemoteHostUpdatingHandoffEvent>("remote-host-updating-handoff", (ev) => {
      if (cancelled || !ev.payload?.host_id) return;
      const p = ev.payload;
      const targetHid =
        activeHostIdRef.current ?? retainedStageLatestRef.current?.host.host_id ?? null;
      if (!targetHid || p.host_id !== targetHid) return;
      if (manualDisconnectIdsRef.current.has(p.host_id)) return;

      setStageReconnectStatus(null);
      setPinPrompt(null);
      setHostKeyChangedPrompt(null);
      setStreamStale(false);
      pendingReconnectRef.current.delete(p.host_id);
      setHasPendingReconnect(pendingReconnectRef.current.size > 0);

      const nextHold = {
        hostId: p.host_id,
        newVersion: p.new_version || "",
        estimatedHandoffMs: p.estimated_handoff_ms || 1500,
        handoffToken: p.handoff_token || "",
        preferredEndpoints: Array.isArray(p.preferred_endpoints) ? p.preferred_endpoints : [],
        monitorId: p.monitor_id || "",
        expiresAt: Date.now() + 15_000,
        reconnected: false,
      };
      handoffHoldRef.current = nextHold;
      setHandoffHoldState(nextHold);
    })
      .then((fn) => {
        if (cancelled) {
          fn();
        } else {
          unlistenHandoff = fn;
        }
      })
      .catch(() => {});

    void listen<RemoteHostUpdateStatus>("remote-host-update-status", (ev) => {
      if (cancelled || !ev.payload) return;
      applyRemoteHostUpdateStatus(ev.payload);
    })
      .then((fn) => {
        if (cancelled) {
          fn();
        } else {
          unlistenStatus = fn;
        }
      })
      .catch(() => {});

    void listen<{ host_id?: string }>("remote-hosts-transport-updated", () => {
      if (cancelled) return;
      void refreshHosts();
    })
      .then((fn) => {
        if (cancelled) {
          fn();
        } else {
          unlistenTransport = fn;
        }
      })
      .catch(() => {});

    return () => {
      cancelled = true;
      unlistenHandoff?.();
      unlistenStatus?.();
      unlistenTransport?.();
      if (hostUiHotPillTimerRef.current) {
        window.clearTimeout(hostUiHotPillTimerRef.current);
        hostUiHotPillTimerRef.current = 0;
      }
    };
  }, [applyRemoteHostUpdateStatus, refreshHosts]);

  // 15s Grace Window Expiration & Fallback to `stageReconnectStatus`
  useEffect(() => {
    if (!handoffHoldState) return;
    const remainingMs = Math.max(0, handoffHoldState.expiresAt - Date.now());
    const timer = window.setTimeout(() => {
      handoffHoldRef.current = null;
      setHandoffHoldState(null);
      if (
        stageContextActiveRef.current &&
        retainedStageLatestRef.current &&
        !liveActiveHostRef.current?.connected
      ) {
        setStageReconnectTrigger((n) => n + 1);
      }
    }, remainingMs);
    return () => window.clearTimeout(timer);
  }, [handoffHoldState]);

  // Fast Exponential Backoff Reconnect Loop (`80ms -> 150ms -> 250ms -> 400ms`) during Handoff Hold
  useEffect(() => {
    if (!handoffHoldState || handoffHoldState.reconnected) return;
    const handoff = handoffHoldState;
    let cancelled = false;
    const delays = [80, 150, 250, 400];

    const runHandoffReconnect = async () => {
      let attempt = 0;
      while (
        !cancelled &&
        Date.now() < handoff.expiresAt &&
        !manualDisconnectIdsRef.current.has(handoff.hostId)
      ) {
        const waitMs = delays[Math.min(attempt, delays.length - 1)];
        attempt += 1;
        await new Promise((r) => window.setTimeout(r, waitMs));
        if (cancelled || Date.now() >= handoff.expiresAt) return;

        const snap = retainedStageLatestRef.current;
        const savedPin =
          (snap?.host.addr ? savedAddrPinsRef.current.get(snap.host.addr) : null) ??
          (pinInputLatestRef.current.trim() ? pinInputLatestRef.current.trim() : null);

        try {
          const reconnectedView = await remoteApi.handoffReconnectHost({
            hostId: handoff.hostId,
            preferredEndpoints: handoff.preferredEndpoints,
            handoffToken: handoff.handoffToken,
            hostName: snap?.host.host_name ?? null,
            platform: snap?.host.host_platform ?? null,
            pin: savedPin,
          });
          if (cancelled) return;
          if (reconnectedView && reconnectedView.connected) {
            setHandoffHoldState((prev) =>
              prev && prev.hostId === handoff.hostId ? { ...prev, reconnected: true } : prev
            );
            if (handoffHoldRef.current?.hostId === handoff.hostId) {
              handoffHoldRef.current = { ...handoffHoldRef.current, reconnected: true };
            }
            setHosts((prev) => {
              const idx = prev.findIndex((h) => h.host_id === reconnectedView.host_id);
              if (idx >= 0) {
                const next = [...prev];
                next[idx] = reconnectedView;
                return next;
              }
              return [...prev, reconnectedView];
            });
            setSelectedHostId(reconnectedView.host_id);
            const nextTarget =
              (handoff.monitorId
                ? reconnectedView.targets.find((tg) => tg.id === handoff.monitorId)
                : undefined) ??
              (snap?.target.id
                ? reconnectedView.targets.find((tg) => tg.id === snap.target.id)
                : undefined) ??
              reconnectedView.targets[0];
            if (nextTarget) {
              setSelectedTargetId(nextTarget.id);
            }
            setStageReconnectStatus(null);
            setStreamStale(false);
            lastSeqRef.current = 0;
            activeH264DecoderRef.current?.resetForResubscribe();

            if (nextTarget) {
              const qCfg = latestQualityConfigRef.current;
              const reqFps = Math.max(
                15,
                qCfg.targetStreamFps || nextTarget.refresh_rate || 60
              );
              const isAndroidOrWin =
                typeof navigator !== "undefined" &&
                /(?:Android|Windows)/i.test(navigator.userAgent);
              const preferH264 = Boolean(
                h264CodecRef.current && !h264RuntimeFailedRef.current
              );
              const preferHevc = Boolean(
                !isAndroidOrWin &&
                  preferH264 &&
                  h264CodecRef.current?.hevcCodec &&
                  !hevcRuntimeFailedRef.current
              );
              subscribedHostInWindowRef.current = reconnectedView.host_id;
              void remoteApi
                .subscribeRemoteStream(
                  reconnectedView.host_id,
                  nextTarget.id,
                  reqFps,
                  preferH264,
                  preferHevc
                )
                .then(() => {
                  if (cancelled) return;
                  const { wirePreset, maxHeightPx } = resolveStreamQualityWire(
                    qCfg.qualityPreset,
                    {
                      ...latestQualityWireOptionsRef.current,
                      targetWidthPx: nextTarget.resolution[0] || 0,
                      targetHeightPx: nextTarget.resolution[1] || 0,
                    }
                  );
                  void remoteApi
                    .setRemoteStreamQuality(
                      reconnectedView.host_id,
                      nextTarget.id,
                      wirePreset,
                      reqFps,
                      maxHeightPx,
                      qCfg.customBitrateMbps != null
                        ? Math.round(qCfg.customBitrateMbps * 1000)
                        : null,
                      qCfg.userStreamFps == null
                    )
                    .catch(() => {});
                  if (relativeMouseLockedRef.current) {
                    void remoteApi
                      .setRemoteCursorCapture(reconnectedView.host_id, nextTarget.id, true)
                      .catch(() => {});
                  }
                  void remoteApi.requestRemoteKeyframe(reconnectedView.host_id).catch(() => {});
                })
                .catch(() => {});
            }

            setStreamReconnectNonce((n) => n + 1);
            void refreshHosts();
            return;
          }
        } catch (err) {
          if (
            /kicked_by_host_user|agent_shield_paused|manual_rejected|MANUAL_APPROVAL_REJECTED|HOST_UNCONFIGURED_SECURITY|remote_control_disabled/i.test(
              String(err)
            )
          ) {
            if (!cancelled) {
              handoffHoldRef.current = null;
              setHandoffHoldState(null);
            }
            return;
          }
        }
      }
    };

    void runHandoffReconnect();
    return () => {
      cancelled = true;
    };
  }, [handoffHoldState?.hostId, handoffHoldState?.handoffToken, handoffHoldState?.reconnected, refreshHosts]);

  // L3 keyboard-to-multitouch real-time dispatcher when a KeymapProfile HUD is activated.
  useEffect(() => {
    if (!activeKeymap || !activeHostId || !activeTargetId) return;
    const held = heldKeysRef.current;

    const dispatchJoystickVector = () => {
      const hostNow = activeHostObjRef.current;
      const targetNow = activeTargetObjRef.current;
      if (!hostNow || !targetNow) return;
      const joy = activeKeymap.bindings.find((b) => b.action.kind === "joystick")?.action;
      if (!joy || joy.kind !== "joystick") return;
      const dx = (held.has("KeyD") ? 1 : 0) - (held.has("KeyA") ? 1 : 0);
      const dy = (held.has("KeyS") ? 1 : 0) - (held.has("KeyW") ? 1 : 0);
      void remoteApi.sendRemoteDomainEvent(hostNow.host_id, targetNow.id, {
        ...joy,
        dx,
        dy,
      });
    };

    const isWasd = (code: string) =>
      code === "KeyW" || code === "KeyA" || code === "KeyS" || code === "KeyD";

    const handleKeyDown = (e: KeyboardEvent) => {
      const hostNow = activeHostObjRef.current;
      const targetNow = activeTargetObjRef.current;
      if (!hostNow || !targetNow) return;
      const targetEl = e.target as HTMLElement | null;
      const tag = targetEl?.tagName?.toLowerCase();
      if (
        tag === "input" ||
        tag === "textarea" ||
        tag === "select" ||
        Boolean(targetEl?.isContentEditable) ||
        e.repeat
      ) {
        return;
      }
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      if (!viewOnlyModeRef.current) {
        lastStageUserInputAtRef.current = performance.now();
      }
      held.add(e.code);
      if (isWasd(e.code)) {
        e.preventDefault();
        dispatchJoystickVector();
        return;
      }
      for (const b of activeKeymap.bindings) {
        if (b.trigger === e.code) {
          e.preventDefault();
          const act: InputDomainEvent =
            b.action.kind === "tap"
              ? { ...b.action, pressed: true }
              : b.action.kind === "aimed_skill"
              ? { ...b.action, active: true }
              : b.action;
          void remoteApi.sendRemoteDomainEvent(hostNow.host_id, targetNow.id, act);
        }
      }
    };

    const handleKeyUp = (e: KeyboardEvent) => {
      if (!held.has(e.code)) return;
      e.preventDefault();
      held.delete(e.code);
      const hostNow = activeHostObjRef.current;
      const targetNow = activeTargetObjRef.current;
      if (!hostNow || !targetNow) return;
      if (isWasd(e.code)) {
        dispatchJoystickVector();
        return;
      }
      for (const b of activeKeymap.bindings) {
        if (b.trigger === e.code) {
          if (b.action.kind === "tap") {
            void remoteApi.sendRemoteDomainEvent(hostNow.host_id, targetNow.id, {
              ...b.action,
              pressed: false,
            });
          } else if (b.action.kind === "rapid_tap") {
            void remoteApi.sendRemoteDomainEvent(hostNow.host_id, targetNow.id, {
              kind: "tap",
              slot: b.action.slot,
              x_norm: b.action.x_norm,
              y_norm: b.action.y_norm,
              pressed: false,
            });
          } else if (b.action.kind === "auto_click") {
            void remoteApi.sendRemoteDomainEvent(hostNow.host_id, targetNow.id, {
              kind: "tap",
              slot: b.action.slot,
              x_norm: b.action.x_norm,
              y_norm: b.action.y_norm,
              pressed: false,
            });
          } else if (b.action.kind === "aimed_skill") {
            void remoteApi.sendRemoteDomainEvent(hostNow.host_id, targetNow.id, {
              ...b.action,
              active: false,
            });
          }
        }
      }
    };

    window.addEventListener("keydown", handleKeyDown);
    window.addEventListener("keyup", handleKeyUp);
    return () => {
      held.clear();
      window.removeEventListener("keydown", handleKeyDown);
      window.removeEventListener("keyup", handleKeyUp);
    };
  }, [activeKeymap, activeHostId, activeTargetId]);

  const activeIsDesktop = Boolean(
    activeTarget &&
      (activeTarget.capabilities.desktop ||
        activeTarget.capabilities.node_kind === "windows_desktop" ||
        activeTarget.capabilities.node_kind === "mac_os_desktop" ||
        activeTarget.capabilities.node_kind === "linux_desktop")
  );

  const exitRelativeMouseLock = useCallback(
    (hostIdOverride?: string | null, targetIdOverride?: string | null) => {
      const wasLocked =
        relativeMouseLockedRef.current ||
        nativePointerLockActiveRef.current ||
        (typeof document !== "undefined" && document.pointerLockElement != null);
      intentionalUnlockRef.current = true;
      window.setTimeout(() => {
        intentionalUnlockRef.current = false;
      }, 80);
      relativeMouseLockedRef.current = false;
      nativePointerLockActiveRef.current = false;
      hadDomPointerLockRef.current = false;
      pendingNativeWarpRef.current = null;
      setRelativeMouseLocked(false);
      relRemainderRef.current = { x: 0, y: 0 };
      edgeCompRemainderRef.current = { x: 0, y: 0 };
      heldMouseButtonsRef.current = 0;
      setEdgePushGlow((prev) =>
        prev.left || prev.right || prev.top || prev.bottom
          ? { left: 0, right: 0, top: 0, bottom: 0 }
          : prev
      );
      if (wasLocked) {
        void remoteApi.setNativePointerLock(false).catch(() => {});
        if (typeof document !== "undefined" && document.pointerLockElement) {
          try {
            document.exitPointerLock?.();
          } catch {
            // ignore
          }
        }
        const hid = hostIdOverride ?? activeHostIdRef.current;
        const tid = targetIdOverride ?? activeTargetIdRef.current;
        if (hid && tid) {
          void remoteApi.setRemoteCursorCapture(hid, tid, false).catch(() => {});
          void remoteApi.releaseRemoteModifiers(hid, tid).catch(() => {});
        }
      }
    },
    []
  );

  const enterRelativeMouseLock = useCallback(async () => {
    if (!activeIsDesktop || !activeHost || !activeTarget || viewOnlyModeRef.current) return;
    setHandToolActive(false);
    handToolActiveRef.current = false;
    setSpacePanHeld(false);
    spacePanHeldRef.current = false;
    relRemainderRef.current = { x: 0, y: 0 };
    edgeCompRemainderRef.current = { x: 0, y: 0 };
    lockedRemoteCursorNormRef.current = {
      x: Math.min(1, Math.max(0, lastDesktopPosRef.current.x / 65535)),
      y: Math.min(1, Math.max(0, lastDesktopPosRef.current.y / 65535)),
    };
    void remoteApi.setRemoteCursorCapture(activeHost.host_id, activeTarget.id, true).catch(() => {});
    const nativeOk = await remoteApi.setNativePointerLock(true, 0.5, 0.5).catch(() => false);
    if (nativeOk) {
      nativePointerLockActiveRef.current = true;
      relativeMouseLockedRef.current = true;
      setRelativeMouseLocked(true);
      wakeEdgePanRef.current?.();
      const isMacHostOs =
        typeof navigator !== "undefined" &&
        /\bMac/i.test(navigator.platform || navigator.userAgent);
      // On macOS, `CGAssociateMouseAndMouseCursorPosition(false)` already freezes cursor coordinates
      // while streaming unbounded hardware deltas. On Windows (WebView2 `ClipCursor`) and Linux,
      // `ClipCursor` alone only confines the OS cursor to the window rectangle — so also request
      // raw `unadjustedMovement` DOM Pointer Lock (`WM_INPUT` / XInput2) for infinite 360° travel!
      if (isMacHostOs) {
        return;
      }
    } else {
      nativePointerLockActiveRef.current = false;
    }
    const canvas = canvasRef.current;
    if (!canvas) return;
    try {
      const req = canvas.requestPointerLock as
        | ((opts?: { unadjustedMovement?: boolean }) => Promise<void> | void)
        | undefined;
      const maybePromise = req?.call(canvas, { unadjustedMovement: true });
      if (maybePromise && typeof (maybePromise as Promise<void>).catch === "function") {
        await (maybePromise as Promise<void>).catch(() => {
          try {
            canvas.requestPointerLock?.();
          } catch {
            // ignore; `pendingNativeWarpRef` recenter fallback handles non-DOM-locked Windows/Linux
          }
        });
      }
    } catch {
      try {
        canvas.requestPointerLock?.();
      } catch {
        // ignore
      }
    }
  }, [activeIsDesktop, activeHost, activeTarget]);

  // Ensure pointer lock, remote cursor capture & modifiers are always released on viewOnly, disconnect, target switch, or unmount.
  useEffect(() => {
    if (viewOnlyMode || !activeHostConnected || !stageContextActive) {
      if (relativeMouseLockedRef.current || nativePointerLockActiveRef.current) {
        exitRelativeMouseLock();
      }
    }
  }, [viewOnlyMode, activeHostConnected, stageContextActive, exitRelativeMouseLock]);

  useEffect(() => {
    const prevHostId = activeHostId;
    const prevTargetId = activeTargetId;
    return () => {
      exitRelativeMouseLock(prevHostId, prevTargetId);
      if (prevHostId && prevTargetId) {
        void remoteApi.releaseRemoteModifiers(prevHostId, prevTargetId).catch(() => {});
      }
    };
  }, [activeHostId, activeTargetId, exitRelativeMouseLock]);

  // General HID keyboard dispatch when viewing a remote screen without an active game keymap HUD.
  // For Windows/macOS desktop targets, forward full USB HID Page 0x07 keyboard + modifier state.
  // NOTE: Depends on stable primitive IDs (`activeHostId`, `activeTargetId`) rather than `activeHost` /
  // `activeTarget` object references so the 2.5s `refreshHosts()` poll never tears down held keys or
  // fires spurious `releaseRemoteModifiers` packets while viewing a remote desktop!
  const hasStandaloneReq = Boolean(standaloneReq);
  const activeTargetNodeKind = activeTarget?.capabilities.node_kind ?? null;
  useEffect(() => {
    if (activeKeymap || !activeHostId || !activeTargetId) return;
    const stageVisible =
      windowView.kind === "vm" ||
      hasStandaloneReq ||
      (windowView.kind === "main" && activeSection === "stage");
    if (!stageVisible) return;

    const ANDROID_HID_MAP: Record<string, number> = {
      Enter: 0x28,
      Escape: 0x29,
      Backspace: 0x2a,
      Tab: 0x2b,
      Space: 0x2c,
      ArrowRight: 0x4f,
      ArrowLeft: 0x50,
      ArrowDown: 0x51,
      ArrowUp: 0x52,
    };
    const fullHidKeyboard =
      activeIsDesktop ||
      activeTargetNodeKind === "kuku_vm_instance" ||
      Boolean(activeTargetObjRef.current?.capabilities.input.hid_keyboard);
    const macChordTimers = new Map<string, number>();

    const clearMacChordTimer = (code: string) => {
      const tId = macChordTimers.get(code);
      if (tId !== undefined) {
        window.clearTimeout(tId);
        macChordTimers.delete(code);
      }
    };

    const flushHeldNonModifierKeys = () => {
      for (const [code, usage] of Array.from(heldHidUsagesRef.current.entries())) {
        if (usage < 0xe0) {
          clearMacChordTimer(code);
          heldHidUsagesRef.current.delete(code);
          void remoteApi.sendRemoteHidKey(activeHostId, usage, false, 0);
        }
      }
    };

    const isHybridMetaActive = (targetKind: RemoteTargetSummary["capabilities"]["node_kind"]) =>
      hybridMetaCtrlRef.current.isActive({
        mode: stageShortcutPrefsRef.current.macWinKeymapMode,
        targetNodeKind: targetKind,
        localMac: isLocalMacClient(),
      });

    const flushPromoteHybridMeta = (
      hostId: string,
      targetKind: RemoteTargetSummary["capabilities"]["node_kind"],
      lockFlagsOverride?: number
    ) => {
      if (!isHybridMetaActive(targetKind)) return;
      const promoted = hybridMetaCtrlRef.current.promoteForChord();
      if (!promoted) return;
      heldHidUsagesRef.current.set(promoted.domCode, promoted.ctrlUsage);
      void remoteApi.sendRemoteHidKey(
        hostId,
        promoted.ctrlUsage,
        true,
        0x01,
        lockFlagsOverride ?? promoted.lockFlags
      );
    };

    promoteHybridMetaForPointerRef.current = () => {
      const hostNow = activeHostObjRef.current;
      const targetNow = activeTargetObjRef.current;
      if (!hostNow || !targetNow || viewOnlyModeRef.current) return;
      flushPromoteHybridMeta(hostNow.host_id, targetNow.capabilities.node_kind);
    };

    const releaseAllHeldKeys = (forceRemoteRelease = false) => {
      hybridMetaCtrlRef.current.reset();
      for (const tId of macChordTimers.values()) {
        window.clearTimeout(tId);
      }
      macChordTimers.clear();
      const hadActiveInput =
        forceRemoteRelease ||
        heldHidUsagesRef.current.size > 0 ||
        stickyModifiersRef.current !== 0 ||
        heldEdgeModifiersRef.current !== 0 ||
        heldMouseButtonsRef.current !== 0 ||
        heldFloatingButtonsRef.current !== 0 ||
        spacePanHeldRef.current;
      if (spacePanHeldRef.current) {
        spacePanHeldRef.current = false;
        setSpacePanHeld(false);
      }
      for (const u of heldHidUsagesRef.current.values()) {
        void remoteApi.sendRemoteHidKey(activeHostId, u, false, 0);
      }
      heldHidUsagesRef.current.clear();
      if (stickyModifiersRef.current !== 0) {
        stickyModifiersRef.current = 0;
        setStickyModifiers(0);
      }
      if (hadActiveInput) {
        void remoteApi.releaseRemoteModifiers(activeHostId, activeTargetId).catch(() => {});
      }
    };
    releaseAllHeldKeysRef.current = releaseAllHeldKeys;

    const onKeyDown = (e: KeyboardEvent) => {
      const hostNow = activeHostObjRef.current;
      const targetNow = activeTargetObjRef.current;
      if (!hostNow || !targetNow) return;
      const tNow = tFuncRef.current;
      const targetEl = e.target as HTMLElement | null;
      const tag = targetEl?.tagName?.toLowerCase();
      if (
        tag === "input" ||
        tag === "textarea" ||
        tag === "select" ||
        Boolean(targetEl?.isContentEditable)
      ) {
        return;
      }

      // 0. Global Top Bar Lock/Hide Toggle (`Ctrl+Alt+Shift+H`) across all controllers & targets (including View-Only & Android/iOS targets)
      if (
        !e.repeat &&
        e.ctrlKey &&
        e.altKey &&
        e.shiftKey &&
        !e.metaKey &&
        (e.code === "KeyH" || e.key === "h" || e.key === "H")
      ) {
        e.preventDefault();
        e.stopImmediatePropagation();
        releaseAllHeldKeys(true);
        const mobileClient = isMobileClient();
        const { patch, locked } = computeToggleLockHideTopBarPatch(
          stageShortcutPrefsRef.current,
          !mobileClient
        );
        const nextPrefs = saveStageShortcutPreferences(patch);
        stageShortcutPrefsRef.current = nextPrefs;
        setStageShortcutPrefs(nextPrefs);
        if (locked) {
          if (toolbarForceTimerRef.current) {
            window.clearTimeout(toolbarForceTimerRef.current);
            toolbarForceTimerRef.current = 0;
          }
          setToolbarForceRevealed(false);
          showStageHudToast(
            tNow(mobileClient ? "stage.topBarLockedMobileToast" : "stage.topBarLockedToast"),
            2400
          );
        } else {
          revealStageToolbarTemporarily(2600);
          showStageHudToast(tNow("stage.topBarRestoredToast"), 1500);
        }
        return;
      }

      // 0b. Chrome-Style Stage Host Tab Switching (`Ctrl+Alt+Tab` / `Ctrl+Alt+Shift+Tab` & `Ctrl+Alt+1..9`)
      if (
        !e.repeat &&
        windowView.kind === "vm" &&
        !isDedicatedSlotWindowRef.current &&
        e.ctrlKey &&
        e.altKey &&
        !e.metaKey
      ) {
        const tabs = stageWindowPayloadRef.current?.tabs ?? [];
        if (tabs.length > 1) {
          if (e.code === "Tab" || e.key === "Tab") {
            e.preventDefault();
            e.stopImmediatePropagation();
            releaseAllHeldKeys(true);
            const curIdx = Math.max(
              0,
              Math.min(tabs.length - 1, stageWindowPayloadRef.current?.activeIndex ?? 0)
            );
            const dir = e.shiftKey ? -1 : 1;
            const nextTab = tabs[(curIdx + dir + tabs.length) % tabs.length];
            if (nextTab) {
              handleSelectHostTabRef.current?.(nextTab);
            }
            return;
          }
          const digitMatch = !e.shiftKey
            ? /^(?:Digit|Numpad)([1-9])$/.exec(e.code) ?? /^([1-9])$/.exec(e.key)
            : null;
          if (digitMatch) {
            const targetIdx = Number(digitMatch[1]) - 1;
            if (targetIdx >= 0 && targetIdx < tabs.length) {
              e.preventDefault();
              e.stopImmediatePropagation();
              releaseAllHeldKeys(true);
              const nextTab = tabs[targetIdx];
              if (nextTab) {
                handleSelectHostTabRef.current?.(nextTab);
              }
              return;
            }
          }
        }
      }

      // 1. Inspect physical `e.code` for Double-Tap `Ctrl` / Double-Tap `Esc` BEFORE OS HID remapping!
      const knownClientOs = flavorInfoRef.current?.os_platform;
      const isDesktopInputClient =
        knownClientOs && knownClientOs !== "web"
          ? knownClientOs === "windows" || knownClientOs === "macos" || knownClientOs === "linux"
          : !isMobileClient();
      if (isDesktopInputClient && activeIsDesktop) {
        const quickAction = quickExitRef.current.handleKeyDown(e, {
          relativeMouseLocked: relativeMouseLockedRef.current,
          prefs: stageShortcutPrefsRef.current,
        });
        if (quickAction.kind === "unlock_ctrl") {
          e.preventDefault();
          e.stopPropagation();
          releaseAllHeldKeys(true);
          exitRelativeMouseLock(hostNow.host_id, targetNow.id);
          showStageHudToast(tNow("stage.hudMouseUnlocked"), 650);
          return;
        }
        if (quickAction.kind === "esc_stage1_unlock_and_arm") {
          e.preventDefault();
          e.stopPropagation();
          releaseAllHeldKeys(true);
          exitRelativeMouseLock(hostNow.host_id, targetNow.id);
          revealStageToolbarTemporarily(3200);
          showStageHudToast(tNow("stage.hudMouseUnlockedEscArmed"), 3000);
          return;
        }
        if (quickAction.kind === "esc_stage2_exit_stage") {
          e.preventDefault();
          e.stopPropagation();
          releaseAllHeldKeys(true);
          exitRelativeMouseLock(hostNow.host_id, targetNow.id);
          setForceExitFullscreenNonce((n) => n + 1);
          void remoteApi.setWindowFullscreen(false).catch(() => {});
          if (windowView.kind === "vm") {
            void remoteApi.showMainAppWindow("devices").catch(() => {});
          } else {
            if (!stageShortcutPrefsRef.current.keepConnectionOnStageExit) {
              disconnectHostCleanly(hostNow.host_id);
            }
            setActiveSection("devices");
          }
          return;
        }

        // 1b. Quick Monitor Cycle (`Ctrl+Alt+M`): release modifiers on current monitor first, never leak to remote host!
        if (
          e.ctrlKey &&
          e.altKey &&
          !e.metaKey &&
          !e.shiftKey &&
          (e.code === "KeyM" || e.key === "m" || e.key === "M") &&
          hostNow.targets.length > 1
        ) {
          e.preventDefault();
          e.stopImmediatePropagation();
          releaseAllHeldKeys(true);
          const curIdx = hostNow.targets.findIndex((tg) => tg.id === targetNow.id);
          const nextTg =
            hostNow.targets[(curIdx >= 0 ? curIdx + 1 : 0) % hostNow.targets.length];
          if (nextTg) {
            handleSelectStageTargetRef.current?.(hostNow, nextTg);
          }
          return;
        }

        // 2. Desktop Stage Scale Shortcuts (`Ctrl/Cmd` + `=` / `-` / `0` -> 1:1 / `9` -> adaptive) when mouse is unlocked
        //    (preserve `Cmd+=` / `Cmd+-` / `Cmd+0` as `Win+...` when macOS Command maps directly to Windows/Linux Win)
        const cmdDirectToWinOrLinux =
          isLocalMacClient() &&
          !smartMacWinMap &&
          (targetNow.capabilities.node_kind === "windows_desktop" ||
            targetNow.capabilities.node_kind === "linux_desktop") &&
          e.metaKey &&
          !e.ctrlKey;
        if (
          !relativeMouseLockedRef.current &&
          (e.ctrlKey || e.metaKey) &&
          !e.altKey &&
          !cmdDirectToWinOrLinux
        ) {
          const metrics = stageMetricsRef.current;
          if (metrics) {
            if (e.code === "Equal" || e.code === "NumpadAdd" || e.key === "+" || e.key === "=") {
              e.preventDefault();
              if (e.metaKey && isHybridMetaActive(targetNow.capabilities.node_kind)) {
                hybridMetaCtrlRef.current.markConsumedByClipboardPaste();
              }
              const nextScale = stepCustomPhysicalScale(metrics.effectivePhysicalScale, 1);
              const nextState = zoomStageAtAnchor({
                prevMetrics: metrics,
                nextPhysicalScale: nextScale,
                anchorViewX: metrics.displayWidth * 0.5,
                anchorViewY: metrics.displayHeight * 0.5,
              });
              stageViewportStateRef.current = nextState;
              setStageViewportState(nextState);
              saveStageDisplayPreferences(activeHostIdRef.current, {
                scaleMode: "custom",
                customPhysicalScale: nextState.customPhysicalScale,
              });
              requestScaleUpgradeKeyframe(120);
              showStageHudToast(`${Math.round(nextScale * 100)}%`, 650);
              return;
            }
            if (e.code === "Minus" || e.code === "NumpadSubtract" || e.key === "-") {
              e.preventDefault();
              if (e.metaKey && isHybridMetaActive(targetNow.capabilities.node_kind)) {
                hybridMetaCtrlRef.current.markConsumedByClipboardPaste();
              }
              const nextScale = stepCustomPhysicalScale(metrics.effectivePhysicalScale, -1);
              const nextState = zoomStageAtAnchor({
                prevMetrics: metrics,
                nextPhysicalScale: nextScale,
                anchorViewX: metrics.displayWidth * 0.5,
                anchorViewY: metrics.displayHeight * 0.5,
              });
              stageViewportStateRef.current = nextState;
              setStageViewportState(nextState);
              saveStageDisplayPreferences(activeHostIdRef.current, {
                scaleMode: "custom",
                customPhysicalScale: nextState.customPhysicalScale,
              });
              showStageHudToast(`${Math.round(nextScale * 100)}%`, 650);
              return;
            }
            if (e.code === "Digit0" || e.code === "Numpad0") {
              e.preventDefault();
              if (e.metaKey && isHybridMetaActive(targetNow.capabilities.node_kind)) {
                hybridMetaCtrlRef.current.markConsumedByClipboardPaste();
              }
              const nextState: StageViewportState = {
                ...stageViewportStateRef.current,
                scaleMode: "actual_1_1",
                panOffset: { x: 0, y: 0 },
              };
              stageViewportStateRef.current = nextState;
              setStageViewportState(nextState);
              saveStageDisplayPreferences(activeHostIdRef.current, {
                scaleMode: "actual_1_1",
              });
              requestScaleUpgradeKeyframe(0);
              showStageHudToast("1:1 (100%)", 650);
              return;
            }
            if (e.code === "Digit9" || e.code === "Numpad9") {
              e.preventDefault();
              if (e.metaKey && isHybridMetaActive(targetNow.capabilities.node_kind)) {
                hybridMetaCtrlRef.current.markConsumedByClipboardPaste();
              }
              const nextState: StageViewportState = {
                ...stageViewportStateRef.current,
                scaleMode: "adaptive",
                panOffset: { x: 0, y: 0 },
              };
              stageViewportStateRef.current = nextState;
              setStageViewportState(nextState);
              saveStageDisplayPreferences(activeHostIdRef.current, {
                scaleMode: "adaptive",
              });
              showStageHudToast(tNow("stage.scaleAdaptiveBtn"), 650);
              return;
            }
          }
        }

        // 3. Spacebar Temporary Hand-Pan (`spacePanHeld`) when stage overflows viewport
        if (e.code === "Space" && spacePanHeldRef.current) {
          e.preventDefault();
          return;
        }
        if (
          !relativeMouseLockedRef.current &&
          stageShortcutPrefsRef.current.spacebarHandPan &&
          stageMetricsRef.current?.isOverflowing &&
          e.code === "Space" &&
          !e.shiftKey &&
          !e.repeat &&
          !heldHidUsagesRef.current.has("Space") &&
          !e.ctrlKey &&
          !e.metaKey &&
          !e.altKey
        ) {
          e.preventDefault();
          spacePanHeldRef.current = true;
          setSpacePanHeld(true);
          return;
        }
      }

      if (viewOnlyModeRef.current) return;

      const resolvedKey = resolveKeyboardEventHid(e);
      const effCode = resolvedKey?.code ?? e.code;
      const hybridActive = isHybridMetaActive(targetNow.capabilities.node_kind);
      const preLockFlags = activeIsDesktop ? keyboardEventLockFlags(e) : 0;
      if (hybridActive) {
        if (
          effCode === "MetaLeft" ||
          effCode === "MetaRight" ||
          effCode === "OSLeft" ||
          effCode === "OSRight"
        ) {
          e.preventDefault();
          lastStageUserInputAtRef.current = performance.now();
          hybridMetaCtrlRef.current.onMetaKeyDown(effCode, e.repeat, preLockFlags);
          return;
        }
        if (!e.metaKey) {
          const staleHybrid = hybridMetaCtrlRef.current.reconcileMetaReleased(false);
          if (staleHybrid) {
            heldHidUsagesRef.current.delete(staleHybrid.domCode);
            void remoteApi.sendRemoteHidKey(
              hostNow.host_id,
              staleHybrid.usage,
              false,
              keyboardEventModifiersMask(e),
              preLockFlags
            );
          }
        }
      }
      const chordMods = keyboardEventModifiersMask(e) | stickyModifiersRef.current;
      const adaptedChordProbe = activeIsDesktop
        ? adaptHidForTargetDesktop(
            resolvedKey?.usage ?? 0,
            chordMods,
            targetNow.capabilities.node_kind,
            smartMacWinMap
          )
        : null;
      const isPrimaryClipboardMod = isPrimaryClipboardChord({
        isDesktopTarget: activeIsDesktop,
        targetNodeKind: targetNow.capabilities.node_kind,
        adaptedModifiers: adaptedChordProbe ? adaptedChordProbe.modifiers : chordMods,
        rawCtrl: e.ctrlKey,
        rawMeta: e.metaKey,
        rawAlt: e.altKey,
        rawShift: e.shiftKey,
        localMac: isLocalMacClient(),
      });
      const canSyncClipboardTarget =
        activeIsDesktop || targetNow.capabilities?.transfer?.clipboard_sync !== false;
      const isPasteChord =
        canSyncClipboardTarget && !e.repeat && effCode === "KeyV" && isPrimaryClipboardMod;
      if (isPasteChord) {
        e.preventDefault();
        if (hybridActive && e.metaKey) {
          hybridMetaCtrlRef.current.markConsumedByClipboardPaste();
        }
        lastStageUserInputAtRef.current = performance.now();
        void syncLocalClipboardBeforePaste(hostNow, targetNow, chordMods, true);
        return;
      }
      const isCopyOrCutChord =
        canSyncClipboardTarget &&
        !e.repeat &&
        (effCode === "KeyC" || effCode === "KeyX") &&
        isPrimaryClipboardMod;
      if (isCopyOrCutChord) {
        triggerRemoteClipboardPollAfterCopy(hostNow, targetNow);
      }

      const rawUsage = fullHidKeyboard
        ? resolvedKey?.usage
        : ANDROID_HID_MAP[effCode];
      if (rawUsage !== undefined) {
        e.preventDefault();
        lastStageUserInputAtRef.current = performance.now();
        const stickyMask = stickyModifiersRef.current | heldEdgeModifiersRef.current;
        const rawMods = activeIsDesktop
          ? keyboardEventModifiersMask(e) | stickyMask
          : 0;
        const lockFlags = activeIsDesktop ? keyboardEventLockFlags(e) : 0;
        const adapted = activeIsDesktop
          ? adaptHidForTargetDesktop(
              rawUsage,
              rawMods,
              targetNow.capabilities.node_kind,
              smartMacWinMap
            )
          : { usage: rawUsage, modifiers: rawMods };
        const isLatchingLockKey =
          adapted.usage === 0x39 || adapted.usage === 0x47 || adapted.usage === 0x53;

        if (activeIsDesktop) {
          const staleModUsages = reconcileStaleHeldModifiers(
            heldHidUsagesRef.current,
            {
              ctrl: e.ctrlKey,
              shift: e.shiftKey,
              alt: e.altKey,
              meta: e.metaKey,
            },
            { exemptCode: effCode, stickyMask }
          );
          for (const staleUsage of staleModUsages) {
            void remoteApi.sendRemoteHidKey(
              hostNow.host_id,
              staleUsage,
              false,
              adapted.modifiers,
              lockFlags
            );
          }
        }

        // macOS `Cmd+<key>` swallowed keyup fix: flush stale non-modifier keys on Meta chords
        if (isLocalMacClient() && e.metaKey && adapted.usage < 0xe0) {
          for (const [prevCode, prevUsage] of Array.from(heldHidUsagesRef.current.entries())) {
            if (prevCode !== effCode && prevUsage < 0xe0) {
              clearMacChordTimer(prevCode);
              heldHidUsagesRef.current.delete(prevCode);
              void remoteApi.sendRemoteHidKey(hostNow.host_id, prevUsage, false, rawMods);
            }
          }
        }

        clearMacChordTimer(effCode);
        if (hybridActive && e.metaKey) {
          flushPromoteHybridMeta(hostNow.host_id, targetNow.capabilities.node_kind, lockFlags);
        }
        if (!isLatchingLockKey) {
          heldHidUsagesRef.current.set(effCode, adapted.usage);
        }
        // Self-heal Windows `WH_KEYBOARD_LL` if a Meta/Win key unexpectedly leaks into
        // WebView2 DOM `keydown` while system-key capture is armed (e.g. silent Windows
        // LowLevelHooksTimeout eviction or OEM/security hook-chain preemption).
        if (
          activeIsDesktop &&
          !e.repeat &&
          isTauriRuntime() &&
          !isLocalMacClient() &&
          typeof navigator !== "undefined" &&
          /win/i.test(`${navigator.platform || ""} ${navigator.userAgent || ""}`) &&
          lastSentSystemKeyGrabRef.current === true &&
          (effCode === "MetaLeft" || effCode === "MetaRight")
        ) {
          const nowRecover = performance.now();
          if (nowRecover - lastLeakedWinKeyRecoverAtRef.current >= 2000) {
            lastLeakedWinKeyRecoverAtRef.current = nowRecover;
            void remoteApi.setNativeSystemKeyCapture(true);
          }
        }
        void remoteApi.sendRemoteHidKey(
          hostNow.host_id,
          adapted.usage,
          true,
          adapted.modifiers,
          lockFlags
        );

        if (!isLatchingLockKey && isLocalMacClient() && e.metaKey && adapted.usage < 0xe0) {
          const codeSnap = effCode;
          const usageSnap = adapted.usage;
          const modsSnap = adapted.modifiers;
          const timerId = window.setTimeout(() => {
            macChordTimers.delete(codeSnap);
            if (heldHidUsagesRef.current.get(codeSnap) === usageSnap) {
              heldHidUsagesRef.current.delete(codeSnap);
              void remoteApi.sendRemoteHidKey(activeHostId, usageSnap, false, modsSnap);
            }
          }, 65);
          macChordTimers.set(codeSnap, timerId);
        }
      }
    };

    const onKeyUp = (e: KeyboardEvent) => {
      if (e.code === "Space" && spacePanHeldRef.current) {
        e.preventDefault();
        spacePanHeldRef.current = false;
        setSpacePanHeld(false);
        return;
      }

      const targetEl = e.target as HTMLElement | null;
      const tag = targetEl?.tagName?.toLowerCase();
      const isEditableTarget =
        tag === "input" ||
        tag === "textarea" ||
        tag === "select" ||
        Boolean(targetEl?.isContentEditable);

      const resolvedUp = resolveKeyboardEventHid(e);
      const effUpCode = resolvedUp?.code ?? e.code;
      if (isEditableTarget && !heldHidUsagesRef.current.has(effUpCode)) {
        return;
      }

      const knownUpClientOs = flavorInfoRef.current?.os_platform;
      const isDesktopUpClient =
        knownUpClientOs && knownUpClientOs !== "web"
          ? knownUpClientOs === "windows" ||
            knownUpClientOs === "macos" ||
            knownUpClientOs === "linux"
          : !isMobileClient();
      if (isDesktopUpClient && activeIsDesktop && !isEditableTarget) {
        if (quickExitRef.current.handleKeyUp(e.code)) {
          e.preventDefault();
          return;
        }
      }

      if (viewOnlyModeRef.current) return;
      const hostNow = activeHostObjRef.current;
      const targetNow = activeTargetObjRef.current;
      if (!hostNow || !targetNow) return;

      if (
        !isEditableTarget &&
        isHybridMetaActive(targetNow.capabilities.node_kind) &&
        (effUpCode === "MetaLeft" ||
          effUpCode === "MetaRight" ||
          effUpCode === "OSLeft" ||
          effUpCode === "OSRight")
      ) {
        const lockFlagsUp = activeIsDesktop ? keyboardEventLockFlags(e) : 0;
        const hybridOutcome = hybridMetaCtrlRef.current.onMetaKeyUp(effUpCode, lockFlagsUp);
        if (hybridOutcome !== null) {
          e.preventDefault();
          clearMacChordTimer(effUpCode);
          if (hybridOutcome.kind === "tap_win") {
            void remoteApi.sendRemoteHidKey(
              hostNow.host_id,
              hybridOutcome.usage,
              true,
              0x08,
              hybridOutcome.lockFlags
            );
            void remoteApi.sendRemoteHidKey(
              hostNow.host_id,
              hybridOutcome.usage,
              false,
              0x00,
              hybridOutcome.lockFlags
            );
          } else if (hybridOutcome.kind === "release_ctrl") {
            heldHidUsagesRef.current.delete(hybridOutcome.domCode);
            const stickyMask = stickyModifiersRef.current | heldEdgeModifiersRef.current;
            const relMods = normalizeModifiersForKeyUp(
              keyboardEventModifiersMask(e) | stickyMask,
              hybridOutcome.domCode,
              heldHidUsagesRef.current,
              stickyMask
            );
            void remoteApi.sendRemoteHidKey(
              hostNow.host_id,
              hybridOutcome.usage,
              false,
              relMods,
              hybridOutcome.lockFlags
            );
          }
          if (isLocalMacClient()) {
            flushHeldNonModifierKeys();
          }
          return;
        }
      }

      const rawUsage = fullHidKeyboard
        ? resolvedUp?.usage
        : ANDROID_HID_MAP[effUpCode];
      const sentUsage = heldHidUsagesRef.current.get(effUpCode);
      if (rawUsage !== undefined || sentUsage !== undefined) {
        if (!isEditableTarget) {
          e.preventDefault();
        }
        clearMacChordTimer(effUpCode);
        heldHidUsagesRef.current.delete(effUpCode);
        const stickyMask = stickyModifiersRef.current | heldEdgeModifiersRef.current;
        const rawMods = activeIsDesktop
          ? normalizeModifiersForKeyUp(
              keyboardEventModifiersMask(e) | stickyMask,
              effUpCode,
              heldHidUsagesRef.current,
              stickyMask
            )
          : 0;
        const lockFlags = activeIsDesktop ? keyboardEventLockFlags(e) : 0;
        const adapted =
          rawUsage !== undefined && activeIsDesktop
            ? adaptHidForTargetDesktop(
                rawUsage,
                rawMods,
                targetNow.capabilities.node_kind,
                smartMacWinMap
              )
            : { usage: sentUsage ?? rawUsage ?? 0, modifiers: rawMods };
        const releaseUsage = sentUsage ?? adapted.usage;
        if (activeIsDesktop) {
          const staleModUsages = reconcileStaleHeldModifiers(
            heldHidUsagesRef.current,
            {
              ctrl: e.ctrlKey,
              shift: e.shiftKey,
              alt: e.altKey,
              meta: e.metaKey,
            },
            { exemptCode: effUpCode, stickyMask }
          );
          for (const staleUsage of staleModUsages) {
            void remoteApi.sendRemoteHidKey(
              hostNow.host_id,
              staleUsage,
              false,
              adapted.modifiers,
              lockFlags
            );
          }
        }
        void remoteApi.sendRemoteHidKey(
          hostNow.host_id,
          releaseUsage,
          false,
          adapted.modifiers,
          lockFlags
        );
        if (isLocalMacClient() && (effUpCode === "MetaLeft" || effUpCode === "MetaRight")) {
          flushHeldNonModifierKeys();
        }
        if (stickyModifiersRef.current !== 0 && releaseUsage < 0xe0) {
          stickyModifiersRef.current = 0;
          setStickyModifiers(0);
        }
      }
    };

    const onBlur = () => {
      releaseAllHeldKeys();
      if (relativeMouseLockedRef.current || nativePointerLockActiveRef.current) {
        exitRelativeMouseLock(activeHostId, activeTargetId);
      }
    };

    const onVisibility = () => {
      if (document.hidden) {
        onBlur();
      }
    };

    const winAny = window as unknown as {
      __kukuOnNativeHardwareKey?: (
        code: string,
        down: boolean,
        repeat: boolean,
        ctrl: boolean,
        shift: boolean,
        alt: boolean,
        meta: boolean,
        capsLock: boolean,
        numLock?: boolean
      ) => void;
      __kukuOnNativeTrackpadGesture?: (
        kind: number,
        phase: number,
        value: number,
        auxValue: number,
        altKey: boolean,
        clientX: number,
        clientY: number
      ) => void;
    };

    winAny.__kukuOnNativeHardwareKey = (
      code,
      down,
      repeat,
      ctrl,
      shift,
      alt,
      meta,
      capsLock,
      numLock
    ) => {
      const activeEl = document.activeElement as HTMLElement | null;
      const isEditableActive = isLocalEditableElement(activeEl);
      if (isEditableActive) {
        if (!down) {
          // Never drop key-up for a modifier or previously-held key even if focus moved to an input.
          if (!heldHidUsagesRef.current.has(code) && modifierBitForDomCode(code) === 0) {
            return;
          }
        } else if (modifierBitForDomCode(code) !== 0 || (!ctrl && !alt && !meta)) {
          return;
        }
      }
      const hostNow = activeHostObjRef.current;
      const targetNow = activeTargetObjRef.current;
      if (!hostNow || !targetNow) return;
      if (
        down &&
        !repeat &&
        ctrl &&
        alt &&
        shift &&
        !meta &&
        code === "KeyH"
      ) {
        releaseAllHeldKeys(true);
        const tNow = tFuncRef.current;
        const mobileClient = isMobileClient();
        const { patch, locked } = computeToggleLockHideTopBarPatch(
          stageShortcutPrefsRef.current,
          !mobileClient
        );
        const nextPrefs = saveStageShortcutPreferences(patch);
        stageShortcutPrefsRef.current = nextPrefs;
        setStageShortcutPrefs(nextPrefs);
        if (locked) {
          if (toolbarForceTimerRef.current) {
            window.clearTimeout(toolbarForceTimerRef.current);
            toolbarForceTimerRef.current = 0;
          }
          setToolbarForceRevealed(false);
          showStageHudToast(
            tNow(mobileClient ? "stage.topBarLockedMobileToast" : "stage.topBarLockedToast"),
            2400
          );
        } else {
          revealStageToolbarTemporarily(2600);
          showStageHudToast(tNow("stage.topBarRestoredToast"), 1500);
        }
        return;
      }
      if (
        down &&
        !repeat &&
        windowView.kind === "vm" &&
        !isDedicatedSlotWindowRef.current &&
        ctrl &&
        alt &&
        !meta
      ) {
        const tabs = stageWindowPayloadRef.current?.tabs ?? [];
        if (tabs.length > 1) {
          if (code === "Tab") {
            releaseAllHeldKeys(true);
            const curIdx = Math.max(
              0,
              Math.min(tabs.length - 1, stageWindowPayloadRef.current?.activeIndex ?? 0)
            );
            const dir = shift ? -1 : 1;
            const nextTab = tabs[(curIdx + dir + tabs.length) % tabs.length];
            if (nextTab) {
              handleSelectHostTabRef.current?.(nextTab);
            }
            return;
          }
          const digitMatch = !shift ? /^(?:Digit|Numpad)([1-9])$/.exec(code) : null;
          if (digitMatch) {
            const targetIdx = Number(digitMatch[1]) - 1;
            if (targetIdx >= 0 && targetIdx < tabs.length) {
              releaseAllHeldKeys(true);
              const nextTab = tabs[targetIdx];
              if (nextTab) {
                handleSelectHostTabRef.current?.(nextTab);
              }
              return;
            }
          }
        }
      }
      if (viewOnlyModeRef.current) return;
      if (
        down &&
        !repeat &&
        activeIsDesktop &&
        ctrl &&
        alt &&
        !meta &&
        !shift &&
        code === "KeyM" &&
        hostNow.targets.length > 1
      ) {
        releaseAllHeldKeys(true);
        const curIdx = hostNow.targets.findIndex((tg) => tg.id === targetNow.id);
        const nextTg =
          hostNow.targets[(curIdx >= 0 ? curIdx + 1 : 0) % hostNow.targets.length];
        if (nextTg) {
          handleSelectStageTargetRef.current?.(hostNow, nextTg);
        }
        return;
      }
      const resolved = resolveKeyboardEventHid({ code });
      const rawUsage = fullHidKeyboard ? resolved?.usage : ANDROID_HID_MAP[code];
      if (rawUsage === undefined) return;
      const stickyMask = stickyModifiersRef.current | heldEdgeModifiersRef.current;
      let rawMods = stickyMask;
      if (ctrl) rawMods |= 0x01;
      if (shift) rawMods |= 0x02;
      if (alt) rawMods |= 0x04;
      if (meta) rawMods |= 0x08;
      let previouslySentUsage: number | undefined;
      if (!down) {
        previouslySentUsage = heldHidUsagesRef.current.get(code);
        heldHidUsagesRef.current.delete(code);
        rawMods = normalizeModifiersForKeyUp(rawMods, code, heldHidUsagesRef.current, stickyMask);
      }
      let lockFlags = 0;
      if (activeIsDesktop) {
        lockFlags = HID_LOCK_CAPS_SYNC | (capsLock ? HID_LOCK_CAPS_ON : 0);
        if (typeof numLock === "boolean") {
          lockFlags |= HID_LOCK_NUM_SYNC | (numLock ? HID_LOCK_NUM_ON : 0);
        }
      }
      const hybridActive = isHybridMetaActive(targetNow.capabilities.node_kind);
      if (
        hybridActive &&
        (code === "MetaLeft" ||
          code === "MetaRight" ||
          code === "OSLeft" ||
          code === "OSRight")
      ) {
        if (down) {
          lastStageUserInputAtRef.current = performance.now();
          hybridMetaCtrlRef.current.onMetaKeyDown(code, repeat, lockFlags);
          return;
        }
        const hybridOutcome = hybridMetaCtrlRef.current.onMetaKeyUp(code, lockFlags);
        if (hybridOutcome !== null) {
          lastStageUserInputAtRef.current = performance.now();
          if (hybridOutcome.kind === "tap_win") {
            void remoteApi.sendRemoteHidKey(
              hostNow.host_id,
              hybridOutcome.usage,
              true,
              0x08,
              hybridOutcome.lockFlags
            );
            void remoteApi.sendRemoteHidKey(
              hostNow.host_id,
              hybridOutcome.usage,
              false,
              0x00,
              hybridOutcome.lockFlags
            );
          } else if (hybridOutcome.kind === "release_ctrl") {
            heldHidUsagesRef.current.delete(hybridOutcome.domCode);
            const relMods = normalizeModifiersForKeyUp(
              rawMods,
              hybridOutcome.domCode,
              heldHidUsagesRef.current,
              stickyMask
            );
            void remoteApi.sendRemoteHidKey(
              hostNow.host_id,
              hybridOutcome.usage,
              false,
              relMods,
              hybridOutcome.lockFlags
            );
          }
          if (isLocalMacClient()) {
            flushHeldNonModifierKeys();
          }
          return;
        }
      }
      if (hybridActive && down && !meta) {
        const staleHybrid = hybridMetaCtrlRef.current.reconcileMetaReleased(false);
        if (staleHybrid) {
          heldHidUsagesRef.current.delete(staleHybrid.domCode);
          void remoteApi.sendRemoteHidKey(
            hostNow.host_id,
            staleHybrid.usage,
            false,
            rawMods,
            lockFlags
          );
        }
      }
      const adapted = activeIsDesktop
        ? adaptHidForTargetDesktop(
            rawUsage,
            rawMods,
            targetNow.capabilities.node_kind,
            smartMacWinMap
          )
        : { usage: rawUsage, modifiers: rawMods };
      const hwIsPrimaryClipMod = isPrimaryClipboardChord({
        isDesktopTarget: activeIsDesktop,
        targetNodeKind: targetNow.capabilities.node_kind,
        adaptedModifiers: adapted.modifiers,
        rawCtrl: ctrl,
        rawMeta: meta,
        rawAlt: alt,
        rawShift: shift,
        localMac: isLocalMacClient(),
      });
      if (
        down &&
        !repeat &&
        hwIsPrimaryClipMod &&
        (activeIsDesktop || targetNow.capabilities?.transfer?.clipboard_sync !== false)
      ) {
        if (code === "KeyV") {
          if (hybridActive && meta) {
            hybridMetaCtrlRef.current.markConsumedByClipboardPaste();
          }
          lastStageUserInputAtRef.current = performance.now();
          void syncLocalClipboardBeforePaste(hostNow, targetNow, rawMods, true);
          return;
        }
        if (code === "KeyC" || code === "KeyX") {
          triggerRemoteClipboardPollAfterCopy(hostNow, targetNow);
        }
      }
      lastStageUserInputAtRef.current = performance.now();
      if (down && hybridActive && meta) {
        flushPromoteHybridMeta(hostNow.host_id, targetNow.capabilities.node_kind, lockFlags);
      }
      if (activeIsDesktop) {
        const staleModUsages = reconcileStaleHeldModifiers(
          heldHidUsagesRef.current,
          { ctrl, shift, alt, meta },
          { exemptCode: code, stickyMask }
        );
        for (const staleUsage of staleModUsages) {
          void remoteApi.sendRemoteHidKey(
            hostNow.host_id,
            staleUsage,
            false,
            adapted.modifiers,
            lockFlags
          );
        }
      }
      if (down) {
        if (!repeat && adapted.usage !== 0x39 && adapted.usage !== 0x47 && adapted.usage !== 0x53) {
          heldHidUsagesRef.current.set(code, adapted.usage);
        }
        void remoteApi.sendRemoteHidKey(
          hostNow.host_id,
          adapted.usage,
          true,
          adapted.modifiers,
          lockFlags
        );
      } else {
        const releaseUsage = previouslySentUsage ?? adapted.usage;
        void remoteApi.sendRemoteHidKey(
          hostNow.host_id,
          releaseUsage,
          false,
          adapted.modifiers,
          lockFlags
        );
        if (
          isLocalMacClient() &&
          (code === "MetaLeft" ||
            code === "MetaRight" ||
            code === "OSLeft" ||
            code === "OSRight")
        ) {
          flushHeldNonModifierKeys();
        }
        if (stickyModifiersRef.current !== 0 && releaseUsage < 0xe0) {
          stickyModifiersRef.current = 0;
          setStickyModifiers(0);
        }
      }
    };

    const isClientPointOnRemoteStage = (clientX: number, clientY: number): boolean => {
      const wrapEl = stageWrapRef.current;
      if (!wrapEl) return false;
      const rect = wrapEl.getBoundingClientRect();
      if (
        clientX < rect.left ||
        clientX > rect.right ||
        clientY < rect.top ||
        clientY > rect.bottom
      ) {
        return false;
      }
      if (typeof document !== "undefined" && typeof document.elementFromPoint === "function") {
        const hit = document.elementFromPoint(clientX, clientY);
        if (hit && !wrapEl.contains(hit)) {
          return false;
        }
        if (
          hit instanceof HTMLElement &&
          hit.closest(".kr-pro-popover, .kr-modal-backdrop, .kr-kuku-sheet, input, textarea, select")
        ) {
          return false;
        }
      }
      return true;
    };

    const zoomLocalStageByMagnify = (magDelta: number, clientX: number, clientY: number) => {
      const metrics = stageMetricsRef.current;
      const wrapEl = stageWrapRef.current;
      if (!metrics || !wrapEl) return;
      const wrapRect = wrapEl.getBoundingClientRect();
      const anchorViewX = clientX - wrapRect.left;
      const anchorViewY = clientY - wrapRect.top;
      const factor = Math.max(0.5, Math.min(2.0, 1 + magDelta));
      const prevScale = metrics.effectivePhysicalScale;
      const nextScale = prevScale * factor;
      const nextState = zoomStageAtAnchor({
        prevMetrics: metrics,
        nextPhysicalScale: nextScale,
        anchorViewX,
        anchorViewY,
      });
      stageViewportStateRef.current = nextState;
      setStageViewportState(nextState);
      saveStageDisplayPreferences(activeHostIdRef.current, {
        scaleMode: "custom",
        customPhysicalScale: nextState.customPhysicalScale,
      });
      if (nextState.customPhysicalScale > prevScale + 0.005) {
        requestScaleUpgradeKeyframe(180);
      }
    };

    const dispatchTrackpadGestureToHost = (
      kind: number,
      phase: number,
      value: number,
      auxValue: number,
      altKey: boolean,
      clientX: number,
      clientY: number
    ) => {
      const hostNow = activeHostObjRef.current;
      const targetNow = activeTargetObjRef.current;
      if (!hostNow || !targetNow) return;

      const canUseNativeWire = Boolean(
        flavorInfoRef.current?.supports_trackpad_gestures &&
          targetNow.capabilities.input.trackpad_gestures
      );

      // Kind 0: continuous two-finger scroll & momentum phase enrichment
      if (kind === 0) {
        if (!canUseNativeWire || viewOnlyModeRef.current) return;
        const onStage = isClientPointOnRemoteStage(clientX, clientY);
        if (value !== 0 || auxValue !== 0) {
          if (onStage) {
            nativeStageScrollActiveRef.current = true;
            latestNativeWheelPhaseRef.current = {
              phaseFlags: phase & 0xff,
              ts: performance.now(),
            };
          }
          return;
        }
        // Zero-delta `Began` / `Ended` / `Cancelled` / `MomentumEnd` phase boundaries are dropped by
        // DOM `WheelEvent`, so forward them directly when the scroll gesture is on the remote stage.
        if (phase !== 0 && (onStage || nativeStageScrollActiveRef.current)) {
          const fingerPhase = phase & 0x0f;
          const momPhase = (phase >>> 4) & 0x0f;
          if (fingerPhase === 3 || fingerPhase === 4 || momPhase === 3) {
            // Keep active for subsequent momentum start after finger Ended, clear after MomentumEnd/Cancel
            if (fingerPhase === 4 || momPhase === 3) {
              nativeStageScrollActiveRef.current = false;
            }
          } else if (fingerPhase === 1 || fingerPhase === 5) {
            nativeStageScrollActiveRef.current = true;
          }
          lastStageUserInputAtRef.current = performance.now();
          void remoteApi.sendRemoteWheel(hostNow.host_id, false, 0, 0, phase & 0xff);
        }
        return;
      }

      if (!isClientPointOnRemoteStage(clientX, clientY)) {
        return;
      }
      quickExitRef.current.notifyPointerInteraction();

      const passthroughOn = stageShortcutPrefsRef.current.trackpadGesturePassthrough;
      if (kind === 1 && (altKey || !passthroughOn || viewOnlyModeRef.current)) {
        if (phase === 2 && Math.abs(value) >= 0.0005) {
          zoomLocalStageByMagnify(value, clientX, clientY);
        }
        return;
      }

      if (!passthroughOn || viewOnlyModeRef.current) {
        return;
      }

      lastStageUserInputAtRef.current = performance.now();
      if (canUseNativeWire) {
        void remoteApi.sendRemoteTrackpadGesture(hostNow.host_id, kind, phase, value, auxValue);
        return;
      }

      // Legacy / un-updated host automatic key-combo fallback
      const targetIsMac = targetNow.capabilities.node_kind === "mac_os_desktop";
      if (kind === 1) {
        if (phase === 1) {
          legacyPinchAccumRef.current = value;
        } else {
          legacyPinchAccumRef.current += value;
        }
        if (Math.abs(legacyPinchAccumRef.current) >= 0.09) {
          const steps = Math.trunc(legacyPinchAccumRef.current / 0.09);
          legacyPinchAccumRef.current -= steps * 0.09;
          const chord = targetIsMac
            ? steps > 0
              ? "cmd+="
              : "cmd+-"
            : steps > 0
            ? "ctrl+="
            : "ctrl+-";
          void remoteApi.sendRemoteKeyCombo(hostNow.host_id, targetNow.id, chord).catch(() => {});
        }
        if (phase === 3 || phase === 4) {
          legacyPinchAccumRef.current = 0;
        }
      } else if (kind === 3) {
        void remoteApi
          .sendRemoteKeyCombo(hostNow.host_id, targetNow.id, targetIsMac ? "cmd+0" : "ctrl+0")
          .catch(() => {});
      } else if (kind === 4) {
        if (value < -0.05) {
          void remoteApi
            .sendRemoteKeyCombo(hostNow.host_id, targetNow.id, targetIsMac ? "cmd+[" : "alt+left")
            .catch(() => {});
        } else if (value > 0.05) {
          void remoteApi
            .sendRemoteKeyCombo(hostNow.host_id, targetNow.id, targetIsMac ? "cmd+]" : "alt+right")
            .catch(() => {});
        }
      } else if (kind === 5) {
        void remoteApi
          .sendRemoteKeyCombo(hostNow.host_id, targetNow.id, "mission_control")
          .catch(() => {});
      } else if (kind === 6) {
        void remoteApi
          .sendRemoteKeyCombo(
            hostNow.host_id,
            targetNow.id,
            targetIsMac ? "ctrl+down" : "mission_control"
          )
          .catch(() => {});
      } else if (kind === 7) {
        if (value < -0.05) {
          void remoteApi
            .sendRemoteKeyCombo(
              hostNow.host_id,
              targetNow.id,
              targetIsMac ? "ctrl+left" : "ctrl+win+left"
            )
            .catch(() => {});
        } else if (value > 0.05) {
          void remoteApi
            .sendRemoteKeyCombo(
              hostNow.host_id,
              targetNow.id,
              targetIsMac ? "ctrl+right" : "ctrl+win+right"
            )
            .catch(() => {});
        }
      } else if (kind === 8) {
        void remoteApi
          .sendRemoteKeyCombo(hostNow.host_id, targetNow.id, targetIsMac ? "f4" : "start_menu")
          .catch(() => {});
      } else if (kind === 9) {
        void remoteApi
          .sendRemoteKeyCombo(hostNow.host_id, targetNow.id, "show_desktop")
          .catch(() => {});
      } else if (kind === 10) {
        void remoteApi
          .sendRemoteKeyCombo(hostNow.host_id, targetNow.id, targetIsMac ? "ctrl+cmd+d" : "space")
          .catch(() => {});
      }
    };

    winAny.__kukuOnNativeTrackpadGesture = (
      kind,
      phase,
      value,
      auxValue,
      altKey,
      clientX,
      clientY
    ) => {
      if (kind !== 0) {
        lastNativeTrackpadEventAtRef.current = performance.now();
      }
      dispatchTrackpadGestureToHost(kind, phase, value, auxValue, altKey, clientX, clientY);
    };

    // WebKit DOM `GestureEvent` (`gesturestart` / `gesturechange` / `gestureend`) fallback for
    // Safari Web controller and iPadOS Magic Keyboard trackpad when no direct screen touch is active.
    let lastDomGestureScale = 1;
    let lastDomGestureRot = 0;
    const onTrackDirectTouch = (te: TouchEvent) => {
      activeDirectTouchCountRef.current = te.touches ? te.touches.length : 0;
    };
    const onWebKitGestureStart = (ge: Event) => {
      if (activeDirectTouchCountRef.current > 0) return;
      if (performance.now() - lastNativeTrackpadEventAtRef.current < 250) return;
      const g = ge as Event & {
        scale?: number;
        rotation?: number;
        altKey?: boolean;
        clientX?: number;
        clientY?: number;
      };
      const cx = Number(g.clientX ?? 0);
      const cy = Number(g.clientY ?? 0);
      if (!isClientPointOnRemoteStage(cx, cy)) return;
      ge.preventDefault();
      lastDomGestureScale = typeof g.scale === "number" && g.scale > 0.01 ? g.scale : 1;
      lastDomGestureRot = typeof g.rotation === "number" ? g.rotation : 0;
      dispatchTrackpadGestureToHost(1, 1, 0, 0, Boolean(g.altKey), cx, cy);
    };
    const onWebKitGestureChange = (ge: Event) => {
      if (activeDirectTouchCountRef.current > 0) return;
      if (performance.now() - lastNativeTrackpadEventAtRef.current < 250) return;
      const g = ge as Event & {
        scale?: number;
        rotation?: number;
        altKey?: boolean;
        clientX?: number;
        clientY?: number;
      };
      const cx = Number(g.clientX ?? 0);
      const cy = Number(g.clientY ?? 0);
      if (!isClientPointOnRemoteStage(cx, cy)) return;
      ge.preventDefault();
      const curScale = typeof g.scale === "number" && g.scale > 0.01 ? g.scale : lastDomGestureScale;
      const dScale = (curScale - lastDomGestureScale) / Math.max(0.01, lastDomGestureScale);
      lastDomGestureScale = curScale;
      if (Math.abs(dScale) >= 0.001) {
        dispatchTrackpadGestureToHost(1, 2, dScale, 0, Boolean(g.altKey), cx, cy);
      }
      const curRot = typeof g.rotation === "number" ? g.rotation : lastDomGestureRot;
      const dRot = -(curRot - lastDomGestureRot);
      lastDomGestureRot = curRot;
      if (Math.abs(dRot) >= 0.15 && !g.altKey) {
        dispatchTrackpadGestureToHost(2, 2, dRot, 0, false, cx, cy);
      }
    };
    const onWebKitGestureEnd = (ge: Event) => {
      if (activeDirectTouchCountRef.current > 0) return;
      if (performance.now() - lastNativeTrackpadEventAtRef.current < 250) return;
      const g = ge as Event & { altKey?: boolean; clientX?: number; clientY?: number };
      const cx = Number(g.clientX ?? 0);
      const cy = Number(g.clientY ?? 0);
      lastDomGestureScale = 1;
      lastDomGestureRot = 0;
      if (!isClientPointOnRemoteStage(cx, cy)) return;
      ge.preventDefault();
      dispatchTrackpadGestureToHost(1, 3, 0, 0, Boolean(g.altKey), cx, cy);
    };

    window.addEventListener("touchstart", onTrackDirectTouch, { passive: true });
    window.addEventListener("touchend", onTrackDirectTouch, { passive: true });
    window.addEventListener("touchcancel", onTrackDirectTouch, { passive: true });
    window.addEventListener("gesturestart", onWebKitGestureStart as EventListener, {
      passive: false,
    });
    window.addEventListener("gesturechange", onWebKitGestureChange as EventListener, {
      passive: false,
    });
    window.addEventListener("gestureend", onWebKitGestureEnd as EventListener, {
      passive: false,
    });

    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("keyup", onKeyUp);
    window.addEventListener("blur", onBlur);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      releaseAllHeldKeysRef.current = null;
      promoteHybridMetaForPointerRef.current = null;
      delete winAny.__kukuOnNativeHardwareKey;
      delete winAny.__kukuOnNativeTrackpadGesture;
      window.removeEventListener("touchstart", onTrackDirectTouch);
      window.removeEventListener("touchend", onTrackDirectTouch);
      window.removeEventListener("touchcancel", onTrackDirectTouch);
      window.removeEventListener("gesturestart", onWebKitGestureStart as EventListener);
      window.removeEventListener("gesturechange", onWebKitGestureChange as EventListener);
      window.removeEventListener("gestureend", onWebKitGestureEnd as EventListener);
      quickExitRef.current.reset();
      releaseAllHeldKeys();
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keyup", onKeyUp);
      window.removeEventListener("blur", onBlur);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [
    activeKeymap,
    activeHostId,
    activeTargetId,
    activeTargetNodeKind,
    activeIsDesktop,
    macWinKeymapMode,
    smartMacWinMap,
    windowView.kind,
    hasStandaloneReq,
    activeSection,
    exitRelativeMouseLock,
    revealStageToolbarTemporarily,
    showStageHudToast,
  ]);

  // Mount-only native system-key (`WH_KEYBOARD_LL` / macOS event tap) & trackpad gesture event subscriptions.
  // Keeping these listeners bound for the lifetime of `<App />` prevents any async unsubscribed gap across
  // stage re-renders while native low-level keyboard capture is active.
  useEffect(() => {
    const myWinLabel = getCurrentWindowLabel();
    const winAny = window as unknown as {
      __kukuOnNativeHardwareKey?: (
        code: string,
        down: boolean,
        repeat: boolean,
        ctrl: boolean,
        shift: boolean,
        alt: boolean,
        meta: boolean,
        capsLock: boolean,
        numLock?: boolean
      ) => void;
      __kukuOnNativeTrackpadGesture?: (
        kind: number,
        phase: number,
        value: number,
        auxValue: number,
        altKey: boolean,
        clientX: number,
        clientY: number
      ) => void;
    };
    let unlistenNativeSystemKey: (() => void) | undefined;
    let unlistenNativeTrackpad: (() => void) | undefined;
    let disposed = false;

    void listen<{
      windowLabel?: string;
      code: string;
      down: boolean;
      repeat: boolean;
      ctrl: boolean;
      shift: boolean;
      alt: boolean;
      meta: boolean;
      capsLock: boolean;
      numLock?: boolean;
    }>("native-system-key-event", (ev) => {
      const p = ev.payload;
      if (!p || !p.code) return;
      if (myWinLabel && p.windowLabel && p.windowLabel !== myWinLabel) {
        return;
      }
      winAny.__kukuOnNativeHardwareKey?.(
        p.code,
        Boolean(p.down),
        Boolean(p.repeat),
        Boolean(p.ctrl),
        Boolean(p.shift),
        Boolean(p.alt),
        Boolean(p.meta),
        Boolean(p.capsLock),
        typeof p.numLock === "boolean" ? p.numLock : undefined
      );
    }).then((fn) => {
      if (disposed) {
        fn();
      } else {
        unlistenNativeSystemKey = fn;
      }
    });

    void listen<{
      windowLabel?: string;
      kind: number;
      phase: number;
      value: number;
      auxValue: number;
      altKey: boolean;
      clientX: number;
      clientY: number;
    }>("native-trackpad-gesture-event", (ev) => {
      const p = ev.payload;
      if (!p || typeof p.kind !== "number") return;
      if (myWinLabel && p.windowLabel && p.windowLabel !== myWinLabel) {
        return;
      }
      winAny.__kukuOnNativeTrackpadGesture?.(
        p.kind,
        Number(p.phase ?? 0),
        Number(p.value ?? 0),
        Number(p.auxValue ?? 0),
        Boolean(p.altKey),
        Number(p.clientX ?? 0),
        Number(p.clientY ?? 0)
      );
    }).then((fn) => {
      if (disposed) {
        fn();
      } else {
        unlistenNativeTrackpad = fn;
      }
    });

    return () => {
      disposed = true;
      unlistenNativeSystemKey?.();
      unlistenNativeTrackpad?.();
    };
  }, []);

  // Dedicated native system shortcut & trackpad capture state machine:
  // - Never sends spurious `setNativeSystemKeyCapture(false)` during intermediate React dependency updates;
  // - Re-arms on `window` `"focus"` (e.g. clicking directly back onto `<canvas>` when `activeElement` stays `body`);
  // - Uses `flavorInfo.os_platform` before `isMobileClient()` so narrow (<760px) desktop windows keep `WH_KEYBOARD_LL`.
  useEffect(() => {
    const winAny = window as unknown as {
      __KUKU_ANDROID_UI__?: { setRemoteStageCaptureActive?: (active: boolean) => void };
    };
    const stageVisible =
      windowView.kind === "vm" ||
      hasStandaloneReq ||
      (windowView.kind === "main" && activeSection === "stage");
    const shouldCaptureNativeHwKeys = Boolean(
      !activeKeymap &&
        activeHostId &&
        activeTargetId &&
        !viewOnlyMode &&
        stageVisible
    );

    const syncDesktopSystemKeyCapture = (overrideActiveEl?: Element | null) => {
      const activeEl =
        overrideActiveEl !== undefined
          ? overrideActiveEl
          : typeof document !== "undefined"
          ? document.activeElement
          : null;
      const effectiveCapture =
        shouldCaptureNativeHwKeys && !windowBlurredForGrabRef.current && !document.hidden;
      winAny.__KUKU_ANDROID_UI__?.setRemoteStageCaptureActive?.(
        effectiveCapture && !isLocalEditableElement(activeEl)
      );

      const knownOs = flavorInfoRef.current?.os_platform;
      const isDesktopOs = knownOs
        ? knownOs === "windows" || knownOs === "macos" || knownOs === "linux"
        : !isMobileClient();
      const isIosOs = knownOs ? knownOs === "ios" : isIosClient();

      // Keep desktop OS native hooks (`WH_KEYBOARD_LL` / macOS tap) armed across transient
      // WebView2 blur transitions so returning via Alt+Tab / Esc / taskbar never races unhooked;
      // the native hook itself gates interception strictly on foreground HWND ownership.
      const desktopCaptureReady =
        shouldCaptureNativeHwKeys && !document.hidden && !isEditableElement(activeEl);
      const allowDesktopGrab = Boolean(
        (isDesktopOs &&
          desktopCaptureReady &&
          activeIsDesktop &&
          stageShortcutPrefs.captureSystemShortcuts) ||
          (isIosOs &&
            effectiveCapture &&
            stageShortcutPrefs.captureSystemShortcuts &&
            !isEditableElement(activeEl))
      );
      if (lastSentSystemKeyGrabRef.current !== allowDesktopGrab) {
        lastSentSystemKeyGrabRef.current = allowDesktopGrab;
        void remoteApi.setNativeSystemKeyCapture(allowDesktopGrab);
      }

      const allowTrackpadGrab = Boolean(
        effectiveCapture &&
          (activeIsDesktop || stageShortcutPrefs.trackpadGesturePassthrough)
      );
      if (lastSentTrackpadGrabRef.current !== allowTrackpadGrab) {
        lastSentTrackpadGrabRef.current = allowTrackpadGrab;
        void remoteApi.setNativeTrackpadCapture(allowTrackpadGrab);
      }
    };

    syncDesktopSystemKeyCapture();

    const onWindowFocusForGrab = () => {
      windowBlurredForGrabRef.current = false;
      lastSentSystemKeyGrabRef.current = null;
      lastSentTrackpadGrabRef.current = null;
      syncDesktopSystemKeyCapture();
    };
    const onWindowBlurForGrab = () => {
      windowBlurredForGrabRef.current = true;
      syncDesktopSystemKeyCapture();
    };
    const onPointerDownForGrab = () => {
      if (
        (windowBlurredForGrabRef.current || lastSentSystemKeyGrabRef.current === false) &&
        !document.hidden
      ) {
        windowBlurredForGrabRef.current = false;
        lastSentSystemKeyGrabRef.current = null;
        lastSentTrackpadGrabRef.current = null;
        syncDesktopSystemKeyCapture();
        queueMicrotask(() => syncDesktopSystemKeyCapture());
      }
    };
    const onFocusInForGrab = (ev: FocusEvent) => {
      if (!document.hidden) {
        windowBlurredForGrabRef.current = false;
      }
      syncDesktopSystemKeyCapture(ev.target instanceof Element ? ev.target : undefined);
    };
    const onFocusOutForGrab = (ev: FocusEvent) => {
      const nextEl = ev.relatedTarget instanceof Element ? ev.relatedTarget : null;
      syncDesktopSystemKeyCapture(nextEl);
      queueMicrotask(() => syncDesktopSystemKeyCapture());
    };
    const onVisibilityForGrab = () => {
      if (document.hidden) {
        windowBlurredForGrabRef.current = true;
      } else {
        windowBlurredForGrabRef.current = false;
        lastSentSystemKeyGrabRef.current = null;
        lastSentTrackpadGrabRef.current = null;
      }
      syncDesktopSystemKeyCapture();
    };

    window.addEventListener("focus", onWindowFocusForGrab);
    window.addEventListener("blur", onWindowBlurForGrab);
    window.addEventListener("pointerdown", onPointerDownForGrab, { passive: true });
    document.addEventListener("focusin", onFocusInForGrab);
    document.addEventListener("focusout", onFocusOutForGrab);
    document.addEventListener("visibilitychange", onVisibilityForGrab);
    return () => {
      window.removeEventListener("focus", onWindowFocusForGrab);
      window.removeEventListener("blur", onWindowBlurForGrab);
      window.removeEventListener("pointerdown", onPointerDownForGrab);
      document.removeEventListener("focusin", onFocusInForGrab);
      document.removeEventListener("focusout", onFocusOutForGrab);
      document.removeEventListener("visibilitychange", onVisibilityForGrab);
    };
  }, [
    activeKeymap,
    activeHostId,
    activeTargetId,
    activeIsDesktop,
    viewOnlyMode,
    stageShortcutPrefs.captureSystemShortcuts,
    stageShortcutPrefs.trackpadGesturePassthrough,
    flavorInfo?.os_platform,
    windowView.kind,
    hasStandaloneReq,
    activeSection,
  ]);

  // Unmount-only failsafe release for native system-key and trackpad hooks.
  useEffect(() => {
    return () => {
      lastSentSystemKeyGrabRef.current = null;
      lastSentTrackpadGrabRef.current = null;
      const winAny = window as unknown as {
        __KUKU_ANDROID_UI__?: { setRemoteStageCaptureActive?: (active: boolean) => void };
      };
      winAny.__KUKU_ANDROID_UI__?.setRemoteStageCaptureActive?.(false);
      void remoteApi.setNativeSystemKeyCapture(false);
      void remoteApi.setNativeTrackpadCapture(false);
    };
  }, []);
  const [windowDocVisible, setWindowDocVisible] = useState<boolean>(() =>
    typeof document === "undefined" ? true : !document.hidden
  );

  useEffect(() => {
    if (typeof document === "undefined") return;
    let hideTimer = 0;
    const onVis = () => {
      if (hideTimer) {
        window.clearTimeout(hideTimer);
        hideTimer = 0;
      }
      if (!document.hidden) {
        setWindowDocVisible(true);
      } else {
        // Pause stream cleanly after 900ms hidden (e.g. Windows close-to-tray `win.hide()`) so
        // hidden WebView2 stops decoding frames in the background and resumes cleanly on reopen!
        hideTimer = window.setTimeout(() => {
          hideTimer = 0;
          if (document.hidden) {
            setWindowDocVisible(false);
          }
        }, 900);
      }
    };
    document.addEventListener("visibilitychange", onVis);
    return () => {
      if (hideTimer) window.clearTimeout(hideTimer);
      document.removeEventListener("visibilitychange", onVis);
    };
  }, []);

  useEffect(() => {
    if (typeof window === "undefined") return;
    let disposed = false;
    let unlistenHostPip: (() => void) | null = null;
    const applySysPip = (active: boolean) => {
      inSystemPipRef.current = active;
      setInSystemPip(active);
      document.documentElement.dataset.systemPip = active ? "1" : "0";
      if (active) {
        setWindowDocVisible(true);
      }
    };
    const onSysPip = (ev: Event) => {
      applySysPip(Boolean((ev as CustomEvent<{ active?: boolean }>).detail?.active));
    };
    window.addEventListener("kuku-system-pip", onSysPip);
    void listen<{ active?: boolean }>("kuku-system-pip", (ev) => {
      applySysPip(Boolean(ev.payload?.active));
    })
      .then((unlisten) => {
        if (disposed) {
          unlisten();
        } else {
          unlistenHostPip = unlisten;
        }
      })
      .catch(() => {});
    return () => {
      disposed = true;
      unlistenHostPip?.();
      window.removeEventListener("kuku-system-pip", onSysPip);
    };
  }, []);

  useEffect(() => {
    if (!isAndroidMobile && !isIosMobile) return;
    const eligible =
      stageShortcutPrefs.mobileAutoPipOnBackground &&
      windowView.kind === "main" &&
      activeSection === "stage" &&
      Boolean(activeHost?.connected && activeTarget);
    const w = streamStats.w || activeTarget?.resolution[0] || 16;
    const h = streamStats.h || activeTarget?.resolution[1] || 9;
    void remoteApi
      .setAndroidAutoPipState(eligible, w, h, eligible ? activeHost?.host_id ?? null : null)
      .catch(() => {});
  }, [
    isAndroidMobile,
    isIosMobile,
    stageShortcutPrefs.mobileAutoPipOnBackground,
    windowView.kind,
    activeSection,
    activeHost?.host_id,
    activeHost?.connected,
    activeTarget,
    streamStats.w,
    streamStats.h,
  ]);

  const streamShouldRun =
    (windowDocVisible || inSystemPip) &&
    (windowView.kind === "vm" ||
      Boolean(standaloneReq) ||
      (windowView.kind === "main" && (activeSection === "stage" || miniPipOpen)));

  useEffect(() => {
    autoHideCursorRef.current = autoHideCursor;
    try {
      window.localStorage.setItem("kuku.remote.autoHideCursor.v2", autoHideCursor ? "1" : "0");
    } catch {
      // ignore storage quota
    }
    if (!autoHideCursor) {
      if (cursorHideTimerRef.current) {
        window.clearTimeout(cursorHideTimerRef.current);
        cursorHideTimerRef.current = 0;
      }
      if (isMobileClient() && activeIsDesktop && desktopTouchMode === "trackpad" && !virtualCursorRef.current.visible) {
        virtualCursorRef.current = { ...virtualCursorRef.current, visible: true };
        setVirtualCursor(virtualCursorRef.current);
      }
    }
  }, [autoHideCursor, activeIsDesktop, desktopTouchMode]);

  useEffect(() => {
    if (!stageShortcutPrefs.spacebarHandPan && (spacePanHeldRef.current || spacePanHeld)) {
      spacePanHeldRef.current = false;
      setSpacePanHeld(false);
    }
  }, [stageShortcutPrefs.spacebarHandPan, spacePanHeld]);

  // Reset per-host decoder failure guard & cursor state only when switching host
  useEffect(() => {
    h264RuntimeFailedRef.current = false;
    hevcRuntimeFailedRef.current = false;
    setLiveSpeedKbps(0);
    setRemoteCursorCss("default");
    if (virtualCursorDomRef.current) {
      virtualCursorDomRef.current.style.visibility = "visible";
    }
    if (activeHostId) {
      setSessionTrafficBytes(remoteApi.getSessionTrafficBytes(activeHostId));
    }
  }, [activeHostId]);

  useEffect(() => {
    const showInitCursor = isMobileClient() && activeIsDesktop && desktopTouchMode === "trackpad";
    virtualCursorRef.current = { x: 0.5, y: 0.5, visible: showInitCursor, dragging: false };
    setVirtualCursor(virtualCursorRef.current);
  }, [activeHostId, activeTargetId, activeIsDesktop, desktopTouchMode]);

  const activeSupportsHideHostCursor =
    Boolean(activeIsDesktop) &&
    activeTarget?.capabilities.desktop?.supports_hide_host_cursor !== false;

  const effectiveHostCursorHidden =
    hostCursorHidden ||
    (blackoutEnabled && activeSupportsHideHostCursor && !blackoutCursorUncloaked);
  hostCursorHiddenRef.current = effectiveHostCursorHidden;

  useEffect(() => {
    blackoutCursorUncloakedRef.current = false;
    setBlackoutCursorUncloaked(false);
  }, [activeHostId]);

  // Restore saved per-host `hostCursorHidden` preference & auto-reapply on stage entry
  useEffect(() => {
    if (!activeHostId) {
      setHostCursorHidden(false);
      hostCursorHiddenRef.current = false;
      return;
    }
    const savedMap = loadSavedHideHostCursorMap();
    const shouldHide = Boolean(savedMap[activeHostId] && activeSupportsHideHostCursor);
    setHostCursorHidden(shouldHide);
    hostCursorHiddenRef.current =
      shouldHide ||
      (blackoutEnabled && activeSupportsHideHostCursor && !blackoutCursorUncloakedRef.current);
    if (shouldHide && streamShouldRun && activeHostConnected && activeTargetId) {
      void remoteApi
        .setRemoteHostCursorHidden(activeTargetId, true, activeHostId)
        .catch(() => {});
    }
  }, [
    activeHostId,
    activeTargetId,
    activeHostConnected,
    activeSupportsHideHostCursor,
    streamShouldRun,
  ]);

  // Smart Clipboard: automatically register host-side `auto_clipboard` & reconcile timestamps on stage entry / focus / visibility
  useEffect(() => {
    if (!streamShouldRun || !activeHostConnected || !activeHostId || !activeTargetId) {
      return;
    }
    const targetObj = activeTargetObjRef.current;
    if (targetObj?.capabilities?.transfer?.clipboard_sync === false) {
      return;
    }
    void remoteApi
      .setRemoteAutoClipboard(activeHostId, autoClipboard)
      .catch(() => {});
    if (autoClipboard) {
      void reconcileSmartClipboard();
    }

    const captureBlurClipboardSnapshot = () => {
      const blurredAtMs = Date.now();
      lastStageBlurSnapshotRef.current = {
        blurredAtMs,
        localSig: lastStageBlurSnapshotRef.current?.localSig ?? "",
      };
      if (!isMobileClient()) {
        void remoteApi
          .readLocalClipboardBundle(true)
          .then((b) => {
            if (lastStageBlurSnapshotRef.current?.blurredAtMs === blurredAtMs) {
              lastStageBlurSnapshotRef.current = {
                blurredAtMs,
                localSig: computeClipboardContentSignature(b),
              };
            }
          })
          .catch(() => {});
      }
    };

    const onStageWindowFocus = () => {
      if (autoClipboardRef.current) {
        void reconcileSmartClipboard();
      }
    };
    const onStageWindowBlur = () => {
      captureBlurClipboardSnapshot();
    };
    const onDocVisibilityChange = () => {
      if (typeof document === "undefined") return;
      if (document.visibilityState === "visible") {
        if (autoClipboardRef.current) {
          void reconcileSmartClipboard();
        }
      } else {
        captureBlurClipboardSnapshot();
      }
    };

    window.addEventListener("focus", onStageWindowFocus);
    window.addEventListener("blur", onStageWindowBlur);
    document.addEventListener("visibilitychange", onDocVisibilityChange);
    return () => {
      window.removeEventListener("focus", onStageWindowFocus);
      window.removeEventListener("blur", onStageWindowBlur);
      document.removeEventListener("visibilitychange", onDocVisibilityChange);
    };
  }, [
    streamShouldRun,
    activeHostConnected,
    activeHostId,
    activeTargetId,
    autoClipboard,
    stageShortcutPrefs.smartClipboardWindowMinutes,
    reconcileSmartClipboard,
  ]);

  useEffect(() => {
    viewOnlyModeRef.current = viewOnlyMode;
  }, [viewOnlyMode]);

  useEffect(() => {
    cssRotated90Ref.current = cssRotated90;
  }, [cssRotated90]);

  useEffect(() => {
    rightClickModeHeldRef.current = rightClickModeHeld;
  }, [rightClickModeHeld]);

  const prevStreamHostIdRef = useRef<string | null>(null);
  const activeStreamTargetIdInSessionRef = useRef<string | null>(null);
  const subscribedHostInWindowRef = useRef<string | null>(null);
  const streamHotSwitchRef = useRef<{
    hostId: string;
    switchTarget: (nextTargetId: string) => void;
  } | null>(null);

  const hasActiveTarget = Boolean(activeTargetId);
  const activeTargetRunnable =
    activeTargetStatus === "running" || activeTargetStatus === "online";
  const isStoppedRender =
    activeTargetStatus === "stopped" || activeTargetStatus === "failed";
  preserveCanvasPixelsOnDisposeRef.current = Boolean(
    streamShouldRun &&
      !isStoppedRender &&
      activeHostId &&
      activeHostId === prevStreamHostIdRef.current
  );

  // Main stream transport + WebGL CrispFrameRenderer + WebCodecs VideoDecoder effect:
  // Keyed by `activeHostId` (NOT `activeTargetId`!), so switching monitors within the same desktop
  // host hot-switches in <50ms via the companion effect below with ZERO WebSocket/WebGL teardown
  // and ZERO intermediate `kr-stage-placeholder` loading flash!
  useEffect(() => {
    const switchedHost = activeHostId !== prevStreamHostIdRef.current;
    prevStreamHostIdRef.current = activeHostId;

    lastSeqRef.current = 0;
    latestBackendFrameSeqRef.current = 0;
    activePointersRef.current.clear();
    if (switchedHost) {
      activeStreamTargetIdInSessionRef.current = null;
      renderedFramesInSessionRef.current = 0;
      streamDimsRef.current = { w: 0, h: 0 };
      viewportRef.current = DEFAULT_VIEWPORT;
      setViewport(DEFAULT_VIEWPORT);
      if (stageTransformDomRef.current) {
        applyLayoutBoxZoomToElement(stageTransformDomRef.current, DEFAULT_VIEWPORT);
      }
      if (virtualCursorDomRef.current) {
        virtualCursorDomRef.current.style.transform = "scale(1)";
      }
      const savedDisplayPrefs = resolveInitialStageDisplayPrefs(activeHostId);
      const nextViewportState: StageViewportState = {
        scaleMode: savedDisplayPrefs.scaleMode,
        customPhysicalScale: savedDisplayPrefs.customPhysicalScale,
        panOffset: { x: 0, y: 0 },
      };
      stageViewportStateRef.current = nextViewportState;
      setStageViewportState(nextViewportState);
      if (activeHostId) {
        const isDynFps =
          savedDisplayPrefs.userStreamFps == null || savedDisplayPrefs.userStreamFps <= 0;
        const autoCeilFps = Math.min(
          144,
          Math.max(60, activeTargetRefreshRef.current || 60)
        );
        const resolvedFps = isDynFps
          ? autoCeilFps
          : savedDisplayPrefs.userStreamFps!;
        latestQualityConfigRef.current = {
          qualityPreset: savedDisplayPrefs.qualityPreset,
          customBitrateMbps: savedDisplayPrefs.customBitrateMbps,
          userStreamFps: isDynFps ? null : savedDisplayPrefs.userStreamFps,
          targetStreamFps: resolvedFps,
        };
        const savedForce1To1 =
          !isMobileClient() &&
          (savedDisplayPrefs.scaleMode === "actual_1_1" ||
            (savedDisplayPrefs.scaleMode === "custom" &&
              savedDisplayPrefs.customPhysicalScale >= 0.75));
        latestQualityWireOptionsRef.current = {
          ...latestQualityWireOptionsRef.current,
          forceNative1To1: savedForce1To1,
          minAutoShortPx: 0,
        };
        setQualityPreset(savedDisplayPrefs.qualityPreset);
        setTargetStreamFps(isDynFps ? null : savedDisplayPrefs.userStreamFps);
        setCustomBitrateMbps(savedDisplayPrefs.customBitrateMbps);
      }
      setStageStreamHint({ forceNative1To1: false, minAutoShortPx: 0 });
      setHandToolActive(false);
      handToolActiveRef.current = false;
      setSpacePanHeld(false);
      spacePanHeldRef.current = false;
      setStreamStale(false);
      setHasFirstFrame(false);
      setStreamStats({ fps: 0, w: 0, h: 0 });
    } else if (!activeHostConnected) {
      setStreamStats((prev) => (prev.fps === 0 ? prev : { ...prev, fps: 0 }));
    }
    if (!streamShouldRun || !activeHostId || !hasActiveTarget) {
      const prevSubHost = subscribedHostInWindowRef.current;
      const prevSubTarget = activeStreamTargetIdInSessionRef.current;
      if (prevSubHost) {
        subscribedHostInWindowRef.current = null;
        activeStreamTargetIdInSessionRef.current = null;
        // Pause frame transmission ONLY when THIS window previously subscribed to the stream!
        void remoteApi
          .unsubscribeRemoteStream(prevSubHost, prevSubTarget, isDedicatedSlotWindow)
          .catch(() => {});
      }
      return;
    }
    if (
      subscribedHostInWindowRef.current &&
      subscribedHostInWindowRef.current !== activeHostId
    ) {
      const prevSubHost = subscribedHostInWindowRef.current;
      const prevSubTarget = activeStreamTargetIdInSessionRef.current;
      subscribedHostInWindowRef.current = null;
      activeStreamTargetIdInSessionRef.current = null;
      void remoteApi
        .unsubscribeRemoteStream(prevSubHost, prevSubTarget, isDedicatedSlotWindow)
        .catch(() => {});
    }
    if (!activeTargetRunnable || !activeHostConnected) return;

    let cancelled = false;
    let rafId = 0;
    let pollTimer: number | null = null;
    let wsLaggingCheckTimer: number | null = null;
    let firstFrameWatchdogTimer = 0;
    let firstFrameRetryCount = 0;
    if (switchedHost) {
      renderedFramesInSessionRef.current = 0;
    }
    let subscribeDispatched = !switchedHost && Boolean(activeStreamTargetIdInSessionRef.current);
    let negotiatedPreferH264 = false;
    let negotiatedPreferHevc = false;
    let negotiatedFps = Math.max(
      15,
      targetStreamFpsRef.current || activeTargetRefreshRef.current || 60
    );
    let ws: WebSocket | null = null;
    let wsConnected = false;
    let wsOpenedAtMs = 0;
    let lastWsBinaryAtMs = 0;
    let lastWsKeepaliveAtMs = 0;
    let wsLaggingSinceMs = 0;
    let wsHealthySinceMs = 0;
    let wsWedgedRecoveryCount = 0;
    let pendingBuf: ArrayBuffer | null = null;
    let pendingVideoFrame: { frame: VideoFrame; w: number; h: number; seq: number } | null = null;
    let drawScheduled = false;
    let drawScheduledAt = 0;
    let lastWakeKeyframeReqAt = 0;
    let lastVideoPacketAt = 0;
    let lastRgbaFallbackReqAt = 0;
    let midSessionStallStreak = 0;
    let lastMidSessionResubAt = 0;
    let pollingBusy = false;
    let delivered = 0;
    let windowStart = performance.now();
    let lastFrameAt = performance.now();
    const startedAt = performance.now();
    let renderer: CrispFrameRenderer | null = null;
    let h264Decoder: HardwareH264StreamDecoder | null = null;
    const audioPlayer = new RemoteAudioStreamPlayer(
      remoteAudioEnabledRef.current && !bossMutedRef.current
    );
    activeAudioPlayerRef.current = audioPlayer;

    const getRenderer = (): CrispFrameRenderer | null => {
      const canvas = canvasRef.current;
      if (!canvas) return null;
      if (renderer && !renderer.isBoundTo(canvas)) {
        const next = new CrispFrameRenderer(canvas, canvasForce2dRef.current);
        renderer.transferStateTo(next, true);
        renderer.dispose();
        renderer = next;
        lastSeqRef.current = 0;
        void remoteApi.requestRemoteKeyframe(activeHostId).catch(() => {});
      } else if (!renderer) {
        renderer = new CrispFrameRenderer(canvas, canvasForce2dRef.current);
      }
      if (renderer.needsCanvasRemount()) {
        const nowRemount = performance.now();
        if (nowRemount - lastCanvasRemountAtRef.current >= 320) {
          lastCanvasRemountAtRef.current = nowRemount;
          canvasWebglRemountStreakRef.current += 1;
          if (canvasWebglRemountStreakRef.current >= 2) {
            canvasForce2dRef.current = true;
          }
          logDiag(
            "warn",
            "video.canvas",
            `remounting stage canvas after WebGL context loss streak=${canvasWebglRemountStreakRef.current} force2d=${canvasForce2dRef.current}`
          );
          setCanvasRemountKey((prev) => prev + 1);
          void remoteApi.requestRemoteKeyframe(activeHostId).catch(() => {});
        }
        return null;
      }
      canvasWebglRemountStreakRef.current = 0;
      activeRendererRef.current = renderer;
      renderer.setPixelated(wantPixelatedRef.current);
      renderer.setMinimapCanvas(wantMinimapVisibleRef.current ? minimapCanvasRef.current : null);
      return renderer;
    };
    rebindCanvasBridgeRef.current = () => {
      getRenderer();
    };

    let firstFrameNotified = !switchedHost && renderedFramesInSessionRef.current > 0;
    const clearFirstFrameWatchdog = () => {
      if (firstFrameWatchdogTimer) {
        window.clearTimeout(firstFrameWatchdogTimer);
        firstFrameWatchdogTimer = 0;
      }
    };
    const maybeFailoverZeroFrameDirectP2p = (nowPerf: number): boolean => {
      if (
        cancelled ||
        hasFirstFrameRef.current ||
        renderedFramesInSessionRef.current > 0 ||
        lastSeqRef.current > 0 ||
        nowPerf - startedAt < 5500
      ) {
        return false;
      }
      const curHost = activeHostObjRef.current;
      const curTransport = liveTransportKindRef.current ?? curHost?.transport_kind;
      if (
        !curHost?.connected ||
        curHost.host_id !== activeHostId ||
        curTransport !== "direct_p2p" ||
        isZeroFrameRelayFailoverActive(activeHostId) ||
        zeroFrameRelayFailoverPromiseRef.current?.hostId === activeHostId
      ) {
        return false;
      }
      const curTarget =
        curHost.targets.find((tg) => tg.id === activeTargetIdRef.current) ??
        activeTargetObjRef.current;
      const missingPermHint =
        curTarget?.capabilities?.mcp?.missing_permissions_hint?.trim() ?? "";
      if (
        missingPermHint &&
        /(?:screen\s*recording|screen\s*capture|\u5c4f\u5e55\u5f55\u5236|\u5f55\u5c4f)/i.test(
          missingPermHint
        )
      ) {
        return false;
      }
      const isCloudSignedIn = Boolean(accountLatestRef.current?.signed_in);
      const activeRelayId = selectedSelfHostedLatestRef.current;
      const hasActiveSelfHostedRelay =
        activeRelayId !== OFFICIAL_RELAY_OVERRIDE_ID &&
        (Boolean(privateCloudLatestRef.current?.enabled) ||
          selfHostedNodesLatestRef.current.some((node) =>
            Boolean(node.ws_url?.trim() || node.https_url?.trim())
          ));
      if (!isCloudSignedIn && !hasActiveSelfHostedRelay) {
        zeroFrameRelayFailoverHostRef.current = {
          hostId: activeHostId,
          untilMs: Date.now() + ZERO_FRAME_RELAY_FAILOVER_COOLDOWN_MS,
        };
        return false;
      }
      zeroFrameRelayFailoverHostRef.current = {
        hostId: activeHostId,
        untilMs: Date.now() + ZERO_FRAME_RELAY_FAILOVER_COOLDOWN_MS,
      };
      logDiag(
        "warn",
        "video.watchdog",
        `zero-frame direct_p2p persisted ${Math.round(nowPerf - startedAt)}ms; auto-failing over to relay`
      );
      void triggerZeroFrameRelayFailoverRef.current?.(
        activeHostId,
        activeTargetIdRef.current
      );
      return true;
    };
    const armFirstFrameWatchdog = (initialDelayMs = 280) => {
      if (cancelled || renderedFramesInSessionRef.current > 0 || firstFrameWatchdogTimer) return;
      const runFirstFrameCheck = () => {
        firstFrameWatchdogTimer = 0;
        if (cancelled || renderedFramesInSessionRef.current > 0 || !activeHostConnected) return;
        const decodedSoFar = h264Decoder ? h264Decoder.getDecodedFrameCount() : 0;
        if (decodedSoFar > 0 && renderedFramesInSessionRef.current > 0) return;
        firstFrameRetryCount += 1;
        if (
          firstFrameRetryCount >= 14 &&
          maybeFailoverZeroFrameDirectP2p(performance.now())
        ) {
          return;
        }
        void remoteApi.requestRemoteKeyframe(activeHostId).catch(() => {});
        const curTid = activeTargetIdRef.current;
        if ((firstFrameRetryCount === 8 || firstFrameRetryCount === 16) && curTid) {
          subscribedHostInWindowRef.current = activeHostId;
          activeStreamTargetIdInSessionRef.current = curTid;
          void remoteApi
            .subscribeRemoteStream(
              activeHostId,
              curTid,
              negotiatedFps,
              negotiatedPreferH264 && !h264RuntimeFailedRef.current,
              negotiatedPreferHevc && !hevcRuntimeFailedRef.current,
              isDedicatedSlotWindow
            )
            .catch(() => {});
        }
        if (firstFrameRetryCount < 16 && !cancelled && renderedFramesInSessionRef.current === 0) {
          firstFrameWatchdogTimer = window.setTimeout(runFirstFrameCheck, 350);
        }
      };
      firstFrameWatchdogTimer = window.setTimeout(runFirstFrameCheck, initialDelayMs);
    };
    const notifyFrameAlive = () => {
      renderedFramesInSessionRef.current += 1;
      midSessionStallStreak = 0;
      clearFirstFrameWatchdog();
      if (!firstFrameNotified) {
        firstFrameNotified = true;
        setHasFirstFrame(true);
      }
      setStreamStale((prev) => (prev ? false : prev));
      if (handoffHoldRef.current && handoffHoldRef.current.hostId === activeHostId) {
        handoffHoldRef.current = null;
        setHandoffHoldState((prev) =>
          prev && prev.hostId === activeHostId ? null : prev
        );
      }
    };

    const recordFrameDelivered = (w: number, h: number) => {
      delivered++;
      if (w > 0 && h > 0) {
        streamDimsRef.current = { w, h };
      }
      const now = performance.now();
      const elapsed = now - windowStart;
      if (elapsed >= 1000) {
        const nextFps = Math.round((delivered * 1000) / elapsed);
        setStreamStats((prev) =>
          prev.fps === nextFps && prev.w === w && prev.h === h
            ? prev
            : { fps: nextFps, w, h }
        );
        delivered = 0;
        windowStart = now;
      } else if (w > 0 && h > 0) {
        setStreamStats((prev) => (prev.w === w && prev.h === h ? prev : { ...prev, w, h }));
      }
    };

    const drawLatest = () => {
      rafId = 0;
      drawScheduled = false;
      drawScheduledAt = 0;
      if (cancelled) return;

      if (pendingVideoFrame) {
        const nextVf = pendingVideoFrame;
        pendingVideoFrame = null;
        if (nextVf.seq > lastSeqRef.current || (nextVf.seq <= 4 && lastSeqRef.current > 16)) {
          lastSeqRef.current = nextVf.seq;
        }
        lastFrameAt = performance.now();
        notifyFrameAlive();
        const glRenderer = getRenderer();
        if (glRenderer) {
          glRenderer.presentAndRetainVideoFrame(nextVf.frame, true, nextVf.w, nextVf.h);
        } else {
          nextVf.frame.close();
        }
        recordFrameDelivered(nextVf.w, nextVf.h);
        return;
      }

      if (!pendingBuf) return;
      const buf = pendingBuf;
      pendingBuf = null;
      if (buf.byteLength < 12) return;
      const dv = new DataView(buf);
      const w = dv.getUint32(0, true);
      const h = dv.getUint32(4, true);
      const seq = dv.getUint32(8, true);
      if (w <= 0 || h <= 0 || buf.byteLength < 12 + w * h * 4) return;
      if (seq === lastSeqRef.current) return;

      lastSeqRef.current = seq;
      lastFrameAt = performance.now();
      notifyFrameAlive();

      const glRenderer = getRenderer();
      if (glRenderer) {
        try {
          glRenderer.render(buf, 12, w, h, true);
        } catch (err) {
          logDiag(
            "warn",
            "video.render",
            `RGBA render failed (${w}x${h}): ${err instanceof Error ? err.message : String(err)}`
          );
        }
      }
      recordFrameDelivered(w, h);
    };

    const ensureH264Decoder = (support: H264CodecSupport): HardwareH264StreamDecoder => {
      if (!h264Decoder) {
        let lastReportedHevc: boolean | null = null;
        let slowHevcStreak = 0;
        let pendingAckSeq = 0;
        let pendingAckDecodeMs = 0;
        let ackFlushScheduled = false;
        const flushCoalescedVideoAck = () => {
          ackFlushScheduled = false;
          if (cancelled || pendingAckSeq <= 0) return;
          const seqToSend = pendingAckSeq;
          const decMsToSend = Math.max(1, Math.round(pendingAckDecodeMs));
          pendingAckSeq = 0;
          const curTel = liveTelemetryRef.current;
          remoteApi.sendRemoteVideoAck(
            activeHostId,
            seqToSend,
            decMsToSend,
            curTel.rxKbps,
            curTel.jitterEmaMs
          );
        };
        h264Decoder = new HardwareH264StreamDecoder(
          support.codec,
          (frame, w, h, seq, decodeMs, pktIsHevc, remainingBacklog) => {
            if (cancelled) {
              frame.close();
              return;
            }
            const tel = liveTelemetryRef.current;
            tel.decodeEmaMs =
              tel.decodeEmaMs > 0
                ? Math.round((tel.decodeEmaMs * 0.75 + decodeMs * 0.25) * 10) / 10
                : Math.round(decodeMs * 10) / 10;
            if (lastReportedHevc !== pktIsHevc) {
              lastReportedHevc = pktIsHevc;
              setActiveCodecLabel(pktIsHevc ? "HEVC / H.265 (Zero-B)" : "H.264 Zero-Delay");
            }
            if (pktIsHevc && !hevcRuntimeFailedRef.current) {
              if (decodeMs >= 34 && remainingBacklog === 0) {
                slowHevcStreak++;
                if (slowHevcStreak >= 6) {
                  hevcRuntimeFailedRef.current = true;
                  logDiag("warn", "video.hevc", `HEVC decode slow (${decodeMs}ms x6), switching to H.264 Zero-Delay`);
                  setActiveCodecLabel("H.264 Zero-Delay");
                  const curTid = activeTargetIdRef.current;
                  if (curTid) {
                    void remoteApi
                      .subscribeRemoteStream(
                        activeHostId,
                        curTid,
                        Math.max(
                          15,
                          targetStreamFpsRef.current || activeTargetRefreshRef.current || 60
                        ),
                        true,
                        false,
                        isDedicatedSlotWindow
                      )
                      .catch(() => {});
                  }
                }
              } else if (decodeMs < 34) {
                slowHevcStreak = 0;
              }
            }
            pendingAckSeq = seq;
            pendingAckDecodeMs = decodeMs;
            if (remainingBacklog === 0 && !ackFlushScheduled) {
              flushCoalescedVideoAck();
            } else if (!ackFlushScheduled) {
              ackFlushScheduled = true;
              queueMicrotask(flushCoalescedVideoAck);
            }
            if (pendingVideoFrame) {
              pendingVideoFrame.frame.close();
            }
            pendingVideoFrame = { frame, w, h, seq };
            const nowDraw = performance.now();
            if (drawScheduled && nowDraw - drawScheduledAt >= 90) {
              if (rafId) {
                cancelAnimationFrame(rafId);
                rafId = 0;
              }
              drawScheduled = false;
              drawScheduledAt = 0;
              drawLatest();
            } else if (!drawScheduled) {
              if (nowDraw - lastFrameAt >= 18.0 || inSystemPipRef.current) {
                drawLatest();
              } else {
                drawScheduled = true;
                drawScheduledAt = nowDraw;
                rafId = requestAnimationFrame(drawLatest);
              }
            }
          },
          () => {
            if (!cancelled) {
              void remoteApi.requestRemoteKeyframe(activeHostId).catch(() => {});
            }
          },
          () => {
            if (cancelled || h264RuntimeFailedRef.current) return;
            h264RuntimeFailedRef.current = true;
            logDiag("error", "video.decoder", "H.264 WebCodecs fatal fallback to RGB565-Fast");
            setActiveCodecLabel("RGB565-Fast");
            const curTid = activeTargetIdRef.current;
            if (curTid) {
              void remoteApi
                .subscribeRemoteStream(
                  activeHostId,
                  curTid,
                  Math.max(
                    15,
                    targetStreamFpsRef.current || activeTargetRefreshRef.current || 60
                  ),
                  false,
                  false,
                  isDedicatedSlotWindow
                )
                .catch(() => {});
            }
          },
          support.hardwareAcceleration,
          !hevcRuntimeFailedRef.current ? support.hevcCodec ?? null : null,
          () => {
            if (cancelled || hevcRuntimeFailedRef.current) return;
            hevcRuntimeFailedRef.current = true;
            setActiveCodecLabel("H.264 Zero-Delay");
            const curTid = activeTargetIdRef.current;
            if (curTid) {
              void remoteApi
                .subscribeRemoteStream(
                  activeHostId,
                  curTid,
                  Math.max(
                    15,
                    targetStreamFpsRef.current || activeTargetRefreshRef.current || 60
                  ),
                  true,
                  false,
                  isDedicatedSlotWindow
                )
                .catch(() => {});
            }
          }
        );
        activeH264DecoderRef.current = h264Decoder;
      }
      return h264Decoder;
    };

    const dispatchStreamSubscribeForTarget = (
      targetIdToSub: string,
      isHotMonitorSwitch: boolean
    ) => {
      if (cancelled || !targetIdToSub) return;
      const support = h264CodecRef.current;
      const isAndroidOrWindowsClient =
        typeof navigator !== "undefined" && /(?:Android|Windows)/i.test(navigator.userAgent);
      const preferH264 = Boolean(support && !h264RuntimeFailedRef.current);
      const preferHevc = Boolean(
        !isAndroidOrWindowsClient && preferH264 && support?.hevcCodec && !hevcRuntimeFailedRef.current
      );
      const hostObj = activeHostObjRef.current;
      const qCfg = latestQualityConfigRef.current;
      const rawDesiredFps = Math.max(
        15,
        qCfg.targetStreamFps || targetStreamFpsRef.current || activeTargetRefreshRef.current || 60
      );
      const autoFpsActive = qCfg.userStreamFps == null;
      const isRelayPath =
        hostObj?.transport_kind === "official_relay" ||
        hostObj?.transport_kind === "self_hosted_relay";
      const reqFps =
        autoFpsActive && (isWebControllerRuntime() || isRelayPath)
          ? Math.min(rawDesiredFps, (hostObj?.rtt_ms ?? 0) >= 150 ? 30 : 60)
          : rawDesiredFps;
      negotiatedPreferH264 = preferH264;
      negotiatedPreferHevc = preferHevc;
      negotiatedFps = reqFps;
      subscribeDispatched = true;
      subscribedHostInWindowRef.current = activeHostId;
      activeStreamTargetIdInSessionRef.current = targetIdToSub;
      if (isHotMonitorSwitch) {
        lastSeqRef.current = 0;
        midSessionStallStreak = 0;
        setStreamStale((prev) => (prev ? false : prev));
        h264Decoder?.resetForResubscribe();
      }
      const { wirePreset: initWirePreset, maxHeightPx: initMaxHeightPx } =
        resolveStreamQualityWire(qCfg.qualityPreset, latestQualityWireOptionsRef.current);
      const initCustomBitrateKbps =
        qCfg.customBitrateMbps != null ? Math.round(qCfg.customBitrateMbps * 1000) : null;
      void remoteApi
        .subscribeRemoteStream(
          activeHostId,
          targetIdToSub,
          reqFps,
          preferH264,
          preferHevc,
          isDedicatedSlotWindow
        )
        .then(() => {
          if (cancelled || activeTargetIdRef.current !== targetIdToSub) return;
          if (!isHotMonitorSwitch) {
            armFirstFrameWatchdog(280);
          }
          const latestQ = latestQualityConfigRef.current;
          const { wirePreset, maxHeightPx } = resolveStreamQualityWire(
            latestQ.qualityPreset,
            latestQualityWireOptionsRef.current
          );
          void remoteApi
            .setRemoteStreamQuality(
              activeHostId,
              targetIdToSub,
              wirePreset,
              reqFps,
              maxHeightPx,
              latestQ.customBitrateMbps != null
                ? Math.round(latestQ.customBitrateMbps * 1000)
                : null,
              latestQ.userStreamFps == null
            )
            .catch(() => {});
          if (isHotMonitorSwitch) {
            void remoteApi.requestRemoteKeyframe(activeHostId).catch(() => {});
          }
          if (relativeMouseLockedRef.current) {
            void remoteApi
              .setRemoteCursorCapture(activeHostId, targetIdToSub, true)
              .catch(() => {});
          }
        })
        .catch(() => {});
      void remoteApi
        .setRemoteStreamQuality(
          activeHostId,
          targetIdToSub,
          initWirePreset,
          reqFps,
          initMaxHeightPx,
          initCustomBitrateKbps,
          autoFpsActive
        )
        .catch(() => {});
    };

    streamHotSwitchRef.current = {
      hostId: activeHostId,
      switchTarget: (nextTargetId: string) => {
        dispatchStreamSubscribeForTarget(nextTargetId, true);
      },
    };

    let codecProbePending = h264CodecRef.current === null;
    const preProbeH264Queue: ArrayBuffer[] = [];

    void probeWebCodecsH264().then((support) => {
      if (cancelled) return;
      codecProbePending = false;
      h264CodecRef.current = support;
      const preferH264 = Boolean(support && !h264RuntimeFailedRef.current);
      if (preferH264 && support) {
        const dec = ensureH264Decoder(support);
        while (preProbeH264Queue.length > 0) {
          const queued = preProbeH264Queue.shift();
          if (queued) {
            dec.decodePacket(queued);
          }
        }
      } else {
        preProbeH264Queue.length = 0;
        setActiveCodecLabel("RGB565-Fast");
      }
      const initialTargetId = activeTargetIdRef.current;
      if (initialTargetId) {
        dispatchStreamSubscribeForTarget(initialTargetId, false);
      }
    });

    let lastTrafficUiSyncAt = 0;
    let bwWindowStart = performance.now();
    let bwWindowBytes = 0;
    let lastPktArriveAt = 0;
    let expectedGapMs = 0;
    const enqueueBuffer = (buf: ArrayBuffer) => {
      if (cancelled) return;
      remoteApi.recordSessionTraffic(activeHostId, buf.byteLength);
      const nowPerf = performance.now();
      bwWindowBytes += buf.byteLength;
      if (lastPktArriveAt > 0 && buf.byteLength > 20) {
        const gap = nowPerf - lastPktArriveAt;
        if (gap >= 2 && gap <= 75) {
          if (expectedGapMs <= 0) {
            expectedGapMs = gap;
          } else {
            const jitterSample = Math.abs(gap - expectedGapMs);
            expectedGapMs = expectedGapMs * 0.85 + gap * 0.15;
            liveTelemetryRef.current.jitterEmaMs = Math.round(
              liveTelemetryRef.current.jitterEmaMs * 0.78 + jitterSample * 0.22
            );
          }
        } else if (gap > 75) {
          expectedGapMs = 0;
          liveTelemetryRef.current.jitterEmaMs = Math.round(
            liveTelemetryRef.current.jitterEmaMs * 0.8
          );
        }
      }
      if (buf.byteLength > 20) {
        lastPktArriveAt = nowPerf;
      }
      const bwElapsed = nowPerf - bwWindowStart;
      if (bwElapsed >= 950) {
        const curKbps = Math.round((bwWindowBytes * 8) / bwElapsed);
        liveTelemetryRef.current.rxKbps = curKbps;
        setLiveSpeedKbps((prev) => (Math.abs(prev - curKbps) < 4 && curKbps > 0 ? prev : curKbps));
        bwWindowBytes = 0;
        bwWindowStart = nowPerf;
      }
      if (nowPerf - lastTrafficUiSyncAt >= 1000) {
        lastTrafficUiSyncAt = nowPerf;
        const nextBytes = remoteApi.getSessionTrafficBytes(activeHostId);
        setSessionTrafficBytes((prev) => (prev === nextBytes ? prev : nextBytes));
      }
      // 7-byte OP_CURSOR_SHAPE_SYNC (0x08) pushed directly over frame_ws (< 1ms latency)
      if (buf.byteLength === 7) {
        const u8 = new Uint8Array(buf);
        if (u8[0] === 0x08) {
          const nextCss = cursorShapeByteToCss(u8[1], u8[2] !== 0);
          if (virtualCursorDomRef.current) {
            virtualCursorDomRef.current.style.visibility =
              nextCss === "none" && !hostCursorHiddenRef.current ? "hidden" : "visible";
          }
          const cv = canvasRef.current;
          if (cv && cv.dataset.desktopCursorMode === "remote") {
            const effectiveCursor =
              !hostCursorHiddenRef.current && nextCss === "none"
                ? "none"
                : nextCss && nextCss !== "none"
                ? nextCss
                : "default";
            if (cv.style.cursor !== effectiveCursor) {
              cv.style.cursor = effectiveCursor;
            }
            const wrap = cv.closest<HTMLElement>(".kr-stage-viewport-wrap");
            if (
              wrap &&
              wrap.dataset.desktopCursorMode === "remote" &&
              wrap.style.cursor !== effectiveCursor
            ) {
              wrap.style.cursor = effectiveCursor;
            }
          }
          setRemoteCursorCss((prev) => (prev === nextCss ? prev : nextCss));
          return;
        }
      }
      // Dedicated low-latency virtual audio stream (`OP_AUDIO_FRAME` = 0x13)
      if (isRemoteAudioPacket(buf)) {
        if (remoteAudioEnabledRef.current && !bossMutedRef.current) {
          audioPlayer.enqueuePacket(buf);
        }
        return;
      }
      if (!subscribeDispatched || buf.byteLength < 12) return;
      const dv = new DataView(buf);
      if (buf.byteLength > 20 && dv.getUint32(0, true) === LIVE_H264_PACKET_MAGIC) {
        const support = h264CodecRef.current;
        if (support && !h264RuntimeFailedRef.current) {
          lastVideoPacketAt = nowPerf;
          const h264Seq = dv.getUint32(12, true);
          if (h264Seq > lastSeqRef.current || (h264Seq <= 4 && lastSeqRef.current > 16)) {
            lastSeqRef.current = h264Seq;
          }
          ensureH264Decoder(support).decodePacket(buf);
        } else if (codecProbePending && !h264RuntimeFailedRef.current) {
          lastVideoPacketAt = nowPerf;
          const flags = dv.getUint32(16, true);
          if ((flags & 1) !== 0) {
            preProbeH264Queue.length = 0;
          }
          if (preProbeH264Queue.length < 16) {
            preProbeH264Queue.push(buf);
          }
        } else {
          h264RuntimeFailedRef.current = true;
          hevcRuntimeFailedRef.current = true;
          const curTid = activeTargetIdRef.current;
          if (nowPerf - lastRgbaFallbackReqAt >= 1200 && curTid) {
            lastRgbaFallbackReqAt = nowPerf;
            void remoteApi
              .subscribeRemoteStream(
                activeHostId,
                curTid,
                targetStreamFpsRef.current,
                false,
                false,
                isDedicatedSlotWindow
              )
              .catch(() => {});
          }
        }
        return;
      }
      if (buf.byteLength > 20) {
        lastVideoPacketAt = nowPerf;
      }
      pendingBuf = buf;
      if (drawScheduled && nowPerf - drawScheduledAt >= 90) {
        if (rafId) {
          cancelAnimationFrame(rafId);
          rafId = 0;
        }
        drawScheduled = false;
        drawScheduledAt = 0;
        drawLatest();
      } else if (!drawScheduled) {
        drawScheduled = true;
        drawScheduledAt = nowPerf;
        rafId = requestAnimationFrame(drawLatest);
      }
    };

    const scheduleFallbackPoll = (delayMs = 8) => {
      if (cancelled || wsConnected) return;
      if (pollTimer !== null) {
        window.clearTimeout(pollTimer);
      }
      pollTimer = window.setTimeout(() => {
        pollTimer = null;
        if (cancelled || wsConnected || pollingBusy) return;
        pollingBusy = true;
        remoteApi
          .pollRemoteFrame(activeHostId, lastSeqRef.current)
          .then((raw: unknown) => {
            if (cancelled) return;
            let buf: ArrayBuffer | null = null;
            if (raw instanceof ArrayBuffer) {
              buf = raw;
            } else if (ArrayBuffer.isView(raw)) {
              const view = raw as ArrayBufferView;
              const copy = new Uint8Array(view.byteLength);
              copy.set(new Uint8Array(view.buffer, view.byteOffset, view.byteLength));
              buf = copy.buffer;
            } else if (Array.isArray(raw)) {
              buf = new Uint8Array(raw).buffer;
            }
            if (buf && buf.byteLength >= 12) {
              enqueueBuffer(buf);
              scheduleFallbackPoll(1);
            } else {
              scheduleFallbackPoll(8);
            }
          })
          .catch(() => {
            scheduleFallbackPoll(40);
          })
          .finally(() => {
            pollingBusy = false;
          });
      }, delayMs);
    };

    let wsReconnectTimer = 0;
    let wsReconnectAttempt = 0;
    const scheduleWsReconnect = () => {
      if (cancelled || wsReconnectTimer || wsConnected || wsWedgedRecoveryCount > 2) return;
      const delay = wsReconnectAttempt === 0 ? 220 : wsReconnectAttempt === 1 ? 550 : 1200;
      wsReconnectAttempt = Math.min(wsReconnectAttempt + 1, 6);
      wsReconnectTimer = window.setTimeout(() => {
        wsReconnectTimer = 0;
        if (!cancelled && !wsConnected) {
          void connectWs();
        }
      }, delay);
    };

    const closeWedgedFrameSocket = (reason: string) => {
      if (cancelled) return;
      wsConnected = false;
      wsLaggingSinceMs = 0;
      wsHealthySinceMs = 0;
      wsOpenedAtMs = 0;
      lastWsKeepaliveAtMs = 0;
      if (wsLaggingCheckTimer !== null) {
        window.clearTimeout(wsLaggingCheckTimer);
        wsLaggingCheckTimer = null;
      }
      const staleSocket = ws;
      ws = null;
      if (staleSocket) {
        remoteApi.unregisterLiveFrameSocket(activeHostId, staleSocket);
        staleSocket.onclose = null;
        staleSocket.onerror = null;
        staleSocket.onmessage = null;
        try {
          staleSocket.close();
        } catch {
          // ignore
        }
      }
      wsWedgedRecoveryCount += 1;
      logDiag("warn", "video.frame_ws", reason);
      scheduleFallbackPoll(16);
      scheduleWsReconnect();
    };

    const checkWedgedFrameWs = () => {
      if (cancelled) return;
      const now = performance.now();
      const backendSeq = latestBackendFrameSeqRef.current;
      if (wsConnected) {
        if (backendSeq > lastSeqRef.current) {
          if (lastWsBinaryAtMs > 0 && now - lastWsBinaryAtMs > 1400) {
            wsHealthySinceMs = 0;
            if (
              lastSeqRef.current === 0 ||
              (wsLaggingSinceMs > 0 && now - wsLaggingSinceMs >= 300)
            ) {
              closeWedgedFrameSocket(
                `frame_ws stalled (${Math.round(now - lastWsBinaryAtMs)}ms silent, backendSeq=${backendSeq} > localSeq=${lastSeqRef.current}); falling back to IPC poll`
              );
              return;
            }
          }
          if (wsLaggingSinceMs === 0) {
            wsLaggingSinceMs = now;
            if (wsLaggingCheckTimer === null) {
              wsLaggingCheckTimer = window.setTimeout(() => {
                wsLaggingCheckTimer = null;
                checkWedgedFrameWs();
              }, 350);
            }
          }
        } else {
          wsLaggingSinceMs = 0;
        }
      } else if (
        ws !== null &&
        wsOpenedAtMs > 0 &&
        lastWsBinaryAtMs === 0 &&
        backendSeq > 0 &&
        now - wsOpenedAtMs > 2200
      ) {
        closeWedgedFrameSocket(
          `frame_ws opened ${Math.round(now - wsOpenedAtMs)}ms ago with 0 media packets (backendSeq=${backendSeq}, keepalive=${lastWsKeepaliveAtMs > 0 ? "yes" : "no"}); keeping IPC poll`
        );
      }
    };
    checkWedgedFrameWsRef.current = checkWedgedFrameWs;

    const connectWs = async () => {
      try {
        let socket: WebSocket;
        let authTicket = "";
        if (isWebControllerRuntime()) {
          socket = await remoteApi.openWebFrameSocket(activeHostId);
        } else {
          const { port, ticket } = await remoteApi.issueRemoteFrameWsTicket(
            activeHostId,
            activeTargetIdRef.current,
            isDedicatedSlotWindow
          );
          if (cancelled || !port || !ticket) {
            scheduleFallbackPoll(0);
            scheduleWsReconnect();
            return;
          }
          authTicket = ticket;
          socket = new WebSocket(`ws://127.0.0.1:${port}/stream`);
        }
        socket.binaryType = "arraybuffer";
        ws = socket;
        wsOpenedAtMs = 0;
        lastWsBinaryAtMs = 0;
        lastWsKeepaliveAtMs = 0;
        wsLaggingSinceMs = 0;
        wsHealthySinceMs = 0;

        socket.onopen = () => {
          if (cancelled || ws !== socket) {
            socket.close();
            return;
          }
          wsOpenedAtMs = performance.now();
          if (authTicket) {
            socket.send(JSON.stringify({ op: "auth", ticket: authTicket }));
          }
          if (wsReconnectTimer) {
            window.clearTimeout(wsReconnectTimer);
            wsReconnectTimer = 0;
          }
          armFirstFrameWatchdog(280);
        };

        socket.onmessage = (ev) => {
          if (ev.data instanceof ArrayBuffer) {
            const nowMsg = performance.now();
            if (ev.data.byteLength <= 1) {
              // 0-byte / 1-byte keepalive pings track socket liveness separately without masking missing media packets
              lastWsKeepaliveAtMs = nowMsg;
              return;
            }
            lastWsBinaryAtMs = nowMsg;
            wsLaggingSinceMs = 0;
            if (wsHealthySinceMs === 0) {
              wsHealthySinceMs = nowMsg;
            } else if (wsWedgedRecoveryCount > 0 && nowMsg - wsHealthySinceMs >= 10_000) {
              wsWedgedRecoveryCount = 0;
            }
            if (!wsConnected && ws === socket && !cancelled) {
              wsConnected = true;
              wsReconnectAttempt = 0;
              if (wsReconnectTimer) {
                window.clearTimeout(wsReconnectTimer);
                wsReconnectTimer = 0;
              }
              remoteApi.registerLiveFrameSocket(activeHostId, socket);
              if (pollTimer !== null) {
                window.clearTimeout(pollTimer);
                pollTimer = null;
              }
            }
            enqueueBuffer(ev.data);
          }
        };

        socket.onerror = () => {
          wsConnected = false;
          wsHealthySinceMs = 0;
          remoteApi.unregisterLiveFrameSocket(activeHostId, socket);
          scheduleFallbackPoll(8);
          scheduleWsReconnect();
        };

        socket.onclose = () => {
          remoteApi.unregisterLiveFrameSocket(activeHostId, socket);
          if (ws === socket) {
            wsConnected = false;
            wsHealthySinceMs = 0;
            ws = null;
            if (!cancelled) {
              scheduleFallbackPoll(16);
              scheduleWsReconnect();
            }
          }
        };

        if (socket.readyState === 1 && !wsConnected) {
          socket.onopen?.(new Event("open"));
        }
      } catch {
        scheduleFallbackPoll(0);
        scheduleWsReconnect();
      }
    };

    void connectWs();
    scheduleFallbackPoll(isWebControllerRuntime() ? 1500 : 120);

    const watchdog = window.setInterval(() => {
      if (cancelled) return;
      const now = performance.now();
      if (!activeHostConnected) {
        if (
          !(
            handoffHoldRef.current &&
            handoffHoldRef.current.hostId === activeHostId &&
            Date.now() < handoffHoldRef.current.expiresAt
          )
        ) {
          setStreamStale(true);
        }
        setStreamStats((prev) => (prev.fps === 0 ? prev : { ...prev, fps: 0 }));
        return;
      }
      if (lastSeqRef.current > 0) {
        checkWedgedFrameWs();
        if (now - lastFrameAt > 1300) {
          setStreamStats((prev) => (prev.fps === 0 ? prev : { ...prev, fps: 0 }));
          liveTelemetryRef.current.rxKbps = 0;
          setLiveSpeedKbps((prev) => (prev === 0 ? prev : 0));
          if (isStandaloneSessionRef.current) {
            void refreshHosts();
          }
          const recentPacketsWithoutRender =
            lastVideoPacketAt > lastFrameAt &&
            now - lastVideoPacketAt < 1800 &&
            now - lastFrameAt > 1800;
          const recentInputWithoutRender =
            lastStageUserInputAtRef.current > lastFrameAt &&
            now - lastStageUserInputAtRef.current < 2200 &&
            now - lastFrameAt > 1800;
          if (recentPacketsWithoutRender || recentInputWithoutRender) {
            midSessionStallStreak += 1;
            void remoteApi.requestRemoteKeyframe(activeHostId).catch(() => {});
            if (midSessionStallStreak >= 3) {
              setStreamStale(true);
              const curTid = activeTargetIdRef.current;
              if (now - lastMidSessionResubAt >= 6000 && curTid) {
                lastMidSessionResubAt = now;
                logDiag(
                  "warn",
                  "video.watchdog",
                  `mid-session stall auto-recovery streak=${midSessionStallStreak} pkts=${recentPacketsWithoutRender} input=${recentInputWithoutRender}`
                );
                const qCfg = latestQualityConfigRef.current;
                const resubFps = Math.max(15, qCfg.targetStreamFps || negotiatedFps || 60);
                subscribedHostInWindowRef.current = activeHostId;
                activeStreamTargetIdInSessionRef.current = curTid;
                lastSeqRef.current = 0;
                h264Decoder?.resetForResubscribe();
                void remoteApi
                  .subscribeRemoteStream(
                    activeHostId,
                    curTid,
                    resubFps,
                    negotiatedPreferH264 && !h264RuntimeFailedRef.current,
                    negotiatedPreferHevc && !hevcRuntimeFailedRef.current,
                    isDedicatedSlotWindow
                  )
                  .then(() => {
                    if (cancelled) return;
                    const { wirePreset, maxHeightPx } = resolveStreamQualityWire(
                      qCfg.qualityPreset,
                      latestQualityWireOptionsRef.current
                    );
                    void remoteApi
                      .setRemoteStreamQuality(
                        activeHostId,
                        curTid,
                        wirePreset,
                        resubFps,
                        maxHeightPx,
                        qCfg.customBitrateMbps != null
                          ? Math.round(qCfg.customBitrateMbps * 1000)
                          : null,
                        qCfg.userStreamFps == null
                      )
                      .catch(() => {});
                    void remoteApi.requestRemoteKeyframe(activeHostId).catch(() => {});
                  })
                  .catch(() => {});
              }
            }
          } else if (
            now - lastVideoPacketAt >= 5000 &&
            now - lastStageUserInputAtRef.current >= 5000
          ) {
            midSessionStallStreak = 0;
          }
        }
      } else {
        checkWedgedFrameWs();
        if (now - startedAt >= 5500) {
          maybeFailoverZeroFrameDirectP2p(now);
        }
        if (
          now - startedAt > 4500 &&
          zeroFrameRelayFailoverPromiseRef.current?.hostId !== activeHostId
        ) {
          setStreamStale(true);
        }
      }
    }, 1000);

    const handleForegroundResume = () => {
      if (
        cancelled ||
        !activeHostConnected ||
        (typeof document !== "undefined" && document.hidden)
      ) {
        return;
      }
      if (!wsConnected) {
        wsReconnectAttempt = 0;
        if (wsReconnectTimer) {
          window.clearTimeout(wsReconnectTimer);
          wsReconnectTimer = 0;
        }
        void connectWs();
      }
      if (renderer && renderer.needsCanvasRemount()) {
        getRenderer();
      }
      if (pendingVideoFrame || pendingBuf) {
        if (rafId) {
          cancelAnimationFrame(rafId);
          rafId = 0;
        }
        drawLatest();
      }
      const nowResume = performance.now();
      const curTid = activeTargetIdRef.current;
      if (
        subscribeDispatched &&
        curTid &&
        nowResume - lastFrameAt > 5000 &&
        nowResume - lastMidSessionResubAt >= 4000
      ) {
        lastMidSessionResubAt = nowResume;
        lastWakeKeyframeReqAt = nowResume;
        const qCfg = latestQualityConfigRef.current;
        const resubFps = Math.max(15, qCfg.targetStreamFps || negotiatedFps || 60);
        subscribedHostInWindowRef.current = activeHostId;
        activeStreamTargetIdInSessionRef.current = curTid;
        lastSeqRef.current = 0;
        h264Decoder?.resetForResubscribe();
        void remoteApi
          .subscribeRemoteStream(
            activeHostId,
            curTid,
            resubFps,
            negotiatedPreferH264 && !h264RuntimeFailedRef.current,
            negotiatedPreferHevc && !hevcRuntimeFailedRef.current,
            isDedicatedSlotWindow
          )
          .then(() => {
            if (cancelled) return;
            const { wirePreset, maxHeightPx } = resolveStreamQualityWire(
              qCfg.qualityPreset,
              latestQualityWireOptionsRef.current
            );
            void remoteApi
              .setRemoteStreamQuality(
                activeHostId,
                curTid,
                wirePreset,
                resubFps,
                maxHeightPx,
                qCfg.customBitrateMbps != null ? Math.round(qCfg.customBitrateMbps * 1000) : null,
                qCfg.userStreamFps == null
              )
              .catch(() => {});
            void remoteApi.requestRemoteKeyframe(activeHostId).catch(() => {});
          })
          .catch(() => {});
      } else if (nowResume - lastFrameAt > 1200 && nowResume - lastWakeKeyframeReqAt > 600) {
        lastWakeKeyframeReqAt = nowResume;
        void remoteApi.requestRemoteKeyframe(activeHostId).catch(() => {});
      }
    };
    window.addEventListener("focus", handleForegroundResume);
    if (typeof document !== "undefined") {
      document.addEventListener("visibilitychange", handleForegroundResume);
    }

    const handleWindowUnload = () => {
      clearFirstFrameWatchdog();
      if (ws) {
        const closingSocket = ws;
        ws = null;
        wsConnected = false;
        remoteApi.unregisterLiveFrameSocket(activeHostId, closingSocket);
        closingSocket.onclose = null;
        closingSocket.onerror = null;
        closingSocket.onmessage = null;
        try {
          closingSocket.close();
        } catch {
          // ignore
        }
      }
      if (h264Decoder) {
        if (activeH264DecoderRef.current === h264Decoder) {
          activeH264DecoderRef.current = null;
        }
        h264Decoder.dispose();
        h264Decoder = null;
      }
      if (subscribedHostInWindowRef.current === activeHostId) {
        const prevTid = activeStreamTargetIdInSessionRef.current;
        subscribedHostInWindowRef.current = null;
        activeStreamTargetIdInSessionRef.current = null;
        void remoteApi
          .unsubscribeRemoteStream(activeHostId, prevTid, isDedicatedSlotWindow)
          .catch(() => {});
      }
    };
    window.addEventListener("pagehide", handleWindowUnload);
    window.addEventListener("beforeunload", handleWindowUnload);

    return () => {
      cancelled = true;
      if (streamHotSwitchRef.current?.hostId === activeHostId) {
        streamHotSwitchRef.current = null;
      }
      window.removeEventListener("focus", handleForegroundResume);
      if (typeof document !== "undefined") {
        document.removeEventListener("visibilitychange", handleForegroundResume);
      }
      window.removeEventListener("pagehide", handleWindowUnload);
      window.removeEventListener("beforeunload", handleWindowUnload);
      clearFirstFrameWatchdog();
      window.clearInterval(watchdog);
      if (checkWedgedFrameWsRef.current === checkWedgedFrameWs) {
        checkWedgedFrameWsRef.current = null;
      }
      if (pollTimer !== null) {
        window.clearTimeout(pollTimer);
        pollTimer = null;
      }
      if (wsLaggingCheckTimer !== null) {
        window.clearTimeout(wsLaggingCheckTimer);
        wsLaggingCheckTimer = null;
      }
      if (wsReconnectTimer) window.clearTimeout(wsReconnectTimer);
      if (rafId) cancelAnimationFrame(rafId);
      if (ws) {
        remoteApi.unregisterLiveFrameSocket(activeHostId, ws);
        ws.onclose = null;
        ws.onerror = null;
        ws.onmessage = null;
        try {
          ws.close();
        } catch {
          // ignore
        }
      }
      if (pendingVideoFrame) {
        pendingVideoFrame.frame.close();
        pendingVideoFrame = null;
      }
      rebindCanvasBridgeRef.current = null;
      if (activeAudioPlayerRef.current === audioPlayer) {
        activeAudioPlayerRef.current = null;
      }
      audioPlayer.dispose();
      if (activeH264DecoderRef.current === h264Decoder) {
        activeH264DecoderRef.current = null;
      }
      h264Decoder?.dispose();
      h264Decoder = null;
      if (activeRendererRef.current === renderer) {
        activeRendererRef.current = null;
      }
      renderer?.dispose(preserveCanvasPixelsOnDisposeRef.current);
    };
  }, [
    streamShouldRun,
    activeHostId,
    activeHostConnected,
    hasActiveTarget,
    activeTargetRunnable,
    streamReconnectNonce,
    isDedicatedSlotWindow,
  ]);

  // Companion <50ms hot monitor switch effect:
  // When `activeTargetId` changes on an already-running `activeHostId` stream, immediately switches
  // the remote display subscription while keeping `frame_ws`, `CrispFrameRenderer` (holding the
  // previous monitor's last frame), `HardwareH264StreamDecoder`, and `hasFirstFrame === true` alive!
  useEffect(() => {
    if (!streamShouldRun || !activeHostId || !activeHostConnected || !activeTargetId) {
      return;
    }
    const ctl = streamHotSwitchRef.current;
    if (!ctl || ctl.hostId !== activeHostId) {
      return;
    }
    if (activeStreamTargetIdInSessionRef.current === activeTargetId) {
      return;
    }
    ctl.switchTarget(activeTargetId);
  }, [streamShouldRun, activeHostId, activeHostConnected, activeTargetId]);

  // Cache stage & canvas DOMRects via ResizeObserver + scroll/resize invalidation so 250-1000Hz
  // pointermove events never trigger synchronous DOM layout reflows.
  useEffect(() => {
    const invalidate = () => {
      cachedCanvasRectRef.current = null;
      cachedStageRectRef.current = null;
      cachedWrapRectRef.current = null;
      rebindCanvasBridgeRef.current?.();
    };
    invalidate();
    const rafRebind = requestAnimationFrame(() => {
      rebindCanvasBridgeRef.current?.();
    });
    let ro: ResizeObserver | null = null;
    let invalidateRaf = 0;
    const scheduleInvalidate = () => {
      if (invalidateRaf) return;
      invalidateRaf = window.requestAnimationFrame(() => {
        invalidateRaf = 0;
        invalidate();
      });
    };
    if (typeof ResizeObserver !== "undefined") {
      ro = new ResizeObserver(scheduleInvalidate);
      if (canvasRef.current) ro.observe(canvasRef.current);
      if (stageBoxRef.current) ro.observe(stageBoxRef.current);
      if (stageWrapRef.current) ro.observe(stageWrapRef.current);
    }
    window.addEventListener("resize", invalidate, { passive: true });
    window.addEventListener("scroll", invalidate, { passive: true, capture: true });
    return () => {
      cancelAnimationFrame(rafRebind);
      if (invalidateRaf) cancelAnimationFrame(invalidateRaf);
      ro?.disconnect();
      window.removeEventListener("resize", invalidate);
      window.removeEventListener("scroll", invalidate, true);
    };
  }, [
    activeSection,
    miniPipOpen,
    cssRotated90,
    activeHostId,
    activeTargetId,
  ]);

  const scheduleCursorAutoHide = useCallback(() => {
    if (cursorHideTimerRef.current) {
      window.clearTimeout(cursorHideTimerRef.current);
      cursorHideTimerRef.current = 0;
    }
    if (!autoHideCursorRef.current) return;
    cursorHideTimerRef.current = window.setTimeout(() => {
      cursorHideTimerRef.current = 0;
      const cur = virtualCursorRef.current;
      if (cur.visible && !cur.dragging) {
        virtualCursorRef.current = { ...cur, visible: false };
        setVirtualCursor(virtualCursorRef.current);
      }
    }, 2500);
  }, []);

  const handleCanvasPointer = useCallback(
    (
      phase: "down" | "move" | "up",
      e: React.PointerEvent<HTMLElement>
    ) => {
      if (phase === "down") {
        blurFocusedStageControlElement();
      }
      const canvas = canvasRef.current;
      if (!canvas || !activeHost || !activeTarget) return;
      const nowMs = performance.now();
      if (!viewOnlyModeRef.current) {
        lastStageUserInputAtRef.current = nowMs;
      }
      const refreshRectsNow =
        phase === "down" || nowMs - lastStageRectSampleMsRef.current > 100;
      if (refreshRectsNow || !cachedCanvasRectRef.current) {
        cachedCanvasRectRef.current = canvas.getBoundingClientRect();
      }
      const rect = cachedCanvasRectRef.current;
      if (rect.width <= 0 || rect.height <= 0) return;

      const isRot90: CssStageRotationDeg = cssRotated90Ref.current;
      const rawNx =
        isRot90 === 90
          ? (e.clientY - rect.top) / rect.height
          : isRot90 === -90
          ? (rect.bottom - e.clientY) / rect.height
          : (e.clientX - rect.left) / rect.width;
      const rawNy =
        isRot90 === 90
          ? (rect.right - e.clientX) / rect.width
          : isRot90 === -90
          ? (e.clientX - rect.left) / rect.width
          : (e.clientY - rect.top) / rect.height;
      const nx = Math.min(1, Math.max(0, rawNx));
      const ny = Math.min(1, Math.max(0, rawNy));

      if (activeIsDesktop) {
        const stageEl = stageBoxRef.current ?? canvas;
        const wrapEl = stageWrapRef.current ?? stageEl;
        if (refreshRectsNow || !cachedStageRectRef.current) {
          cachedStageRectRef.current = stageEl.getBoundingClientRect();
        }
        if (refreshRectsNow || !cachedWrapRectRef.current) {
          cachedWrapRectRef.current = wrapEl.getBoundingClientRect();
        }
        if (refreshRectsNow) {
          lastStageRectSampleMsRef.current = nowMs;
        }
        const stageRect = cachedStageRectRef.current;
        const wrapRect = cachedWrapRectRef.current;
        const wrapPadBottom = parseFloat(wrapEl.style.paddingBottom || "0") || 0;
        const wrapPadLeft = parseFloat(wrapEl.style.paddingLeft || "0") || 0;
        const wrapPadRight = parseFloat(wrapEl.style.paddingRight || "0") || 0;
        const innerWrapScreenW = Math.max(120, wrapRect.width - wrapPadLeft - wrapPadRight);
        const innerWrapScreenH = Math.max(120, wrapRect.height - wrapPadBottom);
        const obs = mobileObstacleRef.current;
        const hasOverlayImeObs = obs.bottomObstaclePx > 0 || obs.rightObstaclePx > 0;
        const effBoxW =
          hasOverlayImeObs && obs.effBoxW > 0
            ? obs.effBoxW
            : isRot90 !== 0
            ? stageRect.height
            : stageRect.width;
        const effBoxH =
          hasOverlayImeObs && obs.effBoxH > 0
            ? obs.effBoxH
            : isRot90 !== 0
            ? stageRect.width
            : stageRect.height;
        const rawEffWrapW = isRot90 !== 0 ? innerWrapScreenH : innerWrapScreenW;
        const rawEffWrapH = isRot90 !== 0 ? innerWrapScreenW : innerWrapScreenH;
        const effWrapW = hasOverlayImeObs ? Math.max(rawEffWrapW, obs.effWrapW) : rawEffWrapW;
        const effWrapH = hasOverlayImeObs ? Math.max(rawEffWrapH, obs.effWrapH) : rawEffWrapH;
        const remoteAspect =
          (streamDimsRef.current.w || activeTarget.resolution[0] || 1920) /
          Math.max(1, streamDimsRef.current.h || activeTarget.resolution[1] || 1080);
        const setVp = (next: ViewportTransform, commitReactState = false) => {
          const prev = viewportRef.current;
          const clamped = clampViewport(
            next,
            effBoxW,
            effBoxH,
            effWrapW,
            effWrapH,
            obs.bottomObstaclePx,
            obs.rightObstaclePx
          );
          viewportRef.current = clamped;
          if (stageTransformDomRef.current && !stageMetricsRef.current) {
            applyLayoutBoxZoomToElement(stageTransformDomRef.current, clamped);
          }
          if (virtualCursorDomRef.current) {
            virtualCursorDomRef.current.style.transform = "scale(1)";
          }
          if (
            commitReactState ||
            !stageTransformDomRef.current ||
            (prev.zoom > 1.02) !== (clamped.zoom > 1.02) ||
            Math.abs(committedViewportRef.current.zoom - clamped.zoom) >= 0.05
          ) {
            committedViewportRef.current = clamped;
            setViewport(clamped);
          }
        };
        const updateVirtualCursor = (x: number, y: number, visible: boolean, dragging: boolean) => {
          const clampedX = Math.min(1, Math.max(0, x));
          const clampedY = Math.min(1, Math.max(0, y));
          const prev = virtualCursorRef.current;
          virtualCursorRef.current = { x: clampedX, y: clampedY, visible, dragging };
          lastDesktopFocusNormRef.current = { x: clampedX, y: clampedY };
          lastDesktopPosRef.current = {
            x: Math.round(clampedX * 65535),
            y: Math.round(clampedY * 65535),
          };
          if (virtualCursorDomRef.current) {
            virtualCursorDomRef.current.style.left = `${clampedX * 100}%`;
            virtualCursorDomRef.current.style.top = `${clampedY * 100}%`;
          }
          // Only trigger React state re-render when visibility or drag-ring state changes (0ms 120Hz move!).
          if (prev.visible !== visible || prev.dragging !== dragging || (!virtualCursorDomRef.current && visible)) {
            setVirtualCursor({ x: clampedX, y: clampedY, visible, dragging });
          }
          if (visible && !dragging) {
            scheduleCursorAutoHide();
          }
        };
        const effectiveModifiers = stickyModifiersRef.current | heldEdgeModifiersRef.current;
        const clickBtnMask = rightClickModeHeldRef.current ? 2 : 1;
        const projectDesktopTouchClientNorm = (cx: number, cy: number) => {
          const dm = !isMobileClient() ? stageMetricsRef.current : null;
          return dm
            ? projectClientToStageNorm({
                clientX: cx,
                clientY: cy,
                viewportClientLeft: wrapRect.left,
                viewportClientTop: wrapRect.top,
                viewportClientWidth: wrapRect.width,
                viewportClientHeight: wrapRect.height,
                metrics: dm,
                cssRotated90: isRot90,
              })
            : clientToRemoteNorm(cx, cy, stageRect, viewportRef.current, isRot90);
        };

        // Detect external tablet/phone hardware trackpads (e.g. Vivo Pad5 Pro Magic Keyboard,
        // Android `TouchpadInputMapper`) where hover moves arrive as `pointerType === "mouse"`,
        // while tap-to-click / physical clickpad presses arrive as `pointerType === "touch"`
        // (`TOOL_TYPE_FINGER`) right at the hovered mouse cursor.
        const winPtrFlags = window as unknown as {
          __kukuExternalTrackpadTouchActive?: boolean;
          __kukuExternalTrackpadButtons?: number;
        };
        let isExternalTrackpadTouchClick = false;
        if (e.pointerType === "touch") {
          if (hardwareTrackpadPointerIdRef.current === e.pointerId) {
            isExternalTrackpadTouchClick = true;
            if (phase === "up") {
              hardwareTrackpadPointerIdRef.current = null;
            }
          } else if (phase === "down" && touchGestureRef.current.pointers.size === 0) {
            const hoverSnap = lastHardwareMouseHoverRef.current;
            const nearHoveredCursor =
              hoverSnap.at > 0 &&
              nowMs - hoverSnap.at <= 3000 &&
              Math.hypot(e.clientX - hoverSnap.clientX, e.clientY - hoverSnap.clientY) <= 32;
            if (Boolean(winPtrFlags.__kukuExternalTrackpadTouchActive) || nearHoveredCursor) {
              hardwareTrackpadPointerIdRef.current = e.pointerId;
              isExternalTrackpadTouchClick = true;
            }
          }
        }

        // ---- KuKu-Remote Mobile/Tablet Touch Control (Trackpad + Direct Touch + Pinch Zoom) ----
        if (e.pointerType === "touch" && !isExternalTrackpadTouchClick) {
          const g = touchGestureRef.current;
          const clearLongPress = () => {
            if (g.longPressTimer) {
              window.clearTimeout(g.longPressTimer);
              g.longPressTimer = 0;
            }
          };

          if (phase === "down") {
            capturePointerSafe(e.currentTarget, e.pointerId);
            g.pointers.set(e.pointerId, {
              x: e.clientX,
              y: e.clientY,
              startX: e.clientX,
              startY: e.clientY,
              downAt: performance.now(),
            });

            if (g.pointers.size === 2) {
              clearLongPress();
              if (g.doubleTapDragging) {
                g.doubleTapDragging = false;
                const vc = virtualCursorRef.current;
                updateVirtualCursor(vc.x, vc.y, desktopTouchMode === "trackpad", false);
                if (!viewOnlyModeRef.current) {
                  void remoteApi.sendRemotePointer(
                    activeHost.host_id,
                    false,
                    0,
                    Math.round(vc.x * 65535),
                    Math.round(vc.y * 65535)
                  );
                }
              }
              if (g.directDownActive) {
                g.directDownActive = false;
                if (!viewOnlyModeRef.current) {
                  void remoteApi.sendRemotePointer(
                    activeHost.host_id,
                    false,
                    0,
                    lastDesktopPosRef.current.x,
                    lastDesktopPosRef.current.y
                  );
                }
              }
              g.touchActionMode = "idle";
              const pts = Array.from(g.pointers.values());
              const initDist = Math.hypot(pts[1].x - pts[0].x, pts[1].y - pts[0].y);
              const initMidX = (pts[0].x + pts[1].x) / 2;
              const initMidY = (pts[0].y + pts[1].y) / 2;
              g.twoFingerActive = true;
              g.twoFingerMode = desktopTouchMode === "touch" ? "pinch_pan" : "undecided";
              g.twoFingerDownAt = performance.now();
              g.twoFingerMoved = 0;
              g.initDist = initDist;
              g.initMidX = initMidX;
              g.initMidY = initMidY;
              g.prevDist = initDist;
              g.prevMidX = initMidX;
              g.prevMidY = initMidY;
              return;
            }

            if (viewOnlyModeRef.current) return;

            if (g.pointers.size === 1) {
              g.moved = false;
              g.longPressed = false;
              g.twoFingerActive = false;
              g.twoFingerMode = "undecided";

              if (desktopTouchMode === "trackpad") {
                const vc = virtualCursorRef.current;
                const now = performance.now();
                if (now - g.lastTapAt < 300) {
                  // KuKu-Remote double-tap-and-drag: immediately press Left Mouse for smooth window drag/text selection!
                  g.doubleTapDragging = true;
                  g.lastTapAt = 0;
                  updateVirtualCursor(vc.x, vc.y, true, true);
                  void remoteApi.sendRemotePointer(
                    activeHost.host_id,
                    false,
                    clickBtnMask,
                    Math.round(vc.x * 65535),
                    Math.round(vc.y * 65535)
                  );
                } else {
                  updateVirtualCursor(vc.x, vc.y, true, false);
                  clearLongPress();
                  g.longPressTimer = window.setTimeout(() => {
                    g.longPressTimer = 0;
                    if (!g.moved && g.pointers.size === 1 && !g.twoFingerActive) {
                      g.longPressed = true;
                      navigator.vibrate?.(18);
                      const cur = virtualCursorRef.current;
                      const px = Math.round(cur.x * 65535);
                      const py = Math.round(cur.y * 65535);
                      void remoteApi.sendRemotePointer(activeHost.host_id, false, 2, px, py).then(() => {
                        void remoteApi.sendRemotePointer(activeHost.host_id, false, 0, px, py);
                      });
                    }
                  }, 420);
                }
              } else {
                // Direct Touch mode: defer button-down until tap release or unzoomed drag so
                // 1-finger drag when zoomed (or keyboard-occluded) cleanly pans the screen 1:1
                // while Virtual Mouse ("大鼠标") handles remote mouse cursor drag!
                const { nx: rx, ny: ry } = projectDesktopTouchClientNorm(
                  e.clientX,
                  e.clientY
                );
                const px = Math.round(rx * 65535);
                const py = Math.round(ry * 65535);
                if (virtualCursorRef.current.visible) {
                  updateVirtualCursor(rx, ry, false, false);
                }
                g.directDownActive = false;
                g.touchActionMode = "idle";
                g.directStartNorm = { nx: rx, ny: ry };
                clearLongPress();
                g.longPressTimer = window.setTimeout(() => {
                  g.longPressTimer = 0;
                  if (!g.moved && g.pointers.size === 1 && !g.twoFingerActive) {
                    g.longPressed = true;
                    g.directDownActive = false;
                    g.touchActionMode = "idle";
                    lastDesktopPosRef.current = { x: px, y: py };
                    lastDesktopFocusNormRef.current = { x: rx, y: ry };
                    navigator.vibrate?.(18);
                    void remoteApi.sendRemotePointer(activeHost.host_id, false, 2, px, py).then(() =>
                      remoteApi.sendRemotePointer(activeHost.host_id, false, 0, px, py)
                    );
                  }
                }, 420);
              }
            }
            void effectiveModifiers;
            return;
          }

          if (phase === "move") {
            const p = g.pointers.get(e.pointerId);
            if (!p) return;
            const dxPx = e.clientX - p.x;
            const dyPx = e.clientY - p.y;
            p.x = e.clientX;
            p.y = e.clientY;

            if (g.pointers.size >= 2) {
              const pts = Array.from(g.pointers.values());
              const curDist = Math.hypot(pts[1].x - pts[0].x, pts[1].y - pts[0].y);
              const midX = (pts[0].x + pts[1].x) / 2;
              const midY = (pts[0].y + pts[1].y) / 2;
              const rawMidDx = midX - g.prevMidX;
              const rawMidDy = midY - g.prevMidY;
              const midDx =
                isRot90 === 90 ? rawMidDy : isRot90 === -90 ? -rawMidDy : rawMidDx;
              const midDy =
                isRot90 === 90 ? -rawMidDx : isRot90 === -90 ? rawMidDx : rawMidDy;
              const prevDist = g.prevDist || curDist;
              g.prevDist = curDist;
              g.prevMidX = midX;
              g.prevMidY = midY;
              g.twoFingerMoved += Math.hypot(midDx, midDy);

              // Scroll-First 2-Finger Intent Lock:
              // Sliding two fingers up/down/sideways locks cleanly into wheel scroll and NEVER
              // triggers accidental zoom; intentional radial pinch locks into simultaneous zoom+pan!
              if (g.twoFingerMode === "undecided") {
                const rawSpanDelta = Math.abs(curDist - g.initDist);
                const rawTotalMidX = midX - g.initMidX;
                const rawTotalMidY = midY - g.initMidY;
                const totalMidMove = Math.hypot(rawTotalMidX, rawTotalMidY);
                const totalVertMove = Math.abs(
                  isRot90 === 90
                    ? -rawTotalMidX
                    : isRot90 === -90
                    ? rawTotalMidX
                    : rawTotalMidY
                );
                const d0x = pts[0].x - pts[0].startX;
                const d0y = pts[0].y - pts[0].startY;
                const d1x = pts[1].x - pts[1].startX;
                const d1y = pts[1].y - pts[1].startY;
                const sameDirection = d0x * d1x + d0y * d1y > 0;

                if (
                  (totalVertMove >= 8 && rawSpanDelta < 28) ||
                  (totalMidMove >= 10 && sameDirection && totalMidMove >= rawSpanDelta * 0.72)
                ) {
                  g.twoFingerMode = "scroll";
                } else if (
                  g.initDist > 22 &&
                  rawSpanDelta >= 26 &&
                  rawSpanDelta > totalMidMove * 1.12
                ) {
                  g.twoFingerMode = "pinch_pan";
                } else {
                  return;
                }
              }

              if (g.twoFingerMode === "scroll") {
                if (!viewOnlyModeRef.current && (Math.abs(midDx) > 0.3 || Math.abs(midDy) > 0.3)) {
                  void remoteApi.sendRemoteWheel(activeHost.host_id, false, midDx * 1.65, midDy * 1.65);
                }
                return;
              }

              // Simultaneous 2-finger pinch-zoom + free 2D canvas drag (up / down / left / right)
              const frameScale = prevDist > 16 && curDist > 16 ? curDist / prevDist : 1;
              const nextRawZoom = viewportRef.current.zoom * frameScale;
              const anchor =
                desktopTouchMode === "trackpad" && virtualCursorRef.current.visible
                  ? { nx: virtualCursorRef.current.x, ny: virtualCursorRef.current.y }
                  : projectDesktopTouchClientNorm(midX, midY);
              setVp(
                pinchZoomAround(
                  viewportRef.current,
                  nextRawZoom,
                  anchor.nx,
                  anchor.ny,
                  midDx,
                  midDy,
                  effBoxW,
                  effBoxH,
                  effWrapW,
                  effWrapH,
                  obs.bottomObstaclePx,
                  obs.rightObstaclePx
                )
              );
              return;
            }

            if (g.twoFingerActive || g.longPressed) return;
            const totalDisp = Math.hypot(e.clientX - p.startX, e.clientY - p.startY);
            const justCrossedSlop = !g.moved && totalDisp > 8;
            if (justCrossedSlop) {
              g.moved = true;
              clearLongPress();
            }

            if (desktopTouchMode === "trackpad") {
              if (viewOnlyModeRef.current) return;
              const { dnx, dny } = computeTrackpadDelta(
                dxPx,
                dyPx,
                wrapRect.width || stageRect.width,
                wrapRect.height || stageRect.height,
                viewportRef.current.zoom,
                pointerSpeed,
                isRot90,
                remoteAspect
              );
              const nextX = Math.min(1, Math.max(0, virtualCursorRef.current.x + dnx));
              const nextY = Math.min(1, Math.max(0, virtualCursorRef.current.y + dny));
              const heldBtns = (g.doubleTapDragging ? clickBtnMask : 0) | heldFloatingButtonsRef.current;
              updateVirtualCursor(nextX, nextY, true, heldBtns !== 0);
              const panned = autoPanForCursor(
                nextX,
                nextY,
                viewportRef.current,
                effBoxW,
                effBoxH,
                effWrapW,
                effWrapH,
                obs.bottomObstaclePx,
                obs.rightObstaclePx
              );
              if (panned !== viewportRef.current) setVp(panned);
              void remoteApi.sendRemotePointer(
                activeHost.host_id,
                false,
                heldBtns,
                Math.round(nextX * 65535),
                Math.round(nextY * 65535)
              );
            } else {
              if (!g.moved) return;
              if (justCrossedSlop && g.touchActionMode === "idle") {
                const canPanStage =
                  viewOnlyModeRef.current ||
                  isViewportPannable(
                    viewportRef.current,
                    effBoxW,
                    effBoxH,
                    effWrapW,
                    effWrapH,
                    obs.bottomObstaclePx,
                    obs.rightObstaclePx
                  );
                if (canPanStage) {
                  g.touchActionMode = "pan";
                  const initDx = e.clientX - p.startX;
                  const initDy = e.clientY - p.startY;
                  setVp(
                    panViewportByPixels(
                      viewportRef.current,
                      initDx,
                      initDy,
                      effBoxW,
                      effBoxH,
                      effWrapW,
                      effWrapH,
                      isRot90,
                      obs.bottomObstaclePx,
                      obs.rightObstaclePx
                    )
                  );
                  return;
                }
                if (viewOnlyModeRef.current) return;
                g.touchActionMode = "direct_drag";
                g.directDownActive = true;
                const startPx = Math.round(g.directStartNorm.nx * 65535);
                const startPy = Math.round(g.directStartNorm.ny * 65535);
                lastDesktopPosRef.current = { x: startPx, y: startPy };
                lastDesktopFocusNormRef.current = {
                  x: g.directStartNorm.nx,
                  y: g.directStartNorm.ny,
                };
                void remoteApi.sendRemotePointer(
                  activeHost.host_id,
                  false,
                  clickBtnMask,
                  startPx,
                  startPy
                );
              }
              if (g.touchActionMode === "pan") {
                setVp(
                  panViewportByPixels(
                    viewportRef.current,
                    dxPx,
                    dyPx,
                    effBoxW,
                    effBoxH,
                    effWrapW,
                    effWrapH,
                    isRot90,
                    obs.bottomObstaclePx,
                    obs.rightObstaclePx
                  )
                );
                return;
              }
              if (!viewOnlyModeRef.current && g.directDownActive) {
                const { nx: rx, ny: ry } = projectDesktopTouchClientNorm(
                  e.clientX,
                  e.clientY
                );
                const px = Math.round(rx * 65535);
                const py = Math.round(ry * 65535);
                lastDesktopPosRef.current = { x: px, y: py };
                lastDesktopFocusNormRef.current = { x: rx, y: ry };
                void remoteApi.sendRemotePointer(activeHost.host_id, false, clickBtnMask, px, py);
              }
            }
            return;
          }

          // phase === "up"
          clearLongPress();
          const upPtr = g.pointers.get(e.pointerId);
          g.pointers.delete(e.pointerId);

          if (g.twoFingerActive) {
            if (g.pointers.size === 0) {
              if (
                !viewOnlyModeRef.current &&
                desktopTouchMode === "trackpad" &&
                g.twoFingerMode === "undecided" &&
                g.twoFingerMoved < 16 &&
                performance.now() - g.twoFingerDownAt < 280
              ) {
                // 2-finger tap = instant Right Click!
                void preSyncLocalClipboardForContextMenu(activeHost, activeTarget);
                const cur = virtualCursorRef.current;
                const px = Math.round(cur.x * 65535);
                const py = Math.round(cur.y * 65535);
                void remoteApi.sendRemotePointer(activeHost.host_id, false, 2, px, py).then(() => {
                  void remoteApi.sendRemotePointer(activeHost.host_id, false, 0, px, py);
                });
              }
              g.twoFingerActive = false;
              g.twoFingerMode = "undecided";
              setViewport(viewportRef.current);
              setVirtualCursor({ ...virtualCursorRef.current });
            }
            return;
          }

          setViewport((prev) =>
            prev.zoom === viewportRef.current.zoom &&
            prev.panX === viewportRef.current.panX &&
            prev.panY === viewportRef.current.panY
              ? prev
              : viewportRef.current
          );
          setVirtualCursor((prev) =>
            prev.x === virtualCursorRef.current.x &&
            prev.y === virtualCursorRef.current.y &&
            prev.visible === virtualCursorRef.current.visible &&
            prev.dragging === virtualCursorRef.current.dragging
              ? prev
              : { ...virtualCursorRef.current }
          );

          if (viewOnlyModeRef.current) {
            g.directDownActive = false;
            g.touchActionMode = "idle";
            return;
          }

          const isCancelled = e.type === "pointercancel";

          if (desktopTouchMode === "trackpad") {
            const cur = virtualCursorRef.current;
            const px = Math.round(cur.x * 65535);
            const py = Math.round(cur.y * 65535);
            if (g.doubleTapDragging) {
              g.doubleTapDragging = false;
              updateVirtualCursor(cur.x, cur.y, true, false);
              void remoteApi.sendRemotePointer(activeHost.host_id, false, 0, px, py);
            } else if (
              !isCancelled &&
              !g.moved &&
              !g.longPressed &&
              upPtr &&
              performance.now() - upPtr.downAt < 280
            ) {
              g.lastTapAt = performance.now();
              void remoteApi.sendRemotePointer(activeHost.host_id, false, clickBtnMask, px, py).then(() => {
                void remoteApi.sendRemotePointer(activeHost.host_id, false, 0, px, py);
              });
            }
          } else if (g.directDownActive) {
            g.directDownActive = false;
            g.touchActionMode = "idle";
            const { nx: rx, ny: ry } = projectDesktopTouchClientNorm(
              e.clientX,
              e.clientY
            );
            const px = Math.round(rx * 65535);
            const py = Math.round(ry * 65535);
            lastDesktopPosRef.current = { x: px, y: py };
            lastDesktopFocusNormRef.current = { x: rx, y: ry };
            void remoteApi.sendRemotePointer(activeHost.host_id, false, 0, px, py);
          } else if (g.touchActionMode === "pan") {
            g.touchActionMode = "idle";
          } else if (
            !isCancelled &&
            !g.moved &&
            !g.longPressed &&
            upPtr &&
            performance.now() - upPtr.downAt < 300
          ) {
            const tapNx = g.directStartNorm.nx;
            const tapNy = g.directStartNorm.ny;
            const px = Math.round(tapNx * 65535);
            const py = Math.round(tapNy * 65535);
            lastDesktopPosRef.current = { x: px, y: py };
            lastDesktopFocusNormRef.current = { x: tapNx, y: tapNy };
            g.lastTapAt = performance.now();
            void remoteApi
              .sendRemotePointer(activeHost.host_id, false, clickBtnMask, px, py)
              .then(() => remoteApi.sendRemotePointer(activeHost.host_id, false, 0, px, py));
            if (obs.bottomObstaclePx > 12) {
              const stageOffsetTop = Math.max(0, (effWrapH - effBoxH) / 2);
              const stageOffsetLeft = Math.max(0, (effWrapW - effBoxW) / 2);
              const revealed = panViewportToRevealPoint(
                tapNx,
                tapNy,
                viewportRef.current,
                effBoxW,
                effBoxH,
                effWrapW,
                effWrapH,
                obs.bottomObstaclePx,
                obs.rightObstaclePx,
                stageOffsetTop,
                stageOffsetLeft
              );
              if (
                Math.abs(revealed.panX - viewportRef.current.panX) > 0.002 ||
                Math.abs(revealed.panY - viewportRef.current.panY) > 0.002
              ) {
                setVp(revealed, true);
              }
            }
          }
          return;
        }

        if (
          !isMobileClient() &&
          (handToolActiveRef.current ||
            (spacePanHeldRef.current && Boolean(stageMetricsRef.current?.isOverflowing)))
        ) {
          return;
        }
        if (phase === "down") {
          quickExitRef.current.notifyPointerInteraction();
        }
        if (viewOnlyModeRef.current) return;
        if (phase === "down") {
          promoteHybridMetaForPointerRef.current?.();
        }

        // ---- Desktop Native Mouse / Trackpad Control (Zero-Lag, rAF-Coalesced Hover, Side Buttons) ----
        if (virtualCursorRef.current.visible) {
          updateVirtualCursor(virtualCursorRef.current.x, virtualCursorRef.current.y, false, false);
        }
        const mouseButtonMask = (ev: React.PointerEvent<HTMLElement>, isDown: boolean) => {
          const nativeBtns = (winPtrFlags.__kukuExternalTrackpadButtons ?? 0) & 0x1f;
          if (nativeBtns !== 0 && isDown) return nativeBtns;
          const live = ev.buttons & 0x1f;
          if (live !== 0 || !isDown) return live;
          if (ev.button === 2 || rightClickModeHeldRef.current) return 0x02;
          if (ev.button === 1) return 0x04;
          if (ev.button === 3) return 0x08;
          if (ev.button === 4) return 0x10;
          return 0x01;
        };

        if (relativeMouseLocked || relativeMouseLockedRef.current) {
          unlockedOverflowHoverRef.current.active = false;
          const buttons = mouseButtonMask(e, phase === "down");
          heldMouseButtonsRef.current = phase === "up" ? e.buttons & 0x1f : buttons;
          if (phase === "down" && (buttons & 0x02) !== 0) {
            void preSyncLocalClipboardForContextMenu(activeHost, activeTarget);
          }
          const domLockedActive =
            typeof document !== "undefined" && document.pointerLockElement === canvas;
          let rawMoveX = e.movementX || 0;
          let rawMoveY = e.movementY || 0;

          // Fallback recenter when Windows/Linux `ClipCursor` is active without DOM Pointer Lock:
          // warp back to `(50%, 50%)` before reaching `ClipCursor` window edges and suppress the
          // single synthetic center-snap delta so mouse travel is 100% unbounded!
          if (nativePointerLockActiveRef.current && !domLockedActive && phase === "move") {
            const warp = pendingNativeWarpRef.current;
            if (warp && nowMs - warp.at < 90) {
              if (
                Math.abs(e.clientX - warp.targetX) <= 28 &&
                Math.abs(e.clientY - warp.targetY) <= 28 &&
                Math.hypot(rawMoveX, rawMoveY) > 32
              ) {
                pendingNativeWarpRef.current = null;
                rawMoveX = 0;
                rawMoveY = 0;
              }
            } else if (warp) {
              pendingNativeWarpRef.current = null;
            }
            const winW = Math.max(200, window.innerWidth || wrapRect.width || 800);
            const winH = Math.max(200, window.innerHeight || wrapRect.height || 600);
            if (
              !pendingNativeWarpRef.current &&
              (e.clientX < winW * 0.22 ||
                e.clientX > winW * 0.78 ||
                e.clientY < winH * 0.22 ||
                e.clientY > winH * 0.78)
            ) {
              pendingNativeWarpRef.current = {
                at: nowMs,
                targetX: winW * 0.5,
                targetY: winH * 0.5,
              };
              void remoteApi.setNativePointerLock(true, 0.5, 0.5).catch(() => {});
            }
          }

          const sx = rawMoveX * pointerSpeed + relRemainderRef.current.x;
          const sy = rawMoveY * pointerSpeed + relRemainderRef.current.y;
          const dx = Math.trunc(sx);
          const dy = Math.trunc(sy);
          relRemainderRef.current.x = sx - dx;
          relRemainderRef.current.y = sy - dy;
          if (dx !== 0 || dy !== 0) {
            const targetResW = activeTarget.resolution[0];
            const targetResH = activeTarget.resolution[1];
            const fw = Math.max(
              1,
              (targetResW > 0 ? targetResW : 0) ||
                stageMetricsRef.current?.frameWidth ||
                streamDimsRef.current.w ||
                1920
            );
            const fh = Math.max(
              1,
              (targetResH > 0 ? targetResH : 0) ||
                stageMetricsRef.current?.frameHeight ||
                streamDimsRef.current.h ||
                1080
            );
            lockedRemoteCursorNormRef.current = {
              x: Math.min(1, Math.max(0, lockedRemoteCursorNormRef.current.x + dx / fw)),
              y: Math.min(1, Math.max(0, lockedRemoteCursorNormRef.current.y + dy / fh)),
            };
            if (stageMetricsRef.current?.isOverflowing) {
              wakeEdgePanRef.current?.();
            }
          }
          if (phase !== "move" || dx !== 0 || dy !== 0) {
            void remoteApi.sendRemotePointer(activeHost.host_id, true, heldMouseButtonsRef.current, dx, dy);
          }
          return;
        }

        const desktopStageMetrics = !isMobileClient() ? stageMetricsRef.current : null;
        if (desktopStageMetrics && desktopStageMetrics.isOverflowing) {
          const lvX =
            isRot90 === 90
              ? e.clientY - wrapRect.top
              : isRot90 === -90
              ? wrapRect.top + wrapRect.height - e.clientY
              : e.clientX - wrapRect.left;
          const lvY =
            isRot90 === 90
              ? wrapRect.left + wrapRect.width - e.clientX
              : isRot90 === -90
              ? e.clientX - wrapRect.left
              : e.clientY - wrapRect.top;
          const insideViewport =
            lvX >= 0 &&
            lvX <= desktopStageMetrics.displayWidth &&
            lvY >= 0 &&
            lvY <= desktopStageMetrics.displayHeight;
          unlockedOverflowHoverRef.current = {
            active: insideViewport,
            localViewX: lvX,
            localViewY: lvY,
            buttons: phase === "up" ? e.buttons & 0x1f : mouseButtonMask(e, phase === "down"),
          };
          if (insideViewport) {
            wakeEdgePanRef.current?.();
          }
        } else {
          unlockedOverflowHoverRef.current.active = false;
        }
        const { nx: rx, ny: ry } = desktopStageMetrics
          ? projectClientToStageNorm({
              clientX: e.clientX,
              clientY: e.clientY,
              viewportClientLeft: wrapRect.left,
              viewportClientTop: wrapRect.top,
              viewportClientWidth: wrapRect.width,
              viewportClientHeight: wrapRect.height,
              metrics: desktopStageMetrics,
              cssRotated90: isRot90,
            })
          : clientToRemoteNorm(
              e.clientX,
              e.clientY,
              stageRect,
              viewportRef.current,
              isRot90
            );
        // Never run `autoPanForCursor` on normal unlocked desktop mouse hover!
        const px = Math.round(rx * 65535);
        const py = Math.round(ry * 65535);
        lastDesktopPosRef.current = { x: px, y: py };
        virtualCursorRef.current.x = Math.min(1, Math.max(0, rx));
        virtualCursorRef.current.y = Math.min(1, Math.max(0, ry));
        if (e.pointerType === "mouse") {
          lastHardwareMouseHoverRef.current = {
            at: nowMs,
            clientX: e.clientX,
            clientY: e.clientY,
          };
        }

        const flushPendingMouseMove = () => {
          if (mouseHoverRafRef.current) {
            cancelAnimationFrame(mouseHoverRafRef.current);
            mouseHoverRafRef.current = 0;
          }
          const pending = pendingMouseHoverRef.current;
          if (pending) {
            pendingMouseHoverRef.current = null;
            void remoteApi.sendRemotePointer(
              pending.hostId,
              false,
              pending.buttons,
              pending.px,
              pending.py
            );
          }
        };

        if (phase === "down") {
          capturePointerSafe(e.currentTarget, e.pointerId);
          flushPendingMouseMove();
          const buttons = mouseButtonMask(e, true);
          heldMouseButtonsRef.current = buttons;
          if ((buttons & 0x02) !== 0) {
            void preSyncLocalClipboardForContextMenu(activeHost, activeTarget);
          }
          if ((buttons & 0x01) !== 0 && !isMobileClient()) {
            remoteDragProbeRef.current = {
              active: true,
              downAt: nowMs,
              startX: e.clientX,
              startY: e.clientY,
              probedCount: 0,
              probeInFlight: false,
            };
            if (activeRemoteFileDragRef.current) {
              remoteDragDockRectCacheRef.current = { at: 0, el: null, rect: null };
              setActiveRemoteFileDrag(null);
            }
          }
          void remoteApi.sendRemotePointer(activeHost.host_id, false, buttons, px, py);
        } else if (phase === "move") {
          const buttons = isExternalTrackpadTouchClick
            ? heldMouseButtonsRef.current || 0x01
            : e.buttons & 0x1f;
          if ((buttons & 0x01) === 0) {
            remoteDragProbeRef.current.active = false;
            if (activeRemoteFileDragRef.current) {
              remoteDragDockRectCacheRef.current = { at: 0, el: null, rect: null };
              setActiveRemoteFileDrag(null);
            }
          } else if (!isMobileClient()) {
            const probe = remoteDragProbeRef.current;
            const curDrag = activeRemoteFileDragRef.current;
            if (
              probe.active &&
              !curDrag &&
              !probe.probeInFlight &&
              probe.probedCount < 2 &&
              Math.hypot(e.clientX - probe.startX, e.clientY - probe.startY) >= 18 &&
              nowMs - probe.downAt >= (probe.probedCount === 0 ? 150 : 480)
            ) {
              probe.probeInFlight = true;
              probe.probedCount += 1;
              const targetIdSnap = activeTarget.id;
              void remoteApi
                .inspectRemoteActiveDrag(targetIdSnap, activeHost.host_id)
                .then((res) => {
                  probe.probeInFlight = false;
                  if (
                    remoteDragProbeRef.current.active &&
                    res.active &&
                    res.files.length > 0 &&
                    activeTargetObjRef.current?.id === targetIdSnap
                  ) {
                    setActiveRemoteFileDrag({ files: res.files, hovered: false });
                  }
                })
                .catch(() => {
                  probe.probeInFlight = false;
                });
            } else if (curDrag) {
              let dockRect = remoteDragDockRectCacheRef.current.rect;
              if (
                nowMs - remoteDragDockRectCacheRef.current.at >= 250 ||
                !remoteDragDockRectCacheRef.current.el ||
                !remoteDragDockRectCacheRef.current.el.isConnected
              ) {
                const dockEl = document.querySelector(".kr-stage-remote-dragout-dock");
                dockRect = dockEl ? dockEl.getBoundingClientRect() : null;
                remoteDragDockRectCacheRef.current = {
                  at: nowMs,
                  el: dockEl,
                  rect: dockRect,
                };
              }
              const isInsideDock = Boolean(
                dockRect &&
                  e.clientX >= dockRect.left &&
                  e.clientX <= dockRect.right &&
                  e.clientY >= dockRect.top &&
                  e.clientY <= dockRect.bottom
              );
              if (curDrag.hovered !== isInsideDock) {
                setActiveRemoteFileDrag({ ...curDrag, hovered: isInsideDock });
              }
            }
          }
          if (pendingMouseHoverRef.current && pendingMouseHoverRef.current.buttons !== buttons) {
            flushPendingMouseMove();
          }
          // Coalesce both hover and active window-drag moves at native display refresh rate
          // (60/120/144Hz) so 500–1000Hz mice never flood Windows WM_MOVING!
          pendingMouseHoverRef.current = { hostId: activeHost.host_id, buttons, px, py };
          if (!mouseHoverRafRef.current) {
            mouseHoverRafRef.current = requestAnimationFrame(() => {
              mouseHoverRafRef.current = 0;
              const pending = pendingMouseHoverRef.current;
              if (pending) {
                pendingMouseHoverRef.current = null;
                void remoteApi.sendRemotePointer(
                  pending.hostId,
                  false,
                  pending.buttons,
                  pending.px,
                  pending.py
                );
              }
            });
          }
        } else {
          flushPendingMouseMove();
          const buttons = isExternalTrackpadTouchClick ? 0 : e.buttons & 0x1f;
          heldMouseButtonsRef.current = buttons;
          remoteDragProbeRef.current.active = false;
          const curDrag = activeRemoteFileDragRef.current;
          if (curDrag && curDrag.files.length > 0) {
            const winW = window.innerWidth || 0;
            const winH = window.innerHeight || 0;
            const droppedOutsideWindow =
              winW > 0 &&
              winH > 0 &&
              (e.clientX <= 3 || e.clientY <= 3 || e.clientX >= winW - 3 || e.clientY >= winH - 3);
            remoteDragDockRectCacheRef.current = { at: 0, el: null, rect: null };
            setActiveRemoteFileDrag(null);
            if (curDrag.hovered || droppedOutsideWindow) {
              void remoteApi
                .sendRemoteKeyCombo(activeHost.host_id, activeTarget.id, "escape")
                .catch(() => {});
              void remoteApi.sendRemotePointer(activeHost.host_id, false, 0, px, py);
              void completeRemoteFileDragToLocal(activeHost, activeTarget, curDrag.files);
              return;
            }
          }
          void remoteApi.sendRemotePointer(activeHost.host_id, false, buttons, px, py);
        }
        return;
      }

      if (viewOnlyModeRef.current) return;
      if (
        phase === "down" &&
        (rawNx < -0.02 || rawNx > 1.02 || rawNy < -0.02 || rawNy > 1.02)
      ) {
        return;
      }
      if (e.pointerType === "mouse" && phase === "down") {
        if (e.button === 2) {
          e.preventDefault();
          void remoteApi.sendRemoteNav(activeHost.host_id, "back");
          return;
        }
        if (e.button === 1) {
          e.preventDefault();
          void remoteApi.sendRemoteNav(activeHost.host_id, "home");
          return;
        }
        if (e.button !== 0) {
          return;
        }
      }
      const x = Math.round(nx * 65535);
      const y = Math.round(ny * 65535);

      const map = activePointersRef.current;
      if (phase === "down") {
        capturePointerSafe(e.currentTarget, e.pointerId);
        let slot = 0;
        const used = new Set(Array.from(map.values()).map((p) => p.slot));
        while (used.has(slot) && slot < 10) slot++;
        if (slot >= 10) return;
        const trackingId = nextTrackingIdRef.current++;
        map.set(e.pointerId, { slot, trackingId, x, y });
      } else if (phase === "move") {
        const entry = map.get(e.pointerId);
        if (!entry) return;
        entry.x = x;
        entry.y = y;
      }

      const slots = Array.from(map.entries()).map(([pid, p]) => {
        const lifting = phase === "up" && pid === e.pointerId;
        return {
          slot: p.slot,
          tracking_id: lifting ? -1 : p.trackingId,
          x: lifting ? x : p.x,
          y: lifting ? y : p.y,
          pressure: lifting ? 0 : 1000,
        };
      });

      if (phase === "up") {
        map.delete(e.pointerId);
      }
      if (slots.length > 0) {
        void remoteApi.sendRemoteMultitouch(activeHost.host_id, slots, true);
      }
    },
    [
      activeHost,
      activeTarget,
      activeIsDesktop,
      relativeMouseLocked,
      desktopTouchMode,
      pointerSpeed,
      scheduleCursorAutoHide,
    ]
  );

  // Track Pointer Lock state (Esc automatically releases pointer lock on desktop browsers/webviews,
  // and Tauri `"native-pointer-lock-released"` syncs Win32 `kuku-win-ptr-guard` watchdog auto-release).
  useEffect(() => {
    const onLockChange = () => {
      const domLocked =
        document.pointerLockElement === canvasRef.current && canvasRef.current != null;
      if (domLocked) {
        hadDomPointerLockRef.current = true;
        relativeMouseLockedRef.current = true;
        setRelativeMouseLocked(true);
        wakeEdgePanRef.current?.();
        return;
      }
      if (
        (hadDomPointerLockRef.current || !nativePointerLockActiveRef.current) &&
        relativeMouseLockedRef.current
      ) {
        hadDomPointerLockRef.current = false;
        const wasIntentional = intentionalUnlockRef.current;
        exitRelativeMouseLock();
        if (!wasIntentional) {
          // Browser swallowed physical Esc #1 to exit DOM Pointer Lock: record as Tap #1!
          quickExitRef.current.markSyntheticBrowserEscUnlock();
        }
      }
    };
    document.addEventListener("pointerlockchange", onLockChange);

    let disposed = false;
    let unlistenNativeUnlock: (() => void) | undefined;
    if (isTauriRuntime()) {
      void listen("native-pointer-lock-released", () => {
        if (!relativeMouseLockedRef.current && !nativePointerLockActiveRef.current) {
          return;
        }
        const hid = activeHostIdRef.current;
        if (hid && heldHidUsagesRef.current.size > 0) {
          for (const u of heldHidUsagesRef.current.values()) {
            void remoteApi.sendRemoteHidKey(hid, u, false, 0).catch(() => {});
          }
          heldHidUsagesRef.current.clear();
        }
        if (stickyModifiersRef.current !== 0) {
          stickyModifiersRef.current = 0;
          setStickyModifiers(0);
        }
        exitRelativeMouseLock();
      })
        .then((fn) => {
          if (disposed) {
            fn();
          } else {
            unlistenNativeUnlock = fn;
          }
        })
        .catch(() => {});
    }

    return () => {
      disposed = true;
      unlistenNativeUnlock?.();
      document.removeEventListener("pointerlockchange", onLockChange);
    };
  }, [exitRelativeMouseLock]);

  // Edge Auto-Push Pan (`maxSpeed = 1200 px/s * easeInQuad(depth)`):
  // - Locked Mouse Mode: pans overflowing stage & applies 1:1 reverse displacement compensation.
  // - Unlocked Overflow Mode (`1:1` / Custom Zoom > 100%): pans overflowing stage when the user's
  //   mouse enters the outer 6% viewport edge so the remote cursor is NEVER trapped inside the
  //   visible controller canvas slice!
  useEffect(() => {
    if (
      !streamShouldRun ||
      !activeIsDesktop ||
      !activeHostId ||
      !activeHostConnected ||
      viewOnlyMode
    ) {
      wakeEdgePanRef.current = null;
      unlockedOverflowHoverRef.current.active = false;
      setEdgePushGlow((prev) =>
        prev.left || prev.right || prev.top || prev.bottom
          ? { left: 0, right: 0, top: 0, bottom: 0 }
          : prev
      );
      return;
    }

    let cancelled = false;
    let rafId = 0;
    let prevAt = performance.now();

    const handleWindowOut = (ev: MouseEvent) => {
      if (!ev.relatedTarget) {
        unlockedOverflowHoverRef.current.active = false;
      }
    };
    const handleWindowBlur = () => {
      unlockedOverflowHoverRef.current.active = false;
    };
    window.addEventListener("mouseout", handleWindowOut);
    window.addEventListener("blur", handleWindowBlur);

    const tickEdgePan = (now: number) => {
      if (cancelled) {
        rafId = 0;
        return;
      }
      const dtSec = Math.min(0.05, Math.max(0.001, (now - prevAt) / 1000));
      prevAt = now;

      const metrics = stageMetricsRef.current;
      const isLocked = relativeMouseLocked || relativeMouseLockedRef.current;
      const unlockedHover = unlockedOverflowHoverRef.current;
      const canUnlockedPan =
        !isLocked &&
        unlockedHover.active &&
        !handToolActiveRef.current &&
        !spacePanHeldRef.current &&
        !isMobileClient();

      if (!metrics || !metrics.isOverflowing || (!isLocked && !canUnlockedPan)) {
        setEdgePushGlow((prev) =>
          prev.left || prev.right || prev.top || prev.bottom
            ? { left: 0, right: 0, top: 0, bottom: 0 }
            : prev
        );
        rafId = 0;
        return;
      }

      const curNx = isLocked
        ? lockedRemoteCursorNormRef.current.x
        : Math.min(
            1,
            Math.max(
              0,
              (unlockedHover.localViewX - metrics.renderedLeft) /
                Math.max(1, metrics.renderedCssWidth)
            )
          );
      const curNy = isLocked
        ? lockedRemoteCursorNormRef.current.y
        : Math.min(
            1,
            Math.max(
              0,
              (unlockedHover.localViewY - metrics.renderedTop) /
                Math.max(1, metrics.renderedCssHeight)
            )
          );

      const step = stepLockedEdgeAutoPan({
        remoteCursorNx: curNx,
        remoteCursorNy: curNy,
        metrics,
        dtSec,
        maxSpeedPxPerSec: isLocked ? 1200 : 1050,
      });

      setEdgePushGlow((prev) => {
        const same =
          Math.abs(prev.left - step.glow.left) < 0.02 &&
          Math.abs(prev.right - step.glow.right) < 0.02 &&
          Math.abs(prev.top - step.glow.top) < 0.02 &&
          Math.abs(prev.bottom - step.glow.bottom) < 0.02 &&
          (step.glow.left > 0) === (prev.left > 0) &&
          (step.glow.right > 0) === (prev.right > 0) &&
          (step.glow.top > 0) === (prev.top > 0) &&
          (step.glow.bottom > 0) === (prev.bottom > 0);
        return same ? prev : step.glow;
      });

      if (step.didPan) {
        const nextState: StageViewportState = {
          ...stageViewportStateRef.current,
          panOffset: step.nextPanOffset,
        };
        stageViewportStateRef.current = nextState;
        setStageViewportState(nextState);

        if (isLocked) {
          // Reverse displacement compensation: advance remote cursor 1:1 with canvas pan!
          const cx = step.compRemoteDx + edgeCompRemainderRef.current.x;
          const cy = step.compRemoteDy + edgeCompRemainderRef.current.y;
          const cdx = Math.trunc(cx);
          const cdy = Math.trunc(cy);
          edgeCompRemainderRef.current.x = cx - cdx;
          edgeCompRemainderRef.current.y = cy - cdy;

          if (cdx !== 0 || cdy !== 0) {
            const targetNow = activeTargetObjRef.current;
            const compFw = Math.max(
              1,
              (targetNow && targetNow.resolution[0] > 0 ? targetNow.resolution[0] : 0) ||
                metrics.frameWidth
            );
            const compFh = Math.max(
              1,
              (targetNow && targetNow.resolution[1] > 0 ? targetNow.resolution[1] : 0) ||
                metrics.frameHeight
            );
            lockedRemoteCursorNormRef.current = {
              x: Math.min(
                1,
                Math.max(0, lockedRemoteCursorNormRef.current.x + cdx / compFw)
              ),
              y: Math.min(
                1,
                Math.max(0, lockedRemoteCursorNormRef.current.y + cdy / compFh)
              ),
            };
            void remoteApi.sendRemotePointer(
              activeHostId,
              true,
              heldMouseButtonsRef.current,
              cdx,
              cdy
            );
          }
        } else {
          // Unlocked overflow hover pan: project the stationary local view position against the
          // newly panned renderedLeft/renderedTop so the remote cursor smoothly reaches 0..100%!
          const nextRenderedLeft =
            (metrics.displayWidth - metrics.renderedCssWidth) / 2 + step.nextPanOffset.x;
          const nextRenderedTop =
            (metrics.displayHeight - metrics.renderedCssHeight) / 2 + step.nextPanOffset.y;
          const nextNx = Math.min(
            1,
            Math.max(
              0,
              (unlockedHover.localViewX - nextRenderedLeft) / Math.max(1, metrics.renderedCssWidth)
            )
          );
          const nextNy = Math.min(
            1,
            Math.max(
              0,
              (unlockedHover.localViewY - nextRenderedTop) / Math.max(1, metrics.renderedCssHeight)
            )
          );
          const px = Math.round(nextNx * 65535);
          const py = Math.round(nextNy * 65535);
          lastDesktopPosRef.current = { x: px, y: py };
          void remoteApi.sendRemotePointer(activeHostId, false, unlockedHover.buttons, px, py);
        }
      }

      const hasActiveEdgeZone =
        step.didPan ||
        step.glow.left > 0 ||
        step.glow.right > 0 ||
        step.glow.top > 0 ||
        step.glow.bottom > 0;
      if (!hasActiveEdgeZone) {
        rafId = 0;
        return;
      }

      rafId = requestAnimationFrame(tickEdgePan);
    };

    const wakeEdgePan = () => {
      if (cancelled || rafId !== 0) return;
      const metrics = stageMetricsRef.current;
      const isLocked = relativeMouseLocked || relativeMouseLockedRef.current;
      const canUnlockedPan =
        !isLocked &&
        unlockedOverflowHoverRef.current.active &&
        !handToolActiveRef.current &&
        !spacePanHeldRef.current &&
        !isMobileClient();
      if (!metrics || !metrics.isOverflowing || (!isLocked && !canUnlockedPan)) {
        return;
      }
      prevAt = performance.now();
      rafId = requestAnimationFrame(tickEdgePan);
    };
    wakeEdgePanRef.current = wakeEdgePan;
    wakeEdgePan();

    return () => {
      cancelled = true;
      if (wakeEdgePanRef.current === wakeEdgePan) {
        wakeEdgePanRef.current = null;
      }
      if (rafId !== 0) {
        cancelAnimationFrame(rafId);
        rafId = 0;
      }
      window.removeEventListener("mouseout", handleWindowOut);
      window.removeEventListener("blur", handleWindowBlur);
    };
  }, [
    streamShouldRun,
    relativeMouseLocked,
    activeIsDesktop,
    activeHostId,
    activeHostConnected,
    viewOnlyMode,
  ]);

  const activeHostTransport = activeHost?.transport_kind ?? null;
  const activeHostAddr = activeHost?.addr ?? "";
  const activeHostLan = activeHost?.is_lan;
  const activeDirectNetwork = activeHost?.direct_network;
  const liveTransportKindRef = useRef<string | null>(activeHostTransport);
  useEffect(() => {
    liveTransportKindRef.current = activeHostTransport;
  }, [activeHostId, activeHostTransport]);

  useEffect(() => {
    if (
      !selectedHostId ||
      !activeHostConnected ||
      (zeroFrameRelayFailoverHostRef.current &&
        zeroFrameRelayFailoverHostRef.current.hostId !== selectedHostId)
    ) {
      zeroFrameRelayFailoverHostRef.current = null;
    }
  }, [selectedHostId, activeHostConnected]);

  const triggerZeroFrameRelayFailover = useCallback(
    (
      hostId: string,
      preferredTargetId?: string | null,
      allowOfficialFallback = false
    ): Promise<boolean> => {
      if (!hostId) return Promise.resolve(false);
      if (
        !allowOfficialFallback &&
        zeroFrameRelayFailoverPromiseRef.current?.hostId === hostId
      ) {
        return zeroFrameRelayFailoverPromiseRef.current.promise;
      }
      zeroFrameRelayFailoverHostRef.current = {
        hostId,
        untilMs: Date.now() + ZERO_FRAME_RELAY_FAILOVER_COOLDOWN_MS,
      };
      const curHost = activeHostObjRef.current;
      const savedPin =
        (curHost?.host_id === hostId && curHost.addr
          ? savedAddrPinsRef.current.get(curHost.addr)
          : undefined) ??
        (pinInputLatestRef.current.trim() ? pinInputLatestRef.current.trim() : null);

      const promise = remoteApi
        .reconnectHostViaRelay(hostId, savedPin, allowOfficialFallback)
        .then(async (nextView) => {
          if (!nextView || !nextView.connected) {
            return false;
          }
          if (nextView.transport_kind) {
            liveTransportKindRef.current = nextView.transport_kind;
          }
          setHosts((prev) => {
            const idx = prev.findIndex((h) => h.host_id === nextView.host_id);
            if (idx >= 0) {
              const next = [...prev];
              next[idx] = nextView;
              return next;
            }
            return [...prev, nextView];
          });
          const resolvedTarget =
            (preferredTargetId
              ? nextView.targets.find((tg) => tg.id === preferredTargetId)
              : undefined) ??
            (activeTargetIdRef.current
              ? nextView.targets.find((tg) => tg.id === activeTargetIdRef.current)
              : undefined) ??
            nextView.targets[0] ??
            activeTargetObjRef.current;
          if (resolvedTarget) {
            setRetainedStage((prev) =>
              prev && prev.host.host_id === nextView.host_id
                ? { host: nextView, target: resolvedTarget }
                : prev
            );
          }
          const tid = resolvedTarget?.id ?? preferredTargetId ?? activeTargetIdRef.current;
          if (tid) {
            const qCfg = latestQualityConfigRef.current;
            const rawFps = Math.max(
              15,
              qCfg.targetStreamFps ||
                resolvedTarget?.refresh_rate ||
                activeTargetRefreshRef.current ||
                60
            );
            const reqFps =
              qCfg.userStreamFps == null
                ? Math.min(rawFps, (nextView.rtt_ms ?? 0) >= 150 ? 30 : 60)
                : rawFps;
            const isAndroidOrWin =
              typeof navigator !== "undefined" &&
              /(?:Android|Windows)/i.test(navigator.userAgent);
            const preferH264 = Boolean(
              h264CodecRef.current && !h264RuntimeFailedRef.current
            );
            const preferHevc = Boolean(
              !isAndroidOrWin &&
                preferH264 &&
                h264CodecRef.current?.hevcCodec &&
                !hevcRuntimeFailedRef.current
            );
            subscribedHostInWindowRef.current = nextView.host_id;
            activeStreamTargetIdInSessionRef.current = tid;
            lastSeqRef.current = 0;
            latestBackendFrameSeqRef.current = 0;
            activeH264DecoderRef.current?.resetForResubscribe();
            await remoteApi
              .subscribeRemoteStream(
                nextView.host_id,
                tid,
                reqFps,
                preferH264,
                preferHevc,
                isDedicatedSlotWindowRef.current
              )
              .catch(() => {});
          }
          setStreamStale(false);
          setStreamReconnectNonce((n) => n + 1);
          return true;
        })
        .catch((err) => {
          const fb = parseFallbackConsentError(err);
          if (fb && !allowOfficialFallback) {
            setFallbackConsentPrompt({
              relayName: fb.relayName,
              detail: fb.detail,
              targetLabel: curHost?.host_name,
              onApproveOnce: () => {
                void remoteApi
                  .reconnectHostViaRelay(hostId, savedPin, true)
                  .then(() => refreshHosts())
                  .catch((retryErr) => showToast(localizeRemoteError(retryErr, t)));
              },
            });
            return false;
          }
          logDiag(
            "warn",
            "video.failover",
            `zero-frame direct_p2p -> relay failover rejected: ${err instanceof Error ? err.message : String(err)}`
          );
          return false;
        })
        .finally(() => {
          if (zeroFrameRelayFailoverPromiseRef.current?.promise === promise) {
            zeroFrameRelayFailoverPromiseRef.current = null;
          }
        });

      zeroFrameRelayFailoverPromiseRef.current = { hostId, promise };
      return promise;
    },
    [refreshHosts, showToast, t]
  );
  triggerZeroFrameRelayFailoverRef.current = triggerZeroFrameRelayFailover;

  useEffect(() => {
    if (typeof window === "undefined") return;
    const onRouteOverrideChanged = () => {
      setDeviceRouteOverrideRev((n) => n + 1);
    };
    const onStorage = (ev: StorageEvent) => {
      if (ev.key === null || ev.key === DEVICE_ROUTE_MODE_STORAGE_KEY) {
        setDeviceRouteOverrideRev((n) => n + 1);
      }
    };
    window.addEventListener(DEVICE_ROUTE_OVERRIDE_EVENT, onRouteOverrideChanged);
    window.addEventListener("storage", onStorage);
    return () => {
      window.removeEventListener(DEVICE_ROUTE_OVERRIDE_EVENT, onRouteOverrideChanged);
      window.removeEventListener("storage", onStorage);
    };
  }, []);

  const isForceRelayEnforcedForHost = useCallback((hostId: string | null | undefined): boolean => {
    const trimmed = hostId?.trim() ?? "";
    const deviceOverride = trimmed ? resolveDeviceRouteModeOverrideForConnect(trimmed) : null;
    if (deviceOverride === "force_relay") return true;
    if (deviceOverride === "p2p_first") return false;
    return connectionRouteModeRef.current === "force_relay";
  }, []);

  const activeHostForceRelay = useMemo(() => {
    void deviceRouteOverrideRev;
    void connectionRouteMode;
    return isForceRelayEnforcedForHost(activeHostId);
  }, [activeHostId, connectionRouteMode, deviceRouteOverrideRev, isForceRelayEnforcedForHost]);

  const routeModeReconnectBusyRef = useRef<boolean>(false);
  const wolRefreshTimersRef = useRef<number[]>([]);

  useEffect(() => {
    return () => {
      for (const id of wolRefreshTimersRef.current) {
        window.clearTimeout(id);
      }
      wolRefreshTimersRef.current = [];
    };
  }, []);

  const handleWolWakeSuccess = useCallback(
    (_deviceId: string) => {
      for (const id of wolRefreshTimersRef.current) {
        window.clearTimeout(id);
      }
      wolRefreshTimersRef.current = [];
      const pollOnce = () => {
        void refreshHosts();
        if (accountLatestRef.current?.signed_in && accountLatestRef.current?.cloud_url) {
          void remoteApi
            .listCloudMeshNodes()
            .then((nodes) => applyCloudNodeSources({ official: nodes }))
            .catch(() => {});
        }
        if (privateCloudLatestRef.current?.enabled) {
          void remoteApi
            .listPrivateCloudPeers()
            .then((nodes) => applyCloudNodeSources({ private: nodes }))
            .catch(() => {});
        }
      };
      for (const delayMs of [4000, 10000, 20000]) {
        wolRefreshTimersRef.current.push(window.setTimeout(pollOnce, delayMs));
      }
    },
    [applyCloudNodeSources, refreshHosts]
  );

  const handleReconnectWithRouteMode = useCallback(
    (
      deviceId: string,
      nextMode: DeviceRouteModeOverride,
      allowOfficialFallback = false
    ) => {
      const cleanId = deviceId.trim();
      if (!cleanId) return;
      setDeviceRouteModeOverride(cleanId, nextMode);
      const modeLabel =
        nextMode === "force_relay"
          ? t("bento.routeModeForceRelay")
          : nextMode === "p2p_first"
          ? t("bento.routeModeP2p")
          : t("bento.routeModeInherit");

      const isCurrentlyConnected = hostsLatestRef.current.some(
        (h) => h.host_id === cleanId && h.connected
      );
      if (!isCurrentlyConnected) {
        showToast(t("bento.routeModeSavedToast"));
        return;
      }
      if (routeModeReconnectBusyRef.current) {
        return;
      }

      const runSwitch = async () => {
        routeModeReconnectBusyRef.current = true;
        stageReconnectingBusyRef.current = true;
        try {
          let matchedNode = cloudNodesLatestRef.current.find((n) => n.device_id === cleanId);
          if (!matchedNode) {
            const [officialNodes, privateNodes] = await Promise.all([
              accountLatestRef.current?.signed_in && accountLatestRef.current?.cloud_url
                ? remoteApi.listCloudMeshNodes().catch(() => [])
                : Promise.resolve([]),
              privateCloudLatestRef.current?.enabled
                ? remoteApi.listPrivateCloudPeers().catch(() => [])
                : Promise.resolve([]),
            ]);
            if (officialNodes.length > 0 || privateNodes.length > 0) {
              applyCloudNodeSources({
                ...(officialNodes.length > 0 ? { official: officialNodes } : {}),
                ...(privateNodes.length > 0 ? { private: privateNodes } : {}),
              });
            }
            matchedNode = [...officialNodes, ...privateNodes].find(
              (n) => n.device_id === cleanId
            );
          }

          if (!matchedNode) {
            showToast(t("bento.routeModeCloudOnlyToast"));
            return;
          }

          showToast(t("bento.routeModeSwitchingToast", { mode: modeLabel }));

          const existingHost = hostsLatestRef.current.find((h) => h.host_id === cleanId);
          const matchedBookmark = bookmarksLatestRef.current.find((b) => b.host_id === cleanId);
          const savedPin =
            (existingHost?.addr ? savedAddrPinsRef.current.get(existingHost.addr) : undefined) ??
            savedAddrPinsRef.current.get(cleanId) ??
            (matchedBookmark?.addr
              ? savedAddrPinsRef.current.get(matchedBookmark.addr)
              : undefined) ??
            matchedBookmark?.security_pin ??
            (pinInputLatestRef.current.trim() ? pinInputLatestRef.current.trim() : null);

          const effectiveOverride = nextMode === "inherit" ? null : nextMode;
          const nextView = await remoteApi.smartConnectMeshNode(
            matchedNode,
            savedPin,
            selectedSelfHostedLatestRef.current || null,
            selectedOfficialLatestRef.current || null,
            true,
            false,
            allowOfficialFallback,
            effectiveOverride
          );
          if (!nextView || !nextView.connected) {
            return;
          }
          if (nextView.transport_kind) {
            liveTransportKindRef.current = nextView.transport_kind;
          }
          setHosts((prev) => {
            const idx = prev.findIndex((h) => h.host_id === nextView.host_id);
            if (idx >= 0) {
              const next = [...prev];
              next[idx] = nextView;
              return next;
            }
            return [...prev, nextView];
          });
          const curActiveHost = activeHostObjRef.current;
          if (curActiveHost?.host_id === nextView.host_id) {
            const resolvedTarget =
              (activeTargetIdRef.current
                ? nextView.targets.find((tg) => tg.id === activeTargetIdRef.current)
                : undefined) ??
              nextView.targets[0] ??
              activeTargetObjRef.current;
            if (resolvedTarget) {
              setRetainedStage((prev) =>
                prev && prev.host.host_id === nextView.host_id
                  ? { host: nextView, target: resolvedTarget }
                  : prev
              );
            }
            const tid = resolvedTarget?.id ?? activeTargetIdRef.current;
            if (tid) {
              const qCfg = latestQualityConfigRef.current;
              const rawFps = Math.max(
                15,
                qCfg.targetStreamFps ||
                  resolvedTarget?.refresh_rate ||
                  activeTargetRefreshRef.current ||
                  60
              );
              const reqFps =
                qCfg.userStreamFps == null
                  ? Math.min(rawFps, (nextView.rtt_ms ?? 0) >= 150 ? 30 : 60)
                  : rawFps;
              const isAndroidOrWin =
                typeof navigator !== "undefined" &&
                /(?:Android|Windows)/i.test(navigator.userAgent);
              const preferH264 = Boolean(
                h264CodecRef.current && !h264RuntimeFailedRef.current
              );
              const preferHevc = Boolean(
                !isAndroidOrWin &&
                  preferH264 &&
                  h264CodecRef.current?.hevcCodec &&
                  !hevcRuntimeFailedRef.current
              );
              subscribedHostInWindowRef.current = nextView.host_id;
              activeStreamTargetIdInSessionRef.current = tid;
              lastSeqRef.current = 0;
              latestBackendFrameSeqRef.current = 0;
              activeH264DecoderRef.current?.resetForResubscribe();
              await remoteApi
                .subscribeRemoteStream(
                  nextView.host_id,
                  tid,
                  reqFps,
                  preferH264,
                  preferHevc,
                  isDedicatedSlotWindowRef.current
                )
                .catch(() => {});
            }
            setStreamStale(false);
            setStreamReconnectNonce((n) => n + 1);
            if (nextMode !== "force_relay" && nextView.transport_kind !== "direct_p2p") {
              setSilentUpgradeEpoch((n) => n + 1);
            }
          }
          void refreshHosts();
          showToast(t("bento.routeModeSwitchedToast", { mode: modeLabel }));
        } catch (err) {
          const fb = parseFallbackConsentError(err);
          if (fb && !allowOfficialFallback) {
            setFallbackConsentPrompt({
              relayName: fb.relayName,
              detail: fb.detail,
              targetLabel: cleanId,
              onApproveOnce: () => {
                handleReconnectWithRouteMode(cleanId, nextMode, true);
              },
            });
            return;
          }
          showToast(localizeRemoteError(err, t));
        } finally {
          routeModeReconnectBusyRef.current = false;
          stageReconnectingBusyRef.current = false;
        }
      };

      void runSwitch();
    },
    [applyCloudNodeSources, refreshHosts, showToast, t]
  );

  const triggerSilentDirectUpgrade = useCallback(
    (nicChanged: boolean) => {
      if (!activeHostId || !activeHostConnected || stageReconnectingBusyRef.current) {
        return;
      }
      const forceSafeRelay = isForceRelayEnforcedForHost(activeHostId);
      if (forceSafeRelay) {
        return;
      }
      if (!nicChanged && isZeroFrameRelayFailoverActive(activeHostId)) {
        return;
      }
      if (!nicChanged && liveTransportKindRef.current === "direct_p2p") {
        return;
      }
      if (!nicChanged && typeof document !== "undefined" && document.hidden) {
        return;
      }
      if (silentUpgradeInFlightRef.current) {
        if (nicChanged) {
          pendingNicUpgradeRef.current = true;
        }
        return;
      }
      silentUpgradeInFlightRef.current = true;
      pendingNicUpgradeRef.current = false;
      const savedPin =
        (activeHostAddr ? savedAddrPinsRef.current.get(activeHostAddr) : undefined) ?? null;
      void remoteApi
        .trySilentUpgradeConnection(activeHostId, savedPin, forceSafeRelay, nicChanged)
        .then((upgraded) => {
          if (upgraded && upgraded.connected) {
            const prevKind = liveTransportKindRef.current;
            if (upgraded.transport_kind) {
              liveTransportKindRef.current = upgraded.transport_kind;
            }
            if (
              prevKind !== "direct_p2p" &&
              upgraded.transport_kind === "direct_p2p"
            ) {
              showToast(
                isHostOnLan(upgraded)
                  ? t("kuku.lanUpgradedToast")
                  : t("kuku.p2pUpgradedToast")
              );
            }
            void refreshHosts();
            setStreamReconnectNonce((n) => n + 1);
          }
        })
        .catch(() => {})
        .finally(() => {
          silentUpgradeInFlightRef.current = false;
          if (pendingNicUpgradeRef.current) {
            pendingNicUpgradeRef.current = false;
            triggerSilentDirectUpgradeRef.current?.(true);
          }
        });
    },
    [
      activeHostId,
      activeHostConnected,
      activeHostAddr,
      isForceRelayEnforcedForHost,
      refreshHosts,
      showToast,
      t,
    ]
  );
  triggerSilentDirectUpgradeRef.current = triggerSilentDirectUpgrade;

  // Silent Relay -> Direct P2P / LAN background promotion with fast initial probe + progressive backoff (`1.6s -> 6s -> 15s -> 35s -> 90s`).
  // Skips polling entirely when `transportKind === "direct_p2p"` or when Force-Relay is active (global or per-device),
  // and resets immediately when `local_nic_hash` changes.
  useEffect(() => {
    if (
      !(windowDocVisible || inSystemPip) ||
      !activeHostId ||
      !activeHostConnected ||
      activeHostTransport === "direct_p2p" ||
      activeHostForceRelay
    ) {
      return;
    }
    const SILENT_UPGRADE_BACKOFF_MS = [1_600, 6_000, 15_000, 35_000, 90_000] as const;
    let cancelled = false;
    let timer = 0;
    let step = 0;

    const scheduleNext = () => {
      if (
        cancelled ||
        liveTransportKindRef.current === "direct_p2p" ||
        isForceRelayEnforcedForHost(activeHostId)
      ) {
        return;
      }
      const waitMs =
        SILENT_UPGRADE_BACKOFF_MS[Math.min(step, SILENT_UPGRADE_BACKOFF_MS.length - 1)];
      step += 1;
      timer = window.setTimeout(() => {
        if (
          cancelled ||
          liveTransportKindRef.current === "direct_p2p" ||
          isForceRelayEnforcedForHost(activeHostId)
        ) {
          return;
        }
        triggerSilentDirectUpgrade(false);
        scheduleNext();
      }, waitMs);
    };
    scheduleNext();

    return () => {
      cancelled = true;
      if (timer) window.clearTimeout(timer);
    };
  }, [
    windowDocVisible,
    inSystemPip,
    activeHostId,
    activeHostConnected,
    activeHostTransport,
    activeHostForceRelay,
    silentUpgradeEpoch,
    isForceRelayEnforcedForHost,
    triggerSilentDirectUpgrade,
  ]);

  // Poll live KRP-UDP / RTT telemetry + pushed auto-clipboard updates while viewing a stream.
  const lastTargetsHashRef = useRef(0);
  useEffect(() => {
    lastTargetsHashRef.current = 0;
    latestBackendFrameSeqRef.current = 0;
  }, [activeHostId]);
  useEffect(() => {
    if (!streamShouldRun || !activeHostId || !activeHostConnected) return;
    let cancelled = false;
    const pollMeta = () => {
      if (cancelled) return;
      void remoteApi
        .pollRemoteLiveMeta(activeHostId, lastPushedClipSeqRef.current)
        .then((meta) => {
          if (cancelled) return;
          latestBackendFrameSeqRef.current = meta.latest_frame_seq ?? 0;
          if (latestBackendFrameSeqRef.current > lastSeqRef.current) {
            checkWedgedFrameWsRef.current?.();
          }
          if (meta.transport_kind) {
            liveTransportKindRef.current = meta.transport_kind;
          }
          if (typeof meta.local_nic_hash === "number" && meta.local_nic_hash > 0) {
            const prevHash = lastLocalNicHashRef.current;
            lastLocalNicHashRef.current = meta.local_nic_hash;
            if (prevHash !== 0 && prevHash !== meta.local_nic_hash) {
              zeroFrameRelayFailoverHostRef.current = null;
              if (!isForceRelayEnforcedForHost(activeHostId)) {
                setSilentUpgradeEpoch((n) => n + 1);
                triggerSilentDirectUpgradeRef.current?.(true);
              }
            }
          }
          let targetsChanged = false;
          if (typeof meta.targets_hash === "number" && meta.targets_hash > 0) {
            const prevTargetsHash = lastTargetsHashRef.current;
            lastTargetsHashRef.current = meta.targets_hash;
            if (prevTargetsHash !== 0 && prevTargetsHash !== meta.targets_hash) {
              targetsChanged = true;
            }
          }
          if (
            targetsChanged ||
            (meta.transport_kind && meta.transport_kind !== activeHostTransport) ||
            (meta.addr && activeHostAddr && meta.addr !== activeHostAddr) ||
            (typeof meta.is_lan === "boolean" && meta.is_lan !== activeHostLan) ||
            (meta.direct_network !== undefined && meta.direct_network !== activeDirectNetwork)
          ) {
            void refreshHosts();
          }
          if (typeof meta.cursor_css === "string") {
            const fallbackCss =
              meta.cursor_css === "none"
                ? meta.cursor_visible !== false || relativeMouseLockedRef.current
                  ? "none"
                  : "default"
                : !meta.cursor_css || meta.cursor_visible === false
                ? "default"
                : meta.cursor_css;
            if (virtualCursorDomRef.current) {
              virtualCursorDomRef.current.style.visibility =
                fallbackCss === "none" && !hostCursorHiddenRef.current ? "hidden" : "visible";
            }
            setRemoteCursorCss((prev) => (prev === fallbackCss ? prev : fallbackCss));
          }
          if (typeof meta.live_rtt_ms === "number" && meta.live_rtt_ms > 0) {
            liveTelemetryRef.current.rttMs = meta.live_rtt_ms;
            setLiveRttMs((prev) => (prev === meta.live_rtt_ms ? prev : meta.live_rtt_ms!));
          }
          if (typeof meta.udp_active === "boolean") {
            liveTelemetryRef.current.udpActive = meta.udp_active;
            setUdpFastActive((prev) => (prev === meta.udp_active ? prev : meta.udp_active!));
          }
          if (typeof meta.quality_tier === "number") {
            setAutoEquilibriumTier((prev) => (prev === meta.quality_tier ? prev : meta.quality_tier!));
          }
          const roundHalfMs = (v: number): number => Math.round(v * 2) / 2;
          const nextCapture =
            typeof meta.capture_ms === "number" ? roundHalfMs(meta.capture_ms) : 0;
          const nextEncode =
            typeof meta.encode_ms === "number" ? roundHalfMs(meta.encode_ms) : 0;
          const nextPacer =
            typeof meta.pacer_ms === "number" ? roundHalfMs(meta.pacer_ms) : 0;
          const localDecodeEma = liveTelemetryRef.current.decodeEmaMs;
          const rawDecode =
            localDecodeEma > 0
              ? localDecodeEma
              : typeof meta.decode_ms === "number" && meta.decode_ms > 0
              ? meta.decode_ms
              : 0;
          const nextDecode = rawDecode > 0 ? roundHalfMs(rawDecode) : 0;
          const nextFecActive = Boolean(meta.fec_active);
          const nextFecRecovered = typeof meta.fec_recovered === "number" ? meta.fec_recovered : 0;
          const nextSessionState: "connected" | "degraded" | "still" =
            meta.session_state === "degraded"
              ? "degraded"
              : meta.session_state === "still"
              ? "still"
              : "connected";
          setPipelineDiag((prev) =>
            prev.captureMs === nextCapture &&
            prev.encodeMs === nextEncode &&
            prev.pacerMs === nextPacer &&
            prev.decodeMs === nextDecode &&
            prev.fecActive === nextFecActive &&
            prev.fecRecovered === nextFecRecovered &&
            prev.sessionState === nextSessionState
              ? prev
              : {
                  captureMs: nextCapture,
                  encodeMs: nextEncode,
                  pacerMs: nextPacer,
                  decodeMs: nextDecode,
                  fecActive: nextFecActive,
                  fecRecovered: nextFecRecovered,
                  sessionState: nextSessionState,
                }
          );
          if (
            autoClipboard &&
            meta.clipboard_text &&
            meta.clipboard_seq > lastPushedClipSeqRef.current
          ) {
            lastPushedClipSeqRef.current = meta.clipboard_seq;
            if (meta.clipboard_text !== lastLocalClipboardTextRef.current) {
              lastLocalClipboardTextRef.current = meta.clipboard_text;
              remoteClipboardOwnedRef.current = true;
              void copyTextSafe(meta.clipboard_text).then(() => {
                void remoteApi
                  .readLocalClipboardBundle(false)
                  .then((b) => {
                    if (b.seq > 0) {
                      lastLocalSeqAtRemoteCopyRef.current = b.seq;
                      lastSyncedLocalClipSeqRef.current = b.seq;
                    }
                  })
                  .catch(() => {});
              });
              showToast(t("stage.autoClipSyncedToast"));
            }
          }
        })
        .catch(() => {
          if (!cancelled && isStandaloneSessionRef.current) {
            void refreshHosts();
          }
        });
    };
    pollMeta();
    const timer = window.setInterval(pollMeta, 1200);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [
    streamShouldRun,
    activeHostId,
    activeHostConnected,
    activeHostTransport,
    activeHostAddr,
    activeHostLan,
    activeDirectNetwork,
    autoClipboard,
    refreshHosts,
    showToast,
    t,
  ]);

  // Authoritative Host BBR QoS Mode (`Auto`):
  // The host's `VideoQosController` measures true standing queue delay (`rtt - baseline_rtt`),
  // socket send backpressure, and UDP packet loss hints without mistaking high geographic RTT
  // or static-screen frame gaps for congestion. Keep client `manual_max_height_px` / `manual_bitrate`
  // cleared (`null`) in `Auto` mode so the host never gets locked down to 360p/540p on mouse motion!
  const lastDisplayResAppliedAtRef = useRef<number>(0);
  const prevAutoQualityTriggerRef = useRef<{
    streamShouldRun: boolean;
    activeHostId: string | null;
    activeTargetId: string | null;
    activeHostConnected: boolean;
    qualityPreset: StreamQualityPreset;
    customBitrateMbps: number | null;
    targetStreamFps: number | null;
    userStreamFps: number | null;
    forceNative1To1Stream: boolean;
    viewerShort: number;
    viewerLong: number;
    minAutoShortPx: number;
  } | null>(null);
  useEffect(() => {
    const nextTrigger = {
      streamShouldRun,
      activeHostId,
      activeTargetId,
      activeHostConnected,
      qualityPreset,
      customBitrateMbps,
      targetStreamFps,
      userStreamFps,
      forceNative1To1Stream,
      viewerShort: viewerPhysScreen.shortPx,
      viewerLong: viewerPhysScreen.longPx,
      minAutoShortPx: stageStreamHint.minAutoShortPx,
    };
    const prevTrigger = prevAutoQualityTriggerRef.current;
    prevAutoQualityTriggerRef.current = nextTrigger;
    if (
      !streamShouldRun ||
      !activeHostId ||
      !activeTargetId ||
      !activeHostConnected ||
      qualityPreset !== "auto" ||
      customBitrateMbps != null
    ) {
      return;
    }
    const onlyMinAutoChanged =
      prevTrigger != null &&
      prevTrigger.streamShouldRun === nextTrigger.streamShouldRun &&
      prevTrigger.activeHostId === nextTrigger.activeHostId &&
      prevTrigger.activeTargetId === nextTrigger.activeTargetId &&
      prevTrigger.activeHostConnected === nextTrigger.activeHostConnected &&
      prevTrigger.qualityPreset === nextTrigger.qualityPreset &&
      prevTrigger.customBitrateMbps === nextTrigger.customBitrateMbps &&
      prevTrigger.targetStreamFps === nextTrigger.targetStreamFps &&
      prevTrigger.userStreamFps === nextTrigger.userStreamFps &&
      prevTrigger.forceNative1To1Stream === nextTrigger.forceNative1To1Stream &&
      prevTrigger.viewerShort === nextTrigger.viewerShort &&
      prevTrigger.viewerLong === nextTrigger.viewerLong &&
      prevTrigger.minAutoShortPx !== nextTrigger.minAutoShortPx;
    if (onlyMinAutoChanged && Date.now() - lastDisplayResAppliedAtRef.current < 3000) {
      return;
    }
    const reqFps = Math.max(15, targetStreamFps || 60);
    const { wirePreset, maxHeightPx } = resolveStreamQualityWire("auto", {
      forceNative1To1: forceNative1To1Stream,
      viewerPhysicalShortPx: viewerPhysScreen.shortPx,
      viewerPhysicalLongPx: viewerPhysScreen.longPx,
      targetWidthPx: latestQualityWireOptionsRef.current.targetWidthPx,
      targetHeightPx: latestQualityWireOptionsRef.current.targetHeightPx,
      minAutoShortPx: stageStreamHint.minAutoShortPx,
    });
    void remoteApi
      .setRemoteStreamQuality(
        activeHostId,
        activeTargetId,
        wirePreset,
        reqFps,
        maxHeightPx,
        null,
        userStreamFps == null
      )
      .then(() => {
        if (forceNative1To1Stream) {
          void remoteApi.requestRemoteKeyframe(activeHostId).catch(() => {});
        }
      })
      .catch(() => {});
  }, [
    streamShouldRun,
    activeHostId,
    activeTargetId,
    activeHostConnected,
    qualityPreset,
    customBitrateMbps,
    targetStreamFps,
    userStreamFps,
    forceNative1To1Stream,
    viewerPhysScreen.shortPx,
    viewerPhysScreen.longPx,
    stageStreamHint.minAutoShortPx,
  ]);

  // Native HTML5 Gamepad -> KRP `OP_INPUT_GAMEPAD` (0% CPU when no physical controller is attached).
  useEffect(() => {
    const checkPads = () => {
      const pads = navigator.getGamepads ? Array.from(navigator.getGamepads()).filter(Boolean) : [];
      setGamepadConnected(pads.length > 0);
    };
    checkPads();
    window.addEventListener("gamepadconnected", checkPads);
    window.addEventListener("gamepaddisconnected", checkPads);
    return () => {
      window.removeEventListener("gamepadconnected", checkPads);
      window.removeEventListener("gamepaddisconnected", checkPads);
    };
  }, []);

  useEffect(() => {
    if (!gamepadConnected || !streamShouldRun || !activeHostId || !activeHostConnected) return;
    let cancelled = false;
    let rafId = 0;
    let lastSig = "";
    const quantAxis = (v: number) => Math.max(-32767, Math.min(32767, Math.round((Math.abs(v) < 0.08 ? 0 : v) * 32767)));
    const tick = () => {
      if (cancelled) return;
      const pad = navigator.getGamepads?.().find((g): g is Gamepad => g != null && g.connected);
      if (pad) {
        let btns = 0;
        const limit = Math.min(pad.buttons.length, 32);
        for (let i = 0; i < limit; i++) {
          if (pad.buttons[i]?.pressed) btns |= 1 << i;
        }
        const lx = quantAxis(pad.axes[0] ?? 0);
        const ly = quantAxis(pad.axes[1] ?? 0);
        const rx = quantAxis(pad.axes[2] ?? 0);
        const ry = quantAxis(pad.axes[3] ?? 0);
        const lt = Math.round(Math.max(0, Math.min(1, pad.buttons[6]?.value ?? 0)) * 65535);
        const rt = Math.round(Math.max(0, Math.min(1, pad.buttons[7]?.value ?? 0)) * 65535);
        const sig = `${btns}:${lx}:${ly}:${rx}:${ry}:${lt}:${rt}`;
        if (sig !== lastSig) {
          lastSig = sig;
          void remoteApi
            .sendRemoteGamepad(activeHostId, btns, lx, ly, rx, ry, lt, rt)
            .catch(() => {});
        }
      }
      rafId = requestAnimationFrame(tick);
    };
    rafId = requestAnimationFrame(tick);
    return () => {
      cancelled = true;
      cancelAnimationFrame(rafId);
    };
  }, [gamepadConnected, streamShouldRun, activeHostId, activeHostConnected]);

  const handleCanvasWheel = useCallback(
    (e: React.WheelEvent<HTMLElement>) => {
      if (!activeHost) return;
      e.preventDefault();
      quickExitRef.current.notifyPointerInteraction();

      // Trackpad two-finger pinch (`WheelEvent` with `e.ctrlKey` on Chromium/WebView2/Browser):
      // - When `trackpadGesturePassthrough` is ON and `Option/Alt` is not held: forward `Magnify` to the remote host!
      // - When `Option/Alt` is held (`Option + Pinch`), `viewOnlyMode`, or `trackpadGesturePassthrough` is OFF: zoom local stage canvas.
      const isPhysicalCtrlHeld =
        heldHidUsagesRef.current.has("ControlLeft") || heldHidUsagesRef.current.has("ControlRight");
      if (
        !isMobileClient() &&
        !relativeMouseLockedRef.current &&
        e.ctrlKey &&
        (!isPhysicalCtrlHeld || viewOnlyModeRef.current)
      ) {
        const targetNow = activeTargetObjRef.current;
        const passthroughOn = stageShortcutPrefsRef.current.trackpadGesturePassthrough;
        if (passthroughOn && !e.altKey && !viewOnlyModeRef.current && targetNow) {
          lastStageUserInputAtRef.current = performance.now();
          const magDelta = Math.max(-0.35, Math.min(0.35, -e.deltaY * 0.0045));
          const canUseNativeWire = Boolean(
            flavorInfoRef.current?.supports_trackpad_gestures &&
              targetNow.capabilities.input.trackpad_gestures
          );
          if (canUseNativeWire) {
            void remoteApi.sendRemoteTrackpadGesture(activeHost.host_id, 1, 2, magDelta, 0);
          } else {
            legacyPinchAccumRef.current += magDelta;
            if (Math.abs(legacyPinchAccumRef.current) >= 0.09) {
              const steps = Math.trunc(legacyPinchAccumRef.current / 0.09);
              legacyPinchAccumRef.current -= steps * 0.09;
              const isMacTarget = targetNow.capabilities.node_kind === "mac_os_desktop";
              const chord = isMacTarget
                ? steps > 0
                  ? "cmd+="
                  : "cmd+-"
                : steps > 0
                ? "ctrl+="
                : "ctrl+-";
              void remoteApi
                .sendRemoteKeyCombo(activeHost.host_id, targetNow.id, chord)
                .catch(() => {});
            }
          }
          return;
        }
        if (activeIsDesktop) {
          const metrics = stageMetricsRef.current;
          const wrapEl = stageWrapRef.current;
          if (metrics && wrapEl) {
            const wrapRect = wrapEl.getBoundingClientRect();
            const anchorViewX = e.clientX - wrapRect.left;
            const anchorViewY = e.clientY - wrapRect.top;
            const factor = Math.exp(-e.deltaY * 0.0045);
            const prevScale = metrics.effectivePhysicalScale;
            const nextScale = prevScale * factor;
            const nextState = zoomStageAtAnchor({
              prevMetrics: metrics,
              nextPhysicalScale: nextScale,
              anchorViewX,
              anchorViewY,
            });
            stageViewportStateRef.current = nextState;
            setStageViewportState(nextState);
            saveStageDisplayPreferences(activeHostIdRef.current, {
              scaleMode: "custom",
              customPhysicalScale: nextState.customPhysicalScale,
            });
            if (nextState.customPhysicalScale > prevScale + 0.005) {
              requestScaleUpgradeKeyframe(180);
            }
            return;
          }
        }
      }

      if (viewOnlyModeRef.current) return;
      promoteHybridMetaForPointerRef.current?.();
      const now = performance.now();
      lastStageUserInputAtRef.current = now;
      const { lineUnits, dx, dy } = normalizeDesktopWheel(e);
      let phaseFlags = 0;
      const targetNow = activeTargetObjRef.current;
      if (
        !lineUnits &&
        flavorInfoRef.current?.supports_trackpad_gestures &&
        targetNow?.capabilities.input.trackpad_gestures &&
        now - latestNativeWheelPhaseRef.current.ts < 45
      ) {
        phaseFlags = latestNativeWheelPhaseRef.current.phaseFlags;
        latestNativeWheelPhaseRef.current.phaseFlags = 0;
      }
      void remoteApi.sendRemoteWheel(activeHost.host_id, lineUnits, dx, dy, phaseFlags);
    },
    [activeHost, activeIsDesktop]
  );

  const handleResetViewport = useCallback(() => {
    viewportRef.current = DEFAULT_VIEWPORT;
    if (stageTransformDomRef.current) {
      applyLayoutBoxZoomToElement(stageTransformDomRef.current, DEFAULT_VIEWPORT);
    }
    if (virtualCursorDomRef.current) {
      virtualCursorDomRef.current.style.transform = "scale(1)";
    }
    committedViewportRef.current = DEFAULT_VIEWPORT;
    setViewport(DEFAULT_VIEWPORT);
    setStageViewportState((prev) => {
      const next: StageViewportState = {
        ...prev,
        panOffset: { x: 0, y: 0 },
      };
      stageViewportStateRef.current = next;
      return next;
    });
  }, []);

  const handleSelectStageTarget = useCallback(
    (host: ConnectedHostView, target: RemoteTargetSummary) => {
      const prevHostId = activeHostIdRef.current;
      const prevTargetId = activeTargetIdRef.current;
      if (prevHostId !== host.host_id || prevTargetId !== target.id) {
        if (prevHostId) {
          for (const u of heldHidUsagesRef.current.values()) {
            void remoteApi.sendRemoteHidKey(prevHostId, u, false, 0).catch(() => {});
          }
        }
        heldHidUsagesRef.current.clear();
        if (stickyModifiersRef.current !== 0) {
          stickyModifiersRef.current = 0;
          setStickyModifiers(0);
        }
        heldEdgeModifiersRef.current = 0;
        heldFloatingButtonsRef.current = 0;
        heldMouseButtonsRef.current = 0;
        exitRelativeMouseLock(prevHostId, prevTargetId);
        if (prevHostId && prevTargetId) {
          void remoteApi.releaseRemoteModifiers(prevHostId, prevTargetId).catch(() => {});
        }
        if (prevHostId !== host.host_id) {
          renderedFramesInSessionRef.current = 0;
          streamDimsRef.current = { w: 0, h: 0 };
        }
        lastSeqRef.current = 0;
        setHandToolActive(false);
        handToolActiveRef.current = false;
        setSpacePanHeld(false);
        spacePanHeldRef.current = false;
        handleResetViewport();
      }
      selectedHostIdRef.current = host.host_id;
      selectedTargetIdRef.current = target.id;
      setSelectedHostId(host.host_id);
      setSelectedTargetId(target.id);
      if (
        windowView.kind === "vm" &&
        !isDedicatedSlotWindowRef.current &&
        prevHostId === host.host_id &&
        prevTargetId !== target.id
      ) {
        void remoteApi
          .updateStageWindowTabTarget(
            host.host_id,
            target.id,
            `${host.host_name} · ${target.name}`
          )
          .then((next) => applyStageWindowPayloadRef.current?.(next))
          .catch(() => {});
      }
    },
    [exitRelativeMouseLock, handleResetViewport, windowView.kind]
  );
  handleSelectStageTargetRef.current = handleSelectStageTarget;

  const handleToggleStickyModifier = useCallback((bit: number) => {
    const next = stickyModifiersRef.current ^ bit;
    stickyModifiersRef.current = next;
    setStickyModifiers(next);
  }, []);

  const handleSetStickyModifiers = useCallback((mask: number) => {
    stickyModifiersRef.current = mask;
    setStickyModifiers(mask);
  }, []);

  const handleTapVirtualHidKey = useCallback(
    (usage: number, modifiersOverride?: number) => {
      if (!activeHost || viewOnlyModeRef.current) return;
      lastStageUserInputAtRef.current = performance.now();
      const mods =
        modifiersOverride !== undefined
          ? modifiersOverride
          : stickyModifiersRef.current | heldEdgeModifiersRef.current;
      void remoteApi
        .sendRemoteHidKey(activeHost.host_id, usage, true, mods)
        .then(() => remoteApi.sendRemoteHidKey(activeHost.host_id, usage, false, mods))
        .catch(() => {});
      if (modifiersOverride === undefined && stickyModifiersRef.current !== 0) {
        stickyModifiersRef.current = 0;
        setStickyModifiers(0);
      }
    },
    [activeHost]
  );

  const handleHoldVirtualHidKey = useCallback(
    (usage: number, pressed: boolean, modifiers: number) => {
      if (!activeHost || viewOnlyModeRef.current) return;
      lastStageUserInputAtRef.current = performance.now();
      void remoteApi
        .sendRemoteHidKey(activeHost.host_id, usage, pressed, modifiers)
        .catch(() => {});
    },
    [activeHost]
  );

  const handleDirectText = useCallback(
    (text: string) => {
      if (!activeHost || !text || viewOnlyModeRef.current) return;
      lastStageUserInputAtRef.current = performance.now();
      void remoteApi.sendRemoteText(activeHost.host_id, text).catch((err) => showToast(String(err)));
    },
    [activeHost, showToast]
  );

  const sessionTargetKey = `${activeHost?.host_id ?? ""}::${activeTarget?.id ?? ""}`;
  const sessionTargetKeyRef = useRef<string>(sessionTargetKey);
  sessionTargetKeyRef.current = sessionTargetKey;

  const applyMobileStageOrientation = useCallback(
    (targetOrient: MobileNativeOrientationCommand, explicitCssFallbackDeg?: CssStageRotationDeg) => {
      if (targetOrient === "auto") {
        setCssRotated90(0);
        void remoteApi
          .setMobileScreenOrientation("auto")
          .then((res) => {
            nativeOrientationSupportedRef.current = res.supported;
            if (!res.supported && typeof window !== "undefined") {
              const scr = (
                window.screen as Screen & {
                  orientation?: { unlock?: () => void };
                }
              )?.orientation;
              try {
                scr?.unlock?.();
              } catch {
                // ignore unsupported orientation unlock
              }
            }
          })
          .catch(() => {
            if (typeof window !== "undefined") {
              const scr = (
                window.screen as Screen & {
                  orientation?: { unlock?: () => void };
                }
              )?.orientation;
              try {
                scr?.unlock?.();
              } catch {
                // ignore
              }
            }
          });
        return;
      }

      const wantsLandscape =
        targetOrient === "landscape" ||
        targetOrient === "auto_landscape" ||
        targetOrient === "manual_landscape";
      const computeFallbackCssDeg = (): CssStageRotationDeg => {
        if (explicitCssFallbackDeg !== undefined) {
          return explicitCssFallbackDeg;
        }
        if (!wantsLandscape) {
          return 0;
        }
        if (typeof window !== "undefined" && window.innerWidth > window.innerHeight) {
          return 0;
        }
        if (targetOrient === "auto_landscape" && hasObservedNativeLandscapeInSessionRef.current) {
          return 0;
        }
        return lastWebTiltGammaSignRef.current < 0 ? -90 : 90;
      };

      void remoteApi
        .setMobileScreenOrientation(targetOrient)
        .then((res) => {
          nativeOrientationSupportedRef.current = res.supported;
          if (res.supported) {
            setCssRotated90(0);
            return;
          }
          // In mobile browsers without native orientation bridge, avoid locking `screen.orientation`
          // during `auto_landscape` so OS Auto-Rotate (+90° / -90° / 0°) remains free; only try
          // `screen.orientation.lock` on explicit `"landscape"` / `"portrait"` requests.
          if (targetOrient === "landscape" || targetOrient === "portrait") {
            const scr = (
              window.screen as Screen & {
                orientation?: { lock?: (mode: string) => Promise<void>; unlock?: () => void };
              }
            )?.orientation;
            if (scr?.lock) {
              return scr
                .lock(targetOrient)
                .then(() => {
                  setCssRotated90(0);
                })
                .catch(() => {
                  setCssRotated90(computeFallbackCssDeg());
                });
            }
          }
          setCssRotated90(computeFallbackCssDeg());
        })
        .catch(() => {
          setCssRotated90(computeFallbackCssDeg());
        });
    },
    []
  );

  const handleToggleRotateScreen = useCallback(() => {
    if (!isMobileClient()) {
      const curDeg = cssRotated90Ref.current;
      const nextDeg: CssStageRotationDeg = curDeg === 0 ? 90 : curDeg === 90 ? -90 : 0;
      cssRotated90Ref.current = nextDeg;
      setCssRotated90(nextDeg);
      return;
    }
    const currentlyNativeLandscape =
      typeof window !== "undefined" && window.innerWidth > window.innerHeight;
    manualStageOrientationSessionRef.current = sessionTargetKeyRef.current;

    if (nativeOrientationSupportedRef.current === false) {
      // Pure CSS fallback (mobile web browser when viewport stays in portrait):
      // cycle `0° -> ±90° -> ∓90° -> 0°` so both +90° and -90° flips are reachable.
      const curDeg = cssRotated90Ref.current;
      const preferredFirst: CssStageRotationDeg =
        lastWebTiltGammaSignRef.current < 0 ? -90 : 90;
      const oppositeDeg: CssStageRotationDeg = preferredFirst === 90 ? -90 : 90;
      let nextDeg: CssStageRotationDeg;
      if (currentlyNativeLandscape) {
        nextDeg = curDeg === 0 ? preferredFirst : 0;
      } else if (curDeg === 0) {
        nextDeg = preferredFirst;
      } else if (curDeg === preferredFirst) {
        nextDeg = oppositeDeg;
      } else {
        nextDeg = 0;
      }
      setCssRotated90(nextDeg);
      return;
    }

    const currentlyLandscape = cssRotated90Ref.current !== 0 || currentlyNativeLandscape;
    const targetCmd: MobileNativeOrientationCommand = currentlyLandscape
      ? "manual_portrait"
      : "manual_landscape";
    lastAppliedStageOrientRef.current = targetCmd;
    applyMobileStageOrientation(targetCmd);
  }, [applyMobileStageOrientation]);

  const handleApplyStreamQuality = useCallback(
    (preset: StreamQualityPreset, customMbps: number | null, nextFps?: number | null) => {
      const nextUserFps = nextFps === undefined ? userStreamFps : nextFps;
      const isDynamicFps = nextUserFps == null || nextUserFps <= 0;
      const autoCeilingFps = Math.min(144, Math.max(60, activeTargetRefresh));
      const fpsVal = isDynamicFps ? autoCeilingFps : nextUserFps;
      const resolvedUserFps = nextFps === undefined ? userStreamFps : isDynamicFps ? null : nextFps;
      latestQualityConfigRef.current = {
        qualityPreset: preset,
        customBitrateMbps: customMbps,
        userStreamFps: resolvedUserFps,
        targetStreamFps: fpsVal,
      };
      setQualityPreset(preset);
      setCustomBitrateMbps(customMbps);
      if (nextFps !== undefined) {
        setTargetStreamFps(isDynamicFps ? null : nextFps);
      }
      saveStageDisplayPreferences(activeHost?.host_id ?? activeHostIdRef.current, {
        qualityPreset: preset,
        customBitrateMbps: customMbps,
        userStreamFps: resolvedUserFps,
      });
      if (!activeHost || !activeTarget) return;
      const { wirePreset, maxHeightPx } = resolveStreamQualityWire(
        preset,
        latestQualityWireOptionsRef.current
      );
      void remoteApi
        .setRemoteStreamQuality(
          activeHost.host_id,
          activeTarget.id,
          wirePreset,
          fpsVal,
          maxHeightPx,
          customMbps != null ? Math.round(customMbps * 1000) : null,
          isDynamicFps
        )
        .catch((err) => showToast(String(err)));
    },
    [activeHost, activeTarget, activeTargetRefresh, userStreamFps, showToast]
  );

  const handleToggleRelativeMouse = useCallback(() => {
    if (!activeIsDesktop) return;
    if (relativeMouseLockedRef.current || nativePointerLockActiveRef.current) {
      exitRelativeMouseLock();
    } else {
      void enterRelativeMouseLock();
    }
  }, [activeIsDesktop, enterRelativeMouseLock, exitRelativeMouseLock]);

  const handleToggleAutoClipboard = useCallback(() => {
    const next = !stageShortcutPrefsRef.current.smartClipboardEnabled;
    const nextPrefs = saveStageShortcutPreferences({
      ...stageShortcutPrefsRef.current,
      smartClipboardEnabled: next,
    });
    setStageShortcutPrefs(nextPrefs);
    if (!activeHost) return;
    void remoteApi
      .setRemoteAutoClipboard(activeHost.host_id, next)
      .catch((err) => showToast(String(err)));
  }, [activeHost, showToast]);

  const handleSendKeyCombo = useCallback(
    (combo: string) => {
      if (!activeHost || !activeTarget) return;
      if (!viewOnlyModeRef.current) {
        lastStageUserInputAtRef.current = performance.now();
      }
      const normalized = combo.trim().toLowerCase();
      if (normalized === "paste" && !viewOnlyModeRef.current) {
        const pasteMods =
          activeTarget.capabilities.node_kind === "mac_os_desktop" ? 0x08 : 0x01;
        void syncLocalClipboardBeforePaste(activeHost, activeTarget, pasteMods, true);
        return;
      }
      if ((normalized === "copy" || normalized === "cut") && !viewOnlyModeRef.current) {
        triggerRemoteClipboardPollAfterCopy(activeHost, activeTarget);
      }
      void remoteApi
        .sendRemoteKeyCombo(activeHost.host_id, activeTarget.id, combo)
        .catch((err) => showToast(String(err)));
    },
    [
      activeHost,
      activeTarget,
      showToast,
      syncLocalClipboardBeforePaste,
      triggerRemoteClipboardPollAfterCopy,
    ]
  );

  const handleDesktopRightClick = useCallback(() => {
    if (!activeHost || !activeIsDesktop) return;
    void preSyncLocalClipboardForContextMenu(activeHost, activeTarget);
    const { x, y } = lastDesktopPosRef.current;
    void remoteApi.sendRemotePointer(activeHost.host_id, false, 2, x, y).then(() => {
      void remoteApi.sendRemotePointer(activeHost.host_id, false, 0, x, y);
    });
  }, [activeHost, activeTarget, activeIsDesktop, preSyncLocalClipboardForContextMenu]);

  const handleLoadApps = useCallback(async () => {
    if (!activeHost || !activeTarget) return;
    setLoadingApps(true);
    try {
      const list = await remoteApi.listRemoteApps(activeHost.host_id, activeTarget.id);
      setApps(list);
    } catch (err) {
      showToast(String(err));
    } finally {
      setLoadingApps(false);
    }
  }, [activeHost, activeTarget, showToast]);

  const handlePinShortcut = useCallback(
    async (app: RemoteAppEntry) => {
      if (!activeHost || !activeTarget) return;
      try {
        const [artifact] = await remoteApi.registerDesktopAppShortcut({
          app_name: app.label,
          host_label: activeHost.host_name,
          launch_uri: {
            host: activeHost.host_id,
            target: activeTarget.id,
            package_name: app.package_name,
            orientation: app.recommended_orientation,
            standalone: true,
            title: app.label,
            addr: activeHost.addr,
          },
          icon_data_url: app.icon_data_url ?? null,
          destination: "desktop",
        });
        showToast(t("drawer.pinSuccess", { path: artifact.path }));
      } catch (err) {
        showToast(String(err));
      }
    },
    [activeHost, activeTarget, showToast, t]
  );

  const handleDownloadIosWebClip = useCallback(
    async (app: RemoteAppEntry) => {
      if (!activeHost || !activeTarget) return;
      try {
        const [, webclipHtml] = await remoteApi.registerDesktopAppShortcut({
          app_name: app.label,
          host_label: activeHost.host_name,
          launch_uri: {
            host: activeHost.host_id,
            target: activeTarget.id,
            package_name: app.package_name,
            orientation: app.recommended_orientation,
            standalone: true,
            title: app.label,
            addr: activeHost.addr,
          },
          icon_data_url: app.icon_data_url ?? null,
          destination: "desktop",
        });
        const blob = new Blob([webclipHtml], { type: "text/html;charset=utf-8" });
        const url = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = url;
        a.download = `${app.package_name}-webclip.html`;
        a.click();
        URL.revokeObjectURL(url);
      } catch (err) {
        showToast(String(err));
      }
    },
    [activeHost, activeTarget, showToast]
  );

  const handleInspectApk = useCallback(async () => {
    if (!apkPathInput.trim()) return;
    try {
      const preview = await remoteApi.inspectLocalPackage(apkPathInput.trim());
      setApkPreview(preview);
    } catch (err) {
      showToast(String(err));
    }
  }, [apkPathInput, showToast]);

  const handleInstallApk = useCallback(async () => {
    if (!activeHost || !activeTarget || !apkPathInput.trim()) return;
    setInstallingApk(true);
    try {
      const outcome = await remoteApi.installLocalPackageToRemote(
        activeHost.host_id,
        activeTarget.id,
        apkPathInput.trim(),
        true
      );
      showToast(
        outcome.instant_dedup_hit
          ? t("drawer.installDedupHit", { pkg: outcome.package_name ?? "APK" })
          : t("drawer.installSuccess", {
              pkg: outcome.package_name ?? "APK",
              detail: outcome.detail,
            })
      );
    } catch (err) {
      showToast(String(err));
    } finally {
      setInstallingApk(false);
    }
  }, [activeHost, activeTarget, apkPathInput, showToast, t]);

  const handleSendGenericFile = useCallback(async () => {
    if (!activeHost || !activeTarget || !genericFilePath.trim()) return;
    setSendingFile(true);
    try {
      const outcome = await remoteApi.pushLocalFileToRemote(
        activeHost.host_id,
        activeTarget.id,
        genericFilePath.trim()
      );
      showToast(t("drawer.fileSentToast", { detail: outcome.detail }));
    } catch (err) {
      showToast(String(err));
    } finally {
      setSendingFile(false);
    }
  }, [activeHost, activeTarget, genericFilePath, showToast, t]);

  const policy = activeHost?.policy ?? account?.policy ?? flavorInfo?.policy;
  const displayVersion = flavorInfo?.app_version ?? "0.1.0.0000";

  const handleSubmitAccount = async () => {
    if (authMode === "qr") return;
    if (authMode === "private") {
      await handleSavePrivateCloud();
      return;
    }
    setAuthBusy(true);
    try {
      const sess = await remoteApi.signInPioneerAccount(
        emailInput,
        passwordInput,
        authMode === "register" ? displayNameInput : null,
        authMode,
        null
      );
      setAccount(sess);
      manualDisconnectIdsRef.current.clear();
      setAccountModalOpen(false);
      setSelfAccountAck(false);
      setPasswordInput("");
      if (sess.cloud_url) {
        void remoteApi
          .listCloudMeshNodes()
          .then((nodes) => applyCloudNodeSources({ official: nodes }))
          .catch(() => {});
        void remoteApi.listOfficialRelayNodes().then(setOfficialNodes).catch(() => {});
      }
      void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
    } catch (e) {
      showToast(String(e));
    } finally {
      setAuthBusy(false);
    }
  };

  useEffect(() => {
    if (resetCooldownSecs <= 0) return;
    const timer = window.setInterval(() => {
      setResetCooldownSecs((prev) => (prev > 1 ? prev - 1 : 0));
    }, 1000);
    return () => window.clearInterval(timer);
  }, [resetCooldownSecs]);

  const handleSendPasswordResetCode = async () => {
    if (!emailInput.trim() || resetBusy || resetCooldownSecs > 0) return;
    setResetBusy(true);
    try {
      const cd = await remoteApi.requestCloudPasswordReset(emailInput.trim(), language, null);
      setResetCooldownSecs(cd || 60);
      showToast(t("app.resetCodeSentToast"));
    } catch (e) {
      showToast(String(e));
    } finally {
      setResetBusy(false);
    }
  };

  const handleConfirmPasswordReset = async () => {
    if (!emailInput.trim() || resetCodeInput.trim().length !== 6 || resetNewPwdInput.trim().length < 6 || resetBusy) {
      return;
    }
    setResetBusy(true);
    try {
      await remoteApi.confirmCloudPasswordReset(
        emailInput.trim(),
        resetCodeInput.trim(),
        resetNewPwdInput.trim(),
        null
      );
      setForgotPasswordOpen(false);
      setResetCodeInput("");
      setResetNewPwdInput("");
      setPasswordInput("");
      setAuthMode("login");
      showToast(t("app.passwordResetSuccessToast"));
    } catch (e) {
      showToast(String(e));
    } finally {
      setResetBusy(false);
    }
  };

  const handleSavePrivateCloud = async () => {
    if (!privateNodeInput.trim()) return;
    setPrivateBusy(true);
    try {
      const pc = await remoteApi.setPrivateCloudConfig(privateNodeInput.trim(), privateKeyInput);
      setPrivateCloud(pc);
      setPrivateNodeInput("");
      setPrivateKeyInput("");
      setAccountModalOpen(false);
      manualDisconnectIdsRef.current.clear();
      void remoteApi
        .listPrivateCloudPeers()
        .then((peers) => applyCloudNodeSources({ private: peers }))
        .catch(() => {});
      void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
      showToast(t("hosts.privateCloudSavedToast"));
    } catch (e) {
      showToast(String(e));
    } finally {
      setPrivateBusy(false);
    }
  };

  const handleClearPrivateCloud = async () => {
    setPrivateBusy(true);
    try {
      const pc = await remoteApi.clearPrivateCloudConfig();
      setPrivateCloud(pc);
      cloudSyncSeqRef.current += 1;
      applyCloudNodeSources(
        { private: [] },
        { markLoaded: Boolean(account?.signed_in && cloudNodesLoaded) }
      );
      void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
    } catch (e) {
      showToast(String(e));
    } finally {
      setPrivateBusy(false);
    }
  };

  const toggleGroupCollapse = (groupId: string, defaultCollapsed = false) => {
    setCollapsedGroups((prev) => ({
      ...prev,
      [groupId]: !(prev[groupId] ?? defaultCollapsed),
    }));
  };

  const openSettings = (
    targetMenu?: SettingsMenuSection | "announcements",
    opts?: { toggleIfActive?: boolean }
  ) => {
    // Keep legacy callers on their current page instead of navigating to a removed tab.
    if (targetMenu === "announcements") {
      setAnnouncementsOpen(true);
      return;
    }
    const validMenu = typeof targetMenu === "string" ? targetMenu : undefined;
    if (!isMobileClient() && activeSection === "settings" && opts?.toggleIfActive && !validMenu) {
      setActiveSection(prevNonSettingsSectionRef.current || "devices");
      return;
    }
    setSettingsMenuRequest((prev) => ({
      section: validMenu,
      seq: prev.seq + 1,
    }));
    setActiveSection("settings");
  };

  const handleUpdateRelaySyncSettings = useCallback(
    async (opts: {
      enabled?: boolean;
      includeKeys?: boolean;
      passphrase?: string | null;
      wipeCloudCopy?: boolean;
    }) => {
      if (opts.wipeCloudCopy) {
        setRelaySyncEnabled(false);
        relaySyncEnabledRef.current = false;
        setCloudE2eeNeedsUnlock(false);
        localRelaySyncOptOutRef.current = true;
        try {
          window.localStorage.setItem("kuku-remote-relay-sync-local-optout", "1");
        } catch {
          // ignore storage error
        }
        await remoteApi
          .syncUiPreferences({ relaySyncEnabled: false })
          .catch(() => {});
        await pushCloudPrefsNow({ syncEnabled: false }).catch((err) =>
          showToast(String(err))
        );
        setHasCloudRelaySyncEnvelope(false);
        showToast(t("relaySync.cloudCopyWipedToast"));
        return;
      }

      const nextEnabled =
        opts.enabled !== undefined ? opts.enabled : relaySyncEnabledRef.current;
      const nextIncludeKeys =
        opts.includeKeys !== undefined
          ? opts.includeKeys
          : relaySyncIncludeKeysRef.current;
      let nextPass = relaySyncPassphraseRef.current;

      if (opts.passphrase !== undefined) {
        const cleanPass = opts.passphrase && opts.passphrase.trim() ? opts.passphrase.trim() : null;
        await remoteApi.setRelaySyncPassphrase(cleanPass);
        setRelaySyncPassphraseState(cleanPass);
        relaySyncPassphraseRef.current = cleanPass;
        nextPass = cleanPass;
        if (cleanPass) {
          showToast(t("relaySync.passphraseSavedToast"));
        }
      }

      setRelaySyncEnabled(nextEnabled);
      relaySyncEnabledRef.current = nextEnabled;
      setRelaySyncIncludeKeys(nextIncludeKeys);
      relaySyncIncludeKeysRef.current = nextIncludeKeys;

      if (!nextEnabled) {
        localRelaySyncOptOutRef.current = true;
        try {
          window.localStorage.setItem("kuku-remote-relay-sync-local-optout", "1");
        } catch {
          // ignore storage error
        }
      } else {
        localRelaySyncOptOutRef.current = false;
        try {
          window.localStorage.removeItem("kuku-remote-relay-sync-local-optout");
        } catch {
          // ignore storage error
        }
      }

      await remoteApi
        .syncUiPreferences({
          relaySyncEnabled: nextEnabled,
          relaySyncIncludeKeys: nextIncludeKeys,
        })
        .catch(() => {});

      if (!nextEnabled) {
        return;
      }

      // Before pushing local nodes on opt-in, merge any existing cloud envelope first so
      // turning sync ON on a second device never clobbers nodes uploaded by Device A.
      let mergedNodes = selfHostedNodesLatestRef.current;
      const existingEnv = parseCloudClientPreferences(
        accountLatestRef.current?.client_prefs_json
      )?.selfHostedRelays;
      if (existingEnv?.enabled) {
        if (existingEnv.mode === "e2ee" && existingEnv.encryptedBundle) {
          if (nextPass) {
            try {
              const decoded = await decodeRelayBundleCode(
                existingEnv.encryptedBundle,
                nextPass
              );
              const { merged, mergedDeletedIds, changedLocal } =
                mergeSelfHostedRelayLists(
                  mergedNodes,
                  decoded,
                  existingEnv.deletedIds,
                  loadRelayTombstones()
                );
              saveRelayTombstones(mergedDeletedIds);
              if (changedLocal) {
                mergedNodes = await remoteApi.replaceSelfHostedRelays(merged);
                setSelfHostedNodes(mergedNodes);
              }
              setCloudE2eeNeedsUnlock(false);
            } catch {
              setCloudE2eeNeedsUnlock(true);
              return;
            }
          } else if (nextIncludeKeys) {
            setCloudE2eeNeedsUnlock(true);
            return;
          }
        } else if (existingEnv.mode === "metadata_only" && existingEnv.nodes) {
          const { merged, mergedDeletedIds, changedLocal } =
            mergeSelfHostedRelayLists(
              mergedNodes,
              existingEnv.nodes as SelfHostedRelayNode[],
              existingEnv.deletedIds,
              loadRelayTombstones()
            );
          saveRelayTombstones(mergedDeletedIds);
          if (changedLocal) {
            mergedNodes = await remoteApi.replaceSelfHostedRelays(merged);
            setSelfHostedNodes(mergedNodes);
          }
        }
      }

      if (nextIncludeKeys && !nextPass) {
        return;
      }
      await pushCloudPrefsNow({
        nodes: mergedNodes,
        syncEnabled: true,
        includeKeys: nextIncludeKeys,
        passphrase: nextPass,
      }).catch((err) => showToast(String(err)));
    },
    [pushCloudPrefsNow, showToast, t]
  );

  const handleUnlockCloudRelaySync = useCallback(
    async (passphrase: string): Promise<boolean> => {
      const cleanPass = passphrase.trim();
      if (!cleanPass) return false;
      const env = parseCloudClientPreferences(
        accountLatestRef.current?.client_prefs_json
      )?.selfHostedRelays;
      if (!env?.enabled || !env.encryptedBundle) {
        await remoteApi.setRelaySyncPassphrase(cleanPass);
        setRelaySyncPassphraseState(cleanPass);
        relaySyncPassphraseRef.current = cleanPass;
        setCloudE2eeNeedsUnlock(false);
        return true;
      }
      try {
        const remoteNodes = await decodeRelayBundleCode(
          env.encryptedBundle,
          cleanPass
        );
        await remoteApi.setRelaySyncPassphrase(cleanPass);
        setRelaySyncPassphraseState(cleanPass);
        relaySyncPassphraseRef.current = cleanPass;
        setCloudE2eeNeedsUnlock(false);
        setRelaySyncEnabled(true);
        relaySyncEnabledRef.current = true;
        setRelaySyncIncludeKeys(true);
        relaySyncIncludeKeysRef.current = true;
        localRelaySyncOptOutRef.current = false;
        try {
          window.localStorage.removeItem("kuku-remote-relay-sync-local-optout");
        } catch {
          // ignore
        }
        await remoteApi
          .syncUiPreferences({
            relaySyncEnabled: true,
            relaySyncIncludeKeys: true,
          })
          .catch(() => {});

        const curLocal = await remoteApi
          .listSelfHostedRelays()
          .catch(() => selfHostedNodesLatestRef.current);
        const { merged, mergedDeletedIds } = mergeSelfHostedRelayLists(
          curLocal,
          remoteNodes,
          env.deletedIds,
          loadRelayTombstones()
        );
        saveRelayTombstones(mergedDeletedIds);
        const saved = await remoteApi.replaceSelfHostedRelays(merged);
        setSelfHostedNodes(saved);
        if (saved.length > remoteNodes.length) {
          scheduleCloudPrefsUpload(undefined, undefined, saved);
        }
        void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
        showToast(t("relaySync.unlockedSyncedToast", { count: saved.length }));
        return true;
      } catch {
        showToast(t("relaySync.errDecryptFailed"));
        return false;
      }
    },
    [scheduleCloudPrefsUpload, showToast, t]
  );

  const handleToggleWallPin = useCallback(
    (item: {
      hostId: string;
      targetId: string;
      label: string;
      platform: string;
      nodeKind?: RemoteNodeKind;
      savedAddr?: string | null;
    }) => {
      const { added } = toggleScreenWallItem(screenWallConfig, item);
      setScreenWallConfig((prev) => toggleScreenWallItem(prev, item).next);
      showToast(
        t(added ? "wall.addedToast" : "wall.removedToast", {
          name: item.label,
        })
      );
    },
    [screenWallConfig, showToast, t]
  );

  const handleConnectWallTile = useCallback(
    (tile: ResolvedWallTile) => {
      const hostId = tile.item.hostId;
      if (wallConnectingHostIds.has(hostId)) return;
      manualDisconnectIdsRef.current.delete(hostId);

      const attemptWallConnect = async (pinOverride?: string, allowFallback = false) => {
        setWallConnectingHostIds((prev) => {
          if (prev.has(hostId)) return prev;
          const next = new Set(prev);
          next.add(hostId);
          return next;
        });
        try {
          if (tile.cloudNode) {
            const view = await remoteApi.smartConnectMeshNode(
              tile.cloudNode,
              pinOverride ?? "",
              effectiveSelfHostedRelayId,
              selectedOfficialNodeId || null,
              false,
              false,
              allowFallback
            );
            setPinPrompt(null);
            setPinPromptError(null);
            setPinPromptSubmitting(false);
            await activateConnectedHost(view, tile.item.targetId, "wall");
            return;
          }
          const directAddr = (
            tile.lanPeer?.addr ??
            tile.bookmark?.addr ??
            tile.item.savedAddr ??
            ""
          ).trim();
          if (!directAddr) return;
          const view = await remoteApi.connectRemoteHost(
            directAddr,
            pinOverride ?? tile.bookmark?.security_pin ?? null,
            true
          );
          setPinPrompt(null);
          setPinPromptError(null);
          setPinPromptSubmitting(false);
          await activateConnectedHost(view, tile.item.targetId, "wall");
          const bms = await remoteApi.listSavedBookmarks();
          setBookmarks(bms);
        } catch (err) {
          const fb = parseFallbackConsentError(err);
          if (fb && !allowFallback) {
            setFallbackConsentPrompt({
              relayName: fb.relayName,
              detail: fb.detail,
              targetLabel: tile.displayTitle,
              onApproveOnce: () => {
                void attemptWallConnect(pinOverride, true);
              },
            });
            return;
          }
          if (isPinAuthError(err)) {
            setPinPromptInput("");
            setPinPromptError(pinOverride ? formatConnectError(err) : null);
            setPinPrompt({
              label: tile.displayTitle,
              retryWithPin: (enteredPin) => {
                void attemptWallConnect(enteredPin, allowFallback);
              },
            });
            return;
          }
          showToast(formatConnectError(err));
        } finally {
          setWallConnectingHostIds((prev) => {
            if (!prev.has(hostId)) return prev;
            const next = new Set(prev);
            next.delete(hostId);
            return next;
          });
        }
      };

      void attemptWallConnect();
    },
    [
      activateConnectedHost,
      effectiveSelfHostedRelayId,
      formatConnectError,
      isPinAuthError,
      selectedOfficialNodeId,
      showToast,
      wallConnectingHostIds,
    ]
  );

  const handleEnterVmControl = (
    hostId: string,
    target: RemoteTargetSummary,
    viewOnly = false
  ) => {
    setSelectedHostId(hostId);
    setSelectedTargetId(target.id);
    setMiniPipOpen(false);
    setViewOnlyMode(viewOnly);
    try {
      if (viewOnly) {
        window.localStorage.setItem("kuku-remote-next-viewonly", String(Date.now()));
      } else {
        window.localStorage.removeItem("kuku-remote-next-viewonly");
      }
    } catch {
      // ignore
    }
    if (isNativeMobilePlatform()) {
      setActiveSection("stage");
      return;
    }
    void remoteApi
      .openVmRemoteWindow(
        hostId,
        target.id,
        target.name,
        target.resolution[0],
        target.resolution[1],
        false,
        stageShortcutPrefsRef.current.desktopStageWindowMode === "tabs",
        !stageShortcutPrefsRef.current.desktopSeparateStageWindow
      )
      .catch(() => {
        setActiveSection("stage");
      });
  };

  const disconnectHostCleanly = useCallback(
    async (hostId: string): Promise<void> => {
      const hostObj = hosts.find((h) => h.host_id === hostId);
      const tid = hostObj?.targets[0]?.id ?? "display-0";
      const hostPrivacy = resolveHostPrivacyPreferences(hostId, stageShortcutPrefsRef.current);
      if (hostPrivacy.lockHostOnExit) {
        void remoteApi.sendRemoteKeyCombo(hostId, tid, "lock_screen").catch(() => {});
      }
      if (restoreSoundOnExit && hostMuted) {
        void remoteApi.sendRemoteKeyCombo(hostId, tid, "host_mute_off").catch(() => {});
        setHostMuted(false);
      }
      const wasBlackoutActive =
        Boolean(blackoutActiveByHostRef.current[hostId]) ||
        (hostId === selectedHostIdRef.current && blackoutEnabled);
      blackoutActiveByHostRef.current[hostId] = false;
      delete blackoutAutoAppliedKeyRef.current[hostId];
      if (wasBlackoutActive) {
        void remoteApi.controlRemoteTarget(hostId, tid, "blackout_off").catch(() => {});
        if (hostId === selectedHostIdRef.current) {
          setBlackoutEnabled(false);
        }
      }
      remoteApi.resetSessionTraffic(hostId);
      setSessionTrafficBytes(0);
      setMiniPipOpen(false);
      setCssRotated90(0);
      setStageReconnectStatus(null);
      setRetainedStage((prev) => (prev?.host.host_id === hostId ? null : prev));
      if (zeroFrameRelayFailoverHostRef.current?.hostId === hostId) {
        zeroFrameRelayFailoverHostRef.current = null;
      }
      manualDisconnectIdsRef.current.add(hostId);
      knownConnectedRef.current.delete(hostId);
      pendingReconnectRef.current.delete(hostId);
      setHasPendingReconnect(pendingReconnectRef.current.size > 0);
      setHostCursorHidden(false);
      blackoutCursorUncloakedRef.current = false;
      setBlackoutCursorUncloaked(false);
      hostCursorHiddenRef.current = false;
      const createdVirtualIds = Array.from(activeVirtualDisplayTargetsRef.current.get(hostId) ?? []);
      activeVirtualDisplayTargetsRef.current.delete(hostId);
      for (const vid of createdVirtualIds) {
        try {
          await remoteApi.removeRemoteVirtualDisplay(hostId, vid);
        } catch {
          // best-effort teardown before socket drop
        }
      }
      try {
        await remoteApi.disconnectRemoteHost(hostId);
      } finally {
        await refreshHosts();
      }
    },
    [hosts, lockHostOnExit, restoreSoundOnExit, hostMuted, blackoutEnabled, refreshHosts]
  );

  refreshHostsRef.current = refreshHosts;

  const flushInputForTabSwitch = useCallback(
    (prevHostId: string | null, prevTargetId: string | null) => {
      hybridMetaCtrlRef.current.reset();
      if (prevHostId) {
        for (const u of heldHidUsagesRef.current.values()) {
          void remoteApi.sendRemoteHidKey(prevHostId, u, false, 0).catch(() => {});
        }
      }
      heldHidUsagesRef.current.clear();
      if (stickyModifiersRef.current !== 0) {
        stickyModifiersRef.current = 0;
        setStickyModifiers(0);
      }
      heldEdgeModifiersRef.current = 0;
      heldFloatingButtonsRef.current = 0;
      heldMouseButtonsRef.current = 0;
      virtualCursorRef.current = { ...virtualCursorRef.current, dragging: false };
      setVirtualCursor(virtualCursorRef.current);
      touchGestureRef.current.pointers.clear();
      touchGestureRef.current.directDownActive = false;
      touchGestureRef.current.touchActionMode = "idle";
      exitRelativeMouseLock(prevHostId, prevTargetId);
      if (prevHostId && prevTargetId) {
        void remoteApi.releaseRemoteModifiers(prevHostId, prevTargetId).catch(() => {});
      }
      setHandToolActive(false);
      handToolActiveRef.current = false;
      setSpacePanHeld(false);
      spacePanHeldRef.current = false;
    },
    [exitRelativeMouseLock]
  );

  const applyStageWindowPayload = useCallback(
    (payload: StageWindowTabsPayload | null) => {
      if (!payload) return;
      const myLabel = getCurrentWindowLabel();
      if (myLabel && payload.windowLabel && payload.windowLabel !== myLabel) {
        return;
      }
      setStageWindowPayload(payload);
      if (payload.tabs.length === 0) return;
      const safeIdx = Math.max(0, Math.min(payload.tabs.length - 1, payload.activeIndex ?? 0));
      const activeEntry = payload.tabs[safeIdx];
      if (!activeEntry) return;
      const curHostId = selectedHostIdRef.current;
      const curTargetId = selectedTargetIdRef.current;
      if (activeEntry.hostId !== curHostId || activeEntry.targetId !== curTargetId) {
        releaseAllHeldKeysRef.current?.(true);
        flushInputForTabSwitch(curHostId, curTargetId);
        if (activeEntry.hostId !== curHostId) {
          renderedFramesInSessionRef.current = 0;
          streamDimsRef.current = { w: 0, h: 0 };
          setSessionTrafficBytes(remoteApi.getSessionTrafficBytes(activeEntry.hostId));
          setCssRotated90(0);
          setStageReconnectStatus(null);
          const hostDisplayPrefs = resolveInitialStageDisplayPrefs(activeEntry.hostId);
          setStageViewportState((prev) => {
            const nextState: StageViewportState = {
              ...prev,
              scaleMode: hostDisplayPrefs.scaleMode,
              customPhysicalScale: hostDisplayPrefs.customPhysicalScale,
              panOffset: { x: 0, y: 0 },
            };
            stageViewportStateRef.current = nextState;
            return nextState;
          });
          setQualityPreset(hostDisplayPrefs.qualityPreset);
          setTargetStreamFps(hostDisplayPrefs.userStreamFps);
          setCustomBitrateMbps(hostDisplayPrefs.customBitrateMbps);
          void refreshHostsRef.current?.();
        } else {
          handleResetViewport();
        }
        lastSeqRef.current = 0;
        selectedHostIdRef.current = activeEntry.hostId;
        selectedTargetIdRef.current = activeEntry.targetId;
        setSelectedHostId(activeEntry.hostId);
        setSelectedTargetId(activeEntry.targetId);
      }
    },
    [flushInputForTabSwitch, handleResetViewport]
  );
  applyStageWindowPayloadRef.current = applyStageWindowPayload;

  const handleSelectHostTab = useCallback(
    (entry: StageTabEntry) => {
      if (windowView.kind !== "vm") return;
      releaseAllHeldKeysRef.current?.(true);
      flushInputForTabSwitch(selectedHostIdRef.current, selectedTargetIdRef.current);
      void remoteApi
        .activateStageWindowTab(entry.hostId, entry.targetId)
        .then((next) => {
          applyStageWindowPayload(next);
        })
        .catch((err) => showToast(localizeRemoteError(err, t)));
    },
    [applyStageWindowPayload, flushInputForTabSwitch, showToast, t, windowView.kind]
  );
  handleSelectHostTabRef.current = handleSelectHostTab;

  const handleCloseHostTab = useCallback(
    async (entry: StageTabEntry) => {
      const tabs = stageWindowPayloadRef.current?.tabs ?? [];
      if (windowView.kind === "vm" && !isDedicatedSlotWindowRef.current && tabs.length > 1) {
        if (entry.hostId === selectedHostIdRef.current) {
          releaseAllHeldKeysRef.current?.(true);
          flushInputForTabSwitch(entry.hostId, entry.targetId);
        }
        const myLabel = stageWindowPayloadRef.current?.windowLabel || getCurrentWindowLabel();
        const otherWindows = await remoteApi
          .listOpenStageWindows()
          .catch(() => [] as StageWindowSummary[]);
        const openElsewhere =
          tabs.filter((tb) => tb.hostId === entry.hostId).length > 1 ||
          otherWindows.some(
            (w) => w.windowLabel !== myLabel && w.tabs.some((tb) => tb.hostId === entry.hostId)
          );
        if (!openElsewhere && entry.hostId === selectedHostIdRef.current) {
          const hostPrivacy = resolveHostPrivacyPreferences(
            entry.hostId,
            stageShortcutPrefsRef.current
          );
          if (hostPrivacy.lockHostOnExit) {
            void remoteApi
              .sendRemoteKeyCombo(entry.hostId, entry.targetId, "lock_screen")
              .catch(() => {});
          }
          if (restoreSoundOnExit && hostMuted) {
            void remoteApi
              .sendRemoteKeyCombo(entry.hostId, entry.targetId, "host_mute_off")
              .catch(() => {});
            setHostMuted(false);
          }
          const wasBlackoutActive =
            Boolean(blackoutActiveByHostRef.current[entry.hostId]) || blackoutEnabled;
          blackoutActiveByHostRef.current[entry.hostId] = false;
          delete blackoutAutoAppliedKeyRef.current[entry.hostId];
          if (wasBlackoutActive) {
            void remoteApi
              .controlRemoteTarget(entry.hostId, entry.targetId, "blackout_off")
              .catch(() => {});
            setBlackoutEnabled(false);
          }
        }
        try {
          const next = await remoteApi.closeStageWindowTab(entry.hostId, entry.targetId, true);
          applyStageWindowPayload(next);
          await refreshHosts();
        } catch (err) {
          showToast(localizeRemoteError(err, t));
        }
        return;
      }
      if (windowView.kind === "vm") {
        void disconnectHostCleanly(entry.hostId).finally(() => {
          void remoteApi.closeCurrentRemoteWindow(entry.hostId, false).catch(() => {
            void remoteApi.closeCurrentWindowFallback().catch(() => {});
          });
        });
      }
    },
    [
      applyStageWindowPayload,
      blackoutEnabled,
      disconnectHostCleanly,
      flushInputForTabSwitch,
      hostMuted,
      lockHostOnExit,
      refreshHosts,
      restoreSoundOnExit,
      showToast,
      t,
      windowView.kind,
    ]
  );

  const handleReorderHostTab = useCallback(
    (fromIndex: number, toIndex: number) => {
      if (windowView.kind !== "vm" || fromIndex === toIndex) return;
      void remoteApi
        .reorderStageWindowTab(fromIndex, toIndex)
        .then((next) => applyStageWindowPayload(next))
        .catch((err) => showToast(localizeRemoteError(err, t)));
    },
    [applyStageWindowPayload, showToast, t, windowView.kind]
  );

  const handleDetachHostTab = useCallback(
    (entry: StageTabEntry, dropX?: number, dropY?: number) => {
      if (windowView.kind !== "vm") return;
      releaseAllHeldKeysRef.current?.(true);
      flushInputForTabSwitch(selectedHostIdRef.current, selectedTargetIdRef.current);
      void remoteApi
        .detachStageTabToWindow(entry.hostId, entry.targetId, dropX ?? null, dropY ?? null)
        .then(() => remoteApi.getStageWindowTabs())
        .then((next) => applyStageWindowPayload(next))
        .catch((err) => showToast(localizeRemoteError(err, t)));
    },
    [applyStageWindowPayload, flushInputForTabSwitch, showToast, t, windowView.kind]
  );

  const handleProbeStageTabDrag = useCallback(
    (
      hostId: string,
      clientX: number,
      clientY: number,
      tabTitle?: string | null
    ): Promise<StageTabDropProbeResult> =>
      remoteApi.probeStageTabDropTarget(hostId, clientX, clientY, tabTitle ?? null),
    []
  );

  const handleCompleteStageTabDrop = useCallback(
    async (
      hostId: string,
      targetId: string | null,
      clientX: number,
      clientY: number,
      allowDetach: boolean
    ): Promise<StageTabDropActionResult> => {
      releaseAllHeldKeysRef.current?.(true);
      flushInputForTabSwitch(selectedHostIdRef.current, selectedTargetIdRef.current);
      try {
        const res = await remoteApi.completeStageTabDrop(
          hostId,
          targetId,
          clientX,
          clientY,
          allowDetach
        );
        if (res.action !== "none") {
          const next = await remoteApi.getStageWindowTabs().catch(() => null);
          applyStageWindowPayload(next);
        }
        return res;
      } catch (err) {
        showToast(localizeRemoteError(err, t));
        return { action: "none", targetWindowLabel: null };
      }
    },
    [applyStageWindowPayload, flushInputForTabSwitch, showToast, t]
  );

  const handleCancelStageTabDrag = useCallback(() => {
    void remoteApi.cancelStageTabDrag().catch(() => {});
  }, []);

  const handleMergeWindowIntoCurrent = useCallback(
    async (sourceWindowLabel: string) => {
      if (windowView.kind !== "vm") return;
      const myLabel = stageWindowPayloadRef.current?.windowLabel || getCurrentWindowLabel();
      if (!myLabel || sourceWindowLabel === myLabel) return;
      try {
        const openWins = await remoteApi.listOpenStageWindows();
        const src = openWins.find((w) => w.windowLabel === sourceWindowLabel);
        if (!src) return;
        const tabsToMerge =
          src.tabs.length > 0
            ? src.tabs
            : src.activeHostId
            ? [{ hostId: src.activeHostId, targetId: "display-0", title: src.activeTitle }]
            : [];
        for (const tab of tabsToMerge) {
          await remoteApi.mergeStageTabIntoWindow(tab.hostId, myLabel, null);
        }
        const next = await remoteApi.getStageWindowTabs();
        applyStageWindowPayload(next);
        await refreshHosts();
      } catch (err) {
        showToast(localizeRemoteError(err, t));
      }
    },
    [applyStageWindowPayload, refreshHosts, showToast, t, windowView.kind]
  );

  const handleMergeAllWindowsIntoCurrent = useCallback(() => {
    if (windowView.kind !== "vm") return;
    void remoteApi
      .mergeAllStageWindowsIntoCurrent()
      .then((next) => {
        applyStageWindowPayload(next);
        return refreshHosts();
      })
      .catch((err) => showToast(localizeRemoteError(err, t)));
  }, [applyStageWindowPayload, refreshHosts, showToast, t, windowView.kind]);

  const refreshPortMappingState = useCallback(async () => {
    const [rules, tunnels] = await Promise.all([
      remoteApi.listPortMappingRules().catch(() => [] as PortMappingRuleRuntimeView[]),
      remoteApi.listEphemeralTunnels().catch(() => [] as EphemeralTunnelInfo[]),
    ]);
    setPortMappingRules(rules);
    setEphemeralTunnels(tunnels);
  }, []);

  useEffect(() => {
    void refreshPortMappingState();
    let cancelled = false;
    let unlistenFn: (() => void) | null = null;
    void listen("port-mapping-state-changed", () => {
      if (!cancelled) {
        void refreshPortMappingState();
      }
    })
      .then((fn) => {
        if (cancelled) {
          fn();
        } else {
          unlistenFn = fn;
        }
      })
      .catch(() => {});
    return () => {
      cancelled = true;
      if (unlistenFn) unlistenFn();
    };
  }, [refreshPortMappingState]);

  useEffect(() => {
    if (!portMappingModalOpen) return;
    void refreshPortMappingState();
    const timer = window.setInterval(() => {
      if (typeof document !== "undefined" && document.hidden) return;
      void refreshPortMappingState();
    }, 3000);
    return () => window.clearInterval(timer);
  }, [portMappingModalOpen, refreshPortMappingState]);

  const { portMappingActiveCountByDevice, portMappingTotalActiveCount } = useMemo(() => {
    const counts: Record<string, number> = {};
    let total = 0;
    for (const item of portMappingRules) {
      if (item.status === "active" || item.status === "degraded") {
        counts[item.rule.device_id] = (counts[item.rule.device_id] ?? 0) + 1;
        total += 1;
      }
    }
    return { portMappingActiveCountByDevice: counts, portMappingTotalActiveCount: total };
  }, [portMappingRules]);

  const portMappingDevices = useMemo<PortMappingDeviceOption[]>(() => {
    const map = new Map<string, PortMappingDeviceOption>();
    for (const h of hosts) {
      const supportsPm = h.targets.some((tg) =>
        tg.capabilities.port_mapping
          ? tg.capabilities.port_mapping.supported
          : Boolean(
              tg.capabilities.terminal?.supports_tcp_tunnel &&
                tg.capabilities.terminal.tcp_tunnel_scope !== "disabled"
            )
      );
      const guestBlocked = h.targets.some((tg) =>
        Boolean(tg.capabilities.port_mapping?.guest_blocked)
      );
      map.set(h.host_id, {
        id: h.host_id,
        name: deviceMetaMap[h.host_id]?.remark || h.host_name || h.host_id,
        online: true,
        connected: h.connected,
        platformKind: h.host_platform,
        supportsPortMapping: supportsPm,
        guestBlocked,
      });
    }
    for (const n of cloudNodes) {
      if (agentHostStatus?.host_id && n.device_id === agentHostStatus.host_id) continue;
      if (map.has(n.device_id)) continue;
      const supportsPm = n.targets.some((tg) =>
        tg.capabilities.port_mapping
          ? tg.capabilities.port_mapping.supported
          : Boolean(
              tg.capabilities.terminal?.supports_tcp_tunnel &&
                tg.capabilities.terminal.tcp_tunnel_scope !== "disabled"
            )
      );
      map.set(n.device_id, {
        id: n.device_id,
        name: deviceMetaMap[n.device_id]?.remark || n.display_name || n.device_id,
        online: n.online,
        connected: false,
        platformKind: n.os_platform,
        supportsPortMapping: n.targets.length > 0 ? supportsPm : true,
        guestBlocked: false,
      });
    }
    for (const bm of bookmarks) {
      if (map.has(bm.host_id)) continue;
      map.set(bm.host_id, {
        id: bm.host_id,
        name: deviceMetaMap[bm.host_id]?.remark || bm.host_name || bm.host_id,
        online: false,
        connected: false,
        supportsPortMapping: true,
        guestBlocked: false,
      });
    }
    return Array.from(map.values());
  }, [hosts, cloudNodes, bookmarks, deviceMetaMap, agentHostStatus?.host_id]);

  const requestDisconnectHostWithConfirm = useCallback(
    (hostId: string) => {
      if ((portMappingActiveCountByDevice[hostId] ?? 0) > 0) {
        setDisconnectConfirmHostId(hostId);
        return;
      }
      void disconnectHostCleanly(hostId);
    },
    [disconnectHostCleanly, portMappingActiveCountByDevice]
  );

  const handleRemoveCloudDevice = useCallback(
    (
      deviceId: string,
      lanAddrs: string[],
      displayName: string,
      toastKey: "hosts.deviceRemovedToast" | "kuku.deviceSignedOutToast" = "hosts.deviceRemovedToast"
    ) => {
      void remoteApi
        .remoteSignOutDesktopDevice(deviceId, lanAddrs)
        .then(() => {
          cloudSyncSeqRef.current += 1;
          const reqSeq = cloudSyncSeqRef.current;
          void disconnectHostCleanly(deviceId);
          applyCloudNodeSources({
            official: officialCloudNodesRef.current.filter((n) => n.device_id !== deviceId),
          });
          if (accountLatestRef.current?.signed_in && accountLatestRef.current.cloud_url) {
            void remoteApi
              .listCloudMeshNodes()
              .then((nodes) => {
                if (reqSeq !== cloudSyncSeqRef.current) return;
                applyCloudNodeSources({ official: nodes });
              })
              .catch(() => {});
          }
          showToast(t(toastKey, { name: displayName }));
        })
        .catch((e) => showToast(String(e)));
    },
    [applyCloudNodeSources, disconnectHostCleanly, showToast, t]
  );

  const handleOpenPortMapping = useCallback(
    (deviceId?: string, prefill?: PortMappingPrefillRequest) => {
      const cleanId =
        (deviceId ?? "").trim() ||
        selectedHostId ||
        hosts[0]?.host_id ||
        portMappingDevices[0]?.id ||
        "";
      setPortMappingDeviceId(cleanId);
      setPortMappingPrefill(prefill ?? null);
      setPortMappingModalOpen(true);
      void refreshPortMappingState();
    },
    [hosts, portMappingDevices, refreshPortMappingState, selectedHostId]
  );

  const handleConnectTunnelOnly = useCallback(
    (deviceId: string) => {
      const node = cloudNodes.find((n) => n.device_id === deviceId);
      if (node) {
        handleConnectCloudMesh(node, node.targets[0]?.id, "none", false);
        return;
      }
      const bm = bookmarks.find((b) => b.host_id === deviceId);
      if (bm) {
        void handleConnect(bm.addr, bm.security_pin || null, bm.host_name);
      }
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [bookmarks, cloudNodes]
  );

  const handleSelectConnectedTarget = (
    host: ConnectedHostView,
    target: RemoteTargetSummary,
    dest: "stage" | "transfer" | "terminal",
    viewOnly = false
  ) => {
    setSelectedHostId(host.host_id);
    setSelectedTargetId(target.id);
    if (dest === "stage") {
      if (target.capabilities.node_kind === "linux_server" || target.resolution[0] === 0) {
        setActiveSection("terminal");
        return;
      }
      if (windowView.kind === "main" && !isNativeMobilePlatform()) {
        handleEnterVmControl(host.host_id, target, viewOnly);
        return;
      }
      setViewOnlyMode(viewOnly);
    }
    setActiveSection(dest);
  };

  const handleConnectCloudMesh = (
    node: MeshNodeSummary,
    targetId?: string,
    dest: "window" | "wall" | "transfer" | "terminal" | "none" = "window",
    viewOnly = false,
    allowOfficialFallback = false
  ) => {
    setViewOnlyMode(viewOnly);
    try {
      if (viewOnly) {
        window.localStorage.setItem("kuku-remote-next-viewonly", String(Date.now()));
      } else {
        window.localStorage.removeItem("kuku-remote-next-viewonly");
      }
    } catch {
      // ignore
    }
    manualDisconnectIdsRef.current.delete(node.device_id);
    triggerHapticSafe("light");
    const mySeq = ++connectSeqRef.current;
    setConnecting(true);
    setPendingStageConnect({
      seq: mySeq,
      hostId: node.device_id,
      label: node.display_name,
      subtitle: node.os_platform,
      dest,
    });
    const immediateToStage =
      dest === "window" && isNativeMobilePlatform() && node.os_platform.toLowerCase() !== "linux";
    if (dest === "terminal") {
      if (selectedHostId && selectedHostId !== node.device_id) {
        selectedHostIdRef.current = null;
        setSelectedHostId(null);
        setSelectedTargetId(null);
      }
      setActiveSection("terminal");
    } else if (dest === "transfer") {
      setActiveSection("transfer");
    } else if (immediateToStage) {
      if (selectedHostId && selectedHostId !== node.device_id) {
        selectedHostIdRef.current = null;
        setSelectedHostId(null);
        setSelectedTargetId(null);
      }
      setActiveSection("stage");
    }
    void remoteApi
      .smartConnectMeshNode(
        node,
        "",
        effectiveSelfHostedRelayId,
        selectedOfficialNodeId || null,
        false,
        false,
        allowOfficialFallback
      )
      .then((view) => {
        if (mySeq !== connectSeqRef.current) {
          if (!hosts.some((h) => h.host_id === view.host_id)) {
            void remoteApi.disconnectRemoteHost(view.host_id).catch(() => {});
          }
          return;
        }
        setPendingStageConnect(null);
        return activateConnectedHost(view, targetId, dest);
      })
      .catch((e) => {
        if (mySeq !== connectSeqRef.current) return;
        setPendingStageConnect(null);
        if (immediateToStage) {
          setActiveSection((cur) => (cur === "stage" ? "devices" : cur));
        }
        const fb = parseFallbackConsentError(e);
        if (fb && !allowOfficialFallback) {
          setFallbackConsentPrompt({
            relayName: fb.relayName,
            detail: fb.detail,
            targetLabel: node.display_name,
            onApproveOnce: () => {
              handleConnectCloudMesh(node, targetId, dest, viewOnly, true);
            },
          });
          return;
        }
        if (isPinAuthError(e) || isRateLimitedAuthError(e)) {
          setPinInput("");
        }
        if (isPinAuthError(e)) {
          setPinPromptInput("");
          setPinPromptError(null);
          setPinPrompt({
            label: node.display_name,
            meshNode: node,
            meshTargetId: targetId,
            meshDest: dest,
          });
          return;
        }
        if (pinPromptRef.current?.livePending) {
          setPinPrompt(null);
          setPinPromptError(null);
          setPinPromptSubmitting(false);
        }
        showToast(formatConnectError(e));
      })
      .finally(() => {
        if (mySeq === connectSeqRef.current) {
          setConnecting(false);
        }
      });
  };

  const isMobileUi = isMobileClient() || isNarrowViewport;
  // Only the native main window uses the macOS overlay configured in tauri.macos.conf.json.
  // Safari and iPadOS can also report a Macintosh user agent, but have no controls here.
  const macOverlay = windowView.kind === "main" && isTauriRuntime() && isLocalMacClient();

  const eligibleSecondDisplayHosts = useMemo(
    () => buildEligibleSecondDisplayHosts(hosts, cloudNodes, selfDeviceId),
    [hosts, cloudNodes, selfDeviceId]
  );

  const handleOpenWirelessSecondDisplay = useCallback(
    (preferredHostId?: string) => {
      setWirelessSecondDisplayError(null);
      setWirelessSecondDisplayHostId(preferredHostId ?? activeHostIdRef.current ?? null);
      setWirelessSecondDisplayOpen(true);
    },
    []
  );

  const resolveSecondDisplayOptionHostView = useCallback(
    async (
      option: WirelessDesktopHostOption,
      allowOfficialFallback = false
    ): Promise<ConnectedHostView> => {
      if (option.connectedHost?.connected) {
        return option.connectedHost;
      }
      if (!option.cloudNode) {
        throw new Error("Host is not connected");
      }
      const node = option.cloudNode;
      const matchedBookmark = bookmarks.find(
        (b) => b.host_id === node.device_id || b.host_id === option.id
      );
      const savedPin =
        savedAddrPinsRef.current.get(node.device_id) ??
        savedAddrPinsRef.current.get(option.id) ??
        (matchedBookmark?.addr
          ? savedAddrPinsRef.current.get(matchedBookmark.addr)
          : undefined) ??
        matchedBookmark?.security_pin ??
        "";
      return remoteApi.smartConnectMeshNode(
        node,
        savedPin,
        effectiveSelfHostedRelayId,
        selectedOfficialNodeId || null,
        false,
        false,
        allowOfficialFallback
      );
    },
    [bookmarks, effectiveSelfHostedRelayId, selectedOfficialNodeId]
  );

  const handleOpenRemoteDesktopFromSecondDisplay = useCallback(
    async (option: WirelessDesktopHostOption, allowOfficialFallback = false) => {
      setWirelessSecondDisplayError(null);
      setWirelessSecondDisplayBusy(true);
      try {
        const hostView = await resolveSecondDisplayOptionHostView(option, allowOfficialFallback);
        const primaryTarget =
          hostView.targets.find((tg) => !tg.capabilities.desktop?.is_virtual) ?? hostView.targets[0];
        if (!primaryTarget) {
          throw new Error("Host has no desktop target");
        }
        await refreshHosts();
        setWirelessSecondDisplayOpen(false);
        if (windowView.kind === "main" && !isNativeMobilePlatform()) {
          await remoteApi
            .openVmRemoteWindow(
              hostView.host_id,
              primaryTarget.id,
              `${hostView.host_name} · ${primaryTarget.name}`,
              primaryTarget.resolution[0],
              primaryTarget.resolution[1],
              false,
              stageShortcutPrefsRef.current.desktopStageWindowMode === "tabs",
              !stageShortcutPrefsRef.current.desktopSeparateStageWindow
            )
            .catch(() => {
              handleSelectStageTarget(hostView, primaryTarget);
              setActiveSection("stage");
            });
        } else {
          handleSelectStageTarget(hostView, primaryTarget);
          setActiveSection("stage");
        }
      } catch (err) {
        const fb = parseFallbackConsentError(err);
        if (fb && !allowOfficialFallback) {
          setFallbackConsentPrompt({
            relayName: fb.relayName,
            detail: fb.detail,
            targetLabel: option.cloudNode?.display_name,
            onApproveOnce: () => {
              void handleOpenRemoteDesktopFromSecondDisplay(option, true);
            },
          });
          return;
        }
        setWirelessSecondDisplayError(localizeRemoteError(err, t));
      } finally {
        setWirelessSecondDisplayBusy(false);
      }
    },
    [
      handleSelectStageTarget,
      refreshHosts,
      resolveSecondDisplayOptionHostView,
      t,
      windowView.kind,
    ]
  );

  const handleEnableAndConnectSecondDisplay = useCallback(
    async (params: WirelessSecondDisplayLaunchParams, allowOfficialFallback = false) => {
      const reqSeq = ++secondDisplayProvisionSeqRef.current;
      setWirelessSecondDisplayError(null);
      setWirelessSecondDisplayBusy(true);
      let openedRemoteForAuth = false;
      let openedAuthStandaloneWindow = false;
      const shouldOpenStandaloneWindow =
        windowView.kind === "main" && !isNativeMobilePlatform();
      try {
        const hostView = await resolveSecondDisplayOptionHostView(
          params.option,
          allowOfficialFallback
        );
        if (reqSeq !== secondDisplayProvisionSeqRef.current) return;

        const isWindowsHost = /win/i.test(hostView.host_platform || params.option.osPlatform || "");
        const driverReadyNow =
          params.option.virtualDisplayReady === true ||
          hostView.targets.some((tg) => tg.capabilities.desktop?.virtual_display_ready === true) ||
          hostView.targets.some((tg) => tg.capabilities.desktop?.is_virtual);
        const autoOpenRemoteForAuth = isWindowsHost && !driverReadyNow;

        if (autoOpenRemoteForAuth) {
          const primaryTarget =
            hostView.targets.find((tg) => !tg.capabilities.desktop?.is_virtual) ??
            hostView.targets[0];
          await refreshHosts();
          if (reqSeq !== secondDisplayProvisionSeqRef.current) return;
          setWirelessSecondDisplayOpen(false);
          setSecondDisplayStageErrorCopied(false);
          const nextProvisioning: SecondDisplayProvisioningState = {
            hostId: hostView.host_id,
            hostName: hostView.host_name,
            params,
            status: "installing",
          };
          broadcastSecondDisplayProvisioning(nextProvisioning);
          if (shouldOpenStandaloneWindow && primaryTarget) {
            try {
              await remoteApi.openVmRemoteWindow(
                hostView.host_id,
                primaryTarget.id,
                `${hostView.host_name} · ${primaryTarget.name}`,
                primaryTarget.resolution[0],
                primaryTarget.resolution[1],
                false,
                stageShortcutPrefsRef.current.desktopStageWindowMode === "tabs",
                !stageShortcutPrefsRef.current.desktopSeparateStageWindow
              );
              openedAuthStandaloneWindow = true;
            } catch {
              handleSelectStageTarget(hostView, primaryTarget);
              setActiveSection("stage");
            }
          } else {
            if (primaryTarget) {
              handleSelectStageTarget(hostView, primaryTarget);
            }
            setActiveSection("stage");
          }
          openedRemoteForAuth = true;
        }

        const beforeIds = new Set(hostView.targets.map((tg) => tg.id));
        const savedVirtScale =
          getSavedDisplaySystemScale(hostView.host_id, "", true)?.scalePercent ?? null;
        const effVirtHiDpi =
          savedVirtScale != null ? savedVirtScale > 100 : params.hiDpi;
        let updatedTargets = await remoteApi.createRemoteVirtualDisplay(
          hostView.host_id,
          params.width,
          params.height,
          params.refreshRate,
          effVirtHiDpi,
          t("secondDisplay.defaultDisplayName"),
          savedVirtScale
        );
        if (reqSeq !== secondDisplayProvisionSeqRef.current) return;
        const pickVirtualTarget = (list: RemoteTargetSummary[]) =>
          list.find((tg) => tg.capabilities.desktop?.is_virtual && !beforeIds.has(tg.id)) ??
          list.find((tg) => tg.capabilities.desktop?.is_virtual) ??
          list.find((tg) => !beforeIds.has(tg.id));
        let virt = pickVirtualTarget(updatedTargets);
        if (!virt) {
          for (let attempt = 0; attempt < 3; attempt += 1) {
            await new Promise((r) => window.setTimeout(r, 280));
            const refreshedTargets = await remoteApi.refreshHostTargets(hostView.host_id);
            if (reqSeq !== secondDisplayProvisionSeqRef.current) return;
            if (refreshedTargets.length > 0) {
              updatedTargets = refreshedTargets;
              virt = pickVirtualTarget(refreshedTargets);
              if (virt) break;
            }
          }
        }
        await refreshHosts();
        if (reqSeq !== secondDisplayProvisionSeqRef.current) return;
        broadcastSecondDisplayProvisioning(null);
        const effectiveTargets = updatedTargets.length > 0 ? updatedTargets : hostView.targets;
        const targetToOpen = virt ?? effectiveTargets[0];
        if (virt) {
          trackCreatedVirtualDisplay(hostView.host_id, virt.id);
        }
        saveDesktopTouchMode(params.touchMode);
        const shouldHideCursor = Boolean(
          params.hidePhysicalCursor && params.option.supportsHideHostCursor
        );
        saveHideHostCursorPreference(hostView.host_id, shouldHideCursor);
        setWirelessSecondDisplayOpen(false);

        if (shouldOpenStandaloneWindow && targetToOpen) {
          if (openedAuthStandaloneWindow) {
            const switchPayload: SecondDisplaySwitchPayload = {
              hostId: hostView.host_id,
              targetId: targetToOpen.id,
              targets: effectiveTargets,
              touchMode: params.touchMode,
              hidePhysicalCursor: params.hidePhysicalCursor,
              supportsHideHostCursor: params.option.supportsHideHostCursor,
              updatedAt: Date.now(),
            };
            try {
              window.localStorage.setItem(
                SECOND_DISPLAY_PENDING_SWITCH_STORAGE_KEY,
                JSON.stringify(switchPayload)
              );
            } catch {
              // ignore
            }
            void emitHostEvent("second-display-switch-target", switchPayload).catch(() => {});
          } else {
            await remoteApi
              .openVmRemoteWindow(
                hostView.host_id,
                targetToOpen.id,
                `${hostView.host_name} · ${targetToOpen.name}`,
                targetToOpen.resolution[0],
                targetToOpen.resolution[1],
                false,
                stageShortcutPrefsRef.current.desktopStageWindowMode === "tabs",
                !stageShortcutPrefsRef.current.desktopSeparateStageWindow
              )
              .catch(() => {
                handleSelectStageTarget({ ...hostView, targets: effectiveTargets }, targetToOpen);
                setDesktopTouchMode(params.touchMode);
                virtualCursorRef.current = {
                  ...virtualCursorRef.current,
                  visible: params.touchMode === "trackpad",
                  dragging: false,
                };
                setVirtualCursor(virtualCursorRef.current);
                setHostCursorHidden(shouldHideCursor);
                hostCursorHiddenRef.current = shouldHideCursor;
                setActiveSection("stage");
              });
          }
          showToast(t("secondDisplay.connectedToast", { name: hostView.host_name }));
          return;
        }

        if (virt) {
          handleSelectStageTarget(
            { ...hostView, targets: effectiveTargets },
            virt
          );
        } else {
          setSelectedHostId(hostView.host_id);
          if (hostView.targets[0]) {
            setSelectedTargetId(hostView.targets[0].id);
          }
        }
        setDesktopTouchMode(params.touchMode);
        virtualCursorRef.current = {
          ...virtualCursorRef.current,
          visible: params.touchMode === "trackpad",
          dragging: false,
        };
        setVirtualCursor(virtualCursorRef.current);
        if (shouldHideCursor) {
          setHostCursorHidden(true);
          hostCursorHiddenRef.current = true;
          void remoteApi
            .setRemoteHostCursorHidden(
              virt?.id ?? hostView.targets[0]?.id,
              true,
              hostView.host_id
            )
            .catch(() => {});
        } else {
          setHostCursorHidden(false);
          hostCursorHiddenRef.current = false;
        }
        setActiveSection("stage");
        showToast(t("secondDisplay.connectedToast", { name: hostView.host_name }));
      } catch (err) {
        if (reqSeq !== secondDisplayProvisionSeqRef.current) return;
        const fb = parseFallbackConsentError(err);
        if (fb && !allowOfficialFallback) {
          setFallbackConsentPrompt({
            relayName: fb.relayName,
            detail: fb.detail,
            targetLabel: params.option.cloudNode?.display_name,
            onApproveOnce: () => {
              void handleEnableAndConnectSecondDisplay(params, true);
            },
          });
          return;
        }
        const friendlyErr = localizeRemoteError(err, t);
        if (openedRemoteForAuth) {
          setSecondDisplayStageErrorCopied(false);
          broadcastSecondDisplayProvisioning({
            hostId: params.option.connectedHost?.host_id ?? params.option.id,
            hostName: params.option.name,
            params,
            status: "error",
            error: friendlyErr,
          });
        } else {
          setWirelessSecondDisplayError(friendlyErr);
        }
      } finally {
        if (reqSeq === secondDisplayProvisionSeqRef.current) {
          setWirelessSecondDisplayBusy(false);
        }
      }
    },
    [
      broadcastSecondDisplayProvisioning,
      handleSelectStageTarget,
      refreshHosts,
      resolveSecondDisplayOptionHostView,
      showToast,
      t,
      trackCreatedVirtualDisplay,
      windowView.kind,
    ]
  );

  // Native drag-drop + remote file clipboard listeners while connected
  useEffect(() => {
    const isConnected = Boolean(activeHost?.connected);
    const inStage =
      (activeSection === "stage" || windowView.kind === "vm") && isConnected;
    const inTransferPane =
      (activeSection === "transfer" || activeSection === "apps") && isConnected;
    if (!inStage) {
      setStageDragOver(false);
      setActiveRemoteFileDrag(null);
    }
    if (!isConnected) {
      return;
    }
    let unlistenDrop: (() => void) | undefined;
    let unlistenClip: (() => void) | undefined;
    let unlistenDragDlProgress: (() => void) | undefined;

    const mapNativeDropCoordsToRemoteNorm = (
      physX?: number,
      physY?: number
    ): { normX: number; normY: number; clientX: number; clientY: number } | null => {
      if (typeof physX !== "number" || typeof physY !== "number") return null;
      const dpr = window.devicePixelRatio || 1;
      const clientX = physX / dpr;
      const clientY = physY / dpr;
      const canvas = canvasRef.current;
      if (!canvas) {
        return { normX: lastDesktopPosRef.current.x, normY: lastDesktopPosRef.current.y, clientX, clientY };
      }
      const metrics = !isMobileClient() ? stageMetricsRef.current : null;
      const wrapEl = stageWrapRef.current ?? stageBoxRef.current ?? canvas;
      const wrapRect = wrapEl.getBoundingClientRect();
      if (metrics && wrapRect.width > 0 && wrapRect.height > 0) {
        const { nx, ny } = projectClientToStageNorm({
          clientX,
          clientY,
          viewportClientLeft: wrapRect.left,
          viewportClientTop: wrapRect.top,
          viewportClientWidth: wrapRect.width,
          viewportClientHeight: wrapRect.height,
          metrics,
          cssRotated90: false,
        });
        return {
          normX: Math.round(Math.min(1, Math.max(0, nx)) * 65535),
          normY: Math.round(Math.min(1, Math.max(0, ny)) * 65535),
          clientX,
          clientY,
        };
      }
      const rect = canvas.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) {
        return { normX: lastDesktopPosRef.current.x, normY: lastDesktopPosRef.current.y, clientX, clientY };
      }
      const nx = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
      const ny = Math.min(1, Math.max(0, (clientY - rect.top) / rect.height));
      return { normX: Math.round(nx * 65535), normY: Math.round(ny * 65535), clientX, clientY };
    };

    void listen<{
      kind?: string;
      paths?: string[];
      filePaths?: string[];
      x?: number;
      y?: number;
    }>("kuku://native-drag-drop", (ev) => {
      const p = ev.payload;
      if (!p) return;
      const kind = String(p.kind ?? "");
      const mapped = mapNativeDropCoordsToRemoteNorm(p.x, p.y);
      if (inTransferPane) {
        window.dispatchEvent(
          new CustomEvent("kuku:transfer-native-drop", {
            detail: {
              kind,
              paths: p.paths ?? p.filePaths ?? [],
              clientX: mapped?.clientX ?? 0,
              clientY: mapped?.clientY ?? 0,
            },
          })
        );
        return;
      }
      if (!inStage) return;
      if (kind === "enter" || kind === "over") {
        setStageDragOver(true);
        if (mapped && activeHostObjRef.current && !viewOnlyModeRef.current) {
          lastDesktopPosRef.current = { x: mapped.normX, y: mapped.normY };
          const now = performance.now();
          if (now - lastNativeDragHoverForwardAtRef.current >= 32) {
            lastNativeDragHoverForwardAtRef.current = now;
            void remoteApi.sendRemotePointer(
              activeHostObjRef.current.host_id,
              false,
              0,
              mapped.normX,
              mapped.normY
            );
          }
        }
      } else if (kind === "leave" || kind === "cancel") {
        setStageDragOver(false);
      } else if (kind === "drop" || (!kind && (p.paths?.length || p.filePaths?.length))) {
        setStageDragOver(false);
        const paths = p.paths ?? p.filePaths ?? [];
        if (paths.length > 0) {
          const dropPos = mapped ? { x: mapped.normX, y: mapped.normY } : null;
          void handleDroppedNativePaths(paths, dropPos);
        }
      }
    }).then((fn) => {
      unlistenDrop = fn;
    });

    void listen<{
      active?: boolean;
      done_count?: number;
      total_count?: number;
      transferred_bytes?: number;
      total_bytes?: number;
      active_file_name?: string;
    }>("remote-drag-download-progress", (ev) => {
      const p = ev.payload;
      if (!p || !p.active) return;
      setStageTransferProgress((prev) => ({
        active: true,
        direction: "download",
        doneCount: Number(p.done_count ?? 0) || 0,
        totalCount: Math.max(1, Number(p.total_count ?? 1) || 1),
        transferredBytes: Number(p.transferred_bytes ?? 0) || 0,
        totalBytes: Number(p.total_bytes ?? 0) || 0,
        activeFileName: String(p.active_file_name ?? ""),
        stagedLocalPaths: prev?.stagedLocalPaths,
        error: null,
      }));
    }).then((fn) => {
      unlistenDragDlProgress = fn;
    });

    void listen<{
      host_id?: string;
      hostId?: string;
      target_id?: string;
      targetId?: string;
      kind?: string;
      text?: string;
      seq?: number;
      files?: Array<{
        name?: string;
        remotePath?: string;
        remote_path?: string;
        sizeBytes?: number;
        size_bytes?: number;
        isDir?: boolean;
        is_dir?: boolean;
      }>;
    }>("remote-clipboard-updated", (ev) => {
      const p = ev.payload;
      if (!p) return;
      const eventHostId = p.hostId ?? p.host_id;
      if (eventHostId && activeHostIdRef.current && eventHostId !== activeHostIdRef.current) {
        return;
      }
      const seq = Number(p.seq ?? 0) || 0;
      if (seq > 0 && seq <= lastSyncedRemoteClipSeqRef.current) return;
      if (seq > 0) lastSyncedRemoteClipSeqRef.current = seq;
      const files: RemoteClipboardFileItem[] = Array.isArray(p.files)
        ? p.files
            .map((f) => ({
              name: String(f.name ?? ""),
              remotePath: String(f.remotePath ?? f.remote_path ?? ""),
              sizeBytes: Number(f.sizeBytes ?? f.size_bytes ?? 0) || 0,
              isDir: Boolean(f.isDir ?? f.is_dir),
            }))
            .filter((f) => Boolean(f.remotePath))
        : [];
      const targetId = p.targetId ?? p.target_id ?? activeTargetIdRef.current ?? undefined;
      const effectiveHostId = eventHostId ?? activeHostIdRef.current ?? undefined;
      if (files.length > 0) {
        const totalBytes = files.reduce((acc, f) => acc + Math.max(0, f.sizeBytes), 0);
        if (autoClipboardRef.current && !isMobileUi && totalBytes <= 100 * 1024 * 1024) {
          void remoteApi
            .syncRemoteClipboardFilesToLocal(
              targetId,
              files.map((f) => f.remotePath),
              effectiveHostId
            )
            .then((res) => {
              remoteClipboardOwnedRef.current = true;
              if (res.seq > 0) {
                lastSyncedLocalClipSeqRef.current = res.seq;
                lastLocalSeqAtRemoteCopyRef.current = res.seq;
              }
              const cnt = res.stagedPaths.length || files.length;
              showToast(tFuncRef.current("stage.remoteClipboardAutoCopied", { count: cnt }));
            })
            .catch(() => {
              if (stageShortcutPrefsRef.current.clipboardFilePromptEnabled !== false) {
                setPendingRemoteClipboardBanner({
                  files,
                  totalBytes,
                  targetId,
                  hostId: effectiveHostId,
                });
              }
            });
        } else if (stageShortcutPrefsRef.current.clipboardFilePromptEnabled !== false) {
          setPendingRemoteClipboardBanner({
            files,
            totalBytes,
            targetId,
            hostId: effectiveHostId,
          });
        }
      }
    }).then((fn) => {
      unlistenClip = fn;
    });

    return () => {
      unlistenDrop?.();
      unlistenClip?.();
      unlistenDragDlProgress?.();
    };
  }, [activeHost?.connected, activeSection, handleDroppedNativePaths, isMobileUi, showToast, windowView.kind]);

  useEffect(() => {
    if (!isMobileUi) return;
    const inActiveStage = Boolean(
      (activeSection === "stage" || Boolean(standaloneReq)) && activeHost?.connected
    );
    const keepAwake = Boolean(
      (activeSection === "stage" || activeSection === "terminal" || Boolean(standaloneReq)) &&
        activeHost?.connected
    );
    void remoteApi.setMobileKeepScreenAwake(keepAwake).catch(() => {});
    void remoteApi.setMobileImmersiveSystemBars(inActiveStage).catch(() => {});
  }, [isMobileUi, activeSection, standaloneReq, activeHost?.connected]);

  useEffect(() => {
    if (!isMobileUi || typeof window === "undefined") return;
    const syncNativeViewportRotation = () => {
      if (window.innerWidth > window.innerHeight) {
        hasObservedNativeLandscapeInSessionRef.current = true;
        if (cssRotated90Ref.current !== 0) {
          setCssRotated90(0);
        }
      }
    };
    const onDeviceOrient = (ev: DeviceOrientationEvent) => {
      if (typeof ev.gamma === "number" && Math.abs(ev.gamma) >= 28) {
        // gamma < 0: phone tilted left (+90° landscape); gamma > 0: phone tilted right (-90° landscape)
        const nextSign: 1 | -1 = ev.gamma > 0 ? -1 : 1;
        lastWebTiltGammaSignRef.current = nextSign;
        if (
          nativeOrientationSupportedRef.current === false &&
          window.innerWidth < window.innerHeight &&
          cssRotated90Ref.current !== 0
        ) {
          const targetDeg: CssStageRotationDeg = nextSign < 0 ? -90 : 90;
          if (cssRotated90Ref.current !== targetDeg) {
            setCssRotated90(targetDeg);
          }
        }
      }
    };
    syncNativeViewportRotation();
    window.addEventListener("resize", syncNativeViewportRotation, { passive: true });
    window.addEventListener("orientationchange", syncNativeViewportRotation);
    window.addEventListener("deviceorientation", onDeviceOrient, { passive: true });
    return () => {
      window.removeEventListener("resize", syncNativeViewportRotation);
      window.removeEventListener("orientationchange", syncNativeViewportRotation);
      window.removeEventListener("deviceorientation", onDeviceOrient);
    };
  }, [isMobileUi]);

  useEffect(() => {
    if (!isMobileUi) return;
    const inActiveStage = Boolean(
      (activeSection === "stage" || Boolean(standaloneReq)) && activeHost?.connected
    );
    if (prevStageOrientSessionKeyRef.current !== sessionTargetKey) {
      prevStageOrientSessionKeyRef.current = sessionTargetKey;
      manualStageOrientationSessionRef.current = null;
      lastAppliedStageOrientRef.current = null;
      hasObservedNativeLandscapeInSessionRef.current =
        typeof window !== "undefined" && window.innerWidth > window.innerHeight;
    }
    if (prevMobileDefaultOrientModeRef.current !== stageShortcutPrefs.mobileDefaultOrientation) {
      const prevMode = prevMobileDefaultOrientModeRef.current;
      prevMobileDefaultOrientModeRef.current = stageShortcutPrefs.mobileDefaultOrientation;
      manualStageOrientationSessionRef.current = null;
      lastAppliedStageOrientRef.current = null;
      if (
        inActiveStage &&
        stageShortcutPrefs.mobileDefaultOrientation === "keep_portrait" &&
        prevMode !== "keep_portrait" &&
        typeof window !== "undefined" &&
        (window.innerWidth > window.innerHeight || cssRotated90Ref.current !== 0)
      ) {
        lastAppliedStageOrientRef.current = "auto";
        applyMobileStageOrientation("manual_portrait", 0);
        return;
      }
    }
    if (!inActiveStage) {
      manualStageOrientationSessionRef.current = null;
      hasObservedNativeLandscapeInSessionRef.current = false;
      if (lastAppliedStageOrientRef.current !== "auto") {
        lastAppliedStageOrientRef.current = "auto";
        applyMobileStageOrientation("auto");
      }
      return;
    }
    if (!activeTarget) return;
    if (manualStageOrientationSessionRef.current === sessionTargetKey) {
      return;
    }
    const isDesktopTarget = Boolean(
      activeTarget.capabilities.desktop ||
        activeTarget.capabilities.node_kind === "windows_desktop" ||
        activeTarget.capabilities.node_kind === "mac_os_desktop" ||
        activeTarget.capabilities.node_kind === "linux_desktop" ||
        activeTarget.capabilities.node_kind === "harmony_os_desktop"
    );
    const frameW = streamStats.w > 0 ? streamStats.w : (activeTarget.resolution?.[0] ?? 0);
    const frameH = streamStats.h > 0 ? streamStats.h : (activeTarget.resolution?.[1] ?? 0);
    const desired = resolveDesiredMobileStageOrientation({
      mode: stageShortcutPrefs.mobileDefaultOrientation,
      isDesktopTarget,
      frameWidth: frameW,
      frameHeight: frameH,
      launchOrientation: standaloneReq?.orientation,
    });
    if (lastAppliedStageOrientRef.current !== desired) {
      lastAppliedStageOrientRef.current = desired;
      applyMobileStageOrientation(desired);
    }
  }, [
    isMobileUi,
    activeSection,
    standaloneReq,
    activeHost?.connected,
    activeTarget,
    sessionTargetKey,
    stageShortcutPrefs.mobileDefaultOrientation,
    streamStats.w,
    streamStats.h,
    applyMobileStageOrientation,
  ]);

  useEffect(() => {
    if (!isMobileUi) return;
    return () => {
      void remoteApi.setMobileKeepScreenAwake(false).catch(() => {});
      void remoteApi.setMobileImmersiveSystemBars(false).catch(() => {});
      applyMobileStageOrientation("auto");
    };
  }, [isMobileUi, applyMobileStageOrientation]);

  const renderStageView = (singleWindow: boolean) => (
    <RemoteStageView
      t={t}
      isMobile={isMobileUi}
      account={account}
      singleWindowMode={singleWindow}
      separateStageWindow={stageShortcutPrefs.desktopSeparateStageWindow}
      mainWindowVisible={mainWindowVisible}
      hosts={hosts}
      stageWindowLabel={stageWindowPayload?.windowLabel || getCurrentWindowLabel()}
      stageHostTabs={stageWindowPayload?.tabs ?? []}
      stageHostActiveIndex={stageWindowPayload?.activeIndex ?? 0}
      isDedicatedSlotWindow={Boolean(stageWindowPayload?.dedicatedSlot || isDedicatedSlotWindow)}
      stageMergeHover={stageMergeHover}
      onSelectHostTab={handleSelectHostTab}
      onCloseHostTab={(entry) => {
        void handleCloseHostTab(entry);
      }}
      onReorderHostTab={handleReorderHostTab}
      onDetachHostTab={handleDetachHostTab}
      onProbeStageTabDrag={handleProbeStageTabDrag}
      onCompleteStageTabDrop={handleCompleteStageTabDrop}
      onCancelStageTabDrag={handleCancelStageTabDrag}
      onMergeWindowIntoCurrent={(label) => {
        void handleMergeWindowIntoCurrent(label);
      }}
      onMergeAllWindowsIntoCurrent={handleMergeAllWindowsIntoCurrent}
      activeHost={activeHost}
      activeTarget={activeTarget}
      streamStats={streamStats}
      hasFirstFrame={hasFirstFrame}
      streamStale={streamStale}
      setStreamStale={setStreamStale}
      activeKeymap={activeKeymap}
      presets={presets}
      onToggleKeymapMaster={() => {
        if (activeKeymap) {
          setActiveKeymap(null);
        } else if (presets.length > 0) {
          const p = presets[0];
          void remoteApi
            .getBuiltinKeymapProfile(p.id, `com.kukuvm.preset.${p.id}`)
            .then((prof) => {
              setActiveKeymap(prof);
              showToast(t("drawer.keymapActivated", { name: p.name }));
            })
            .catch((e) => showToast(String(e)));
        }
      }}
      onSelectPreset={(p) => {
        void remoteApi
          .getBuiltinKeymapProfile(p.id, `com.kukuvm.preset.${p.id}`)
          .then((prof) => {
            setActiveKeymap(prof);
            showToast(t("drawer.keymapActivated", { name: p.name }));
          })
          .catch((e) => showToast(String(e)));
      }}
      keyboardInsetPx={keyboardInsetPx}
      softKeyboardVisible={softKeyboardVisible}
      quickTextInput={quickTextInput}
      setQuickTextInput={setQuickTextInput}
      canvasRef={canvasRef}
      canvasKey={canvasRemountKey}
      stageBoxRef={stageBoxRef}
      stageWrapRef={stageWrapRef}
      stageTransformDomRef={stageTransformDomRef}
      stageBackHandlerRef={stageBackHandlerRef}
      onCanvasPointer={handleCanvasPointer}
      onCanvasWheel={handleCanvasWheel}
      onDesktopRightClick={handleDesktopRightClick}
      onFloatingMouseButton={(buttonMask, pressed) => {
        if (!activeHost) return;
        if (pressed) {
          if ((buttonMask & 0x02) !== 0) {
            void preSyncLocalClipboardForContextMenu(activeHost, activeTarget);
          }
          heldFloatingButtonsRef.current |= buttonMask;
        } else {
          heldFloatingButtonsRef.current &= ~buttonMask;
        }
        const cur = virtualCursorRef.current;
        const px = cur.visible ? Math.round(cur.x * 65535) : lastDesktopPosRef.current.x;
        const py = cur.visible ? Math.round(cur.y * 65535) : lastDesktopPosRef.current.y;
        const nextDragging = heldFloatingButtonsRef.current !== 0;
        if (desktopTouchMode === "trackpad") {
          virtualCursorRef.current = { ...cur, visible: true, dragging: nextDragging };
          setVirtualCursor(virtualCursorRef.current);
        }
        void remoteApi.sendRemotePointer(
          activeHost.host_id,
          false,
          heldFloatingButtonsRef.current,
          px,
          py
        );
      }}
      onFloatingWheelDelta={(dy, dx = 0) => {
        if (!activeHost) return;
        void remoteApi.sendRemoteWheel(activeHost.host_id, false, dx, dy);
      }}
      onVirtualMousePointer={(buttonsMask, normX, normY) => {
        if (!activeHost || viewOnlyModeRef.current) return;
        const clampedNx = Math.min(1, Math.max(0, normX));
        const clampedNy = Math.min(1, Math.max(0, normY));
        const px = Math.round(clampedNx * 65535);
        const py = Math.round(clampedNy * 65535);
        lastDesktopPosRef.current = { x: px, y: py };
        lastDesktopFocusNormRef.current = { x: clampedNx, y: clampedNy };
        heldFloatingButtonsRef.current = buttonsMask;
        void remoteApi.sendRemotePointer(
          activeHost.host_id,
          false,
          buttonsMask,
          px,
          py
        );
      }}
      lastDesktopFocusNormRef={lastDesktopFocusNormRef}
      onMobileObstacleMetricsChange={(metrics) => {
        mobileObstacleRef.current = metrics;
      }}
      onApplyMobileViewportPan={(nextVp, commitState = false) => {
        viewportRef.current = nextVp;
        if (stageTransformDomRef.current && !stageMetricsRef.current) {
          applyLayoutBoxZoomToElement(stageTransformDomRef.current, nextVp);
        }
        if (
          commitState ||
          !stageTransformDomRef.current ||
          Math.abs(committedViewportRef.current.panX - nextVp.panX) >= 0.02 ||
          Math.abs(committedViewportRef.current.panY - nextVp.panY) >= 0.02 ||
          Math.abs(committedViewportRef.current.zoom - nextVp.zoom) >= 0.02
        ) {
          committedViewportRef.current = nextVp;
          setViewport(nextVp);
        }
      }}
      qualityPreset={qualityPreset}
      onChangeQualityPreset={(preset) => handleApplyStreamQuality(preset, null)}
      targetFps={targetStreamFps}
      fpsAuto={userStreamFps == null}
      onChangeTargetFps={(fps) => handleApplyStreamQuality(qualityPreset, customBitrateMbps, fps)}
      customBitrateMbps={customBitrateMbps}
      onApplyStreamQuality={(preset, mbps) => handleApplyStreamQuality(preset, mbps)}
      sessionTrafficBytes={sessionTrafficBytes}
      liveRttMs={liveRttMs || activeHost?.rtt_ms || 0}
      udpFastActive={udpFastActive}
      activeCodecLabel={activeCodecLabel}
      liveSpeedKbps={liveSpeedKbps}
      autoEquilibriumTier={autoEquilibriumTier}
      pipelineDiag={pipelineDiag}
      relativeMouseLocked={relativeMouseLocked}
      onToggleRelativeMouse={handleToggleRelativeMouse}
      remoteCursorCss={remoteCursorCss}
      autoClipboard={autoClipboard}
      onToggleAutoClipboard={handleToggleAutoClipboard}
      onSendKeyCombo={handleSendKeyCombo}
      gamepadConnected={gamepadConnected}
      desktopTouchMode={desktopTouchMode}
      onChangeDesktopTouchMode={(m) => {
        setDesktopTouchMode(m);
        saveDesktopTouchMode(m);
        if (
          m === "trackpad" &&
          viewportRef.current.zoom <= 1.005 &&
          (Math.abs(viewportRef.current.panX) > 0.001 ||
            Math.abs(viewportRef.current.panY) > 0.001)
        ) {
          const resetVp = { zoom: 1, panX: 0, panY: 0 };
          viewportRef.current = resetVp;
          committedViewportRef.current = resetVp;
          if (stageTransformDomRef.current && !stageMetricsRef.current) {
            applyLayoutBoxZoomToElement(stageTransformDomRef.current, resetVp);
          }
          setViewport(resetVp);
        }
        if (m === "touch" && virtualCursorRef.current.visible) {
          virtualCursorRef.current = { ...virtualCursorRef.current, visible: false, dragging: false };
          setVirtualCursor(virtualCursorRef.current);
        } else if (m === "trackpad") {
          const nextX = Math.min(1, Math.max(0, lastDesktopPosRef.current.x / 65535));
          const nextY = Math.min(1, Math.max(0, lastDesktopPosRef.current.y / 65535));
          virtualCursorRef.current = { x: nextX, y: nextY, visible: true, dragging: false };
          if (virtualCursorDomRef.current) {
            virtualCursorDomRef.current.style.left = `${nextX * 100}%`;
            virtualCursorDomRef.current.style.top = `${nextY * 100}%`;
          }
          setVirtualCursor(virtualCursorRef.current);
        }
      }}
      viewport={viewport}
      viewportLiveRef={viewportRef}
      onResetViewport={handleResetViewport}
      virtualCursor={virtualCursor}
      virtualCursorLiveRef={virtualCursorRef}
      virtualCursorDomRef={virtualCursorDomRef}
      pointerSpeed={pointerSpeed}
      onChangePointerSpeed={(next) => {
        setPointerSpeed(next);
        try {
          window.localStorage.setItem("kuku.remote.pointerSpeed.v2", String(next));
        } catch {
          // ignore
        }
      }}
      autoHideCursor={autoHideCursor}
      onToggleAutoHideCursor={() => setAutoHideCursor((v) => !v)}
      viewOnlyMode={viewOnlyMode}
      onToggleViewOnlyMode={() => setViewOnlyMode((v) => !v)}
      cssRotated90={cssRotated90}
      onToggleRotateScreen={handleToggleRotateScreen}
      rightClickModeHeld={rightClickModeHeld}
      onRightClickModeHold={setRightClickModeHeld}
      onModifierHold={(bit, held) => {
        if (held) {
          heldEdgeModifiersRef.current |= bit;
        } else {
          heldEdgeModifiersRef.current &= ~bit;
        }
      }}
      remoteAudioEnabled={remoteAudioEnabled}
      onToggleRemoteAudio={() => {
        const next = !remoteAudioEnabledRef.current;
        remoteAudioEnabledRef.current = next;
        activeAudioPlayerRef.current?.setEnabled(next && !bossMutedRef.current);
        setRemoteAudioEnabled(next);
        try {
          window.localStorage.setItem("kuku.remote.audioEnabled.v1", next ? "1" : "0");
        } catch {
          // ignore
        }
      }}
      hostMuted={hostMuted}
      onToggleHostMuted={() => {
        if (!activeHost || !activeTarget) return;
        const next = !hostMuted;
        setHostMuted(next);
        void remoteApi
          .sendRemoteKeyCombo(activeHost.host_id, activeTarget.id, next ? "host_mute_on" : "host_mute_off")
          .catch((e) => showToast(String(e)));
      }}
      restoreSoundOnExit={restoreSoundOnExit}
      onToggleRestoreSoundOnExit={() => setRestoreSoundOnExit((v) => !v)}
      blackoutEnabled={blackoutEnabled}
      onToggleBlackout={() => {
        if (!activeHost || !activeTarget) return;
        const next = !blackoutEnabled;
        saveHostPrivacyPreference(activeHost.host_id, { blackoutEnabled: next });
        setHostPrivacyPrefsMap(loadHostPrivacyPreferencesMap());
        blackoutActiveByHostRef.current[activeHost.host_id] = next;
        blackoutAutoAppliedKeyRef.current[activeHost.host_id] = `${activeHost.host_id}:${activeTarget.id}`;
        if (next) {
          blackoutCursorUncloakedRef.current = false;
          setBlackoutCursorUncloaked(false);
        }
        setBlackoutEnabled(next);
        void remoteApi
          .controlRemoteTarget(activeHost.host_id, activeTarget.id, next ? "blackout_on" : "blackout_off")
          .then(refreshHosts)
          .catch((e) => {
            blackoutActiveByHostRef.current[activeHost.host_id] = !next;
            if (selectedHostIdRef.current === activeHost.host_id) {
              setBlackoutEnabled(!next);
            }
            showToast(String(e));
          });
      }}
      lockHostOnExit={lockHostOnExit}
      onToggleLockHostOnExit={() => {
        if (!activeHost) return;
        saveHostPrivacyPreference(activeHost.host_id, { lockHostOnExit: !lockHostOnExit });
        setHostPrivacyPrefsMap(loadHostPrivacyPreferencesMap());
      }}
      autoUnlockEnabled={Boolean(activeHost && autoUnlockMap[activeHost.host_id]?.enabled)}
      autoUnlockPassword={(activeHost && autoUnlockMap[activeHost.host_id]?.password) ?? ""}
      onChangeAutoUnlock={(enabled, password) => {
        if (!activeHost) return;
        setAutoUnlockMap((prev) => {
          const next = { ...prev, [activeHost.host_id]: { enabled, password } };
          try {
            window.localStorage.setItem("kuku-remote-auto-unlock-v1", JSON.stringify(next));
          } catch {
            // ignore
          }
          return next;
        });
      }}
      onTriggerAutoUnlockNow={() => {
        if (!activeHost || !activeTarget) return;
        const pwd = autoUnlockMap[activeHost.host_id]?.password;
        if (!pwd) return;
        void remoteApi
          .sendRemoteKeyCombo(activeHost.host_id, activeTarget.id, "wake_screen")
          .then(() => new Promise((r) => window.setTimeout(r, 180)))
          .then(() => remoteApi.sendRemoteText(activeHost.host_id, `${pwd}\n`))
          .catch((e) => showToast(String(e)));
      }}
      forceSafeRelay={activeHostForceRelay}
      onToggleForceSafeRelay={() => {
        if (!activeHost?.host_id) return;
        const nextMode: DeviceRouteModeOverride = activeHostForceRelay
          ? "p2p_first"
          : "force_relay";
        handleReconnectWithRouteMode(activeHost.host_id, nextMode);
      }}
      onReconnectWithRouteMode={(devId, nextMode) =>
        handleReconnectWithRouteMode(devId, nextMode)
      }
      onEnterMiniWindow={() => {
        setCssRotated90(0);
        if (isAndroidMobile || isIosMobile) {
          const w = streamStats.w || activeTarget?.resolution[0] || 16;
          const h = streamStats.h || activeTarget?.resolution[1] || 9;
          void remoteApi
            .enterAndroidPipMode(w, h)
            .then((res) => {
              if (res.entered) {
                return;
              }
              if (res.permission_required) {
                showToast(t("kuku.pipSystemPermissionToast"));
              }
              setMiniPipOpen(true);
              setActiveSection("devices");
            })
            .catch(() => {
              setMiniPipOpen(true);
              setActiveSection("devices");
            });
          return;
        }
        setMiniPipOpen(true);
        setActiveSection("devices");
      }}
      onOpenFileTransfer={() => {
        setCssRotated90(0);
        if (singleWindow) {
          void remoteApi.showMainAppWindow("transfer").catch(() => {});
          return;
        }
        if (isMobileUi && activeHost && activeTarget) {
          setMiniPipOpen(true);
        }
        setActiveSection("transfer");
      }}
      onOpenPortMapping={() => handleOpenPortMapping(activeHost?.host_id)}
      portMappingActiveCount={
        activeHost ? portMappingActiveCountByDevice[activeHost.host_id] ?? 0 : 0
      }
      onDisconnectSession={() => {
        const targetHid =
          activeHost?.host_id ?? (windowView.kind === "vm" ? windowView.hostId : null);
        if (singleWindow && isDedicatedSlotWindow) {
          if (targetHid) {
            void remoteApi
              .unsubscribeRemoteStream(targetHid, activeTarget?.id ?? null, true)
              .catch(() => {});
          }
          void remoteApi.closeCurrentRemoteWindow(targetHid, false).catch(() => {
            void remoteApi.closeCurrentWindowFallback().catch(() => {});
          });
          return;
        }
        if (singleWindow) {
          if (
            !isDedicatedSlotWindow &&
            (stageWindowPayloadRef.current?.tabs.length ?? 0) > 1 &&
            targetHid
          ) {
            void handleCloseHostTab({
              hostId: targetHid,
              targetId: activeTarget?.id ?? "display-0",
              title: activeHost?.host_name ?? targetHid,
            });
            return;
          }
          if (targetHid) {
            void disconnectHostCleanly(targetHid).finally(() => {
              void remoteApi.closeCurrentRemoteWindow(targetHid, false).catch(() => {
                void remoteApi.closeCurrentWindowFallback().catch(() => {});
              });
            });
          } else {
            void remoteApi.closeCurrentRemoteWindow(null, false).catch(() => {
              void remoteApi.closeCurrentWindowFallback().catch(() => {});
            });
          }
          return;
        }
        if (targetHid) {
          void disconnectHostCleanly(targetHid);
        }
        setActiveSection("devices");
      }}
      smartMacWinMap={smartMacWinMap}
      macWinKeymapMode={macWinKeymapMode}
      onToggleSmartMacWinMap={() => {
        const nextPrefs = saveStageShortcutPreferences({
          macWinKeymapMode: cycleNextMacWinKeymapMode(
            stageShortcutPrefsRef.current.macWinKeymapMode
          ),
        });
        stageShortcutPrefsRef.current = nextPrefs;
        setStageShortcutPrefs(nextPrefs);
      }}
      captureSystemShortcuts={stageShortcutPrefs.captureSystemShortcuts}
      onToggleCaptureSystemShortcuts={() => {
        const nextPrefs = saveStageShortcutPreferences({
          ...stageShortcutPrefs,
          captureSystemShortcuts: !stageShortcutPrefs.captureSystemShortcuts,
        });
        setStageShortcutPrefs(nextPrefs);
      }}
      trackpadGesturePassthrough={stageShortcutPrefs.trackpadGesturePassthrough}
      onToggleTrackpadGesturePassthrough={() => {
        const nextPrefs = saveStageShortcutPreferences({
          ...stageShortcutPrefs,
          trackpadGesturePassthrough: !stageShortcutPrefs.trackpadGesturePassthrough,
        });
        setStageShortcutPrefs(nextPrefs);
      }}
      stickyModifiers={stickyModifiers}
      onToggleStickyModifier={handleToggleStickyModifier}
      onSetStickyModifiers={handleSetStickyModifiers}
      onTapVirtualHidKey={handleTapVirtualHidKey}
      onHoldVirtualHidKey={handleHoldVirtualHidKey}
      onDirectText={handleDirectText}
      onSelectTarget={handleSelectStageTarget}
      onRefreshHosts={refreshHosts}
      onDisplayResolutionApplied={() => {
        lastDisplayResAppliedAtRef.current = Date.now();
      }}
      onShowToast={showToast}
      onStartTarget={(hostId, targetId) => {
        const foundHost = hosts.find((h) => h.host_id === hostId);
        const found = foundHost?.targets.find((tg) => tg.id === targetId);
        if (foundHost && found) {
          startTargetIfNeeded(foundHost, found);
        } else {
          void remoteApi
            .controlRemoteTarget(hostId, targetId, "start")
            .then(refreshHosts)
            .catch((err) => showToast(localizeRemoteError(err, t)));
        }
      }}
      onStopTarget={(hostId, targetId) => {
        void remoteApi
          .controlRemoteTarget(hostId, targetId, "stop")
          .then(refreshHosts)
          .catch((err) => showToast(localizeRemoteError(err, t)));
      }}
      onReconnect={() => {
        if (!activeHost || !activeTarget) return;
        setStreamStale(false);
        if (!activeHost.connected) {
          setStageReconnectTrigger((n) => n + 1);
          return;
        }
        const targetHostId = activeHost.host_id;
        const targetId = activeTarget.id;
        const targetFps = activeTarget.refresh_rate || 90;
        const isAndroidOrWindowsClient =
          typeof navigator !== "undefined" && /(?:Android|Windows)/i.test(navigator.userAgent);
        const preferH264 = Boolean(h264CodecRef.current && !h264RuntimeFailedRef.current);
        const preferHevc = Boolean(
          !isAndroidOrWindowsClient &&
            preferH264 &&
            h264CodecRef.current?.hevcCodec &&
            !hevcRuntimeFailedRef.current
        );
        const resubscribeExisting = () => {
          subscribedHostInWindowRef.current = targetHostId;
          activeStreamTargetIdInSessionRef.current = targetId;
          void remoteApi
            .subscribeRemoteStream(
              targetHostId,
              targetId,
              targetFps,
              preferH264,
              preferHevc,
              isDedicatedSlotWindow
            )
            .then(() => setStreamReconnectNonce((n) => n + 1))
            .catch((err) => showToast(localizeRemoteError(err, t)));
        };
        if (
          activeHost.transport_kind === "direct_p2p" &&
          !hasFirstFrame &&
          renderedFramesInSessionRef.current === 0 &&
          lastSeqRef.current === 0
        ) {
          void triggerZeroFrameRelayFailover(targetHostId, targetId).then((switched) => {
            if (!switched) {
              resubscribeExisting();
            }
          });
          return;
        }
        resubscribeExisting();
      }}
      streamReconnectNonce={streamReconnectNonce}
      reconnectStatus={stageReconnectStatus}
      onRetryReconnectNow={() => {
        setStageReconnectStatus(null);
        setStageReconnectTrigger((n) => n + 1);
      }}
      onSendNav={(nav) => {
        if (activeHost) void remoteApi.sendRemoteNav(activeHost.host_id, nav);
      }}
      onSendText={() => {
        if (!activeHost || !quickTextInput) return;
        void remoteApi
          .sendRemoteText(activeHost.host_id, quickTextInput)
          .then(() => setQuickTextInput(""))
          .catch((err) => showToast(localizeRemoteError(err, t)));
      }}
      onPushClipboard={() => {
        if (!activeHost) return;
        const tid = selectedTargetId ?? activeHost.targets[0]?.id ?? "primary";
        const sendText = async () => {
          let txt = await pasteTextSafe();
          if (!txt) {
            txt = quickTextInput;
          }
          if (!txt) {
            showToast(t("stage.clipEmpty"));
            return;
          }
          lastLocalClipboardTextRef.current = txt;
          remoteClipboardOwnedRef.current = false;
          await remoteApi.setRemoteClipboard(activeHost.host_id, tid, txt);
          showToast(t("stage.clipPushed"));
        };
        void sendText().catch((err) => showToast(localizeRemoteError(err, t)));
      }}
      onPullClipboard={() => {
        if (!activeHost) return;
        const tid = selectedTargetId ?? activeHost.targets[0]?.id ?? "primary";
        void remoteApi
          .getRemoteClipboard(activeHost.host_id, tid)
          .then((txt) => {
            if (!txt) {
              showToast(t("stage.clipEmpty"));
              return;
            }
            lastLocalClipboardTextRef.current = txt;
            remoteClipboardOwnedRef.current = true;
            void copyTextSafe(txt).then(() => {
              void remoteApi
                .readLocalClipboardBundle(false)
                .then((b) => {
                  if (b.seq > 0) {
                    lastLocalSeqAtRemoteCopyRef.current = b.seq;
                    lastSyncedLocalClipSeqRef.current = b.seq;
                  }
                })
                .catch(() => {});
            });
            showToast(t("stage.clipPulled", { count: txt.length }));
          })
          .catch((err) => showToast(localizeRemoteError(err, t)));
      }}
      onBackToDevices={() => {
        setCssRotated90(0);
        const exhausted = Boolean(stageReconnectStatus?.exhausted);
        if (exhausted) {
          setStageReconnectStatus(null);
          setRetainedStage(null);
        }
        if (singleWindow) {
          if (!activeHost || !activeHost.connected || exhausted) {
            void remoteApi.showMainAppWindow("devices").catch(() => {});
            void remoteApi.closeCurrentRemoteWindow(null, false).catch(() => {});
          } else if (!stageShortcutPrefsRef.current.desktopSeparateStageWindow) {
            void remoteApi
              .toggleMainAppWindow("devices")
              .then((visible) => setMainWindowVisible(Boolean(visible)))
              .catch(() => {
                void remoteApi.showMainAppWindow("devices").catch(() => {});
              });
          } else {
            void remoteApi.showMainAppWindow("devices").catch(() => {});
          }
          return;
        }
        if (!stageShortcutPrefsRef.current.keepConnectionOnStageExit && activeHost) {
          disconnectHostCleanly(activeHost.host_id);
        }
        setActiveSection("devices");
      }}
      onOpenAuthModal={() => {
        setAuthMode(isMobileClient() ? "login" : "qr");
        setAccountModalOpen(true);
      }}
      pendingConnect={pendingStageConnect}
      onCancelPendingConnect={cancelPendingConnect}
      stageViewportState={stageViewportState}
      stageMetricsRef={stageMetricsRef}
      minimapCanvasRef={minimapCanvasRef}
      onChangeStageScaleMode={(mode, opts) => {
        setStageViewportState((prev) => {
          const next: StageViewportState = {
            ...prev,
            scaleMode: mode,
            panOffset: { x: 0, y: 0 },
          };
          stageViewportStateRef.current = next;
          return next;
        });
        if (!opts?.transient) {
          saveStageDisplayPreferences(activeHostIdRef.current, {
            scaleMode: mode,
          });
        }
        if (mode === "actual_1_1" || mode === "stretch") {
          requestScaleUpgradeKeyframe(0);
        }
      }}
      onChangeCustomPhysicalScale={(nextScale) => {
        const clampedScale = clampPhysicalScale(nextScale);
        const metrics = stageMetricsRef.current;
        const prevEffScale =
          metrics?.effectivePhysicalScale ?? stageViewportStateRef.current.customPhysicalScale;
        if (metrics) {
          const next = zoomStageAtAnchor({
            prevMetrics: metrics,
            nextPhysicalScale: clampedScale,
            anchorViewX: metrics.displayWidth * 0.5,
            anchorViewY: metrics.displayHeight * 0.5,
          });
          stageViewportStateRef.current = next;
          setStageViewportState(next);
        } else {
          setStageViewportState((prev) => {
            const next: StageViewportState = {
              ...prev,
              scaleMode: "custom",
              customPhysicalScale: clampedScale,
            };
            stageViewportStateRef.current = next;
            return next;
          });
        }
        saveStageDisplayPreferences(activeHostIdRef.current, {
          scaleMode: "custom",
          customPhysicalScale: clampedScale,
        });
        if (clampedScale > prevEffScale + 0.005) {
          requestScaleUpgradeKeyframe(120);
        }
      }}
      onChangeStagePanOffset={(nextPan) => {
        setStageViewportState((prev) => {
          const next: StageViewportState = {
            ...prev,
            panOffset: nextPan,
          };
          stageViewportStateRef.current = next;
          return next;
        });
      }}
      onPixelatedChange={(pix) => {
        wantPixelatedRef.current = pix;
        activeRendererRef.current?.setPixelated(pix);
      }}
      onMinimapVisibilityChange={(vis) => {
        wantMinimapVisibleRef.current = vis;
        activeRendererRef.current?.setMinimapCanvas(vis ? minimapCanvasRef.current : null);
      }}
      onStageStreamHintChange={handleStageStreamHintChange}
      handToolActive={handToolActive}
      spacePanHeld={spacePanHeld}
      onToggleHandTool={() => {
        if (relativeMouseLockedRef.current) {
          exitRelativeMouseLock();
        }
        setHandToolActive((prev) => {
          const next = !prev;
          handToolActiveRef.current = next;
          return next;
        });
      }}
      minimapEnabled={stageShortcutPrefs.showMinimapOnOverflow}
      onToggleMinimap={() => {
        const nextPrefs = saveStageShortcutPreferences({
          ...stageShortcutPrefsRef.current,
          showMinimapOnOverflow: !stageShortcutPrefsRef.current.showMinimapOnOverflow,
        });
        setStageShortcutPrefs(nextPrefs);
      }}
      edgePushGlow={edgePushGlow}
      stageHudToast={stageHudToast}
      onShowStageHudToast={showStageHudToast}
      toolbarForceRevealed={toolbarForceRevealed}
      forceExitFullscreenNonce={forceExitFullscreenNonce}
      handoffHold={
        handoffHoldForActiveHost && handoffHoldState
          ? {
              newVersion: handoffHoldState.newVersion,
              reconnected: handoffHoldState.reconnected,
            }
          : null
      }
      hostUiHotPill={
        hostUiHotPill && activeHost && hostUiHotPill.hostId === activeHost.host_id
          ? hostUiHotPill
          : null
      }
      remoteHostUpdateStatus={
        activeHost ? remoteHostUpdateStatusByHost[activeHost.host_id] ?? null : null
      }
      onUpdateRemoteHostUpdateStatus={applyRemoteHostUpdateStatus}
      hostCursorHidden={effectiveHostCursorHidden}
      onToggleHostCursorHidden={handleToggleHostCursorHidden}
      onTrackVirtualDisplay={trackCreatedVirtualDisplay}
      onUntrackVirtualDisplay={untrackCreatedVirtualDisplay}
      stageDragOver={stageDragOver}
      onStageHtml5Drop={(files) => {
        void handleStageHtml5Drop(files);
      }}
      onStageDragOverChange={setStageDragOver}
      stageTransferProgress={stageTransferProgress}
      onDismissTransferProgress={() => setStageTransferProgress(null)}
      activeRemoteFileDrag={activeRemoteFileDrag}
      onRemoteDragDockHoverChange={(hovered) => {
        setActiveRemoteFileDrag((prev) => (prev ? { ...prev, hovered } : null));
      }}
      onDropRemoteFilesToLocal={() => {
        if (!activeHost || !activeTarget || !activeRemoteFileDrag) return;
        const filesSnap = activeRemoteFileDrag.files;
        setActiveRemoteFileDrag(null);
        void remoteApi
          .sendRemoteKeyCombo(activeHost.host_id, activeTarget.id, "escape")
          .catch(() => {});
        void completeRemoteFileDragToLocal(activeHost, activeTarget, filesSnap);
      }}
      onStartNativeFileDrag={(paths) => {
        void remoteApi.startNativeFileDrag(paths);
      }}
      onRevealLocalPath={(path) => {
        void remoteApi.revealLocalPathInFolder(path);
      }}
      pendingApkDropPrompt={pendingApkDropPrompt}
      onResolveApkDropPrompt={(action) => {
        void handleResolveApkDropPrompt(action);
      }}
      pendingRemoteClipboardBanner={pendingRemoteClipboardBanner}
      onConfirmSyncRemoteClipboard={() => {
        void handleConfirmSyncRemoteClipboard();
      }}
      onDismissRemoteClipboardBanner={() => setPendingRemoteClipboardBanner(null)}
      pendingLocalClipboardBanner={pendingLocalClipboardBanner}
      onConfirmSyncLocalClipboard={() => {
        void handleConfirmSyncLocalClipboard();
      }}
      onDismissLocalClipboardBanner={() => setPendingLocalClipboardBanner(null)}
      onDisableClipboardFilePrompts={handleDisableClipboardFilePrompts}
      onPasteLocalBundleToRemote={() => {
        if (!activeHost || !activeTarget) return;
        const pasteMods = activeTarget.capabilities.node_kind === "mac_os_desktop" ? 0x08 : 0x01;
        void syncLocalClipboardBeforePaste(activeHost, activeTarget, pasteMods, true);
      }}
    />
  );

  const missingMacScreenCapture = Boolean(
    desktopPermissions?.platform === "macos" &&
      desktopPermissions.supported &&
      !desktopPermissions.screen_capture_granted &&
      agentHostStatus?.screen_capture_granted !== true
  );

  const missingMacAccessibility = Boolean(
    desktopPermissions?.platform === "macos" &&
      desktopPermissions.supported &&
      !desktopPermissions.input_control_granted &&
      agentHostStatus?.input_control_granted !== true
  );

  const handleRequestCapturePermAction = () => {
    if (desktopPermissions?.supported) {
      void remoteApi
        .requestDesktopPermission("screen")
        .then((perms) => {
          setDesktopPermissions(perms);
          void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
          for (const delay of [500, 1200, 2200]) {
            window.setTimeout(() => {
              void remoteApi.getDesktopPermissions().then(setDesktopPermissions).catch(() => {});
              void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
            }, delay);
          }
        })
        .catch((e) => showToast(String(e)));
    } else if (isMobileClient()) {
      void remoteApi
        .requestAndroidCapturePermission()
        .then(() => {
          void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
          for (const delay of [400, 1000, 2200]) {
            window.setTimeout(() => {
              void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
            }, delay);
          }
        })
        .catch((e) => showToast(String(e)));
    } else {
      showToast(
        t("terminal.readyForLinuxHint", {
          defaultValue:
            "Linux desktop screen capture is currently unavailable; Remote Terminal & File Transfer are ready.",
        })
      );
    }
  };

  const handleOpenA11yWizardAction = () => {
    if (desktopPermissions?.supported) {
      void remoteApi
        .requestDesktopPermission("accessibility")
        .then((perms) => {
          setDesktopPermissions(perms);
          void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
          for (const delay of [500, 1200, 2200]) {
            window.setTimeout(() => {
              void remoteApi.getDesktopPermissions().then(setDesktopPermissions).catch(() => {});
              void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
            }, delay);
          }
        })
        .catch((e) => showToast(String(e)));
    } else {
      void remoteApi
        .openAndroidPermissionWizard("accessibility")
        .then(() => remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {}))
        .catch((e) => showToast(String(e)));
    }
  };

  const announcementsButton = (
    <AnnouncementsButton
      triggerRef={announcementsTriggerRef}
      t={t}
      mobile={isMobileUi}
      unread={announcements.unreadCount}
      onOpen={() => setAnnouncementsOpen(true)}
    />
  );

  const renderSettingsView = () => (
    <SettingsCenterView
      announcementsButton={announcementsButton}
      t={t}
      macOverlay={macOverlay}
      isMobile={isMobileUi}
      initialMenuSection={settingsMenuRequest.section}
      initialMenuSeq={settingsMenuRequest.seq}
      onCloseSettings={
        !isMobileUi && windowView.kind === "main"
          ? () => setActiveSection(prevNonSettingsSectionRef.current || "devices")
          : undefined
      }
      account={account}
      policy={policy}
      flavorInfo={flavorInfo}
      privateCloud={privateCloud}
      privateNodeInput={privateNodeInput}
      setPrivateNodeInput={setPrivateNodeInput}
      privateKeyInput={privateKeyInput}
      setPrivateKeyInput={setPrivateKeyInput}
      privateBusy={privateBusy}
      onSavePrivateCloud={() => void handleSavePrivateCloud()}
      onClearPrivateCloud={() => void handleClearPrivateCloud()}
      onCopyPeerId={(code) => {
        void copyTextSafe(code).then((ok) => {
          if (ok) showToast(t("hosts.peerIdCopiedToast", { code }));
        });
      }}
      onOpenAddPeerModal={() => {
        setAddDeviceInitialTab("peer_id");
        setAddDeviceModalOpen(true);
      }}
      agentHostStatus={agentHostStatus}
      desktopPermissions={desktopPermissions}
      cloudNodes={cloudNodes}
      hosts={hosts}
      onSaveDeviceName={(deviceName) => {
        void remoteApi
          .setLocalDeviceName(deviceName)
          .then((st) => {
            setAgentHostStatus(st);
            if (account?.signed_in && account.cloud_url) {
              void remoteApi
                .listCloudMeshNodes()
                .then((nodes) => applyCloudNodeSources({ official: nodes }))
                .catch(() => {});
            }
            showToast(t("kuku.deviceNameSavedToast", { name: st.host_name ?? "" }));
          })
          .catch((e) => showToast(String(e)));
      }}
      onRefreshMyDevices={() => {
        void refreshHosts();
        if (account?.signed_in && account.cloud_url) {
          void remoteApi
            .listCloudMeshNodes()
            .then((nodes) => applyCloudNodeSources({ official: nodes }))
            .catch((e) => showToast(String(e)));
        }
      }}
      onRemoteSignOutDevice={(deviceId, lanAddrs, displayName) =>
        handleRemoveCloudDevice(deviceId, lanAddrs, displayName, "kuku.deviceSignedOutToast")
      }
      agentPinDraft={agentPinDraft}
      setAgentPinDraft={setAgentPinDraft}
      language={language}
      setLanguage={setLanguage}
      locales={locales}
      theme={theme}
      setTheme={setTheme}
      themePrefs={themePrefs}
      onChangeThemePrefs={handleChangeThemePrefs}
      officialNodes={officialNodes}
      selectedOfficialNodeId={selectedOfficialNodeId}
      setSelectedOfficialNodeId={setSelectedOfficialNodeId}
      onRefreshOfficialNodes={refreshSettingsOfficialNodes}
      selfHostedNodes={selfHostedNodes}
      selectedSelfHostedId={selectedSelfHostedId}
      setSelectedSelfHostedId={(val) => {
        handleChangeSelectedSelfHostedId(val);
        window.setTimeout(() => {
          void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
        }, 120);
      }}
      appLockConfig={appLockConfig}
      onOpenAppLockSetup={() => setAppLockSetupOpen(true)}
      onLockNow={() => {
        if (appLockConfig.enabled) setAppLocked(true);
      }}
      onOpenQrScanner={() => setQrScannerOpen(true)}
      onOpenAuthModal={(mode) => {
        setAuthMode(mode);
        setAccountModalOpen(true);
      }}
      onOpenAccountManage={() => {
        setCurrentPwdInput("");
        setNewPwdInput("");
        setAccountManageOpen(true);
      }}
      onSignOut={() => {
        void remoteApi
          .signOutAccount()
          .then((s) => {
            setAccount(s);
            cloudSyncSeqRef.current += 1;
            setCloudNodesLoaded(false);
            applyCloudNodeSources({ official: [] }, { markLoaded: false });
            setOfficialNodes([]);
            setHosts([]);
            setSelectedHostId(null);
            setSelectedTargetId(null);
            void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
          })
          .catch((e) => showToast(String(e)));
      }}
      onEmergencyStopAgent={() =>
        void remoteApi
          .stopAllAgentSessions("user_panic_stop")
          .then((st) => {
            setAgentHostStatus(st);
            showToast(t("agentShield.stoppedToast"));
          })
          .catch((e) => showToast(String(e)))
      }
      onDisconnectActiveAgent={() =>
        void remoteApi
          .disconnectActiveAgentSessions("settings_disconnect_active")
          .then((st) => {
            setAgentHostStatus(st);
            showToast(t("kuku.guardDisconnectedToast"));
          })
          .catch((e) => showToast(String(e)))
      }
      onResumeAgentHost={() =>
        setPendingEnableHostAction(() => () => {
          void remoteApi
            .resumeAgentHosting()
            .then((st) => {
              setAgentHostStatus(st);
              showToast(t("agentShield.resumedToast", { port: st.krp_port }));
            })
            .catch((e) => {
              void remoteApi.getDesktopPermissions().then(setDesktopPermissions).catch(() => {});
              void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
              showToast(String(e));
            });
        })
      }
      onUpdateHostPreferences={(opts) => {
        void remoteApi
          .setAgentHostPreferences(opts)
          .then(setAgentHostStatus)
          .catch((e) => showToast(String(e)));
      }}
      onUpdatePortMappingOptions={(opts) => {
        void remoteApi
          .setAgentPortMappingOptions(opts)
          .then(setAgentHostStatus)
          .catch((e) => showToast(String(e)));
      }}
      onOpenMobileAutostartWizard={() => {
        void remoteApi.openAndroidPermissionWizard("battery").catch(() => {});
        void remoteApi
          .openAndroidPermissionWizard("autostart")
          .then(() => remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {}))
          .catch((e) => showToast(String(e)));
      }}
      onRequestCapturePerm={handleRequestCapturePermAction}
      onOpenA11yWizard={handleOpenA11yWizardAction}
      onOpenRestrictedSettings={() => {
        void remoteApi
          .openAndroidPermissionWizard("restricted_settings")
          .then(() => remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {}))
          .catch((e) => showToast(String(e)));
      }}
      onOpenHarmonyPureMode={() => {
        void remoteApi
          .openAndroidPermissionWizard("harmony_pure_mode")
          .then(() => remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {}))
          .catch((e) => showToast(String(e)));
      }}
      onRequestWindowsFirewall={() => {
        void remoteApi
          .requestDesktopPermission("firewall")
          .then((perms) => {
            setDesktopPermissions(perms);
            if (perms.firewall_ready) {
              showToast(t("kuku.winFirewallSuccessToast"));
            }
          })
          .catch((e) => showToast(String(e)));
      }}
      onRequestWindowsAdmin={() => {
        void remoteApi
          .requestDesktopPermission("admin")
          .then(setDesktopPermissions)
          .catch((e) => showToast(String(e)));
      }}
      onSaveAgentPin={(pin) => {
        const cleaned = (pin ?? "").trim();
        void remoteApi
          .setAgentSecurityPin(cleaned)
          .then((st) => {
            setAgentHostStatus(st);
            setAgentPinDraft("");
            showToast(t(cleaned ? "agentShield.pinUpdatedToast" : "agentShield.pinClearedToast"));
          })
          .catch((e) => showToast(String(e)));
      }}
      onUpdateSecurityOptions={(opts) => {
        void remoteApi
          .setAgentSecurityOptions(opts)
          .then(setAgentHostStatus)
          .catch((e) => showToast(String(e)));
      }}
      onUpdateTerminalAndMcpOptions={(opts) => {
        void remoteApi
          .setAgentTerminalAndMcpOptions(opts)
          .then(setAgentHostStatus)
          .catch((e) => showToast(String(e)));
      }}
      onRotateDynamicToken={() => {
        void remoteApi
          .rotateAgentDynamicToken()
          .then(setAgentHostStatus)
          .catch((e) => showToast(String(e)));
      }}
      onCopyDynamicToken={(token) => {
        void navigator.clipboard
          ?.writeText(token)
          .then(() => showToast(t("kuku.secDynamicTokenCopied")))
          .catch(() => {});
      }}
      onRefreshAgentStatus={() => {
        void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
      }}
      onRemoveSelfHostedRelay={(id) => {
        recordRelayTombstone(id);
        void remoteApi
          .removeSelfHostedRelay(id)
          .then((next) => {
            setSelfHostedNodes(next);
            if (selectedSelfHostedId === id) {
              handleChangeSelectedSelfHostedId("");
            }
            if (relaySyncEnabledRef.current) {
              scheduleCloudPrefsUpload(undefined, undefined, next);
            }
            void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
          })
          .catch((e) => showToast(String(e)));
      }}
      onUpdateSelfHostedRelayLinkMode={(id, linkMode) => {
        void remoteApi
          .updateSelfHostedRelayLinkMode(id, linkMode)
          .then((next) => {
            setSelfHostedNodes(next);
            if (relaySyncEnabledRef.current) {
              scheduleCloudPrefsUpload(undefined, undefined, next);
            }
          })
          .catch((e) => showToast(String(e)));
      }}
      onUpdateSelfHostedRelay={(patch) => {
        void remoteApi
          .updateSelfHostedRelay(patch)
          .then((next) => {
            setSelfHostedNodes(next);
            if (relaySyncEnabledRef.current) {
              scheduleCloudPrefsUpload(undefined, undefined, next);
            }
            void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
          })
          .catch((e) => showToast(String(e)));
      }}
      onAddSelfHostedRelay={async ({
        name,
        wsUrl,
        accessToken,
        serverPubkeyHex,
        linkMode,
        connectionMode,
      }) => {
        const next = await remoteApi.addSelfHostedRelay(
          name,
          wsUrl,
          accessToken,
          serverPubkeyHex,
          linkMode,
          connectionMode
        );
        setSelfHostedNodes(next);
        const created = next.length > 0 ? next[next.length - 1] : undefined;
        if (created) {
          handleChangeSelectedSelfHostedId(created.id);
        }
        if (relaySyncEnabledRef.current) {
          scheduleCloudPrefsUpload(undefined, undefined, next);
        }
        void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
        showToast(t("relayDeploy.addedNodeToast"));
        return created;
      }}
      onImportRelayBundleCode={async (code, passphrase) => {
        const next = await remoteApi.importSelfHostedRelayCode(code, passphrase);
        setSelfHostedNodes(next);
        if (
          !selectedSelfHostedId &&
          next.length > 0
        ) {
          handleChangeSelectedSelfHostedId(next[next.length - 1].id);
        }
        if (relaySyncEnabledRef.current) {
          scheduleCloudPrefsUpload(undefined, undefined, next);
        }
        void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
        return next;
      }}
      onExportRelayBundleCode={(ids, passphrase) =>
        remoteApi.exportSelfHostedRelayCode(ids, passphrase)
      }
      relaySyncEnabled={relaySyncEnabled}
      relaySyncIncludeKeys={relaySyncIncludeKeys}
      hasRelaySyncPassphrase={Boolean(relaySyncPassphrase && relaySyncPassphrase.trim())}
      cloudE2eeNeedsUnlock={cloudE2eeNeedsUnlock}
      hasCloudRelaySyncEnvelope={hasCloudRelaySyncEnvelope}
      onUpdateRelaySyncSettings={handleUpdateRelaySyncSettings}
      onUnlockCloudRelaySync={handleUnlockCloudRelaySync}
      onShowToast={showToast}
      onOpenAddModal={() => {
        setAddDeviceInitialTab("lan");
        setAddDeviceModalOpen(true);
      }}
      onOpenAboutFeedback={(tab) => {
        setAboutInitialCategory(undefined);
        setAboutInitialTab(tab);
        setAboutModalOpen(true);
      }}
      settingsBackHandlerRef={settingsBackHandlerRef}
      settingsResetRootRef={settingsResetRootRef}
      localAvatar={localAvatar}
      onOpenAvatarPicker={() => setAvatarPickerOpen(true)}
    />
  );

  const sharedModals = (
    <>
      <AddDeviceModal
        open={addDeviceModalOpen}
        initialTab={addDeviceInitialTab}
        onClose={() => setAddDeviceModalOpen(false)}
        t={t}
        language={language}
        isMobile={isMobileUi}
        account={account}
        cloudNodes={cloudNodes}
        onPollCloudNodes={() =>
          remoteApi.listCloudMeshNodes().then((nodes) => {
            applyCloudNodeSources({ official: nodes });
            return nodes;
          })
        }
        onConnectEnrolledNode={(node, openTerminal) => {
          setAddDeviceModalOpen(false);
          void handleConnectCloudMesh(
            node,
            node.targets[0]?.id,
            openTerminal ? "terminal" : "window",
            false
          );
        }}
        onShowToast={showToast}
        privateCloud={privateCloud}
        privateNodeInput={privateNodeInput}
        setPrivateNodeInput={setPrivateNodeInput}
        privateKeyInput={privateKeyInput}
        setPrivateKeyInput={setPrivateKeyInput}
        privateBusy={privateBusy}
        onSavePrivateCloud={() => void handleSavePrivateCloud()}
        onCopyPeerId={(code) => {
          void navigator.clipboard
            ?.writeText(code)
            .then(() => showToast(t("hosts.peerIdCopiedToast", { code })))
            .catch(() => {});
        }}
        onSyncAccountDevices={() => {
          void handleScanLan();
          void refreshHosts();
          if (account?.signed_in && account.cloud_url) {
            void remoteApi
              .listCloudMeshNodes()
              .then((nodes) => applyCloudNodeSources({ official: nodes }))
              .catch((e) => showToast(String(e)));
          }
          if (privateCloud?.enabled) {
            void remoteApi
              .listPrivateCloudPeers()
              .then((nodes) => applyCloudNodeSources({ private: nodes }))
              .catch((e) => showToast(String(e)));
          }
        }}
        peerIdInput={peerIdInput}
        setPeerIdInput={setPeerIdInput}
        manualAddr={manualAddr}
        setManualAddr={setManualAddr}
        pinInput={pinInput}
        setPinInput={setPinInput}
        connecting={connecting}
        scanning={scanning}
        officialNodes={officialNodes}
        selectedOfficialNodeId={selectedOfficialNodeId}
        setSelectedOfficialNodeId={setSelectedOfficialNodeId}
        selfHostedNodes={selfHostedNodes}
        selectedSelfHostedId={selectedSelfHostedId}
        setSelectedSelfHostedId={handleChangeSelectedSelfHostedId}
        shNameInput={shNameInput}
        setShNameInput={setShNameInput}
        shUrlInput={shUrlInput}
        setShUrlInput={setShUrlInput}
        shPubkeyInput={shPubkeyInput}
        setShPubkeyInput={setShPubkeyInput}
        shKeyInput={shKeyInput}
        setShKeyInput={setShKeyInput}
        shRoomInput={shRoomInput}
        setShRoomInput={setShRoomInput}
        shLinkModeInput={shLinkModeInput}
        setShLinkModeInput={setShLinkModeInput}
        onOpenQrScanner={() => setQrScannerOpen(true)}
        onOpenAuthModal={(mode) => {
          setAuthMode(mode);
          setAccountModalOpen(true);
        }}
        discoveredPeers={discovered}
        onScanLan={() => void handleScanLan()}
        onConnectAddr={(addr, pin, label) => {
          setAddDeviceModalOpen(false);
          void handleConnect(addr, pin || null, label);
        }}
        onConnectManual={() => {
          setAddDeviceModalOpen(false);
          void handleConnect(manualAddr, pinInput);
        }}
        onConnectPeerId={() => {
          const targetPeer = peerIdInput.trim();
          if (!targetPeer) return;
          setAddDeviceModalOpen(false);
          if (/[.:a-zA-Z]/.test(targetPeer)) {
            void handleConnect(targetPeer, pinInput || null);
            return;
          }
          const attemptPeer = async (pinVal: string) => {
            setConnecting(true);
            try {
              if (!privateCloud?.enabled && privateNodeInput.trim()) {
                const pc = await remoteApi.setPrivateCloudConfig(
                  privateNodeInput.trim(),
                  privateKeyInput
                );
                setPrivateCloud(pc);
              }
              const view = await remoteApi.connectPrivateCloudPeerId(targetPeer, pinVal);
              void activateConnectedHost(view, undefined, "window");
            } catch (e) {
              if (isPinAuthError(e)) {
                setPinPromptInput("");
                setPinPrompt({
                  label: `ID ${targetPeer}`,
                  retryWithPin: (nextPin) => {
                    void attemptPeer(nextPin);
                  },
                });
              }
              showToast(localizeRemoteError(e, t));
            } finally {
              setConnecting(false);
            }
          };
          void attemptPeer(pinInput);
        }}
        onAddSelfHosted={() => {
          if (!shUrlInput.trim()) return;
          void remoteApi
            .addSelfHostedRelay(
              shNameInput,
              shUrlInput,
              shKeyInput,
              shPubkeyInput,
              shLinkModeInput,
              "auto"
            )
            .then((next) => {
              setSelfHostedNodes(next);
              if (next.length > 0) {
                handleChangeSelectedSelfHostedId(next[next.length - 1].id);
              }
              if (relaySyncEnabledRef.current) {
                scheduleCloudPrefsUpload(undefined, undefined, next);
              }
              setShNameInput("");
              setShUrlInput("");
              setShKeyInput("");
              setShPubkeyInput("");
              setShLinkModeInput("auto");
              void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
            })
            .catch((e) => showToast(String(e)));
        }}
        onConnectSelfHostedRoom={() => {
          const picked = selfHostedNodes.find(
            (s) => s.id === (effectiveSelfHostedRelayId ?? selectedSelfHostedId)
          );
          const wsUrl = picked?.ws_url ?? shUrlInput.trim();
          const tok = picked?.access_token ?? shKeyInput;
          const roomVal = shRoomInput.trim();
          if (!wsUrl) return;
          setAddDeviceModalOpen(false);
          const attemptRoom = (pinVal: string) => {
            setConnecting(true);
            void remoteApi
              .connectSelfHostedRoom(wsUrl, roomVal, tok, pinVal)
              .then((view) => activateConnectedHost(view, undefined, "window"))
              .catch((e) => {
                if (isPinAuthError(e)) {
                  setPinPromptInput("");
                  setPinPrompt({
                    label: roomVal || wsUrl,
                    retryWithPin: attemptRoom,
                  });
                }
                showToast(String(e));
              })
              .finally(() => setConnecting(false));
          };
          attemptRoom(pinInput);
        }}
      />

      {accountModalOpen && (
        <div className="kr-modal-backdrop" onClick={() => setAccountModalOpen(false)}>
          <Card className="ku-auth-modal gap-0 p-0" role="dialog" aria-modal="true" aria-labelledby="ku-account-title">
          <form className="ku-auth-form"
            onClick={(e) => e.stopPropagation()}
            onSubmit={(e) => {
              e.preventDefault();
              if (authMode === "qr") return;
              if (authMode === "private") {
                if (!privateBusy && privateNodeInput.trim()) void handleSavePrivateCloud();
                return;
              }
              if (forgotPasswordOpen) {
                void handleConfirmPasswordReset();
                return;
              }
              if (selfAccountAck && !authBusy) {
                void handleSubmitAccount();
              }
            }}
          >
            <header className="flex items-center justify-between gap-3">
              <h2 id="ku-account-title" className="text-lg font-semibold">
                {!isMobileUi && authMode === "qr" ? t("kuku.modeQrTab") :
                  authMode === "private" ? t("desk.accountPrivate") :
                  authMode === "register" ? t("desk.accountCreate") :
                  forgotPasswordOpen ? t("app.forgotPasswordTitle") : t("desk.accountLabel")}
              </h2>
              <Button type="button" variant="ghost" size="icon-sm" className="-mr-1.5" aria-label={t("app.cancel")}
                onClick={() => setAccountModalOpen(false)}><X /></Button>
            </header>

            <WebLoginPersistenceToggle t={t} />

            {!isMobileUi && authMode === "qr" ? (
              <DesktopQrLoginPanel
                t={t}
                onSwitchOtherMethods={() => setAuthMode("login")}
                onShowToast={showToast}
                onSuccess={(sess, trustMode) => {
                  setAccount(sess);
                  manualDisconnectIdsRef.current.clear();
                  setAccountModalOpen(false);
                  if (sess.cloud_url) {
                    void remoteApi
                      .listCloudMeshNodes()
                      .then((nodes) => applyCloudNodeSources({ official: nodes }))
                      .catch(() => {});
                    void remoteApi.listOfficialRelayNodes().then(setOfficialNodes).catch(() => {});
                  }
                  void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
                  showToast(
                    trustMode === "temporary"
                      ? t("kuku.trustBadgeTemp", { mins: sess.temp_idle_timeout_mins ?? 30 })
                      : t("kuku.qrLoginSuccessToast")
                  );
                }}
              />
            ) : (
              <>
                <div className="ku-auth-methods" role="group" aria-label={t("desk.accountMoreWays")}>
                  {!isMobileUi && (
                    <Button type="button" variant="ghost" size="sm"
                      onClick={() => setAuthMode("qr")}>{t("desk.accountQR")}</Button>
                  )}
                  <Button type="button" variant="ghost" size="sm" aria-pressed={authMode === "login" && !forgotPasswordOpen}
                    onClick={() => {
                      setForgotPasswordOpen(false);
                      setAuthMode("login");
                    }}>{t("desk.accountLogin")}</Button>
                  <Button type="button" variant="ghost" size="sm" aria-pressed={authMode === "register"}
                    onClick={() => {
                      setForgotPasswordOpen(false);
                      setAuthMode("register");
                    }}>{t("desk.accountRegister")}</Button>
                  <Button type="button" variant="ghost" size="sm" aria-pressed={authMode === "private"}
                    onClick={() => {
                      setForgotPasswordOpen(false);
                      setAuthMode("private");
                    }}>{t("desk.accountCloud")}</Button>
                </div>
                {authMode === "private" ? (
                  <>
                    <div style={{ fontSize: 12, color: "var(--text-secondary)", lineHeight: 1.55 }}>
                      {t("hosts.privateCloudDesc")}
                    </div>
                    {privateCloud?.peer_code && (
                      <div
                        style={{
                          padding: "8px 10px",
                          borderRadius: 8,
                          background: "var(--bg-elevated)",
                          border: "1px solid var(--border-subtle)",
                          display: "flex",
                          alignItems: "center",
                          justifyContent: "space-between",
                        }}
                      >
                        <span style={{ fontSize: 11.5, color: "var(--text-muted)" }}>
                          {t("hosts.localPeerCodeLabel")}
                        </span>
                        <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                          <strong style={{ fontSize: 13.5, fontFamily: "ui-monospace, SFMono-Regular, monospace" }}>
                            {privateCloud.peer_code.replace(/(\d{3})(?=\d)/g, "$1 ")}
                          </strong>
                          <Button
                            type="button"
                            variant="outline" size="sm"
                            style={{ height: 22, minHeight: 22, padding: "0 7px", fontSize: 11 }}
                            onClick={() => {
                              void navigator.clipboard
                                ?.writeText(privateCloud.peer_code)
                                .then(() =>
                                  showToast(
                                    t("hosts.peerIdCopiedToast", { code: privateCloud.peer_code })
                                  )
                                )
                                .catch(() => {});
                            }}
                          >
                            {t("hosts.copyPeerIdBtn")}
                          </Button>
                        </div>
                      </div>
                    )}
                    <div className="grid min-w-0 gap-1.5">
                      <Label htmlFor="ku-auth-privateNodeInput" className="text-[13px]">{t("desk.accountNode")}</Label>
                      <Input id="ku-auth-privateNodeInput"
                      value={privateNodeInput}
                      onChange={(e) => {
                        const nextVal = e.target.value;
                        if (isEncryptedRelayBundleCode(nextVal)) {
                          showToast(t("relaySync.errEncryptedUseImportBtn"));
                          return;
                        }
                        const parsed = decodeRelayQuickCodeSync(nextVal);
                        if (parsed && parsed.length > 0) {
                          setPrivateNodeInput(parsed[0].ws_url);
                          if (parsed[0].access_token) {
                            setPrivateKeyInput(parsed[0].access_token);
                          }
                          showToast(t("relayDeploy.codeParsedToast"));
                          return;
                        }
                        setPrivateNodeInput(nextVal);
                      }}
                      placeholder={t("hosts.privateNodePlaceholder")}
                    />
                    </div>
                    <div className="grid min-w-0 gap-1.5">
                      <Label htmlFor="ku-auth-privateKeyInput" className="text-[13px]">{t("desk.accountNodeKey")}</Label>
                      <Input id="ku-auth-privateKeyInput"
                      type="password"
                      value={privateKeyInput}
                      onChange={(e) => setPrivateKeyInput(e.target.value)}
                      placeholder={t("hosts.privateKeyPlaceholder")}
                    />
                    </div>
                    <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
                      <Button
                        type="button"
                        variant="outline" size="sm"
                        onClick={() => setAccountModalOpen(false)}
                      >
                        {t("app.cancel")}
                      </Button>
                      <Button
                        type="submit"
                        size="sm"
                        disabled={privateBusy || !privateNodeInput.trim()}
                      >
                        {privateBusy ? t("hosts.connectingBtn") : t("hosts.privateCloudSaveBtn")}
                      </Button>
                    </div>
                  </>
                ) : forgotPasswordOpen ? (
                  <>
                    <div style={{ fontSize: 12, color: "var(--text-secondary)", lineHeight: 1.55 }}>
                      {t("app.forgotPasswordDesc")}
                    </div>
                    <div style={{ display: "flex", gap: 8 }}>
                      <Input aria-label={t("desk.accountEmail")}
                        style={{ flex: 1 }}
                        type="email"
                        required
                        value={emailInput}
                        onChange={(e) => setEmailInput(e.target.value)}
                        placeholder={t("app.emailPlaceholder")}
                      />
                      <Button
                        type="button"
                        variant="outline" size="sm"
                        style={{ whiteSpace: "nowrap" }}
                        disabled={resetBusy || resetCooldownSecs > 0 || !emailInput.trim()}
                        onClick={() => void handleSendPasswordResetCode()}
                      >
                        {resetCooldownSecs > 0
                          ? t("app.resendCodeCountdown", { secs: resetCooldownSecs })
                          : t("app.sendResetCodeBtn")}
                      </Button>
                    </div>
                    <div className="grid min-w-0 gap-1.5">
                      <Label htmlFor="ku-auth-resetCodeInput" className="text-[13px]">{t("desk.accountReset")}</Label>
                      <Input id="ku-auth-resetCodeInput"
                      inputMode="numeric"
                      maxLength={6}
                      required
                      value={resetCodeInput}
                      onChange={(e) => setResetCodeInput(e.target.value.replace(/\D/g, "").slice(0, 6))}
                      placeholder={t("app.resetCodePlaceholder")}
                    />
                    </div>
                    <div className="grid min-w-0 gap-1.5">
                      <Label htmlFor="ku-auth-resetNewPwdInput" className="text-[13px]">{t("desk.accountNewPwd")}</Label>
                      <Input id="ku-auth-resetNewPwdInput"
                      type="password"
                      required
                      value={resetNewPwdInput}
                      onChange={(e) => setResetNewPwdInput(e.target.value)}
                      placeholder={t("app.resetNewPasswordPlaceholder")}
                    />
                    </div>
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", marginTop: 4 }}>
                      <Button type="button" variant="link" size="sm" className="h-auto px-0" onClick={() => setForgotPasswordOpen(false)}>{t("app.backToLoginLink")}</Button>
                      <Button
                        type="submit"
                        size="sm"
                        disabled={
                          resetBusy ||
                          !emailInput.trim() ||
                          resetCodeInput.trim().length !== 6 ||
                          resetNewPwdInput.trim().length < 6
                        }
                      >
                        {t("app.confirmResetPasswordBtn")}
                      </Button>
                    </div>
                  </>
                ) : (
                  <>
                    <ControlCenterSsoSection
                      t={t}
                      onShowToast={showToast}
                      onSuccess={(sess, trustMode, ticketId) => {
                        setAccount(sess);
                        manualDisconnectIdsRef.current.clear();
                        setAccountModalOpen(false);
                        setSelfAccountAck(false);
                        setPasswordInput("");
                        if (sess.cloud_url) {
                          void remoteApi
                            .listCloudMeshNodes()
                            .then((nodes) => applyCloudNodeSources({ official: nodes }))
                            .catch(() => {});
                          void remoteApi.listOfficialRelayNodes().then(setOfficialNodes).catch(() => {});
                        }
                        void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
                        if (!ticketId || lastHandledSsoTicketRef.current !== ticketId) {
                          if (ticketId) lastHandledSsoTicketRef.current = ticketId;
                          showToast(
                            trustMode === "temporary"
                              ? t("kuku.trustBadgeTemp", { mins: sess.temp_idle_timeout_mins ?? 30 })
                              : t("app.ssoLoginSuccessToast")
                          );
                        }
                      }}
                    />
                    <div className="grid min-w-0 gap-1.5">
                      <Label htmlFor="ku-auth-emailInput" className="text-[13px]">{t("desk.accountEmail")}</Label>
                      <Input id="ku-auth-emailInput"
                      type="email"
                      required
                      value={emailInput}
                      onChange={(e) => setEmailInput(e.target.value)}
                      placeholder={t("app.emailPlaceholder")}
                    />
                    </div>
                    <div className="grid min-w-0 gap-1.5">
                      <Label htmlFor="ku-auth-passwordInput" className="text-[13px]">{t("desk.accountPassword")}</Label>
                      <Input id="ku-auth-passwordInput"
                      type="password"
                      required
                      value={passwordInput}
                      onChange={(e) => setPasswordInput(e.target.value)}
                      placeholder={t("app.passwordPlaceholder")}
                    />
                    </div>
                    {authMode === "login" && (
                      <div style={{ display: "flex", justifyContent: "flex-end", marginTop: -4 }}>
                        <Button type="button" variant="link" size="sm" className="h-auto px-0" onClick={() => setForgotPasswordOpen(true)}>{t("app.forgotPasswordLink")}</Button>
                      </div>
                    )}
                    {authMode === "register" && (
                      <div className="grid min-w-0 gap-1.5">
                      <Label htmlFor="ku-auth-displayNameInput" className="text-[13px]">{t("desk.accountDisplay")}</Label>
                      <Input id="ku-auth-displayNameInput"
                        value={displayNameInput}
                        onChange={(e) => setDisplayNameInput(e.target.value)}
                        placeholder={t("app.displayNamePlaceholder")}
                      />
                    </div>
                    )}
                    <Alert variant="destructive" className="border-destructive/30">
                      <ShieldAlert />
                      <AlertTitle>{t("desk.securityNotice")}</AlertTitle>
                      <AlertDescription className="text-xs leading-relaxed">{t("app.securityWarnAgent")}</AlertDescription>
                    </Alert>
                    <Label className="items-start gap-2 text-xs leading-relaxed" htmlFor="ku-self-account">
                      <Checkbox id="ku-self-account" checked={selfAccountAck} className="mt-0.5"
                        onCheckedChange={(checked) => setSelfAccountAck(checked === true)} />
                      <span>{t("app.securityWarnAck")}</span>
                    </Label>
                    <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
                      <Button
                        type="button"
                        variant="outline" size="sm"
                        onClick={() => {
                          setAccountModalOpen(false);
                          setSelfAccountAck(false);
                        }}
                      >
                        {t("app.cancel")}
                      </Button>
                      <Button type="submit" disabled={!selfAccountAck || authBusy}>
                        {authMode === "register" ? t("app.confirmRegister") : t("app.confirmSignIn")}
                      </Button>
                    </div>
                  </>
                )}
              </>
            )}
          </form>
          </Card>
        </div>
      )}

      {accountManageOpen && account?.signed_in && (
        <div className="kr-modal-backdrop" onClick={() => setAccountManageOpen(false)}>
          <Card
            className="ku-manage-modal p-5 shadow-none" role="dialog" aria-modal="true" aria-label={t("app.accountManageBtn")}
            style={{ width: "100%", maxWidth: 400, padding: 18, display: "flex", flexDirection: "column", gap: 12 }}
            onClick={(e) => e.stopPropagation()}
          >
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <div style={{ fontSize: 15, fontWeight: 700 }}>{t("app.accountManageTitle")}</div>
              <Button type="button" variant="outline" size="sm" onClick={() => setAccountManageOpen(false)}>
                {t("app.cancel")}
              </Button>
            </div>
            <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
              {account.display_name ?? account.email}
            </div>
            <form
              style={{ display: "flex", flexDirection: "column", gap: 8 }}
              onSubmit={(e) => {
                e.preventDefault();
                setAuthBusy(true);
                void remoteApi
                  .changeCloudPassword(currentPwdInput, newPwdInput)
                  .then(() => {
                    setCurrentPwdInput("");
                    setNewPwdInput("");
                    showToast(t("app.passwordChangedToast"));
                  })
                  .catch((err) => showToast(String(err)))
                  .finally(() => setAuthBusy(false));
              }}
            >
              <div style={{ fontSize: 12.5, fontWeight: 600 }}>{t("app.changePasswordTitle")}</div>
              <div className="grid min-w-0 gap-1.5">
                      <Label htmlFor="ku-auth-currentPwdInput" className="text-[13px]">{t("desk.accountCurrentPwd")}</Label>
                      <Input id="ku-auth-currentPwdInput"
                type="password"
                required
                value={currentPwdInput}
                onChange={(e) => setCurrentPwdInput(e.target.value)}
                placeholder={t("app.currentPasswordPlaceholder")}
              />
                    </div>
              <div className="grid min-w-0 gap-1.5">
                      <Label htmlFor="ku-auth-newPwdInput" className="text-[13px]">{t("desk.accountNewPwd")}</Label>
                      <Input id="ku-auth-newPwdInput"
                type="password"
                required
                minLength={6}
                value={newPwdInput}
                onChange={(e) => setNewPwdInput(e.target.value)}
                placeholder={t("app.newPasswordPlaceholder")}
              />
                    </div>
              <Button type="submit" size="sm" disabled={authBusy}>
                {t("app.changePasswordBtn")}
              </Button>
            </form>
            <div
              style={{
                borderTop: "1px solid var(--border-subtle)",
                paddingTop: 10,
                display: "flex",
                flexDirection: "column",
                gap: 8,
              }}
            >
              {!isMobileUi && (
                <div style={{ fontSize: 11.5, color: "var(--text-muted)", lineHeight: 1.45 }}>
                  {t("kuku.desktopNoSignOutHint")}
                </div>
              )}
              <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                {t("app.deleteAccountViaFeedbackTitle")}
              </div>
              <div style={{ fontSize: 11.5, color: "var(--text-secondary)", lineHeight: 1.5 }}>
                {t("app.deleteAccountViaFeedbackDesc")}
              </div>
              <Button
                type="button"
                variant="outline" size="sm"
                onClick={() => {
                  setAccountManageOpen(false);
                  setAboutInitialTab("feedback");
                  setAboutInitialCategory("account");
                  setAboutModalOpen(true);
                }}
              >
                {t("app.deleteAccountViaFeedbackBtn")}
              </Button>
            </div>
          </Card>
        </div>
      )}

      <MobileQrScannerModal
        open={qrScannerOpen}
        onClose={() => setQrScannerOpen(false)}
        t={t}
        signedIn={Boolean(account?.signed_in)}
        onRequireSignIn={() => {
          setAuthMode("login");
          setAccountModalOpen(true);
        }}
        onConfirmed={() => {
          if (account?.signed_in && account.cloud_url) {
            void remoteApi
              .listCloudMeshNodes()
              .then((nodes) => applyCloudNodeSources({ official: nodes }))
              .catch(() => {});
          }
        }}
        onShowToast={showToast}
        onDirectConnectQr={(targetAddrOrId, pinVal) => {
          const cleaned = targetAddrOrId.trim();
          const digitsOnly = cleaned.replace(/\s+/g, "");
          if (/^\d{6,12}$/.test(digitsOnly) && !cleaned.includes(".") && !cleaned.includes(":")) {
            setConnecting(true);
            void remoteApi
              .connectPrivateCloudPeerId(digitsOnly, pinVal ?? null)
              .then((view) => activateConnectedHost(view, undefined, "window"))
              .catch((e) => showToast(localizeRemoteError(e, t)))
              .finally(() => setConnecting(false));
            return;
          }
          void handleConnect(cleaned, pinVal ?? null);
        }}
      />

      <PortMappingPanel
        open={portMappingModalOpen}
        devices={portMappingDevices}
        selectedDeviceId={portMappingDeviceId}
        onSelectDevice={(devId) => setPortMappingDeviceId(devId)}
        rules={portMappingRules}
        ephemeralTunnels={ephemeralTunnels}
        isWebRuntime={isWebControllerRuntime()}
        isMobilePlatform={isMobileClient()}
        connectingDevice={connecting}
        onConnectTunnelOnly={(devId) => handleConnectTunnelOnly(devId)}
        onRefresh={() => {
          void refreshPortMappingState();
        }}
        onRulesChanged={() => {
          void refreshPortMappingState();
          scheduleCloudPrefsUpload();
        }}
        onTriggerRemoteUpgrade={(hostId) => {
          void remoteApi
            .triggerRemoteHostUpdate(hostId)
            .then(() => showToast(t("portMapping.upgradeHostBtn")))
            .catch((e) => showToast(localizeRemoteError(e, t)));
        }}
        onClose={() => {
          setPortMappingModalOpen(false);
          setPortMappingPrefill(null);
        }}
        onShowToast={showToast}
        prefillRequest={portMappingPrefill}
      />

      {disconnectConfirmHostId && (
        <DecisionDialog icon={ShieldAlert} warning
          title={t("portMapping.disconnectConfirmTitle")}
          description={t("portMapping.disconnectConfirmMessage", {
            count: portMappingActiveCountByDevice[disconnectConfirmHostId] ?? 0,
          })}
          onCancel={() => setDisconnectConfirmHostId(null)}
          actions={<>
            <Button type="button" variant="outline" data-initial-focus="" onClick={() => setDisconnectConfirmHostId(null)}>
              {t("common.cancel")}
            </Button>
            <Button type="button" variant="destructive"
              onClick={() => {
                const target = disconnectConfirmHostId;
                setDisconnectConfirmHostId(null);
                void disconnectHostCleanly(target);
              }}>
              {t("kuku.disconnectNow")}
            </Button>
          </>}
        />
      )}

      <AboutAndFeedbackModal
        open={aboutModalOpen}
        initialTab={aboutInitialTab}
        initialCategory={aboutInitialCategory}
        onClose={() => setAboutModalOpen(false)}
        t={t}
        language={language}
        flavorInfo={flavorInfo}
        accountEmail={account?.email}
        isSignedIn={Boolean(account?.signed_in)}
        onShowToast={showToast}
        hasActiveRemoteSession={hosts.some((h) => h.connected)}
      />

      <AppLockSetupModal
        open={appLockSetupOpen}
        config={appLockConfig}
        biometricAvailable={biometricAvailable}
        t={t}
        onSave={(nextCfg) => {
          setAppLockConfig(nextCfg);
          saveAppLockConfig(nextCfg);
          if (!nextCfg.enabled) {
            setAppLocked(false);
          }
          showToast(t("kuku.appLockSavedToast"));
        }}
        onClose={() => setAppLockSetupOpen(false)}
      />

      {!isMobileUi &&
        !isStandaloneSession &&
        windowView.kind !== "host-guard" &&
        ((agentHostStatus?.pending_approvals?.length ?? 0) > 0 ||
          agentHostStatus?.pending_approval != null) && (
          <InAppHostGuardStrip
            t={t}
            floatingTopRight
            controllers={agentHostStatus?.active_controllers ?? []}
            activePortMappingStreams={agentHostStatus?.active_port_mapping_streams}
            pendingApproval={agentHostStatus?.pending_approval ?? null}
            pendingApprovals={agentHostStatus?.pending_approvals}
            missingMacScreenCapture={missingMacScreenCapture}
            onOpenMacScreenCapture={handleRequestCapturePermAction}
            missingMacAccessibility={missingMacAccessibility}
            onOpenMacAccessibility={handleOpenA11yWizardAction}
            onResolveApproval={(requestId, approved, trustDevice) => {
              void remoteApi
                .resolveManualApproval(requestId, approved, trustDevice)
                .then(setAgentHostStatus)
                .catch((e) => showToast(localizeRemoteError(e, t)));
            }}
            onDisconnectActive={() => {
              void remoteApi
                .disconnectActiveAgentSessions("in_app_guard_disconnect")
                .then((st) => {
                  setAgentHostStatus(st);
                  showToast(t("kuku.guardDisconnectedToast"));
                })
                .catch((e) => showToast(localizeRemoteError(e, t)));
            }}
            onStopHosting={() => {
              void remoteApi
                .stopAllAgentSessions("in_app_guard_pause_host")
                .then((st) => {
                  setAgentHostStatus(st);
                  showToast(t("agentShield.stoppedToast"));
                })
                .catch((e) => showToast(localizeRemoteError(e, t)));
            }}
          />
        )}

      <AnnouncementsDialog
        open={announcementsOpen && !appLocked}
        onOpenChange={setAnnouncementsOpen}
        triggerRef={announcementsTriggerRef}
        state={announcements}
        language={language}
        t={t}
      />
      <StartupUpdateAndAnnouncementPopups
        centerOpen={announcementsOpen}
        enabled={
          !isStandaloneSession &&
          windowView.kind === "main" &&
          activeSection !== "stage" &&
          !appLocked &&
          !flavorInfo?.is_community_build &&
          (Boolean(account?.signed_in) || selfHostedNodes.length === 0)
        }
        language={language}
        t={t}
        onShowToast={showToast}
        hasActiveRemoteSession={hosts.some((h) => h.connected)}
      />

      <AvatarPickerModal
        open={avatarPickerOpen}
        onClose={() => setAvatarPickerOpen(false)}
        t={t}
        account={account}
        localAvatar={localAvatar}
        onSaved={(nextAccount, nextAvatar) => {
          setLocalAvatar(nextAvatar);
          if (nextAccount) {
            setAccount(nextAccount);
          }
        }}
        onOpenMePage={
          isMobileUi && activeSection !== "settings"
            ? () => {
                settingsResetRootRef.current?.();
                openSettings();
              }
            : undefined
        }
        onShowToast={showToast}
      />

      {isMobileUi && (
        <MobileAppLockOverlay
          locked={appLocked}
          config={appLockConfig}
          t={t}
          onUnlock={() => setAppLocked(false)}
        />
      )}

      <PinPromptModal
        pinPrompt={pinPrompt}
        pinPromptInput={pinPromptInput}
        setPinPromptInput={setPinPromptInput}
        submitting={pinPromptSubmitting}
        errorMessage={pinPromptError}
        onClearError={() => setPinPromptError(null)}
        onCancel={handleCancelPinPrompt}
        onConfirm={(trustDevice = true) => {
          if (!pinPrompt || !pinPromptInput.trim() || pinPromptSubmitting) return;
          const target = pinPrompt;
          const pin = pinPromptInput.trim();
          if (target.livePending) {
            setPinPromptSubmitting(true);
            setPinPromptError(null);
            void remoteApi
              .submitPendingConnectAuth({
                attemptId: target.livePending.attemptId,
                hostId: target.livePending.hostId,
                securityPin: pin,
                trustDevice,
              })
              .then(() => {
                setPinPromptInput("");
              })
              .catch((err) => {
                setPinPromptError(formatConnectError(err));
              })
              .finally(() => {
                setPinPromptSubmitting(false);
              });
            return;
          }
          // Never store an ephemeral 5-minute dynamic token into persistent `pinInput` state!
          setPinPrompt(null);
          setPinPromptError(null);
          if (target.retryWithPin) {
            target.retryWithPin(pin);
          } else if (target.addr) {
            void handleConnect(target.addr, pin, target.label);
          } else if (target.meshNode) {
            const n = target.meshNode;
            const dest = target.meshDest ?? "window";
            const runPinnedMeshConnect = (allowFallback: boolean) => {
              const mySeq = ++connectSeqRef.current;
              setConnecting(true);
              setPendingStageConnect({
                seq: mySeq,
                hostId: n.device_id,
                label: n.display_name,
                subtitle: n.os_platform,
                dest,
              });
              const immediateToStage =
                dest === "window" && isNativeMobilePlatform() && n.os_platform.toLowerCase() !== "linux";
              if (immediateToStage) {
                selectedHostIdRef.current = null;
                setSelectedHostId(null);
                setSelectedTargetId(null);
                setActiveSection("stage");
              }
              void remoteApi
                .smartConnectMeshNode(
                  n,
                  pin,
                  effectiveSelfHostedRelayId,
                  selectedOfficialNodeId || null,
                  false,
                  false,
                  allowFallback
                )
                .then((view) => {
                  if (mySeq !== connectSeqRef.current) return;
                  setPendingStageConnect(null);
                  return activateConnectedHost(view, target.meshTargetId, dest);
                })
                .catch((err) => {
                  if (mySeq !== connectSeqRef.current) return;
                  setPendingStageConnect(null);
                  if (immediateToStage) {
                    setActiveSection((cur) => (cur === "stage" ? "devices" : cur));
                  }
                  const fb = parseFallbackConsentError(err);
                  if (fb && !allowFallback) {
                    setFallbackConsentPrompt({
                      relayName: fb.relayName,
                      detail: fb.detail,
                      targetLabel: n.display_name,
                      onApproveOnce: () => runPinnedMeshConnect(true),
                    });
                    return;
                  }
                  if (isPinAuthError(err)) {
                    setPinPromptInput("");
                    setPinPrompt(target);
                  }
                  showToast(formatConnectError(err));
                })
                .finally(() => {
                  if (mySeq === connectSeqRef.current) setConnecting(false);
                });
            };
            runPinnedMeshConnect(false);
          }
        }}
        t={t}
      />

      <SelfHostedFallbackConsentModal
        prompt={fallbackConsentPrompt}
        busy={fallbackConsentBusy}
        onCancel={() => {
          setFallbackConsentBusy(false);
          setFallbackConsentPrompt(null);
        }}
        onOpenRelaySettings={() => {
          setFallbackConsentBusy(false);
          setFallbackConsentPrompt(null);
          openSettings("private_net");
        }}
        onApproveOnce={() => {
          const cur = fallbackConsentPrompt;
          if (!cur) return;
          setFallbackConsentBusy(false);
          setFallbackConsentPrompt(null);
          cur.onApproveOnce();
        }}
        t={t}
      />

      <HostKeyChangedModal
        prompt={hostKeyChangedPrompt}
        busy={hostKeyRetrustBusy}
        onCancel={() => setHostKeyChangedPrompt(null)}
        onRetrust={() => {
          const cur = hostKeyChangedPrompt;
          if (!cur) return;
          setHostKeyRetrustBusy(true);
          // Sanctioned, user-initiated TOFU reset: clears only the pinned host key + cached session
          // lease so the next connect pins the new identity (saved bookmark and password are kept).
          void remoteApi
            .resetHostTrust(cur.hostId)
            .then(async () => {
              setBookmarks(await remoteApi.listSavedBookmarks());
              setHostKeyChangedPrompt(null);
              showToast(t("errors.hostKeyRetrustedToast"));
            })
            .catch((e) => showToast(localizeRemoteError(e, t)))
            .finally(() => setHostKeyRetrustBusy(false));
        }}
        t={t}
      />

      <VmSwitchGuardModal
        prompt={vmSwitchPrompt}
        onStopOthersAndStart={() => {
          const cur = vmSwitchPrompt;
          setVmSwitchPrompt(null);
          if (!cur) return;
          showToast(t("hosts.autoStartingToast", { name: cur.target.name }));
          void Promise.all(
            cur.runningOthers.map((other) =>
              remoteApi.controlRemoteTarget(cur.host.host_id, other.id, "stop").catch(() => {})
            )
          )
            .then(() => remoteApi.controlRemoteTarget(cur.host.host_id, cur.target.id, "start"))
            .then(refreshHosts)
            .catch((e) => showToast(String(e)));
        }}
        onStartAnyway={() => {
          const cur = vmSwitchPrompt;
          setVmSwitchPrompt(null);
          if (!cur) return;
          startTargetDirect(cur.host.host_id, cur.target);
        }}
        onCancel={() => setVmSwitchPrompt(null)}
        t={t}
      />

      {!isMobileUi && mcpControlStates.length > 0 && (
        <div
          style={{
            position: "fixed",
            top: 12,
            left: "50%",
            transform: "translateX(-50%)",
            zIndex: 75,
            display: "flex",
            flexDirection: "column",
            gap: 6,
            maxWidth: "min(620px, calc(100vw - 32px))",
          }}
        >
          {mcpControlStates.map((st) => {
            const matchedHost = hosts.find((h) => h.host_id === st.host_id);
            const hostLabel =
              st.host_id === "__global__"
                ? t("mcpHost.humanPauseTitle")
                : matchedHost?.host_name || st.host_id;
            return (
              <div
                key={st.host_id}
                style={{
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "space-between",
                  gap: 12,
                  padding: "7px 12px",
                  borderRadius: 999,
                  background: st.paused
                    ? "rgba(180, 83, 9, 0.94)"
                    : "rgba(185, 28, 28, 0.94)",
                  border: "1px solid rgba(255, 255, 255, 0.24)",
                  color: "#ffffff",
                  boxShadow: "0 8px 24px rgba(0, 0, 0, 0.35)",
                  fontSize: 12,
                  fontWeight: 600,
                }}
              >
                <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                  {t(st.paused ? "mcpHost.aiBannerPaused" : "mcpHost.aiBannerOperating", {
                    host: hostLabel,
                  })}
                </span>
                <Button variant="ghost" size="sm"
                  type="button"
                  style={{
                    border: "1px solid rgba(255,255,255,0.45)",
                    background: "rgba(15, 23, 42, 0.45)",
                    color: "#ffffff",
                    borderRadius: 999,
                    padding: "3px 10px",
                    fontSize: 11.5,
                    fontWeight: 700,
                    cursor: "pointer",
                    flexShrink: 0,
                  }}
                  onClick={() => {
                    void remoteApi
                      .setMcpHumanPause(st.host_id, !st.paused)
                      .then(() => {
                        window.dispatchEvent(new CustomEvent("kuku-mcp-pause-changed"));
                        return remoteApi.getMcpControlStates();
                      })
                      .then(setMcpControlStates)
                      .catch(() => {});
                  }}
                >
                  {t(st.paused ? "mcpHost.aiResumeBtn" : "mcpHost.aiPauseBtn")}
                </Button>
              </div>
            );
          })}
        </div>
      )}

      <WirelessSecondDisplayModal
        open={wirelessSecondDisplayOpen}
        onClose={() => {
          setWirelessSecondDisplayOpen(false);
          setWirelessSecondDisplayError(null);
        }}
        t={t}
        options={eligibleSecondDisplayHosts}
        initialHostId={wirelessSecondDisplayHostId}
        isMobile={isMobileUi}
        busy={wirelessSecondDisplayBusy}
        error={wirelessSecondDisplayError}
        onDismissError={() => setWirelessSecondDisplayError(null)}
        onOpenRemoteDesktop={handleOpenRemoteDesktopFromSecondDisplay}
        onEnableAndConnect={handleEnableAndConnectSecondDisplay}
      />

      {secondDisplayStageProvisioning &&
        (activeSection === "stage" || windowView.kind === "vm") && (
        <div
          role={secondDisplayStageProvisioning.status === "error" ? "alert" : "status"}
          style={{
            position: "fixed",
            top: "calc(56px + env(safe-area-inset-top, 0px))",
            left: "50%",
            transform: "translateX(-50%)",
            width: "min(620px, calc(100vw - 24px))",
            padding: "10px 14px",
            borderRadius: 12,
            border:
              secondDisplayStageProvisioning.status === "error"
                ? "1px solid var(--danger-border, rgba(239, 68, 68, 0.55))"
                : "1px solid var(--accent-border)",
            background:
              secondDisplayStageProvisioning.status === "error"
                ? "rgba(28, 12, 16, 0.94)"
                : "rgba(15, 23, 42, 0.88)",
            backdropFilter: "blur(10px)",
            color: "#f8fafc",
            boxShadow: "var(--shadow-lg)",
            display: "flex",
            flexDirection: "column",
            gap: 8,
            zIndex: 75,
            pointerEvents: "auto",
          }}
        >
          <div style={{ display: "flex", alignItems: "flex-start", justifyContent: "space-between", gap: 10 }}>
            <div style={{ minWidth: 0, display: "flex", flexDirection: "column", gap: 4 }}>
              <div
                style={{
                  fontSize: 13,
                  fontWeight: 700,
                  color:
                    secondDisplayStageProvisioning.status === "error"
                      ? "#fca5a5"
                      : "var(--accent-text, #60a5fa)",
                }}
              >
                {secondDisplayStageProvisioning.status === "error"
                  ? t("secondDisplay.errorTitle")
                  : t("secondDisplay.stageInstallingTitle")}
              </div>
              {secondDisplayStageProvisioning.status === "installing" ? (
                <div style={{ fontSize: 12, lineHeight: 1.45, color: "#cbd5e1" }}>
                  {t("secondDisplay.stageInstallingHint")}
                </div>
              ) : (
                <div
                  style={{
                    fontSize: 12,
                    lineHeight: 1.5,
                    color: "#f1f5f9",
                    userSelect: "text",
                    whiteSpace: "pre-wrap",
                    wordBreak: "break-word",
                    maxHeight: 160,
                    overflowY: "auto",
                  }}
                >
                  {secondDisplayStageProvisioning.error}
                </div>
              )}
            </div>
            <div style={{ display: "flex", alignItems: "center", gap: 6, flexShrink: 0 }}>
              {secondDisplayStageProvisioning.status === "error" && (
                <>
                  <Button variant="default" size="sm"
                    type="button"
                    className="kr-btn primary"
                    disabled={wirelessSecondDisplayBusy}
                    style={{ height: 26, padding: "0 10px", fontSize: 11.5 }}
                    onClick={() => {
                      void handleEnableAndConnectSecondDisplay(secondDisplayStageProvisioning.params);
                    }}
                  >
                    {t("secondDisplay.retryBtn")}
                  </Button>
                  <Button variant="outline" size="sm"
                    type="button"
                    className="kr-btn"
                    style={{
                      height: 26,
                      padding: "0 8px",
                      fontSize: 11.5,
                      borderColor: "rgba(255, 255, 255, 0.25)",
                      color: "#f8fafc",
                    }}
                    onClick={() => {
                      const errText = secondDisplayStageProvisioning.error ?? "";
                      if (errText && typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
                        void navigator.clipboard
                          .writeText(errText)
                          .then(() => setSecondDisplayStageErrorCopied(true))
                          .catch(() => {});
                      }
                    }}
                  >
                    {secondDisplayStageErrorCopied
                      ? t("secondDisplay.copiedErrorBtn")
                      : t("secondDisplay.copyErrorBtn")}
                  </Button>
                </>
              )}
              <Button variant="ghost" size="sm"
                type="button"
                aria-label={t("common.close")}
                onClick={() => broadcastSecondDisplayProvisioning(null)}
                style={{
                  width: 24,
                  height: 24,
                  borderRadius: 6,
                  border: "1px solid rgba(255, 255, 255, 0.22)",
                  background: "transparent",
                  color: "#f8fafc",
                  display: "inline-flex",
                  alignItems: "center",
                  justifyContent: "center",
                  fontSize: 12,
                  lineHeight: 1,
                  cursor: "pointer",
                }}
              >
                ✕
              </Button>
            </div>
          </div>
        </div>
      )}

      <HostAntiFraudConfirmModal
        open={pendingEnableHostAction !== null}
        t={t}
        onCancel={() => setPendingEnableHostAction(null)}
        onConfirm={() => {
          const act = pendingEnableHostAction;
          setPendingEnableHostAction(null);
          act?.();
        }}
      />

      {toast && (
        <div role="status" className="ku-toast">
          {toast}
        </div>
      )}
    </>
  );

  // Standalone single-app chrome-free layout (`docs/08` §7.3)
  if (standaloneReq) {
    return (
      <div className="flex size-full flex-col bg-black">
        <header className="ku-app-window-bar">
          <div className="flex min-w-0 flex-1 items-center gap-2 text-sm font-semibold">
            <Monitor className="size-4 shrink-0" aria-hidden="true" />
            <span className="truncate" title={standaloneReq.title ?? standaloneReq.package_name}>
              {standaloneReq.title ?? standaloneReq.package_name}
            </span>
          </div>
          <div className="flex flex-wrap items-center gap-1">
            {activeHost && (
              <>
                <Button type="button" size="sm" variant="ghost"
                  onClick={() => void remoteApi.sendRemoteNav(activeHost.host_id, "back")}
                >
                  <ArrowLeft />{t("stage.navBack")}
                </Button>
                <Button type="button" size="sm" variant="ghost"
                  onClick={() => void remoteApi.sendRemoteNav(activeHost.host_id, "home")}
                >
                  <House />{t("stage.navHome")}
                </Button>
              </>
            )}
            <Button type="button" size="sm" variant="outline"
              onClick={() => {
                if (isDedicatedStandaloneWindow) {
                  void remoteApi.showMainAppWindow("devices").catch(() => {});
                } else {
                  setStandaloneReq(null);
                }
              }}
            >
              <PanelsTopLeft />{t("stage.openManagerBtn")}
            </Button>
          </div>
        </header>
        <div className="relative flex min-h-0 flex-1 items-center justify-center overflow-hidden">
          {!standaloneBooting && !activeHost && (
            <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-2 bg-background p-5 text-center text-sm text-muted-foreground" role="status">
              <MonitorOff aria-hidden="true" className="mb-2 size-7" />
              <strong className="text-base font-semibold text-foreground">{t("desk.launchInactive")}</strong>
              {t("desk.launchInactiveHint")}
            </div>
          )}
          {standaloneBooting ? (
            <div role="status" className="flex size-full flex-col items-center justify-center gap-3 bg-background p-5 text-center text-sm text-muted-foreground">
              <LoaderCircle className="size-6 motion-safe:animate-spin" aria-hidden="true" />
              <span className="max-w-full break-words">{t("stage.standaloneBooting", { pkg: standaloneReq.package_name })}</span>
            </div>
          ) : (
            <canvas
              key={canvasRemountKey}
              ref={canvasRef}
              onPointerDown={(e) => handleCanvasPointer("down", e)}
              onPointerMove={(e) => handleCanvasPointer("move", e)}
              onPointerUp={(e) => handleCanvasPointer("up", e)}
              onPointerCancel={(e) => handleCanvasPointer("up", e)}
              style={{
                maxWidth: "100%",
                maxHeight: "100%",
                aspectRatio: `${streamStats.w || activeTarget?.resolution[0] || 9} / ${streamStats.h || activeTarget?.resolution[1] || 16}`,
                objectFit: "contain",
                touchAction: "none",
              }}
            />
          )}
        </div>
        {sharedModals}
      </div>
    );
  }

  if (windowView.kind === "crash") {
    return <CrashReportDialog standalone t={t} />;
  }

  if (windowView.kind === "host-guard") {
    return <HostGuardFloatingWindow t={t} />;
  }

  if (windowView.kind === "settings") {
    return (
      <div
        className={`kr-shell${isMobileUi ? " kr-is-mobile" : ""}`}
        style={{ display: "flex", flexDirection: "column" }}
      >
        {renderSettingsView()}
        {sharedModals}
      </div>
    );
  }

  if (windowView.kind === "vm") {
    return (
      <div
        className={`kr-shell${isMobileUi ? " kr-is-mobile" : ""} kr-mobile-immersive-stage`}
        style={{ display: "flex", flexDirection: "column" }}
      >
        {renderStageView(true)}
        {sharedModals}
      </div>
    );
  }

  const isImmersiveMobileStage = Boolean(
    activeSection === "stage" &&
      ((activeHost != null && activeTarget != null) || pendingStageConnect != null)
  );

  const renderTransferTools = () => (
    <TransferToolsView
      t={t}
      mode={
        activeSection === "apps"
          ? "apps-only"
          : isMobileClient()
          ? "files-only"
          : "all"
      }
      hosts={hosts}
      cloudNodes={cloudNodes}
      activeHost={activeHost}
      activeTarget={activeTarget}
      onSelectTransferTarget={(hostId, targetId) => {
        setSelectedHostId(hostId);
        setSelectedTargetId(targetId);
      }}
      onConnectCloudHostForTransfer={(node, targetId) =>
        handleConnectCloudMesh(node, targetId, "transfer")
      }
      onReconnectHost={async (hostId) => {
        const matchedNode = cloudNodes.find((n) => n.device_id === hostId);
        if (matchedNode) {
          try {
            await remoteApi.smartConnectMeshNode(
              matchedNode,
              pinInput,
              effectiveSelfHostedRelayId,
              selectedOfficialNodeId || null
            );
            await refreshHosts();
            return true;
          } catch (err) {
            const fb = parseFallbackConsentError(err);
            if (fb) {
              setFallbackConsentPrompt({
                relayName: fb.relayName,
                detail: fb.detail,
                targetLabel: matchedNode.display_name,
                onApproveOnce: () => {
                  void remoteApi
                    .smartConnectMeshNode(
                      matchedNode,
                      pinInput,
                      effectiveSelfHostedRelayId,
                      selectedOfficialNodeId || null,
                      false,
                      false,
                      true
                    )
                    .then(() => refreshHosts())
                    .catch((retryErr) => showToast(localizeRemoteError(retryErr, t)));
                },
              });
            }
            return false;
          }
        }
        const existing = hosts.find((h) => h.host_id === hostId);
        if (existing?.addr && !existing.addr.startsWith("ws")) {
          try {
            await remoteApi.connectRemoteHost(existing.addr, pinInput || null);
            await refreshHosts();
            return true;
          } catch {
            return false;
          }
        }
        return false;
      }}
      apps={apps}
      loadingApps={loadingApps}
      apkPathInput={apkPathInput}
      setApkPathInput={setApkPathInput}
      apkPreview={apkPreview}
      installingApk={installingApk}
      apkFileInputRef={apkFileInputRef}
      genericFileInputRef={genericFileInputRef}
      genericFilePath={genericFilePath}
      setGenericFilePath={setGenericFilePath}
      sendingFile={sendingFile}
      presets={presets}
      activeKeymap={activeKeymap}
      onGoDevices={() => setActiveSection("devices")}
      onLoadApps={() => void handleLoadApps()}
      onLaunchApp={(app) => {
        if (!activeHost || !activeTarget) return;
        void remoteApi.launchRemoteApp(
          activeHost.host_id,
          activeTarget.id,
          app.package_name,
          true,
          app.recommended_orientation
        );
        handleEnterVmControl(activeHost.host_id, activeTarget);
      }}
      onPinShortcut={(app) => void handlePinShortcut(app)}
      onDownloadWebClip={(app) => void handleDownloadIosWebClip(app)}
      onPickApkFile={(file) => {
        void remoteApi
          .stageLocalPackageFile(file)
          .then(async (staged) => {
            setApkPathInput(staged);
            setApkPreview(await remoteApi.inspectLocalPackage(staged));
          })
          .catch((err) => showToast(String(err)));
      }}
      onPickGenericFile={(file) => {
        void remoteApi
          .stageLocalPackageFile(file)
          .then((staged) => setGenericFilePath(staged))
          .catch((err) => showToast(String(err)));
      }}
      onInspectApk={() => void handleInspectApk()}
      onInstallApk={() => void handleInstallApk()}
      onSendGenericFile={() => void handleSendGenericFile()}
      onTogglePreset={(p) => {
        const isOn = activeKeymap?.package_name === `com.kukuvm.preset.${p.id}`;
        if (isOn) {
          setActiveKeymap(null);
          return;
        }
        void remoteApi
          .getBuiltinKeymapProfile(p.id, `com.kukuvm.preset.${p.id}`)
          .then((prof) => {
            setActiveKeymap(prof);
            showToast(t("drawer.keymapActivated", { name: p.name }));
          })
          .catch((e) => showToast(String(e)));
      }}
      onDisableKeymap={() => setActiveKeymap(null)}
      onShowToast={showToast}
    />
  );

  const renderTerminalView = () => {
    const termHost = selectedHostObj ?? activeHost;
    const termTarget = selectedTargetObj ?? activeTarget ?? termHost?.targets[0] ?? null;
    if (!termHost || !termTarget) {
      if (pendingStageConnect) {
        return (
          <div
            className="kr-card"
            style={{
              margin: 16,
              padding: 24,
              display: "flex",
              flexDirection: "column",
              alignItems: "center",
              gap: 12,
              textAlign: "center",
            }}
          >
            <div style={{ fontSize: 15, fontWeight: 700, color: "var(--text-strong)" }}>
              {pendingStageConnect.label}
            </div>
            <div className="kr-stage-progress-track" role="progressbar" aria-label="connecting">
              <div className="kr-stage-progress-fill" />
            </div>
            <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
              {t("stage.fastConnectingHint")}
            </div>
            <Button variant="outline" size="sm"
              type="button"
              className="kr-btn"
              onClick={() => {
                cancelPendingConnect();
                setActiveSection("devices");
              }}
            >
              {t("stage.cancelConnectBtn")}
            </Button>
          </div>
        );
      }
      return (
        <div className="kr-card" style={{ margin: 16 }}>
          {t("terminal.noActiveHost")}
        </div>
      );
    }
    return (
      <RemoteTerminalView
        t={t}
        isMobile={isMobileUi}
        host={termHost}
        target={termTarget}
        onBack={() => setActiveSection("devices")}
        onSwitchToDesktopStage={() =>
          handleEnterVmControl(termHost.host_id, termTarget, false)
        }
        onOpenFileTransfer={() => {
          setSelectedHostId(termHost.host_id);
          setSelectedTargetId(termTarget.id);
          setActiveSection("transfer");
        }}
        onOpenPortMapping={(prefill) =>
          handleOpenPortMapping(termHost.host_id, {
            deviceId: termHost.host_id,
            targetPort: prefill?.targetPort,
            name: prefill?.name,
          })
        }
        portMappingActiveCount={portMappingActiveCountByDevice[termHost.host_id] ?? 0}
        onShowToast={showToast}
      />
    );
  };

  const triggerConnectAssistInput = (partnerIdOrAddr: string, verifyCode: string) => {
    const cleaned = partnerIdOrAddr.trim();
    if (!cleaned) return;
    const digitsOnly = cleaned.replace(/\s+/g, "");
    if (/^\d{6,12}$/.test(digitsOnly) && !cleaned.includes(".") && !cleaned.includes(":")) {
      triggerHapticSafe("light");
      const mySeq = ++connectSeqRef.current;
      setConnecting(true);
      setPendingStageConnect({
        seq: mySeq,
        label: `ID ${digitsOnly}`,
        dest: "window",
      });
      if (isNativeMobilePlatform()) {
        setSelectedHostId(null);
        setSelectedTargetId(null);
        setActiveSection("stage");
      }
      void remoteApi
        .connectPrivateCloudPeerId(digitsOnly, verifyCode || null)
        .then((view) => {
          if (mySeq !== connectSeqRef.current) return;
          setPendingStageConnect(null);
          return activateConnectedHost(view, undefined, "window");
        })
        .catch((e) => {
          if (mySeq !== connectSeqRef.current) return;
          setPendingStageConnect(null);
          if (isNativeMobilePlatform()) {
            setActiveSection((cur) => (cur === "stage" ? "devices" : cur));
          }
          if (isPinAuthError(e)) {
            setPinPromptInput("");
            setPinPrompt({
              label: `ID ${digitsOnly}`,
              retryWithPin: (nextPin) => {
                void remoteApi
                  .connectPrivateCloudPeerId(digitsOnly, nextPin)
                  .then((v) => activateConnectedHost(v, undefined, "window"))
                  .catch((err) => showToast(localizeRemoteError(err, t)));
              },
            });
          }
          showToast(localizeRemoteError(e, t));
        })
        .finally(() => {
          if (mySeq === connectSeqRef.current) setConnecting(false);
        });
      return;
    }
    void handleConnect(cleaned, verifyCode || null);
  };

  const renderMobileAssistView = () => {
    const localCodeRaw = privateCloud?.peer_code ?? "";
    const formattedLocalCode = localCodeRaw
      ? localCodeRaw.replace(/(\d{3})(?=\d)/g, "$1 ")
      : "— — —";
    return (
      <section className="kr-dashboard kr-scroll ku-mobile-assist" aria-label={t("mobile.assistPageTitle")}>
        <div className="mx-auto grid w-full max-w-lg min-w-0 gap-6 py-2">
          <div className="grid min-w-0 gap-4">
            <h2 className="text-lg font-semibold tracking-tight">{t("desk.start")}</h2>
            <div className="grid min-w-0 gap-2">
              <Label htmlFor="mobile-peer-id">{t("desk.peerId")}</Label>
              <Input id="mobile-peer-id" className="h-11" title={t("proHome.assistPartnerIdLabel")}
                value={assistTargetInput}
                onChange={(e) => setAssistTargetInput(e.target.value)}
                placeholder={t("desk.peerHint")}
              />
            </div>
            <div className="grid min-w-0 gap-2">
              <Label htmlFor="mobile-peer-password">{t("desk.secureEntry")}</Label>
              <Input id="mobile-peer-password" className="h-11" title={t("proHome.assistVerifyCodePlaceholder")}
                type="password"
                value={assistCodeInput}
                onChange={(e) => setAssistCodeInput(e.target.value)}
                placeholder={t("desk.codeHint")}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && assistTargetInput.trim() && !connecting) {
                    triggerConnectAssistInput(assistTargetInput, assistCodeInput);
                  }
                }}
              />
            </div>
            <Button type="button" className="h-11"
              disabled={!assistTargetInput.trim() || connecting}
              onClick={() => triggerConnectAssistInput(assistTargetInput, assistCodeInput)}
            >
              {connecting ? t("hosts.connectingBtn") : t("proHome.assistConnectBtn")}
            </Button>
          </div>
          <div className="grid min-w-0 gap-3 border-t pt-5">
            <h2 className="text-base font-semibold tracking-tight">{t("desk.receive")}</h2>
            {agentHostStatus?.supported && (
              <p className="flex items-center gap-2 text-sm text-muted-foreground" role="status">
                <span className={agentHostStatus.listening ? "size-2 shrink-0 rounded-full bg-emerald-600" : "size-2 shrink-0 rounded-full bg-muted-foreground/50"} />
                {t(agentHostStatus.listening ? "desk.allowState" : "desk.pauseState")}
              </p>
            )}
            <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl bg-muted/60 p-3">
              <div className="min-w-0">
                <p className="text-xs text-muted-foreground">{t("proHome.assistLocalIdLabel")}</p>
                <p className="mt-1 text-xl font-semibold tracking-wide tabular-nums">{formattedLocalCode}</p>
              </div>
              <Button type="button" variant="outline" className="h-10"
                onClick={() => {
                  const codeTxt = agentHostStatus?.dynamic_token
                    ? ` | ${t("proHome.assistDynCodeLabel")}: ${agentHostStatus.dynamic_token}`
                    : "";
                  const shareTxt = `${t("proHome.assistLocalIdLabel")}: ${
                    localCodeRaw || agentHostStatus?.host_name || ""
                  }${codeTxt}`;
                  void navigator.clipboard?.writeText(shareTxt).catch(() => {});
                  showToast(t("proHome.assistCopiedToast"));
                }}
              >
                <Copy />{t("desk.copyInvite")}
              </Button>
              {!localCodeRaw ? (
                <p className="w-full text-xs leading-5 text-muted-foreground">{t("proHome.assistNeedPrivateOrLogin")}</p>
              ) : !account?.signed_in && !privateCloud?.enabled ? (
                <p className="w-full text-xs leading-5 text-muted-foreground">{t("desk.idLanOnlyNotice")}</p>
              ) : null}
            </div>
            {agentHostStatus?.supported && (
              <>
                <div className="flex items-center justify-between gap-3">
                  <div className="min-w-0">
                    <p className="text-xs text-muted-foreground">{t("proHome.assistDynCodeLabel")}</p>
                    <p className="mt-1 break-all text-sm font-medium tabular-nums">
                      {agentHostStatus.dynamic_token
                        ? agentHostStatus.dynamic_token
                        : (agentHostStatus.has_custom_password ?? agentHostStatus.has_static_pin)
                        ? t("proHome.assistStaticPinActive")
                        : "— — — —"}
                    </p>
                    {Boolean(
                      agentHostStatus.dynamic_token &&
                        (agentHostStatus.has_custom_password ?? agentHostStatus.has_static_pin)
                    ) && (
                      <p className="text-xs text-muted-foreground">{t("proHome.assistDualCredentialSub")}</p>
                    )}
                  </div>
                  <Button type="button" variant="outline" className="h-10" onClick={() => openSettings()}>
                    {t("proHome.footerSettings")}
                  </Button>
                </div>
                <Button type="button" variant={agentHostStatus.listening ? "destructive" : "outline"} className="h-11"
                  onClick={() => {
                    if (!agentHostStatus.listening) {
                      setPendingEnableHostAction(() => () => {
                        void remoteApi
                          .resumeAgentHosting()
                          .then((st) => {
                            setAgentHostStatus(st);
                            showToast(t("agentShield.resumedToast"));
                          })
                          .catch((e) => {
                            showToast(String(e));
                            openSettings();
                          });
                      });
                    } else {
                      void remoteApi
                        .stopAllAgentSessions("assist_stop_hosting")
                        .then((st) => {
                          setAgentHostStatus(st);
                          showToast(t("agentShield.stoppedToast"));
                        })
                        .catch((e) => showToast(String(e)));
                    }
                  }}
                >
                  {agentHostStatus.listening
                    ? t("proHome.assistStopAllowBtn")
                    : t("proHome.assistAllowBtn")}
                </Button>
              </>
            )}
            <p className="text-xs leading-5 text-muted-foreground">{t("desk.privacy")}</p>
          </div>
        </div>
      </section>
    );
  };

  const renderScreenWallView = () => (
    <ScreenWallGridView
      t={t}
      config={screenWallConfig}
      onChangeConfig={setScreenWallConfig}
      hosts={hosts}
      cloudNodes={cloudNodes}
      discovered={discovered}
      bookmarks={bookmarks}
      thumbnails={thumbnails}
      onUpdateThumbnail={handleUpdateThumbnail}
      connectingHostIds={effectiveWallConnectingIds}
      selfDeviceIds={selfDeviceIdSet}
      onOpenDedicatedWindow={(hostId, target, viewOnly) =>
        handleEnterVmControl(hostId, target, viewOnly)
      }
      onConnectWallTile={handleConnectWallTile}
      onOpenTerminal={(hostId, targetId) => {
        setSelectedHostId(hostId);
        setSelectedTargetId(targetId);
        setActiveSection("terminal");
      }}
      onOpenTransfer={(hostId, targetId) => {
        setSelectedHostId(hostId);
        setSelectedTargetId(targetId);
        setActiveSection("transfer");
      }}
      onControlTarget={(hostId, targetId, action) => {
        if (action === "start") {
          const foundHost = hosts.find((h) => h.host_id === hostId);
          const found = foundHost?.targets.find((tg) => tg.id === targetId);
          if (foundHost && found) {
            startTargetIfNeeded(foundHost, found);
            return;
          }
        }
        void remoteApi
          .controlRemoteTarget(hostId, targetId, action)
          .then(refreshHosts)
          .catch((e) => {
            showToast(localizeRemoteError(e, t));
            void refreshHosts();
          });
      }}
      onShowToast={showToast}
    />
  );

  if (!isMobileUi) {
    if (activeSection === "stage") {
      return (
        <div
          className="kr-shell"
          style={{ display: "flex", flexDirection: "column" }}
        >
          {renderStageView(false)}
          {sharedModals}
        </div>
      );
    }

    return (
      <div className="kr-shell" data-mac-overlay={macOverlay || undefined}
        style={{ display: "flex", flexDirection: "column" }}>
        <DesktopSplitHome
          t={t}
          language={language}
          theme={theme}
          onToggleTheme={() => setTheme((prev) => (prev === "dark" ? "light" : "dark"))}
          themePrefs={themePrefs}
          deviceMetaMap={deviceMetaMap}
          onSetDeviceRemark={setDeviceRemark}
          onToggleDeviceFavorite={toggleDeviceFavorite}
          onOpenChangelog={() => {
            setAboutInitialCategory(undefined);
            setAboutInitialTab("about");
            setAboutModalOpen(true);
          }}
          announcementsButton={announcementsButton}
          onStartControlWithRecording={(hostId, target) => {
            try {
              window.localStorage.setItem("kuku-remote-next-record", String(Date.now()));
            } catch {
              // ignore
            }
            handleEnterVmControl(hostId, target, false);
          }}
          displayVersion={displayVersion}
          activeSection={activeSection}
          onChangeSection={(sec) => setActiveSection(sec)}
          transferSubView={
            activeSection === "wall"
              ? renderScreenWallView()
              : activeSection === "transfer" || activeSection === "apps"
              ? renderTransferTools()
              : activeSection === "settings"
              ? renderSettingsView()
              : activeSection === "terminal"
              ? renderTerminalView()
              : undefined
          }
          account={account}
          privateCloud={privateCloud}
          effectiveSelfHostedRelayId={effectiveSelfHostedRelayId}
          selectedOfficialNodeId={selectedOfficialNodeId || null}
          terminalHostId={
            activeSection === "terminal"
              ? (selectedHostObj ?? activeHost)?.host_id ?? pendingStageConnect?.hostId ?? null
              : null
          }
          terminalTargetId={
            activeSection === "terminal"
              ? (selectedTargetObj ?? activeTarget)?.id ?? null
              : null
          }
          hosts={hosts}
          cloudNodes={cloudNodes}
          cloudNodesLoading={Boolean(
            account?.signed_in && !cloudNodesLoaded && cloudNodes.length === 0
          )}
          discovered={discovered}
          bookmarks={bookmarks}
          thumbnails={thumbnails}
          agentHostStatus={agentHostStatus}
          desktopPermissions={desktopPermissions}
          onRequestCapturePerm={handleRequestCapturePermAction}
          onOpenA11yWizard={handleOpenA11yWizardAction}
          wallCount={screenWallConfig.items.length}
          wallPinnedItems={screenWallConfig.items}
          searchQuery={searchQuery}
          setSearchQuery={setSearchQuery}
          scanning={scanning}
          connecting={connecting}
          onScanLan={() => void handleScanLan()}
          onRefreshSync={() => {
            void handleScanLan();
            void refreshHosts();
            if (account?.signed_in && account.cloud_url) {
              void remoteApi
                .listCloudMeshNodes()
                .then((nodes) => applyCloudNodeSources({ official: nodes }))
                .catch((e) => showToast(String(e)));
            }
            if (privateCloud?.enabled) {
              void remoteApi
                .listPrivateCloudPeers()
                .then((nodes) => applyCloudNodeSources({ private: nodes }))
                .catch((e) => showToast(String(e)));
            }
          }}
          onOpenAddModal={() => {
            setAddDeviceInitialTab("linux");
            setAddDeviceModalOpen(true);
          }}
          onOpenAuthModal={(mode) => {
            setAuthMode(mode);
            setAccountModalOpen(true);
          }}
          onOpenSettings={(section, opts) => openSettings(section, opts)}
          onOpenFeedback={() => {
            setAboutInitialCategory(undefined);
            setAboutInitialTab("feedback");
            setAboutModalOpen(true);
          }}
          onSaveDeviceName={(deviceName) => {
            void remoteApi
              .setLocalDeviceName(deviceName)
              .then((st) => {
                setAgentHostStatus(st);
                if (account?.signed_in && account.cloud_url) {
                  void remoteApi
                    .listCloudMeshNodes()
                    .then((nodes) => applyCloudNodeSources({ official: nodes }))
                    .catch(() => {});
                }
                showToast(t("kuku.deviceNameSavedToast", { name: st.host_name ?? "" }));
              })
              .catch((e) => showToast(String(e)));
          }}
          onSignOut={() => {
            void remoteApi
              .signOutAccount()
              .then((s) => {
                setAccount(s);
                cloudSyncSeqRef.current += 1;
                setCloudNodesLoaded(false);
                applyCloudNodeSources({ official: [] }, { markLoaded: false });
                setOfficialNodes([]);
                setHosts([]);
                setSelectedHostId(null);
                setSelectedTargetId(null);
                void remoteApi.getAgentHostStatus().then(setAgentHostStatus).catch(() => {});
              })
              .catch((e) => showToast(String(e)));
          }}
          onEnterVmControl={(hostId, target, viewOnly) =>
            handleEnterVmControl(hostId, target, viewOnly)
          }
          onEnterCloudTarget={(node, targetId, dest, viewOnly) =>
            handleConnectCloudMesh(node, targetId, dest, viewOnly)
          }
          onToggleWallPin={handleToggleWallPin}
          onOpenTransferForTarget={(hostId, targetId) => {
            setSelectedHostId(hostId);
            setSelectedTargetId(targetId);
            setActiveSection("transfer");
          }}
          onOpenTerminalForTarget={(hostId, targetId) => {
            setSelectedHostId(hostId);
            setSelectedTargetId(targetId);
            setActiveSection("terminal");
          }}
          onConnectCloudNode={(node, targetId, viewOnly) =>
            handleConnectCloudMesh(node, targetId, "window", viewOnly)
          }
          onConnectAddr={(label, addr, requiresPin, savedPin) => {
            void requiresPin;
            void handleConnect(addr, savedPin || pinInput.trim() || null, label);
          }}
          onConnectAssistInput={(partnerIdOrAddr, verifyCode) =>
            triggerConnectAssistInput(partnerIdOrAddr, verifyCode)
          }
          onControlTarget={(hostId, targetId, action) => {
            if (action === "start") {
              const foundHost = hosts.find((h) => h.host_id === hostId);
              const found = foundHost?.targets.find((tg) => tg.id === targetId);
              if (foundHost && found) {
                startTargetIfNeeded(foundHost, found);
                return;
              }
            }
            void remoteApi
              .controlRemoteTarget(hostId, targetId, action)
              .then(refreshHosts)
              .catch((e) => {
                showToast(String(e));
                void refreshHosts();
              });
          }}
          onRefreshHostTargets={(hostId) => {
            void remoteApi
              .refreshHostTargets(hostId)
              .then((fresh) => {
                applyHostTargetsUpdate(hostId, fresh);
                return refreshHosts();
              })
              .catch((e) => {
                showToast(String(e));
                void refreshHosts();
              });
          }}
          onDisconnectHost={(hostId) => requestDisconnectHostWithConfirm(hostId)}
          onToggleLocalHosting={(enable) => {
            if (enable) {
              setPendingEnableHostAction(() => () => {
                void remoteApi
                  .resumeAgentHosting()
                  .then((st) => {
                    setAgentHostStatus(st);
                    showToast(t("agentShield.resumedToast"));
                  })
                  .catch((e) => {
                    showToast(String(e));
                    openSettings("security");
                  });
              });
            } else {
              void remoteApi
                .stopAllAgentSessions("assist_stop_hosting")
                .then((st) => {
                  setAgentHostStatus(st);
                  showToast(t("agentShield.stoppedToast"));
                })
                .catch((e) => showToast(String(e)));
            }
          }}
          onDisconnectAllControllers={() => {
            void remoteApi
              .disconnectActiveAgentSessions("now_device_disconnect_all")
              .then((st) => {
                setAgentHostStatus(st);
                showToast(t("kuku.guardDisconnectedToast"));
              })
              .catch((e) => showToast(String(e)));
          }}
          onUpdateHostPreferences={(opts) => {
            void remoteApi
              .setAgentHostPreferences(opts)
              .then(setAgentHostStatus)
              .catch((e) => showToast(String(e)));
          }}
          onShowToast={showToast}
          pendingConnect={pendingStageConnect}
          onCancelPendingConnect={cancelPendingConnect}
          onRemoveBookmark={(hostId, addr, label) => {
            void remoteApi
              .removeSavedBookmark(hostId, addr)
              .then((next) => {
                setBookmarks(next);
                showToast(t("hosts.deviceRemovedToast", { name: label }));
              })
              .catch((e) => showToast(String(e)));
          }}
          onRemoveCloudDevice={(deviceId, lanAddrs, displayName) =>
            handleRemoveCloudDevice(deviceId, lanAddrs, displayName, "hosts.deviceRemovedToast")
          }
          localAvatar={localAvatar}
          onOpenAvatarPicker={() => setAvatarPickerOpen(true)}
          hasWirelessSecondDisplayTarget={eligibleSecondDisplayHosts.length > 0}
          onOpenWirelessSecondDisplay={(preferredHostId) =>
            handleOpenWirelessSecondDisplay(preferredHostId)
          }
          onOpenPortMapping={(devId) => handleOpenPortMapping(devId)}
          portMappingActiveCountByDevice={portMappingActiveCountByDevice}
          portMappingTotalActiveCount={portMappingTotalActiveCount}
          onWakeSuccess={handleWolWakeSuccess}
          onReconnectWithRouteMode={(devId, nextMode) =>
            handleReconnectWithRouteMode(devId, nextMode)
          }
        />
        {sharedModals}
      </div>
    );
  }

  return (
    <div
      data-mac-overlay={macOverlay || undefined}
      className={`kr-shell${isMobileUi ? " kr-is-mobile" : ""}${
        isImmersiveMobileStage ? " kr-mobile-immersive-stage" : ""
      }`}
    >
      {/* Main Content Column */}
      <div className="kr-main-col">
        {/* Clean Safe-Area Mobile Header (hidden on native two-level Me tab so Me hub & subbar own top safe-area) */}
        {activeSection !== "settings" && (
        <header className="kr-mobile-header ku-mobile-header" data-tauri-drag-region={macOverlay || undefined}>
          <div style={{ display: "flex", alignItems: "center", gap: 9, minWidth: 0 }}>
            <span aria-label={t("app.brand")} role="img"><KuKuBotLogo size={24} /></span>
            <span style={{ fontSize: 17, fontWeight: 700, color: "var(--text-strong)", whiteSpace: "nowrap" }}>
              {activeSection === "devices" ? t("mobile.tabDevices")
                  : activeSection === "apps" ? t("mobile.tabApps")
                  : activeSection === "assist" ? t("mobile.tabAssist")
                  : activeSection === "transfer" ? t("mobile.tabTools")
                  : t("app.brand")}
            </span>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 2, flexShrink: 0 }}>
            <Button variant="ghost" size="icon"
              type="button"
              className="ku-mobile-action"
              aria-label={theme === "dark" ? t("app.themeLight") : t("app.themeDark")}
              onClick={() => setTheme((prev) => (prev === "dark" ? "light" : "dark"))}
            >
              {theme === "dark" ? <SunIcon size={16} /> : <MoonIcon size={16} />}
            </Button>
            {announcementsButton}
            {eligibleSecondDisplayHosts.length > 0 && (
              <Button variant="ghost" size="icon"
                type="button"
                className="ku-mobile-action"
                aria-label={t("secondDisplay.shortBtn")}
                title={t("secondDisplay.title")}
                onClick={() => handleOpenWirelessSecondDisplay()}
              >
                <WirelessSecondDisplayIcon size={16} />
              </Button>
            )}
            <Button variant="ghost" size="icon"
              type="button"
              className="ku-mobile-action"
              aria-label={t("mobile.qrDirectBtn")}
              title={t("mobile.qrDirectBtn")}
              onClick={() => setQrScannerOpen(true)}
            >
              <ScanConnectIcon size={17} />
            </Button>
            <Button variant="ghost" size="icon"
              type="button"
              className="kr-mobile-avatar-btn"
              aria-label={
                account?.signed_in
                  ? (account.display_name ?? account.email ?? t("mobile.tabMe"))
                  : t("mobile.headerLoginBtn")
              }
              title={
                account?.signed_in
                  ? (account.display_name ?? account.email ?? t("mobile.tabMe"))
                  : t("mobile.headerLoginBtn")
              }
              onClick={() => {
                triggerHapticSafe("light");
                if (account?.signed_in || privateCloud?.enabled) {
                  setAvatarPickerOpen(true);
                } else {
                  setAuthMode("login");
                  setAccountModalOpen(true);
                }
              }}
            >
              <UserAvatar
                avatar={resolveEffectiveAvatar(account, localAvatar)}
                seed={account?.email || account?.device_id || privateCloud?.device_id || "kuku"}
                size={34}
                signedIn={Boolean(account?.signed_in || privateCloud?.enabled)}
                online={Boolean(account?.cloud_online || privateCloud?.enabled)}
                showOnlineDot={Boolean(account?.signed_in || privateCloud?.enabled)}
              />
            </Button>
          </div>
        </header>
        )}

        {((agentHostStatus?.active_controllers?.length ?? 0) > 0 ||
          (agentHostStatus?.pending_approvals?.length ?? 0) > 0 ||
          agentHostStatus?.pending_approval != null) && (
          <InAppHostGuardStrip
            t={t}
            controllers={agentHostStatus?.active_controllers ?? []}
            activePortMappingStreams={agentHostStatus?.active_port_mapping_streams}
            pendingApproval={agentHostStatus?.pending_approval ?? null}
            pendingApprovals={agentHostStatus?.pending_approvals}
            missingMacScreenCapture={missingMacScreenCapture}
            onOpenMacScreenCapture={handleRequestCapturePermAction}
            missingMacAccessibility={missingMacAccessibility}
            onOpenMacAccessibility={handleOpenA11yWizardAction}
            onResolveApproval={(requestId, approved, trustDevice) => {
              void remoteApi
                .resolveManualApproval(requestId, approved, trustDevice)
                .then(setAgentHostStatus)
                .catch((e) => showToast(localizeRemoteError(e, t)));
            }}
            onDisconnectActive={() => {
              void remoteApi
                .disconnectActiveAgentSessions("in_app_guard_disconnect")
                .then((st) => {
                  setAgentHostStatus(st);
                  showToast(t("kuku.guardDisconnectedToast"));
                })
                .catch((e) => showToast(localizeRemoteError(e, t)));
            }}
            onStopHosting={() => {
              void remoteApi
                .stopAllAgentSessions("in_app_guard_pause_host")
                .then((st) => {
                  setAgentHostStatus(st);
                  showToast(t("agentShield.stoppedToast"));
                })
                .catch((e) => showToast(localizeRemoteError(e, t)));
            }}
          />
        )}

        {activeSection === "devices" && (
          <DeviceDashboard
            t={t}
            isMobile={isMobileUi}
            account={account}
            privateCloud={privateCloud}
            hosts={hosts}
            cloudNodes={cloudNodes}
            discovered={discovered}
            bookmarks={bookmarks}
            thumbnails={thumbnails}
            agentHostStatus={agentHostStatus}
            deviceFilter={deviceFilter}
            setDeviceFilter={setDeviceFilter}
            searchQuery={searchQuery}
            setSearchQuery={setSearchQuery}
            collapsedGroups={collapsedGroups}
            toggleGroupCollapse={toggleGroupCollapse}
            scanning={scanning}
            connecting={connecting}
            activeHostId={activeHost?.host_id ?? null}
            activeTargetId={activeTarget?.id ?? null}
            onScanLan={() => void handleScanLan()}
            onRefreshSync={() => {
              void handleScanLan();
              void refreshHosts();
              if (account?.signed_in && account.cloud_url) {
                void remoteApi
                  .listCloudMeshNodes()
                  .then((nodes) => applyCloudNodeSources({ official: nodes }))
                  .catch((e) => showToast(String(e)));
              }
              if (privateCloud?.enabled) {
                void remoteApi
                  .listPrivateCloudPeers()
                  .then((nodes) => applyCloudNodeSources({ private: nodes }))
                  .catch((e) => showToast(String(e)));
              }
            }}
            onOpenAddModal={() => {
              setAddDeviceInitialTab("peer_id");
              setAddDeviceModalOpen(true);
            }}
            onOpenAuthModal={(mode) => {
              setAuthMode(mode);
              setAccountModalOpen(true);
            }}
            onOpenAgentSettings={openSettings}
            onEnterVmControl={(hostId, target, viewOnly) =>
              handleEnterVmControl(hostId, target, viewOnly)
            }
            onEnterCloudTarget={(node, targetId, dest, viewOnly) =>
              handleConnectCloudMesh(node, targetId, dest, viewOnly)
            }
            onSelectConnectedTarget={(h, tg, dest, viewOnly) =>
              handleSelectConnectedTarget(h, tg, dest, viewOnly)
            }
            onConnectCloudNode={(node, targetId, viewOnly) =>
              handleConnectCloudMesh(node, targetId, "window", viewOnly)
            }
            onConnectAddr={(label, addr, requiresPin, savedPin) => {
              void requiresPin;
              void handleConnect(addr, savedPin || pinInput.trim() || null, label);
            }}
            onPromptPasswordConnect={({ label, meshNode, addr }) => {
              setPinPromptInput("");
              if (meshNode) {
                setPinPrompt({
                  label,
                  meshNode,
                  meshTargetId: meshNode.targets[0]?.id,
                  meshDest: "window",
                });
              } else if (addr) {
                setPinPrompt({ label, addr });
              }
            }}
            onControlTarget={(hostId, targetId, action) => {
              if (action === "start") {
                const foundHost = hosts.find((h) => h.host_id === hostId);
                const found = foundHost?.targets.find((tg) => tg.id === targetId);
                if (foundHost && found) {
                  startTargetIfNeeded(foundHost, found);
                  return;
                }
              }
              void remoteApi
                .controlRemoteTarget(hostId, targetId, action)
                .then(refreshHosts)
                .catch((e) => {
                  showToast(String(e));
                  void refreshHosts();
                });
            }}
            onRefreshHostTargets={(hostId) => {
              void remoteApi
                .refreshHostTargets(hostId)
                .then(refreshHosts)
                .catch((e) => {
                  showToast(String(e));
                  void refreshHosts();
                });
            }}
            onDisconnectHost={(hostId) => requestDisconnectHostWithConfirm(hostId)}
            deviceMetaMap={deviceMetaMap}
            onSetDeviceRemark={setDeviceRemark}
            onRemoveCloudDevice={(deviceId, lanAddrs, displayName) =>
              handleRemoveCloudDevice(deviceId, lanAddrs, displayName, "hosts.deviceRemovedToast")
            }
            onRemoveBookmark={(hostId, addr, label) => {
              void remoteApi
                .removeSavedBookmark(hostId, addr)
                .then((next) => {
                  setBookmarks(next);
                  showToast(t("hosts.deviceRemovedToast", { name: label }));
                })
                .catch((e) => showToast(String(e)));
            }}
            onShowToast={showToast}
            hasWirelessSecondDisplayTarget={eligibleSecondDisplayHosts.length > 0}
            onOpenWirelessSecondDisplay={(preferredHostId) =>
              handleOpenWirelessSecondDisplay(preferredHostId)
            }
            onOpenPortMapping={(devId) => handleOpenPortMapping(devId)}
            portMappingActiveCountByDevice={portMappingActiveCountByDevice}
            portMappingTotalActiveCount={portMappingTotalActiveCount}
          />
        )}

        {activeSection === "stage" && renderStageView(false)}

        {activeSection === "terminal" && renderTerminalView()}

        {activeSection === "assist" && renderMobileAssistView()}

        {(activeSection === "transfer" || activeSection === "apps") && renderTransferTools()}

        {activeSection === "settings" && renderSettingsView()}

        {/* Floating In-App Mini-Window (小窗模式 PiP) when browsing other tabs */}
        {miniPipOpen && activeSection !== "stage" && activeHost && activeTarget && (
          <div className="kr-mini-pip">
            <div
              style={{
                position: "absolute",
                top: 0,
                left: 0,
                right: 0,
                padding: "4px 6px",
                background: "linear-gradient(180deg, rgba(0,0,0,0.72), transparent)",
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                zIndex: 3,
                fontSize: 10.5,
                color: "#fff",
              }}
            >
              <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", maxWidth: 120 }}>
                {activeHost.host_name}
              </span>
              <div style={{ display: "flex", gap: 4 }}>
                <Button variant="ghost" size="sm"
                  type="button"
                  style={{
                    border: "none",
                    background: "rgba(99,102,241,0.75)",
                    color: "#fff",
                    borderRadius: 5,
                    padding: "1px 6px",
                    fontSize: 10,
                    cursor: "pointer",
                  }}
                  onClick={() => {
                    setMiniPipOpen(false);
                    setActiveSection("stage");
                  }}
                >
                  {t("kuku.pipExpand")}
                </Button>
                <Button variant="ghost" size="sm"
                  type="button"
                  style={{
                    border: "none",
                    background: "rgba(255,255,255,0.22)",
                    color: "#fff",
                    borderRadius: 5,
                    padding: "1px 5px",
                    fontSize: 10,
                    cursor: "pointer",
                  }}
                  onClick={() => {
                    setMiniPipOpen(false);
                    if (!stageShortcutPrefsRef.current.keepConnectionOnStageExit && activeHost) {
                      disconnectHostCleanly(activeHost.host_id);
                    }
                  }}
                >
                  ✕
                </Button>
              </div>
            </div>
            <canvas
              key={canvasRemountKey}
              ref={canvasRef}
              onClick={() => {
                setMiniPipOpen(false);
                setActiveSection("stage");
              }}
              style={{
                width: "100%",
                height: "100%",
                objectFit: "contain",
                display: "block",
                cursor: "pointer",
              }}
            />
          </div>
        )}

        {/* Mobile 5-Slot Bottom Tab Bar: 设备 | 应用 | 扫网连 | 文件 | 我的 (`多控` replaced by `应用`) */}
        <nav className="kr-mobile-tabs ku-mobile-tabs" aria-label={t("desk.mobileHeading")}>
          <Button variant="ghost" size="sm"
            type="button"
            data-page="devices"
            aria-current={activeSection === "devices" ? "page" : undefined}
            className={`kr-mobile-tab-btn ${activeSection === "devices" ? "active" : ""}`}
            onClick={() => setActiveSection("devices")}
          >
            <MonitorIcon size={19} />
            <span>{t("mobile.tabDevices")}</span>
          </Button>
          <Button variant="ghost" size="sm"
            type="button"
            data-page="apps"
            aria-current={activeSection === "apps" ? "page" : undefined}
            className={`kr-mobile-tab-btn ${activeSection === "apps" ? "active" : ""}`}
            onClick={() => setActiveSection("apps")}
          >
            <AppsLauncherIcon size={19} />
            <span>{t("mobile.tabApps")}</span>
            {hosts.length > 0 && (
              <span
                style={{
                  position: "absolute",
                  top: 6,
                  right: "24%",
                  width: 6,
                  height: 6,
                  borderRadius: 999,
                  background: "var(--online)",
                }}
              />
            )}
          </Button>
          <Button variant="ghost" size="sm"
            type="button"
            data-page="assist"
            aria-current={activeSection === "assist" ? "page" : undefined}
            className={`kr-fab-wrap ${activeSection === "assist" ? "active" : ""}`}
            onClick={() => setActiveSection("assist")}
          >
            <span className="kr-fab-circle">
              <RemoteAssistPlusIcon size={21} />
            </span>
            <span>{t("mobile.tabAssist")}</span>
          </Button>
          <Button variant="ghost" size="sm"
            type="button"
            data-page="transfer"
            aria-current={activeSection === "transfer" ? "page" : undefined}
            className={`kr-mobile-tab-btn ${activeSection === "transfer" ? "active" : ""}`}
            onClick={() => setActiveSection("transfer")}
          >
            <FolderTransferIcon size={19} />
            <span>{t("mobile.tabTools")}</span>
          </Button>
          <Button variant="ghost" size="sm"
            type="button"
            data-page="settings"
            aria-current={activeSection === "settings" ? "page" : undefined}
            className={`kr-mobile-tab-btn ${activeSection === "settings" ? "active" : ""}`}
            onClick={() => {
              if (activeSection === "settings") {
                settingsResetRootRef.current?.();
              } else {
                openSettings();
              }
            }}
          >
            <UserAvatarIcon size={19} />
            <span>{t("mobile.tabMe")}</span>
          </Button>
        </nav>
      </div>

      {sharedModals}
      {pendingCrashReport && (
        <CrashReportDialog
          t={t}
          report={pendingCrashReport}
          onResolved={() => setPendingCrashReport(null)}
        />
      )}
    </div>
  );
}
