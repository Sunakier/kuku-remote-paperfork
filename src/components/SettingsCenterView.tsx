import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Slider } from "@/components/ui/slider";
import { ChevronDown, Cloud, EyeOff, Network, Route, type LucideIcon } from "lucide-react";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Switch } from "@/components/ui/switch";
import type { ReactNode } from "react";
import { ArrowLeft, ChevronRight, CircleUser, Copy, Info, MessageSquare, Plus, ScanLine, ShieldCheck, SlidersHorizontal } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Input } from "@/components/ui/input";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
} from "react";
import {
  copyTextSafe,
  emitHostEvent,
  isIosClient,
  isWebControllerRuntime,
  listenHostEvent,
  remoteApi,
  triggerHapticSafe,
} from "../api/remote";
import { MoonIcon, SunIcon } from "./Icons";
import { KrSelect } from "./KrSelect";
import { resolveEffectiveAvatar, UserAvatar } from "./UserAvatar";
import { ThemePaletteControls } from "../theme/ThemePaletteControls";
import { resolveIncomingControllerTransport } from "../utils/lanTransport";
import type { ThemePreferencesV2 } from "../theme/themeEngine";
import {
  OFFICIAL_RELAY_OVERRIDE_ID,
  type AccountSessionView,
  type AgentHostStatusView,
  type BossKeyStatusView,
  type BuildFlavorInfo,
  type ConnectedHostView,
  type ConnectionRouteMode,
  type DesktopPermissionStatus,
  type DirectCipherMode,
  type DynamicNetworkProfile,
  type EntitlementPolicy,
  type MacosPreloginStatus,
  type MeshNodeSummary,
  type NetworkProxyMode,
  type NetworkProxySettingsView,
  type NetworkProxyTestResult,
  type OfficialRelayNodeCert,
  type PrivateCloudStatusView,
  type PublicChangelogEntry,
  type RelayConnectionMode,
  type RelayLinkMode,
  type RelayTransportMode,
  type RemoteMcpGatewayStatus,
  type SecurityAuditRecord,
  type SelfHostedRelayNode,
  type TrustedControllerEntry,
  type UiPreferencesView,
  type WindowsPreloginStatus,
  type VirtualDisplayHostStatus,
} from "../types/remote";
import type { AppLockConfig } from "./MobileAppLockOverlay";
import { AppUpdateCard } from "./UpdateAndAnnouncementCenter";
import { WebLocalStateCard } from "./WebLocalStateCard";
import { HostWolConfigCard } from "./HostWolConfigCard";
import {
  AddSelfHostedRelayModal,
  RelayBundleExportModal,
  RelayBundleImportModal,
  SelfHostedRelayQuickDeployCard,
} from "./SelfHostedRelayDeployModal";
import {
  decodeRelayQuickCodeSync,
  encodeRelayQuickCode,
  isEncryptedRelayBundleCode,
} from "../utils/relayNodeCode";
import {
  computeToggleLockHideTopBarPatch,
  loadStageShortcutPreferences,
  saveStageShortcutPreferences,
  STAGE_PREFS_STORAGE_KEY,
  STAGE_PREFS_SYNC_EVENT,
  type DesktopStageWindowMode,
  type MacWinKeymapMode,
  type MobileStageOrientationMode,
  type SmartClipboardWindowMinutes,
  type StageShortcutPreferences,
  type StageTopBarMode,
} from "../utils/stageViewportPreferences";
import {
  HOST_GUARD_HIDE_PAUSE_BTN_STORAGE_KEY,
  HOST_GUARD_PREFS_EVENT,
  HOST_GUARD_PREFS_LOCAL_EVENT,
  readHideGuardPauseHostBtn,
  writeHideGuardPauseHostBtn,
  type HostGuardPreferencesPayload,
} from "../utils/hostGuardPreferences";

export type SettingsMenuSection =
  | "account"
  | "private_net"
  | "security"
  | "general"
  | "about";

interface SettingsCenterViewProps {
  t: (key: string, params?: Record<string, string | number>) => string;
  isMobile: boolean;
  macOverlay?: boolean;
  announcementsButton: ReactNode;
  initialMenuSection?: SettingsMenuSection;
  initialMenuSeq?: number;
  onCloseSettings?: () => void;
  account: AccountSessionView | null;
  policy: EntitlementPolicy | undefined;
  flavorInfo: BuildFlavorInfo | null;
  privateCloud: PrivateCloudStatusView | null;
  privateNodeInput: string;
  setPrivateNodeInput: (val: string) => void;
  privateKeyInput: string;
  setPrivateKeyInput: (val: string) => void;
  privateBusy: boolean;
  onSavePrivateCloud: () => void;
  onClearPrivateCloud: () => void;
  onCopyPeerId?: (code: string) => void;
  onOpenAddPeerModal?: () => void;
  agentHostStatus: AgentHostStatusView | null;
  desktopPermissions?: DesktopPermissionStatus | null;
  cloudNodes?: MeshNodeSummary[];
  hosts?: ConnectedHostView[];
  onSaveDeviceName?: (deviceName: string | null) => void;
  onRefreshMyDevices?: () => void;
  onRemoteSignOutDevice?: (deviceId: string, lanAddrs: string[], displayName: string) => void;
  agentPinDraft: string;
  setAgentPinDraft: (val: string) => void;
  language: string;
  setLanguage: (code: string) => void;
  locales: Array<{ code: string; nativeName: string }>;
  theme: "dark" | "light";
  setTheme: (next: "dark" | "light") => void;
  themePrefs?: ThemePreferencesV2;
  onChangeThemePrefs?: (next: ThemePreferencesV2) => void;
  officialNodes: OfficialRelayNodeCert[];
  selectedOfficialNodeId: string;
  setSelectedOfficialNodeId: (val: string) => void;
  onRefreshOfficialNodes?: () => void;
  selfHostedNodes: SelfHostedRelayNode[];
  selectedSelfHostedId: string;
  setSelectedSelfHostedId: (val: string) => void;
  appLockConfig: AppLockConfig;
  onOpenAppLockSetup: () => void;
  onLockNow: () => void;
  onOpenQrScanner: () => void;
  onOpenAuthModal: (mode: "qr" | "login" | "register" | "private") => void;
  onOpenAccountManage: () => void;
  onSignOut: () => void;
  onEmergencyStopAgent: () => void;
  onDisconnectActiveAgent?: () => void;
  onResumeAgentHost: () => void;
  onUpdateHostPreferences?: (opts: {
    rememberHostingState?: boolean;
    launchAtLogin?: boolean;
    closeToTray?: boolean;
    silentAutostart?: boolean;
    lanOnlyMode?: boolean;
    guardBannerMode?: string;
  }) => void;
  onOpenMobileAutostartWizard?: () => void;
  onRequestCapturePerm: () => void;
  onOpenA11yWizard: () => void;
  onOpenRestrictedSettings: () => void;
  onOpenHarmonyPureMode?: () => void;
  onRequestWindowsFirewall?: () => void;
  onRequestWindowsAdmin?: () => void;
  onSaveAgentPin: (pin: string | null) => void;
  onUpdateSecurityOptions: (opts: {
    dynamicTokenEnabled?: boolean;
    manualApprovalEnabled?: boolean;
    requireVerifyForSameAccount?: boolean;
  }) => void;
  onUpdateTerminalAndMcpOptions?: (opts: {
    allowRemoteTerminal?: boolean;
    allowGuestPowerControl?: boolean;
    mcpAllowed?: boolean;
    mcpAllowTerminalExec?: boolean;
    mcpAllowFileRead?: boolean;
    mcpAllowFileWrite?: boolean;
    mcpAllowScreenCapture?: boolean;
    mcpAllowGuiInput?: boolean;
  }) => void;
  onUpdatePortMappingOptions?: (opts: {
    allowPortMapping?: boolean;
    portMappingScope?: string;
  }) => Promise<void> | void;
  onRotateDynamicToken: () => void;
  onCopyDynamicToken: (token: string) => void;
  onRefreshAgentStatus: () => void;
  onRemoveSelfHostedRelay: (id: string) => void;
  onUpdateSelfHostedRelayLinkMode?: (id: string, linkMode: RelayLinkMode) => void;
  onUpdateSelfHostedRelay?: (params: {
    id: string;
    name?: string;
    wsUrl?: string;
    accessToken?: string | null;
    clearAccessToken?: boolean;
    serverPubkeyHex?: string | null;
    connectionMode?: RelayConnectionMode;
    linkMode?: RelayLinkMode;
  }) => Promise<void> | void;
  onAddSelfHostedRelay?: (params: {
    name: string;
    wsUrl: string;
    accessToken: string;
    serverPubkeyHex: string;
    linkMode: RelayLinkMode;
    connectionMode: RelayConnectionMode;
  }) => Promise<SelfHostedRelayNode | void>;
  onImportRelayBundleCode?: (
    code: string,
    passphrase?: string | null
  ) => Promise<SelfHostedRelayNode[]>;
  onExportRelayBundleCode?: (
    ids: string[],
    passphrase?: string | null
  ) => Promise<string>;
  relaySyncEnabled?: boolean;
  relaySyncIncludeKeys?: boolean;
  hasRelaySyncPassphrase?: boolean;
  cloudE2eeNeedsUnlock?: boolean;
  hasCloudRelaySyncEnvelope?: boolean;
  onUpdateRelaySyncSettings?: (opts: {
    enabled?: boolean;
    includeKeys?: boolean;
    passphrase?: string | null;
    wipeCloudCopy?: boolean;
  }) => Promise<void> | void;
  onUnlockCloudRelaySync?: (passphrase: string) => Promise<boolean>;
  onShowToast?: (msg: string) => void;
  onOpenAddModal: () => void;
  onOpenAboutFeedback?: (tab: "about" | "feedback" | "history") => void;
  settingsBackHandlerRef?: React.MutableRefObject<(() => boolean) | null>;
  settingsResetRootRef?: React.MutableRefObject<(() => void) | null>;
  localAvatar?: string;
  onOpenAvatarPicker?: () => void;
}

