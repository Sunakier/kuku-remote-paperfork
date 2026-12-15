import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { emit as tauriEmit, listen as tauriListen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type {
  AccountSessionView,
  AgentHostStatusView,
  AnonymousCrashReportResponse,
  BossKeyStatusView,
  BuildFlavorInfo,
  BuiltinKeymapSummary,
  CloudFeedbackFollowUpRequest,
  CloudFeedbackFollowUpResponse,
  CloudFeedbackLookupTicket,
  CloudFeedbackStatusItem,
  CloudFeedbackSubmitRequest,
  CloudFeedbackSubmitResponse,
  ConnectionRouteMode,
  DiagnosticLogSnapshot,
  ConnectedHostView,
  CreatedShortcutArtifact,
  DesktopPermissionStatus,
  DiscoveredPeer,
  EphemeralTunnelInfo,
  InputDomainEvent,
  KeymapProfile,
  LocalClipboardBundle,
  LocalCrashPendingReport,
  LocalDropExpandedFile,
  LocalPackagePreview,
  LocalWolOsSetupResult,
  LocalWolReadinessReport,
  LocalWolVerifyResult,
  MeshNodeSummary,
  NetworkProxyMode,
  NetworkProxySettingsView,
  NetworkProxyTestResult,
  OfficialRelayNodeCert,
  PortMappingProbeResult,
  PortMappingRuleRuntimeView,
  PortMappingSyncSnapshot,
  PortMappingUpsertInput,
  PrivateCloudStatusView,
  RelayConnectionMode,
  RelayLinkMode,
  PublicChangelogEntry,
  RelayTransportMode,
  RemoteActiveDragBundle,
  RemoteAppEntry,
  RemoteAppLaunchUri,
  RemoteClipboardBundle,
  RemoteClipboardSyncedFiles,
  RemoteFilesListing,
  RemoteHostUpdateStatus,
  RemoteInstallOutcome,
  RemoteSessionLiveMeta,
  RemoteShortcutRequest,
  RemoteTargetSummary,
  ResolvedRemoteDropTarget,
  SavedHostBookmark,
  SelfHostedRelayNode,
  StageTabDropActionResult,
  StageTabDropProbeResult,
  StageWindowSummary,
  StageWindowTabsPayload,
  StreamQualityPreset,
  TouchSlotCommand,
  UiPreferencesView,
  WakeRemoteDeviceResult,
} from "../types/remote";

export interface SyncRemoteClipboardResult extends RemoteClipboardSyncedFiles {
  savedDir?: string | null;
}
import {
  decodeRelayBundleCode,
  encodeRelayBundleCode,
  upsertImportedRelayNodes,
} from "../utils/relayNodeCode";
import { resolveDeviceRouteModeOverrideForConnect } from "../utils/deviceRouteOverride";

export interface MobileCameraPermissionStatus {
  granted: boolean;
  permanentlyDenied: boolean;
  canAskAgain: boolean;
}

/**
 * Active localhost `frame_ws` sockets keyed by `hostId` for zero-JSON / zero-IPC binary input dispatch.
 * Automatically falls back to `invoke(...)` whenever the WebSocket is not currently open.
 */
const liveFrameSockets = new Map<string, WebSocket>();
// A zero mask may release the last held button. Only redundant hover is disposable.
const framePointerButtons = new WeakMap<WebSocket, number>();
const sessionTrafficBytes = new Map<string, number>();
const lastFallbackAckAt = new Map<string, number>();
const reusableAckBuf12 = new ArrayBuffer(12);
const reusableAckView12 = new DataView(reusableAckBuf12);
const reusableAckU8_12 = new Uint8Array(reusableAckBuf12);
const reusableAckU8_8 = new Uint8Array(reusableAckBuf12, 0, 8);
const reusablePtrBuf11 = new ArrayBuffer(11);
const reusablePtrView11 = new DataView(reusablePtrBuf11);
const reusablePtrU8_11 = new Uint8Array(reusablePtrBuf11);
const reusableWheelBuf10 = new ArrayBuffer(10);
const reusableWheelView10 = new DataView(reusableWheelBuf10);
const reusableWheelU8_10 = new Uint8Array(reusableWheelBuf10);
const reusableWheelBuf11 = new ArrayBuffer(11);
const reusableWheelView11 = new DataView(reusableWheelBuf11);
const reusableWheelU8_11 = new Uint8Array(reusableWheelBuf11);
const reusableGestureBuf11 = new ArrayBuffer(11);
const reusableGestureView11 = new DataView(reusableGestureBuf11);
const reusableGestureU8_11 = new Uint8Array(reusableGestureBuf11);
const textEncoder = new TextEncoder();

function getOpenFrameSocket(hostId: string): WebSocket | null {
  const ws = liveFrameSockets.get(hostId);
  return ws && ws.readyState === 1 ? ws : null;
}

/**
 * HarmonyOS NEXT `ArkWeb` `javaScriptProxy` bridge (`docs/12` §2.2).
 * Injected as `window.__KUKU_OHOS__` by `EntryAbility.ets` backed by `libkuku_remote_ohos.so`.
 */
export interface HarmonyOsJsBridge {
  invoke(cmd: string, argsJson: string): Promise<string> | string;
  startWindowDragging?(): void;
  closeWindow?(): void;
  vibrate?(kindOrMs?: string | number): void;
  deviceType?: string;
}

/**
 * Android `WebView` `@JavascriptInterface` zero-permission UI & gesture bridge
 * (`KukuWindowInsetsBridge.kt`).
 */
export interface AndroidUiJsBridge {
  performHaptic?(kind?: string): void;
  setGestureExclusionRect?(leftDp: number, topDp: number, widthDp: number, heightDp: number): void;
  clearGestureExclusionRect?(): void;
}

declare global {
  interface Window {
    __KUKU_OHOS__?: HarmonyOsJsBridge;
    __KUKU_ANDROID_UI__?: AndroidUiJsBridge;
  }
}

export function isHarmonyOsHost(): boolean {
  return typeof window !== "undefined" && Boolean(window.__KUKU_OHOS__);
}

export function getCurrentWindowLabel(): string {
  if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
    try {
      return getCurrentWindow().label || "";
    } catch {
      return "";
    }
  }
  return "";
}

/**
 * Build-gated README screenshot demo (`VITE_KUKU_DEMO=1` at build time AND `?demo=1` at runtime).
 * Normal builds statically fold this to `false`, so the demo runtime chunk is never emitted.
 */
const README_DEMO_MODE: boolean =
  import.meta.env.VITE_KUKU_DEMO === "1" &&
  typeof window !== "undefined" &&
  new URLSearchParams(window.location.search).get("demo") === "1";

let cachedReadmeDemoPromise: Promise<typeof import("../demo/readmeDemoRuntime")> | null = null;

function loadReadmeDemoRuntime() {
  if (!cachedReadmeDemoPromise) {
    cachedReadmeDemoPromise = import("../demo/readmeDemoRuntime");
  }
  return cachedReadmeDemoPromise;
}

function hasNativeRuntime(): boolean {
  return (
    typeof window !== "undefined" &&
    ("__TAURI_INTERNALS__" in window || Boolean(window.__KUKU_OHOS__))
  );
}

export function isWebControllerRuntime(): boolean {
  if (README_DEMO_MODE) return false;
  return typeof window !== "undefined" && !hasNativeRuntime();
}

function emptyWebStageWindowTabsPayload(): StageWindowTabsPayload {
  return {
    windowLabel: "web",
    tabs: [],
    activeIndex: 0,
    dedicatedSlot: false,
  };
}

let cachedWebRuntimePromise: Promise<
  typeof import("../web-runtime/webControllerRuntime")
> | null = null;

function loadWebRuntime() {
  if (!cachedWebRuntimePromise) {
    cachedWebRuntimePromise = import("../web-runtime/webControllerRuntime");
  }
  return cachedWebRuntimePromise;
}

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (README_DEMO_MODE) {
    const demo = await loadReadmeDemoRuntime();
    return demo.demoInvoke<T>(cmd, args ?? {});
  }
  if (typeof window !== "undefined" && window.__KUKU_OHOS__) {
    const raw = await window.__KUKU_OHOS__.invoke(cmd, JSON.stringify(args ?? {}));
    if (!raw || raw === "null" || raw === "undefined") {
      return undefined as unknown as T;
    }
    return JSON.parse(raw) as T;
  }
  if (!hasNativeRuntime()) {
    const rt = await loadWebRuntime();
    return rt.webInvoke<T>(cmd, args ?? {});
  }
  return tauriInvoke<T>(cmd, args);
}

/**
 * Latest-wins sequential IPC coalescer for native hook toggle commands (`set_native_system_key_capture` /
 * `set_native_trackpad_capture`) so back-to-back `false -> true` calls never race out-of-order over WebView2 IPC.
 */
function createCoalescedBooleanToggleInvoker(
  command: string,
  warnPrefix: string
): (enabled: boolean) => Promise<boolean> {
  let desiredState: boolean | null = null;
  let inFlightPromise: Promise<boolean> | null = null;
  let hasWarnedFailure = false;

  return (enabled: boolean): Promise<boolean> => {
    if (!hasNativeRuntime()) {
      return Promise.resolve(false);
    }
    desiredState = enabled;
    if (inFlightPromise) {
      return inFlightPromise;
    }
    let finishedSync = false;
    const drain = (async (): Promise<boolean> => {
      let lastApplied = false;
      try {
        while (desiredState !== null) {
          const target = desiredState;
          desiredState = null;
          try {
            const ok = await invoke<boolean>(command, { enabled: target });
            lastApplied = Boolean(ok);
          } catch (err) {
            if (!hasWarnedFailure) {
              hasWarnedFailure = true;
              console.warn(`${warnPrefix} ${command} failed:`, err);
            }
            lastApplied = false;
          }
        }
        return lastApplied;
      } finally {
        finishedSync = true;
        inFlightPromise = null;
      }
    })();
    if (!finishedSync) {
      inFlightPromise = drain;
    }
    return drain;
  };
}

const invokeCoalescedSystemKeyCapture = createCoalescedBooleanToggleInvoker(
  "set_native_system_key_capture",
  "[input.keyhook]"
);
const invokeCoalescedTrackpadCapture = createCoalescedBooleanToggleInvoker(
  "set_native_trackpad_capture",
  "[input.keyhook]"
);

/**
 * Unified host event subscription across Tauri 5-OS (`@tauri-apps/api/event`), HarmonyOS
 * `ArkWeb` (`CustomEvent("kuku:ohos-event")`), and pure Browser Web Controller (`web-remote.kukuvm.com`).
 */
export async function listenHostEvent<T = unknown>(
  eventName: string,
  handler: (event: { payload: T }) => void
): Promise<() => void> {
  if (README_DEMO_MODE) {
    const demo = await loadReadmeDemoRuntime();
    return demo.listenDemoEvent<T>(eventName, handler);
  }
  if (typeof window !== "undefined" && window.__KUKU_OHOS__) {
    const listener = (ev: Event) => {
      const detail = (ev as CustomEvent<{ event?: string; payload?: T }>).detail;
      if (detail && detail.event === eventName) {
        handler({ payload: detail.payload as T });
      }
    };
    window.addEventListener("kuku:ohos-event", listener);
    return () => window.removeEventListener("kuku:ohos-event", listener);
  }
  if (!hasNativeRuntime()) {
    const rt = await loadWebRuntime();
    return rt.listenWebHostEvent<T>(eventName, handler);
  }
  return tauriListen<T>(eventName, handler);
}

/**
 * Emits a cross-window host event on native Tauri runtimes (no-op in single-tab Web/OHOS).
 */
export async function emitHostEvent<T = unknown>(
  eventName: string,
  payload: T
): Promise<void> {
  if (README_DEMO_MODE) {
    const demo = await loadReadmeDemoRuntime();
    demo.emitDemoEvent(eventName, payload);
    return;
  }
  if (!hasNativeRuntime() || (typeof window !== "undefined" && window.__KUKU_OHOS__)) {
    return;
  }
  await tauriEmit(eventName, payload);
}

/**
 * Sole IPC boundary for `apps/kuku-remote` (`docs/04-AI-VIBE-CODING-RULES.md` §2.2).
 */
