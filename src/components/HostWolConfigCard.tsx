import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Copy,
  LoaderCircle,
  Power,
  RefreshCw,
  Save,
  ShieldCheck,
  Wrench,
  XCircle,
} from "lucide-react";
import { copyTextSafe, remoteApi } from "../api/remote";
import type {
  AgentHostStatusView,
  LocalWolAdapterInfo,
  LocalWolCheckItem,
  LocalWolOsSetupResult,
  LocalWolReadinessReport,
  LocalWolVerifyResult,
} from "../types/remote";
import { localizeRemoteError } from "../utils/errorLocalizer";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";

export interface HostWolConfigCardProps {
  agentHostStatus: AgentHostStatusView;
  onRefreshAgentStatus: () => void;
  onShowToast?: (msg: string) => void;
  t: (key: string, params?: Record<string, string | number>) => string;
}

function normalizeBroadcastInput(raw: string): string[] {
  return raw
    .split(/[\s,;]+/)
    .map((s) => s.trim())
    .filter(Boolean);
}

function sameStringSet(a: string[], b: string[]): boolean {
  if (a.length !== b.length) return false;
  const setA = new Set(a.map((s) => s.toUpperCase()));
  return b.every((s) => setA.has(s.toUpperCase()));
}

function localizeCheckTitle(
  chk: LocalWolCheckItem,
  t: (key: string, params?: Record<string, string | number>) => string
): string {
  const key = `hostWol.checkTitle_${chk.key}_${chk.status}`;
  const localized = t(key);
  return localized && localized !== key ? localized : chk.title;
}

function localizeCheckHint(
  chk: LocalWolCheckItem,
  t: (key: string, params?: Record<string, string | number>) => string
): string | null {
  if (!chk.fix_hint) return null;
  const key = `hostWol.checkHint_${chk.key}`;
  const localized = t(key);
  return localized && localized !== key ? localized : chk.fix_hint;
}