function formatTokenCountdown(expiresAtMs?: number): string {
  if (!expiresAtMs) return "05:00";
  const sec = Math.max(0, Math.ceil((expiresAtMs - Date.now()) / 1000));
  const m = Math.floor(sec / 60);
  const s = sec % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

function formatDynamicTokenDisplay(raw: string): string {
  const clean = raw.trim();
  if (clean.length === 6) {
    return `${clean.slice(0, 3)} ${clean.slice(3)}`;
  }
  if (clean.length === 8) {
    return `${clean.slice(0, 4)}-${clean.slice(4)}`;
  }
  return clean;
}

let bossKeyRecordingActive = false;

export function isBossKeyRecordingActive(): boolean {
  return bossKeyRecordingActive;
}

function isMobileClientPlatform(flavorInfo?: BuildFlavorInfo | null): boolean {
  if (
    flavorInfo?.os_platform === "macos" ||
    flavorInfo?.os_platform === "windows" ||
    flavorInfo?.os_platform === "linux"
  ) {
    return false;
  }
  if (
    flavorInfo?.os_platform === "android" ||
    flavorInfo?.os_platform === "ios" ||
    flavorInfo?.os_platform === "harmonyos"
  ) {
    return true;
  }
  if (typeof window === "undefined") return false;
  return (
    isIosClient() ||
    /android|iphone|ipad|openharmony.*(phone|tablet)|harmonyos.*mobile/i.test(
      navigator.userAgent
    )
  );
}

function SettingsDisclosure({ icon: Icon, title, hint, children, defaultOpen }: {
  icon: LucideIcon;
  title: string;
  hint: string;
  children: ReactNode;
  defaultOpen?: boolean;
}) {
  const [open, setOpen] = useState(Boolean(defaultOpen));
  const userToggledRef = useRef(false);
  const prevDefaultOpenRef = useRef(Boolean(defaultOpen));

  useEffect(() => {
    const nextDefault = Boolean(defaultOpen);
    if (!prevDefaultOpenRef.current && nextDefault && !userToggledRef.current) {
      setOpen(true);
    }
    prevDefaultOpenRef.current = nextDefault;
  }, [defaultOpen]);

  return <Collapsible open={open} onOpenChange={(next) => {
    userToggledRef.current = true;
    setOpen(next);
  }} className="rounded-xl border border-border">
    <CollapsibleTrigger asChild>
      <Button type="button" variant="ghost" className="group h-auto w-full justify-start gap-4 rounded-xl px-5 py-5 text-left whitespace-normal">
        <Icon className="size-5 text-muted-foreground" />
        <span className="grid min-w-0 flex-1 gap-1">
          <span className="text-sm font-semibold">{title}</span>
          <span className="text-[13px] font-normal text-muted-foreground">{hint}</span>
        </span>
        <ChevronDown className="text-muted-foreground group-data-[state=open]:rotate-180" />
      </Button>
    </CollapsibleTrigger>
    <CollapsibleContent forceMount className="border-t border-border data-[state=closed]:hidden">
      {children}
    </CollapsibleContent>
  </Collapsible>;
}

export function SettingsCenterView(props: SettingsCenterViewProps) {
  const {
    t,
    isMobile,
    initialMenuSection = "general",
    initialMenuSeq = 0,
    onCloseSettings,
    account,
    flavorInfo,
    privateCloud,
    privateNodeInput,
    setPrivateNodeInput,
    privateKeyInput,
    setPrivateKeyInput,
    privateBusy,
    onSavePrivateCloud,
    onClearPrivateCloud,
    onCopyPeerId,
    onOpenAddPeerModal,
    agentHostStatus,
    desktopPermissions,
    cloudNodes = [],
    hosts = [],
    onSaveDeviceName,
    onRefreshMyDevices,
    onRemoteSignOutDevice,
    agentPinDraft,
    setAgentPinDraft,
    language,
    setLanguage,
    locales,
    theme,
    setTheme,
    officialNodes,
    selectedOfficialNodeId,
    setSelectedOfficialNodeId,
    onRefreshOfficialNodes,
    selfHostedNodes,
    selectedSelfHostedId,
    setSelectedSelfHostedId,
    appLockConfig,
    onOpenAppLockSetup,
    onLockNow,
    onOpenQrScanner,
    onOpenAuthModal,
    onOpenAccountManage,
    onSignOut,
    onEmergencyStopAgent,
    onDisconnectActiveAgent,
    onResumeAgentHost,
    onUpdateHostPreferences,
    onOpenMobileAutostartWizard,
    onRequestCapturePerm,
    onOpenA11yWizard,
    onOpenRestrictedSettings,
    onOpenHarmonyPureMode,
    onRequestWindowsFirewall,
    onRequestWindowsAdmin,
    onSaveAgentPin,
    onUpdateSecurityOptions,
    onRotateDynamicToken,
    onCopyDynamicToken,
    onRefreshAgentStatus,
    onRemoveSelfHostedRelay,
    onUpdateSelfHostedRelayLinkMode,
    onUpdateSelfHostedRelay,
    onAddSelfHostedRelay,
    onImportRelayBundleCode,
    onExportRelayBundleCode,
    relaySyncEnabled = false,
    relaySyncIncludeKeys = false,
    hasRelaySyncPassphrase = false,
    cloudE2eeNeedsUnlock = false,
    hasCloudRelaySyncEnvelope = false,
    onUpdateRelaySyncSettings,
    onUnlockCloudRelaySync,
    onShowToast,
    onOpenAddModal,
    onOpenAboutFeedback,
    settingsBackHandlerRef,
    settingsResetRootRef,
    localAvatar = "",
    onOpenAvatarPicker,
  } = props;

  const [activeMenu, setActiveMenu] = useState<SettingsMenuSection>(initialMenuSection);
  const [addSelfHostedModalOpen, setAddSelfHostedModalOpen] = useState(false);
  const [importRelayModalOpen, setImportRelayModalOpen] = useState(false);
  const [exportRelayModalOpen, setExportRelayModalOpen] = useState(false);
  const [exportSelectedNodeIds, setExportSelectedNodeIds] = useState<string[] | null>(null);
  const [editingKeyNodeId, setEditingKeyNodeId] = useState<string | null>(null);
  const [editingKeyDraft, setEditingKeyDraft] = useState<string>("");
  const [syncPassphraseDraft, setSyncPassphraseDraft] = useState<string>("");
  const [unlockPassphraseDraft, setUnlockPassphraseDraft] = useState<string>("");
  const [unlockBusy, setUnlockBusy] = useState<boolean>(false);
  const [hideGuardPauseHostBtn, setHideGuardPauseHostBtn] = useState<boolean>(() =>
    readHideGuardPauseHostBtn()
  );
  const [mobileSubpage, setMobileSubpage] = useState<SettingsMenuSection | null>(() =>
    isMobile && props.initialMenuSection ? props.initialMenuSection : null
  );
  const edgeSwipeStartRef = useRef<{ x: number; y: number } | null>(null);

  useEffect(() => {
    const syncPref = () => {
      setHideGuardPauseHostBtn(readHideGuardPauseHostBtn());
    };
    const onStorage = (ev: StorageEvent) => {
      if (!ev.key || ev.key === HOST_GUARD_HIDE_PAUSE_BTN_STORAGE_KEY) {
        syncPref();
      }
    };
    const onLocal = (ev: Event) => {
      const detail = (ev as CustomEvent<HostGuardPreferencesPayload>).detail;
      if (typeof detail?.hidePauseHostBtn === "boolean") {
        setHideGuardPauseHostBtn(detail.hidePauseHostBtn);
      } else {
        syncPref();
      }
    };
    window.addEventListener("storage", onStorage);
    window.addEventListener(HOST_GUARD_PREFS_LOCAL_EVENT, onLocal);
    let unlistenTauri: (() => void) | undefined;
    void listenHostEvent<HostGuardPreferencesPayload>(HOST_GUARD_PREFS_EVENT, (ev) => {
      if (typeof ev.payload?.hidePauseHostBtn === "boolean") {
        setHideGuardPauseHostBtn(ev.payload.hidePauseHostBtn);
      } else {
        syncPref();
      }
    }).then((fn) => {
      unlistenTauri = fn;
    });
    return () => {
      window.removeEventListener("storage", onStorage);
      window.removeEventListener(HOST_GUARD_PREFS_LOCAL_EVENT, onLocal);
      unlistenTauri?.();
    };
  }, []);

  const handleToggleHideGuardPauseHostBtn = (nextHide: boolean) => {
    setHideGuardPauseHostBtn(nextHide);
    writeHideGuardPauseHostBtn(nextHide);
    void emitHostEvent<HostGuardPreferencesPayload>(HOST_GUARD_PREFS_EVENT, {
      hidePauseHostBtn: nextHide,
    }).catch(() => {});
  };

  useEffect(() => {
    setActiveMenu(initialMenuSection);
    setMobileSubpage(isMobile ? props.initialMenuSection ?? null : null);
  }, [initialMenuSection, initialMenuSeq, isMobile, props.initialMenuSection]);

  useEffect(() => {
    if (isMobile || !onCloseSettings) return;
    const handleKeyDown = (ev: KeyboardEvent) => {
      if (ev.key !== "Escape" || ev.defaultPrevented) return;
      if (addSelfHostedModalOpen || importRelayModalOpen || exportRelayModalOpen) return;
      if (
        document.querySelector(
          '.kr-modal-backdrop, .kr-pro-popover, .kr-pro-dropdown, .kr-kuku-sheet, [role="dialog"], [aria-modal="true"]'
        )
      ) {
        return;
      }
      const active = document.activeElement as HTMLElement | null;
      if (active) {
        const tag = active.tagName;
        if (
          tag === "INPUT" ||
          tag === "TEXTAREA" ||
          tag === "SELECT" ||
          active.isContentEditable ||
          active.closest("[contenteditable]") !== null
        ) {
          return;
        }
      }
      ev.preventDefault();
      onCloseSettings();
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [
    isMobile,
    onCloseSettings,
    addSelfHostedModalOpen,
    importRelayModalOpen,
    exportRelayModalOpen,
  ]);

  const mobileHubRef = useRef<HTMLElement>(null);
  const mobileBackRef = useRef<HTMLButtonElement>(null);
  const lastMobilePage = useRef<SettingsMenuSection | null>(null);
  useEffect(() => {
    if (!isMobile) {
      lastMobilePage.current = null;
      return;
    }
    if (mobileSubpage) {
      // Remember the displayed page for both menu taps and direct navigation.
      lastMobilePage.current = mobileSubpage;
      mobileBackRef.current?.focus({ preventScroll: true });
    } else if (lastMobilePage.current) {
      mobileHubRef.current?.querySelector<HTMLButtonElement>(
        '[data-mobile-setting="' + lastMobilePage.current + '"]'
      )?.focus();
      lastMobilePage.current = null;
    }
  }, [isMobile, mobileSubpage]);

  const openMobileSubpage = (sec: SettingsMenuSection) => {
    triggerHapticSafe("light");
    setActiveMenu(sec);
    setMobileSubpage(sec);
  };

  useEffect(() => {
    if (!settingsBackHandlerRef) return;
    if (isMobile && mobileSubpage !== null) {
      settingsBackHandlerRef.current = () => {
        triggerHapticSafe("light");
        setMobileSubpage(null);
        return true;
      };
    } else {
      settingsBackHandlerRef.current = null;
    }
    return () => {
      if (settingsBackHandlerRef) settingsBackHandlerRef.current = null;
    };
  }, [isMobile, mobileSubpage, settingsBackHandlerRef]);

  useEffect(() => {
    if (!settingsResetRootRef) return;
    settingsResetRootRef.current = () => {
      setMobileSubpage(null);
    };
    return () => {
      if (settingsResetRootRef) settingsResetRootRef.current = null;
    };
  }, [settingsResetRootRef]);

  const selfDeviceId =
    agentHostStatus?.host_id || account?.device_id || privateCloud?.device_id || "";
  const [deviceNameDraft, setDeviceNameDraft] = useState<string>(
    agentHostStatus?.host_name ?? ""
  );
  const [confirmSignOutDeviceId, setConfirmSignOutDeviceId] = useState<string | null>(null);
  const [dynNetProfile, setDynNetProfile] = useState<DynamicNetworkProfile | null>(null);
  const [syncingNetProfile, setSyncingNetProfile] = useState(false);
  const [preferOfficialRelayOnly, setPreferOfficialRelayOnly] = useState(false);
  const [connectionRouteMode, setConnectionRouteMode] = useState<ConnectionRouteMode>("p2p_first");
  const [relayTransportMode, setRelayTransportMode] = useState<RelayTransportMode>("auto");
  const [relayDisableDscp, setRelayDisableDscp] = useState(false);
  const [directEncryptionMode, setDirectEncryptionMode] = useState<DirectCipherMode>("weak");
  const [allowWanP2pUnencrypted, setAllowWanP2pUnencrypted] = useState(false);
  const [hostMinDirectEncryptionMode, setHostMinDirectEncryptionMode] =
    useState<DirectCipherMode>("none");
  const [bossKeyEnabled, setBossKeyEnabled] = useState(false);
  const [bossKeyShortcut, setBossKeyShortcut] = useState("Ctrl+Alt+Q");
  const [bossKeyMuteAudio, setBossKeyMuteAudio] = useState(true);
  const [bossKeyHideTray, setBossKeyHideTray] = useState(false);
  const [bossKeyStatus, setBossKeyStatus] = useState<BossKeyStatusView | null>(null);
  const [bossKeyRecording, setBossKeyRecording] = useState(false);
  const bossKeyRecordingRef = useRef(false);
  const [customP2pPortDraft, setCustomP2pPortDraft] = useState("");
  const [externalWanHostDraft, setExternalWanHostDraft] = useState("");
  const [externalWanPortDraft, setExternalWanPortDraft] = useState("");
  const [enableLocalUpnpDraft, setEnableLocalUpnpDraft] = useState(false);
  const [p2pDirty, setP2pDirty] = useState(false);
  const [p2pSaving, setP2pSaving] = useState(false);
  const [p2pError, setP2pError] = useState<string | null>(null);
  const [p2pSavedNotice, setP2pSavedNotice] = useState(false);
  const [proxyMode, setProxyMode] = useState<NetworkProxyMode>("system");
  const [proxyCustomUrl, setProxyCustomUrl] = useState("");
  const [proxyControlPlaneOnly, setProxyControlPlaneOnly] = useState(true);
  const [proxyBypassHosts, setProxyBypassHosts] = useState("");
  const [detectedSystemProxy, setDetectedSystemProxy] = useState<string | null>(null);
  const [proxyDirty, setProxyDirty] = useState(false);
  const [proxySaving, setProxySaving] = useState(false);
  const [proxyTesting, setProxyTesting] = useState(false);
  const [proxyTestResult, setProxyTestResult] = useState<NetworkProxyTestResult | null>(null);
  const [proxyError, setProxyError] = useState<string | null>(null);
  const [proxySavedNotice, setProxySavedNotice] = useState(false);

  const applyLoadedProxyView = useCallback((view: NetworkProxySettingsView, overwriteDraft: boolean) => {
    setDetectedSystemProxy(view.detectedSystemProxy ?? null);
    if (overwriteDraft) {
      setProxyMode(view.mode ?? "system");
      setProxyCustomUrl(view.customUrl ?? "");
      setProxyControlPlaneOnly(view.controlPlaneOnly !== false);
      setProxyBypassHosts(view.bypassHosts ?? "");
      setProxyDirty(false);
    }
  }, []);

  const refreshNetworkProxySettings = useCallback(
    (overwriteDraft = false) => {
      if (isWebControllerRuntime()) return;
      void remoteApi
        .getNetworkProxySettings()
        .then((view) => {
          if (view) {
            applyLoadedProxyView(view, overwriteDraft);
          }
        })
        .catch(() => {});
    },
    [applyLoadedProxyView]
  );

  useEffect(() => {
    refreshNetworkProxySettings(true);
  }, [refreshNetworkProxySettings]);

  useEffect(() => {
    if (activeMenu === "private_net") {
      refreshNetworkProxySettings(!proxyDirty);
      onRefreshOfficialNodes?.();
    }
  }, [activeMenu, onRefreshOfficialNodes, proxyDirty, refreshNetworkProxySettings]);

  useEffect(() => {
    if (isWebControllerRuntime()) return;
    let active = true;
    let unlisten: (() => void) | null = null;
    void listenHostEvent<NetworkProxySettingsView>("kuku-network-proxy-updated", (ev) => {
      if (!active || !ev?.payload) return;
      applyLoadedProxyView(ev.payload, true);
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
  }, [applyLoadedProxyView]);

  const handleTestNetworkProxy = useCallback(async () => {
    if (isWebControllerRuntime()) return;
    setProxyError(null);
    setProxySavedNotice(false);
    setProxyTesting(true);
    try {
      const res = await remoteApi.testNetworkProxy({
        mode: proxyMode,
        customUrl: proxyCustomUrl.trim(),
        controlPlaneOnly: proxyControlPlaneOnly,
        bypassHosts: proxyBypassHosts.trim(),
      });
      setProxyTestResult(res);
    } catch (err) {
      setProxyTestResult(null);
      setProxyError(err instanceof Error ? err.message : String(err));
    } finally {
      setProxyTesting(false);
    }
  }, [proxyMode, proxyCustomUrl, proxyControlPlaneOnly, proxyBypassHosts]);

  const handleSaveNetworkProxy = useCallback(
    async (overrideMode?: NetworkProxyMode) => {
      if (isWebControllerRuntime()) return;
      const targetMode = overrideMode ?? proxyMode;
      setProxyError(null);
      setProxySavedNotice(false);
      setProxySaving(true);
      try {
        const saved = await remoteApi.setNetworkProxySettings({
          mode: targetMode,
          customUrl: proxyCustomUrl.trim(),
          controlPlaneOnly: proxyControlPlaneOnly,
          bypassHosts: proxyBypassHosts.trim(),
        });
        applyLoadedProxyView(saved, true);
        setProxySavedNotice(true);
        onShowToast?.(
          targetMode === "direct"
            ? t("networkProxy.directAppliedToast")
            : targetMode === "system"
            ? t("networkProxy.systemAppliedToast")
            : t("networkProxy.savedToast")
        );
      } catch (err) {
        setProxyError(err instanceof Error ? err.message : String(err));
      } finally {
        setProxySaving(false);
      }
    },
    [
      proxyMode,
      proxyCustomUrl,
      proxyControlPlaneOnly,
      proxyBypassHosts,
      applyLoadedProxyView,
      onShowToast,
      t,
    ]
  );

  const applyUiPrefsToState = useCallback((prefs?: UiPreferencesView | null) => {
    if (!prefs) return;
    setPreferOfficialRelayOnly(Boolean(prefs.prefer_official_relay_only));
    setConnectionRouteMode(
      prefs.connection_route_mode === "force_relay" ? "force_relay" : "p2p_first"
    );
    setRelayTransportMode(
      prefs.relay_transport_mode === "tcp_ws_only" ? "tcp_ws_only" : "auto"
    );
    setRelayDisableDscp(Boolean(prefs.relay_disable_dscp));
    setDirectEncryptionMode(
      prefs.direct_encryption_mode === "full" || prefs.direct_encryption_mode === "none"
        ? prefs.direct_encryption_mode
        : "weak"
    );
    setAllowWanP2pUnencrypted(Boolean(prefs.allow_wan_p2p_unencrypted));
    setHostMinDirectEncryptionMode(
      prefs.host_min_direct_encryption_mode === "full" ||
        prefs.host_min_direct_encryption_mode === "weak"
        ? prefs.host_min_direct_encryption_mode
        : "none"
    );
    setBossKeyEnabled(Boolean(prefs.boss_key_enabled));
    if (typeof prefs.boss_key_shortcut === "string" && prefs.boss_key_shortcut.trim()) {
      setBossKeyShortcut(prefs.boss_key_shortcut.trim());
    }
    setBossKeyMuteAudio(prefs.boss_key_mute_audio !== false);
    setBossKeyHideTray(Boolean(prefs.boss_key_hide_tray));
  }, []);

  const isNativeMobilePlatform = isMobileClientPlatform(flavorInfo);

  const refreshBossKeyStatus = useCallback(() => {
    if (isNativeMobilePlatform || isWebControllerRuntime()) return;
    void remoteApi
      .getBossKeyStatus()
      .then((st) => {
        if (st) setBossKeyStatus(st);
      })
      .catch(() => {});
  }, [isNativeMobilePlatform]);

  useEffect(() => {
    void remoteApi
      .getUiPreferences()
      .then((prefs) => {
        applyUiPrefsToState(prefs);
      })
      .catch(() => {});
    refreshBossKeyStatus();
  }, [applyUiPrefsToState, refreshBossKeyStatus]);

  useEffect(() => {
    if (activeMenu === "general") {
      refreshBossKeyStatus();
    } else if (bossKeyRecordingRef.current) {
      bossKeyRecordingActive = false;
      bossKeyRecordingRef.current = false;
      setBossKeyRecording(false);
      void remoteApi.setBossKeyRecording(false).catch(() => {});
    }
  }, [activeMenu, refreshBossKeyStatus]);

  useEffect(() => {
    return () => {
      if (bossKeyRecordingRef.current) {
        bossKeyRecordingActive = false;
        bossKeyRecordingRef.current = false;
        void remoteApi.setBossKeyRecording(false).catch(() => {});
      }
    };
  }, []);

  useEffect(() => {
    let active = true;
    let unlistenPrefs: (() => void) | null = null;
    let unlistenBoss: (() => void) | null = null;
    void listenHostEvent<UiPreferencesView>("kuku-ui-preferences-updated", (ev) => {
      if (!active || !ev?.payload) return;
      applyUiPrefsToState(ev.payload);
      refreshBossKeyStatus();
    }).then((fn) => {
      if (!active) fn();
      else unlistenPrefs = fn;
    });
    if (!isNativeMobilePlatform && !isWebControllerRuntime()) {
      void listenHostEvent<{ hidden?: boolean }>("kuku-boss-key-state", () => {
        if (!active) return;
        refreshBossKeyStatus();
      }).then((fn) => {
        if (!active) fn();
        else unlistenBoss = fn;
      });
    }
    return () => {
      active = false;
      unlistenPrefs?.();
      unlistenBoss?.();
    };
  }, [applyUiPrefsToState, isNativeMobilePlatform, refreshBossKeyStatus]);

  useEffect(() => {
    if (p2pDirty || !agentHostStatus) return;
    setCustomP2pPortDraft(
      agentHostStatus.custom_p2p_port && agentHostStatus.custom_p2p_port > 0
        ? String(agentHostStatus.custom_p2p_port)
        : ""
    );
    setExternalWanHostDraft(agentHostStatus.external_wan_host ?? "");
    setExternalWanPortDraft(
      agentHostStatus.external_wan_port && agentHostStatus.external_wan_port > 0
        ? String(agentHostStatus.external_wan_port)
        : ""
    );
    setEnableLocalUpnpDraft(Boolean(agentHostStatus.enable_local_upnp));
  }, [agentHostStatus, p2pDirty]);

  const handleTogglePreferOfficialRelayOnly = useCallback((next: boolean) => {
    setPreferOfficialRelayOnly(next);
    void remoteApi.syncUiPreferences(null, null, next).catch(() => {});
  }, []);

  const handleSaveRouteAndRelayPrefs = useCallback(
    async (patch: {
      connectionRouteMode?: ConnectionRouteMode;
      relayTransportMode?: RelayTransportMode;
      relayDisableDscp?: boolean;
      directEncryptionMode?: DirectCipherMode;
      allowWanP2pUnencrypted?: boolean;
      hostMinDirectEncryptionMode?: DirectCipherMode;
    }) => {
      if (patch.connectionRouteMode !== undefined) {
        setConnectionRouteMode(patch.connectionRouteMode);
      }
      if (patch.relayTransportMode !== undefined) {
        setRelayTransportMode(patch.relayTransportMode);
      }
      if (patch.relayDisableDscp !== undefined) {
        setRelayDisableDscp(patch.relayDisableDscp);
      }
      if (patch.directEncryptionMode !== undefined) {
        setDirectEncryptionMode(patch.directEncryptionMode);
      }
      if (patch.allowWanP2pUnencrypted !== undefined) {
        setAllowWanP2pUnencrypted(patch.allowWanP2pUnencrypted);
      }
      if (patch.hostMinDirectEncryptionMode !== undefined) {
        setHostMinDirectEncryptionMode(patch.hostMinDirectEncryptionMode);
      }
      try {
        const updated = await remoteApi.syncUiPreferences(patch);
        applyUiPrefsToState(updated);
        onShowToast?.(t("relayQoS.savedToast"));
      } catch (err) {
        onShowToast?.(err instanceof Error ? err.message : String(err));
      }
    },
    [applyUiPrefsToState, onShowToast, t]
  );

  const handleSaveBossKeyPrefs = useCallback(
    async (patch: {
      bossKeyEnabled?: boolean;
      bossKeyShortcut?: string;
      bossKeyMuteAudio?: boolean;
      bossKeyHideTray?: boolean;
    }) => {
      if (patch.bossKeyEnabled !== undefined) setBossKeyEnabled(patch.bossKeyEnabled);
      if (patch.bossKeyShortcut !== undefined) setBossKeyShortcut(patch.bossKeyShortcut);
      if (patch.bossKeyMuteAudio !== undefined) setBossKeyMuteAudio(patch.bossKeyMuteAudio);
      if (patch.bossKeyHideTray !== undefined) setBossKeyHideTray(patch.bossKeyHideTray);
      try {
        const updated = await remoteApi.syncUiPreferences(patch);
        applyUiPrefsToState(updated);
        refreshBossKeyStatus();
      } catch (err) {
        onShowToast?.(err instanceof Error ? err.message : String(err));
      }
    },
    [applyUiPrefsToState, onShowToast, refreshBossKeyStatus]
  );

  const handleStartBossKeyRecording = useCallback(() => {
    bossKeyRecordingActive = true;
    bossKeyRecordingRef.current = true;
    setBossKeyRecording(true);
    void remoteApi.setBossKeyRecording(true).catch(() => {});
  }, []);

  const handleStopBossKeyRecording = useCallback(() => {
    if (!bossKeyRecordingRef.current && !bossKeyRecordingActive) return;
    bossKeyRecordingActive = false;
    bossKeyRecordingRef.current = false;
    setBossKeyRecording(false);
    void remoteApi.setBossKeyRecording(false).catch(() => {});
  }, []);

  useEffect(() => {
    if (!bossKeyRecording) {
      bossKeyRecordingActive = false;
      return;
    }
    bossKeyRecordingActive = true;
    const handler = (ev: KeyboardEvent) => {
      if (!bossKeyRecordingRef.current) return;
      ev.preventDefault();
      ev.stopImmediatePropagation();

      if (
        ev.code === "ControlLeft" ||
        ev.code === "ControlRight" ||
        ev.code === "AltLeft" ||
        ev.code === "AltRight" ||
        ev.code === "ShiftLeft" ||
        ev.code === "ShiftRight" ||
        ev.code === "MetaLeft" ||
        ev.code === "MetaRight" ||
        ev.code === "OSLeft" ||
        ev.code === "OSRight" ||
        ev.code === "CapsLock" ||
        ev.code === "NumLock"
      ) {
        return;
      }

      if (!ev.ctrlKey && !ev.altKey && !ev.shiftKey && !ev.metaKey && ev.key === "Escape") {
        handleStopBossKeyRecording();
        return;
      }

      const mods: string[] = [];
      const onMac =
        desktopPermissions?.platform === "macos" || flavorInfo?.os_platform === "macos";
      if (ev.ctrlKey) mods.push("Ctrl");
      if (ev.altKey) mods.push("Alt");
      if (ev.shiftKey) mods.push("Shift");
      if (ev.metaKey) mods.push(onMac ? "Cmd" : "Win");
      if (mods.length === 0) {
        onShowToast?.(t("bossKey.errRequiresModifier"));
        return;
      }

      let mainKey = "";
      if (/^Key[A-Z]$/.test(ev.code)) {
        mainKey = ev.code.slice(3);
      } else if (/^Digit[0-9]$/.test(ev.code)) {
        mainKey = ev.code.slice(5);
      } else if (/^F([1-9]|1[0-2])$/.test(ev.code)) {
        mainKey = ev.code;
      } else if (
        [
          "Space",
          "Tab",
          "Escape",
          "Backquote",
          "Minus",
          "Equal",
          "BracketLeft",
          "BracketRight",
          "Backslash",
          "Semicolon",
          "Quote",
          "Comma",
          "Period",
          "Slash",
        ].includes(ev.code)
      ) {
        mainKey = ev.code;
      } else if (/^[a-zA-Z0-9]$/.test(ev.key)) {
        mainKey = ev.key.toUpperCase();
      } else {
        onShowToast?.(t("bossKey.errUnsupportedKey"));
        return;
      }

      const nextShortcut = [...mods, mainKey].join("+");
      handleStopBossKeyRecording();
      void handleSaveBossKeyPrefs({
        bossKeyEnabled: true,
        bossKeyShortcut: nextShortcut,
      });
    };
    window.addEventListener("keydown", handler, true);
    return () => {
      window.removeEventListener("keydown", handler, true);
      bossKeyRecordingActive = false;
      if (bossKeyRecordingRef.current) {
        bossKeyRecordingRef.current = false;
        setBossKeyRecording(false);
      }
      void remoteApi.setBossKeyRecording(false).catch(() => {});
    };
  }, [
    bossKeyRecording,
    desktopPermissions?.platform,
    flavorInfo?.os_platform,
    handleSaveBossKeyPrefs,
    handleStopBossKeyRecording,
    onShowToast,
    t,
  ]);

  const handleSaveP2pPortSettings = useCallback(async () => {
    setP2pError(null);
    setP2pSavedNotice(false);
    const parsePortField = (raw: string): number | null => {
      const trimmed = raw.trim();
      if (!trimmed || trimmed === "0") return 0;
      if (!/^\d+$/.test(trimmed)) return null;
      const num = Number(trimmed);
      if (!Number.isInteger(num) || num < 1024 || num > 65535) return null;
      return num;
    };
    const localPort = parsePortField(customP2pPortDraft);
    const extPort = parsePortField(externalWanPortDraft);
    if (localPort === null || extPort === null) {
      setP2pError(t("p2pPort.invalidPortErr"));
      return;
    }
    setP2pSaving(true);
    try {
      await remoteApi.updateP2pPortSettings({
        customP2pPort: localPort,
        externalWanHost: externalWanHostDraft.trim() || null,
        externalWanPort: extPort,
        enableLocalUpnp: enableLocalUpnpDraft,
      });
      setP2pDirty(false);
      setP2pSavedNotice(true);
      onRefreshAgentStatus();
      onShowToast?.(t("p2pPort.savedToast"));
    } catch (err) {
      setP2pError(err instanceof Error ? err.message : String(err));
    } finally {
      setP2pSaving(false);
    }
  }, [
    customP2pPortDraft,
    enableLocalUpnpDraft,
    externalWanHostDraft,
    externalWanPortDraft,
    onRefreshAgentStatus,
    onShowToast,
    t,
  ]);
  const [mcpGateway, setMcpGateway] = useState<RemoteMcpGatewayStatus | null>(null);
  const [mcpCopiedNotice, setMcpCopiedNotice] = useState(false);
  const [mcpEmergencyPaused, setMcpEmergencyPaused] = useState(false);
  const [mcpAuditExpanded, setMcpAuditExpanded] = useState(false);
  const [mcpAuditEntries, setMcpAuditEntries] = useState<Record<string, unknown>[]>([]);
  const [mcpAuditLoading, setMcpAuditLoading] = useState(false);
  const [trustedControllers, setTrustedControllers] = useState<TrustedControllerEntry[]>([]);
  const [secAuditExpanded, setSecAuditExpanded] = useState(false);
  const [secAuditEntries, setSecAuditEntries] = useState<SecurityAuditRecord[]>([]);

  const refreshTrustedControllers = useCallback(() => {
    void remoteApi
      .listTrustedControllers()
      .then(setTrustedControllers)
      .catch(() => {});
  }, []);

  const refreshSecurityAuditLogs = useCallback(() => {
    void remoteApi
      .listSecurityAuditLogs(60)
      .then(setSecAuditEntries)
      .catch(() => {});
  }, []);

  useEffect(() => {
    refreshTrustedControllers();
  }, [refreshTrustedControllers, agentHostStatus?.trusted_controller_count]);

  const handleToggleMcpHumanPause = useCallback(
    async (forcePause?: boolean) => {
      const nextPaused = forcePause !== undefined ? forcePause : !mcpEmergencyPaused;
      try {
        const states = await remoteApi.getMcpControlStates().catch(() => []);
        const targetHostIds = Array.from(
          new Set(["__global__", ...states.map((s) => s.host_id).filter(Boolean)])
        );
        await Promise.all(
          targetHostIds.map((hid) =>
            remoteApi.setMcpHumanPause(hid, nextPaused).catch(() => null)
          )
        );
        setMcpEmergencyPaused(nextPaused);
        window.dispatchEvent(new CustomEvent("kuku-mcp-pause-changed"));
      } catch {
        // ignore transient errors
      }
    },
    [mcpEmergencyPaused]
  );

  const loadMcpAuditLogs = useCallback(async () => {
    setMcpAuditLoading(true);
    try {
      const list = await remoteApi.getMcpAuditRecent(50);
      setMcpAuditEntries(list);
    } catch {
      setMcpAuditEntries([]);
    } finally {
      setMcpAuditLoading(false);
    }
  }, []);

  useEffect(() => {
    if (isMobile) return;
    const syncPauseState = () => {
      void remoteApi
        .getMcpControlStates()
        .then((states) => {
          setMcpEmergencyPaused(states.some((s) => s.paused));
        })
        .catch(() => {});
    };
    syncPauseState();
    window.addEventListener("kuku-mcp-pause-changed", syncPauseState);
    return () => window.removeEventListener("kuku-mcp-pause-changed", syncPauseState);
  }, [isMobile]);
  const [macPrelogin, setMacPrelogin] = useState<MacosPreloginStatus | null>(null);
  const [macPreloginBusy, setMacPreloginBusy] = useState(false);
  const [macPreloginMsg, setMacPreloginMsg] = useState<string | null>(null);
  const [winPrelogin, setWinPrelogin] = useState<WindowsPreloginStatus | null>(null);
  const [winPreloginBusy, setWinPreloginBusy] = useState(false);
  const [winPreloginMsg, setWinPreloginMsg] = useState<string | null>(null);
  const [vddStatus, setVddStatus] = useState<VirtualDisplayHostStatus | null>(null);
  const [vddBusy, setVddBusy] = useState(false);
  const [vddMsg, setVddMsg] = useState<string | null>(null);

  const isMacDesktop =
    !isNativeMobilePlatform &&
    (desktopPermissions?.platform === "macos" || flavorInfo?.os_platform === "macos");
  const isWinDesktop =
    !isNativeMobilePlatform &&
    (desktopPermissions?.platform === "windows" || flavorInfo?.os_platform === "windows");
  const isIosMobile = isMobile && (flavorInfo?.os_platform === "ios" || isIosClient());

  useEffect(() => {
    void remoteApi
      .getDynamicNetworkProfile()
      .then((prof) => setDynNetProfile(prof))
      .catch(() => {});
    if (!isMobile && activeMenu === "security") {
      void remoteApi
        .getMcpGatewayStatus()
        .then((st) => setMcpGateway(st))
        .catch(() => {});
      void remoteApi
        .getMcpControlStates()
        .then((states) => setMcpEmergencyPaused(states.some((s) => s.paused)))
        .catch(() => {});
    }
    if (isMacDesktop && (activeMenu === "security" || activeMenu === "general")) {
      void remoteApi
        .getMacosPreloginStatus()
        .then((st) => setMacPrelogin(st))
        .catch(() => {});
    }
    if (isWinDesktop && (activeMenu === "security" || activeMenu === "general")) {
      void remoteApi
        .getWindowsPreloginStatus()
        .then((st) => setWinPrelogin(st))
        .catch(() => {});
    }
    if ((isWinDesktop || isMacDesktop) && (activeMenu === "security" || activeMenu === "general")) {
      void remoteApi
        .getVirtualDisplayHostStatus()
        .then((st) => setVddStatus(st))
        .catch(() => {});
    }
  }, [activeMenu, isMobile, isMacDesktop, isWinDesktop]);

  const handleSyncDynamicNetworkProfile = async () => {
    if (syncingNetProfile) return;
    setSyncingNetProfile(true);
    try {
      const updated = await remoteApi.syncDynamicNetworkProfile();
      setDynNetProfile(updated);
    } catch {
      // Fall back to local runtime snapshot
      try {
        setDynNetProfile(await remoteApi.getDynamicNetworkProfile());
      } catch {}
    } finally {
      setSyncingNetProfile(false);
    }
  };

  useEffect(() => {
    if (agentHostStatus?.host_name) {
      setDeviceNameDraft((prev) => (prev ? prev : agentHostStatus.host_name!));
    }
  }, [agentHostStatus?.host_name]);

  const [tokenCountdown, setTokenCountdown] = useState(() =>
    formatTokenCountdown(agentHostStatus?.dynamic_token_expires_at_ms)
  );

  useEffect(() => {
    if (!agentHostStatus?.dynamic_token_enabled || !agentHostStatus?.dynamic_token_expires_at_ms) {
      return;
    }
    const exp = agentHostStatus.dynamic_token_expires_at_ms;
    setTokenCountdown(formatTokenCountdown(exp));
    let refreshed = false;
    const timer = window.setInterval(() => {
      const remSec = Math.max(0, Math.ceil((exp - Date.now()) / 1000));
      setTokenCountdown(formatTokenCountdown(exp));
      if (remSec <= 0 && !refreshed) {
        refreshed = true;
        onRefreshAgentStatus();
      }
    }, 1000);
    return () => window.clearInterval(timer);
  }, [
    agentHostStatus?.dynamic_token_enabled,
    agentHostStatus?.dynamic_token_expires_at_ms,
    agentHostStatus?.dynamic_token,
    onRefreshAgentStatus,
  ]);

  const menuItems: Array<{
    key: SettingsMenuSection;
    label: string;
    badge?: boolean;
  }> = [
    {
      key: "general",
      label: t("mobile.settingsMenuGeneral"),
    },
    {
      key: "private_net",
      label: t("mobile.settingsMenuPrivateNet"),
      badge: Boolean(privateCloud?.enabled),
    },
    {
      key: "security",
      label: t("mobile.settingsMenuSecurity"),
      badge: Boolean(agentHostStatus?.listening),
    },
    {
      key: "about",
      label: t("mobile.settingsMenuAbout"),
    },
    {
      key: "account",
      label: t("mobile.settingsMenuAccount"),
      badge: Boolean(account?.signed_in && account?.cloud_online),
    },
  ];

  const navLabels: Record<SettingsMenuSection, string> = {
    account: t("desk.acct"),
    private_net: t("desk.net"),
    security: t("desk.sec"),
    general: t("desk.gen"),
    about: t("desk.about"),
  };

  const handleCopyLocalPeer = (code: string) => {
    if (onCopyPeerId) {
      onCopyPeerId(code);
      return;
    }
    void copyTextSafe(code);
  };

  const [remoteChangelogs, setRemoteChangelogs] = useState<PublicChangelogEntry[] | null>(null);
  const [stagePrefs, setStagePrefs] = useState<StageShortcutPreferences>(() =>
    loadStageShortcutPreferences()
  );
  const isZhLocale = language.toLowerCase().startsWith("zh");

  useEffect(() => {
    const syncPrefs = () => setStagePrefs(loadStageShortcutPreferences());
    const onStorage = (ev: StorageEvent) => {
      if (!ev.key || ev.key === STAGE_PREFS_STORAGE_KEY) {
        syncPrefs();
      }
    };
    window.addEventListener("storage", onStorage);
    window.addEventListener(STAGE_PREFS_SYNC_EVENT, syncPrefs);
    return () => {
      window.removeEventListener("storage", onStorage);
      window.removeEventListener(STAGE_PREFS_SYNC_EVENT, syncPrefs);
    };
  }, []);

  const updateStagePrefs = useCallback((patch: Partial<StageShortcutPreferences>) => {
    setStagePrefs((prev) => saveStageShortcutPreferences({ ...prev, ...patch }));
  }, []);

  useEffect(() => {
    let cancelled = false;
    remoteApi
      .fetchAppChangelogs()
      .then((list) => {
        if (!cancelled && Array.isArray(list) && list.length > 0) {
          setRemoteChangelogs(list);
        }
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [activeMenu === "about"]);

  const changelogPreview = useMemo(() => {
    if (remoteChangelogs && remoteChangelogs.length > 0) {
      return remoteChangelogs.map((cl) => ({
        version: cl.version,
        date: cl.date,
        title: isZhLocale ? cl.title_zh || cl.title_en : cl.title_en || cl.title_zh,
        items:
          isZhLocale
            ? cl.items_zh && cl.items_zh.length > 0
              ? cl.items_zh
              : cl.items_en
            : cl.items_en && cl.items_en.length > 0
              ? cl.items_en
              : cl.items_zh,
      }));
    }
    return [
      {
        version: flavorInfo?.app_version ?? "0.1.8.0021",
        date: "2026-12-01",
        title: t("app.cl018Title"),
        items: [
          t("app.cl018Item1"),
          t("app.cl018Item2"),
          t("app.cl018Item3"),
          t("app.cl018Item4"),
        ],
      },
      {
        version: "0.1.7",
        date: "2026-11-22",
        title: t("app.cl017Title"),
        items: [t("app.cl017Item1"), t("app.cl017Item2")],
      },
    ];
  }, [remoteChangelogs, isZhLocale, flavorInfo?.app_version, t]);

  if (isMobile && mobileSubpage === null) {
    const totalBoundCount = (cloudNodes ?? []).length;
    const onlineBoundCount = (cloudNodes ?? []).filter((n) => n.online).length;
    const localCodeRaw = privateCloud?.peer_code ?? "";
    const formattedLocalCode = localCodeRaw
      ? localCodeRaw.replace(/(\d{3})(?=\d)/g, "$1 ")
      : agentHostStatus?.host_name || "— — —";
    const currentLocaleName =
      locales.find((l) => l.code === language)?.nativeName ?? language;
    const userTitle = account?.signed_in
      ? account.display_name || account.email || t("mobile.tabMe")
      : t("me.loginTitle");
    const effectiveAvatar = resolveEffectiveAvatar(account, localAvatar);
    const avatarSeed = account?.email || account?.device_id || "kuku";

    const openProfile = () => {
      if (account?.signed_in) {
        openMobileSubpage("account");
      } else {
        triggerHapticSafe("light");
        onOpenAuthModal("login");
      }
    };
    const scan = () => {
      triggerHapticSafe("light");
      onOpenQrScanner();
    };
    const entries: Array<{
      key: SettingsMenuSection | "feedback";
      icon: LucideIcon;
      title: string;
      detail: ReactNode;
    }> = [
      { key: "general", icon: SlidersHorizontal, title: t("mobile.settingsMenuGeneral"),
        detail: <>{theme === "dark" ? t("app.themeDark") : t("app.themeLight")} · {currentLocaleName}</> },
      { key: "private_net", icon: Network, title: t("mobile.settingsMenuPrivateNet"),
        detail: privateCloud?.enabled ? t("me.privateNetOn") : selfHostedNodes.length > 0
          ? t("me.relayCount", { count: selfHostedNodes.length }) : t("me.officialNet") },
      { key: "security", icon: ShieldCheck, title: t("mobile.settingsMenuSecurity"),
        detail: appLockConfig.enabled ? t("me.appLockEnabled") :
          agentHostStatus?.listening ? t("me.hostingOn") : t("me.tapToConfigure") },
      { key: "about", icon: Info, title: t("mobile.settingsMenuAbout"),
        detail: <>v{flavorInfo?.app_version ?? "0.1.8"}</> },
      { key: "account", icon: CircleUser, title: t("mobile.settingsMenuAccount"), detail: (
        <>
          {account?.signed_in && account.cloud_online && <span className="mr-1.5 inline-block size-1.5 rounded-full bg-emerald-600 align-middle" />}
          {account?.signed_in ? account.email || account.display_name || "" : t("me.notSignedIn")}
        </>
      ) },
      { key: "feedback", icon: MessageSquare, title: t("me.menuFeedback"), detail: t("me.feedbackSub") },
    ];

    return (
      <section ref={mobileHubRef} className="kr-me-hub kr-scroll ku-mobile-profile">
        <header className="flex items-center justify-between" data-tauri-drag-region={props.macOverlay || undefined}>
          <h1 className="mr-auto text-lg font-semibold tracking-tight">{t("mobile.tabMe")}</h1>
          {props.announcementsButton}
          <Button type="button" size="icon" variant="ghost" className="size-10"
            aria-label={theme === "dark" ? t("app.themeLight") : t("app.themeDark")}
            onClick={() => {
              triggerHapticSafe("light");
              setTheme(theme === "dark" ? "light" : "dark");
            }}>
            {theme === "dark" ? <SunIcon size={18} /> : <MoonIcon size={18} />}
          </Button>
        </header>
        <div className="flex items-center gap-2">
          <Button type="button" variant="ghost" size="icon" className="size-[52px] shrink-0 rounded-full"
            aria-label={onOpenAvatarPicker ? t("avatar.editEntryBtn") : userTitle}
            onClick={() => {
              if (!onOpenAvatarPicker) return openProfile();
              triggerHapticSafe("light");
              onOpenAvatarPicker();
            }}>
            <UserAvatar avatar={effectiveAvatar} seed={avatarSeed} size={52}
              signedIn={Boolean(account?.signed_in || effectiveAvatar)}
              online={Boolean(account?.cloud_online)} showOnlineDot={Boolean(account?.signed_in)} />
          </Button>
          <Button type="button" variant="ghost" className="h-auto min-w-0 flex-1 justify-start px-2 py-2 text-left"
            data-mobile-profile="" onClick={openProfile}>
            <span className="grid min-w-0 flex-1 gap-1">
              <span className="truncate text-lg font-semibold">{userTitle}</span>
              <span className="text-xs leading-5 font-normal whitespace-normal text-muted-foreground">
                {account?.signed_in
                  ? t("me.boundDevicesStat", { total: totalBoundCount, online: onlineBoundCount })
                  : t("me.loginDesc")}
              </span>
            </span>
            <ChevronRight className="text-muted-foreground" />
          </Button>
        </div>
        <div className="grid grid-cols-2 gap-2">
          <Button type="button" variant="outline" className="h-auto min-h-11 whitespace-normal"
            title={t("mobile.qrDirectBtn")} data-mobile-scan="" onClick={scan}>
            <ScanLine />{t("me.scanBtn")}
          </Button>
          <Button type="button" variant="outline" className="h-auto min-h-11 whitespace-normal"
            data-mobile-add="" onClick={() => {
              triggerHapticSafe("light");
              (onOpenAddPeerModal ?? onOpenAddModal)();
            }}>
            <Plus />{t("me.addDeviceBtn")}
          </Button>
        </div>
        <div className="flex flex-wrap items-center gap-x-2 rounded-xl bg-muted/55 p-3">
          <div className="min-w-0">
            <div className="text-xs text-muted-foreground">{t("proHome.assistLocalIdLabel")}</div>
            <div className="mt-1 text-base font-semibold tracking-wide break-words tabular-nums">{formattedLocalCode}</div>
          </div>
          {localCodeRaw && (
            <Button type="button" size="icon" variant="ghost" className="size-10 shrink-0"
              aria-label={t("hosts.copyBtn")} onClick={() => {
                triggerHapticSafe("light");
                handleCopyLocalPeer(localCodeRaw);
              }}><Copy /></Button>
          )}
          <Button type="button" variant="ghost" className="ml-auto h-10 px-1 text-xs text-muted-foreground"
            onClick={() => openMobileSubpage("security")}>
            <span className={agentHostStatus?.listening ? "size-1.5 rounded-full bg-emerald-600" : "size-1.5 rounded-full bg-muted-foreground/50"} />
            {t(agentHostStatus?.listening ? "me.hostingOn" : "me.hostingOff")}
            <ChevronRight />
          </Button>
        </div>
        <nav className="grid min-w-0 divide-y" aria-label={t("mobile.tabMe")}>
          {entries.map(({ key, icon: Icon, title, detail }) => (
            <Button type="button" variant="ghost" key={key} data-mobile-setting={key}
              className="h-auto min-h-[54px] min-w-0 justify-start gap-3 rounded-none px-1 py-2 text-left"
              onClick={() => {
                if (key !== "feedback") return openMobileSubpage(key);
                triggerHapticSafe("light");
                onOpenAboutFeedback?.("feedback");
              }}>
              <Icon className="size-[18px]" />
              <span className="min-w-0 flex-1 whitespace-normal">{title}</span>
              <span className="max-w-[45%] truncate text-right text-xs font-normal text-muted-foreground">{detail}</span>
              <ChevronRight className="text-muted-foreground" />
            </Button>
          ))}
        </nav>
      </section>
    );
  }

  const activeMobileTitle =
    menuItems.find((m) => m.key === (mobileSubpage ?? activeMenu))?.label ??
    t("mobile.tabMe");

  const desktopToggleGridStyle: CSSProperties = {
    display: "grid",
    gridTemplateColumns: "repeat(auto-fit, minmax(min(100%, 320px), 1fr))",
    gap: 10,
  };
  const desktopToggleTileStyle: CSSProperties = {
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    gap: 10,
    padding: "8px 10px",
    borderRadius: 8,
    background: "var(--bg-elevated)",
    border: "1px solid var(--border-subtle)",
    cursor: "pointer",
  };

  const renderHostMinDirectEncryptionButtons = (compact = false) => (
    <div
      style={{
        display: "grid",
        gridTemplateColumns: compact
          ? "repeat(3, minmax(0, 1fr))"
          : "repeat(auto-fit, minmax(min(100%, 145px), 1fr))",
        gap: 6,
      }}
    >
      {(
        [
          { mode: "none" as DirectCipherMode, label: t("kuku.hostMinDirectEncNone") },
          { mode: "weak" as DirectCipherMode, label: t("kuku.hostMinDirectEncWeak") },
          { mode: "full" as DirectCipherMode, label: t("kuku.hostMinDirectEncFull") },
        ] as const
      ).map((opt) => {
        const active = hostMinDirectEncryptionMode === opt.mode;
        return (
          <Button
            key={opt.mode}
            type="button"
            size="sm"
            variant={active ? "default" : "outline"}
            aria-pressed={active}
            style={{
              height: "auto",
              minHeight: compact ? 30 : 34,
              padding: compact ? "5px 8px" : "7px 10px",
              fontSize: compact ? 11 : 12,
              whiteSpace: "normal",
              lineHeight: 1.25,
            }}
            onClick={() =>
              void handleSaveRouteAndRelayPrefs({
                hostMinDirectEncryptionMode: opt.mode,
              })
            }
          >
            {opt.label}
          </Button>
        );
      })}
    </div>
  );

  const renderDirectEncryptionCard = () => {
    const activeShort =
      isWebControllerRuntime() || directEncryptionMode === "full"
        ? t("stage.encFullShort")
        : directEncryptionMode === "none"
          ? t("stage.encNoneShort")
          : t("stage.encWeakShort");
    return (
      <Card
        className="overflow-visible p-5 shadow-none"
        style={{ display: "flex", flexDirection: "column", gap: 12 }}
      >
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 8,
            flexWrap: "wrap",
          }}
        >
          <div style={{ fontSize: 14, fontWeight: 700, color: "var(--text-strong)" }}>
            {t("relayQoS.directEncTitle")}
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
            <span className="kr-status-pill online">{activeShort}</span>
            <span
              style={{
                fontSize: 11,
                fontWeight: 600,
                padding: "2px 8px",
                borderRadius: 999,
                background: "var(--bg-elevated)",
                border: "1px solid var(--border-subtle)",
                color: "var(--text-secondary)",
              }}
            >
              {t("relayQoS.relayLockedFullBadge")}
            </span>
          </div>
        </div>
        <div style={{ fontSize: 11.5, color: "var(--text-secondary)", lineHeight: 1.45 }}>
          {t("relayQoS.directEncDesc")}
        </div>

        {isWebControllerRuntime() ? (
          <div
            style={{
              padding: "10px 12px",
              borderRadius: 8,
              background: "var(--bg-elevated)",
              border: "1px solid var(--border-subtle)",
              fontSize: 12,
              color: "var(--text-secondary)",
              lineHeight: 1.5,
            }}
          >
            {t("relayQoS.webRelayFullOnlyNote")}
          </div>
        ) : (
          <>
            <div
              style={{
                display: "grid",
                gridTemplateColumns: "repeat(auto-fit, minmax(min(100%, 175px), 1fr))",
                gap: 8,
              }}
            >
              {(
                [
                  {
                    mode: "weak" as DirectCipherMode,
                    title: t("relayQoS.directEncWeakTitle"),
                    desc: t("relayQoS.directEncWeakDesc"),
                  },
                  {
                    mode: "none" as DirectCipherMode,
                    title: t("relayQoS.directEncNoneTitle"),
                    desc: t("relayQoS.directEncNoneDesc"),
                  },
                  {
                    mode: "full" as DirectCipherMode,
                    title: t("relayQoS.directEncFullTitle"),
                    desc: t("relayQoS.directEncFullDesc"),
                  },
                ] as const
              ).map((opt) => {
                const active = directEncryptionMode === opt.mode;
                return (
                  <Button
                    key={opt.mode}
                    type="button"
                    variant={active ? "default" : "outline"}
                    aria-pressed={active}
                    style={{
                      height: "auto",
                      padding: "9px 11px",
                      justifyContent: "flex-start",
                      textAlign: "left",
                      whiteSpace: "normal",
                      flexDirection: "column",
                      alignItems: "flex-start",
                      gap: 2,
                    }}
                    onClick={() =>
                      void handleSaveRouteAndRelayPrefs({
                        directEncryptionMode: opt.mode,
                      })
                    }
                  >
                    <span style={{ fontSize: 12.5, fontWeight: 700 }}>{opt.title}</span>
                    <span
                      style={{
                        fontSize: 11,
                        opacity: active ? 0.92 : 0.72,
                        fontWeight: 400,
                      }}
                    >
                      {opt.desc}
                    </span>
                  </Button>
                );
              })}
            </div>

            {directEncryptionMode === "none" && (
              <label
                style={{
                  display: "flex",
                  alignItems: "flex-start",
                  justifyContent: "space-between",
                  gap: 10,
                  paddingTop: 6,
                  cursor: "pointer",
                }}
              >
                <span style={{ display: "flex", flexDirection: "column", gap: 2 }}>
                  <span style={{ fontSize: 12.5, fontWeight: 600 }}>
                    {t("relayQoS.allowWanP2pUnencTitle")}
                  </span>
                  <span
                    style={{
                      fontSize: 11.5,
                      color: "var(--text-secondary)",
                      lineHeight: 1.45,
                    }}
                  >
                    {t("relayQoS.allowWanP2pUnencDesc")}
                  </span>
                </span>
                <Switch
                  checked={allowWanP2pUnencrypted}
                  onCheckedChange={(checked) =>
                    void handleSaveRouteAndRelayPrefs({
                      allowWanP2pUnencrypted: checked,
                    })
                  }
                />
              </label>
            )}
          </>
        )}

        {agentHostStatus?.supported && (
          <div
            style={{
              paddingTop: 10,
              borderTop: "1px solid var(--border-subtle)",
              display: "flex",
              flexDirection: "column",
              gap: 8,
            }}
          >
            <div>
              <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                {t("kuku.hostMinDirectEncTitle")}
              </div>
              <div style={{ fontSize: 11, color: "var(--text-secondary)", lineHeight: 1.45, marginTop: 2 }}>
                {t("kuku.hostMinDirectEncDesc")}
              </div>
            </div>
            {renderHostMinDirectEncryptionButtons()}
          </div>
        )}
      </Card>
    );
  };

  return (
    <div
      className={isMobile ? undefined : "ku-settings"}
      style={{
        flex: 1,
        minHeight: 0,
        display: "flex",
        flexDirection: "column",
        overflow: "hidden",
      }}
    >
      {/* Section navigation on desktop / Native Level-2 Sticky Sub-Header on Mobile */}
      {isMobile ? (
        <header className="kr-me-subbar ku-me-subbar" data-tauri-drag-region={props.macOverlay || undefined}>
          <Button ref={mobileBackRef} type="button" variant="ghost" size="icon" className="size-10 shrink-0"
            aria-label={t("mobile.tabMe")} onClick={() => {
              triggerHapticSafe("light");
              setMobileSubpage(null);
            }}>
            <ArrowLeft />
          </Button>
          <h2 className="min-w-0 flex-1 truncate text-center text-base font-semibold">{activeMobileTitle}</h2>
          {props.announcementsButton}
        </header>
      ) : (
        <nav className="ku-settings-nav" aria-label={t("mobile.aboutAndSecurity")}>
          {onCloseSettings && <Button type="button" variant="ghost" size="icon-sm"
            aria-label={t("proHome.toolbarBackHome")} title={t("proHome.toolbarBackHome")}
            onClick={onCloseSettings}><ArrowLeft /></Button>}
          <div className="ku-settings-sections">
            {menuItems.map((item) => (
              <Button type="button" key={item.key} title={item.label} data-section={item.key}
                variant={activeMenu === item.key ? "secondary" : "ghost"} size="sm"
                aria-current={activeMenu === item.key ? "page" : undefined}
                onClick={() => setActiveMenu(item.key)}>
                {navLabels[item.key]}
                {item.badge && <span className="size-1.5 rounded-full bg-[var(--online)]" />}
              </Button>
            ))}
          </div>
          <div className="ml-auto flex items-center gap-1">
            {!onCloseSettings && props.announcementsButton}
            <Button type="button" variant="ghost" size="icon-sm"
              title={t("app.feedbackShortMini")} aria-label={t("app.feedbackShortMini")}
              onClick={() => onOpenAboutFeedback?.("feedback")}><MessageSquare /></Button>
          </div>
        </nav>
      )}

      {/* Right Focused Content Panel */}
      <div
        key={activeMenu}
        className={`kr-scroll${isMobile ? " kr-me-subpage-body" : ""}`}
        style={{
          flex: 1,
          minHeight: 0,
          padding: isMobile ? "14px 16px 28px" : "22px 28px 32px",
        }}
        onTouchStart={
          isMobile
            ? (e) => {
                if (e.touches.length === 1 && e.touches[0].clientX <= 32) {
                  edgeSwipeStartRef.current = {
                    x: e.touches[0].clientX,
                    y: e.touches[0].clientY,
                  };
                } else {
                  edgeSwipeStartRef.current = null;
                }
              }
            : undefined
        }
        onTouchEnd={
          isMobile
            ? (e) => {
                const start = edgeSwipeStartRef.current;
                edgeSwipeStartRef.current = null;
                if (!start || e.changedTouches.length === 0) return;
                const tEnd = e.changedTouches[0];
                const dx = tEnd.clientX - start.x;
                const dy = tEnd.clientY - start.y;
                if (dx > 68 && Math.abs(dy) < 48) {
                  triggerHapticSafe("light");
                  setMobileSubpage(null);
                }
              }
            : undefined
        }
      >
        <div
          style={{
            maxWidth: isMobile ? 680 : 880,
            marginInline: isMobile ? undefined : "auto",
            display: "flex",
            flexDirection: "column",
            gap: 14,
          }}
        >
          {/* ================= 1. ACCOUNT & MY DEVICES ================= */}
          {activeMenu === "account" && (
            <>
              <Card className="ku-account-card overflow-visible p-5 shadow-none" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                  <span style={{ fontSize: 14.5, fontWeight: 700 }}>{t("mobile.meAccountSection")}</span>
                  <span style={{ fontSize: 11.5, color: "var(--text-muted)" }}>
                    v{flavorInfo?.app_version ?? "0.1.8.0010"}
                  </span>
                </div>
                {account?.signed_in ? (
                  <>
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10 }}>
                      <div style={{ display: "flex", alignItems: "center", gap: 10, minWidth: 0 }}>
                        <UserAvatar
                          avatar={resolveEffectiveAvatar(account, localAvatar)}
                          seed={account.email || account.device_id || "kuku"}
                          size={44}
                          signedIn
                          online={Boolean(account.cloud_online)}
                          showOnlineDot
                        />
                        <div style={{ minWidth: 0 }}>
                          <div style={{ fontSize: 14.5, fontWeight: 600, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                            {account.display_name ?? account.email}
                          </div>
                          {account.email && (
                            <div style={{ fontSize: 12, color: "var(--text-muted)", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                              {account.email}
                            </div>
                          )}
                        </div>
                      </div>
                      {onOpenAvatarPicker && (
                        <Button
                          type="button"
                          variant="outline" size="sm"
                          style={{ height: 32, minHeight: 32, padding: "0 10px", fontSize: 12, flexShrink: 0 }}
                          onClick={() => {
                            triggerHapticSafe("light");
                            onOpenAvatarPicker();
                          }}
                        >
                          {t("avatar.editEntryBtn")}
                        </Button>
                      )}
                    </div>
                    {account.cloud_url && (
                      <div
                        style={{
                          fontSize: 12,
                          display: "flex",
                          alignItems: "center",
                          gap: 6,
                          color: account.cloud_online
                            ? "var(--online-text)"
                            : account.cloud_error
                              ? "var(--danger-text)"
                              : "var(--text-secondary)",
                        }}
                      >
                        <span
                          style={{
                            width: 7,
                            height: 7,
                            borderRadius: 999,
                            background: account.cloud_online
                              ? "var(--online)"
                              : account.cloud_error
                                ? "var(--danger)"
                                : "#f59e0b",
                          }}
                        />
                        <span>
                          {account.cloud_online
                            ? t("app.cloudSignalOnline")
                            : account.cloud_error
                              ? t("app.cloudSignalError", { error: account.cloud_error })
                              : t("app.cloudSignalConnecting")}
                        </span>
                      </div>
                    )}
                    <div
                      style={{
                        fontSize: 11.5,
                        padding: "7px 10px",
                        borderRadius: 8,
                        background:
                          account.trust_mode === "temporary"
                            ? "rgba(245, 158, 11, 0.12)"
                            : "var(--bg-elevated)",
                        border: `1px solid ${
                          account.trust_mode === "temporary"
                            ? "rgba(245, 158, 11, 0.4)"
                            : "var(--border-subtle)"
                        }`,
                        color:
                          account.trust_mode === "temporary"
                            ? "#d97706"
                            : "var(--text-secondary)",
                        fontWeight: account.trust_mode === "temporary" ? 600 : 400,
                        lineHeight: 1.45,
                      }}
                    >
                      {account.trust_mode === "temporary"
                        ? t("kuku.trustBadgeTemp", { mins: account.temp_idle_timeout_mins ?? 30 })
                        : t("kuku.trustBadgeTrusted")}
                    </div>
                    {isMobile ? (
                      <div style={{ display: "flex", flexDirection: "column", gap: 8, marginTop: 2 }}>
                        <Button size="sm" onClick={onOpenQrScanner}>
                          {t("kuku.qrScanDesktopBtn")}
                        </Button>
                        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                          {account.cloud_url && (
                            <Button variant="outline" size="sm" style={{ flex: 1 }} onClick={onOpenAccountManage}>
                              {t("app.accountManageBtn")}
                            </Button>
                          )}
                          <Button variant="outline" size="sm" className="text-destructive hover:text-destructive" style={{ flex: 1 }} onClick={onSignOut}>
                            {t("app.signOutBtn")}
                          </Button>
                        </div>
                      </div>
                    ) : (
                      <div style={{ display: "flex", gap: 8, flexWrap: "wrap", marginTop: 2 }}>
                        {account.cloud_url && (
                          <Button size="sm" onClick={onOpenAccountManage}>
                            {t("app.accountManageBtn")}
                          </Button>
                        )}
                        <Button variant="outline" size="sm" className="text-destructive hover:text-destructive" onClick={onSignOut}>
                          {t("app.signOutBtn")}
                        </Button>
                      </div>
                    )}
                  </>
                ) : (
                  <>
                    <div style={{ fontSize: 12.5, color: "var(--text-secondary)", lineHeight: 1.5 }}>
                      {t("hosts.signInPromptDesc")}
                    </div>
                    <div style={{ display: "flex", gap: 8 }}>
                      {isMobile ? (
                        <>
                          <Button
                            size="sm"
                            style={{ flex: 1 }}
                            onClick={() => onOpenAuthModal("login")}
                          >
                            {t("app.modeLogin")}
                          </Button>
                          <Button
                            variant="outline" size="sm"
                            style={{ flex: 1 }}
                            onClick={() => onOpenAuthModal("register")}
                          >
                            {t("app.modeRegister")}
                          </Button>
                        </>
                      ) : (
                        <>
                          <Button
                            size="sm"
                            style={{ flex: 1 }}
                            onClick={() => onOpenAuthModal("qr")}
                          >
                            {t("kuku.modeQrTab")}
                          </Button>
                          <Button
                            variant="outline" size="sm"
                            style={{ flex: 1 }}
                            onClick={() => onOpenAuthModal("login")}
                          >
                            {t("app.modeLogin")}
                          </Button>
                        </>
                      )}
                    </div>
                  </>
                )}
              </Card>

              {account?.signed_in &&
                (() => {
                  const otherDevices = cloudNodes.filter(
                    (n) => !selfDeviceId || n.device_id !== selfDeviceId
                  );
                  const selfMeshEntry = cloudNodes.find(
                    (n) => Boolean(selfDeviceId) && n.device_id === selfDeviceId
                  );
                  const selfName =
                    agentHostStatus?.host_name ||
                    selfMeshEntry?.display_name ||
                    account.display_name ||
                    flavorInfo?.os_platform ||
                    "KuKu Device";

                  return (
                    <Card className="ku-signed-devices overflow-visible p-5 shadow-none" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                        <span style={{ fontSize: 14.5, fontWeight: 700 }}>{t("kuku.myDevicesCardTitle")}</span>
                        {onRefreshMyDevices && (
                          <Button
                            type="button"
                            variant="outline" size="sm"
                            style={{ height: 28, minHeight: 28, padding: "0 10px", fontSize: 11.5 }}
                            onClick={onRefreshMyDevices}
                          >
                            {t("kuku.myDevicesRefreshBtn")}
                          </Button>
                        )}
                      </div>
                      <div style={{ fontSize: 11.5, color: "var(--text-secondary)", lineHeight: 1.45 }}>
                        {t("kuku.myDevicesSubtitle")}
                      </div>

                      <div style={{ display: "flex", flexDirection: "column", gap: 7 }}>
                        <div
                          className="ku-signed-device"
                          style={{
                            display: "flex",
                            alignItems: "center",
                            justifyContent: "space-between",
                            gap: 8,
                            padding: "8px 10px",
                            borderRadius: 9,
                            background: "var(--bg-elevated)",
                            border: "1px solid var(--accent-border)",
                          }}
                        >
                          <div style={{ minWidth: 0 }}>
                            <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                              <span
                                style={{
                                  fontSize: 13,
                                  fontWeight: 700,
                                  overflow: "hidden",
                                  textOverflow: "ellipsis",
                                  whiteSpace: "nowrap",
                                }}
                              >
                                {selfName}
                              </span>
                              <span className="kr-status-pill online" style={{ padding: "0 6px", fontSize: 10.5 }}>
                                {t("kuku.myDevicesSelfTag")}
                              </span>
                            </div>
                            <div style={{ fontSize: 11, color: "var(--text-muted)", marginTop: 2 }}>
                              {flavorInfo?.os_platform ?? "local"}
                            </div>
                          </div>
                          {isMobile && (
                            <Button
                              type="button"
                              variant="outline" size="sm" className="text-destructive hover:text-destructive"
                              style={{ height: 28, minHeight: 28, padding: "0 9px", fontSize: 11.5, flexShrink: 0 }}
                              onClick={onSignOut}
                            >
                              {t("app.signOutBtn")}
                            </Button>
                          )}
                        </div>

                        {otherDevices.map((dev) => {
                          const isConfirming = confirmSignOutDeviceId === dev.device_id;
                          const liveConn = hosts.find((h) => h.host_id === dev.device_id && h.connected);
                          const isOnline = Boolean(dev.online || liveConn);
                          const addrs =
                            dev.lan_addrs && dev.lan_addrs.length > 0
                              ? dev.lan_addrs
                              : liveConn
                                ? [liveConn.addr]
                                : [];

                          return (
                            <div
                              key={dev.device_id}
                              className="ku-signed-device"
                              style={{
                                display: "flex",
                                alignItems: "center",
                                justifyContent: "space-between",
                                gap: 8,
                                padding: "8px 10px",
                                borderRadius: 9,
                                background: "var(--bg-elevated)",
                                border: "1px solid var(--border-subtle)",
                              }}
                            >
                              <div style={{ minWidth: 0, flex: 1 }}>
                                <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                                  <span
                                    style={{
                                      fontSize: 13,
                                      fontWeight: 600,
                                      overflow: "hidden",
                                      textOverflow: "ellipsis",
                                      whiteSpace: "nowrap",
                                    }}
                                  >
                                    {dev.display_name}
                                  </span>
                                  <span
                                    className={`kr-status-pill ${isOnline ? "online" : "offline"}`}
                                    style={{ padding: "0 6px", fontSize: 10.5 }}
                                  >
                                    {isOnline ? t("hosts.onlineLabel") : t("hosts.nodeOffline")}
                                  </span>
                                </div>
                                <div style={{ fontSize: 11, color: "var(--text-muted)", marginTop: 2 }}>
                                  {dev.os_platform}
                                </div>
                              </div>

                              {onRemoteSignOutDevice ? (
                                isConfirming ? (
                                  <div style={{ display: "flex", alignItems: "center", gap: 5, flexShrink: 0 }}>
                                    <Button
                                      type="button"
                                      variant="destructive" size="sm"
                                      style={{ height: 28, minHeight: 28, padding: "0 8px", fontSize: 11.5 }}
                                      onClick={() => {
                                        setConfirmSignOutDeviceId(null);
                                        onRemoteSignOutDevice(dev.device_id, addrs, dev.display_name);
                                      }}
                                    >
                                      {isOnline
                                        ? t("kuku.myDevicesConfirmSignOutBtn")
                                        : t("hosts.confirmDeleteBtn")}
                                    </Button>
                                    <Button
                                      type="button"
                                      variant="outline" size="sm"
                                      style={{ height: 28, minHeight: 28, padding: "0 8px", fontSize: 11.5 }}
                                      onClick={() => setConfirmSignOutDeviceId(null)}
                                    >
                                      {t("app.cancel")}
                                    </Button>
                                  </div>
                                ) : (
                                  <Button
                                    type="button"
                                    variant="ghost" size="sm" className="text-muted-foreground hover:text-destructive"
                                    style={{ height: 28, minHeight: 28, padding: "0 9px", fontSize: 11.5, flexShrink: 0 }}
                                    onClick={() => setConfirmSignOutDeviceId(dev.device_id)}
                                  >
                                    {isOnline
                                      ? t("kuku.myDevicesSignOutBtn")
                                      : t("hosts.deleteDeviceBtn")}
                                  </Button>
                                )
                              ) : null}
                            </div>
                          );
                        })}

                        {otherDevices.length === 0 && (
                          <div style={{ fontSize: 11.5, color: "var(--text-muted)", padding: "2px 2px" }}>
                            {t("kuku.myDevicesEmptyHint")}
                          </div>
                        )}
                      </div>
                    </Card>
                  );
                })()}
              <WebLocalStateCard t={t} onAfterWipe={onSignOut} />
            </>
          )}

          {/* ================= 2. PRIVATE CLOUD & NETWORK RELAY ================= */}
          {activeMenu === "private_net" && (
            <>
              <SettingsDisclosure icon={Cloud} title={t("desk.privateHead")} hint={t("desk.privateIntro")} defaultOpen={Boolean(privateCloud?.enabled)}>
                <Card className="overflow-visible p-5 shadow-none ring-0" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                <div
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    gap: 8,
                    flexWrap: "wrap",
                  }}
                >
                  <span style={{ fontSize: 14.5, fontWeight: 700 }}>{t("hosts.privateCloudTitle")}</span>
                  {privateCloud?.peer_code && (
                    <div
                      style={{
                        display: "inline-flex",
                        alignItems: "center",
                        gap: 6,
                        padding: "4px 8px",
                        borderRadius: 8,
                        background: "var(--bg-elevated)",
                        border: "1px solid var(--accent-border)",
                      }}
                    >
                      <span
                        style={{
                          fontSize: 12.5,
                          fontWeight: 700,
                          fontFamily: "ui-monospace, SFMono-Regular, monospace",
                          color: "var(--text-strong)",
                        }}
                      >
                        ID {privateCloud.peer_code.replace(/(\d{3})(?=\d)/g, "$1 ")}
                      </span>
                      <Button
                        type="button"
                        variant="outline" size="sm"
                        style={{ height: 24, minHeight: 24, padding: "0 8px", fontSize: 11 }}
                        onClick={() => handleCopyLocalPeer(privateCloud.peer_code)}
                      >
                        {t("hosts.copyPeerIdBtn")}
                      </Button>
                    </div>
                  )}
                </div>

                {privateCloud?.enabled ? (
                  <>
                    <div
                      style={{
                        fontSize: 12,
                        display: "flex",
                        alignItems: "center",
                        gap: 6,
                        color: "var(--online-text)",
                      }}
                    >
                      <span style={{ width: 7, height: 7, borderRadius: 999, background: "var(--online)" }} />
                      <span>{t("hosts.privateCloudOnline")}</span>
                    </div>
                    <div style={{ fontSize: 12, color: "var(--text-secondary)", wordBreak: "break-all" }}>
                      {privateCloud.ws_url}
                    </div>
                    <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                      {onOpenAddPeerModal && (
                        <Button
                          type="button"
                          size="sm"
                          style={{ flex: 1 }}
                          onClick={onOpenAddPeerModal}
                        >
                          {t("hosts.openAddPeerBtn")}
                        </Button>
                      )}
                      <Button
                        type="button"
                        variant="outline" size="sm" className="text-destructive hover:text-destructive"
                        style={{ flex: onOpenAddPeerModal ? undefined : 1 }}
                        disabled={privateBusy}
                        onClick={onClearPrivateCloud}
                      >
                        {t("hosts.privateCloudDisableBtn")}
                      </Button>
                    </div>
                  </>
                ) : (
                  <>
                    <div style={{ fontSize: 12, color: "var(--text-secondary)", lineHeight: 1.5 }}>
                      {t("hosts.privateCloudDesc")}
                    </div>
                    <Input
                      value={privateNodeInput}
                      onChange={(e) => {
                        const nextVal = e.target.value;
                        if (isEncryptedRelayBundleCode(nextVal)) {
                          onShowToast?.(t("relaySync.errEncryptedUseImportBtn"));
                          return;
                        }
                        const parsed = decodeRelayQuickCodeSync(nextVal);
                        if (parsed && parsed.length > 0) {
                          setPrivateNodeInput(parsed[0].ws_url);
                          if (parsed[0].access_token) {
                            setPrivateKeyInput(parsed[0].access_token);
                          }
                          onShowToast?.(t("relayDeploy.codeParsedToast"));
                          return;
                        }
                        setPrivateNodeInput(nextVal);
                      }}
                      placeholder={t("hosts.privateNodePlaceholder")}
                    />
                    <Input
                      type="password"
                      value={privateKeyInput}
                      onChange={(e) => setPrivateKeyInput(e.target.value)}
                      placeholder={t("hosts.privateKeyPlaceholder")}
                    />
                    <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                      <Button
                        type="button"
                        size="sm"
                        style={{ flex: 1 }}
                        disabled={privateBusy || !privateNodeInput.trim()}
                        onClick={onSavePrivateCloud}
                      >
                        {privateBusy ? t("hosts.connectingBtn") : t("hosts.privateCloudSaveBtn")}
                      </Button>
                      {onOpenAddPeerModal && (
                        <Button
                          type="button"
                          variant="outline" size="sm"
                          onClick={onOpenAddPeerModal}
                        >
                          {t("hosts.openAddPeerBtn")}
                        </Button>
                      )}
                    </div>
                    <details style={{ borderTop: "1px solid var(--border-subtle)", paddingTop: 8 }}>
                      <summary className="kr-details-toggle">
                        <span style={{ fontSize: 11.5 }}>{t("relayDeploy.inlineToggleTitle")}</span>
                        <span>▾</span>
                      </summary>
                      <div style={{ marginTop: 8 }}>
                        <SelfHostedRelayQuickDeployCard
                          t={t}
                          language={language}
                          syncedAccessKey={privateKeyInput}
                          onSyncAccessKey={setPrivateKeyInput}
                          onSyncWsUrl={setPrivateNodeInput}
                          onShowToast={onShowToast}
                          compact
                        />
                      </div>
                    </details>
                  </>
                )}
              </Card>
              </SettingsDisclosure>

              <SettingsDisclosure icon={Route} title={t("desk.nodeHead")} hint={t("desk.nodeIntro")}>
                <Card className="overflow-visible p-5 shadow-none ring-0" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                <div
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    gap: 8,
                    flexWrap: "wrap",
                  }}
                >
                  <span style={{ fontSize: 14.5, fontWeight: 700 }}>{t("mobile.meRelaySection")}</span>
                  <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                    <Button
                      type="button"
                      variant="outline" size="sm"
                      onClick={() => setImportRelayModalOpen(true)}
                    >
                      {t("relaySync.importCodeBtn")}
                    </Button>
                    <Button
                      type="button"
                      variant="outline" size="sm"
                      disabled={selfHostedNodes.length === 0}
                      onClick={() => {
                        setExportSelectedNodeIds(null);
                        setExportRelayModalOpen(true);
                      }}
                    >
                      {t("relaySync.exportCodeBtn")}
                    </Button>
                    <Button
                      type="button"
                      size="sm"
                      onClick={() => setAddSelfHostedModalOpen(true)}
                    >
                      + {t("hosts.addSelfHostedBtn")}
                    </Button>
                  </div>
                </div>

                {/* Same-Account Multi-Device Opt-in Sync Panel */}
                {!account?.signed_in || account.trust_mode === "temporary" ? (
                  <div
                    style={{
                      padding: "9px 11px",
                      borderRadius: 9,
                      background: "var(--bg-elevated)",
                      border: "1px solid var(--border-subtle)",
                      fontSize: 11.5,
                      color: "var(--text-secondary)",
                      lineHeight: 1.5,
                    }}
                  >
                    {t("relaySync.offlineHint")}
                  </div>
                ) : (
                  <div
                    style={{
                      padding: "10px 12px",
                      borderRadius: 10,
                      background: "var(--bg-elevated)",
                      border: "1px solid var(--border-subtle)",
                      display: "flex",
                      flexDirection: "column",
                      gap: 8,
                    }}
                  >
                    {cloudE2eeNeedsUnlock && (
                      <div
                        style={{
                          padding: "9px 10px",
                          borderRadius: 8,
                          background: "var(--accent-soft)",
                          border: "1px solid var(--accent-border)",
                          display: "flex",
                          flexDirection: "column",
                          gap: 7,
                        }}
                      >
                        <div style={{ fontSize: 12, fontWeight: 700, color: "var(--text-strong)" }}>
                          {t("relaySync.unlockBannerTitle")}
                        </div>
                        <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                          <Input
                            type="password"
                            style={{ flex: 1, minWidth: 160, height: 32, minHeight: 32, fontSize: 12 }}
                            value={unlockPassphraseDraft}
                            onChange={(e) => setUnlockPassphraseDraft(e.target.value)}
                            placeholder={t("relaySync.passphraseUnlockPlaceholder")}
                            onKeyDown={(e) => {
                              if (
                                e.key === "Enter" &&
                                unlockPassphraseDraft.trim() &&
                                !unlockBusy &&
                                onUnlockCloudRelaySync
                              ) {
                                setUnlockBusy(true);
                                void onUnlockCloudRelaySync(unlockPassphraseDraft.trim())
                                  .then((ok) => {
                                    if (ok) setUnlockPassphraseDraft("");
                                  })
                                  .finally(() => setUnlockBusy(false));
                              }
                            }}
                          />
                          <Button
                            type="button"
                            size="sm"
                            style={{ height: 32, minHeight: 32, fontSize: 12 }}
                            disabled={unlockBusy || !unlockPassphraseDraft.trim()}
                            onClick={() => {
                              if (!onUnlockCloudRelaySync || !unlockPassphraseDraft.trim()) return;
                              setUnlockBusy(true);
                              void onUnlockCloudRelaySync(unlockPassphraseDraft.trim())
                                .then((ok) => {
                                  if (ok) setUnlockPassphraseDraft("");
                                })
                                .finally(() => setUnlockBusy(false));
                            }}
                          >
                            {t("relaySync.unlockBtn")}
                          </Button>
                        </div>
                      </div>
                    )}

                    <label
                      style={{
                        display: "flex",
                        alignItems: "flex-start",
                        justifyContent: "space-between",
                        gap: 10,
                        cursor: "pointer",
                        userSelect: "none",
                      }}
                    >
                      <span style={{ display: "flex", flexDirection: "column", gap: 2 }}>
                        <span style={{ fontSize: 12.5, fontWeight: 700, color: "var(--text-strong)" }}>
                          {t("relaySync.enableTitle")}
                        </span>
                        <span style={{ fontSize: 11.5, color: "var(--text-secondary)", lineHeight: 1.45 }}>
                          {t("relaySync.enableDesc")}
                        </span>
                      </span>
                      <Switch
                        checked={relaySyncEnabled}
                        onCheckedChange={(checked) => {
                          void onUpdateRelaySyncSettings?.({ enabled: checked });
                        }}
                      />
                    </label>

                    {relaySyncEnabled && (
                      <>
                        <RadioGroup
                          name="kuku-relay-sync-mode"
                          aria-label={t("desk.syncContent")}
                          value={relaySyncIncludeKeys ? "keys" : "metadata"}
                          onValueChange={next => {
                            void onUpdateRelaySyncSettings?.({ includeKeys: next === "keys" });
                          }}
                          className="gap-2 border-t border-border pt-2"
                        >
                          <label
                            style={{
                              display: "flex",
                              alignItems: "flex-start",
                              gap: 8,
                              cursor: "pointer",
                              userSelect: "none",
                            }}
                          >
                            <RadioGroupItem value="keys" className="mt-0.5" />
                            <span style={{ display: "flex", flexDirection: "column", gap: 2, flex: 1 }}>
                              <span style={{ fontSize: 12, fontWeight: 600, color: "var(--text-strong)" }}>
                                {t("relaySync.modeE2eeTitle")}
                              </span>
                              <span style={{ fontSize: 11, color: "var(--text-secondary)", lineHeight: 1.4 }}>
                                {t("relaySync.modeE2eeDesc")}
                              </span>
                            </span>
                          </label>

                          {relaySyncIncludeKeys && (
                            <div
                              style={{
                                marginLeft: 20,
                                display: "flex",
                                flexDirection: "column",
                                gap: 6,
                              }}
                            >
                              <div style={{ fontSize: 11, color: hasRelaySyncPassphrase ? "var(--online-text)" : "var(--text-secondary)" }}>
                                {hasRelaySyncPassphrase
                                  ? t("relaySync.passphraseReadyHint")
                                  : t("relaySync.passphraseMissingHint")}
                              </div>
                              <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                                <Input
                                  type="password"
                                  style={{ flex: 1, minWidth: 160, height: 30, minHeight: 30, fontSize: 12 }}
                                  value={syncPassphraseDraft}
                                  onChange={(e) => setSyncPassphraseDraft(e.target.value)}
                                  placeholder={t("relaySync.passphrasePlaceholder")}
                                />
                                <Button
                                  type="button"
                                  size="sm"
                                  style={{ height: 30, minHeight: 30, fontSize: 11.5 }}
                                  disabled={!syncPassphraseDraft.trim()}
                                  onClick={() => {
                                    const clean = syncPassphraseDraft.trim();
                                    if (!clean) return;
                                    void Promise.resolve(
                                      onUpdateRelaySyncSettings?.({
                                        enabled: true,
                                        includeKeys: true,
                                        passphrase: clean,
                                      })
                                    ).then(() => {
                                      setSyncPassphraseDraft("");
                                    });
                                  }}
                                >
                                  {t("relaySync.savePassphraseBtn")}
                                </Button>
                              </div>
                            </div>
                          )}

                          <label
                            style={{
                              display: "flex",
                              alignItems: "flex-start",
                              gap: 8,
                              cursor: "pointer",
                              userSelect: "none",
                            }}
                          >
                            <RadioGroupItem value="metadata" className="mt-0.5" />
                            <span style={{ display: "flex", flexDirection: "column", gap: 2, flex: 1 }}>
                              <span style={{ fontSize: 12, fontWeight: 600, color: "var(--text-strong)" }}>
                                {t("relaySync.modeMetadataOnlyTitle")}
                              </span>
                              <span style={{ fontSize: 11, color: "var(--text-secondary)", lineHeight: 1.4 }}>
                                {t("relaySync.modeMetadataOnlyDesc")}
                              </span>
                            </span>
                          </label>
                        </RadioGroup>
                        <div style={{ display: "flex", justifyContent: "flex-end" }}>
                          <Button
                            type="button"
                            variant="outline" size="sm" className="text-destructive hover:text-destructive"
                            style={{ height: 26, minHeight: 26, padding: "0 10px", fontSize: 11 }}
                            onClick={() => {
                              void onUpdateRelaySyncSettings?.({
                                enabled: false,
                                wipeCloudCopy: true,
                              });
                            }}
                          >
                            {t("relaySync.disableAndWipeCloudBtn")}
                          </Button>
                        </div>
                      </>
                    )}

                    {!relaySyncEnabled && hasCloudRelaySyncEnvelope && (
                      <div style={{ display: "flex", justifyContent: "flex-end" }}>
                        <Button
                          type="button"
                          variant="outline" size="sm" className="text-destructive hover:text-destructive"
                          style={{ height: 26, minHeight: 26, padding: "0 10px", fontSize: 11 }}
                          onClick={() => {
                            void onUpdateRelaySyncSettings?.({
                              enabled: false,
                              wipeCloudCopy: true,
                            });
                          }}
                        >
                          {t("relaySync.wipeCloudOnlyBtn")}
                        </Button>
                      </div>
                    )}
                  </div>
                )}

                {/* Per-Device Self-Hosted Relay Priority Selector & Saved Node Cards */}
                {(() => {
                  const hasPrivateCloud = Boolean(privateCloud?.enabled && privateCloud?.ws_url);
                  const hasAnySelfHosted = selfHostedNodes.length > 0 || hasPrivateCloud;
                  const effectiveSelfHostedSelectVal =
                    !hasAnySelfHosted
                      ? ""
                      : selectedSelfHostedId === OFFICIAL_RELAY_OVERRIDE_ID
                        ? OFFICIAL_RELAY_OVERRIDE_ID
                        : selectedSelfHostedId === "private-cloud" && hasPrivateCloud
                          ? "private-cloud"
                          : selfHostedNodes.some((s) => s.id === selectedSelfHostedId)
                            ? selectedSelfHostedId
                            : (selfHostedNodes.find((s) =>
                                Boolean(s.access_token && s.access_token.trim())
                              )?.id ??
                              selfHostedNodes[0]?.id ??
                              (hasPrivateCloud ? "private-cloud" : ""));

                  const handleUpdateNodeField = (patch: {
                    id: string;
                    accessToken?: string | null;
                    clearAccessToken?: boolean;
                    connectionMode?: RelayConnectionMode;
                    linkMode?: RelayLinkMode;
                  }) => {
                    if (onUpdateSelfHostedRelay) {
                      void onUpdateSelfHostedRelay(patch);
                      return;
                    }
                    if (patch.linkMode && onUpdateSelfHostedRelayLinkMode) {
                      onUpdateSelfHostedRelayLinkMode(patch.id, patch.linkMode);
                    }
                  };

                  return (
                    <>
                      <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                        <span style={{ fontSize: 12, fontWeight: 600, color: "var(--text-secondary)" }}>
                          {t("hosts.selfHostedSelectLabel")}
                        </span>
                        <KrSelect
                          className="kr-input"
                          ariaLabel={t("hosts.selfHostedSelectLabel")}
                          value={effectiveSelfHostedSelectVal}
                          onChange={(val) => setSelectedSelfHostedId(val)}
                          options={
                            !hasAnySelfHosted
                              ? [{ value: "", label: t("hosts.selfHostedDisabledOpt") }]
                              : [
                                  ...selfHostedNodes.map((sh) => ({
                                    value: sh.id,
                                    label: sh.name,
                                  })),
                                  ...(hasPrivateCloud
                                    ? [
                                        {
                                          value: "private-cloud",
                                          label: `${t("hosts.privateCloudTitle")} (${privateCloud?.ws_url})`,
                                        },
                                      ]
                                    : []),
                                  {
                                    value: OFFICIAL_RELAY_OVERRIDE_ID,
                                    label: t("hosts.selfHostedOfficialOverrideOpt"),
                                  },
                                ]
                          }
                        />
                      </div>

                      {selfHostedNodes.map((sh) => {
                        const httpsAddr =
                          sh.https_url ??
                          sh.ws_url
                            .replace(/^wss:\/\//i, "https://")
                            .replace(/^ws:\/\//i, "http://");
                        const modeVal: RelayLinkMode = sh.link_mode ?? "auto";
                        const connModeVal: RelayConnectionMode =
                          sh.connection_mode === "relay_only" ? "relay_only" : "auto";
                        const hasKey = Boolean(sh.access_token && sh.access_token.trim());
                        const isDeviceDefault = sh.id === effectiveSelfHostedSelectVal;
                        const isEditingKey = editingKeyNodeId === sh.id;

                        return (
                          <div
                            key={sh.id}
                            style={{
                              display: "flex",
                              flexDirection: "column",
                              gap: 6,
                              padding: "9px 11px",
                              borderRadius: 9,
                              background: "var(--bg-elevated)",
                              border: isDeviceDefault
                                ? "1px solid var(--accent-border)"
                                : "1px solid var(--border-subtle)",
                              fontSize: 12,
                              color: "var(--text-secondary)",
                            }}
                          >
                            <div
                              style={{
                                display: "flex",
                                alignItems: "center",
                                justifyContent: "space-between",
                                gap: 6,
                                flexWrap: "wrap",
                              }}
                            >
                              <div
                                style={{
                                  display: "flex",
                                  alignItems: "center",
                                  gap: 6,
                                  flexWrap: "wrap",
                                  minWidth: 0,
                                }}
                              >
                                <span
                                  style={{
                                    fontWeight: 700,
                                    color: "var(--text-strong)",
                                    overflow: "hidden",
                                    textOverflow: "ellipsis",
                                  }}
                                >
                                  {sh.name}
                                </span>
                                {isDeviceDefault && (
                                  <span
                                    style={{
                                      fontSize: 10.5,
                                      fontWeight: 700,
                                      padding: "1px 7px",
                                      borderRadius: 999,
                                      background: "rgba(16, 185, 129, 0.14)",
                                      color: "var(--online-text)",
                                    }}
                                  >
                                    {t("relaySync.activeOnDeviceBadge")}
                                  </span>
                                )}
                                <span
                                  style={{
                                    fontSize: 10.5,
                                    fontWeight: 600,
                                    padding: "1px 7px",
                                    borderRadius: 999,
                                    background: hasKey
                                      ? "var(--accent-soft)"
                                      : "rgba(245, 158, 11, 0.16)",
                                    color: hasKey ? "var(--accent-text)" : "#d97706",
                                  }}
                                >
                                  {hasKey
                                    ? t("relaySync.keyConfiguredBadge")
                                    : t("relaySync.keyMissingBadge")}
                                </span>
                              </div>

                              <Button
                                type="button"
                                variant="outline" size="sm" className="text-destructive hover:text-destructive"
                                style={{ height: 24, minHeight: 24, padding: "0 8px", flexShrink: 0 }}
                                onClick={() => onRemoveSelfHostedRelay(sh.id)}
                              >
                                ×
                              </Button>
                            </div>

                            <div
                              style={{
                                fontSize: 11,
                                color: "var(--text-muted)",
                                wordBreak: "break-all",
                                fontFamily: "ui-monospace, SFMono-Regular, monospace",
                              }}
                            >
                              {modeVal === "auto" ? sh.ws_url : `${httpsAddr} (${sh.ws_url})`}
                            </div>

                            <div
                              style={{
                                display: "flex",
                                alignItems: "center",
                                justifyContent: "space-between",
                                gap: 6,
                                flexWrap: "wrap",
                              }}
                            >
                              <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                                <KrSelect
                                  className="kr-input"
                                  style={{
                                    height: 26,
                                    minHeight: 26,
                                    fontSize: 11,
                                    padding: "0 6px",
                                    width: "auto",
                                  }}
                                  ariaLabel={t("desk.relayConnectionMode")}
                                  value={connModeVal}
                                  onChange={(val) =>
                                    handleUpdateNodeField({
                                      id: sh.id,
                                      connectionMode: val as RelayConnectionMode,
                                    })
                                  }
                                  options={[
                                    { value: "auto", label: t("hosts.relayConnModeAutoShort") },
                                    { value: "relay_only", label: t("hosts.relayConnModeRelayOnlyShort") },
                                  ]}
                                />

                                {isWebControllerRuntime() && (
                                  <KrSelect
                                    className="kr-input"
                                    style={{
                                      height: 26,
                                      minHeight: 26,
                                      fontSize: 11,
                                      padding: "0 6px",
                                      width: "auto",
                                    }}
                                    ariaLabel={t("hosts.relayLinkModeLabel")}
                                    value={modeVal}
                                    onChange={(val) =>
                                      handleUpdateNodeField({
                                        id: sh.id,
                                        linkMode: val as RelayLinkMode,
                                      })
                                    }
                                    options={[
                                      { value: "auto", label: t("hosts.relayLinkModeAuto") },
                                      { value: "https_stream", label: t("hosts.relayLinkModeHttpsStream") },
                                      { value: "https_poll", label: t("hosts.relayLinkModeHttpsPoll") },
                                    ]}
                                  />
                                )}
                              </div>

                              <div style={{ display: "flex", alignItems: "center", gap: 5, flexWrap: "wrap" }}>
                                {!isDeviceDefault && (
                                  <Button
                                    type="button"
                                    variant="outline" size="sm"
                                    style={{ height: 25, minHeight: 25, padding: "0 8px", fontSize: 11 }}
                                    onClick={() => setSelectedSelfHostedId(sh.id)}
                                  >
                                    {t("relaySync.setAsDeviceDefaultBtn")}
                                  </Button>
                                )}
                                <Button
                                  type="button"
                                  variant="outline" size="sm"
                                  style={{ height: 25, minHeight: 25, padding: "0 8px", fontSize: 11 }}
                                  onClick={() => {
                                    if (isEditingKey) {
                                      setEditingKeyNodeId(null);
                                      setEditingKeyDraft("");
                                    } else {
                                      setEditingKeyNodeId(sh.id);
                                      setEditingKeyDraft(sh.access_token ?? "");
                                    }
                                  }}
                                >
                                  {hasKey
                                    ? t("relaySync.editKeyBtn")
                                    : t("relaySync.fillLocalKeyBtn")}
                                </Button>
                                <Button
                                  type="button"
                                  variant="outline" size="sm"
                                  style={{ height: 25, minHeight: 25, padding: "0 8px", fontSize: 11 }}
                                  onClick={() => {
                                    try {
                                      const quick = encodeRelayQuickCode([sh]);
                                      void copyTextSafe(quick).then((ok) => {
                                        if (ok) {
                                          onShowToast?.(t("relayDeploy.quickCodeCopiedToast"));
                                        }
                                      });
                                    } catch (err) {
                                      onShowToast?.(String(err));
                                    }
                                  }}
                                >
                                  {t("relaySync.copyNodeCodeBtn")}
                                </Button>
                                <Button
                                  type="button"
                                  variant="outline" size="sm"
                                  style={{ height: 25, minHeight: 25, padding: "0 8px", fontSize: 11 }}
                                  onClick={() => {
                                    setExportSelectedNodeIds([sh.id]);
                                    setExportRelayModalOpen(true);
                                  }}
                                >
                                  {t("relaySync.exportCodeBtn")}
                                </Button>
                              </div>
                            </div>

                            {isEditingKey && (
                              <div
                                style={{
                                  display: "flex",
                                  gap: 6,
                                  paddingTop: 4,
                                  borderTop: "1px solid var(--border-subtle)",
                                }}
                              >
                                <Input
                                  type="password"
                                  style={{ flex: 1, height: 28, minHeight: 28, fontSize: 11.5 }}
                                  value={editingKeyDraft}
                                  onChange={(e) => setEditingKeyDraft(e.target.value)}
                                  placeholder={t("relayDeploy.accessKeyPlaceholder")}
                                />
                                <Button
                                  type="button"
                                  size="sm"
                                  style={{ height: 28, minHeight: 28, padding: "0 10px", fontSize: 11.5 }}
                                  onClick={() => {
                                    const clean = editingKeyDraft.trim();
                                    handleUpdateNodeField({
                                      id: sh.id,
                                      accessToken: clean || null,
                                      clearAccessToken: !clean,
                                    });
                                    setEditingKeyNodeId(null);
                                    setEditingKeyDraft("");
                                  }}
                                >
                                  {t("relaySync.saveLocalKeyBtn")}
                                </Button>
                                <Button
                                  type="button"
                                  variant="outline" size="sm"
                                  style={{ height: 28, minHeight: 28, padding: "0 8px", fontSize: 11.5 }}
                                  onClick={() => {
                                    setEditingKeyNodeId(null);
                                    setEditingKeyDraft("");
                                  }}
                                >
                                  {t("app.cancel")}
                                </Button>
                              </div>
                            )}
                          </div>
                        );
                      })}
                    </>
                  );
                })()}

                <div
                  style={{
                    display: "flex",
                    flexDirection: "column",
                    gap: 4,
                    paddingTop: 6,
                    borderTop: "1px solid var(--border-subtle)",
                  }}
                >
                  <span style={{ fontSize: 12, fontWeight: 600, color: "var(--text-secondary)" }}>
                    {t("hosts.officialNodeSelectLabel")}
                  </span>
                  <KrSelect
                    className="kr-input"
                    ariaLabel={t("hosts.officialNodeSelectLabel")}
                    value={selectedOfficialNodeId}
                    onChange={(val) => setSelectedOfficialNodeId(val)}
                    onOpen={() => onRefreshOfficialNodes?.()}
                    options={[
                      { value: "", label: t("hosts.officialNodeAuto") },
                      ...officialNodes.map((node) => {
                        const protoTag = node.supports_http_tunnel
                          ? "WSS + HTTPS"
                          : node.ws_url.toLowerCase().startsWith("wss://")
                            ? "WSS"
                            : "WS";
                        return {
                          value: node.node_id,
                          label: `${node.display_name} (${node.region}) · ${protoTag}`,
                        };
                      }),
                    ]}
                  />
                  {isWebControllerRuntime() && officialNodes.length === 0 && (
                    <span style={{ fontSize: 11.5, color: "var(--text-muted)", lineHeight: 1.45 }}>
                      {t("hosts.officialNodeWebBuiltinHint")}
                    </span>
                  )}
                  {selectedOfficialNodeId &&
                    (() => {
                      const pickedOfficial = officialNodes.find(
                        (n) => n.node_id === selectedOfficialNodeId
                      );
                      if (!pickedOfficial) return null;
                      const httpsEndpoint =
                        pickedOfficial.https_url ??
                        (pickedOfficial.ws_url.toLowerCase().startsWith("wss://")
                          ? `https://${pickedOfficial.ws_url.slice("wss://".length)}`
                          : null);
                      return (
                        <div
                          style={{
                            fontSize: 11.5,
                            color: "var(--text-secondary)",
                            wordBreak: "break-all",
                            display: "flex",
                            flexDirection: "column",
                            gap: 2,
                          }}
                        >
                          <span>WS: {pickedOfficial.ws_url}</span>
                          {httpsEndpoint && <span>HTTPS: {httpsEndpoint}</span>}
                        </div>
                      );
                    })()}
                </div>

                <label
                  style={{
                    display: "flex",
                    alignItems: "flex-start",
                    justifyContent: "space-between",
                    gap: 10,
                    marginTop: 4,
                    paddingTop: 8,
                    borderTop: "1px solid var(--border-subtle)",
                    cursor: "pointer",
                  }}
                >
                  <span style={{ display: "flex", flexDirection: "column", gap: 2 }}>
                    <span style={{ fontSize: 13, fontWeight: 600 }}>
                      {t("hosts.preferOfficialRelayTitle")}
                    </span>
                    <span style={{ fontSize: 11.5, color: "var(--text-secondary)", lineHeight: 1.45 }}>
                      {t("hosts.preferOfficialRelayDesc")}
                    </span>
                  </span>
                  <Switch
                    checked={preferOfficialRelayOnly}
                    onCheckedChange={(checked) => handleTogglePreferOfficialRelayOnly(checked)}
                  />
                </label>
              </Card>
              </SettingsDisclosure>

              {/* Network Proxy Settings Card */}
              <SettingsDisclosure icon={Network} title={t("desk.proxyHead")} hint={t("desk.proxyIntro")}>
                <Card className="overflow-visible p-5 shadow-none ring-0" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                <div
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    gap: 8,
                    flexWrap: "wrap",
                  }}
                >
                  <span style={{ fontSize: 14.5, fontWeight: 700 }}>{t("networkProxy.title")}</span>
                  {!isWebControllerRuntime() && (
                    <span
                      style={{
                        fontSize: 11,
                        fontWeight: 600,
                        padding: "2px 8px",
                        borderRadius: 999,
                        background:
                          proxyMode === "custom"
                            ? "var(--accent-soft)"
                            : proxyMode === "direct"
                              ? "rgba(148, 163, 184, 0.16)"
                              : detectedSystemProxy
                                ? "rgba(16, 185, 129, 0.14)"
                                : "var(--bg-elevated)",
                        color:
                          proxyMode === "custom"
                            ? "var(--accent-text)"
                            : proxyMode === "system" && detectedSystemProxy
                              ? "var(--online-text)"
                              : "var(--text-secondary)",
                        border: "1px solid var(--border-subtle)",
                      }}
                    >
                      {proxyMode === "system"
                        ? t("networkProxy.modeSystem")
                        : proxyMode === "custom"
                          ? t("networkProxy.modeCustom")
                          : t("networkProxy.modeDirect")}
                    </span>
                  )}
                </div>

                {isWebControllerRuntime() ? (
                  <div style={{ fontSize: 12, color: "var(--text-secondary)", lineHeight: 1.5 }}>
                    {t("networkProxy.webControllerNote")}
                  </div>
                ) : (
                  <>
                    <div style={{ fontSize: 12, color: "var(--text-secondary)", lineHeight: 1.5 }}>
                      {t("networkProxy.desc")}
                    </div>

                    {/* 3-Mode Selector */}
                    <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                      {(
                        [
                          { id: "system", label: t("networkProxy.modeSystem") },
                          { id: "custom", label: t("networkProxy.modeCustom") },
                          { id: "direct", label: t("networkProxy.modeDirect") },
                        ] as const
                      ).map((opt) => {
                        const active = proxyMode === opt.id;
                        return (
                          <Button
                            key={opt.id}
                            type="button"
                            variant="outline" size="sm"
                            disabled={proxySaving}
                            style={{
                              flex: "1 1 130px",
                              minHeight: 34,
                              fontWeight: active ? 700 : 500,
                              background: active ? "var(--accent-soft)" : "var(--bg-elevated)",
                              color: active ? "var(--accent-text)" : "var(--text-strong)",
                              borderColor: active ? "var(--accent-border)" : "var(--border-subtle)",
                            }}
                            onClick={() => {
                              setProxyMode(opt.id);
                              setProxyError(null);
                              setProxyTestResult(null);
                              setProxySavedNotice(false);
                              if (opt.id === "direct" || opt.id === "system") {
                                setProxyDirty(false);
                                void handleSaveNetworkProxy(opt.id);
                              } else {
                                setProxyDirty(true);
                              }
                            }}
                          >
                            {opt.label}
                          </Button>
                        );
                      })}
                    </div>

                    {/* System mode detected proxy pill */}
                    {proxyMode === "system" && (
                      <div
                        style={{
                          display: "flex",
                          alignItems: "center",
                          justifyContent: "space-between",
                          gap: 8,
                          flexWrap: "wrap",
                          padding: "8px 10px",
                          borderRadius: 9,
                          background: "var(--bg-elevated)",
                          border: "1px solid var(--border-subtle)",
                          fontSize: 12,
                        }}
                      >
                        <div
                          style={{
                            display: "flex",
                            alignItems: "center",
                            gap: 6,
                            minWidth: 0,
                            flexWrap: "wrap",
                          }}
                        >
                          <span
                            style={{
                              width: 7,
                              height: 7,
                              borderRadius: 999,
                              flexShrink: 0,
                              background: detectedSystemProxy
                                ? "var(--online)"
                                : "var(--text-muted)",
                            }}
                          />
                          {detectedSystemProxy ? (
                            <>
                              <span style={{ color: "var(--text-secondary)" }}>
                                {t("networkProxy.detectedLabel")}:
                              </span>
                              <span
                                style={{
                                  fontFamily: "ui-monospace, SFMono-Regular, monospace",
                                  fontWeight: 600,
                                  color: "var(--text-strong)",
                                  wordBreak: "break-all",
                                }}
                              >
                                {detectedSystemProxy}
                              </span>
                            </>
                          ) : (
                            <span style={{ color: "var(--text-muted)" }}>
                              {t("networkProxy.detectedNone")}
                            </span>
                          )}
                        </div>
                        <Button
                          type="button"
                          variant="outline" size="sm"
                          style={{ height: 24, minHeight: 24, padding: "0 8px", fontSize: 11 }}
                          onClick={() => refreshNetworkProxySettings(false)}
                        >
                          {t("networkProxy.refreshSystemBtn")}
                        </Button>
                      </div>
                    )}

                    {/* Direct mode confirmation & OS TUN/VPN note */}
                    {proxyMode === "direct" && (
                      <div
                        style={{
                          display: "flex",
                          flexDirection: "column",
                          gap: 4,
                          padding: "9px 11px",
                          borderRadius: 9,
                          background: "var(--bg-elevated)",
                          border: "1px solid var(--border-subtle)",
                          fontSize: 12,
                          lineHeight: 1.5,
                        }}
                      >
                        <div
                          style={{
                            display: "flex",
                            alignItems: "center",
                            gap: 6,
                            fontWeight: 600,
                            color: "var(--text-strong)",
                          }}
                        >
                          <span
                            style={{
                              width: 7,
                              height: 7,
                              borderRadius: 999,
                              flexShrink: 0,
                              background: "var(--online)",
                            }}
                          />
                          <span>{t("networkProxy.directStatusTitle")}</span>
                        </div>
                        <span style={{ color: "var(--text-secondary)", fontSize: 11.5 }}>
                          {t("networkProxy.directStatusDesc")}
                        </span>
                      </div>
                    )}

                    {/* Custom mode URL input */}
                    {proxyMode === "custom" && (
                      <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                        <span
                          style={{
                            fontSize: 12,
                            fontWeight: 600,
                            color: "var(--text-secondary)",
                          }}
                        >
                          {t("networkProxy.customUrlLabel")}
                        </span>
                        <Input
                          value={proxyCustomUrl}
                          onChange={(e) => {
                            setProxyCustomUrl(e.target.value);
                            setProxyDirty(true);
                            setProxyError(null);
                            setProxySavedNotice(false);
                          }}
                          placeholder={t("networkProxy.customUrlPlaceholder")}
                          autoComplete="off"
                          spellCheck={false}
                        />
                        <span
                          style={{
                            fontSize: 11.5,
                            color: "var(--text-muted)",
                            lineHeight: 1.45,
                          }}
                        >
                          {t("networkProxy.customUrlHint")}
                        </span>
                      </div>
                    )}

                    {/* Control-plane-only toggle & Bypass Hosts (system + custom) */}
                    {proxyMode !== "direct" && (
                      <>
                        <label
                          style={{
                            display: "flex",
                            alignItems: "flex-start",
                            justifyContent: "space-between",
                            gap: 10,
                            paddingTop: 6,
                            borderTop: "1px solid var(--border-subtle)",
                            cursor: "pointer",
                          }}
                        >
                          <span style={{ display: "flex", flexDirection: "column", gap: 2 }}>
                            <span style={{ fontSize: 12.5, fontWeight: 600 }}>
                              {t("networkProxy.controlPlaneOnlyTitle")}
                            </span>
                            <span
                              style={{
                                fontSize: 11.5,
                                color: "var(--text-secondary)",
                                lineHeight: 1.45,
                              }}
                            >
                              {t("networkProxy.controlPlaneOnlyDesc")}
                            </span>
                          </span>
                          <Switch
                            checked={proxyControlPlaneOnly}
                            onCheckedChange={(checked) => {
                              setProxyControlPlaneOnly(checked);
                              setProxyDirty(true);
                              setProxySavedNotice(false);
                            }}
                          />
                        </label>

                        <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                          <span
                            style={{
                              fontSize: 12,
                              fontWeight: 600,
                              color: "var(--text-secondary)",
                            }}
                          >
                            {t("networkProxy.bypassHostsLabel")}
                          </span>
                          <Input
                            value={proxyBypassHosts}
                            onChange={(e) => {
                              setProxyBypassHosts(e.target.value);
                              setProxyDirty(true);
                              setProxySavedNotice(false);
                            }}
                            placeholder={t("networkProxy.bypassHostsPlaceholder")}
                            autoComplete="off"
                            spellCheck={false}
                          />
                          <span
                            style={{
                              fontSize: 11.5,
                              color: "var(--text-muted)",
                              lineHeight: 1.45,
                            }}
                          >
                            {t("networkProxy.bypassHostsHint")}
                          </span>
                        </div>
                      </>
                    )}

                    {/* Action Row */}
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        gap: 8,
                        flexWrap: "wrap",
                        paddingTop: 2,
                      }}
                    >
                      <Button
                        type="button"
                        variant="outline" size="sm"
                        disabled={
                          proxyTesting ||
                          proxySaving ||
                          (proxyMode === "custom" && !proxyCustomUrl.trim())
                        }
                        onClick={() => void handleTestNetworkProxy()}
                      >
                        {proxyTesting
                          ? t("networkProxy.testingBtn")
                          : t("networkProxy.testBtn")}
                      </Button>
                      <Button
                        type="button"
                        size="sm"
                        style={{ flex: 1 }}
                        disabled={
                          proxySaving ||
                          (proxyMode === "custom" && !proxyCustomUrl.trim())
                        }
                        onClick={() => void handleSaveNetworkProxy()}
                      >
                        {proxySaving
                          ? t("networkProxy.savingBtn")
                          : t("networkProxy.saveBtn")}
                      </Button>
                    </div>

                    {/* Inline Test Result / Error / Saved Status Badge */}
                    {proxyError && (
                      <div
                        style={{
                          padding: "8px 10px",
                          borderRadius: 9,
                          background: "rgba(239, 68, 68, 0.12)",
                          border: "1px solid rgba(239, 68, 68, 0.35)",
                          fontSize: 12,
                          color: "#ef4444",
                          lineHeight: 1.45,
                          wordBreak: "break-word",
                        }}
                      >
                        {proxyError}
                      </div>
                    )}

                    {proxyTestResult && (
                      <div
                        style={{
                          padding: "8px 10px",
                          borderRadius: 9,
                          background: proxyTestResult.ok
                            ? "rgba(16, 185, 129, 0.12)"
                            : "rgba(245, 158, 11, 0.12)",
                          border: proxyTestResult.ok
                            ? "1px solid rgba(16, 185, 129, 0.35)"
                            : "1px solid rgba(245, 158, 11, 0.35)",
                          display: "flex",
                          flexDirection: "column",
                          gap: 3,
                          fontSize: 12,
                          lineHeight: 1.45,
                        }}
                      >
                        <div
                          style={{
                            display: "flex",
                            alignItems: "center",
                            gap: 8,
                            flexWrap: "wrap",
                            fontWeight: 700,
                            color: proxyTestResult.ok ? "var(--online-text)" : "#d97706",
                          }}
                        >
                          <span>
                            {proxyTestResult.ok
                              ? t("networkProxy.testOkSummary", {
                                  ms: proxyTestResult.latencyMs,
                                })
                              : t("networkProxy.testFailSummary", {
                                  ms: proxyTestResult.latencyMs,
                                })}
                          </span>
                          {proxyTestResult.httpStatus != null && (
                            <span
                              style={{
                                fontSize: 11,
                                fontWeight: 600,
                                fontFamily: "ui-monospace, SFMono-Regular, monospace",
                                opacity: 0.9,
                              }}
                            >
                              HTTP {proxyTestResult.httpStatus}
                            </span>
                          )}
                          {proxyTestResult.connectTunnelOk != null && (
                            <span style={{ fontSize: 11, fontWeight: 600 }}>
                              ·{" "}
                              {proxyTestResult.connectTunnelOk
                                ? t("networkProxy.testConnectOk")
                                : t("networkProxy.testConnectFail")}
                            </span>
                          )}
                        </div>
                        <div
                          style={{
                            fontSize: 11.5,
                            color: "var(--text-secondary)",
                            wordBreak: "break-all",
                          }}
                        >
                          {proxyTestResult.effectiveProxyDisplay
                            ? t("networkProxy.testViaProxy", {
                                proxy: proxyTestResult.effectiveProxyDisplay,
                              })
                            : t("networkProxy.testDirect")}
                        </div>
                        {proxyTestResult.error && (
                          <div
                            style={{
                              fontSize: 11.5,
                              color: "#ef4444",
                              wordBreak: "break-word",
                            }}
                          >
                            {proxyTestResult.error}
                          </div>
                        )}
                      </div>
                    )}

                    {proxySavedNotice && !proxyError && (
                      <div
                        style={{
                          fontSize: 11.5,
                          color: "var(--online-text)",
                          fontWeight: 600,
                        }}
                      >
                        ✓ {t("networkProxy.savedToast")}
                      </div>
                    )}
                  </>
                )}
              </Card>
              </SettingsDisclosure>

              {/* LAN & P2P Direct Encryption Card (always expanded) */}
              {renderDirectEncryptionCard()}

              {/* Connection Route & Anti-Carrier QoS Card */}
              <SettingsDisclosure
                icon={Route}
                title={t("relayQoS.disclosureTitle")}
                hint={t("relayQoS.disclosureHint")}
                defaultOpen={
                  connectionRouteMode === "force_relay" ||
                  relayTransportMode === "tcp_ws_only" ||
                  relayDisableDscp
                }
              >
                <Card className="overflow-visible p-5 shadow-none ring-0" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                  <div>
                    <div style={{ fontSize: 13.5, fontWeight: 700, color: "var(--text-strong)" }}>
                      {t("relayQoS.routeModeTitle")}
                    </div>
                    <div style={{ fontSize: 11.5, color: "var(--text-secondary)", lineHeight: 1.45, marginTop: 2 }}>
                      {t("relayQoS.routeModeDesc")}
                    </div>
                  </div>
                  <div
                    style={{
                      display: "grid",
                      gridTemplateColumns: "repeat(auto-fit, minmax(min(100%, 200px), 1fr))",
                      gap: 8,
                    }}
                  >
                    {(
                      [
                        {
                          mode: "p2p_first" as ConnectionRouteMode,
                          title: t("relayQoS.routeP2pFirstTitle"),
                          desc: t("relayQoS.routeP2pFirstDesc"),
                        },
                        {
                          mode: "force_relay" as ConnectionRouteMode,
                          title: t("relayQoS.routeForceRelayTitle"),
                          desc: t("relayQoS.routeForceRelayDesc"),
                        },
                      ] as const
                    ).map((opt) => {
                      const active = connectionRouteMode === opt.mode;
                      return (
                        <Button
                          key={opt.mode}
                          type="button"
                          variant={active ? "default" : "outline"}
                          aria-pressed={active}
                          style={{
                            height: "auto",
                            padding: "9px 11px",
                            justifyContent: "flex-start",
                            textAlign: "left",
                            whiteSpace: "normal",
                            flexDirection: "column",
                            alignItems: "flex-start",
                            gap: 2,
                          }}
                          onClick={() =>
                            void handleSaveRouteAndRelayPrefs({ connectionRouteMode: opt.mode })
                          }
                        >
                          <span style={{ fontSize: 12.5, fontWeight: 700 }}>{opt.title}</span>
                          <span style={{ fontSize: 11, opacity: active ? 0.92 : 0.72, fontWeight: 400 }}>
                            {opt.desc}
                          </span>
                        </Button>
                      );
                    })}
                  </div>

                  <div style={{ paddingTop: 8, borderTop: "1px solid var(--border-subtle)" }}>
                    <div style={{ fontSize: 13, fontWeight: 700, color: "var(--text-strong)" }}>
                      {t("relayQoS.transportTitle")}
                    </div>
                    <div style={{ fontSize: 11.5, color: "var(--text-secondary)", lineHeight: 1.45, marginTop: 2 }}>
                      {t("relayQoS.transportDesc")}
                    </div>
                  </div>
                  <div
                    style={{
                      display: "grid",
                      gridTemplateColumns: "repeat(auto-fit, minmax(min(100%, 200px), 1fr))",
                      gap: 8,
                    }}
                  >
                    {(
                      [
                        {
                          mode: "auto" as RelayTransportMode,
                          title: t("relayQoS.transportAutoTitle"),
                          desc: t("relayQoS.transportAutoDesc"),
                        },
                        {
                          mode: "tcp_ws_only" as RelayTransportMode,
                          title: t("relayQoS.transportTcpWsOnlyTitle"),
                          desc: t("relayQoS.transportTcpWsOnlyDesc"),
                        },
                      ] as const
                    ).map((opt) => {
                      const active = relayTransportMode === opt.mode;
                      return (
                        <Button
                          key={opt.mode}
                          type="button"
                          variant={active ? "default" : "outline"}
                          aria-pressed={active}
                          style={{
                            height: "auto",
                            padding: "9px 11px",
                            justifyContent: "flex-start",
                            textAlign: "left",
                            whiteSpace: "normal",
                            flexDirection: "column",
                            alignItems: "flex-start",
                            gap: 2,
                          }}
                          onClick={() =>
                            void handleSaveRouteAndRelayPrefs({ relayTransportMode: opt.mode })
                          }
                        >
                          <span style={{ fontSize: 12.5, fontWeight: 700 }}>{opt.title}</span>
                          <span style={{ fontSize: 11, opacity: active ? 0.92 : 0.72, fontWeight: 400 }}>
                            {opt.desc}
                          </span>
                        </Button>
                      );
                    })}
                  </div>

                  <label
                    style={{
                      display: "flex",
                      alignItems: "flex-start",
                      justifyContent: "space-between",
                      gap: 10,
                      paddingTop: 8,
                      borderTop: "1px solid var(--border-subtle)",
                      cursor: "pointer",
                    }}
                  >
                    <span style={{ display: "flex", flexDirection: "column", gap: 2 }}>
                      <span style={{ fontSize: 12.5, fontWeight: 600 }}>
                        {t("relayQoS.disableDscpTitle")}
                      </span>
                      <span style={{ fontSize: 11.5, color: "var(--text-secondary)", lineHeight: 1.45 }}>
                        {t("relayQoS.disableDscpDesc")}
                      </span>
                    </span>
                    <Switch
                      checked={relayDisableDscp}
                      onCheckedChange={(checked) =>
                        void handleSaveRouteAndRelayPrefs({ relayDisableDscp: checked })
                      }
                    />
                  </label>
                </Card>
              </SettingsDisclosure>

              {/* Custom Bidirectional P2P Port & Manual Forwarding Card */}
              {!isWebControllerRuntime() && agentHostStatus?.supported && (
                <SettingsDisclosure
                  icon={Network}
                  title={t("p2pPort.disclosureTitle")}
                  hint={t("p2pPort.disclosureHint")}
                  defaultOpen={Boolean(
                    (agentHostStatus.custom_p2p_port ?? 0) > 0 ||
                      agentHostStatus.external_wan_host ||
                      agentHostStatus.enable_local_upnp
                  )}
                >
                  <Card className="overflow-visible p-5 shadow-none ring-0" style={{ display: "flex", flexDirection: "column", gap: 11 }}>
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 8,
                        flexWrap: "wrap",
                      }}
                    >
                      <span style={{ fontSize: 13.5, fontWeight: 700 }}>
                        {t("p2pPort.cardTitle")}
                      </span>
                      {agentHostStatus.listening && (
                        <span
                          style={{
                            fontSize: 11.5,
                            fontWeight: 600,
                            fontFamily: "ui-monospace, SFMono-Regular, monospace",
                            padding: "2px 8px",
                            borderRadius: 999,
                            background: "var(--bg-elevated)",
                            border: "1px solid var(--border-subtle)",
                          }}
                        >
                          {t("p2pPort.boundPortBadge", { port: agentHostStatus.krp_port || 17582 })}
                        </span>
                      )}
                    </div>
                    <div style={{ fontSize: 11.5, color: "var(--text-secondary)", lineHeight: 1.5 }}>
                      {t("p2pPort.bidirectionalDesc")}
                    </div>

                    <div
                      style={{
                        display: "grid",
                        gridTemplateColumns: "repeat(auto-fit, minmax(min(100%, 210px), 1fr))",
                        gap: 10,
                      }}
                    >
                      <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                        <span style={{ fontSize: 12, fontWeight: 600, color: "var(--text-secondary)" }}>
                          {t("p2pPort.localPortLabel")}
                        </span>
                        <Input
                          inputMode="numeric"
                          value={customP2pPortDraft}
                          onChange={(e) => {
                            setCustomP2pPortDraft(e.target.value);
                            setP2pDirty(true);
                            setP2pError(null);
                            setP2pSavedNotice(false);
                          }}
                          placeholder="17582"
                          autoComplete="off"
                        />
                        <span style={{ fontSize: 11, color: "var(--text-muted)" }}>
                          {t("p2pPort.localPortHint")}
                        </span>
                      </div>

                      <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                        <span style={{ fontSize: 12, fontWeight: 600, color: "var(--text-secondary)" }}>
                          {t("p2pPort.externalPortLabel")}
                        </span>
                        <Input
                          inputMode="numeric"
                          value={externalWanPortDraft}
                          onChange={(e) => {
                            setExternalWanPortDraft(e.target.value);
                            setP2pDirty(true);
                            setP2pError(null);
                            setP2pSavedNotice(false);
                          }}
                          placeholder={customP2pPortDraft.trim() || String(agentHostStatus.krp_port || 17582)}
                          autoComplete="off"
                        />
                        <span style={{ fontSize: 11, color: "var(--text-muted)" }}>
                          {t("p2pPort.externalPortHint")}
                        </span>
                      </div>
                    </div>

                    <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                      <span style={{ fontSize: 12, fontWeight: 600, color: "var(--text-secondary)" }}>
                        {t("p2pPort.externalHostLabel")}
                      </span>
                      <Input
                        value={externalWanHostDraft}
                        onChange={(e) => {
                          setExternalWanHostDraft(e.target.value);
                          setP2pDirty(true);
                          setP2pError(null);
                          setP2pSavedNotice(false);
                        }}
                        placeholder={t("p2pPort.externalHostPlaceholder")}
                        autoComplete="off"
                        spellCheck={false}
                      />
                      <span style={{ fontSize: 11, color: "var(--text-muted)" }}>
                        {t("p2pPort.externalHostHint")}
                      </span>
                    </div>

                    <label
                      style={{
                        display: "flex",
                        alignItems: "flex-start",
                        justifyContent: "space-between",
                        gap: 10,
                        paddingTop: 6,
                        borderTop: "1px solid var(--border-subtle)",
                        cursor: "pointer",
                      }}
                    >
                      <span style={{ display: "flex", flexDirection: "column", gap: 2 }}>
                        <span style={{ fontSize: 12.5, fontWeight: 600 }}>
                          {t("p2pPort.upnpToggleTitle")}
                        </span>
                        <span style={{ fontSize: 11.5, color: "var(--text-secondary)", lineHeight: 1.45 }}>
                          {t("p2pPort.upnpToggleDesc")}
                        </span>
                        {agentHostStatus.upnp_mapped_addr && (
                          <span
                            style={{
                              fontSize: 11.5,
                              color: "var(--online-text)",
                              fontFamily: "ui-monospace, SFMono-Regular, monospace",
                            }}
                          >
                            {t("p2pPort.upnpMappedActive", { addr: agentHostStatus.upnp_mapped_addr })}
                          </span>
                        )}
                      </span>
                      <Switch
                        checked={enableLocalUpnpDraft}
                        onCheckedChange={(checked) => {
                          setEnableLocalUpnpDraft(checked);
                          setP2pDirty(true);
                          setP2pError(null);
                          setP2pSavedNotice(false);
                        }}
                      />
                    </label>

                    <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                      <Button
                        type="button"
                        size="sm"
                        disabled={p2pSaving}
                        onClick={() => void handleSaveP2pPortSettings()}
                      >
                        {p2pSaving ? t("networkProxy.savingBtn") : t("p2pPort.saveBtn")}
                      </Button>
                      {p2pSavedNotice && !p2pError && (
                        <span style={{ fontSize: 11.5, color: "var(--online-text)", fontWeight: 600 }}>
                          ✓ {t("p2pPort.savedToast")}
                        </span>
                      )}
                    </div>

                    {p2pError && (
                      <div
                        style={{
                          padding: "8px 10px",
                          borderRadius: 9,
                          background: "rgba(239, 68, 68, 0.12)",
                          border: "1px solid rgba(239, 68, 68, 0.35)",
                          fontSize: 12,
                          color: "#ef4444",
                        }}
                      >
                        {p2pError}
                      </div>
                    )}
                  </Card>
                </SettingsDisclosure>
              )}
            </>
          )}

          {/* ================= 3. HOST & SECURITY PROTECTION ================= */}
          {activeMenu === "security" && (
            <>
              {isMobile && (
                <Card className="overflow-visible p-5 shadow-none" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                  <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                    <span style={{ fontSize: 14.5, fontWeight: 700 }}>{t("kuku.appLockCardTitle")}</span>
                    {appLockConfig.enabled && <span className="kr-status-pill online">ON</span>}
                  </div>
                  <div style={{ fontSize: 12, color: "var(--text-secondary)", lineHeight: 1.5 }}>
                    {!appLockConfig.enabled
                      ? t("kuku.appLockStatusOff")
                      : `${
                          appLockConfig.mode === "gesture"
                            ? t("kuku.appLockStatusGesture")
                            : t("kuku.appLockStatusPin")
                        }${appLockConfig.biometricEnabled ? t("kuku.appLockBioSuffix") : ""}`}
                  </div>
                  <div style={{ display: "flex", gap: 8 }}>
                    <Button type="button" variant={appLockConfig.enabled ? "outline" : "default"}
                      className="h-10 flex-1" onClick={onOpenAppLockSetup}>
                      {appLockConfig.enabled ? t("kuku.appLockManageBtn") : t("kuku.appLockSetupBtn")}
                    </Button>
                    {appLockConfig.enabled && (
                      <Button type="button" variant="outline" size="sm" style={{ flex: 1 }} onClick={onLockNow}>
                        {t("kuku.appLockNowBtn")}
                      </Button>
                    )}
                  </div>
                </Card>
              )}

              {/* Controller-side privacy defaults applied to remote hosts this client controls */}
              <Card className="overflow-visible p-5 shadow-none" style={{ gap: 15 }}>
                <div>
                  <h3 className="text-sm font-semibold">{t("stage.privacyDefaultsTitle")}</h3>
                  <div style={{ fontSize: 11.5, color: "var(--text-muted)", marginTop: 2, lineHeight: 1.45 }}>
                    {t("stage.privacyDefaultsDesc")}
                  </div>
                </div>
                <label
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    gap: 12,
                    cursor: "pointer",
                  }}
                >
                  <div style={{ minWidth: 0 }}>
                    <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                      {t("stage.prefDefaultBlackoutTitle")}
                    </div>
                    <div style={{ fontSize: 11, color: "var(--text-muted)", marginTop: 2, lineHeight: 1.45 }}>
                      {t("stage.prefDefaultBlackoutDesc")}
                    </div>
                  </div>
                  <Switch
                    checked={stagePrefs.defaultPrivacyBlackoutOnConnect}
                    onCheckedChange={(checked) => {
                      triggerHapticSafe("light");
                      updateStagePrefs({ defaultPrivacyBlackoutOnConnect: checked });
                    }}
                  />
                </label>

                <label
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    gap: 12,
                    cursor: "pointer",
                  }}
                >
                  <div style={{ minWidth: 0 }}>
                    <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                      {t("stage.prefDefaultLockOnExitTitle")}
                    </div>
                    <div style={{ fontSize: 11, color: "var(--text-muted)", marginTop: 2, lineHeight: 1.45 }}>
                      {t("stage.prefDefaultLockOnExitDesc")}
                    </div>
                  </div>
                  <Switch
                    checked={stagePrefs.defaultLockHostOnDisconnect}
                    onCheckedChange={(checked) => {
                      triggerHapticSafe("light");
                      updateStagePrefs({ defaultLockHostOnDisconnect: checked });
                    }}
                  />
                </label>
              </Card>

              {/* Direct LAN & P2P Encryption Tiers (always visible in Security too) */}
              {renderDirectEncryptionCard()}

              {agentHostStatus?.supported &&
                (() => {
                  const isDesktopPerms = Boolean(desktopPermissions?.supported);
                  const screenGranted = isDesktopPerms
                    ? Boolean(
                        desktopPermissions?.screen_capture_granted ||
                          agentHostStatus.screen_capture_granted
                      )
                    : Boolean(agentHostStatus.screen_capture_granted);
                  const inputGranted = isDesktopPerms
                    ? Boolean(
                        desktopPermissions?.input_control_granted ||
                          agentHostStatus.input_control_granted
                      )
                    : Boolean(agentHostStatus.input_control_granted);
                  const screenPermLabel = isDesktopPerms
                    ? t("agentShield.desktopScreenPermBtn")
                    : t("agentShield.capturePermBtn");
                  const inputPermLabel = isDesktopPerms
                    ? t("agentShield.desktopInputPermBtn")
                    : t("agentShield.a11yPermBtn");
                  const missingPerms: string[] = [];
                  if (!screenGranted) missingPerms.push(screenPermLabel);
                  if (!inputGranted) missingPerms.push(inputPermLabel);
                  const desktopTerminalReady =
                    !isMobile && agentHostStatus.allow_remote_terminal !== false;
                  const permissionsReady = missingPerms.length === 0 || desktopTerminalReady;
                  const missingSeparator = language.startsWith("zh") ? "\u3001" : ", ";

                  return (
                    <Card
                      className="overflow-visible p-5 shadow-none"
                      style={{
                        display: "flex",
                        flexDirection: "column",
                        gap: 10,
                        borderColor: agentHostStatus.listening
                          ? "rgba(239, 68, 68, 0.4)"
                          : "var(--border-subtle)",
                      }}
                    >
                      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                        <span style={{ fontSize: 14.5, fontWeight: 700 }}>{t("mobile.meShieldSection")}</span>
                        {agentHostStatus.blackout_enabled && (
                          <span className="kr-status-pill online">{t("agentShield.blackoutActive")}</span>
                        )}
                      </div>
                      <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
                        {agentHostStatus.listening
                          ? t("agentShield.listeningBadge", { port: agentHostStatus.krp_port })
                          : t("agentShield.pausedBadge")}
                      </div>
                      <div style={{ fontSize: 11.5, color: "var(--text-muted)", lineHeight: 1.45 }}>
                        {agentHostStatus.bound_account_user_id
                          ? t("agentShield.boundAccountLine", { id: agentHostStatus.bound_account_user_id })
                          : t("agentShield.unboundWarning")}
                      </div>

                      {onSaveDeviceName && (
                        <div
                          style={{
                            display: "flex",
                            flexDirection: "column",
                            gap: 5,
                            padding: "8px 10px",
                            borderRadius: 9,
                            background: "var(--bg-elevated)",
                            border: "1px solid var(--border-subtle)",
                          }}
                        >
                          <div style={{ fontSize: 11.5, fontWeight: 600, color: "var(--text-secondary)" }}>
                            {t("kuku.deviceNameLabel")}
                          </div>
                          <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
                            <Input
                              style={{ flex: 1, minWidth: 0 }}
                              value={deviceNameDraft}
                              onChange={(e) => setDeviceNameDraft(e.target.value)}
                              placeholder={agentHostStatus.host_name || t("kuku.deviceNamePlaceholder")}
                            />
                            <Button
                              type="button"
                              size="sm"
                              style={{ flexShrink: 0 }}
                              onClick={() => onSaveDeviceName(deviceNameDraft.trim() || null)}
                            >
                              {t("kuku.deviceNameSaveBtn")}
                            </Button>
                          </div>
                        </div>
                      )}

                      {(() => {
                        const lanPort = agentHostStatus.krp_port || 17582;
                        const fmtLanHostPort = (ip: string, port: number) =>
                          ip.includes(":") && !ip.startsWith("[")
                            ? `[${ip}]:${port}`
                            : `${ip}:${port}`;
                        const lanIps = (agentHostStatus.local_lan_ips ?? [])
                          .map((ip) => (ip ?? "").trim())
                          .filter(Boolean);
                        const primaryLanAddr =
                          lanIps.length > 0 ? fmtLanHostPort(lanIps[0], lanPort) : "";
                        const extraLanAddrs =
                          lanIps.length > 1
                            ? lanIps
                                .slice(1)
                                .map((ip) => fmtLanHostPort(ip, lanPort))
                                .join(" / ")
                            : "";
                        const hostNameStr = agentHostStatus.host_name?.trim() || "";
                        if (!primaryLanAddr && !hostNameStr) return null;
                        const copyTarget =
                          primaryLanAddr || (hostNameStr ? `${hostNameStr}:${lanPort}` : "");
                        return (
                          <div
                            style={{
                              display: "flex",
                              alignItems: "center",
                              justifyContent: "space-between",
                              gap: 8,
                              padding: "8px 10px",
                              borderRadius: 9,
                              background: "var(--bg-elevated)",
                              border: "1px solid var(--border-subtle)",
                            }}
                          >
                            <div style={{ flex: 1, minWidth: 0 }}>
                              <div
                                style={{
                                  fontSize: 11.5,
                                  fontWeight: 600,
                                  color: "var(--text-secondary)",
                                }}
                              >
                                {t("kuku.lanDirectInfoLabel")}
                              </div>
                              <div
                                style={{
                                  fontSize: 12.5,
                                  fontWeight: 600,
                                  fontVariantNumeric: "tabular-nums",
                                  color: "var(--text-strong)",
                                  marginTop: 2,
                                  wordBreak: "break-all",
                                }}
                              >
                                {primaryLanAddr && hostNameStr
                                  ? t("kuku.lanDirectInfoValue", {
                                      addr: primaryLanAddr,
                                      host: hostNameStr,
                                    })
                                  : primaryLanAddr
                                  ? primaryLanAddr
                                  : t("kuku.lanDirectHostOnlyValue", {
                                      host: hostNameStr,
                                      port: lanPort,
                                    })}
                              </div>
                              {extraLanAddrs && (
                                <div
                                  style={{
                                    fontSize: 11,
                                    color: "var(--text-muted)",
                                    marginTop: 2,
                                    wordBreak: "break-all",
                                  }}
                                >
                                  {extraLanAddrs}
                                </div>
                              )}
                            </div>
                            {copyTarget && (
                              <Button
                                type="button"
                                variant="outline" size="sm"
                                style={{ flexShrink: 0 }}
                                onClick={() => {
                                  void copyTextSafe(copyTarget);
                                  onShowToast?.(t("kuku.lanDirectCopiedToast"));
                                }}
                              >
                                {t("kuku.lanDirectCopyBtn")}
                              </Button>
                            )}
                          </div>
                        );
                      })()}

                      {missingPerms.length > 0 && (
                        <div style={{ fontSize: 11.5, color: "#d97706", lineHeight: 1.5, display: "flex", flexDirection: "column", gap: 3 }}>
                          {isMacDesktop && !inputGranted && (
                            <span style={{ fontWeight: 600 }}>{t("macosPerm.settingsA11yGuide")}</span>
                          )}
                          <span>
                            {t(
                              agentHostStatus.listening
                                ? isMacDesktop
                                  ? "macosPerm.settingsActiveMissingHint"
                                  : "agentShield.activeMissingHint"
                                : desktopTerminalReady
                                ? "mcpHost.terminalOnlyPermHint"
                                : "agentShield.permGateHint",
                              {
                                missing: missingPerms.join(missingSeparator),
                              }
                            )}
                          </span>
                        </div>
                      )}

                      {agentHostStatus.listening ? (
                        <Button variant="outline" size="sm" className="text-destructive hover:text-destructive" onClick={onEmergencyStopAgent}>
                          {t("agentShield.emergencyStopBtn")}
                        </Button>
                      ) : (
                        <Button
                          size="sm"
                          disabled={!permissionsReady}
                          onClick={onResumeAgentHost}
                        >
                          {t("agentShield.resumeHostBtn")}
                        </Button>
                      )}

                      <div className="ku-permission-actions">
                        <Button
                          variant="outline" size="sm"
                          disabled={screenGranted}
                          style={{
                            flex: 1,
                            borderColor: screenGranted ? "var(--online-border)" : undefined,
                            color: screenGranted ? "var(--online-text)" : undefined,
                            opacity: screenGranted ? 0.92 : undefined,
                            cursor: screenGranted ? "default" : "pointer",
                          }}
                          onClick={() => {
                            if (!screenGranted) onRequestCapturePerm();
                          }}
                        >
                          {`${screenPermLabel} · ${t(
                            screenGranted ? "agentShield.permGrantedTag" : "agentShield.permMissingTag"
                          )}`}
                        </Button>
                        {!isIosMobile ? (
                          <Button
                            variant="outline" size="sm"
                            disabled={inputGranted}
                            style={{
                              flex: 1,
                              borderColor: inputGranted ? "var(--online-border)" : undefined,
                              color: inputGranted ? "var(--online-text)" : undefined,
                              opacity: inputGranted ? 0.92 : undefined,
                              cursor: inputGranted ? "default" : "pointer",
                            }}
                            onClick={() => {
                              if (!inputGranted) onOpenA11yWizard();
                            }}
                          >
                            {`${inputPermLabel} · ${t(
                              inputGranted ? "agentShield.permGrantedTag" : "agentShield.permMissingTag"
                            )}`}
                          </Button>
                        ) : (
                          <div
                            style={{
                              flex: 1,
                              padding: "8px 10px",
                              borderRadius: 9,
                              background: "var(--bg-elevated)",
                              border: "1px solid var(--border-subtle)",
                              fontSize: 11.5,
                              color: "var(--text-secondary)",
                              display: "flex",
                              alignItems: "center",
                            }}
                          >
                            {t("agentShield.iosScreenShareOnlyTag")}
                          </div>
                        )}
                      </div>
                      {isIosMobile && (
                        <div style={{ fontSize: 11.5, color: "var(--text-muted)", lineHeight: 1.45 }}>
                          {t("agentShield.iosFilesAppTip")}
                        </div>
                      )}

                      {desktopPermissions?.platform === "windows" && (
                        <div
                          style={{
                            display: "flex",
                            flexDirection: "column",
                            gap: 8,
                            padding: "10px 12px",
                            borderRadius: 9,
                            background: "var(--bg-elevated)",
                            border: "1px solid var(--border-subtle)",
                          }}
                        >
                          <div
                            style={{
                              display: "flex",
                              alignItems: "center",
                              justifyContent: "space-between",
                              gap: 10,
                            }}
                          >
                            <div style={{ minWidth: 0 }}>
                              <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                                {t("kuku.winFirewallTitle")}
                              </div>
                              <div style={{ fontSize: 11.5, color: "var(--text-muted)", lineHeight: 1.4 }}>
                                {t("kuku.winFirewallDesc")}
                              </div>
                            </div>
                            <Button
                              type="button"
                              variant="outline" size="sm"
                              disabled={Boolean(desktopPermissions.firewall_ready)}
                              style={{
                                flexShrink: 0,
                                borderColor: desktopPermissions.firewall_ready
                                  ? "var(--online-border)"
                                  : undefined,
                                color: desktopPermissions.firewall_ready
                                  ? "var(--online-text)"
                                  : undefined,
                                cursor: desktopPermissions.firewall_ready ? "default" : "pointer",
                              }}
                              onClick={() => {
                                if (!desktopPermissions.firewall_ready) {
                                  onRequestWindowsFirewall?.();
                                }
                              }}
                            >
                              {desktopPermissions.firewall_ready
                                ? t("kuku.winFirewallReady")
                                : t("kuku.winFirewallBtn")}
                            </Button>
                          </div>

                          <div
                            style={{
                              borderTop: "1px solid var(--border-subtle)",
                              paddingTop: 8,
                              display: "flex",
                              alignItems: "center",
                              justifyContent: "space-between",
                              gap: 10,
                            }}
                          >
                            <div style={{ minWidth: 0 }}>
                              <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                                {t("kuku.winAdminTitle")}
                              </div>
                              <div style={{ fontSize: 11.5, color: "var(--text-muted)", lineHeight: 1.4 }}>
                                {t("kuku.winAdminDesc")}
                              </div>
                            </div>
                            <Button
                              type="button"
                              variant={desktopPermissions.is_elevated ? "outline" : "default"} size="sm"
                              disabled={Boolean(desktopPermissions.is_elevated)}
                              style={{
                                flexShrink: 0,
                                borderColor: desktopPermissions.is_elevated
                                  ? "var(--online-border)"
                                  : undefined,
                                color: desktopPermissions.is_elevated
                                  ? "var(--online-text)"
                                  : undefined,
                                cursor: desktopPermissions.is_elevated ? "default" : "pointer",
                              }}
                              onClick={() => {
                                if (!desktopPermissions.is_elevated) {
                                  onRequestWindowsAdmin?.();
                                }
                              }}
                            >
                              {desktopPermissions.is_elevated
                                ? t("kuku.winAdminReady")
                                : t("kuku.winAdminBtn")}
                            </Button>
                          </div>
                        </div>
                      )}

                      {!isDesktopPerms && !isIosMobile && !inputGranted && (
                        <div
                          style={{
                            padding: "8px 10px",
                            borderRadius: 9,
                            background: "rgba(245, 158, 11, 0.11)",
                            border: "1px solid rgba(245, 158, 11, 0.35)",
                            display: "flex",
                            flexDirection: "column",
                            gap: 6,
                          }}
                        >
                          <div style={{ fontSize: 11.5, color: "var(--text-secondary)", lineHeight: 1.45 }}>
                            {t("kuku.restrictedSettingsHint")}
                          </div>
                          <Button type="button" variant="outline" size="sm" onClick={onOpenRestrictedSettings}>
                            {t("kuku.restrictedSettingsBtn")}
                          </Button>
                        </div>
                      )}

                      {!isDesktopPerms && Boolean(agentHostStatus.harmony_os_compat) && (
                        <div
                          style={{
                            padding: "8px 10px",
                            borderRadius: 9,
                            background: "rgba(14, 165, 233, 0.10)",
                            border: "1px solid rgba(14, 165, 233, 0.35)",
                            display: "flex",
                            flexDirection: "column",
                            gap: 6,
                          }}
                        >
                          <div style={{ fontSize: 11.5, color: "var(--text-secondary)", lineHeight: 1.45 }}>
                            {t("kuku.harmonyCompatGuideHint", {
                              ver: agentHostStatus.harmony_os_version ?? "4.x",
                            })}
                          </div>
                          <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                            {onOpenHarmonyPureMode && (
                              <Button type="button" variant="outline" size="sm" onClick={onOpenHarmonyPureMode}>
                                {t("kuku.harmonyPureModeBtn")}
                              </Button>
                            )}
                            {onOpenMobileAutostartWizard && (
                              <Button
                                type="button"
                                variant="outline" size="sm"
                                onClick={onOpenMobileAutostartWizard}
                              >
                                {t("kuku.harmonyStartupGuardBtn")}
                              </Button>
                            )}
                          </div>
                        </div>
                      )}

                      {/* Unified Coexisting Auth Policy Banner + Independent Dynamic Code & Custom Password Cards */}
                      <div
                        style={{
                          padding: "9px 11px",
                          borderRadius: 9,
                          background: "rgba(16, 185, 129, 0.11)",
                          border: "1px solid rgba(16, 185, 129, 0.36)",
                          fontSize: 11.5,
                          color: "var(--online-text)",
                          lineHeight: 1.5,
                          display: "flex",
                          flexDirection: "column",
                          gap: 3,
                        }}
                      >
                        <div style={{ fontWeight: 700 }}>
                          {t("kuku.secUnifiedPolicyBadgeTitle")}
                        </div>
                        <div style={{ color: "var(--text-secondary)", fontSize: 11 }}>
                          {t("kuku.secUnifiedPolicyBadgeDesc")}
                        </div>
                      </div>

                      {/* Card 1: 5-Minute Auto-Refreshing Dynamic Security Code */}
                      <div
                        style={{
                          borderTop: "1px solid var(--border-subtle)",
                          paddingTop: 10,
                          display: "flex",
                          flexDirection: "column",
                          gap: 8,
                        }}
                      >
                        <label
                          style={{
                            display: "flex",
                            alignItems: "center",
                            justifyContent: "space-between",
                            gap: 10,
                            cursor: "pointer",
                          }}
                        >
                          <div style={{ minWidth: 0 }}>
                            <div style={{ fontSize: 12.5, fontWeight: 700, color: "var(--text-strong)" }}>
                              {t("kuku.secDynCardTitle")}
                            </div>
                            <div style={{ fontSize: 11, color: "var(--text-muted)", marginTop: 2, lineHeight: 1.45 }}>
                              {t("kuku.secDynCardDesc")}
                            </div>
                          </div>
                          <Switch
                            checked={Boolean(agentHostStatus.dynamic_token_enabled)}
                            onCheckedChange={(checked) =>
                              onUpdateSecurityOptions({
                                dynamicTokenEnabled: checked,
                                manualApprovalEnabled: true,
                                requireVerifyForSameAccount: false,
                              })
                            }
                          />
                        </label>

                        {agentHostStatus.dynamic_token_enabled && (
                          <div
                            style={{
                              padding: "10px 12px",
                              borderRadius: 9,
                              background: "var(--bg-elevated)",
                              border: "1px solid var(--accent-border)",
                              display: "flex",
                              alignItems: "center",
                              justifyContent: "space-between",
                              gap: 8,
                              flexWrap: "wrap",
                            }}
                          >
                            <div style={{ display: "flex", flexDirection: "column", gap: 3 }}>
                              <span
                                style={{
                                  fontSize: 16,
                                  fontWeight: 700,
                                  letterSpacing: "0.08em",
                                  fontFamily: "ui-monospace, SFMono-Regular, monospace",
                                  color: "var(--accent-text)",
                                }}
                              >
                                {agentHostStatus.dynamic_token
                                  ? formatDynamicTokenDisplay(agentHostStatus.dynamic_token)
                                  : "— — — —"}
                              </span>
                              <span style={{ fontSize: 11, color: "var(--text-muted)" }}>
                                {t("kuku.secDynamicTokenTtl", { time: tokenCountdown })}
                              </span>
                            </div>
                            <div style={{ display: "flex", gap: 6 }}>
                              {agentHostStatus.dynamic_token && (
                                <Button
                                  type="button"
                                  variant="outline" size="sm"
                                  style={{ height: 28, minHeight: 28, padding: "0 10px", fontSize: 11.5 }}
                                  onClick={() => onCopyDynamicToken(agentHostStatus.dynamic_token!)}
                                >
                                  {t("kuku.secDynamicTokenCopy")}
                                </Button>
                              )}
                              <Button
                                type="button"
                                variant="outline" size="sm"
                                style={{ height: 28, minHeight: 28, padding: "0 10px", fontSize: 11.5 }}
                                onClick={onRotateDynamicToken}
                              >
                                {t("kuku.secDynamicTokenRotate")}
                              </Button>
                            </div>
                          </div>
                        )}
                      </div>

                      {/* Card 2: Independent Custom Connection Password */}
                      {(() => {
                        const hasCustomPwd = Boolean(
                          agentHostStatus.has_custom_password ?? agentHostStatus.has_static_pin
                        );
                        return (
                          <div
                            style={{
                              borderTop: "1px solid var(--border-subtle)",
                              paddingTop: 10,
                              display: "flex",
                              flexDirection: "column",
                              gap: 8,
                            }}
                          >
                            <div
                              style={{
                                display: "flex",
                                alignItems: "center",
                                justifyContent: "space-between",
                                gap: 8,
                                flexWrap: "wrap",
                              }}
                            >
                              <div>
                                <div style={{ fontSize: 12.5, fontWeight: 700, color: "var(--text-strong)" }}>
                                  {t("kuku.secCustomPwdCardTitle")}
                                </div>
                                <div style={{ fontSize: 11, color: "var(--text-muted)", marginTop: 2, lineHeight: 1.45 }}>
                                  {t("kuku.secCustomPwdCardDesc")}
                                </div>
                              </div>
                              <span
                                className={`kr-badge ${hasCustomPwd ? "online" : ""}`}
                                style={{ fontSize: 10.5 }}
                              >
                                {hasCustomPwd
                                  ? t("kuku.secCustomPwdBadgeSet")
                                  : t("kuku.secCustomPwdBadgeUnset")}
                              </span>
                            </div>

                            <div
                              style={{
                                padding: "10px 12px",
                                borderRadius: 9,
                                background: "var(--bg-elevated)",
                                border: `1px solid ${
                                  hasCustomPwd ? "var(--online-border)" : "var(--border-subtle)"
                                }`,
                                display: "flex",
                                gap: 6,
                                alignItems: "center",
                                flexWrap: "wrap",
                              }}
                            >
                              <Input
                                type="password"
                                style={{ flex: "1 1 180px", minWidth: 0 }}
                                value={agentPinDraft}
                                onChange={(e) => setAgentPinDraft(e.target.value)}
                                placeholder={
                                  hasCustomPwd
                                    ? t("agentShield.pinSetPlaceholderActive")
                                    : t("agentShield.pinSectionLabel")
                                }
                              />
                              <Button
                                type="button"
                                size="sm"
                                disabled={agentPinDraft.trim().length < 4}
                                onClick={() => {
                                  onSaveAgentPin(agentPinDraft.trim());
                                }}
                              >
                                {hasCustomPwd
                                  ? t("kuku.secModifyCustomPwdBtn")
                                  : t("kuku.secSetCustomPwdBtn")}
                              </Button>
                              {hasCustomPwd && (
                                <Button
                                  type="button"
                                  variant="outline" size="sm"
                                  onClick={() => {
                                    onSaveAgentPin("");
                                  }}
                                >
                                  {t("agentShield.pinClearBtn")}
                                </Button>
                              )}
                            </div>
                          </div>
                        );
                      })()}

                      <div
                        style={{
                          borderTop: "1px solid var(--border-subtle)",
                          paddingTop: 9,
                          display: "flex",
                          flexDirection: "column",
                          gap: 8,
                        }}
                      >
                        <div
                          style={{
                            display: "flex",
                            alignItems: "center",
                            justifyContent: "space-between",
                            gap: 8,
                            flexWrap: "wrap",
                          }}
                        >
                          <div style={{ minWidth: 0 }}>
                            <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                              {t("zeroTrust.trustedTitle", { count: trustedControllers.length })}
                            </div>
                            <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                              {t("zeroTrust.trustedDesc")}
                            </div>
                          </div>
                          {trustedControllers.length > 0 && (
                            <Button
                              type="button"
                              variant="outline" size="sm"
                              style={{ height: 26, minHeight: 26, padding: "0 8px", fontSize: 11 }}
                              onClick={() => {
                                void remoteApi
                                  .clearTrustedControllers()
                                  .then(() => {
                                    setTrustedControllers([]);
                                    props.onRefreshAgentStatus?.();
                                  })
                                  .catch(() => {});
                              }}
                            >
                              {t("zeroTrust.clearAllBtn")}
                            </Button>
                          )}
                        </div>

                        {trustedControllers.length === 0 ? (
                          <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                            {t("zeroTrust.trustedEmpty")}
                          </div>
                        ) : (
                          <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                            {trustedControllers.map((tc) => (
                              <div
                                key={tc.pubkey_hex}
                                style={{
                                  padding: "7px 9px",
                                  borderRadius: 8,
                                  background: "var(--bg-elevated)",
                                  border: "1px solid var(--border-subtle)",
                                  display: "flex",
                                  alignItems: "center",
                                  justifyContent: "space-between",
                                  gap: 8,
                                }}
                              >
                                <div style={{ minWidth: 0 }}>
                                  <div
                                    style={{
                                      fontSize: 12,
                                      fontWeight: 600,
                                      overflow: "hidden",
                                      textOverflow: "ellipsis",
                                      whiteSpace: "nowrap",
                                    }}
                                  >
                                    {tc.display_name} · {tc.platform.toUpperCase()}
                                  </div>
                                  <div
                                    style={{
                                      fontSize: 10.5,
                                      color: "var(--text-muted)",
                                      fontFamily: "ui-monospace, SFMono-Regular, monospace",
                                    }}
                                  >
                                    {t("zeroTrust.fingerprintLabel", { fp: tc.pubkey_fingerprint })}
                                  </div>
                                </div>
                                <Button
                                  type="button"
                                  variant="outline" size="sm"
                                  style={{ height: 26, minHeight: 26, padding: "0 8px", fontSize: 11 }}
                                  onClick={() => {
                                    void remoteApi
                                      .revokeTrustedController(tc.pubkey_hex)
                                      .then((next) => {
                                        setTrustedControllers(next);
                                        props.onRefreshAgentStatus?.();
                                      })
                                      .catch(() => {});
                                  }}
                                >
                                  {t("zeroTrust.revokeBtn")}
                                </Button>
                              </div>
                            ))}
                          </div>
                        )}

                        <div
                          style={{
                            display: "flex",
                            alignItems: "center",
                            justifyContent: "space-between",
                            gap: 8,
                            marginTop: 2,
                          }}
                        >
                          <span style={{ fontSize: 12, fontWeight: 600 }}>
                            {t("zeroTrust.auditTitle")}
                          </span>
                          <div style={{ display: "flex", gap: 6 }}>
                            {secAuditExpanded && (
                              <Button
                                type="button"
                                variant="outline" size="sm"
                                style={{ height: 25, minHeight: 25, padding: "0 8px", fontSize: 11 }}
                                onClick={refreshSecurityAuditLogs}
                              >
                                {t("zeroTrust.auditRefreshBtn")}
                              </Button>
                            )}
                            <Button
                              type="button"
                              variant="outline" size="sm"
                              style={{ height: 25, minHeight: 25, padding: "0 8px", fontSize: 11 }}
                              onClick={() => {
                                const next = !secAuditExpanded;
                                setSecAuditExpanded(next);
                                if (next) {
                                  refreshSecurityAuditLogs();
                                }
                              }}
                            >
                              {t(secAuditExpanded ? "zeroTrust.auditHideBtn" : "zeroTrust.auditShowBtn")}
                            </Button>
                          </div>
                        </div>

                        {secAuditExpanded && (
                          <div
                            style={{
                              maxHeight: 160,
                              overflowY: "auto",
                              padding: "6px 8px",
                              borderRadius: 8,
                              background: "var(--bg-elevated)",
                              border: "1px solid var(--border-subtle)",
                              display: "flex",
                              flexDirection: "column",
                              gap: 4,
                              fontSize: 10.5,
                              fontFamily: "ui-monospace, SFMono-Regular, monospace",
                            }}
                          >
                            {secAuditEntries.length === 0 ? (
                              <span style={{ color: "var(--text-muted)" }}>
                                {t("zeroTrust.auditEmpty")}
                              </span>
                            ) : (
                              secAuditEntries.slice(0, 40).map((ev, idx) => (
                                <div
                                  key={`${ev.ts_ms}-${idx}`}
                                  style={{
                                    color: "var(--text-secondary)",
                                    wordBreak: "break-all",
                                  }}
                                >
                                  [{new Date(ev.ts_ms).toLocaleTimeString()}] {ev.event}
                                  {ev.client_name ? ` · ${ev.client_name}` : ""}
                                  {ev.controller_fingerprint ? ` (${ev.controller_fingerprint})` : ""}
                                  {ev.detail ? ` · ${ev.detail}` : ""}
                                </div>
                              ))
                            )}
                          </div>
                        )}
                      </div>

                      {!isMobile && props.onUpdateTerminalAndMcpOptions && (
                        <div
                          style={{
                            borderTop: "1px solid var(--border-subtle)",
                            paddingTop: 9,
                            display: "flex",
                            flexDirection: "column",
                            gap: 8,
                          }}
                        >
                          <div style={{ fontSize: 12, fontWeight: 700, color: "var(--text-secondary)" }}>
                            {t("mcpHost.sectionTitle")}
                          </div>

                          <div className="kr-settings-toggle-grid" style={desktopToggleGridStyle}>
                            <label style={desktopToggleTileStyle}>
                              <div style={{ minWidth: 0 }}>
                                <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                                  {t("mcpHost.allowRemoteTerminalTitle")}
                                </div>
                                <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                                  {t("mcpHost.allowRemoteTerminalDesc")}
                                </div>
                              </div>
                              <Switch
                                checked={agentHostStatus.allow_remote_terminal !== false}
                                onCheckedChange={(checked) =>
                                  props.onUpdateTerminalAndMcpOptions?.({
                                    allowRemoteTerminal: checked,
                                  })
                                }
                              />
                            </label>

                            <label style={desktopToggleTileStyle}>
                              <div style={{ minWidth: 0 }}>
                                <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                                  {t("bento.allowGuestPowerTitle")}
                                </div>
                                <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                                  {t("bento.allowGuestPowerDesc")}
                                </div>
                              </div>
                              <Switch
                                checked={Boolean(agentHostStatus.allow_guest_power_control)}
                                onCheckedChange={(checked) =>
                                  props.onUpdateTerminalAndMcpOptions?.({
                                    allowGuestPowerControl: checked,
                                  })
                                }
                              />
                            </label>

                            <label style={desktopToggleTileStyle}>
                              <div style={{ minWidth: 0 }}>
                                <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                                  {t("mcpHost.allowMcpTitle")}
                                </div>
                                <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                                  {t("mcpHost.allowMcpDesc")}
                                </div>
                              </div>
                              <Switch
                                checked={Boolean(agentHostStatus.mcp_allowed)}
                                onCheckedChange={(checked) =>
                                  props.onUpdateTerminalAndMcpOptions?.({
                                    mcpAllowed: checked,
                                  })
                                }
                              />
                            </label>
                          </div>

                          {agentHostStatus.mcp_allowed && (
                            <div
                              style={{
                                display: "grid",
                                gridTemplateColumns:
                                  "repeat(auto-fit, minmax(min(100%, 210px), 1fr))",
                                gap: 8,
                                padding: "8px 10px",
                                borderRadius: 8,
                                background: "var(--bg-elevated)",
                                border: "1px solid var(--border-subtle)",
                                fontSize: 11.5,
                              }}
                            >
                              <label style={{ display: "flex", alignItems: "center", gap: 6, cursor: "pointer" }}>
                                <Switch
                                  checked={agentHostStatus.mcp_allow_terminal_exec !== false}
                                  onCheckedChange={(checked) =>
                                    props.onUpdateTerminalAndMcpOptions?.({
                                      mcpAllowTerminalExec: checked,
                                    })
                                  }
                                />
                                <span>{t("mcpHost.scopeTerminal")}</span>
                              </label>
                              <label style={{ display: "flex", alignItems: "center", gap: 6, cursor: "pointer" }}>
                                <Switch
                                  checked={agentHostStatus.mcp_allow_file_read !== false}
                                  onCheckedChange={(checked) =>
                                    props.onUpdateTerminalAndMcpOptions?.({
                                      mcpAllowFileRead: checked,
                                    })
                                  }
                                />
                                <span>{t("mcpHost.scopeFileRead")}</span>
                              </label>
                              <label style={{ display: "flex", alignItems: "center", gap: 6, cursor: "pointer" }}>
                                <Switch
                                  checked={Boolean(agentHostStatus.mcp_allow_file_write)}
                                  onCheckedChange={(checked) =>
                                    props.onUpdateTerminalAndMcpOptions?.({
                                      mcpAllowFileWrite: checked,
                                    })
                                  }
                                />
                                <span>{t("mcpHost.scopeFileWrite")}</span>
                              </label>
                              <label style={{ display: "flex", alignItems: "center", gap: 6, cursor: "pointer" }}>
                                <Switch
                                  checked={Boolean(agentHostStatus.mcp_allow_screen_capture)}
                                  onCheckedChange={(checked) =>
                                    props.onUpdateTerminalAndMcpOptions?.({
                                      mcpAllowScreenCapture: checked,
                                    })
                                  }
                                />
                                <span>{t("mcpHost.scopeScreenObserve")}</span>
                              </label>
                              <label style={{ display: "flex", alignItems: "center", gap: 6, cursor: "pointer" }}>
                                <Switch
                                  checked={Boolean(agentHostStatus.mcp_allow_gui_input)}
                                  onCheckedChange={(checked) =>
                                    props.onUpdateTerminalAndMcpOptions?.({
                                      mcpAllowGuiInput: checked,
                                    })
                                  }
                                />
                                <span>{t("mcpHost.scopeGuiInput")}</span>
                              </label>
                            </div>
                          )}
                        </div>
                      )}

                      {!isMobile && !isWebControllerRuntime() && agentHostStatus.supported && (
                        <HostWolConfigCard
                          agentHostStatus={agentHostStatus}
                          onRefreshAgentStatus={onRefreshAgentStatus}
                          onShowToast={onShowToast}
                          t={t}
                        />
                      )}

                      {!isMobile && props.onUpdatePortMappingOptions && (
                        <div
                          style={{
                            borderTop: "1px solid var(--border-subtle)",
                            paddingTop: 9,
                            display: "flex",
                            flexDirection: "column",
                            gap: 8,
                          }}
                        >
                          <div
                            style={{
                              display: "flex",
                              alignItems: "center",
                              justifyContent: "space-between",
                              gap: 8,
                              flexWrap: "wrap",
                            }}
                          >
                            <div
                              style={{
                                fontSize: 12,
                                fontWeight: 700,
                                color: "var(--text-secondary)",
                              }}
                            >
                              {t("portMapping.policyTitle")}
                            </div>
                            <span
                              style={{
                                fontSize: 10.5,
                                fontWeight: 600,
                                padding: "2px 8px",
                                borderRadius: 999,
                                background: "rgba(245, 158, 11, 0.14)",
                                border: "1px solid rgba(245, 158, 11, 0.35)",
                                color: "#f59e0b",
                              }}
                            >
                              {t("portMapping.policyGuestLocked")}
                            </span>
                          </div>

                          <div className="kr-settings-toggle-grid" style={desktopToggleGridStyle}>
                            <label style={desktopToggleTileStyle}>
                              <div style={{ minWidth: 0 }}>
                                <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                                  {t("portMapping.policyAllowLabel")}
                                </div>
                                <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                                  {t("portMapping.policyAllowDesc")}
                                </div>
                              </div>
                              <Switch
                                checked={agentHostStatus.allow_port_mapping !== false}
                                onCheckedChange={(checked) =>
                                  void props.onUpdatePortMappingOptions?.({
                                    allowPortMapping: checked,
                                  })
                                }
                              />
                            </label>

                            <div
                              style={{
                                ...desktopToggleTileStyle,
                                cursor: "default",
                                flexDirection: "column",
                                alignItems: "stretch",
                                gap: 6,
                                opacity: agentHostStatus.allow_port_mapping === false ? 0.55 : 1,
                              }}
                            >
                              <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                                {t("portMapping.policyScopeLabel")}
                              </div>
                              <div
                                style={{
                                  display: "flex",
                                  alignItems: "center",
                                  gap: 6,
                                  flexWrap: "wrap",
                                }}
                              >
                                {(["routable", "loopback_only"] as const).map((scope) => {
                                  const currentScope =
                                    agentHostStatus.port_mapping_scope === "loopback_only"
                                      ? "loopback_only"
                                      : "routable";
                                  const active = currentScope === scope;
                                  const disabled = agentHostStatus.allow_port_mapping === false;
                                  return (
                                    <Button
                                      key={scope}
                                      type="button"
                                      aria-pressed={active} variant={active ? "default" : "outline"} size="sm"
                                      disabled={disabled}
                                      style={{ height: 28, fontSize: 11.5, padding: "0 10px" }}
                                      onClick={() => {
                                        if (!disabled && currentScope !== scope) {
                                          void props.onUpdatePortMappingOptions?.({
                                            portMappingScope: scope,
                                          });
                                        }
                                      }}
                                    >
                                      {scope === "routable"
                                        ? t("portMapping.policyScopeRoutable")
                                        : t("portMapping.policyScopeLoopback")}
                                    </Button>
                                  );
                                })}
                              </div>
                            </div>
                          </div>
                        </div>
                      )}

                      <div
                        style={{
                          borderTop: "1px solid var(--border-subtle)",
                          paddingTop: 9,
                          display: "flex",
                          flexDirection: "column",
                          gap: 8,
                        }}
                      >
                        <div style={{ fontSize: 12, fontWeight: 700, color: "var(--text-secondary)" }}>
                          {t("kuku.hostPersistenceSection")}
                        </div>

                        {(agentHostStatus.active_controllers?.length ?? 0) > 0 &&
                          onDisconnectActiveAgent && (
                            <div
                              style={{
                                padding: "8px 10px",
                                borderRadius: 9,
                                background: "rgba(16, 185, 129, 0.12)",
                                border: "1px solid rgba(16, 185, 129, 0.42)",
                                display: "flex",
                                alignItems: "center",
                                justifyContent: "space-between",
                                gap: 8,
                              }}
                            >
                              <span style={{ display: "inline-flex", alignItems: "center", gap: 6, flexWrap: "wrap", fontSize: 11.5, color: "var(--online-text)", fontWeight: 600 }}>
                                <span>
                                  {t("kuku.guardTitleMulti", {
                                    count: agentHostStatus.active_controllers!.length,
                                    name: agentHostStatus.active_controllers![0].client_name,
                                  })}
                                </span>
                                {(() => {
                                  const chip = resolveIncomingControllerTransport(
                                    t,
                                    agentHostStatus.active_controllers![0]
                                  );
                                  return (
                                    <span className={`kr-pro-transport-chip ${chip.tone}`}>
                                      {chip.label}
                                    </span>
                                  );
                                })()}
                              </span>
                              <Button
                                type="button"
                                variant="outline" size="sm" className="text-destructive hover:text-destructive"
                                style={{ height: 26, minHeight: 26, padding: "0 9px", fontSize: 11 }}
                                onClick={onDisconnectActiveAgent}
                              >
                                {t("kuku.guardDisconnectBtn")}
                              </Button>
                            </div>
                          )}

                        {!isMobile ? (
                          <>
                            <div className="kr-settings-toggle-grid" style={desktopToggleGridStyle}>
                              <label style={desktopToggleTileStyle}>
                                <div style={{ minWidth: 0 }}>
                                  <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                                    {t("kuku.rememberHostStateTitle")}
                                  </div>
                                  <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                                    {t("kuku.rememberHostStateDesc")}
                                  </div>
                                </div>
                                <Switch
                                  checked={agentHostStatus.remember_hosting_state ?? true}
                                  onCheckedChange={(checked) =>
                                    onUpdateHostPreferences?.({
                                      rememberHostingState: checked,
                                    })
                                  }
                                />
                              </label>

                              <label style={desktopToggleTileStyle}>
                                <div style={{ minWidth: 0 }}>
                                  <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                                    {t("kuku.lanOnlyModeTitle")}
                                  </div>
                                  <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                                    {t("kuku.lanOnlyModeDesc")}
                                  </div>
                                </div>
                                <Switch
                                  checked={Boolean(agentHostStatus.lan_only_mode)}
                                  onCheckedChange={(checked) => {
                                    const next = checked;
                                    if (onUpdateHostPreferences) {
                                      onUpdateHostPreferences({ lanOnlyMode: next });
                                    } else {
                                      void remoteApi
                                        .setAgentHostPreferences({ lanOnlyMode: next })
                                        .then(() => onRefreshAgentStatus());
                                    }
                                  }}
                                />
                              </label>

                              <div
                                style={{
                                  ...desktopToggleTileStyle,
                                  flexDirection: "column",
                                  alignItems: "stretch",
                                  cursor: "default",
                                  gap: 8,
                                }}
                              >
                                <div style={{ minWidth: 0 }}>
                                  <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                                    {t("kuku.hostMinDirectEncTitle")}
                                  </div>
                                  <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                                    {t("kuku.hostMinDirectEncDesc")}
                                  </div>
                                </div>
                                {renderHostMinDirectEncryptionButtons(true)}
                              </div>

                              <label style={desktopToggleTileStyle}>
                                <div style={{ minWidth: 0 }}>
                                  <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                                    {t("kuku.launchAtLoginTitle")}
                                  </div>
                                  <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                                    {t("kuku.launchAtLoginDesc")}
                                  </div>
                                </div>
                                <Switch
                                  checked={Boolean(agentHostStatus.launch_at_login)}
                                  onCheckedChange={(checked) =>
                                    onUpdateHostPreferences?.({ launchAtLogin: checked })
                                  }
                                />
                              </label>

                              <label style={desktopToggleTileStyle}>
                                <div style={{ minWidth: 0 }}>
                                  <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                                    {t("kuku.closeToTrayTitle")}
                                  </div>
                                  <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                                    {t("kuku.closeToTrayDesc")}
                                  </div>
                                </div>
                                <Switch
                                  checked={agentHostStatus.close_to_tray ?? true}
                                  onCheckedChange={(checked) =>
                                    onUpdateHostPreferences?.({ closeToTray: checked })
                                  }
                                />
                              </label>

                              <label style={desktopToggleTileStyle}>
                                <div style={{ minWidth: 0 }}>
                                  <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                                    {t("kuku.silentAutostartTitle")}
                                  </div>
                                  <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                                    {t("kuku.silentAutostartDesc")}
                                  </div>
                                </div>
                                <Switch
                                  checked={agentHostStatus.silent_autostart ?? true}
                                  onCheckedChange={(checked) =>
                                    onUpdateHostPreferences?.({ silentAutostart: checked })
                                  }
                                />
                              </label>
                            </div>

                            <div
                              style={{
                                display: "flex",
                                flexDirection: "column",
                                gap: 6,
                                padding: "8px 10px",
                                borderRadius: 9,
                                background: "var(--bg-elevated)",
                                border: "1px solid var(--border-subtle)",
                              }}
                            >
                              <div style={{ minWidth: 0 }}>
                                <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                                  {t("kuku.guardBannerModeTitle")}
                                </div>
                                <div style={{ fontSize: 11, color: "var(--text-muted)", marginTop: 2 }}>
                                  {t("kuku.guardBannerModeDesc")}
                                </div>
                              </div>
                              <KrSelect
                                className="kr-input"
                                ariaLabel={t("kuku.guardBannerModeTitle")}
                                style={{ height: 32, fontSize: 12.5 }}
                                value={agentHostStatus.guard_banner_mode || "lan_silent"}
                                onChange={(nextMode) => {
                                  if (onUpdateHostPreferences) {
                                    onUpdateHostPreferences({ guardBannerMode: nextMode });
                                  } else {
                                    void remoteApi
                                      .setAgentHostPreferences({ guardBannerMode: nextMode })
                                      .then(() => onRefreshAgentStatus());
                                  }
                                }}
                                options={[
                                  { value: "lan_silent", label: t("kuku.guardBannerModeLanSilent") },
                                  { value: "always_show", label: t("kuku.guardBannerModeAlwaysShow") },
                                  { value: "always_silent", label: t("kuku.guardBannerModeAlwaysSilent") },
                                ]}
                              />
                            </div>

                            <label style={desktopToggleTileStyle}>
                              <div style={{ minWidth: 0 }}>
                                <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                                  {t("kuku.guardHidePauseHostBtnTitle")}
                                </div>
                                <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                                  {t("kuku.guardHidePauseHostBtnDesc")}
                                </div>
                              </div>
                              <Switch
                                checked={hideGuardPauseHostBtn}
                                onCheckedChange={(checked) =>
                                  handleToggleHideGuardPauseHostBtn(checked)
                                }
                              />
                            </label>

                            {isMacDesktop && macPrelogin?.supported && (
                              <div
                                style={{
                                  marginTop: 6,
                                  paddingTop: 10,
                                  borderTop: "1px solid var(--border-subtle, rgba(255,255,255,0.08))",
                                  display: "flex",
                                  flexDirection: "column",
                                  gap: 8,
                                }}
                              >
                                <div
                                  style={{
                                    display: "flex",
                                    alignItems: "center",
                                    justifyContent: "space-between",
                                    gap: 8,
                                    flexWrap: "wrap",
                                  }}
                                >
                                  <span style={{ fontSize: 12.5, fontWeight: 700 }}>
                                    {t("kuku.macPreLoginTitle")}
                                  </span>
                                  <span
                                    className={`kr-status-pill ${macPrelogin.service_installed ? "online" : ""}`}
                                    style={{ fontSize: 10.5 }}
                                  >
                                    {macPrelogin.service_installed
                                      ? t("kuku.macPreLoginInstalled")
                                      : t("kuku.macPreLoginNotInstalled")}
                                  </span>
                                </div>
                                <div
                                  style={{
                                    fontSize: 11.5,
                                    color: "var(--text-muted)",
                                    lineHeight: 1.5,
                                  }}
                                >
                                  {t("kuku.macPreLoginDesc")}
                                </div>
                                <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                                  <Button
                                    type="button"
                                    size="sm"
                                    disabled={macPreloginBusy}
                                    onClick={() => {
                                      setMacPreloginBusy(true);
                                      setMacPreloginMsg(null);
                                      void remoteApi
                                        .installMacosPreloginService()
                                        .then((st) => {
                                          setMacPrelogin(st);
                                          setMacPreloginMsg(t("kuku.macPreLoginSuccessToast"));
                                          onRefreshAgentStatus();
                                        })
                                        .catch((err: unknown) => {
                                          setMacPreloginMsg(String(err));
                                        })
                                        .finally(() => setMacPreloginBusy(false));
                                    }}
                                  >
                                    {t("kuku.macPreLoginInstallBtn")}
                                  </Button>
                                  {macPrelogin.service_installed && (
                                    <Button
                                      type="button"
                                      variant="outline" size="sm"
                                      disabled={macPreloginBusy}
                                      onClick={() => {
                                        setMacPreloginBusy(true);
                                        setMacPreloginMsg(null);
                                        void remoteApi
                                          .uninstallMacosPreloginService()
                                          .then((st) => {
                                            setMacPrelogin(st);
                                            setMacPreloginMsg(t("kuku.macPreLoginRemovedToast"));
                                          })
                                          .catch((err: unknown) => {
                                            setMacPreloginMsg(String(err));
                                          })
                                          .finally(() => setMacPreloginBusy(false));
                                      }}
                                    >
                                      {t("kuku.macPreLoginRemoveBtn")}
                                    </Button>
                                  )}
                                </div>

                                <div
                                  style={{
                                    marginTop: 4,
                                    padding: "8px 10px",
                                    borderRadius: 8,
                                    background: "rgba(99, 102, 241, 0.08)",
                                    border: "1px solid rgba(99, 102, 241, 0.22)",
                                    display: "flex",
                                    flexDirection: "column",
                                    gap: 6,
                                  }}
                                >
                                  <div style={{ fontSize: 12, fontWeight: 600 }}>
                                    {t("kuku.macFileVaultTitle")}
                                  </div>
                                  <div
                                    style={{
                                      fontSize: 11,
                                      color: "var(--text-secondary)",
                                      lineHeight: 1.5,
                                    }}
                                  >
                                    {macPrelogin.filevault_active
                                      ? t("kuku.macFileVaultActiveDesc")
                                      : t("kuku.macFileVaultOffDesc")}
                                  </div>
                                  {macPrelogin.filevault_active && (
                                    <div>
                                      <Button
                                        type="button"
                                        variant="outline" size="sm"
                                        onClick={() => {
                                          if (
                                            typeof window !== "undefined" &&
                                            !window.confirm(t("kuku.macFileVaultRestartConfirm"))
                                          ) {
                                            return;
                                          }
                                          void remoteApi
                                            .triggerMacosFilevaultAuthrestart()
                                            .catch((err: unknown) => {
                                              setMacPreloginMsg(String(err));
                                            });
                                        }}
                                      >
                                        {t("kuku.macFileVaultRestartBtn")}
                                      </Button>
                                    </div>
                                  )}
                                </div>

                                {macPreloginMsg && (
                                  <div
                                    style={{
                                      fontSize: 11.5,
                                      color: "var(--accent-primary, #6366f1)",
                                      fontWeight: 500,
                                    }}
                                  >
                                    {macPreloginMsg}
                                  </div>
                                )}
                              </div>
                            )}

                            {isWinDesktop && winPrelogin?.supported && (
                              <div
                                style={{
                                  marginTop: 6,
                                  paddingTop: 10,
                                  borderTop: "1px solid var(--border-subtle, rgba(255,255,255,0.08))",
                                  display: "flex",
                                  flexDirection: "column",
                                  gap: 8,
                                }}
                              >
                                <div
                                  style={{
                                    display: "flex",
                                    alignItems: "center",
                                    justifyContent: "space-between",
                                    gap: 8,
                                    flexWrap: "wrap",
                                  }}
                                >
                                  <span style={{ fontSize: 12.5, fontWeight: 700 }}>
                                    {t("kuku.winPreLoginTitle")}
                                  </span>
                                  <span
                                    className={`kr-status-pill ${winPrelogin.service_installed ? "online" : ""}`}
                                    style={{ fontSize: 10.5 }}
                                  >
                                    {winPrelogin.service_installed
                                      ? t("kuku.winPreLoginInstalled")
                                      : t("kuku.winPreLoginNotInstalled")}
                                  </span>
                                </div>
                                <div
                                  style={{
                                    fontSize: 11.5,
                                    color: "var(--text-muted)",
                                    lineHeight: 1.5,
                                  }}
                                >
                                  {t("kuku.winPreLoginDesc")}
                                </div>
                                <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                                  <Button
                                    type="button"
                                    size="sm"
                                    disabled={winPreloginBusy}
                                    onClick={() => {
                                      setWinPreloginBusy(true);
                                      setWinPreloginMsg(null);
                                      void remoteApi
                                        .installWindowsPreloginService()
                                        .then((st) => {
                                          setWinPrelogin(st);
                                          setWinPreloginMsg(t("kuku.winPreLoginSuccessToast"));
                                          onRefreshAgentStatus();
                                        })
                                        .catch((err: unknown) => {
                                          setWinPreloginMsg(String(err));
                                        })
                                        .finally(() => setWinPreloginBusy(false));
                                    }}
                                  >
                                    {t("kuku.winPreLoginInstallBtn")}
                                  </Button>
                                  {winPrelogin.service_installed && (
                                    <Button
                                      type="button"
                                      variant="outline" size="sm"
                                      disabled={winPreloginBusy}
                                      onClick={() => {
                                        setWinPreloginBusy(true);
                                        setWinPreloginMsg(null);
                                        void remoteApi
                                          .uninstallWindowsPreloginService()
                                          .then((st) => {
                                            setWinPrelogin(st);
                                            setWinPreloginMsg(t("kuku.winPreLoginRemovedToast"));
                                          })
                                          .catch((err: unknown) => {
                                            setWinPreloginMsg(String(err));
                                          })
                                          .finally(() => setWinPreloginBusy(false));
                                      }}
                                    >
                                      {t("kuku.winPreLoginRemoveBtn")}
                                    </Button>
                                  )}
                                </div>
                                {winPrelogin.service_installed && (
                                  <div
                                    style={{
                                      fontSize: 11,
                                      color: "var(--text-secondary)",
                                      lineHeight: 1.45,
                                    }}
                                  >
                                    {t("kuku.winPreLoginSasNote")}
                                  </div>
                                )}
                                {winPreloginMsg && (
                                  <div
                                    style={{
                                      fontSize: 11.5,
                                      color: "var(--accent-primary, #6366f1)",
                                      fontWeight: 500,
                                    }}
                                  >
                                    {winPreloginMsg}
                                  </div>
                                )}
                              </div>
                            )}

                            {(isWinDesktop || isMacDesktop) && vddStatus?.supported && (
                              <div
                                style={{
                                  marginTop: 6,
                                  paddingTop: 10,
                                  borderTop: "1px solid var(--border-subtle, rgba(255,255,255,0.08))",
                                  display: "flex",
                                  flexDirection: "column",
                                  gap: 8,
                                }}
                              >
                                <div
                                  style={{
                                    display: "flex",
                                    alignItems: "center",
                                    justifyContent: "space-between",
                                    gap: 8,
                                    flexWrap: "wrap",
                                  }}
                                >
                                  <span style={{ fontSize: 12.5, fontWeight: 700 }}>
                                    {t("kuku.headlessVddTitle")}
                                  </span>
                                  <span
                                    className={`kr-status-pill ${vddStatus.status_code === "ready" ? "online" : ""}`}
                                    style={{ fontSize: 10.5 }}
                                  >
                                    {vddStatus.status_code === "ready"
                                      ? t("kuku.headlessVddStatusReady")
                                      : vddStatus.status_code === "os_too_old"
                                      ? t("kuku.headlessVddStatusOsTooOld")
                                      : vddStatus.status_code === "driver_disabled"
                                      ? t("kuku.headlessVddStatusDisabled")
                                      : t("kuku.headlessVddStatusMissing")}
                                  </span>
                                </div>
                                <div
                                  style={{
                                    fontSize: 11.5,
                                    color: "var(--text-muted)",
                                    lineHeight: 1.5,
                                  }}
                                >
                                  {t("kuku.headlessVddDesc")}
                                </div>
                                <div
                                  style={{
                                    fontSize: 11,
                                    color: "var(--text-secondary)",
                                    padding: "6px 8px",
                                    borderRadius: 7,
                                    background: "var(--bg-elevated)",
                                    border: "1px solid var(--border-subtle)",
                                    lineHeight: 1.5,
                                  }}
                                >
                                  {t("kuku.headlessVddDiagSummary", {
                                    phys: vddStatus.physical_display_count,
                                    virt: vddStatus.virtual_display_count,
                                    gpu: vddStatus.preferred_gpu || "default",
                                  })}
                                  {vddStatus.driver_name ? ` · ${vddStatus.driver_name}` : ""}
                                  {vddStatus.basic_display_only
                                    ? ` · ${t("kuku.headlessVddBasicDisplayWarn")}`
                                    : ""}
                                </div>
                                <label style={desktopToggleTileStyle}>
                                  <div style={{ minWidth: 0 }}>
                                    <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                                      {t("kuku.headlessVddAutoToggleTitle")}
                                    </div>
                                    <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                                      {t("kuku.headlessVddAutoToggleDesc")}
                                    </div>
                                  </div>
                                  <Switch
                                    disabled={vddBusy}
                                    checked={vddStatus.headless_auto_enabled}
                                    onCheckedChange={(checked) => {
                                      const next = checked;
                                      setVddBusy(true);
                                      setVddMsg(null);
                                      void remoteApi
                                        .setHeadlessVirtualDisplayPref(next)
                                        .then((st) => {
                                          setVddStatus(st);
                                          onRefreshAgentStatus();
                                        })
                                        .catch((err: unknown) => {
                                          setVddMsg(String(err));
                                        })
                                        .finally(() => setVddBusy(false));
                                    }}
                                  />
                                </label>
                                <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                                  {isWinDesktop && vddStatus.status_code !== "ready" && (
                                    <Button
                                      type="button"
                                      size="sm"
                                      disabled={vddBusy || !vddStatus.os_compatible}
                                      onClick={() => {
                                        setVddBusy(true);
                                        setVddMsg(null);
                                        void remoteApi
                                          .prepareLocalVirtualDisplayDriver(false)
                                          .then((st) => {
                                            setVddStatus(st);
                                            setVddMsg(t("kuku.headlessVddDriverReadyToast"));
                                            onRefreshAgentStatus();
                                          })
                                          .catch((err: unknown) => {
                                            setVddMsg(String(err));
                                          })
                                          .finally(() => setVddBusy(false));
                                      }}
                                    >
                                      {t("kuku.headlessVddInstallDriverBtn")}
                                    </Button>
                                  )}
                                  <Button
                                    type="button"
                                    variant={vddStatus.virtual_display_count > 0 ? "outline" : "default"} size="sm"
                                    disabled={vddBusy || !vddStatus.os_compatible}
                                    onClick={() => {
                                      const wantActive = vddStatus.virtual_display_count === 0;
                                      setVddBusy(true);
                                      setVddMsg(null);
                                      void remoteApi
                                        .setLocalVirtualDisplayActive(wantActive)
                                        .then((st) => {
                                          setVddStatus(st);
                                          setVddMsg(
                                            wantActive
                                              ? t("kuku.headlessVddActivatedToast")
                                              : t("kuku.headlessVddRemovedToast")
                                          );
                                          onRefreshAgentStatus();
                                        })
                                        .catch((err: unknown) => {
                                          setVddMsg(String(err));
                                        })
                                        .finally(() => setVddBusy(false));
                                    }}
                                  >
                                    {vddStatus.virtual_display_count > 0
                                      ? t("kuku.headlessVddDeactivateBtn")
                                      : t("kuku.headlessVddActivateBtn")}
                                  </Button>
                                  <Button
                                    type="button"
                                    variant="outline" size="sm"
                                    disabled={vddBusy}
                                    onClick={() => {
                                      setVddBusy(true);
                                      setVddMsg(null);
                                      void remoteApi
                                        .getVirtualDisplayHostStatus()
                                        .then((st) => setVddStatus(st))
                                        .catch((err: unknown) => setVddMsg(String(err)))
                                        .finally(() => setVddBusy(false));
                                    }}
                                  >
                                    {t("kuku.headlessVddRefreshBtn")}
                                  </Button>
                                </div>
                                {vddMsg && (
                                  <div
                                    style={{
                                      fontSize: 11.5,
                                      color: "var(--accent-primary, #6366f1)",
                                      fontWeight: 500,
                                    }}
                                  >
                                    {vddMsg}
                                  </div>
                                )}
                              </div>
                            )}
                          </>
                        ) : (
                          <>
                            <label
                              style={{
                                display: "flex",
                                alignItems: "center",
                                justifyContent: "space-between",
                                gap: 8,
                                cursor: "pointer",
                              }}
                            >
                              <div style={{ minWidth: 0 }}>
                                <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                                  {t("kuku.rememberHostStateTitle")}
                                </div>
                                <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                                  {t("kuku.rememberHostStateDesc")}
                                </div>
                              </div>
                              <Switch
                                checked={agentHostStatus.remember_hosting_state ?? true}
                                onCheckedChange={(checked) =>
                                  onUpdateHostPreferences?.({
                                    rememberHostingState: checked,
                                  })
                                }
                              />
                            </label>

                            <label
                              style={{
                                display: "flex",
                                alignItems: "center",
                                justifyContent: "space-between",
                                gap: 8,
                                cursor: "pointer",
                              }}
                            >
                              <div style={{ minWidth: 0 }}>
                                <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                                  {t("kuku.lanOnlyModeTitle")}
                                </div>
                                <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                                  {t("kuku.lanOnlyModeDesc")}
                                </div>
                              </div>
                              <Switch
                                checked={Boolean(agentHostStatus.lan_only_mode)}
                                onCheckedChange={(checked) => {
                                  const next = checked;
                                  if (onUpdateHostPreferences) {
                                    onUpdateHostPreferences({ lanOnlyMode: next });
                                  } else {
                                    void remoteApi
                                      .setAgentHostPreferences({ lanOnlyMode: next })
                                      .then(() => onRefreshAgentStatus());
                                  }
                                }}
                              />
                            </label>

                            <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                              <div style={{ minWidth: 0 }}>
                                <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                                  {t("kuku.hostMinDirectEncTitle")}
                                </div>
                                <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                                  {t("kuku.hostMinDirectEncDesc")}
                                </div>
                              </div>
                              {renderHostMinDirectEncryptionButtons(true)}
                            </div>

                            <label
                              style={{
                                display: "flex",
                                alignItems: "center",
                                justifyContent: "space-between",
                                gap: 8,
                                cursor: "pointer",
                              }}
                            >
                              <div style={{ minWidth: 0 }}>
                                <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                                  {t("kuku.guardHidePauseHostBtnTitle")}
                                </div>
                                <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                                  {t("kuku.guardHidePauseHostBtnDesc")}
                                </div>
                              </div>
                              <Switch
                                checked={hideGuardPauseHostBtn}
                                onCheckedChange={(checked) =>
                                  handleToggleHideGuardPauseHostBtn(checked)
                                }
                              />
                            </label>

                            {!isDesktopPerms &&
                              !isIosMobile &&
                              onOpenMobileAutostartWizard && (
                                <Button
                                  type="button"
                                  variant="outline" size="sm"
                                  onClick={onOpenMobileAutostartWizard}
                                >
                                  {t("kuku.mobileAutostartBtn")}
                                </Button>
                              )}
                          </>
                        )}
                      </div>
                    </Card>
                  );
                })()}

              {!isMobile && mcpGateway && (
                <Card className="overflow-visible p-5 shadow-none" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                  <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                    <span style={{ fontSize: 14.5, fontWeight: 700 }}>
                      {t("mcpHost.gatewayCardTitle")}
                    </span>
                    {mcpGateway.running && (
                      <span className="kr-status-pill online">
                        {t("mcpHost.gatewayOnlineBadge", { count: mcpGateway.tool_count })}
                      </span>
                    )}
                  </div>
                  <div style={{ fontSize: 12, color: "var(--text-secondary)", lineHeight: 1.5 }}>
                    {t("mcpHost.gatewayDesc")}
                  </div>
                  <div
                    style={{
                      padding: "6px 9px",
                      borderRadius: 7,
                      background: "var(--bg-elevated)",
                      border: "1px solid var(--border-subtle)",
                      fontFamily: "ui-monospace, SFMono-Regular, monospace",
                      fontSize: 11.5,
                      color: "var(--text-secondary)",
                      wordBreak: "break-all",
                    }}
                  >
                    {mcpGateway.http_url}
                  </div>
                  <div className="kr-settings-toggle-grid" style={desktopToggleGridStyle}>
                    <label style={desktopToggleTileStyle}>
                      <div style={{ minWidth: 0 }}>
                        <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                          {t("mcpHost.gatewayEnableTitle")}
                        </div>
                        <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                          {t("mcpHost.gatewayEnableDesc")}
                        </div>
                      </div>
                      <Switch
                        checked={mcpGateway.running}
                        onCheckedChange={(checked) => {
                          void remoteApi
                            .setMcpGatewayEnabled(checked)
                            .then((next) => setMcpGateway(next))
                            .catch(() => {});
                        }}
                      />
                    </label>
                    <label style={desktopToggleTileStyle}>
                      <div style={{ minWidth: 0 }}>
                        <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                          {t("mcpHost.gatewayAllowOperateTitle")}
                        </div>
                        <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                          {t("mcpHost.gatewayAllowOperateDesc")}
                        </div>
                      </div>
                      <Switch
                        checked={mcpGateway.allow_agent_operate}
                        onCheckedChange={(checked) => {
                          void remoteApi
                            .setMcpAllowOperate(checked)
                            .then((next) => setMcpGateway(next))
                            .catch(() => {});
                        }}
                      />
                    </label>
                  </div>
                  <div
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: 8,
                      padding: "8px 10px",
                      borderRadius: 8,
                      border: mcpEmergencyPaused
                        ? "1px solid rgba(248, 113, 113, 0.55)"
                        : "1px solid var(--border-subtle)",
                      background: mcpEmergencyPaused
                        ? "rgba(239, 68, 68, 0.14)"
                        : "var(--bg-elevated)",
                    }}
                  >
                    <div style={{ minWidth: 0 }}>
                      <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                        {t("mcpHost.humanPauseTitle")}
                      </div>
                      <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                        {t("mcpHost.humanPauseDesc")} (Ctrl+Alt+Shift+P)
                      </div>
                    </div>
                    <Button
                      type="button"
                      variant={mcpEmergencyPaused ? "destructive" : "outline"} size="sm"
                      style={
                        mcpEmergencyPaused
                          ? { background: "#dc2626", borderColor: "#ef4444", color: "#fff" }
                          : undefined
                      }
                      onClick={() => void handleToggleMcpHumanPause()}
                    >
                      {mcpEmergencyPaused
                        ? t("mcpHost.humanPauseResumeBtn")
                        : t("mcpHost.humanPauseBtn")}
                    </Button>
                  </div>
                  <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                    <Button
                      type="button"
                      size="sm"
                      style={{ flex: 1 }}
                      onClick={() => {
                        void navigator.clipboard
                          ?.writeText(mcpGateway.stdio_config_json)
                          .then(() => {
                            setMcpCopiedNotice(true);
                            window.setTimeout(() => setMcpCopiedNotice(false), 2200);
                          })
                          .catch(() => {});
                      }}
                    >
                      {t("mcpHost.gatewayCopyStdio")}
                    </Button>
                    <Button
                      type="button"
                      variant="outline" size="sm"
                      style={{ flex: 1 }}
                      onClick={() => {
                        void navigator.clipboard
                          ?.writeText(mcpGateway.http_config_json)
                          .then(() => {
                            setMcpCopiedNotice(true);
                            window.setTimeout(() => setMcpCopiedNotice(false), 2200);
                          })
                          .catch(() => {});
                      }}
                    >
                      {t("mcpHost.gatewayCopyHttp")}
                    </Button>
                  </div>
                  {mcpCopiedNotice && (
                    <div style={{ fontSize: 11.5, color: "var(--online-text)" }}>
                      {t("mcpHost.gatewayCopiedToast")}
                    </div>
                  )}
                  <div style={{ borderTop: "1px solid var(--border-subtle)", paddingTop: 8 }}>
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 8,
                      }}
                    >
                      <Button
                        type="button"
                        variant="outline" size="sm"
                        style={{ fontSize: 12 }}
                        onClick={() => {
                          const next = !mcpAuditExpanded;
                          setMcpAuditExpanded(next);
                          if (next) void loadMcpAuditLogs();
                        }}
                      >
                        {mcpAuditExpanded
                          ? t("mcpHost.auditHideBtn")
                          : t("mcpHost.auditShowBtn")}
                      </Button>
                      {mcpAuditExpanded && (
                        <Button
                          type="button"
                          variant="outline" size="sm"
                          style={{ fontSize: 11.5 }}
                          disabled={mcpAuditLoading}
                          onClick={() => void loadMcpAuditLogs()}
                        >
                          {t("mcpHost.auditRefreshBtn")}
                        </Button>
                      )}
                    </div>
                    {mcpAuditExpanded && (
                      <div
                        style={{
                          marginTop: 8,
                          maxHeight: 220,
                          overflowY: "auto",
                          padding: "8px 10px",
                          borderRadius: 8,
                          background: "var(--bg-elevated)",
                          border: "1px solid var(--border-subtle)",
                          fontFamily: "ui-monospace, SFMono-Regular, monospace",
                          fontSize: 11,
                          display: "flex",
                          flexDirection: "column",
                          gap: 5,
                        }}
                      >
                        {mcpAuditEntries.length === 0 ? (
                          <div style={{ color: "var(--text-muted)" }}>
                            {t("mcpHost.auditEmpty")}
                          </div>
                        ) : (
                          mcpAuditEntries.map((entry, idx) => (
                            <div
                              key={idx}
                              style={{
                                borderBottom: "1px solid var(--border-subtle)",
                                paddingBottom: 4,
                                wordBreak: "break-all",
                                color: "var(--text-secondary)",
                              }}
                            >
                              {JSON.stringify(entry)}
                            </div>
                          ))
                        )}
                      </div>
                    )}
                  </div>
                </Card>
              )}
            </>
          )}

          {/* ================= 4. GENERAL & APPEARANCE ================= */}
          {activeMenu === "general" && (
            <>
            <Card className="overflow-visible p-5 shadow-none" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
              <div style={{ fontSize: 14.5, fontWeight: 700 }}>{t("mobile.mePrefsSection")}</div>
              {onSaveDeviceName && (
                <div style={{ display: "flex", flexDirection: "column", gap: 5 }}>
                  <span style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                    {t("kuku.deviceNameLabel")}
                  </span>
                  <div style={{ display: "flex", gap: 6 }}>
                    <Input
                      style={{ flex: 1, minWidth: 0 }}
                      value={deviceNameDraft}
                      onChange={(e) => setDeviceNameDraft(e.target.value)}
                      placeholder={agentHostStatus?.host_name || t("kuku.deviceNamePlaceholder")}
                    />
                    <Button
                      type="button"
                      size="sm"
                      onClick={() => onSaveDeviceName(deviceNameDraft.trim() || null)}
                    >
                      {t("kuku.deviceNameSaveBtn")}
                    </Button>
                  </div>
                </div>
              )}
              <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10 }}>
                <span style={{ fontSize: 13, color: "var(--text-secondary)" }}>
                  {t("mobile.meLanguageLabel")}
                </span>
                <KrSelect
                  className="kr-input"
                  ariaLabel={t("mobile.meLanguageLabel")}
                  value={language}
                  onChange={(val) => setLanguage(val)}
                  style={{ width: 170 }}
                  options={locales.map((loc) => ({
                    value: loc.code,
                    label: loc.nativeName,
                  }))}
                />
              </div>
              {props.themePrefs && props.onChangeThemePrefs ? (
                <div
                  style={{
                    marginTop: 4,
                    paddingTop: 12,
                    borderTop: "1px solid var(--border-subtle)",
                  }}
                >
                  <ThemePaletteControls
                    t={t}
                    prefs={props.themePrefs}
                    onChangePrefs={props.onChangeThemePrefs}
                    showLayoutSwitch={!isMobile}
                  />
                </div>
              ) : (
                <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10 }}>
                  <span style={{ fontSize: 13, color: "var(--text-secondary)" }}>
                    {t("mobile.meThemeLabel")}
                  </span>
                  <Button
                    variant="outline" size="sm"
                    style={{ minWidth: 110 }}
                    onClick={() => setTheme(theme === "dark" ? "light" : "dark")}
                  >
                    {theme === "dark" ? t("app.themeLight") : t("app.themeDark")}
                  </Button>
                </div>
              )}
            </Card>
            <Card className="overflow-visible p-5 shadow-none" style={{ gap: 15 }}>
              <h3 className="text-sm font-semibold">{t("desk.sessions")}</h3>
              <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap",
                }}
              >
                <div style={{ minWidth: 0, flex: 1 }}>
                  <div style={{ fontSize: 13, fontWeight: 700 }}>
                    {t("kuku.dynNetTitle")}
                  </div>
                  <div style={{ fontSize: 11.5, color: "var(--text-muted)", marginTop: 3 }}>
                    {dynNetProfile
                      ? t("kuku.dynNetDescActive", {
                          rev: dynNetProfile.revision,
                          label: dynNetProfile.profile_label,
                          lanMbps: Math.round(dynNetProfile.lan_auto_bitrate_kbps / 1000),
                          wanMbps: (dynNetProfile.wan_p2p_auto_bitrate_kbps / 1000).toFixed(1),
                        })
                      : t("kuku.dynNetDescFallback")}
                  </div>
                </div>
                  <Button
                    type="button"
                    size="sm"
                    disabled={syncingNetProfile}
                    onClick={() => void handleSyncDynamicNetworkProfile()}
                  >
                    {syncingNetProfile ? t("kuku.dynNetSyncingBtn") : t("kuku.dynNetSyncBtn")}
                  </Button>
                </div>

                <div
                  style={{
                    marginTop: 4,
                    paddingTop: 14,
                    borderTop: "1px solid var(--border-subtle)",
                    display: "flex",
                    flexDirection: "column",
                    gap: 11,
                  }}
                >
                  <div>
                    <div style={{ fontSize: 13.5, fontWeight: 700, color: "var(--text-strong)" }}>
                      {t("stage.sessionBgPrefsTitle")}
                    </div>
                    <div style={{ fontSize: 11.5, color: "var(--text-muted)", marginTop: 2, lineHeight: 1.45 }}>
                      {t("stage.sessionBgPrefsDesc")}
                    </div>
                  </div>

                  <label
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: 12,
                      cursor: "pointer",
                    }}
                  >
                    <div style={{ minWidth: 0 }}>
                      <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                        {t("stage.prefKeepConnOnExitTitle")}
                      </div>
                      <div style={{ fontSize: 11, color: "var(--text-muted)", marginTop: 2, lineHeight: 1.45 }}>
                        {t("stage.prefKeepConnOnExitDesc")}
                      </div>
                    </div>
                    <Switch
                      checked={stagePrefs.keepConnectionOnStageExit}
                      onCheckedChange={(checked) =>
                        updateStagePrefs({ keepConnectionOnStageExit: checked })
                      }
                    />
                  </label>

                  <label
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: 12,
                      cursor: "pointer",
                    }}
                  >
                    <div style={{ minWidth: 0 }}>
                      <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                        {t("stage.smartClipPrefTitle")}
                      </div>
                      <div style={{ fontSize: 11, color: "var(--text-muted)", marginTop: 2, lineHeight: 1.45 }}>
                        {t("stage.smartClipPrefDesc")}
                      </div>
                    </div>
                    <Switch
                      checked={stagePrefs.smartClipboardEnabled ?? true}
                      onCheckedChange={(checked) =>
                        updateStagePrefs({ smartClipboardEnabled: checked })
                      }
                    />
                  </label>

                  <label
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: 12,
                      cursor: "pointer",
                    }}
                  >
                    <div style={{ minWidth: 0 }}>
                      <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                        {t("stage.clipboardFilePromptPrefTitle")}
                      </div>
                      <div style={{ fontSize: 11, color: "var(--text-muted)", marginTop: 2, lineHeight: 1.45 }}>
                        {t("stage.clipboardFilePromptPrefDesc")}
                      </div>
                    </div>
                    <Switch
                      checked={stagePrefs.clipboardFilePromptEnabled ?? true}
                      onCheckedChange={(checked) => {
                        triggerHapticSafe("light");
                        updateStagePrefs({ clipboardFilePromptEnabled: checked });
                      }}
                    />
                  </label>

                  {(stagePrefs.smartClipboardEnabled ?? true) && (() => {
                    const currentClipWin: SmartClipboardWindowMinutes =
                      stagePrefs.smartClipboardWindowMinutes ?? 5;
                    const clipWinOptions: Array<{
                      minutes: SmartClipboardWindowMinutes;
                      label: string;
                    }> = [
                      { minutes: 1, label: t("stage.smartClipWin1m") },
                      { minutes: 5, label: t("stage.smartClipWin5m") },
                      { minutes: 15, label: t("stage.smartClipWin15m") },
                      { minutes: 0, label: t("stage.smartClipWinUnlimited") },
                    ];
                    return (
                      <div style={{ display: "flex", flexDirection: "column", gap: 7 }}>
                        <div>
                          <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                            {t("stage.smartClipWindowTitle")}
                          </div>
                          <div
                            style={{
                              fontSize: 11,
                              color: "var(--text-muted)",
                              marginTop: 2,
                              lineHeight: 1.45,
                            }}
                          >
                            {t("stage.smartClipWindowDesc")}
                          </div>
                        </div>
                        <div
                          role="group"
                          aria-label={t("stage.smartClipWindowTitle")}
                          style={{
                            display: "flex",
                            gap: 6,
                            background: "var(--bg-subbox)",
                            padding: 3,
                            borderRadius: 8,
                            border: "1px solid var(--border-subtle)",
                          }}
                        >
                          {clipWinOptions.map((opt) => {
                            const active = currentClipWin === opt.minutes;
                            return (
                              <Button
                                key={opt.minutes}
                                type="button"
                                aria-pressed={active} variant="ghost" size="sm" className="ku-pref-choice"
                                onClick={() => {
                                  triggerHapticSafe("light");
                                  updateStagePrefs({
                                    smartClipboardWindowMinutes: opt.minutes,
                                  });
                                }}
                              >
                                {opt.label}
                              </Button>
                            );
                          })}
                        </div>
                      </div>
                    );
                  })()}

                  {isMobile && !isWebControllerRuntime() && (
                    <label
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 12,
                        cursor: "pointer",
                      }}
                    >
                      <div style={{ minWidth: 0 }}>
                        <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                          {t("stage.prefMobileAutoPipTitle")}
                        </div>
                        <div style={{ fontSize: 11, color: "var(--text-muted)", marginTop: 2, lineHeight: 1.45 }}>
                          {t("stage.prefMobileAutoPipDesc")}
                        </div>
                      </div>
                      <Switch
                        checked={stagePrefs.mobileAutoPipOnBackground}
                        onCheckedChange={(checked) =>
                          updateStagePrefs({ mobileAutoPipOnBackground: checked })
                        }
                      />
                    </label>
                  )}

                  {isMobile && (() => {
                    const currentOrientMode: MobileStageOrientationMode =
                      stagePrefs.mobileDefaultOrientation ?? "keep_portrait";
                    const orientOptions: Array<{
                      mode: MobileStageOrientationMode;
                      label: string;
                    }> = [
                      { mode: "keep_portrait", label: t("kuku.mobileDefaultOrientPortrait") },
                      { mode: "auto_landscape", label: t("kuku.mobileDefaultOrientAuto") },
                      { mode: "always_landscape", label: t("kuku.mobileDefaultOrientLandscape") },
                    ];
                    return (
                      <div style={{ display: "flex", flexDirection: "column", gap: 7 }}>
                        <div>
                          <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                            {t("kuku.mobileDefaultOrientTitle")}
                          </div>
                          <div
                            style={{
                              fontSize: 11,
                              color: "var(--text-muted)",
                              marginTop: 2,
                              lineHeight: 1.45,
                            }}
                          >
                            {t("kuku.mobileDefaultOrientDesc")}
                          </div>
                        </div>
                        <div
                          role="group"
                          aria-label={t("kuku.mobileDefaultOrientTitle")}
                          style={{
                            display: "flex",
                            gap: 6,
                            background: "var(--bg-subbox)",
                            padding: 3,
                            borderRadius: 8,
                            border: "1px solid var(--border-subtle)",
                          }}
                        >
                          {orientOptions.map((opt) => {
                            const active = currentOrientMode === opt.mode;
                            return (
                              <Button
                                key={opt.mode}
                                type="button"
                                aria-pressed={active} variant="ghost" size="sm" className="ku-pref-choice"
                                onClick={() => {
                                  triggerHapticSafe("light");
                                  updateStagePrefs({
                                    mobileDefaultOrientation: opt.mode,
                                  });
                                }}
                              >
                                {opt.label}
                              </Button>
                            );
                          })}
                        </div>
                      </div>
                    );
                  })()}

                  {(() => {
                    const currentImeBarMode =
                      (
                        stagePrefs as {
                          mobileImeShortcutBarMode?: "always" | "landscape_auto" | "never";
                        }
                      ).mobileImeShortcutBarMode ?? "landscape_auto";
                    const imeBarOptions: Array<{
                      mode: "always" | "landscape_auto" | "never";
                      label: string;
                    }> = [
                      { mode: "always", label: t("kuku.imeShortcutBarAlways") },
                      { mode: "landscape_auto", label: t("kuku.imeShortcutBarLandscapeAuto") },
                      { mode: "never", label: t("kuku.imeShortcutBarNever") },
                    ];
                    return (
                      <div style={{ display: "flex", flexDirection: "column", gap: 7 }}>
                        <div>
                          <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                            {t("kuku.imeShortcutBarTitle")}
                          </div>
                          <div
                            style={{
                              fontSize: 11,
                              color: "var(--text-muted)",
                              marginTop: 2,
                              lineHeight: 1.45,
                            }}
                          >
                            {t("kuku.imeShortcutBarDesc")}
                          </div>
                        </div>
                        <div
                          role="group"
                          aria-label={t("kuku.imeShortcutBarTitle")}
                          style={{
                            display: "flex",
                            gap: 6,
                            background: "var(--bg-subbox)",
                            padding: 3,
                            borderRadius: 8,
                            border: "1px solid var(--border-subtle)",
                          }}
                        >
                          {imeBarOptions.map((opt) => {
                            const active = currentImeBarMode === opt.mode;
                            return (
                              <Button
                                key={opt.mode}
                                type="button"
                                aria-pressed={active} variant="ghost" size="sm" className="ku-pref-choice"
                                onClick={() => {
                                  triggerHapticSafe("light");
                                  updateStagePrefs({
                                    mobileImeShortcutBarMode: opt.mode,
                                  } as Partial<StageShortcutPreferences>);
                                }}
                              >
                                {opt.label}
                              </Button>
                            );
                          })}
                        </div>
                      </div>
                    );
                  })()}

                  {(() => {
                    const currentImeBarStyle =
                      stagePrefs.mobileImeShortcutBarStyle ?? "standard";
                    const imeStyleOptions = [
                      { mode: "standard" as const, label: t("kuku.imeShortcutBarStyleStandard") },
                      { mode: "termux" as const, label: t("kuku.imeShortcutBarStyleTermux") },
                    ];
                    return (
                      <div style={{ display: "flex", flexDirection: "column", gap: 7 }}>
                        <div>
                          <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                            {t("kuku.imeShortcutBarStyleTitle")}
                          </div>
                          <div
                            style={{
                              fontSize: 11,
                              color: "var(--text-muted)",
                              marginTop: 2,
                              lineHeight: 1.45,
                            }}
                          >
                            {t("kuku.imeShortcutBarStyleDesc")}
                          </div>
                        </div>
                        <div
                          role="group"
                          aria-label={t("kuku.imeShortcutBarStyleTitle")}
                          style={{
                            display: "flex",
                            gap: 6,
                            background: "var(--bg-subbox)",
                            padding: 3,
                            borderRadius: 8,
                            border: "1px solid var(--border-subtle)",
                          }}
                        >
                          {imeStyleOptions.map((opt) => {
                            const active = currentImeBarStyle === opt.mode;
                            return (
                              <Button
                                key={opt.mode}
                                type="button"
                                aria-pressed={active}
                                variant="ghost"
                                size="sm"
                                className="ku-pref-choice"
                                onClick={() => {
                                  triggerHapticSafe("light");
                                  updateStagePrefs({
                                    mobileImeShortcutBarStyle: opt.mode,
                                  });
                                }}
                              >
                                {opt.label}
                              </Button>
                            );
                          })}
                        </div>
                      </div>
                    );
                  })()}

                  {(() => {
                    const currentPcLayout =
                      stagePrefs.mobilePcKeyboardLayout ?? "classic_2page";
                    const pcLayoutOptions = [
                      { mode: "classic_2page" as const, label: t("kuku.pcKbdLayoutClassic") },
                      { mode: "full_pc" as const, label: t("kuku.pcKbdLayoutFull") },
                    ];
                    return (
                      <div style={{ display: "flex", flexDirection: "column", gap: 7 }}>
                        <div>
                          <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                            {t("kuku.pcKbdLayoutTitle")}
                          </div>
                          <div
                            style={{
                              fontSize: 11,
                              color: "var(--text-muted)",
                              marginTop: 2,
                              lineHeight: 1.45,
                            }}
                          >
                            {t("kuku.pcKbdLayoutDesc")}
                          </div>
                        </div>
                        <div
                          role="group"
                          aria-label={t("kuku.pcKbdLayoutTitle")}
                          style={{
                            display: "flex",
                            gap: 6,
                            background: "var(--bg-subbox)",
                            padding: 3,
                            borderRadius: 8,
                            border: "1px solid var(--border-subtle)",
                          }}
                        >
                          {pcLayoutOptions.map((opt) => {
                            const active = currentPcLayout === opt.mode;
                            return (
                              <Button
                                key={opt.mode}
                                type="button"
                                aria-pressed={active}
                                variant="ghost"
                                size="sm"
                                className="ku-pref-choice"
                                onClick={() => {
                                  triggerHapticSafe("light");
                                  updateStagePrefs({
                                    mobilePcKeyboardLayout: opt.mode,
                                  });
                                }}
                              >
                                {opt.label}
                              </Button>
                            );
                          })}
                        </div>
                      </div>
                    );
                  })()}

                  {(() => {
                    const currentTopBarMode: StageTopBarMode =
                      isMobile && stagePrefs.stageTopBarMode === "pinned"
                        ? "auto"
                        : stagePrefs.stageTopBarMode ?? "auto";
                    const topBarOptions: Array<{
                      mode: StageTopBarMode;
                      label: string;
                    }> = isMobile
                      ? [
                          { mode: "auto", label: t("stage.topBarModeAuto") },
                          { mode: "auto_hide", label: t("stage.topBarModeAutoHide") },
                          { mode: "locked_hidden", label: t("stage.topBarModeLockedHidden") },
                        ]
                      : [
                          { mode: "auto", label: t("stage.topBarModeAuto") },
                          { mode: "pinned", label: t("stage.topBarModePinned") },
                          { mode: "auto_hide", label: t("stage.topBarModeAutoHide") },
                          { mode: "locked_hidden", label: t("stage.topBarModeLockedHidden") },
                        ];
                    return (
                      <div style={{ display: "flex", flexDirection: "column", gap: 7 }}>
                        <div>
                          <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                            {isMobile
                              ? t("kuku.mobileTopHudModeTitle")
                              : t("stage.topBarModeLabel")}
                          </div>
                          <div
                            style={{
                              fontSize: 11,
                              color: "var(--text-muted)",
                              marginTop: 2,
                              lineHeight: 1.45,
                            }}
                          >
                            {isMobile
                              ? t("kuku.mobileTopHudModeDesc")
                              : t("stage.topBarModeDesc")}
                          </div>
                        </div>
                        <div
                          role="group"
                          aria-label={
                            isMobile
                              ? t("kuku.mobileTopHudModeTitle")
                              : t("stage.topBarModeLabel")
                          }
                          style={{
                            display: "flex",
                            gap: 6,
                            background: "var(--bg-subbox)",
                            padding: 3,
                            borderRadius: 8,
                            border: "1px solid var(--border-subtle)",
                          }}
                        >
                          {topBarOptions.map((opt) => {
                            const active = currentTopBarMode === opt.mode;
                            return (
                              <Button
                                key={opt.mode}
                                type="button"
                                aria-pressed={active} variant="ghost" size="sm" className="ku-pref-choice"
                                onClick={() => {
                                  triggerHapticSafe("light");
                                  if (opt.mode === "locked_hidden") {
                                    const { patch } = computeToggleLockHideTopBarPatch(
                                      stagePrefs,
                                      !isMobile
                                    );
                                    updateStagePrefs(patch);
                                  } else {
                                    updateStagePrefs({ stageTopBarMode: opt.mode });
                                  }
                                }}
                              >
                                {opt.label}
                              </Button>
                            );
                          })}
                        </div>
                      </div>
                    );
                  })()}

                  {!isMobile && !isWebControllerRuntime() && (() => {
                    const currentWindowMode: DesktopStageWindowMode =
                      stagePrefs.desktopStageWindowMode ?? "tabs";
                    const windowModeOptions: Array<{
                      mode: DesktopStageWindowMode;
                      label: string;
                    }> = [
                      { mode: "tabs", label: t("stage.desktopWindowModeTabs") },
                      { mode: "separate", label: t("stage.desktopWindowModeSeparate") },
                    ];
                    return (
                      <div style={{ display: "flex", flexDirection: "column", gap: 7 }}>
                        <div>
                          <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                            {t("stage.desktopWindowModeTitle")}
                          </div>
                          <div
                            style={{
                              fontSize: 11,
                              color: "var(--text-muted)",
                              marginTop: 2,
                              lineHeight: 1.45,
                            }}
                          >
                            {t("stage.desktopWindowModeDesc")}
                          </div>
                        </div>
                        <div
                          role="group"
                          aria-label={t("stage.desktopWindowModeTitle")}
                          style={{
                            display: "flex",
                            gap: 6,
                            background: "var(--bg-subbox)",
                            padding: 3,
                            borderRadius: 8,
                            border: "1px solid var(--border-subtle)",
                          }}
                        >
                          {windowModeOptions.map((opt) => {
                            const active = currentWindowMode === opt.mode;
                            return (
                              <Button
                                key={opt.mode}
                                type="button"
                                aria-pressed={active}
                                variant="ghost"
                                size="sm"
                                className="ku-pref-choice"
                                onClick={() => {
                                  triggerHapticSafe("light");
                                  updateStagePrefs({ desktopStageWindowMode: opt.mode });
                                }}
                              >
                                {opt.label}
                              </Button>
                            );
                          })}
                        </div>
                        <label style={desktopToggleTileStyle}>
                          <div style={{ minWidth: 0 }}>
                            <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                              {t("stage.desktopSeparateWindowTitle")}
                            </div>
                            <div style={{ fontSize: 11, color: "var(--text-muted)", lineHeight: 1.45 }}>
                              {t("stage.desktopSeparateWindowDesc")}
                            </div>
                          </div>
                          <Switch
                            checked={stagePrefs.desktopSeparateStageWindow}
                            onCheckedChange={(checked) => {
                              triggerHapticSafe("light");
                              updateStagePrefs({ desktopSeparateStageWindow: checked });
                            }}
                          />
                        </label>
                      </div>
                    );
                  })()}
                </div>

                {!isNativeMobilePlatform && (
                <div
                  style={{
                    marginTop: 4,
                    paddingTop: 14,
                    borderTop: "1px solid var(--border-subtle)",
                    display: "flex",
                    flexDirection: "column",
                    gap: 11,
                  }}
                >
                  <div>
                    <div style={{ fontSize: 13.5, fontWeight: 700, color: "var(--text-strong)" }}>
                      {t("stage.shortcutPrefsTitle")}
                    </div>
                    <div style={{ fontSize: 11.5, color: "var(--text-muted)", marginTop: 2, lineHeight: 1.45 }}>
                      {t("stage.shortcutPrefsDesc")}
                    </div>
                  </div>

                  <div
                    style={{
                      display: "flex",
                      flexDirection: "column",
                      gap: 7,
                      padding: "9px 10px",
                      borderRadius: 9,
                      background: "var(--bg-elevated)",
                      border: "1px solid var(--border-subtle)",
                    }}
                  >
                    <div style={{ minWidth: 0 }}>
                      <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                        {t("stage.prefMacWinKeymapTitle")}
                      </div>
                      <div style={{ fontSize: 11, color: "var(--text-muted)", marginTop: 1, lineHeight: 1.4 }}>
                        {t("stage.prefMacWinKeymapDesc")}
                      </div>
                    </div>
                    <div
                      style={{
                        display: "flex",
                        gap: 4,
                        padding: 3,
                        borderRadius: 8,
                        background: "var(--bg-muted, rgba(128,128,128,0.12))",
                      }}
                    >
                      {(
                        [
                          {
                            mode: "smart_hybrid" as MacWinKeymapMode,
                            label: t("stage.prefMacWinKeymapHybrid"),
                          },
                          {
                            mode: "direct" as MacWinKeymapMode,
                            label: t("stage.prefMacWinKeymapDirect"),
                          },
                          {
                            mode: "swap_cmd_ctrl" as MacWinKeymapMode,
                            label: t("stage.prefMacWinKeymapSwap"),
                          },
                        ] as const
                      ).map((opt) => {
                        const active = stagePrefs.macWinKeymapMode === opt.mode;
                        return (
                          <Button
                            key={opt.mode}
                            type="button"
                            aria-pressed={active} variant="ghost" size="sm" className="ku-pref-choice"
                            onClick={() => {
                              triggerHapticSafe("light");
                              updateStagePrefs({ macWinKeymapMode: opt.mode });
                            }}
                          >
                            {opt.label}
                          </Button>
                        );
                      })}
                    </div>
                    <div style={{ fontSize: 11, color: "var(--text-muted)", lineHeight: 1.45 }}>
                      {t(
                        stagePrefs.macWinKeymapMode === "smart_hybrid"
                          ? "stage.prefMacWinKeymapHybridHint"
                          : stagePrefs.macWinKeymapMode === "swap_cmd_ctrl"
                          ? "stage.prefMacWinKeymapSwapHint"
                          : "stage.prefMacWinKeymapDirectHint"
                      )}
                    </div>
                  </div>

                  <div className="kr-settings-toggle-grid" style={desktopToggleGridStyle}>
                    {!isWebControllerRuntime() && (
                      <label style={desktopToggleTileStyle}>
                        <div style={{ minWidth: 0 }}>
                          <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                            {t("stage.prefSystemKeyGrabTitle")}
                          </div>
                          <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                            {t("stage.prefSystemKeyGrabDesc")}
                          </div>
                        </div>
                        <Switch
                          checked={stagePrefs.captureSystemShortcuts}
                          onCheckedChange={(checked) =>
                            updateStagePrefs({ captureSystemShortcuts: checked })
                          }
                        />
                      </label>
                    )}

                    <label style={desktopToggleTileStyle}>
                      <div style={{ minWidth: 0 }}>
                        <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                          {t("stage.prefTrackpadPassthroughTitle")}
                        </div>
                        <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                          {t("stage.prefTrackpadPassthroughDesc")}
                        </div>
                      </div>
                      <Switch
                        checked={stagePrefs.trackpadGesturePassthrough}
                        onCheckedChange={(checked) =>
                          updateStagePrefs({ trackpadGesturePassthrough: checked })
                        }
                      />
                    </label>

                    <label style={desktopToggleTileStyle}>
                      <div style={{ minWidth: 0 }}>
                        <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                          {t("stage.prefDoubleTapCtrlTitle")}
                        </div>
                        <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                          {t("stage.prefDoubleTapCtrlDesc")}
                        </div>
                      </div>
                      <Switch
                        checked={stagePrefs.doubleTapCtrlUnlock}
                        onCheckedChange={(checked) => updateStagePrefs({ doubleTapCtrlUnlock: checked })}
                      />
                    </label>

                    <label style={desktopToggleTileStyle}>
                      <div style={{ minWidth: 0 }}>
                        <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                          {t("stage.prefDoubleTapEscTitle")}
                        </div>
                        <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                          {t("stage.prefDoubleTapEscDesc")}
                        </div>
                      </div>
                      <Switch
                        checked={stagePrefs.doubleTapEscExit}
                        onCheckedChange={(checked) => updateStagePrefs({ doubleTapEscExit: checked })}
                      />
                    </label>
                  </div>

                  <div
                    style={{
                      display: "flex",
                      flexDirection: "column",
                      gap: 5,
                      padding: "8px 10px",
                      borderRadius: 9,
                      background: "var(--bg-elevated)",
                      border: "1px solid var(--border-subtle)",
                    }}
                  >
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                      <span style={{ fontSize: 12, fontWeight: 600 }}>
                        {t("stage.prefDoubleTapIntervalLabel")}
                      </span>
                      <span style={{ fontSize: 11.5, fontVariantNumeric: "tabular-nums", color: "var(--accent-text)", fontWeight: 700 }}>
                        {stagePrefs.doubleTapIntervalMs} ms
                      </span>
                    </div>
                    <Slider
                      aria-label={t("stage.prefDoubleTapIntervalLabel")}
                      min={200}
                      max={500}
                      step={10}
                      value={[stagePrefs.doubleTapIntervalMs]}
                      onValueChange={([next]) =>
                        updateStagePrefs({
                          doubleTapIntervalMs: next,
                          customIntervalAdjusted: true,
                        })
                      }
                      style={{ width: "100%" }}
                    />
                  </div>

                  <label
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: 12,
                      cursor: "pointer",
                    }}
                  >
                    <div style={{ minWidth: 0 }}>
                      <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                        {t("stage.prefSpaceHandPanTitle")}
                      </div>
                      <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                        {t("stage.prefSpaceHandPanDesc")}
                      </div>
                    </div>
                    <Switch
                      checked={stagePrefs.spacebarHandPan}
                      onCheckedChange={(checked) => updateStagePrefs({ spacebarHandPan: checked })}
                    />
                  </label>

                  {!isWebControllerRuntime() && (
                    <div
                      style={{
                        marginTop: 4,
                        paddingTop: 14,
                        borderTop: "1px solid var(--border-subtle)",
                        display: "flex",
                        flexDirection: "column",
                        gap: 10,
                      }}
                    >
                      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10, flexWrap: "wrap" }}>
                        <div style={{ display: "flex", alignItems: "center", gap: 8, minWidth: 0 }}>
                          <EyeOff size={15} style={{ color: "var(--accent-text)", flexShrink: 0 }} />
                          <div style={{ minWidth: 0 }}>
                            <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                              <span style={{ fontSize: 13.5, fontWeight: 700, color: "var(--text-strong)" }}>
                                {t("bossKey.sectionTitle")}
                              </span>
                              {bossKeyEnabled && bossKeyStatus && (
                                <Badge variant={bossKeyStatus.registered ? "secondary" : "destructive"}>
                                  {bossKeyStatus.registered
                                    ? t("bossKey.statusActive")
                                    : bossKeyStatus.errorCode === "hotkey_conflict"
                                    ? t("bossKey.statusConflict")
                                    : bossKeyStatus.errorCode === "wayland_unsupported"
                                    ? t("bossKey.statusWayland")
                                    : t("bossKey.statusInactive")}
                                </Badge>
                              )}
                            </div>
                            <div style={{ fontSize: 11.5, color: "var(--text-muted)", marginTop: 2, lineHeight: 1.45 }}>
                              {t("bossKey.sectionDesc")}
                            </div>
                          </div>
                        </div>
                        <Switch
                          checked={bossKeyEnabled}
                          onCheckedChange={(checked) =>
                            void handleSaveBossKeyPrefs({ bossKeyEnabled: checked })
                          }
                        />
                      </div>

                      <div
                        style={{
                          display: "flex",
                          alignItems: "center",
                          justifyContent: "space-between",
                          gap: 10,
                          flexWrap: "wrap",
                          padding: "9px 11px",
                          borderRadius: 9,
                          background: "var(--bg-elevated)",
                          border: "1px solid var(--border-subtle)",
                        }}
                      >
                        <div style={{ minWidth: 0 }}>
                          <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                            {t("bossKey.shortcutLabel")}
                          </div>
                          <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                            {bossKeyRecording
                              ? t("bossKey.recorderPrompt")
                              : t("bossKey.recorderIdleHint")}
                          </div>
                        </div>
                        <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                          <Button
                            type="button"
                            variant={bossKeyRecording ? "default" : "outline"}
                            size="sm"
                            style={{
                              minWidth: 148,
                              fontFamily: "ui-monospace, SFMono-Regular, monospace",
                            }}
                            onClick={(e) => {
                              if (bossKeyRecording) {
                                handleStopBossKeyRecording();
                              } else {
                                e.currentTarget.focus();
                                handleStartBossKeyRecording();
                              }
                            }}
                            onBlur={() => handleStopBossKeyRecording()}
                          >
                            {bossKeyRecording
                              ? t("bossKey.recorderListening")
                              : bossKeyStatus?.shortcut || bossKeyShortcut}
                          </Button>
                          <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            disabled={
                              !bossKeyEnabled ||
                              (bossKeyStatus != null && !bossKeyStatus.registered)
                            }
                            onClick={() => {
                              void remoteApi.triggerBossKey().catch(() => {});
                            }}
                          >
                            {t("bossKey.testBtn")}
                          </Button>
                        </div>
                      </div>

                      {bossKeyEnabled &&
                        bossKeyStatus &&
                        !bossKeyStatus.registered &&
                        bossKeyStatus.errorCode && (
                          <div
                            role="alert"
                            className="rounded-lg border border-destructive/40 bg-destructive/10 px-3 py-2 text-xs text-destructive"
                          >
                            {bossKeyStatus.errorCode === "hotkey_conflict"
                              ? t("bossKey.errConflict")
                              : bossKeyStatus.errorCode === "wayland_unsupported"
                              ? t("bossKey.errWayland")
                              : bossKeyStatus.errorCode === "hotkey_backend_unavailable"
                              ? t("bossKey.errBackendUnavailable")
                              : bossKeyStatus.errorCode === "hotkey_backend_timeout"
                              ? t("bossKey.errBackendTimeout")
                              : bossKeyStatus.errorCode === "shortcut_requires_modifier"
                              ? t("bossKey.errRequiresModifier")
                              : bossKeyStatus.errorCode === "unsupported_shortcut_key"
                              ? t("bossKey.errUnsupportedKey")
                              : bossKeyStatus.errorCode}
                          </div>
                        )}

                      <div className="kr-settings-toggle-grid" style={desktopToggleGridStyle}>
                        <label style={desktopToggleTileStyle}>
                          <div style={{ minWidth: 0 }}>
                            <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                              {t("bossKey.muteAudioTitle")}
                            </div>
                            <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                              {t("bossKey.muteAudioDesc")}
                            </div>
                          </div>
                          <Switch
                            checked={bossKeyMuteAudio}
                            onCheckedChange={(checked) =>
                              void handleSaveBossKeyPrefs({ bossKeyMuteAudio: checked })
                            }
                          />
                        </label>

                        <label style={desktopToggleTileStyle}>
                          <div style={{ minWidth: 0 }}>
                            <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                              {t("bossKey.hideTrayTitle")}
                            </div>
                            <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                              {t("bossKey.hideTrayDesc")}
                            </div>
                          </div>
                          <Switch
                            checked={bossKeyHideTray}
                            onCheckedChange={(checked) =>
                              void handleSaveBossKeyPrefs({ bossKeyHideTray: checked })
                            }
                          />
                        </label>
                      </div>
                    </div>
                  )}
                </div>
              )}
              <WebLocalStateCard t={t} onAfterWipe={onSignOut} />
            </Card>
            </>
          )}

          {/* ================= 5. ABOUT, CHANGELOG & USER FEEDBACK ================= */}
          {activeMenu === "about" && (
            <>
              <AppUpdateCard
                currentVersion={flavorInfo?.app_version ?? "0.1.8.0015"}
                language={language}
                t={t}
                hasActiveRemoteSession={Boolean(hosts?.some((h) => h.connected))}
              />

              <Card className="overflow-visible p-5 shadow-none" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                <div
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    gap: 10,
                    flexWrap: "wrap",
                  }}
                >
                  <div>
                    <div style={{ fontSize: 16, fontWeight: 700 }}>{t("app.brand")}</div>
                    <div style={{ fontSize: 12.5, color: "var(--text-secondary)", marginTop: 4 }}>
                      {t("app.aboutCurrentVersion", {
                        version: flavorInfo?.app_version ?? "0.1.8.0010",
                      })}{" "}
                      · {t("app.aboutPlatformBadge", { platform: flavorInfo?.os_platform ?? "native" })}
                    </div>
                    <div style={{ display: "flex", gap: 8, flexWrap: "wrap", marginTop: 8 }}>
                      <Button
                        type="button"
                        variant="outline" size="sm"
                        style={{ height: 26, minHeight: 26, padding: "0 10px", fontSize: 11.5 }}
                        onClick={() => void remoteApi.openExternalUrl("https://github.com/kukuvm/kuku-remote")}
                      >
                        GitHub · kuku-remote (AGPL-3.0) ↗
                      </Button>
                      <Button
                        type="button"
                        variant="outline" size="sm"
                        style={{ height: 26, minHeight: 26, padding: "0 10px", fontSize: 11.5 }}
                        onClick={() => void remoteApi.openExternalUrl("https://github.com/kukuvm/kuku-relay")}
                      >
                        GitHub · kuku-relay (MIT) ↗
                      </Button>
                    </div>
                  </div>
                  <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                    <Button
                      type="button"
                      size="sm"
                      onClick={() => onOpenAboutFeedback?.("feedback")}
                    >
                      {t("app.aboutFeedbackEntryBtn")}
                    </Button>
                    <Button
                      type="button"
                      variant="outline" size="sm"
                      onClick={() => onOpenAboutFeedback?.("history")}
                    >
                      {t("app.aboutTabHistory", { count: "..." }).replace(" (...)", "")}
                    </Button>
                  </div>
                </div>
              </Card>

              <Card className="overflow-visible p-5 shadow-none" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                <div style={{ fontSize: 14, fontWeight: 700 }}>{t("app.aboutChangelogHeading")}</div>
                {changelogPreview.map((cl) => (
                  <div
                    key={cl.version}
                    style={{
                      padding: "10px 12px",
                      borderRadius: 9,
                      background: "var(--bg-elevated)",
                      border: "1px solid var(--border-subtle)",
                    }}
                  >
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                      <span style={{ fontSize: 13, fontWeight: 700 }}>
                        v{cl.version} · {cl.title}
                      </span>
                      <span style={{ fontSize: 11, color: "var(--text-muted)" }}>{cl.date}</span>
                    </div>
                    <ul
                      style={{
                        margin: "6px 0 0",
                        paddingLeft: 18,
                        fontSize: 12,
                        color: "var(--text-secondary)",
                        lineHeight: 1.6,
                      }}
                    >
                      {cl.items.map((line, idx) => (
                        <li key={idx}>{line}</li>
                      ))}
                    </ul>
                  </div>
                ))}
              </Card>
            </>
          )}
        </div>
      </div>

      <AddSelfHostedRelayModal
        open={addSelfHostedModalOpen}
        onClose={() => setAddSelfHostedModalOpen(false)}
        t={t}
        language={language}
        onShowToast={onShowToast}
        onImportCode={
          onImportRelayBundleCode ??
          (async (code, passphrase) => remoteApi.importSelfHostedRelayCode(code, passphrase))
        }
        onSubmit={async (params) => {
          if (onAddSelfHostedRelay) {
            return onAddSelfHostedRelay(params);
          }
          const next = await remoteApi.addSelfHostedRelay(
            params.name,
            params.wsUrl,
            params.accessToken,
            params.serverPubkeyHex,
            params.linkMode,
            params.connectionMode
          );
          const created = next.length > 0 ? next[next.length - 1] : undefined;
          if (created) {
            setSelectedSelfHostedId(created.id);
          }
          onRefreshAgentStatus();
          onShowToast?.(t("relayDeploy.addedNodeToast"));
          return created;
        }}
      />

      <RelayBundleImportModal
        open={importRelayModalOpen}
        onClose={() => setImportRelayModalOpen(false)}
        t={t}
        onShowToast={onShowToast}
        onImport={async (code, passphrase) => {
          if (onImportRelayBundleCode) {
            return onImportRelayBundleCode(code, passphrase);
          }
          return remoteApi.importSelfHostedRelayCode(code, passphrase);
        }}
      />

      <RelayBundleExportModal
        open={exportRelayModalOpen}
        onClose={() => setExportRelayModalOpen(false)}
        t={t}
        nodes={selfHostedNodes}
        initialSelectedIds={exportSelectedNodeIds}
        onShowToast={onShowToast}
        onExportCode={async (ids, passphrase) => {
          if (onExportRelayBundleCode) {
            return onExportRelayBundleCode(ids, passphrase);
          }
          return remoteApi.exportSelfHostedRelayCode(ids, passphrase);
        }}
      />
    </div>
  );
}