export const remoteApi = {
  async openWebFrameSocket(hostId: string): Promise<WebSocket> {
    if (README_DEMO_MODE) {
      throw new Error("frame_ws unavailable in demo mode");
    }
    const rt = await loadWebRuntime();
    return rt.openWebVirtualFrameSocket(hostId);
  },

  registerLiveFrameSocket(hostId: string, ws: WebSocket): void {
    liveFrameSockets.set(hostId, ws);
  },

  unregisterLiveFrameSocket(hostId: string, ws: WebSocket): void {
    if (liveFrameSockets.get(hostId) === ws) {
      liveFrameSockets.delete(hostId);
    }
  },

  recordSessionTraffic(hostId: string, byteLength: number): void {
    if (byteLength > 0) {
      sessionTrafficBytes.set(hostId, (sessionTrafficBytes.get(hostId) ?? 0) + byteLength);
    }
  },

  getSessionTrafficBytes(hostId: string): number {
    return sessionTrafficBytes.get(hostId) ?? 0;
  },

  resetSessionTraffic(hostId: string): void {
    sessionTrafficBytes.delete(hostId);
  },

  getBuildFlavorInfo(): Promise<BuildFlavorInfo> {
    return invoke<BuildFlavorInfo>("get_build_flavor_info");
  },

  getAccountSession(): Promise<AccountSessionView> {
    return invoke<AccountSessionView>("get_account_session");
  },

  signInPioneerAccount(
    email: string,
    password?: string | null,
    displayName?: string | null,
    mode?: "login" | "register" | "lan",
    cloudUrl?: string | null
  ): Promise<AccountSessionView> {
    return invoke<AccountSessionView>("sign_in_pioneer_account", {
      email,
      password: password ?? null,
      displayName: displayName ?? null,
      mode: mode ?? "login",
      cloudUrl: cloudUrl && cloudUrl.trim() ? cloudUrl.trim() : null,
    });
  },

  signOutAccount(): Promise<AccountSessionView> {
    return invoke<AccountSessionView>("sign_out_account");
  },

  refreshCloudSession(): Promise<AccountSessionView> {
    return invoke<AccountSessionView>("refresh_cloud_session");
  },

  updateAccountProfile(opts: {
    displayName?: string | null;
    avatar?: string | null;
    clientPrefsJson?: string | null;
  }): Promise<AccountSessionView> {
    return invoke<AccountSessionView>("update_account_profile", {
      displayName: opts.displayName ?? null,
      avatar: opts.avatar ?? null,
      clientPrefsJson: opts.clientPrefsJson ?? null,
    });
  },

  changeCloudPassword(currentPassword: string, newPassword: string): Promise<void> {
    return invoke<void>("change_cloud_password", { currentPassword, newPassword });
  },

  requestCloudPasswordReset(
    email: string,
    locale?: string | null,
    cloudUrl?: string | null
  ): Promise<number> {
    return invoke<number>("request_cloud_password_reset", {
      email,
      locale: locale ?? null,
      cloudUrl: cloudUrl && cloudUrl.trim() ? cloudUrl.trim() : null,
    });
  },

  confirmCloudPasswordReset(
    email: string,
    code: string,
    newPassword: string,
    cloudUrl?: string | null
  ): Promise<void> {
    return invoke<void>("confirm_cloud_password_reset", {
      email,
      code,
      newPassword,
      cloudUrl: cloudUrl && cloudUrl.trim() ? cloudUrl.trim() : null,
    });
  },

  fetchAppChangelogs(): Promise<PublicChangelogEntry[]> {
    return invoke<PublicChangelogEntry[]>("fetch_app_changelogs");
  },

  submitAppFeedback(
    payload: CloudFeedbackSubmitRequest
  ): Promise<CloudFeedbackSubmitResponse> {
    return invoke<CloudFeedbackSubmitResponse>("submit_app_feedback", { payload });
  },

  lookupAppFeedbackTickets(
    tickets: CloudFeedbackLookupTicket[]
  ): Promise<CloudFeedbackStatusItem[]> {
    return invoke<CloudFeedbackStatusItem[]>("lookup_app_feedback_tickets", { tickets });
  },

  followupAppFeedback(
    feedbackId: string,
    payload: CloudFeedbackFollowUpRequest
  ): Promise<CloudFeedbackFollowUpResponse> {
    return invoke<CloudFeedbackFollowUpResponse>("followup_app_feedback", {
      feedbackId,
      payload,
    });
  },

  getDiagnosticLogSnapshot(
    maxLines = 250,
    warnOnly = false
  ): Promise<DiagnosticLogSnapshot> {
    return invoke<DiagnosticLogSnapshot>("get_diagnostic_log_snapshot", {
      maxLines,
      warnOnly,
    });
  },

  clearDiagnosticLogs(): Promise<void> {
    return invoke<void>("clear_diagnostic_logs");
  },

  getPendingCrashReport(): Promise<LocalCrashPendingReport | null> {
    return invoke<LocalCrashPendingReport | null>("get_pending_crash_report");
  },

  submitAnonymousCrashReport(
    reportId: string,
    consentedFields: string[],
    userNote?: string | null,
    relaunchAfter = false
  ): Promise<AnonymousCrashReportResponse> {
    return invoke<AnonymousCrashReportResponse>("submit_anonymous_crash_report", {
      reportId,
      consentedFields,
      userNote: userNote && userNote.trim() ? userNote.trim() : null,
      relaunchAfter,
    });
  },

  dismissPendingCrashReport(reportId: string, relaunchAfter = false): Promise<void> {
    return invoke<void>("dismiss_pending_crash_report", {
      reportId,
      relaunchAfter,
    });
  },

  recordFrontendFatalError(
    errorSummary: string,
    backtrace?: string | null
  ): Promise<LocalCrashPendingReport | null> {
    return invoke<LocalCrashPendingReport | null>("record_frontend_fatal_error", {
      errorSummary,
      backtrace: backtrace ?? null,
    });
  },

  getUiPreferences(): Promise<UiPreferencesView> {
    return invoke<UiPreferencesView>("get_ui_preferences");
  },

  getNetworkProxySettings(): Promise<NetworkProxySettingsView> {
    return invoke<NetworkProxySettingsView>("get_network_proxy_settings");
  },

  setNetworkProxySettings(opts: {
    mode: NetworkProxyMode;
    customUrl: string;
    controlPlaneOnly: boolean;
    bypassHosts: string;
  }): Promise<NetworkProxySettingsView> {
    return invoke<NetworkProxySettingsView>("set_network_proxy_settings", {
      mode: opts.mode,
      customUrl: opts.customUrl,
      controlPlaneOnly: opts.controlPlaneOnly,
      bypassHosts: opts.bypassHosts,
    });
  },

  testNetworkProxy(opts: {
    mode: NetworkProxyMode;
    customUrl: string;
    controlPlaneOnly: boolean;
    bypassHosts: string;
  }): Promise<NetworkProxyTestResult> {
    return invoke<NetworkProxyTestResult>("test_network_proxy", {
      mode: opts.mode,
      customUrl: opts.customUrl,
      controlPlaneOnly: opts.controlPlaneOnly,
      bypassHosts: opts.bypassHosts,
    });
  },

  syncUiPreferences(
    languageOrPatch?:
      | string
      | null
      | {
          language?: string | null;
          theme?: string | null;
          preferOfficialRelayOnly?: boolean | null;
          keepConnectionOnStageExit?: boolean | null;
          mobileAutoPipOnBackground?: boolean | null;
          preferredSelfHostedRelayId?: string | null;
          relaySyncEnabled?: boolean | null;
          relaySyncIncludeKeys?: boolean | null;
          bossKeyEnabled?: boolean | null;
          bossKeyShortcut?: string | null;
          bossKeyMuteAudio?: boolean | null;
          bossKeyHideTray?: boolean | null;
          connectionRouteMode?: ConnectionRouteMode | string | null;
          relayTransportMode?: RelayTransportMode | string | null;
          relayDisableDscp?: boolean | null;
          directEncryptionMode?: string | null;
          allowWanP2pUnencrypted?: boolean | null;
          hostMinDirectEncryptionMode?: string | null;
        },
    theme?: string | null,
    preferOfficialRelayOnly?: boolean | null,
    keepConnectionOnStageExit?: boolean | null,
    mobileAutoPipOnBackground?: boolean | null,
    preferredSelfHostedRelayId?: string | null,
    relaySyncEnabled?: boolean | null,
    relaySyncIncludeKeys?: boolean | null
  ): Promise<UiPreferencesView> {
    if (languageOrPatch && typeof languageOrPatch === "object") {
      return invoke<UiPreferencesView>("sync_ui_preferences", {
        language: languageOrPatch.language ?? null,
        theme: languageOrPatch.theme ?? null,
        preferOfficialRelayOnly: languageOrPatch.preferOfficialRelayOnly ?? null,
        keepConnectionOnStageExit: languageOrPatch.keepConnectionOnStageExit ?? null,
        mobileAutoPipOnBackground: languageOrPatch.mobileAutoPipOnBackground ?? null,
        preferredSelfHostedRelayId:
          languageOrPatch.preferredSelfHostedRelayId !== undefined
            ? languageOrPatch.preferredSelfHostedRelayId
            : null,
        relaySyncEnabled: languageOrPatch.relaySyncEnabled ?? null,
        relaySyncIncludeKeys: languageOrPatch.relaySyncIncludeKeys ?? null,
        bossKeyEnabled: languageOrPatch.bossKeyEnabled ?? null,
        bossKeyShortcut:
          languageOrPatch.bossKeyShortcut !== undefined
            ? languageOrPatch.bossKeyShortcut
            : null,
        bossKeyMuteAudio: languageOrPatch.bossKeyMuteAudio ?? null,
        bossKeyHideTray: languageOrPatch.bossKeyHideTray ?? null,
        connectionRouteMode: languageOrPatch.connectionRouteMode ?? null,
        relayTransportMode: languageOrPatch.relayTransportMode ?? null,
        relayDisableDscp: languageOrPatch.relayDisableDscp ?? null,
        directEncryptionMode: languageOrPatch.directEncryptionMode ?? null,
        allowWanP2pUnencrypted: languageOrPatch.allowWanP2pUnencrypted ?? null,
        hostMinDirectEncryptionMode: languageOrPatch.hostMinDirectEncryptionMode ?? null,
      });
    }
    return invoke<UiPreferencesView>("sync_ui_preferences", {
      language: languageOrPatch ?? null,
      theme: theme ?? null,
      preferOfficialRelayOnly: preferOfficialRelayOnly ?? null,
      keepConnectionOnStageExit: keepConnectionOnStageExit ?? null,
      mobileAutoPipOnBackground: mobileAutoPipOnBackground ?? null,
      preferredSelfHostedRelayId:
        preferredSelfHostedRelayId !== undefined ? preferredSelfHostedRelayId : null,
      relaySyncEnabled: relaySyncEnabled ?? null,
      relaySyncIncludeKeys: relaySyncIncludeKeys ?? null,
      bossKeyEnabled: null,
      bossKeyShortcut: null,
      bossKeyMuteAudio: null,
      bossKeyHideTray: null,
      connectionRouteMode: null,
      relayTransportMode: null,
      relayDisableDscp: null,
      directEncryptionMode: null,
      allowWanP2pUnencrypted: null,
      hostMinDirectEncryptionMode: null,
    });
  },

  getBossKeyStatus(): Promise<BossKeyStatusView> {
    return invoke<BossKeyStatusView>("get_boss_key_status");
  },

  setBossKeyRecording(recording: boolean): Promise<void> {
    return invoke<void>("set_boss_key_recording", { recording });
  },

  triggerBossKey(): Promise<boolean> {
    return invoke<boolean>("trigger_boss_key");
  },

  updateP2pPortSettings(opts: {
    customP2pPort: number;
    externalWanHost?: string | null;
    externalWanPort: number;
    enableLocalUpnp: boolean;
  }): Promise<AgentHostStatusView> {
    return invoke<AgentHostStatusView>("update_p2p_port_settings", {
      customP2pPort: opts.customP2pPort,
      externalWanHost:
        opts.externalWanHost && opts.externalWanHost.trim()
          ? opts.externalWanHost.trim()
          : null,
      externalWanPort: opts.externalWanPort,
      enableLocalUpnp: opts.enableLocalUpnp,
    });
  },

  deleteCloudAccount(password: string): Promise<AccountSessionView> {
    return invoke<AccountSessionView>("delete_cloud_account", { password });
  },

  listCloudMeshNodes(): Promise<MeshNodeSummary[]> {
    return invoke<MeshNodeSummary[]>("list_cloud_mesh_nodes");
  },

  async wakeRemoteDevice(
    deviceId: string,
    opts?: {
      macs?: string[];
      broadcastAddrs?: string[];
      controllerDeviceId?: string | null;
    }
  ): Promise<WakeRemoteDeviceResult> {
    if (README_DEMO_MODE) {
      return {
        target_device_id: deviceId,
        normalized_macs: opts?.macs ?? [],
        local_packets_sent: 1,
        peer_forwarded_count: 0,
        dispatched_peer_ids: [],
        cloud_error: null,
      };
    }
    if (hasNativeRuntime()) {
      return invoke<WakeRemoteDeviceResult>("wake_remote_device", {
        deviceId,
        macs: opts?.macs?.length ? opts.macs : null,
        broadcastAddrs: opts?.broadcastAddrs?.length ? opts.broadcastAddrs : null,
      });
    }
    const { loadWebAuthSession, DEFAULT_CONTROL_REMOTE_URL, getOrCreateWebDeviceIdentity } =
      await import("../web-runtime/webLocalStorage");
    const sess = loadWebAuthSession();
    if (!sess?.access_token) {
      throw new Error("unauthorized");
    }
    const baseUrl = (sess.cloud_base_url || DEFAULT_CONTROL_REMOTE_URL).replace(/\/+$/, "");
    const dev = getOrCreateWebDeviceIdentity();
    const resp = await fetch(`${baseUrl}/v1/mesh/nodes/${encodeURIComponent(deviceId)}/wake`, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${sess.access_token}`,
      },
      body: JSON.stringify({
        macs: opts?.macs ?? [],
        broadcast_addrs: opts?.broadcastAddrs ?? [],
        controller_device_id: opts?.controllerDeviceId ?? dev.device_id ?? null,
      }),
    });
    if (!resp.ok) {
      let errText = "";
      try {
        const raw = await resp.text();
        try {
          const parsed = JSON.parse(raw) as { error?: string; message?: string };
          errText = parsed.error || parsed.message || raw;
        } catch {
          errText = raw;
        }
      } catch {
        errText = "";
      }
      throw new Error(errText || `HTTP ${resp.status}`);
    }
    const data = (await resp.json()) as {
      target_device_id?: string;
      normalized_macs?: string[];
      dispatched_peer_count?: number;
      dispatched_peer_ids?: string[];
    };
    return {
      target_device_id: data.target_device_id || deviceId,
      normalized_macs: Array.isArray(data.normalized_macs) ? data.normalized_macs : [],
      local_packets_sent: 0,
      peer_forwarded_count: Number(data.dispatched_peer_count ?? 0) || 0,
      dispatched_peer_ids: Array.isArray(data.dispatched_peer_ids)
        ? data.dispatched_peer_ids
        : [],
      cloud_error: null,
    };
  },

  async triggerCustomPowerWebhook(params: {
    url: string;
    method: "POST" | "GET" | "PUT";
    headers: Array<{ key: string; value: string }>;
    body?: string | null;
    timeoutMs?: number;
  }): Promise<{ ok: boolean; status: number; responsePreview: string }> {
    if (README_DEMO_MODE) {
      return { ok: true, status: 200, responsePreview: "demo ok" };
    }
    if (hasNativeRuntime()) {
      const raw = await invoke<{
        ok?: boolean;
        status?: number;
        response_preview?: string;
        responsePreview?: string;
      }>("trigger_custom_power_webhook", {
        url: params.url,
        method: params.method,
        headers: params.headers,
        body: params.body ?? null,
        timeoutMs: params.timeoutMs ?? 10000,
      });
      return {
        ok: Boolean(raw?.ok),
        status: Number(raw?.status ?? 0),
        responsePreview: String(raw?.response_preview ?? raw?.responsePreview ?? ""),
      };
    }
    const headersInit: Record<string, string> = {};
    for (const h of params.headers) {
      headersInit[h.key] = h.value;
    }
    const resp = await fetch(params.url, {
      method: params.method,
      headers: headersInit,
      body: params.method === "GET" ? undefined : (params.body ?? undefined),
      signal:
        typeof AbortSignal !== "undefined" && typeof AbortSignal.timeout === "function"
          ? AbortSignal.timeout(params.timeoutMs ?? 10000)
          : undefined,
    });
    let preview = "";
    try {
      preview = (await resp.text()).trim().slice(0, 240);
    } catch {
      preview = "";
    }
    return { ok: resp.ok, status: resp.status, responsePreview: preview };
  },

  refreshCloudPolicy(): Promise<AccountSessionView> {
    return invoke<AccountSessionView>("refresh_cloud_policy");
  },

  connectCloudRelayNode(
    targetDeviceId: string,
    securityPin?: string | null,
    preferredOfficialNodeId?: string | null
  ): Promise<ConnectedHostView> {
    return invoke<ConnectedHostView>("connect_cloud_relay_node", {
      targetDeviceId,
      securityPin: securityPin && securityPin.trim() ? securityPin.trim() : null,
      preferredOfficialNodeId:
        preferredOfficialNodeId && preferredOfficialNodeId.trim()
          ? preferredOfficialNodeId.trim()
          : null,
    });
  },

  listOfficialRelayNodes(): Promise<OfficialRelayNodeCert[]> {
    return invoke<OfficialRelayNodeCert[]>("list_official_relay_nodes");
  },

  listSelfHostedRelays(): Promise<SelfHostedRelayNode[]> {
    return invoke<SelfHostedRelayNode[]>("list_self_hosted_relays");
  },

  addSelfHostedRelay(
    name: string,
    wsUrl: string,
    accessToken?: string | null,
    serverPubkeyHex?: string | null,
    linkMode?: RelayLinkMode,
    connectionMode?: RelayConnectionMode
  ): Promise<SelfHostedRelayNode[]> {
    return invoke<SelfHostedRelayNode[]>("add_self_hosted_relay", {
      name,
      wsUrl,
      accessToken: accessToken && accessToken.trim() ? accessToken.trim() : null,
      serverPubkeyHex:
        serverPubkeyHex && serverPubkeyHex.trim() ? serverPubkeyHex.trim() : null,
      linkMode: linkMode ?? null,
      connectionMode: connectionMode ?? null,
    });
  },

  updateSelfHostedRelay(params: {
    id: string;
    name?: string;
    wsUrl?: string;
    accessToken?: string | null;
    clearAccessToken?: boolean;
    serverPubkeyHex?: string | null;
    connectionMode?: RelayConnectionMode;
    linkMode?: RelayLinkMode;
  }): Promise<SelfHostedRelayNode[]> {
    return invoke<SelfHostedRelayNode[]>("update_self_hosted_relay", {
      id: params.id,
      name: params.name !== undefined ? params.name : null,
      wsUrl: params.wsUrl !== undefined ? params.wsUrl : null,
      accessToken:
        params.accessToken !== undefined && params.accessToken !== null
          ? params.accessToken.trim() || null
          : null,
      clearAccessToken: Boolean(params.clearAccessToken),
      serverPubkeyHex:
        params.serverPubkeyHex !== undefined && params.serverPubkeyHex !== null
          ? params.serverPubkeyHex.trim() || null
          : null,
      connectionMode: params.connectionMode ?? null,
      linkMode: params.linkMode ?? null,
    });
  },

  updateSelfHostedRelayLinkMode(
    id: string,
    linkMode: RelayLinkMode
  ): Promise<SelfHostedRelayNode[]> {
    return invoke<SelfHostedRelayNode[]>("update_self_hosted_relay_link_mode", {
      id,
      linkMode,
    });
  },

  replaceSelfHostedRelays(nodes: SelfHostedRelayNode[]): Promise<SelfHostedRelayNode[]> {
    return invoke<SelfHostedRelayNode[]>("replace_self_hosted_relays", { nodes });
  },

  async exportSelfHostedRelayCode(
    ids?: string[] | null,
    passphrase?: string | null
  ): Promise<string> {
    const cleanIds = Array.isArray(ids) && ids.length > 0 ? ids : null;
    const cleanPass = passphrase && passphrase.trim() ? passphrase.trim() : null;
    try {
      return await invoke<string>("export_self_hosted_relay_code", {
        ids: cleanIds,
        passphrase: cleanPass,
      });
    } catch (err) {
      if (!/export_self_hosted_relay_code|not found|unknown command|unsupported/i.test(String(err))) {
        throw err;
      }
      const all = await invoke<SelfHostedRelayNode[]>("list_self_hosted_relays");
      const subset = cleanIds ? all.filter((n) => cleanIds.includes(n.id)) : all;
      return encodeRelayBundleCode(subset, cleanPass ?? undefined);
    }
  },

  async importSelfHostedRelayCode(
    code: string,
    passphrase?: string | null
  ): Promise<SelfHostedRelayNode[]> {
    const cleanPass = passphrase && passphrase.trim() ? passphrase.trim() : null;
    try {
      return await invoke<SelfHostedRelayNode[]>("import_self_hosted_relay_code", {
        code,
        passphrase: cleanPass,
      });
    } catch (err) {
      if (!/import_self_hosted_relay_code|not found|unknown command|unsupported/i.test(String(err))) {
        throw err;
      }
      const decoded = await decodeRelayBundleCode(code, cleanPass ?? undefined);
      const existing = await invoke<SelfHostedRelayNode[]>("list_self_hosted_relays");
      const merged = upsertImportedRelayNodes(existing, decoded);
      return invoke<SelfHostedRelayNode[]>("replace_self_hosted_relays", { nodes: merged });
    }
  },

  async getRelaySyncPassphrase(): Promise<string | null> {
    try {
      return await invoke<string | null>("get_relay_sync_passphrase");
    } catch (err) {
      if (!/get_relay_sync_passphrase|not found|unknown command|unsupported/i.test(String(err))) {
        throw err;
      }
      if (typeof window !== "undefined") {
        try {
          return window.sessionStorage.getItem("kuku.web.v1.relay_sync_passphrase");
        } catch {
          return null;
        }
      }
      return null;
    }
  },

  async setRelaySyncPassphrase(passphrase: string | null): Promise<void> {
    const clean = passphrase && passphrase.trim() ? passphrase.trim() : null;
    try {
      await invoke<void>("set_relay_sync_passphrase", { passphrase: clean });
    } catch (err) {
      if (!/set_relay_sync_passphrase|not found|unknown command|unsupported/i.test(String(err))) {
        throw err;
      }
      if (typeof window !== "undefined") {
        try {
          if (clean) {
            window.sessionStorage.setItem("kuku.web.v1.relay_sync_passphrase", clean);
          } else {
            window.sessionStorage.removeItem("kuku.web.v1.relay_sync_passphrase");
          }
        } catch {
          // ignore sessionStorage error
        }
      }
    }
  },

  removeSelfHostedRelay(id: string): Promise<SelfHostedRelayNode[]> {
    return invoke<SelfHostedRelayNode[]>("remove_self_hosted_relay", { id });
  },

  connectSelfHostedRoom(
    wsUrl: string,
    roomId: string,
    accessToken?: string | null,
    securityPin?: string | null
  ): Promise<ConnectedHostView> {
    return invoke<ConnectedHostView>("connect_self_hosted_room_node", {
      wsUrl,
      roomId,
      accessToken: accessToken && accessToken.trim() ? accessToken.trim() : null,
      securityPin: securityPin && securityPin.trim() ? securityPin.trim() : null,
    });
  },

  getPrivateCloudConfig(): Promise<PrivateCloudStatusView> {
    return invoke<PrivateCloudStatusView>("get_private_cloud_config");
  },

  setPrivateCloudConfig(nodeAddr: string, accessKey?: string | null): Promise<PrivateCloudStatusView> {
    return invoke<PrivateCloudStatusView>("set_private_cloud_config", {
      nodeAddr,
      accessKey: accessKey && accessKey.trim() ? accessKey.trim() : null,
    });
  },

  clearPrivateCloudConfig(): Promise<PrivateCloudStatusView> {
    return invoke<PrivateCloudStatusView>("clear_private_cloud_config");
  },

  listPrivateCloudPeers(): Promise<MeshNodeSummary[]> {
    return invoke<MeshNodeSummary[]>("list_private_cloud_peers");
  },

  connectPrivateCloudPeerId(peerId: string, securityPin?: string | null): Promise<ConnectedHostView> {
    return invoke<ConnectedHostView>("connect_private_cloud_peer_id", {
      peerId,
      securityPin: securityPin && securityPin.trim() ? securityPin.trim() : null,
    });
  },

  smartConnectMeshNode(
    node: MeshNodeSummary,
    securityPin?: string | null,
    selfHostedRelayId?: string | null,
    preferredOfficialNodeId?: string | null,
    forceReconnect = false,
    autoReconnect = false,
    allowOfficialRelayFallback?: boolean,
    routeModeOverride?: string | null,
    relayTransportOverride?: string | null
  ): Promise<ConnectedHostView> {
    const effectiveRouteOverride =
      routeModeOverride !== undefined
        ? routeModeOverride
        : resolveDeviceRouteModeOverrideForConnect(node.device_id);
    return invoke<ConnectedHostView>("smart_connect_mesh_node", {
      node,
      securityPin: securityPin && securityPin.trim() ? securityPin.trim() : null,
      selfHostedRelayId:
        selfHostedRelayId && selfHostedRelayId.trim() ? selfHostedRelayId.trim() : null,
      preferredOfficialNodeId:
        preferredOfficialNodeId && preferredOfficialNodeId.trim()
          ? preferredOfficialNodeId.trim()
          : null,
      forceReconnect,
      autoReconnect,
      allowOfficialRelayFallback: allowOfficialRelayFallback ?? false,
      routeModeOverride:
        effectiveRouteOverride && effectiveRouteOverride.trim()
          ? effectiveRouteOverride.trim()
          : null,
      relayTransportOverride:
        relayTransportOverride && relayTransportOverride.trim()
          ? relayTransportOverride.trim()
          : null,
    });
  },

  resetNetworkStack(evictHostId?: string | null, onlyIfNicChanged = false): Promise<boolean> {
    return invoke<boolean>("reset_remote_network_stack", {
      evictHostId: evictHostId && evictHostId.trim() ? evictHostId.trim() : null,
      onlyIfNicChanged,
    });
  },

  listSavedBookmarks(): Promise<SavedHostBookmark[]> {
    return invoke<SavedHostBookmark[]>("list_saved_bookmarks");
  },

  scanLanHosts(timeoutMs = 600): Promise<DiscoveredPeer[]> {
    return invoke<DiscoveredPeer[]>("scan_lan_hosts", { timeoutMs });
  },

  connectRemoteHost(
    addr: string,
    securityPin: string | null,
    remember = true,
    autoReconnect = false
  ): Promise<ConnectedHostView> {
    return invoke<ConnectedHostView>("connect_remote_host", {
      addr,
      securityPin: securityPin && securityPin.trim() ? securityPin.trim() : null,
      remember,
      autoReconnect,
    });
  },

  submitPendingConnectAuth(params: {
    attemptId?: string | null;
    hostId?: string | null;
    securityPin: string;
    trustDevice?: boolean;
  }): Promise<void> {
    return invoke<void>("submit_pending_connect_auth", {
      attemptId: params.attemptId ?? null,
      hostId: params.hostId ?? null,
      securityPin: params.securityPin,
      trustDevice: params.trustDevice ?? true,
    });
  },

  cancelPendingConnectAuth(params: {
    attemptId?: string | null;
    hostId?: string | null;
  }): Promise<void> {
    return invoke<void>("cancel_pending_connect_auth", {
      attemptId: params.attemptId ?? null,
      hostId: params.hostId ?? null,
    }).catch(() => {});
  },

  setNativePointerLock(locked: boolean, fixXPct = 0.5, fixYPct = 0.5): Promise<boolean> {
    if (!hasNativeRuntime()) {
      return Promise.resolve(false);
    }
    return invoke<boolean>("set_native_pointer_lock", {
      locked,
      fixXPct,
      fixYPct,
    })
      .then((ok) => Boolean(ok))
      .catch(() => false);
  },

  setNativeSystemKeyCapture(enabled: boolean): Promise<boolean> {
    return invokeCoalescedSystemKeyCapture(enabled);
  },

  setNativeTrackpadCapture(enabled: boolean): Promise<boolean> {
    return invokeCoalescedTrackpadCapture(enabled);
  },

  setRemoteCursorCapture(
    hostId: string,
    targetId: string,
    captureCursor: boolean
  ): Promise<void> {
    return invoke<void>("set_remote_cursor_capture", {
      hostId,
      targetId,
      captureCursor,
    }).catch(() => {});
  },

  releaseRemoteModifiers(hostId: string, targetId: string): Promise<void> {
    return invoke<void>("release_remote_modifiers", {
      hostId,
      targetId,
    }).catch(() => {});
  },

  async getWindowFullscreen(): Promise<boolean> {
    if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
      try {
        return await invoke<boolean>("get_window_fullscreen");
      } catch {
        try {
          return await getCurrentWindow().isFullscreen();
        } catch {
          // fall back to DOM fullscreen state
        }
      }
    }
    return typeof document !== "undefined" ? Boolean(document.fullscreenElement) : false;
  },

  async setWindowFullscreen(fullscreen: boolean): Promise<boolean> {
    if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
      try {
        try {
          await invoke("set_window_fullscreen", { fullscreen });
        } catch {
          await getCurrentWindow().setFullscreen(fullscreen);
        }
        return await this.getWindowFullscreen();
      } catch {
        // fall back to DOM fullscreen API
      }
    }
    if (typeof document !== "undefined") {
      try {
        const kb = (
          navigator as unknown as {
            keyboard?: { lock?: (keys?: string[]) => Promise<void>; unlock?: () => void };
          }
        ).keyboard;
        if (fullscreen && !document.fullscreenElement) {
          await document.documentElement.requestFullscreen?.();
          await kb?.lock?.(["Escape", "Tab", "MetaLeft", "MetaRight"]).catch(() => {});
        } else if (!fullscreen && document.fullscreenElement) {
          kb?.unlock?.();
          await document.exitFullscreen?.();
        }
      } catch {
        // ignore fullscreen errors
      }
      return Boolean(document.fullscreenElement);
    }
    return false;
  },

  disconnectRemoteHost(hostId: string): Promise<void> {
    return invoke<void>("disconnect_remote_host", { hostId });
  },

  /**
   * User-confirmed TOFU re-trust after a `HOST_KEY_CHANGED` mismatch: clears only the pinned host key
   * (and cached session lease). Falls back to `remove_saved_bookmark` on older native cores that do not
   * expose `reset_host_trust` yet, so a hot-updated UI bundle never needs an IPC ABI bump.
   */
  async resetHostTrust(hostId: string): Promise<void> {
    const hid = hostId.trim();
    if (!hid) return;
    try {
      await invoke<void>("reset_host_trust", { hostId: hid });
    } catch (err) {
      if (!/reset_host_trust|not found|unknown command|unsupported/i.test(String(err))) {
        throw err;
      }
      await invoke<SavedHostBookmark[]>("remove_saved_bookmark", { hostId: hid, addr: null });
    }
  },

  removeSavedBookmark(
    hostId?: string | null,
    addr?: string | null
  ): Promise<SavedHostBookmark[]> {
    return invoke<SavedHostBookmark[]>("remove_saved_bookmark", {
      hostId: hostId && hostId.trim() ? hostId.trim() : null,
      addr: addr && addr.trim() ? addr.trim() : null,
    });
  },

  listConnectedHosts(): Promise<ConnectedHostView[]> {
    return invoke<ConnectedHostView[]>("list_connected_hosts");
  },

  refreshHostTargets(hostId: string): Promise<RemoteTargetSummary[]> {
    return invoke<RemoteTargetSummary[]>("refresh_host_targets", { hostId });
  },

  controlRemoteTarget(
    hostId: string,
    targetId: string,
    action: "start" | "stop" | "clone" | "blackout_on" | "blackout_off",
    extra?: string | null
  ): Promise<RemoteTargetSummary[]> {
    return invoke<RemoteTargetSummary[]>("control_remote_target", {
      hostId,
      targetId,
      action,
      extra: extra ?? null,
    });
  },

  subscribeRemoteStream(
    hostId: string,
    targetId: string,
    maxFps = 144,
    preferH264 = false,
    preferHevc = false,
    dedicatedSlot?: boolean
  ): Promise<void> {
    return invoke<void>("subscribe_remote_stream", {
      hostId,
      targetId,
      maxFps,
      preferH264,
      preferHevc,
      dedicatedSlot: dedicatedSlot ?? null,
    });
  },

  unsubscribeRemoteStream(
    hostId: string,
    targetId?: string | null,
    dedicatedSlot?: boolean
  ): Promise<void> {
    return invoke<void>("unsubscribe_remote_stream", {
      hostId,
      targetId: targetId ?? null,
      dedicatedSlot: dedicatedSlot ?? null,
    });
  },

  reconnectHostViaRelay(
    hostId: string,
    securityPin?: string | null,
    allowOfficialRelayFallback?: boolean
  ): Promise<ConnectedHostView> {
    return invoke<ConnectedHostView>("reconnect_host_via_relay", {
      hostId,
      securityPin: securityPin && securityPin.trim() ? securityPin.trim() : null,
      allowOfficialRelayFallback: allowOfficialRelayFallback ?? false,
    });
  },

  trySilentUpgradeConnection(
    hostId: string,
    securityPin?: string | null,
    forceSafeRelay = false,
    nicChanged = false
  ): Promise<ConnectedHostView | null> {
    return invoke<ConnectedHostView | null>("try_silent_upgrade_connection", {
      hostId,
      securityPin: securityPin && securityPin.trim() ? securityPin.trim() : null,
      forceSafeRelay,
      nicChanged,
    });
  },

  checkRemoteHostUpdate(hostId: string): Promise<RemoteHostUpdateStatus> {
    return invoke<RemoteHostUpdateStatus>("check_remote_host_update", { hostId });
  },

  triggerRemoteHostUpdate(
    hostId: string,
    targetVersion?: string | null,
    allowRestart?: boolean
  ): Promise<RemoteHostUpdateStatus> {
    return invoke<RemoteHostUpdateStatus>("trigger_remote_host_update", {
      hostId,
      targetVersion: targetVersion ?? null,
      allowRestart: allowRestart ?? true,
    });
  },

  handoffReconnectHost(params: {
    hostId: string;
    preferredEndpoints: string[];
    handoffToken: string;
    hostName?: string | null;
    platform?: string | null;
    pin?: string | null;
  }): Promise<ConnectedHostView> {
    return invoke<ConnectedHostView>("handoff_reconnect_host", {
      hostId: params.hostId,
      preferredEndpoints: params.preferredEndpoints,
      handoffToken: params.handoffToken,
      hostName: params.hostName ?? null,
      platform: params.platform ?? null,
      pin: params.pin ?? null,
    });
  },

  requestRemoteKeyframe(hostId: string): Promise<void> {
    const ws = getOpenFrameSocket(hostId);
    if (ws) {
      // Compact 8-byte OP_VIDEO_ACK (0x11): [0]=0x11, [1..5]=acked_seq_le, [5]=flags(0x01), [6..8]=render_delay_le
      const pkt = new Uint8Array(8);
      pkt[0] = 0x11;
      pkt[5] = 0x01;
      ws.send(pkt);
      return Promise.resolve();
    }
    return invoke<void>("request_remote_keyframe", { hostId });
  },

  sendRemoteVideoAck(
    hostId: string,
    ackedSeq: number,
    renderDelayMs: number,
    rxKbps = 0,
    jitterMs = 0
  ): void {
    const ws = getOpenFrameSocket(hostId);
    if (ws) {
      if (ws.bufferedAmount > 262_144) return;
      const hasTelemetry = rxKbps > 0 || jitterMs > 0;
      reusableAckView12.setUint8(0, 0x11); // OP_VIDEO_ACK
      reusableAckView12.setUint32(1, ackedSeq >>> 0, true);
      reusableAckView12.setUint8(5, 0x00);
      reusableAckView12.setUint16(6, Math.min(65535, Math.max(0, renderDelayMs | 0)), true);
      if (hasTelemetry) {
        reusableAckView12.setUint16(8, Math.min(65535, Math.max(0, Math.round(rxKbps / 8))), true);
        reusableAckView12.setUint16(10, Math.min(65535, Math.max(0, Math.round(jitterMs))), true);
        ws.send(reusableAckU8_12);
      } else {
        ws.send(reusableAckU8_8);
      }
      return;
    }
    // Fallback IPC ACK while localhost `frame_ws` is connecting/reconnecting so host `VideoQosController`
    // (`peer_supports_ack = true`) NEVER stalls its in-flight window for 2.4s!
    const now = typeof performance !== "undefined" ? performance.now() : Date.now();
    const prev = lastFallbackAckAt.get(hostId) ?? 0;
    if (now - prev < 45) return;
    lastFallbackAckAt.set(hostId, now);
    void invoke<void>("send_remote_video_ack", {
      hostId,
      ackedSeq: ackedSeq >>> 0,
      renderDelayMs: Math.min(65535, Math.max(0, renderDelayMs | 0)),
      rxKbps: Math.max(0, Math.round(rxKbps)),
      jitterMs: Math.min(65535, Math.max(0, Math.round(jitterMs))),
    }).catch(() => {});
  },

  getRemoteFrameWsPort(): Promise<number> {
    return invoke<number>("get_remote_frame_ws_port");
  },

  issueRemoteFrameWsTicket(
    hostId: string,
    targetId?: string | null,
    dedicatedSlot?: boolean
  ): Promise<import("../types/remote").FrameWsTicketView> {
    return invoke<import("../types/remote").FrameWsTicketView>(
      "issue_remote_frame_ws_ticket",
      {
        hostId,
        targetId: targetId ?? null,
        dedicatedSlot: dedicatedSlot ?? null,
      }
    );
  },

  listRemoteTerminals(
    hostId: string,
    targetId: string
  ): Promise<import("../types/remote").RemoteTerminalSummary[]> {
    return invoke<import("../types/remote").RemoteTerminalSummary[]>(
      "list_remote_terminals",
      { hostId, targetId }
    );
  },

  openRemoteTerminal(params: {
    hostId: string;
    targetId: string;
    customTitle?: string | null;
    shell?: string | null;
    cols: number;
    rows: number;
    cwd?: string | null;
    persistent?: boolean;
  }): Promise<import("../types/remote").RemoteTerminalAttachedView> {
    return invoke<import("../types/remote").RemoteTerminalAttachedView>(
      "open_remote_terminal",
      {
        hostId: params.hostId,
        targetId: params.targetId,
        customTitle: params.customTitle ?? null,
        shell: params.shell ?? null,
        cols: params.cols,
        rows: params.rows,
        cwd: params.cwd ?? null,
        persistent: params.persistent ?? true,
      }
    );
  },

  attachRemoteTerminal(params: {
    hostId: string;
    targetId: string;
    termId: string;
    cols: number;
    rows: number;
    knownOffset?: number | null;
  }): Promise<import("../types/remote").RemoteTerminalAttachedView> {
    return invoke<import("../types/remote").RemoteTerminalAttachedView>(
      "attach_remote_terminal",
      {
        hostId: params.hostId,
        targetId: params.targetId,
        termId: params.termId,
        cols: params.cols,
        rows: params.rows,
        knownOffset: params.knownOffset ?? null,
      }
    );
  },

  detachRemoteTerminal(
    hostId: string,
    targetId: string,
    termId: string
  ): Promise<import("../types/remote").RemoteTerminalSummary[]> {
    return invoke<import("../types/remote").RemoteTerminalSummary[]>(
      "detach_remote_terminal",
      { hostId, targetId, termId }
    );
  },

  renameRemoteTerminal(
    hostId: string,
    targetId: string,
    termId: string,
    customTitle: string | null
  ): Promise<import("../types/remote").RemoteTerminalSummary[]> {
    return invoke<import("../types/remote").RemoteTerminalSummary[]>(
      "rename_remote_terminal",
      { hostId, targetId, termId, customTitle }
    );
  },

  closeRemoteTerminal(
    hostId: string,
    targetId: string,
    termId: string,
    forceKill = true
  ): Promise<import("../types/remote").RemoteTerminalSummary[]> {
    return invoke<import("../types/remote").RemoteTerminalSummary[]>(
      "close_remote_terminal",
      { hostId, targetId, termId, forceKill }
    );
  },

  writeRemoteTerminal(
    hostId: string,
    termNum: number,
    payload: { dataBase64?: string; text?: string }
  ): Promise<void> {
    return invoke<void>("write_remote_terminal", {
      hostId,
      termNum,
      dataBase64: payload.dataBase64 ?? null,
      text: payload.text ?? null,
    });
  },

  resizeRemoteTerminal(
    hostId: string,
    termNum: number,
    cols: number,
    rows: number,
    pixelWidth = 0,
    pixelHeight = 0
  ): Promise<void> {
    return invoke<void>("resize_remote_terminal", {
      hostId,
      termNum,
      cols,
      rows,
      pixelWidth,
      pixelHeight,
    });
  },

  signalRemoteTerminal(
    hostId: string,
    termNum: number,
    signal: "sigint" | "eof" | "sigquit" | "sigtstp" | "sigterm" | "sigkill"
  ): Promise<void> {
    return invoke<void>("signal_remote_terminal", { hostId, termNum, signal });
  },

  pollRemoteTerminalOutput(
    hostId: string,
    termNum: number
  ): Promise<import("../types/remote").RemoteTerminalPollView> {
    return invoke<import("../types/remote").RemoteTerminalPollView>(
      "poll_remote_terminal_output",
      { hostId, termNum }
    );
  },

  execRemoteCommand(params: {
    hostId: string;
    targetId: string;
    command: string;
    shell?: string | null;
    cwd?: string | null;
    timeoutMs?: number | null;
  }): Promise<import("../types/remote").ExecCommandOutcome> {
    return invoke<import("../types/remote").ExecCommandOutcome>("exec_remote_command", {
      hostId: params.hostId,
      targetId: params.targetId,
      command: params.command,
      shell: params.shell ?? null,
      cwd: params.cwd ?? null,
      timeoutMs: params.timeoutMs ?? null,
    });
  },

  getRemoteSystemTelemetry(
    hostId: string,
    targetId: string
  ): Promise<import("../types/remote").RemoteSystemTelemetry> {
    return invoke<import("../types/remote").RemoteSystemTelemetry>(
      "get_remote_system_telemetry",
      { hostId, targetId }
    );
  },

  bridgeRemoteOauthCallback(
    hostId: string,
    targetId: string,
    callbackUrl: string
  ): Promise<string> {
    return invoke<string>("bridge_remote_oauth_callback", {
      hostId,
      targetId,
      callbackUrl,
    });
  },

  pasteImageToRemoteTerminal(
    hostId: string,
    targetId: string,
    imageBase64: string,
    fileName?: string | null
  ): Promise<string> {
    return invoke<string>("paste_image_to_remote_terminal", {
      hostId,
      targetId,
      imageBase64,
      fileName: fileName ?? null,
    });
  },

  checkRemoteTerminalEnvironment(
    hostId: string,
    targetId: string
  ): Promise<import("../types/remote").TerminalEnvironmentView> {
    return invoke<import("../types/remote").TerminalEnvironmentView>(
      "check_remote_terminal_environment",
      { hostId, targetId }
    );
  },

  verifyRemoteTerminalAccess(
    hostId: string,
    targetId: string,
    credential: string,
    unlockDesktop = false
  ): Promise<import("../types/remote").TerminalAccessVerifyView> {
    return invoke<import("../types/remote").TerminalAccessVerifyView>(
      "verify_remote_terminal_access",
      { hostId, targetId, credential, unlockDesktop }
    );
  },

  openRemoteLocalTerminalCoView(
    hostId: string,
    targetId: string,
    termId: string
  ): Promise<string> {
    return invoke<string>("open_remote_local_terminal_co_view", {
      hostId,
      targetId,
      termId,
    });
  },

  createRemoteVirtualDisplay(
    hostId: string,
    width: number,
    height: number,
    refreshRate = 60,
    hiDpi = true,
    name?: string | null,
    scalePercent?: number | null
  ): Promise<RemoteTargetSummary[]> {
    return invoke<RemoteTargetSummary[]>("create_remote_virtual_display", {
      hostId,
      width,
      height,
      refreshRate,
      hiDpi,
      name: name ?? null,
      scalePercent: scalePercent != null ? Math.round(scalePercent) : null,
    });
  },

  removeRemoteVirtualDisplay(
    hostId: string,
    targetId: string
  ): Promise<RemoteTargetSummary[]> {
    return invoke<RemoteTargetSummary[]>("remove_remote_virtual_display", {
      hostId,
      targetId,
    });
  },

  setAgentTerminalAndMcpOptions(opts: {
    allowRemoteTerminal?: boolean;
    allowGuestPowerControl?: boolean;
    mcpAllowed?: boolean;
    mcpAllowTerminalExec?: boolean;
    mcpAllowFileRead?: boolean;
    mcpAllowFileWrite?: boolean;
    mcpAllowScreenCapture?: boolean;
    mcpAllowGuiInput?: boolean;
  }): Promise<AgentHostStatusView> {
    return invoke<AgentHostStatusView>("set_agent_terminal_and_mcp_options", {
      allowRemoteTerminal: opts.allowRemoteTerminal ?? null,
      allowGuestPowerControl: opts.allowGuestPowerControl ?? null,
      mcpAllowed: opts.mcpAllowed ?? null,
      mcpAllowTerminalExec: opts.mcpAllowTerminalExec ?? null,
      mcpAllowFileRead: opts.mcpAllowFileRead ?? null,
      mcpAllowFileWrite: opts.mcpAllowFileWrite ?? null,
      mcpAllowScreenCapture: opts.mcpAllowScreenCapture ?? null,
      mcpAllowGuiInput: opts.mcpAllowGuiInput ?? null,
    });
  },

  inspectLocalWolReadiness(selectedMacs?: string[] | null): Promise<LocalWolReadinessReport> {
    if (README_DEMO_MODE || !hasNativeRuntime()) {
      return Promise.resolve({
        platform: "web",
        supported: false,
        can_auto_configure_os: false,
        fast_startup_enabled: null,
        macos_womp_enabled: null,
        adapters: [],
        checks: [],
        os_ready: false,
        recommended_macs: [],
        recommended_broadcast_addrs: [],
      });
    }
    return invoke<LocalWolReadinessReport>("inspect_local_wol_readiness", {
      selectedMacs: selectedMacs ?? null,
    });
  },

  applyLocalWolOsSetup(opts: {
    adapterIds: string[];
    disableFastStartup?: boolean;
  }): Promise<LocalWolOsSetupResult> {
    if (README_DEMO_MODE || !hasNativeRuntime()) {
      return Promise.reject(new Error("WoL host configuration requires native desktop client"));
    }
    return invoke<LocalWolOsSetupResult>("apply_local_wol_os_setup", {
      adapterIds: opts.adapterIds,
      disableFastStartup: opts.disableFastStartup ?? true,
    });
  },

  verifyLocalWolAvailability(opts: {
    selectedMacs: string[];
    broadcastAddrs?: string[];
  }): Promise<LocalWolVerifyResult> {
    if (README_DEMO_MODE || !hasNativeRuntime()) {
      return Promise.reject(new Error("WoL host verification requires native desktop client"));
    }
    return invoke<LocalWolVerifyResult>("verify_local_wol_availability", {
      selectedMacs: opts.selectedMacs,
      broadcastAddrs: opts.broadcastAddrs ?? null,
    });
  },

  setAgentWolConfig(opts: {
    enabled: boolean;
    selectedMacs: string[];
    broadcastAddrs: string[];
    biosConfirmed: boolean;
  }): Promise<AgentHostStatusView> {
    if (README_DEMO_MODE || !hasNativeRuntime()) {
      return Promise.reject(new Error("WoL host configuration requires native desktop client"));
    }
    return invoke<AgentHostStatusView>("set_agent_wol_config", {
      enabled: opts.enabled,
      selectedMacs: opts.selectedMacs,
      broadcastAddrs: opts.broadcastAddrs,
      biosConfirmed: opts.biosConfirmed,
    });
  },

  getMcpGatewayStatus(): Promise<import("../types/remote").RemoteMcpGatewayStatus> {
    return invoke<import("../types/remote").RemoteMcpGatewayStatus>("get_mcp_gateway_status");
  },

  setMcpGatewayEnabled(
    enabled: boolean
  ): Promise<import("../types/remote").RemoteMcpGatewayStatus> {
    return invoke<import("../types/remote").RemoteMcpGatewayStatus>("set_mcp_gateway_enabled", {
      enabled,
    });
  },

  getMcpControlStates(): Promise<import("../types/remote").RemoteMcpControlState[]> {
    return invoke<import("../types/remote").RemoteMcpControlState[]>("get_mcp_control_states");
  },

  getMcpAuditRecent(limit = 50): Promise<Record<string, unknown>[]> {
    return invoke<Record<string, unknown>[]>("get_mcp_audit_recent", { limit });
  },

  setMcpAllowOperate(
    allow: boolean
  ): Promise<import("../types/remote").RemoteMcpGatewayStatus> {
    return invoke<import("../types/remote").RemoteMcpGatewayStatus>("set_mcp_allow_operate", {
      allow,
    });
  },

  setMcpHumanPause(
    hostId: string,
    paused: boolean
  ): Promise<import("../types/remote").RemoteMcpControlState> {
    return invoke<import("../types/remote").RemoteMcpControlState>("set_mcp_human_pause", {
      hostId,
      paused,
    });
  },

  pollRemoteFrame(hostId: string, lastSeq: number): Promise<ArrayBuffer> {
    return invoke<ArrayBuffer>("poll_remote_frame", { hostId, lastSeq });
  },

  sendRemoteMultitouch(
    hostId: string,
    slots: TouchSlotCommand[],
    normalized = false
  ): Promise<void> {
    const ws = getOpenFrameSocket(hostId);
    if (ws && slots.length > 0 && slots.length <= 16) {
      const buf = new ArrayBuffer(1 + slots.length * 16);
      const u8 = new Uint8Array(buf);
      const dv = new DataView(buf);
      u8[0] = 0x01; // OP_INPUT_MULTITOUCH
      const flags = normalized ? 0x01 : 0x00;
      for (let i = 0; i < slots.length; i++) {
        const s = slots[i];
        const off = 1 + i * 16;
        u8[off] = s.slot & 0xff;
        u8[off + 1] = flags;
        dv.setUint16(off + 2, s.pressure & 0xffff, true);
        dv.setInt32(off + 4, s.tracking_id | 0, true);
        dv.setUint32(off + 8, s.x >>> 0, true);
        dv.setUint32(off + 12, s.y >>> 0, true);
      }
      ws.send(u8);
      return Promise.resolve();
    }
    return invoke<void>("send_remote_multitouch", { hostId, slots, normalized });
  },

  sendRemoteNav(
    hostId: string,
    nav: "back" | "home" | "recents" | "vol_up" | "vol_down" | "rotate" | "wake" | "lock"
  ): Promise<void> {
    const ws = getOpenFrameSocket(hostId);
    if (ws) {
      const codeMap: Record<string, number> = {
        back: 1,
        home: 2,
        recents: 3,
        vol_up: 4,
        vol_down: 5,
        rotate: 6,
        wake: 7,
        lock: 8,
      };
      const code = codeMap[nav];
      if (code) {
        ws.send(new Uint8Array([0x03, code]));
        return Promise.resolve();
      }
    }
    return invoke<void>("send_remote_nav", { hostId, nav });
  },

  sendRemoteHidKey(
    hostId: string,
    usbHidUsage: number,
    pressed: boolean,
    modifiers = 0,
    lockFlags = 0
  ): Promise<void> {
    const ws = getOpenFrameSocket(hostId);
    if (ws) {
      const cleanLocks = lockFlags & 0xff;
      const buf = new ArrayBuffer(cleanLocks !== 0 ? 6 : 5);
      const dv = new DataView(buf);
      dv.setUint8(0, 0x02); // OP_INPUT_HID_KEY
      dv.setUint16(1, usbHidUsage & 0xffff, true);
      dv.setUint8(3, pressed ? 1 : 0);
      dv.setUint8(4, modifiers & 0xff);
      if (cleanLocks !== 0) {
        dv.setUint8(5, cleanLocks);
      }
      ws.send(new Uint8Array(buf));
      return Promise.resolve();
    }
    return invoke<void>("send_remote_hid_key", {
      hostId,
      usbHidUsage,
      pressed,
      modifiers,
      lockFlags: lockFlags || undefined,
    });
  },

  sendRemotePointer(
    hostId: string,
    relative: boolean,
    buttons: number,
    xOrDx: number,
    yOrDy: number
  ): Promise<void> {
    const ws = getOpenFrameSocket(hostId);
    if (ws) {
      if (!relative && buttons === 0 && framePointerButtons.get(ws) === 0 && ws.bufferedAmount > 131_072) {
        return Promise.resolve();
      }
      reusablePtrView11.setUint8(0, 0x06); // OP_INPUT_POINTER_MOUSE
      reusablePtrView11.setUint8(1, relative ? 1 : 0);
      reusablePtrView11.setUint8(2, buttons & 0xff);
      reusablePtrView11.setInt32(3, xOrDx | 0, true);
      reusablePtrView11.setInt32(7, yOrDy | 0, true);
      ws.send(reusablePtrU8_11);
      framePointerButtons.set(ws, buttons);
      return Promise.resolve();
    }
    return invoke<void>("send_remote_pointer", {
      hostId,
      relative,
      buttons,
      xOrDx,
      yOrDy,
    });
  },

  sendRemoteWheel(
    hostId: string,
    lineUnits: boolean,
    dx: number,
    dy: number,
    phaseFlags = 0
  ): Promise<void> {
    const cleanPhase = (phaseFlags | 0) & 0xff;
    const ws = getOpenFrameSocket(hostId);
    if (ws) {
      if (cleanPhase !== 0) {
        reusableWheelView11.setUint8(0, 0x07); // OP_INPUT_WHEEL_SCROLL (11-byte phased)
        reusableWheelView11.setUint8(1, lineUnits ? 1 : 0);
        reusableWheelView11.setFloat32(2, dx, true);
        reusableWheelView11.setFloat32(6, dy, true);
        reusableWheelView11.setUint8(10, cleanPhase);
        ws.send(reusableWheelU8_11);
      } else {
        reusableWheelView10.setUint8(0, 0x07); // OP_INPUT_WHEEL_SCROLL (10-byte baseline)
        reusableWheelView10.setUint8(1, lineUnits ? 1 : 0);
        reusableWheelView10.setFloat32(2, dx, true);
        reusableWheelView10.setFloat32(6, dy, true);
        ws.send(reusableWheelU8_10);
      }
      return Promise.resolve();
    }
    return invoke<void>("send_remote_wheel", {
      hostId,
      lineUnits,
      dx,
      dy,
      phaseFlags: cleanPhase || undefined,
    });
  },

  sendRemoteTrackpadGesture(
    hostId: string,
    kind: number,
    phase: number,
    value: number,
    auxValue = 0
  ): Promise<void> {
    const cleanKind = (kind | 0) & 0xff;
    const cleanPhase = (phase | 0) & 0xff;
    const ws = getOpenFrameSocket(hostId);
    if (ws) {
      reusableGestureView11.setUint8(0, 0x0b); // OP_INPUT_TRACKPAD_GESTURE
      reusableGestureView11.setUint8(1, cleanKind);
      reusableGestureView11.setUint8(2, cleanPhase);
      reusableGestureView11.setFloat32(3, value, true);
      reusableGestureView11.setFloat32(7, auxValue, true);
      ws.send(reusableGestureU8_11);
      return Promise.resolve();
    }
    return invoke<void>("send_remote_trackpad_gesture", {
      hostId,
      kind: cleanKind,
      phase: cleanPhase,
      value,
      auxValue,
    }).catch(() => {});
  },

  sendRemoteGamepad(
    hostId: string,
    buttons: number,
    lx: number,
    ly: number,
    rx: number,
    ry: number,
    lt: number,
    rt: number
  ): Promise<void> {
    const ws = getOpenFrameSocket(hostId);
    if (ws) {
      const buf = new ArrayBuffer(17);
      const dv = new DataView(buf);
      dv.setUint8(0, 0x05); // OP_INPUT_GAMEPAD
      dv.setUint32(1, buttons >>> 0, true);
      dv.setInt16(5, lx | 0, true);
      dv.setInt16(7, ly | 0, true);
      dv.setInt16(9, rx | 0, true);
      dv.setInt16(11, ry | 0, true);
      dv.setUint16(13, lt & 0xffff, true);
      dv.setUint16(15, rt & 0xffff, true);
      ws.send(new Uint8Array(buf));
      return Promise.resolve();
    }
    return invoke<void>("send_remote_gamepad", {
      hostId,
      buttons,
      lx,
      ly,
      rx,
      ry,
      lt,
      rt,
    });
  },

  setRemoteStreamQuality(
    hostId: string,
    targetId: string,
    preset: StreamQualityPreset,
    maxFps?: number | null,
    maxHeightPx?: number | null,
    bitrateKbps?: number | null,
    dynamicFps?: boolean | null
  ): Promise<void> {
    return invoke<void>("set_remote_stream_quality", {
      hostId,
      targetId,
      preset,
      maxFps: maxFps ?? null,
      maxHeightPx: maxHeightPx ?? null,
      bitrateKbps: bitrateKbps ?? null,
      dynamicFps: dynamicFps ?? null,
    });
  },

  listRemoteDisplayModes(
    hostId: string,
    targetId: string
  ): Promise<import("../types/remote").RemoteDisplayModesView> {
    return invoke<import("../types/remote").RemoteDisplayModesView>("list_remote_display_modes", {
      hostId,
      targetId,
    });
  },

  setRemoteDisplayResolution(
    hostId: string,
    targetId: string,
    width: number,
    height: number,
    hiDpi?: boolean | null,
    permanent?: boolean,
    scalePercent?: number | null
  ): Promise<string> {
    return invoke<string>("set_remote_display_resolution", {
      hostId,
      targetId,
      width: Math.max(0, Math.round(width)),
      height: Math.max(0, Math.round(height)),
      hiDpi: hiDpi ?? null,
      permanent: Boolean(permanent),
      scalePercent: scalePercent != null ? Math.round(scalePercent) : null,
    });
  },

  sendRemoteKeyCombo(hostId: string, targetId: string, combo: string): Promise<string> {
    return invoke<string>("send_remote_key_combo", {
      hostId,
      targetId,
      combo,
    });
  },

  hostPowerControl(
    hostId: string,
    targetId: string,
    action: "reboot" | "shutdown"
  ): Promise<string> {
    return invoke<string>("host_power_control", {
      hostId,
      targetId,
      action,
    });
  },

  setRemoteAutoClipboard(hostId: string, enabled: boolean): Promise<void> {
    return invoke<void>("set_remote_auto_clipboard", {
      hostId,
      enabled,
    });
  },

  pollRemoteLiveMeta(
    hostId: string,
    sinceClipboardSeq: number
  ): Promise<RemoteSessionLiveMeta> {
    return invoke<RemoteSessionLiveMeta>("poll_remote_live_meta", {
      hostId,
      sinceClipboardSeq,
    });
  },

  getDesktopPermissions(): Promise<DesktopPermissionStatus> {
    return invoke<DesktopPermissionStatus>("get_desktop_permissions");
  },

  requestDesktopPermission(
    kind: "screen" | "accessibility" | "firewall" | "admin"
  ): Promise<DesktopPermissionStatus> {
    return invoke<DesktopPermissionStatus>("request_desktop_permission", { kind });
  },

  sendRemoteText(hostId: string, text: string): Promise<void> {
    if (!text) return Promise.resolve();
    const ws = getOpenFrameSocket(hostId);
    if (ws) {
      const utf8 = textEncoder.encode(text);
      if (utf8.byteLength > 0 && utf8.byteLength <= 65535) {
        const pkt = new Uint8Array(3 + utf8.byteLength);
        pkt[0] = 0x04; // OP_INPUT_TEXT_COMMIT
        pkt[1] = utf8.byteLength & 0xff;
        pkt[2] = (utf8.byteLength >> 8) & 0xff;
        pkt.set(utf8, 3);
        ws.send(pkt);
        return Promise.resolve();
      }
    }
    return invoke<void>("send_remote_text", { hostId, text });
  },

  getRemoteClipboard(hostId: string, targetId: string): Promise<string> {
    return invoke<string>("get_remote_clipboard", { hostId, targetId });
  },

  setRemoteClipboard(hostId: string, targetId: string, text: string): Promise<void> {
    return invoke<void>("set_remote_clipboard", { hostId, targetId, text });
  },

  captureTargetThumbnail(hostId: string, targetId: string, maxWidth = 384): Promise<string> {
    return invoke<string>("capture_target_thumbnail", { hostId, targetId, maxWidth });
  },

  listRemoteApps(hostId: string, targetId: string): Promise<RemoteAppEntry[]> {
    return invoke<RemoteAppEntry[]>("list_remote_apps", { hostId, targetId });
  },

  launchRemoteApp(
    hostId: string,
    targetId: string,
    packageName: string,
    autoStart = true,
    orientation?: string | null
  ): Promise<void> {
    return invoke<void>("launch_remote_app", {
      hostId,
      targetId,
      packageName,
      autoStart,
      orientation: orientation ?? null,
    });
  },

  ensureRemoteAppReady(launch: RemoteAppLaunchUri): Promise<ConnectedHostView> {
    return invoke<ConnectedHostView>("ensure_remote_app_ready", { launch });
  },

  inspectLocalPackage(path: string): Promise<LocalPackagePreview> {
    return invoke<LocalPackagePreview>("inspect_local_package", { path });
  },

  installLocalPackageToRemote(
    hostId: string,
    targetId: string,
    packagePath: string,
    autoLaunch = true
  ): Promise<RemoteInstallOutcome> {
    return invoke<RemoteInstallOutcome>("install_local_package_to_remote", {
      hostId,
      targetId,
      packagePath,
      autoLaunch,
    });
  },

  pushLocalFileToRemote(
    hostId: string,
    targetId: string,
    filePath: string,
    destDir?: string | null
  ): Promise<RemoteInstallOutcome> {
    return invoke<RemoteInstallOutcome>("push_local_file_to_remote", {
      hostId,
      targetId,
      filePath,
      destDir: destDir ?? null,
    });
  },

  listLocalFiles(path?: string | null): Promise<RemoteFilesListing> {
    return invoke<RemoteFilesListing>("list_local_files", { path: path ?? null });
  },

  createLocalDir(path: string): Promise<void> {
    return invoke<void>("create_local_dir", { path });
  },

  deleteLocalFile(path: string): Promise<void> {
    return invoke<void>("delete_local_file", { path });
  },

  listRemoteFiles(
    hostId: string,
    targetId: string,
    path?: string | null
  ): Promise<RemoteFilesListing> {
    return invoke<RemoteFilesListing>("list_remote_files", {
      hostId,
      targetId,
      path: path ?? null,
    });
  },

  createRemoteDir(hostId: string, targetId: string, path: string): Promise<void> {
    return invoke<void>("create_remote_dir", { hostId, targetId, path });
  },

  deleteRemoteFile(hostId: string, targetId: string, path: string): Promise<void> {
    return invoke<void>("delete_remote_file", { hostId, targetId, path });
  },

  pullRemoteFileToLocal(
    hostId: string,
    targetId: string,
    remotePath: string,
    localDir?: string | null
  ): Promise<RemoteInstallOutcome> {
    return invoke<RemoteInstallOutcome>("pull_remote_file_to_local", {
      hostId,
      targetId,
      remotePath,
      localDir: localDir ?? null,
    });
  },

  registerDesktopAppShortcut(
    req: RemoteShortcutRequest
  ): Promise<[CreatedShortcutArtifact, string]> {
    return invoke<[CreatedShortcutArtifact, string]>("register_desktop_app_shortcut", { req });
  },

  openStandaloneRemoteWindow(launch: RemoteAppLaunchUri): Promise<void> {
    return invoke<void>("open_standalone_remote_window", { launch });
  },

  openSettingsWindow(title?: string): Promise<void> {
    return invoke<void>("open_settings_window", { title: title ?? null });
  },

  setHostGuardCollapsed(collapsed: boolean): Promise<void> {
    return invoke<void>("set_host_guard_collapsed", { collapsed });
  },

  moveHostGuardWindow(dx: number, dy: number): Promise<void> {
    return invoke<void>("move_host_guard_window", { dx: Math.round(dx), dy: Math.round(dy) });
  },

  openVmRemoteWindow(
    hostId: string,
    targetId: string,
    title?: string,
    width?: number,
    height?: number,
    dedicatedSlot?: boolean,
    preferTabs?: boolean,
    hideMainWindow?: boolean
  ): Promise<void> {
    return invoke<void>("open_vm_remote_window", {
      hostId,
      targetId,
      title: title ?? null,
      width: width ?? null,
      height: height ?? null,
      dedicatedSlot: dedicatedSlot ?? null,
      preferTabs: preferTabs ?? null,
      hideMainWindow: hideMainWindow ?? null,
    });
  },

  async getStageWindowTabs(): Promise<StageWindowTabsPayload> {
    if (!hasNativeRuntime()) {
      return emptyWebStageWindowTabsPayload();
    }
    return invoke<StageWindowTabsPayload>("get_stage_window_tabs");
  },

  async listOpenStageWindows(): Promise<StageWindowSummary[]> {
    if (!hasNativeRuntime()) {
      return [];
    }
    return invoke<StageWindowSummary[]>("list_open_stage_windows");
  },

  async activateStageWindowTab(
    hostId: string,
    targetId: string
  ): Promise<StageWindowTabsPayload> {
    if (!hasNativeRuntime()) {
      return emptyWebStageWindowTabsPayload();
    }
    return invoke<StageWindowTabsPayload>("activate_stage_window_tab", {
      hostId,
      targetId,
    });
  },

  async updateStageWindowTabTarget(
    hostId: string,
    targetId: string,
    title?: string
  ): Promise<StageWindowTabsPayload> {
    if (!hasNativeRuntime()) {
      return emptyWebStageWindowTabsPayload();
    }
    return invoke<StageWindowTabsPayload>("update_stage_window_tab_target", {
      hostId,
      targetId,
      title: title ?? null,
    });
  },

  async reorderStageWindowTab(
    fromIndex: number,
    toIndex: number
  ): Promise<StageWindowTabsPayload> {
    if (!hasNativeRuntime()) {
      return emptyWebStageWindowTabsPayload();
    }
    return invoke<StageWindowTabsPayload>("reorder_stage_window_tab", {
      fromIndex,
      toIndex,
    });
  },

  async closeStageWindowTab(
    hostId: string,
    targetId?: string | null,
    disconnectHost?: boolean
  ): Promise<StageWindowTabsPayload> {
    if (!hasNativeRuntime()) {
      return emptyWebStageWindowTabsPayload();
    }
    return invoke<StageWindowTabsPayload>("close_stage_window_tab", {
      hostId,
      targetId: targetId ?? null,
      disconnectHost: disconnectHost ?? null,
    });
  },

  async detachStageTabToWindow(
    hostId: string,
    targetId?: string | null,
    dropX?: number | null,
    dropY?: number | null
  ): Promise<StageTabDropActionResult> {
    if (!hasNativeRuntime()) {
      return { action: "none", targetWindowLabel: null };
    }
    return invoke<StageTabDropActionResult>("detach_stage_tab_to_window", {
      hostId,
      targetId: targetId ?? null,
      dropX: dropX ?? null,
      dropY: dropY ?? null,
    });
  },

  async mergeStageTabIntoWindow(
    hostId: string,
    targetWindowLabel: string,
    insertIndex?: number | null
  ): Promise<StageTabDropActionResult> {
    if (!hasNativeRuntime()) {
      return { action: "none", targetWindowLabel: null };
    }
    return invoke<StageTabDropActionResult>("merge_stage_tab_into_window", {
      hostId,
      targetWindowLabel,
      insertIndex: insertIndex ?? null,
    });
  },

  async mergeAllStageWindowsIntoCurrent(): Promise<StageWindowTabsPayload> {
    if (!hasNativeRuntime()) {
      return emptyWebStageWindowTabsPayload();
    }
    return invoke<StageWindowTabsPayload>("merge_all_stage_windows_into_current");
  },

  async probeStageTabDropTarget(
    hostId: string,
    clientX: number,
    clientY: number,
    tabTitle?: string | null
  ): Promise<StageTabDropProbeResult> {
    if (!hasNativeRuntime()) {
      return {
        targetWindowLabel: null,
        targetWindowTitle: null,
        insertIndex: null,
        canDetach: false,
      };
    }
    return invoke<StageTabDropProbeResult>("probe_stage_tab_drop_target", {
      hostId,
      clientX,
      clientY,
      tabTitle: tabTitle ?? null,
    });
  },

  async cancelStageTabDrag(): Promise<void> {
    if (!hasNativeRuntime()) {
      return;
    }
    return invoke<void>("cancel_stage_tab_drag");
  },

  async completeStageTabDrop(
    hostId: string,
    targetId: string | null,
    clientX: number,
    clientY: number,
    allowDetach: boolean
  ): Promise<StageTabDropActionResult> {
    if (!hasNativeRuntime()) {
      return { action: "none", targetWindowLabel: null };
    }
    return invoke<StageTabDropActionResult>("complete_stage_tab_drop", {
      hostId,
      targetId,
      clientX,
      clientY,
      allowDetach,
    });
  },

  closeCurrentRemoteWindow(hostId?: string | null, disconnectHost = true): Promise<void> {
    return invoke<void>("close_current_remote_window", {
      hostId: hostId ?? null,
      disconnectHost,
    });
  },

  listBuiltinKeymapPresets(): Promise<BuiltinKeymapSummary[]> {
    return invoke<BuiltinKeymapSummary[]>("list_builtin_keymap_presets");
  },

  getBuiltinKeymapProfile(presetId: string, packageName: string): Promise<KeymapProfile> {
    return invoke<KeymapProfile>("get_builtin_keymap_profile", { presetId, packageName });
  },

  sendRemoteDomainEvent(
    hostId: string,
    targetId: string,
    event: InputDomainEvent
  ): Promise<void> {
    return invoke<void>("send_remote_domain_event", { hostId, targetId, event });
  },

  takePendingLaunchUri(): Promise<RemoteAppLaunchUri | null> {
    return invoke<RemoteAppLaunchUri | null>("take_pending_launch_uri");
  },

  takePendingPackagePaths(): Promise<string[]> {
    return invoke<string[]>("take_pending_package_paths");
  },

  getAgentHostStatus(): Promise<AgentHostStatusView> {
    return invoke<AgentHostStatusView>("get_agent_host_status");
  },

  setLocalDeviceName(deviceName: string | null): Promise<AgentHostStatusView> {
    return invoke<AgentHostStatusView>("set_local_device_name", {
      deviceName: deviceName && deviceName.trim() ? deviceName.trim() : null,
    });
  },

  stopAllAgentSessions(reason?: string): Promise<AgentHostStatusView> {
    return invoke<AgentHostStatusView>("stop_all_agent_sessions", {
      reason: reason ?? null,
    });
  },

  disconnectActiveAgentSessions(reason?: string): Promise<AgentHostStatusView> {
    return invoke<AgentHostStatusView>("disconnect_active_agent_sessions", {
      reason: reason ?? null,
    });
  },

  resumeAgentHosting(): Promise<AgentHostStatusView> {
    return invoke<AgentHostStatusView>("resume_agent_hosting");
  },

  setAgentHostPreferences(opts: {
    rememberHostingState?: boolean;
    launchAtLogin?: boolean;
    closeToTray?: boolean;
    silentAutostart?: boolean;
    lanOnlyMode?: boolean;
    guardBannerMode?: string;
  }): Promise<AgentHostStatusView> {
    return invoke<AgentHostStatusView>("set_agent_host_preferences", {
      rememberHostingState: opts.rememberHostingState ?? null,
      launchAtLogin: opts.launchAtLogin ?? null,
      closeToTray: opts.closeToTray ?? null,
      silentAutostart: opts.silentAutostart ?? null,
      lanOnlyMode: opts.lanOnlyMode ?? null,
      guardBannerMode: opts.guardBannerMode ?? null,
    });
  },

  showMainAppWindow(section?: string | null): Promise<void> {
    return invoke<void>("show_main_app_window", {
      section: section ?? null,
    });
  },

  hideMainAppWindow(): Promise<void> {
    if (!hasNativeRuntime()) return Promise.resolve();
    return invoke<void>("hide_main_app_window");
  },

  toggleMainAppWindow(section?: string | null): Promise<boolean> {
    if (!hasNativeRuntime()) return Promise.resolve(false);
    return invoke<boolean>("toggle_main_app_window", {
      section: section ?? null,
    });
  },

  isMainWindowVisible(): Promise<boolean> {
    if (!hasNativeRuntime()) return Promise.resolve(false);
    return invoke<boolean>("is_main_window_visible");
  },

  setAgentSecurityPin(pin: string | null): Promise<AgentHostStatusView> {
    return invoke<AgentHostStatusView>("set_agent_security_pin", {
      pin: pin && pin.trim() ? pin.trim() : null,
    });
  },

  setAgentSecurityOptions(
    optsOrDynamic:
      | {
          dynamicTokenEnabled?: boolean;
          manualApprovalEnabled?: boolean;
          requireVerifyForSameAccount?: boolean;
          lanOnlyMode?: boolean;
          guardBannerMode?: string;
        }
      | boolean,
    manualApprovalEnabled?: boolean,
    requireVerifyForSameAccount?: boolean,
    extra?: { lanOnlyMode?: boolean; guardBannerMode?: string }
  ): Promise<AgentHostStatusView> {
    const opts =
      typeof optsOrDynamic === "boolean"
        ? {
            dynamicTokenEnabled: optsOrDynamic,
            manualApprovalEnabled: manualApprovalEnabled ?? true,
            requireVerifyForSameAccount: requireVerifyForSameAccount ?? false,
            lanOnlyMode: extra?.lanOnlyMode,
            guardBannerMode: extra?.guardBannerMode,
          }
        : {
            ...optsOrDynamic,
            lanOnlyMode: extra?.lanOnlyMode ?? optsOrDynamic.lanOnlyMode,
            guardBannerMode: extra?.guardBannerMode ?? optsOrDynamic.guardBannerMode,
          };
    return invoke<AgentHostStatusView>("set_agent_security_options", {
      dynamicTokenEnabled: opts.dynamicTokenEnabled ?? null,
      manualApprovalEnabled: opts.manualApprovalEnabled ?? null,
      requireVerifyForSameAccount: opts.requireVerifyForSameAccount ?? null,
      lanOnlyMode: opts.lanOnlyMode ?? null,
      guardBannerMode: opts.guardBannerMode ?? null,
    });
  },

  rotateAgentDynamicToken(): Promise<AgentHostStatusView> {
    return invoke<AgentHostStatusView>("rotate_agent_dynamic_token");
  },

  resolveIncomingControlApproval(
    requestId: string,
    approved: boolean,
    trustDevice = approved
  ): Promise<AgentHostStatusView> {
    return invoke<AgentHostStatusView>("resolve_incoming_control_approval", {
      requestId,
      approved,
      trustDevice,
    }).catch(() =>
      invoke<AgentHostStatusView>("resolve_manual_approval", {
        requestId,
        approved,
        trustDevice,
      })
    );
  },

  resolveManualApproval(
    requestId: string,
    approved: boolean,
    trustDevice = approved
  ): Promise<AgentHostStatusView> {
    return invoke<AgentHostStatusView>("resolve_incoming_control_approval", {
      requestId,
      approved,
      trustDevice,
    }).catch(() =>
      invoke<AgentHostStatusView>("resolve_manual_approval", {
        requestId,
        approved,
        trustDevice,
      })
    );
  },

  listTrustedControllers() {
    return invoke<import("../types/remote").TrustedControllerEntry[]>(
      "list_trusted_controllers"
    );
  },

  revokeTrustedController(idOrPubkey: string) {
    return invoke<import("../types/remote").TrustedControllerEntry[]>(
      "revoke_trusted_controller",
      { idOrPubkey }
    );
  },

  clearTrustedControllers() {
    return invoke<number>("clear_trusted_controllers");
  },

  listSecurityAuditLogs(limit = 60) {
    return invoke<import("../types/remote").SecurityAuditRecord[]>(
      "list_security_audit_logs",
      { limit }
    );
  },

  listControlOAuthProviders(cloudUrl?: string | null) {
    return invoke<import("../types/remote").PublicOAuthProviderBrief[]>(
      "list_control_oauth_providers",
      { cloudUrl: cloudUrl ?? null }
    );
  },

  startControlAppSsoLogin(
    providerHint?: string | null,
    cloudUrl?: string | null,
    authScope?: string | null
  ) {
    return invoke<import("../types/remote").AppSsoChallengeView>(
      "start_control_app_sso_login",
      {
        providerHint: providerHint ?? null,
        cloudUrl: cloudUrl ?? null,
        authScope: authScope ?? null,
      }
    );
  },

  pollControlAppSsoLogin(ticketId: string) {
    return invoke<import("../types/remote").AppSsoChallengeView>(
      "poll_control_app_sso_login",
      { ticketId }
    );
  },

  cancelControlAppSsoLogin() {
    return invoke<void>("cancel_control_app_sso_login");
  },

  startDesktopQrLogin(cloudUrl?: string | null) {
    return invoke<import("../types/remote").DesktopQrLoginChallengeView>(
      "start_desktop_qr_login",
      { cloudUrl: cloudUrl ?? null }
    );
  },

  pollDesktopQrLogin(qrId: string) {
    return invoke<import("../types/remote").DesktopQrLoginChallengeView>(
      "poll_desktop_qr_login",
      { qrId }
    );
  },

  scanQrLoginUri(qrUri: string) {
    return invoke<import("../types/remote").ScannedQrLoginInfo>("scan_qr_login_uri", {
      qrUri,
    });
  },

  confirmQrLoginUri(
    qrUri: string,
    trustMode: "trusted" | "temporary",
    idleTimeoutMins?: number
  ): Promise<void> {
    return invoke<void>("confirm_qr_login_uri", {
      qrUri,
      trustMode,
      idleTimeoutMins: idleTimeoutMins ?? 30,
    });
  },

  createDeviceEnrollToken(presetName?: string | null, allowMcp?: boolean) {
    return invoke<import("../types/remote").DeviceEnrollTokenView>(
      "create_device_enroll_token",
      {
        presetName: presetName?.trim() ? presetName.trim() : null,
        allowMcp: Boolean(allowMcp),
      }
    );
  },

  expireTemporarySession() {
    return invoke<import("../types/remote").AccountSessionView>("expire_temporary_session");
  },

  remoteSignOutDesktopDevice(targetDeviceId: string, lanAddrs?: string[]): Promise<void> {
    return invoke<void>("remote_sign_out_desktop_device", {
      targetDeviceId,
      lanAddrs: lanAddrs ?? null,
    });
  },

  requestAndroidCapturePermission(): Promise<{ capturing?: boolean }> {
    return invoke<{ capturing?: boolean }>("request_mobile_screen_capture");
  },

  openAndroidPermissionWizard(
    step: "restricted_settings" | "accessibility" | "battery" | "autostart" | "harmony_pure_mode"
  ): Promise<{ opened?: boolean }> {
    return invoke<{ opened?: boolean }>("open_mobile_permission_wizard", { step });
  },

  setAndroidSystemBarTheme(light: boolean): Promise<void> {
    return invoke<void>("set_mobile_system_bar_theme", { light });
  },

  checkMobileBiometric(): Promise<boolean> {
    return invoke<boolean>("check_mobile_biometric");
  },

  authenticateMobileBiometric(
    title?: string,
    subtitle?: string,
    cancelText?: string
  ): Promise<boolean> {
    return invoke<boolean>("authenticate_mobile_biometric", {
      title: title ?? null,
      subtitle: subtitle ?? null,
      cancelText: cancelText ?? null,
    });
  },

  ensureMobileCameraPermission(): Promise<boolean> {
    return invoke<boolean>("ensure_mobile_camera_permission");
  },

  async ensureMobileCameraPermissionDetail(
    request = true
  ): Promise<MobileCameraPermissionStatus> {
    if (isWebControllerRuntime()) {
      return { granted: true, permanentlyDenied: false, canAskAgain: true };
    }
    try {
      const res = await invoke<Partial<MobileCameraPermissionStatus>>(
        "ensure_mobile_camera_permission_detail",
        { request }
      );
      const granted = Boolean(res?.granted);
      const permanentlyDenied = !granted && Boolean(res?.permanentlyDenied);
      const canAskAgain =
        typeof res?.canAskAgain === "boolean"
          ? res.canAskAgain
          : !granted && !permanentlyDenied;
      return { granted, permanentlyDenied, canAskAgain };
    } catch {
      if (!request) {
        return { granted: false, permanentlyDenied: false, canAskAgain: true };
      }
      const granted = await invoke<boolean>("ensure_mobile_camera_permission").catch(() => false);
      return {
        granted: Boolean(granted),
        permanentlyDenied: false,
        canAskAgain: !granted,
      };
    }
  },

  async openMobileAppSettings(): Promise<boolean> {
    if (isWebControllerRuntime()) {
      return false;
    }
    try {
      return Boolean(await invoke<boolean>("open_mobile_app_settings"));
    } catch {
      return false;
    }
  },

  getDynamicNetworkProfile(): Promise<import("../types/remote").DynamicNetworkProfile> {
    return invoke<import("../types/remote").DynamicNetworkProfile>("get_dynamic_network_profile");
  },

  syncDynamicNetworkProfile(): Promise<import("../types/remote").DynamicNetworkProfile> {
    return invoke<import("../types/remote").DynamicNetworkProfile>("sync_dynamic_network_profile");
  },

  checkAppUpdate(): Promise<import("../types/remote").AppUpdateCheckView> {
    return invoke<import("../types/remote").AppUpdateCheckView>("check_app_update");
  },

  async downloadAndInstallAppUpdate(): Promise<string> {
    const res = await invoke<string>("download_and_install_app_update");
    if (res.startsWith("external:")) {
      const extUrl = res.slice("external:".length);
      if (extUrl && typeof window !== "undefined") {
        window.open(extUrl, "_blank", "noopener,noreferrer");
      }
    }
    return res;
  },

  async openExternalUrl(url: string): Promise<void> {
    try {
      await invoke<void>("open_external_url", { url });
    } catch {
      if (typeof window !== "undefined") {
        window.open(url, "_blank", "noopener,noreferrer");
      }
      return;
    }
    if (typeof window !== "undefined" && isIosClient()) {
      window.open(url, "_blank", "noopener,noreferrer");
    }
  },

  fetchOfficialAnnouncements(): Promise<import("../types/remote").ClientAnnouncementItem[]> {
    return invoke<import("../types/remote").ClientAnnouncementItem[]>("fetch_official_announcements");
  },

  setAndroidAutoPipState(
    eligible: boolean,
    width: number,
    height: number,
    hostId?: string | null
  ): Promise<boolean> {
    return invoke<boolean>("set_android_auto_pip_state", {
      eligible,
      width: Math.max(16, Math.round(width || 16)),
      height: Math.max(9, Math.round(height || 9)),
      hostId: hostId ?? null,
    });
  },

  enterAndroidPipMode(
    width: number,
    height: number
  ): Promise<{ entered: boolean; permission_required: boolean; supported: boolean }> {
    return invoke<{ entered: boolean; permission_required: boolean; supported: boolean }>(
      "enter_android_pip_mode",
      {
        width: Math.max(16, Math.round(width || 16)),
        height: Math.max(9, Math.round(height || 9)),
      }
    );
  },

  getMacosPreloginStatus(): Promise<import("../types/remote").MacosPreloginStatus> {
    return invoke<import("../types/remote").MacosPreloginStatus>("get_macos_prelogin_status");
  },

  installMacosPreloginService(): Promise<import("../types/remote").MacosPreloginStatus> {
    return invoke<import("../types/remote").MacosPreloginStatus>("install_macos_prelogin_service");
  },

  uninstallMacosPreloginService(): Promise<import("../types/remote").MacosPreloginStatus> {
    return invoke<import("../types/remote").MacosPreloginStatus>("uninstall_macos_prelogin_service");
  },

  triggerMacosFilevaultAuthrestart(): Promise<void> {
    return invoke<void>("trigger_macos_filevault_authrestart");
  },

  getWindowsPreloginStatus(): Promise<import("../types/remote").WindowsPreloginStatus> {
    return invoke<import("../types/remote").WindowsPreloginStatus>("get_windows_prelogin_status");
  },

  installWindowsPreloginService(): Promise<import("../types/remote").WindowsPreloginStatus> {
    return invoke<import("../types/remote").WindowsPreloginStatus>(
      "install_windows_prelogin_service"
    );
  },

  uninstallWindowsPreloginService(): Promise<import("../types/remote").WindowsPreloginStatus> {
    return invoke<import("../types/remote").WindowsPreloginStatus>(
      "uninstall_windows_prelogin_service"
    );
  },

  getVirtualDisplayHostStatus(): Promise<import("../types/remote").VirtualDisplayHostStatus> {
    return invoke<import("../types/remote").VirtualDisplayHostStatus>(
      "get_virtual_display_host_status"
    );
  },

  setHeadlessVirtualDisplayPref(
    enabled: boolean
  ): Promise<import("../types/remote").VirtualDisplayHostStatus> {
    return invoke<import("../types/remote").VirtualDisplayHostStatus>(
      "set_headless_virtual_display_pref",
      { enabled }
    );
  },

  prepareLocalVirtualDisplayDriver(
    activateNow = false
  ): Promise<import("../types/remote").VirtualDisplayHostStatus> {
    return invoke<import("../types/remote").VirtualDisplayHostStatus>(
      "prepare_local_virtual_display_driver",
      { activateNow }
    );
  },

  setLocalVirtualDisplayActive(
    active: boolean
  ): Promise<import("../types/remote").VirtualDisplayHostStatus> {
    return invoke<import("../types/remote").VirtualDisplayHostStatus>(
      "set_local_virtual_display_active",
      { active }
    );
  },

  startWindowDragging(): Promise<void> {
    if (typeof window !== "undefined" && window.__KUKU_OHOS__) {
      window.__KUKU_OHOS__.startWindowDragging?.();
      return Promise.resolve();
    }
    return getCurrentWindow().startDragging();
  },

  closeCurrentWindowFallback(): Promise<void> {
    if (typeof window !== "undefined" && window.__KUKU_OHOS__) {
      window.__KUKU_OHOS__.closeWindow?.();
      return Promise.resolve();
    }
    return getCurrentWindow().close();
  },

  async stageLocalPackageFile(file: File): Promise<string> {
    if (!hasNativeRuntime()) {
      const rt = await loadWebRuntime();
      return rt.stageWebBrowserFile(file);
    }
    const uploadId = `${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
    const buf = new Uint8Array(await file.arrayBuffer());
    const chunkSize = 1024 * 1024;
    let stagedPath = "";
    for (let offset = 0; offset < buf.length || offset === 0; offset += chunkSize) {
      const slice = Array.from(buf.subarray(offset, Math.min(buf.length, offset + chunkSize)));
      stagedPath = await invoke<string>("stage_local_package_chunk", {
        uploadId,
        fileName: file.name,
        chunk: slice,
        reset: offset === 0,
      });
      if (buf.length === 0) break;
    }
    return stagedPath;
  },

  readLocalClipboardText(): Promise<string> {
    return invoke<string>("read_local_clipboard_text");
  },

  writeLocalClipboardText(text: string): Promise<void> {
    return invoke<void>("write_local_clipboard_text", { text });
  },

  setMobileKeepScreenAwake(enabled: boolean): Promise<void> {
    return invoke<void>("set_mobile_keep_screen_awake", { enabled });
  },

  triggerMobileHaptic(kind: "light" | "medium" | "rigid" = "light"): Promise<void> {
    return invoke<void>("trigger_mobile_haptic", { kind });
  },

  decodeQrRgbaFrame(width: number, height: number, rgbaBase64: string): Promise<string | null> {
    return invoke<string | null>("decode_qr_rgba_frame", { width, height, rgbaBase64 });
  },

  async setRemoteHostCursorHidden(
    targetId: string | undefined,
    hidden: boolean,
    hostId?: string | null
  ): Promise<string> {
    if (!hasNativeRuntime()) {
      return hidden ? "unsupported_web" : "ok";
    }
    return invoke<string>("set_remote_host_cursor_hidden", {
      hostId: hostId ?? null,
      targetId: targetId ?? null,
      hidden,
    });
  },

  async setMobileScreenOrientation(
    orientation:
      | "landscape"
      | "portrait"
      | "auto"
      | "auto_landscape"
      | "manual_landscape"
      | "manual_portrait"
  ): Promise<{ supported: boolean; orientation: string }> {
    if (!hasNativeRuntime()) {
      return { supported: false, orientation };
    }
    try {
      const res = await invoke<{ supported?: boolean; orientation?: string }>(
        "set_mobile_screen_orientation",
        { orientation }
      );
      return {
        supported: Boolean(res?.supported),
        orientation: String(res?.orientation ?? orientation),
      };
    } catch {
      return { supported: false, orientation };
    }
  },

  async setMobileImmersiveSystemBars(
    immersive: boolean
  ): Promise<{ supported: boolean; immersive: boolean }> {
    if (!hasNativeRuntime()) {
      return { supported: false, immersive };
    }
    try {
      const res = await invoke<{ supported?: boolean; immersive?: boolean }>(
        "set_mobile_immersive_system_bars",
        { immersive }
      );
      return {
        supported: Boolean(res?.supported),
        immersive: typeof res?.immersive === "boolean" ? res.immersive : immersive,
      };
    } catch {
      return { supported: false, immersive };
    }
  },

  async expandLocalDropPaths(paths: string[]): Promise<LocalDropExpandedFile[]> {
    const clean = paths.map((p) => p.trim()).filter(Boolean);
    if (clean.length === 0 || !hasNativeRuntime()) {
      return [];
    }
    const raw = await invoke<
      Array<{
        local_path?: string;
        localPath?: string;
        relative_path?: string;
        relativePath?: string;
        file_name?: string;
        fileName?: string;
        size_bytes?: number;
        sizeBytes?: number;
        is_dir?: boolean;
        isDir?: boolean;
      }>
    >("expand_local_drop_paths", { paths: clean });
    if (!Array.isArray(raw)) return [];
    return raw
      .map((item) => {
        const localPath = String(item.localPath ?? item.local_path ?? "");
        const fallbackName = localPath.split(/[/\\]/).pop() || "file";
        const fileName = String(item.fileName ?? item.file_name ?? fallbackName);
        const relativePath = String(item.relativePath ?? item.relative_path ?? fileName);
        const sizeBytes = Number(item.sizeBytes ?? item.size_bytes ?? 0) || 0;
        const isDir = Boolean(item.isDir ?? item.is_dir);
        return { localPath, relativePath, fileName, sizeBytes, isDir };
      })
      .filter((item) => Boolean(item.localPath));
  },

  async readLocalClipboardBundle(suppressEcho = false): Promise<LocalClipboardBundle> {
    const raw = await invoke<{
      kind?: string;
      text?: string | null;
      files?: Array<{
        local_path?: string;
        localPath?: string;
        name?: string;
        size_bytes?: number;
        sizeBytes?: number;
        is_dir?: boolean;
        isDir?: boolean;
      }>;
      seq?: number;
      updated_at_ms?: number;
      updatedAtMs?: number;
      age_ms?: number | null;
      ageMs?: number | null;
    }>("read_local_clipboard_bundle", { suppressEcho });
    const files = Array.isArray(raw?.files)
      ? raw.files
          .map((f) => ({
            localPath: String(f.localPath ?? f.local_path ?? ""),
            name: String(f.name ?? ""),
            sizeBytes: Number(f.sizeBytes ?? f.size_bytes ?? 0) || 0,
            isDir: Boolean(f.isDir ?? f.is_dir),
          }))
          .filter((f) => Boolean(f.localPath))
      : [];
    const text = typeof raw?.text === "string" ? raw.text : "";
    const rawKind = String(raw?.kind ?? "");
    const kind: "files" | "text" | "empty" =
      rawKind === "files" || files.length > 0
        ? "files"
        : rawKind === "text" || Boolean(text)
        ? "text"
        : "empty";
    const updatedAtMs = Number(raw?.updatedAtMs ?? raw?.updated_at_ms ?? 0) || 0;
    const rawAge = raw?.ageMs ?? raw?.age_ms;
    const ageMs =
      typeof rawAge === "number" && Number.isFinite(rawAge) && rawAge >= 0 ? rawAge : null;
    return {
      kind,
      text,
      files,
      seq: Number(raw?.seq ?? 0) || 0,
      updatedAtMs,
      ageMs,
    };
  },

  async writeLocalClipboardFiles(
    localPaths: string[]
  ): Promise<{ written: number; seq: number }> {
    if (!hasNativeRuntime() || localPaths.length === 0) {
      return { written: 0, seq: 0 };
    }
    const raw = await invoke<{ written?: number; seq?: number }>("write_local_clipboard_files", {
      localPaths,
    });
    return {
      written: Number(raw?.written ?? 0) || 0,
      seq: Number(raw?.seq ?? 0) || 0,
    };
  },

  async getRemoteClipboardBundle(
    targetId?: string,
    hostId?: string | null
  ): Promise<RemoteClipboardBundle> {
    const raw = await invoke<{
      kind?: string;
      text?: string | null;
      files?: Array<{
        name?: string;
        remote_path?: string;
        remotePath?: string;
        size_bytes?: number;
        sizeBytes?: number;
        is_dir?: boolean;
        isDir?: boolean;
      }>;
      seq?: number;
      updated_at_ms?: number;
      updatedAtMs?: number;
      age_ms?: number | null;
      ageMs?: number | null;
    }>("get_remote_clipboard_bundle", {
      hostId: hostId ?? null,
      targetId: targetId ?? null,
    });
    const files = Array.isArray(raw?.files)
      ? raw.files
          .map((f) => ({
            name: String(f.name ?? ""),
            remotePath: String(f.remotePath ?? f.remote_path ?? ""),
            sizeBytes: Number(f.sizeBytes ?? f.size_bytes ?? 0) || 0,
            isDir: Boolean(f.isDir ?? f.is_dir),
          }))
          .filter((f) => Boolean(f.remotePath))
      : [];
    const updatedAtMs = Number(raw?.updatedAtMs ?? raw?.updated_at_ms ?? 0) || 0;
    const rawAge = raw?.ageMs ?? raw?.age_ms;
    const ageMs =
      typeof rawAge === "number" && Number.isFinite(rawAge) && rawAge >= 0 ? rawAge : null;
    return {
      kind: String(raw?.kind ?? (files.length > 0 ? "files" : raw?.text ? "text" : "empty")),
      text: typeof raw?.text === "string" ? raw.text : "",
      files,
      seq: Number(raw?.seq ?? 0) || 0,
      updatedAtMs,
      ageMs,
    };
  },

  async stageRemoteClipboardFiles(
    targetId: string | undefined,
    remotePaths: string[],
    hostId?: string | null
  ): Promise<string> {
    if (!hasNativeRuntime()) {
      return "";
    }
    return invoke<string>("stage_remote_clipboard_files", {
      hostId: hostId ?? null,
      targetId: targetId ?? null,
      remotePaths,
    });
  },

  async syncRemoteClipboardFilesToLocal(
    targetId: string | undefined,
    remotePaths: string[],
    hostId?: string | null
  ): Promise<SyncRemoteClipboardResult> {
    if (!hasNativeRuntime() || remotePaths.length === 0) {
      return { stagedPaths: [], totalBytes: 0, seq: 0, savedDir: null };
    }
    const raw = await invoke<{
      staged_paths?: string[];
      stagedPaths?: string[];
      total_bytes?: number;
      totalBytes?: number;
      seq?: number;
      saved_dir?: string | null;
      savedDir?: string | null;
    }>("sync_remote_clipboard_files_to_local", {
      hostId: hostId ?? null,
      targetId: targetId ?? null,
      remotePaths,
    });
    const stagedPaths = Array.isArray(raw?.stagedPaths)
      ? raw.stagedPaths
      : Array.isArray(raw?.staged_paths)
      ? raw.staged_paths
      : [];
    const savedDirRaw = raw?.savedDir ?? raw?.saved_dir ?? null;
    const savedDir =
      typeof savedDirRaw === "string" && savedDirRaw.trim()
        ? savedDirRaw.trim()
        : null;
    return {
      stagedPaths,
      totalBytes: Number(raw?.totalBytes ?? raw?.total_bytes ?? 0) || 0,
      seq: Number(raw?.seq ?? 0) || 0,
      savedDir,
    };
  },

  async resolveRemoteDropTarget(
    targetId: string | undefined,
    normX: number,
    normY: number,
    hostId?: string | null
  ): Promise<ResolvedRemoteDropTarget> {
    if (!hasNativeRuntime()) {
      return {
        targetKind: "fallback",
        targetDir: null,
        displayLabel: "",
        preferClipboardPaste: false,
      };
    }
    try {
      const raw = await invoke<{
        target_kind?: string;
        targetKind?: string;
        target_dir?: string | null;
        targetDir?: string | null;
        display_label?: string;
        displayLabel?: string;
        prefer_clipboard_paste?: boolean;
        preferClipboardPaste?: boolean;
      }>("resolve_remote_drop_target", {
        hostId: hostId ?? null,
        targetId: targetId ?? null,
        normX: Math.max(0, Math.min(65535, Math.round(normX))),
        normY: Math.max(0, Math.min(65535, Math.round(normY))),
      });
      const dir = raw?.targetDir ?? raw?.target_dir ?? null;
      return {
        targetKind: String(raw?.targetKind ?? raw?.target_kind ?? "fallback"),
        targetDir: typeof dir === "string" && dir.trim() ? dir.trim() : null,
        displayLabel: String(raw?.displayLabel ?? raw?.display_label ?? ""),
        preferClipboardPaste: Boolean(raw?.preferClipboardPaste ?? raw?.prefer_clipboard_paste),
      };
    } catch {
      return {
        targetKind: "fallback",
        targetDir: null,
        displayLabel: "",
        preferClipboardPaste: false,
      };
    }
  },

  async inspectRemoteActiveDrag(
    targetId?: string,
    hostId?: string | null
  ): Promise<RemoteActiveDragBundle> {
    if (!hasNativeRuntime()) {
      return { active: false, files: [], seq: 0 };
    }
    try {
      const raw = await invoke<{
        active?: boolean;
        seq?: number;
        files?: Array<{
          name?: string;
          remote_path?: string;
          remotePath?: string;
          size_bytes?: number;
          sizeBytes?: number;
          is_dir?: boolean;
          isDir?: boolean;
        }>;
      }>("inspect_remote_active_drag", {
        hostId: hostId ?? null,
        targetId: targetId ?? null,
      });
      const files = Array.isArray(raw?.files)
        ? raw.files
            .map((f) => ({
              name: String(f.name ?? ""),
              remotePath: String(f.remotePath ?? f.remote_path ?? ""),
              sizeBytes: Number(f.sizeBytes ?? f.size_bytes ?? 0) || 0,
              isDir: Boolean(f.isDir ?? f.is_dir),
            }))
            .filter((f) => Boolean(f.remotePath))
        : [];
      return {
        active: Boolean(raw?.active) && files.length > 0,
        files,
        seq: Number(raw?.seq ?? 0) || 0,
      };
    } catch {
      return { active: false, files: [], seq: 0 };
    }
  },

  async pullRemoteDragFilesToLocal(
    targetId: string | undefined,
    remotePaths: string[],
    localDir?: string,
    hostId?: string | null
  ): Promise<RemoteClipboardSyncedFiles> {
    if (!hasNativeRuntime() || remotePaths.length === 0) {
      return { stagedPaths: [], totalBytes: 0, seq: 0 };
    }
    try {
      const raw = await invoke<{
        staged_paths?: string[];
        stagedPaths?: string[];
        total_bytes?: number;
        totalBytes?: number;
        seq?: number;
      }>("pull_remote_drag_files_to_local", {
        hostId: hostId ?? null,
        targetId: targetId ?? null,
        remotePaths,
        localDir: localDir ?? null,
      });
      const stagedPaths = Array.isArray(raw?.stagedPaths)
        ? raw.stagedPaths
        : Array.isArray(raw?.staged_paths)
        ? raw.staged_paths
        : [];
      return {
        stagedPaths,
        totalBytes: Number(raw?.totalBytes ?? raw?.total_bytes ?? 0) || 0,
        seq: Number(raw?.seq ?? 0) || 0,
      };
    } catch (err) {
      const msg = String(err ?? "");
      if (msg.includes("not found") || msg.includes("unknown")) {
        return remoteApi.syncRemoteClipboardFilesToLocal(targetId, remotePaths, hostId);
      }
      throw err;
    }
  },

  async startNativeFileDrag(localPaths: string[]): Promise<boolean> {
    if (!hasNativeRuntime() || localPaths.length === 0) {
      return false;
    }
    try {
      return Boolean(await invoke<boolean>("start_native_file_drag", { localPaths }));
    } catch {
      return false;
    }
  },

  async revealLocalPathInFolder(localPath: string): Promise<void> {
    if (!hasNativeRuntime() || !localPath.trim()) {
      return;
    }
    try {
      await invoke("reveal_local_path_in_folder", { localPath: localPath.trim() });
    } catch {
      // ignore on unsupported shells
    }
  },

  listPortMappingRules(deviceId?: string | null): Promise<PortMappingRuleRuntimeView[]> {
    return invoke<PortMappingRuleRuntimeView[]>("list_port_mapping_rules", {
      deviceId: deviceId ?? null,
    });
  },

  upsertPortMappingRule(input: PortMappingUpsertInput): Promise<PortMappingRuleRuntimeView> {
    return invoke<PortMappingRuleRuntimeView>("upsert_port_mapping_rule", { input });
  },

  deletePortMappingRule(ruleId: string): Promise<void> {
    return invoke<void>("delete_port_mapping_rule", { ruleId });
  },

  togglePortMappingRule(
    ruleId: string,
    enabled: boolean
  ): Promise<PortMappingRuleRuntimeView> {
    return invoke<PortMappingRuleRuntimeView>("toggle_port_mapping_rule", {
      ruleId,
      enabled,
    });
  },

  reorderPortMappingRules(
    deviceId: string,
    ruleIds: string[]
  ): Promise<PortMappingRuleRuntimeView[]> {
    return invoke<PortMappingRuleRuntimeView[]>("reorder_port_mapping_rules", {
      deviceId,
      ruleIds,
    });
  },

  probePortMappingTarget(params: {
    hostId: string;
    targetId?: string | null;
    remoteHost: string;
    remotePort: number;
  }): Promise<PortMappingProbeResult> {
    return invoke<PortMappingProbeResult>("probe_port_mapping_target", {
      hostId: params.hostId,
      targetId: params.targetId ?? null,
      remoteHost: params.remoteHost,
      remotePort: params.remotePort,
    });
  },

  pickFreeLocalPort(
    bindIp?: string | null,
    preferredPort?: number | null
  ): Promise<number> {
    return invoke<number>("pick_free_local_port", {
      bindIp: bindIp ?? null,
      preferredPort: preferredPort ?? null,
    });
  },

  reconcileHostPortMappings(hostId: string): Promise<PortMappingRuleRuntimeView[]> {
    return invoke<PortMappingRuleRuntimeView[]>("reconcile_host_port_mappings", { hostId });
  },

  mergePortMappingRulesFromCloud(
    snapshot: PortMappingSyncSnapshot
  ): Promise<{ snapshot: PortMappingSyncSnapshot; changedLocal: boolean }> {
    return invoke<{ snapshot: PortMappingSyncSnapshot; changedLocal: boolean }>(
      "merge_port_mapping_rules_from_cloud",
      { snapshot }
    );
  },

  exportPortMappingSyncSnapshot(): Promise<PortMappingSyncSnapshot> {
    return invoke<PortMappingSyncSnapshot>("export_port_mapping_sync_snapshot");
  },

  listEphemeralTunnels(hostId?: string | null): Promise<EphemeralTunnelInfo[]> {
    return invoke<EphemeralTunnelInfo[]>("list_ephemeral_tunnels", {
      hostId: hostId ?? null,
    });
  },

  closeEphemeralTunnel(hostId: string, tunnelId: string): Promise<number> {
    return invoke<number>("close_ephemeral_tunnel", { hostId, tunnelId });
  },

  setAgentPortMappingOptions(opts: {
    allowPortMapping?: boolean;
    portMappingScope?: string;
  }): Promise<AgentHostStatusView> {
    return invoke<AgentHostStatusView>("set_agent_port_mapping_options", {
      allowPortMapping: opts.allowPortMapping ?? null,
      portMappingScope: opts.portMappingScope ?? null,
    });
  },
};

export const setRemoteHostCursorHidden = remoteApi.setRemoteHostCursorHidden;
export const setMobileScreenOrientation = remoteApi.setMobileScreenOrientation;
export const setMobileImmersiveSystemBars = remoteApi.setMobileImmersiveSystemBars;
export const expandLocalDropPaths = remoteApi.expandLocalDropPaths;
export const readLocalClipboardBundle = remoteApi.readLocalClipboardBundle;
export const writeLocalClipboardFiles = remoteApi.writeLocalClipboardFiles;
export const getRemoteClipboardBundle = remoteApi.getRemoteClipboardBundle;
export const stageRemoteClipboardFiles = remoteApi.stageRemoteClipboardFiles;
export const syncRemoteClipboardFilesToLocal = remoteApi.syncRemoteClipboardFilesToLocal;

export function isIosClient(): boolean {
  if (typeof navigator === "undefined") return false;
  const ua = navigator.userAgent || "";
  return /iphone|ipad|ipod/i.test(ua) || (/macintosh/i.test(ua) && navigator.maxTouchPoints > 1);
}

export function isIpadClient(): boolean {
  return (
    typeof navigator !== "undefined" &&
    (/ipad/i.test(navigator.userAgent || "") ||
      (/macintosh/i.test(navigator.userAgent || "") && navigator.maxTouchPoints > 1))
  );
}

export async function copyTextSafe(text: string): Promise<boolean> {
  if (!text) return false;
  if (hasNativeRuntime()) {
    try {
      await remoteApi.writeLocalClipboardText(text);
      return true;
    } catch {
      // fall through to browser clipboard fallback
    }
  }
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // fall back to native command
  }
  try {
    await remoteApi.writeLocalClipboardText(text);
    return true;
  } catch {
    return false;
  }
}

export async function pasteTextSafe(): Promise<string> {
  if (hasNativeRuntime()) {
    try {
      const nativeTxt = await remoteApi.readLocalClipboardText();
      if (nativeTxt) return nativeTxt;
    } catch {
      // fall through
    }
  }
  try {
    if (navigator.clipboard?.readText) {
      const txt = await navigator.clipboard.readText();
      if (txt) return txt;
    }
  } catch {
    // fall back to native command
  }
  try {
    return await remoteApi.readLocalClipboardText();
  } catch {
    return "";
  }
}

export function getHotUiBootDescriptor(): Promise<import("../types/remote").HotUiBootDescriptor> {
  return invoke<import("../types/remote").HotUiBootDescriptor>("get_hot_ui_boot_descriptor");
}

export function confirmHotUiHealthy(version: string): Promise<void> {
  return invoke<void>("confirm_hot_ui_healthy", { version });
}

export function reportHotUiBootFailure(version: string, reason: string): Promise<void> {
  return invoke<void>("report_hot_ui_boot_failure", { version, reason });
}

export function confirmAppBootHealthy(): Promise<void> {
  return invoke<void>("confirm_app_boot_healthy");
}

export function getOtaRollbackStatus(): Promise<import("../types/remote").OtaRollbackStatusView> {
  return invoke<import("../types/remote").OtaRollbackStatusView>("get_ota_rollback_status");
}

export function rollbackLastHotUpdate(
  feedback?: import("../types/remote").RollbackFeedbackInput | null
): Promise<string> {
  return invoke<string>("rollback_last_hot_update", {
    feedback: feedback ?? null,
  });
}

export function flushPendingRollbackFeedback(): Promise<
  import("../types/remote").CloudFeedbackSubmitResponse | null
> {
  return invoke<import("../types/remote").CloudFeedbackSubmitResponse | null>(
    "flush_pending_rollback_feedback"
  );
}

export function submitAutoRollbackFeedback(
  input: import("../types/remote").RollbackFeedbackInput
): Promise<import("../types/remote").CloudFeedbackSubmitResponse> {
  return invoke<import("../types/remote").CloudFeedbackSubmitResponse>(
    "submit_auto_rollback_feedback",
    { input }
  );
}

export function dismissAutoRollbackNotice(): Promise<void> {
  return invoke<void>("dismiss_auto_rollback_notice");
}

export function persistRollbackFeedbackTicketReceipt(
  resp: import("../types/remote").CloudFeedbackSubmitResponse | null | undefined
): void {
  if (!resp || !resp.feedback_id || !resp.lookup_token || typeof window === "undefined") return;
  try {
    const key = "kuku_remote_feedback_tickets_v1";
    const raw = window.localStorage.getItem(key);
    const list: Array<{ feedback_id: string; lookup_token: string }> = raw ? JSON.parse(raw) : [];
    const next = [
      { feedback_id: resp.feedback_id, lookup_token: resp.lookup_token },
      ...(Array.isArray(list) ? list.filter((t) => t?.feedback_id !== resp.feedback_id) : []),
    ].slice(0, 60);
    window.localStorage.setItem(key, JSON.stringify(next));
  } catch {
    // ignore storage errors
  }
}

export function triggerHapticSafe(kind: "light" | "medium" | "rigid" = "light"): void {
  if (typeof window !== "undefined" && typeof window.__KUKU_OHOS__?.vibrate === "function") {
    try {
      window.__KUKU_OHOS__.vibrate(kind);
    } catch {
      // ignore ArkWeb proxy error
    }
    return;
  }
  if (
    typeof window !== "undefined" &&
    typeof window.__KUKU_ANDROID_UI__?.performHaptic === "function"
  ) {
    try {
      window.__KUKU_ANDROID_UI__.performHaptic(kind);
    } catch {
      // ignore Android JS interface error
    }
    return;
  }
  if (isIosClient()) {
    void remoteApi.triggerMobileHaptic(kind).catch(() => {});
    return;
  }
  const ms = kind === "rigid" ? 12 : kind === "medium" ? 9 : 6;
  try {
    navigator.vibrate?.(ms);
  } catch {
    // ignore WebView user-activation / permission errors
  }
}

/**
 * Registers (or clears) the active Virtual Mouse bounding box (in CSS/dp coordinates)
 * with Android 10+ `ViewCompat.setSystemGestureExclusionRects` so dragging near screen
 * edges does not trigger the OS back-swipe gesture. Safe no-op on non-Android platforms.
 */
export function setMobileGestureExclusionRect(
  rect: { left: number; top: number; width: number; height: number } | null
): void {
  if (typeof window === "undefined" || !window.__KUKU_ANDROID_UI__) return;
  try {
    if (
      rect &&
      rect.width > 0 &&
      rect.height > 0 &&
      Number.isFinite(rect.left) &&
      Number.isFinite(rect.top)
    ) {
      window.__KUKU_ANDROID_UI__.setGestureExclusionRect?.(
        Math.round(rect.left),
        Math.round(rect.top),
        Math.round(rect.width),
        Math.round(rect.height)
      );
    } else {
      window.__KUKU_ANDROID_UI__.clearGestureExclusionRect?.();
    }
  } catch {
    // Never throw on any WebView implementation.
  }
}

/**
 * Safely calls `Element.setPointerCapture`, ignoring WebKit/Safari 14 `NotFoundError` /
 * `InvalidStateError` exceptions so pointer dispatch is never aborted mid-gesture.
 */
export function capturePointerSafe(el: Element | null | undefined, pointerId: number): void {
  if (!el || typeof el.setPointerCapture !== "function") return;
  try {
    el.setPointerCapture(pointerId);
  } catch {
    // WebKit (notably iOS 14 WKWebView) throws NotFoundError/InvalidStateError on synthetic
    // or non-active pointers; ignore so gesture handling continues normally.
  }
}