export function HostWolConfigCard({
  agentHostStatus,
  onRefreshAgentStatus,
  onShowToast,
  t,
}: HostWolConfigCardProps) {
  const [readiness, setReadiness] = useState<LocalWolReadinessReport | null>(null);
  const [loading, setLoading] = useState(false);
  const [setupBusy, setSetupBusy] = useState(false);
  const [verifyBusy, setVerifyBusy] = useState(false);
  const [savingBusy, setSavingBusy] = useState(false);

  const [selectedMacs, setSelectedMacs] = useState<string[]>(
    () => agentHostStatus.wol_selected_macs ?? []
  );
  const [customBroadcastText, setCustomBroadcastText] = useState(() =>
    (agentHostStatus.wol_broadcast_addrs ?? []).join(", ")
  );
  const [biosConfirmed, setBiosConfirmed] = useState(() =>
    Boolean(agentHostStatus.wol_bios_confirmed)
  );
  const [setupResult, setSetupResult] = useState<LocalWolOsSetupResult | null>(null);
  const [verifyResult, setVerifyResult] = useState<LocalWolVerifyResult | null>(null);
  const [expanded, setExpanded] = useState(false);

  const wolEnabled = Boolean(agentHostStatus.wol_enabled);
  const syncedMacsKey = (agentHostStatus.wol_selected_macs ?? []).join(",");
  const syncedBcastKey = (agentHostStatus.wol_broadcast_addrs ?? []).join(",");
  const syncedSig = `${wolEnabled ? 1 : 0}|${syncedMacsKey}|${syncedBcastKey}|${agentHostStatus.wol_bios_confirmed ? 1 : 0}`;
  const lastSyncedSigRef = useRef<string>(syncedSig);

  useEffect(() => {
    if (lastSyncedSigRef.current === syncedSig) return;
    lastSyncedSigRef.current = syncedSig;
    setSelectedMacs(agentHostStatus.wol_selected_macs ?? []);
    setCustomBroadcastText((agentHostStatus.wol_broadcast_addrs ?? []).join(", "));
    setBiosConfirmed(Boolean(agentHostStatus.wol_bios_confirmed));
  }, [
    syncedSig,
    agentHostStatus.wol_selected_macs,
    agentHostStatus.wol_broadcast_addrs,
    agentHostStatus.wol_bios_confirmed,
  ]);

  const runInspect = useCallback(
    async (macsOverride?: string[] | null) => {
      setLoading(true);
      try {
        const rep = await remoteApi.inspectLocalWolReadiness(macsOverride ?? null);
        setReadiness(rep);
        if (macsOverride === undefined) {
          const saved = agentHostStatus.wol_selected_macs ?? [];
          if (saved.length > 0) {
            setSelectedMacs(saved);
          } else if (rep.recommended_macs.length > 0) {
            setSelectedMacs([rep.recommended_macs[0]]);
          }
        }
      } catch (err) {
        onShowToast?.(localizeRemoteError(err, t));
      } finally {
        setLoading(false);
      }
    },
    [agentHostStatus.wol_selected_macs, onShowToast, t]
  );

  useEffect(() => {
    void runInspect(undefined);
    // Initial mount inspection only; subsequent refreshes are explicit or driven by selection changes
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const selectedAdapters: LocalWolAdapterInfo[] = useMemo(() => {
    if (!readiness) return [];
    return readiness.adapters.filter((a) => selectedMacs.includes(a.mac));
  }, [readiness, selectedMacs]);

  const mergedBroadcastAddrs: string[] = useMemo(() => {
    const out = new Set<string>(normalizeBroadcastInput(customBroadcastText));
    for (const ad of selectedAdapters) {
      if (ad.broadcast_addr) out.add(ad.broadcast_addr);
    }
    return Array.from(out);
  }, [customBroadcastText, selectedAdapters]);

  const hasVerifiedCurrentMacs = useMemo(() => {
    if (verifyResult?.ok && sameStringSet(verifyResult.verified_macs, selectedMacs)) {
      return true;
    }
    return Boolean(
      agentHostStatus.wol_verified_at_ms &&
        agentHostStatus.wol_verified_os_ready &&
        selectedMacs.length > 0 &&
        sameStringSet(agentHostStatus.wol_verified_macs ?? [], selectedMacs)
    );
  }, [
    agentHostStatus.wol_verified_at_ms,
    agentHostStatus.wol_verified_macs,
    agentHostStatus.wol_verified_os_ready,
    selectedMacs,
    verifyResult,
  ]);

  const osReady = Boolean(readiness?.supported && readiness?.os_ready);
  const canEnable =
    selectedMacs.length > 0 && osReady && hasVerifiedCurrentMacs && biosConfirmed;

  const toggleAdapterMac = async (mac: string) => {
    if (savingBusy || verifyBusy) return;
    const exists = selectedMacs.includes(mac);
    const next = exists
      ? selectedMacs.filter((m) => m !== mac)
      : [...selectedMacs, mac];
    setSelectedMacs(next);
    setVerifyResult(null);
    await runInspect(next);
    if (wolEnabled) {
      try {
        await remoteApi.setAgentWolConfig({
          enabled: false,
          selectedMacs: next,
          broadcastAddrs: mergedBroadcastAddrs,
          biosConfirmed,
        });
        onRefreshAgentStatus();
        onShowToast?.(t("hostWol.macChangedDisabledToast"));
      } catch (err) {
        onShowToast?.(localizeRemoteError(err, t));
      }
    }
  };

  const handleAutoOsSetup = async () => {
    if (!readiness || setupBusy) return;
    const targetIds =
      selectedAdapters.length > 0
        ? selectedAdapters.map((a) => a.id)
        : readiness.adapters.slice(0, 1).map((a) => a.id);
    setSetupBusy(true);
    setSetupResult(null);
    try {
      const res = await remoteApi.applyLocalWolOsSetup({
        adapterIds: targetIds,
        disableFastStartup: true,
      });
      setSetupResult(res);
      setReadiness(res.readiness);
      if (res.applied) {
        onShowToast?.(t("hostWol.osSetupAppliedToast"));
      }
    } catch (err) {
      onShowToast?.(localizeRemoteError(err, t));
    } finally {
      setSetupBusy(false);
    }
  };

  const handleVerifyAvailability = async () => {
    if (verifyBusy || selectedMacs.length === 0) return;
    setVerifyBusy(true);
    try {
      const res = await remoteApi.verifyLocalWolAvailability({
        selectedMacs,
        broadcastAddrs: mergedBroadcastAddrs,
      });
      setVerifyResult(res);
      setReadiness(res.readiness);
      onRefreshAgentStatus();
      if (res.ok) {
        onShowToast?.(
          t("hostWol.verifySuccessToast", {
            packets: res.packets_sent,
            peers: res.online_lan_peer_count,
          })
        );
      } else {
        onShowToast?.(res.failure_reason || t("hostWol.verifyFailedGeneric"));
      }
    } catch (err) {
      onShowToast?.(localizeRemoteError(err, t));
    } finally {
      setVerifyBusy(false);
    }
  };

  const handleToggleEnabled = async (nextEnabled: boolean) => {
    if (savingBusy) return;
    if (nextEnabled && !canEnable) {
      onShowToast?.(t("hostWol.preconditionsIncompleteHint"));
      return;
    }
    setSavingBusy(true);
    try {
      await remoteApi.setAgentWolConfig({
        enabled: nextEnabled,
        selectedMacs,
        broadcastAddrs: mergedBroadcastAddrs,
        biosConfirmed,
      });
      onRefreshAgentStatus();
      onShowToast?.(
        nextEnabled ? t("hostWol.enabledToast") : t("hostWol.disabledToast")
      );
    } catch (err) {
      onShowToast?.(localizeRemoteError(err, t));
    } finally {
      setSavingBusy(false);
    }
  };

  const broadcastDirty =
    wolEnabled &&
    !sameStringSet(mergedBroadcastAddrs, agentHostStatus.wol_broadcast_addrs ?? []);

  const handleSaveBroadcastOnly = async () => {
    if (savingBusy || !wolEnabled) return;
    setSavingBusy(true);
    try {
      await remoteApi.setAgentWolConfig({
        enabled: true,
        selectedMacs,
        broadcastAddrs: mergedBroadcastAddrs,
        biosConfirmed,
      });
      onRefreshAgentStatus();
      onShowToast?.(t("hostWol.broadcastSavedToast"));
    } catch (err) {
      onShowToast?.(localizeRemoteError(err, t));
    } finally {
      setSavingBusy(false);
    }
  };

  const handleBiosConfirmChange = async (checked: boolean) => {
    setBiosConfirmed(checked);
    if (!checked && wolEnabled) {
      setSavingBusy(true);
      try {
        await remoteApi.setAgentWolConfig({
          enabled: false,
          selectedMacs,
          broadcastAddrs: mergedBroadcastAddrs,
          biosConfirmed: false,
        });
        onRefreshAgentStatus();
        onShowToast?.(t("hostWol.disabledToast"));
      } catch (err) {
        onShowToast?.(localizeRemoteError(err, t));
      } finally {
        setSavingBusy(false);
      }
    }
  };

  const missingSteps: string[] = [];
  if (selectedMacs.length === 0) missingSteps.push(t("hostWol.stepSelectNic"));
  if (!osReady) missingSteps.push(t("hostWol.stepOsCheck"));
  if (!hasVerifiedCurrentMacs) missingSteps.push(t("hostWol.stepVerify"));
  if (!biosConfirmed) missingSteps.push(t("hostWol.stepBios"));

  return (
    <div
      style={{
        borderTop: "1px solid var(--border-subtle)",
        paddingTop: 10,
        display: "flex",
        flexDirection: "column",
        gap: 10,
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
        <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
          <Power className="size-4 text-primary" aria-hidden="true" />
          <span style={{ fontSize: 12.5, fontWeight: 700, color: "var(--text-primary)" }}>
            {t("hostWol.sectionTitle")}
          </span>
          <Badge variant={wolEnabled ? "default" : "secondary"} className="text-[10.5px]">
            {wolEnabled ? t("hostWol.statusEnabledBadge") : t("hostWol.statusHiddenBadge")}
          </Badge>
        </div>
        <div className="flex items-center gap-2">
          {expanded && (
            <Button
              type="button"
              variant="outline"
              size="sm"
              className="h-7 px-2.5 text-xs"
              disabled={loading || verifyBusy || setupBusy}
              onClick={() => void runInspect(selectedMacs)}
            >
              {loading ? (
                <LoaderCircle className="size-3.5 animate-spin" aria-hidden="true" />
              ) : (
                <RefreshCw className="size-3.5" aria-hidden="true" />
              )}
              <span>{t("hostWol.recheckBtn")}</span>
            </Button>
          )}
          <Button
            type="button"
            variant="outline"
            size="sm"
            className="h-7 px-2.5 text-xs"
            onClick={() => setExpanded((prev) => !prev)}
          >
            {expanded ? (
              <ChevronDown className="size-3.5" aria-hidden="true" />
            ) : (
              <ChevronRight className="size-3.5" aria-hidden="true" />
            )}
            <span>{expanded ? t("hostWol.collapseBtn") : t("hostWol.expandConfigureBtn")}</span>
          </Button>
        </div>
      </div>

      {!expanded ? (
        <div className="flex items-center justify-between gap-2 rounded-md border bg-muted/25 px-3 py-2">
          <button
            type="button"
            className="min-w-0 flex-1 text-left text-xs text-muted-foreground hover:text-foreground"
            onClick={() => setExpanded(true)}
          >
            {wolEnabled
              ? t("hostWol.quickStatusConfigured", { count: selectedMacs.length })
              : canEnable
                ? t("hostWol.quickStatusDisabledReady")
                : t("hostWol.quickStatusUnconfigured")}
          </button>
          {(wolEnabled || canEnable) && (
            <Switch
              checked={wolEnabled}
              disabled={savingBusy || (!wolEnabled && !canEnable)}
              onCheckedChange={(checked) => void handleToggleEnabled(checked)}
            />
          )}
        </div>
      ) : (
        <>
          <p style={{ margin: 0, fontSize: 11.5, color: "var(--text-muted)", lineHeight: 1.5 }}>
            {t("hostWol.sectionDesc")}
          </p>

          {readiness && !readiness.supported ? (
        <Alert>
          <AlertTriangle className="size-4" aria-hidden="true" />
          <AlertDescription className="text-xs">
            {t("hostWol.unsupportedOsDesc")}
          </AlertDescription>
        </Alert>
      ) : (
        <>
          {/* Step 1: Select physical NIC(s) */}
          <div className="grid gap-1.5 rounded-lg border p-3">
            <div className="text-xs font-semibold text-foreground">
              1. {t("hostWol.stepSelectNic")}
            </div>
            {loading && !readiness ? (
              <div className="text-xs text-muted-foreground">{t("hostWol.detectingNics")}</div>
            ) : !readiness || readiness.adapters.length === 0 ? (
              <div className="text-xs text-destructive">{t("hostWol.noPhysicalNic")}</div>
            ) : (
              <div className="grid gap-1.5">
                {readiness.adapters.map((ad) => {
                  const checked = selectedMacs.includes(ad.mac);
                  return (
                    <label
                      key={ad.mac}
                      className="flex cursor-pointer items-center justify-between gap-2 rounded-md border bg-muted/30 px-2.5 py-2 text-xs hover:bg-muted/50"
                    >
                      <div className="flex min-w-0 items-center gap-2">
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={() => void toggleAdapterMac(ad.mac)}
                          className="size-3.5 accent-primary"
                        />
                        <div className="min-w-0">
                          <div className="flex flex-wrap items-center gap-1.5 font-medium text-foreground">
                            <span className="truncate">{ad.display_name}</span>
                            <Badge variant="outline" className="px-1.5 py-0 text-[10px]">
                              {ad.is_wireless ? t("hostWol.nicWifiTag") : t("hostWol.nicWiredTag")}
                            </Badge>
                            {!ad.is_up && (
                              <Badge variant="secondary" className="px-1.5 py-0 text-[10px]">
                                {t("hostWol.nicDownTag")}
                              </Badge>
                            )}
                          </div>
                          <div className="mt-0.5 flex flex-wrap items-center gap-2 font-mono text-[11px] text-muted-foreground">
                            <span>{ad.mac}</span>
                            {ad.ipv4 && <span>· {ad.ipv4}</span>}
                            {ad.broadcast_addr && <span>· Bcast {ad.broadcast_addr}</span>}
                          </div>
                        </div>
                      </div>
                      <Badge
                        variant={
                          ad.os_wol_enabled === true
                            ? "secondary"
                            : ad.os_wol_enabled === false
                              ? "destructive"
                              : "outline"
                        }
                        className="shrink-0 text-[10px]"
                      >
                        {ad.os_wol_enabled === true
                          ? t("hostWol.nicOsOn")
                          : ad.os_wol_enabled === false
                            ? t("hostWol.nicOsOff")
                            : t("hostWol.nicOsUnknown")}
                      </Badge>
                    </label>
                  );
                })}
              </div>
            )}
            <div className="mt-1 grid gap-1">
              <Label htmlFor="ku-host-wol-bcast" className="text-[11px] text-muted-foreground">
                {t("hostWol.customBroadcastLabel")}
              </Label>
              <div className="flex items-center gap-1.5">
                <Input
                  id="ku-host-wol-bcast"
                  value={customBroadcastText}
                  onChange={(e) => setCustomBroadcastText(e.target.value)}
                  placeholder="192.168.1.255"
                  className="h-7 flex-1 font-mono text-xs"
                />
                {broadcastDirty && (
                  <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    className="h-7 shrink-0 px-2.5 text-xs"
                    disabled={savingBusy}
                    onClick={() => void handleSaveBroadcastOnly()}
                  >
                    <Save className="size-3.5" aria-hidden="true" />
                    <span>{t("hostWol.saveBroadcastBtn")}</span>
                  </Button>
                )}
              </div>
            </div>
          </div>

          {/* Step 2: OS & NIC Readiness Checks */}
          <div className="grid gap-2 rounded-lg border p-3">
            <div className="flex items-center justify-between gap-2 flex-wrap">
              <span className="text-xs font-semibold text-foreground">
                2. {t("hostWol.stepOsCheck")}
              </span>
              {readiness?.can_auto_configure_os && !osReady && (
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  className="h-7 px-2.5 text-xs"
                  disabled={setupBusy || selectedMacs.length === 0}
                  onClick={() => void handleAutoOsSetup()}
                >
                  {setupBusy ? (
                    <LoaderCircle className="size-3.5 animate-spin" aria-hidden="true" />
                  ) : (
                    <Wrench className="size-3.5" aria-hidden="true" />
                  )}
                  <span>
                    {readiness.platform === "macos"
                      ? t("hostWol.openMacEnergyBtn")
                      : t("hostWol.autoConfigureOsBtn")}
                  </span>
                </Button>
              )}
            </div>

            {readiness && readiness.checks.length > 0 && (
              <div className="grid gap-1.5">
                {readiness.checks.map((chk) => (
                  <div
                    key={chk.key}
                    className="flex items-start gap-2 rounded-md bg-muted/35 px-2.5 py-2 text-xs"
                  >
                    {chk.status === "pass" ? (
                      <CheckCircle2 className="mt-0.5 size-3.5 shrink-0 text-emerald-500" aria-hidden="true" />
                    ) : chk.status === "warn" ? (
                      <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-amber-500" aria-hidden="true" />
                    ) : (
                      <XCircle className="mt-0.5 size-3.5 shrink-0 text-destructive" aria-hidden="true" />
                    )}
                    <div className="min-w-0 flex-1">
                      <div className="font-medium text-foreground">
                        {localizeCheckTitle(chk, t)}
                      </div>
                      <div className="text-[11px] text-muted-foreground break-words">{chk.detail}</div>
                      {localizeCheckHint(chk, t) && (
                        <div className="mt-0.5 text-[11px] text-amber-600 dark:text-amber-400 break-words">
                          {localizeCheckHint(chk, t)}
                        </div>
                      )}
                    </div>
                  </div>
                ))}
              </div>
            )}

            {setupResult && !setupResult.applied && (
              <Alert variant={setupResult.requires_elevation ? "default" : "destructive"}>
                <AlertDescription className="grid gap-1.5 text-xs">
                  <span>{setupResult.message}</span>
                  {setupResult.manual_commands.length > 0 && (
                    <div className="flex items-center justify-between gap-2 rounded bg-muted px-2 py-1 font-mono text-[11px]">
                      <span className="truncate">{setupResult.manual_commands.join(" ; ")}</span>
                      <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        className="h-6 shrink-0 px-1.5 text-[11px]"
                        onClick={() => {
                          void copyTextSafe(setupResult.manual_commands.join("\n")).then((ok) => {
                            if (ok) onShowToast?.(t("hostWol.copiedCmdToast"));
                          });
                        }}
                      >
                        <Copy className="size-3" aria-hidden="true" />
                      </Button>
                    </div>
                  )}
                </AlertDescription>
              </Alert>
            )}
          </div>

          {/* Step 3: Live Magic Packet Availability Verification */}
          <div className="grid gap-2 rounded-lg border p-3">
            <div className="flex items-center justify-between gap-2 flex-wrap">
              <div className="min-w-0">
                <div className="text-xs font-semibold text-foreground">
                  3. {t("hostWol.stepVerify")}
                </div>
                <div className="text-[11px] text-muted-foreground">
                  {t("hostWol.stepVerifyDesc")}
                </div>
              </div>
              <Button
                type="button"
                size="sm"
                variant={hasVerifiedCurrentMacs ? "outline" : "default"}
                className="h-7 shrink-0 px-2.5 text-xs"
                disabled={verifyBusy || selectedMacs.length === 0 || !osReady}
                onClick={() => void handleVerifyAvailability()}
              >
                {verifyBusy ? (
                  <LoaderCircle className="size-3.5 animate-spin" aria-hidden="true" />
                ) : (
                  <ShieldCheck className="size-3.5" aria-hidden="true" />
                )}
                <span>
                  {verifyBusy ? t("hostWol.verifyingBtn") : t("hostWol.verifyBtn")}
                </span>
              </Button>
            </div>

            {hasVerifiedCurrentMacs ? (
              <div className="flex items-center gap-2 rounded-md bg-emerald-500/10 px-2.5 py-1.5 text-xs text-emerald-700 dark:text-emerald-300">
                <CheckCircle2 className="size-3.5 shrink-0" aria-hidden="true" />
                <span>
                  {verifyResult?.ok
                    ? t("hostWol.verifyPassedSummary", {
                        packets: verifyResult.packets_sent,
                        peers: verifyResult.online_lan_peer_count,
                      })
                    : t("hostWol.verifyPassedPersisted")}
                </span>
              </div>
            ) : verifyResult && !verifyResult.ok ? (
              <div className="flex items-start gap-2 rounded-md bg-destructive/10 px-2.5 py-1.5 text-xs text-destructive">
                <XCircle className="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
                <span>{verifyResult.failure_reason || t("hostWol.verifyFailedGeneric")}</span>
              </div>
            ) : null}
          </div>

          {/* Step 4: BIOS/UEFI & Power Readiness Confirmation */}
          <label className="flex cursor-pointer items-start gap-2 rounded-lg border p-3 text-xs">
            <input
              type="checkbox"
              checked={biosConfirmed}
              onChange={(e) => void handleBiosConfirmChange(e.target.checked)}
              className="mt-0.5 size-3.5 shrink-0 accent-primary"
            />
            <div className="grid gap-0.5">
              <span className="font-semibold text-foreground">
                4. {t("hostWol.stepBios")}
              </span>
              <span className="text-[11px] leading-relaxed text-muted-foreground">
                {readiness?.platform === "macos"
                  ? t("hostWol.biosHintMacos")
                  : t("hostWol.biosHintDesktop")}
              </span>
            </div>
          </label>

          {/* Step 5: Master Enable Toggle (Locked until all checks pass) */}
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 10,
              padding: "10px 12px",
              borderRadius: 10,
              background: "var(--bg-elevated)",
              border: "1px solid var(--border-subtle)",
            }}
          >
            <div style={{ minWidth: 0 }}>
              <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                5. {t("hostWol.enableToggleTitle")}
              </div>
              <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                {canEnable || wolEnabled
                  ? t("hostWol.enableToggleReadyDesc")
                  : t("hostWol.enableToggleLockedDesc", {
                      missing: missingSteps.join(" · "),
                    })}
              </div>
            </div>
            <Switch
              checked={wolEnabled}
              disabled={savingBusy || (!wolEnabled && !canEnable)}
              onCheckedChange={(checked) => void handleToggleEnabled(checked)}
            />
          </div>
        </>
      )}
        </>
      )}
    </div>
  );
}
