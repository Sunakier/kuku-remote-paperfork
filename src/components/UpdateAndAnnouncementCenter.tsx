import { DecisionDialog } from "./DecisionDialog";
import { ManualRollbackDialog } from "./OtaRollbackFeedbackDialog";
import { Bell, Download, ExternalLink, RotateCcw } from "lucide-react";
import { getAnnouncementContent } from "../utils/announcement";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { useCallback, useEffect, useState } from "react";
import { getOtaRollbackStatus, listenHostEvent, remoteApi } from "../api/remote";
import type {
  AppUpdateCheckView,
  AppUpdateProgressEvent,
  ClientAnnouncementItem,
  OtaRollbackStatusView,
  PublicChangelogEntry,
} from "../types/remote";

const READ_IDS_STORAGE_KEY = "kuku_remote_read_announcements_v1";
const READ_SYNC_EVENT = "kuku-announcements-read-changed";

export function loadReadAnnouncementIds(): Set<string> {
  try {
    const raw = window.localStorage.getItem(READ_IDS_STORAGE_KEY);
    if (!raw) return new Set();
    const arr = JSON.parse(raw);
    if (!Array.isArray(arr)) return new Set();
    return new Set(arr.filter((v): v is string => typeof v === "string"));
  } catch {
    return new Set();
  }
}

export function markAnnouncementIdsRead(ids: string[]) {
  if (ids.length === 0) return;
  const cur = loadReadAnnouncementIds();
  for (const id of ids) {
    cur.add(id);
  }
  try {
    window.localStorage.setItem(READ_IDS_STORAGE_KEY, JSON.stringify(Array.from(cur).slice(-300)));
  } catch {
    // ignore storage errors
  }
  window.dispatchEvent(new CustomEvent(READ_SYNC_EVENT));
}

function normalizeVersionTag(v: string | undefined | null): string {
  return (v ?? "").trim().replace(/^v/i, "");
}

function formatBytesSize(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0.0 MB";
  if (bytes < 1024 * 1024) {
    return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  }
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function formatSpeedPerSec(bps: number): string {
  if (!Number.isFinite(bps) || bps <= 0) return "";
  if (bps >= 1024 * 1024) {
    return `${(bps / (1024 * 1024)).toFixed(2)} MB/s`;
  }
  return `${Math.max(1, Math.round(bps / 1024))} KB/s`;
}

export function useAppUpdateProgress(targetVersion?: string | null) {
  const [progress, setProgress] = useState<AppUpdateProgressEvent | null>(null);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void listenHostEvent<AppUpdateProgressEvent>("app-update-progress", (ev) => {
      if (cancelled || !ev.payload) return;
      const targetNorm = normalizeVersionTag(targetVersion);
      const evNorm = normalizeVersionTag(ev.payload.version);
      if (targetNorm && evNorm && targetNorm !== evNorm) return;
      setProgress(ev.payload);
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [targetVersion]);

  return [progress, setProgress] as const;
}

export function useResolvedTargetChangelog(updateInfo: AppUpdateCheckView | null) {
  const [fallbackEntry, setFallbackEntry] = useState<PublicChangelogEntry | null>(null);

  useEffect(() => {
    if (!updateInfo?.has_update) {
      setFallbackEntry(null);
      return;
    }
    if (updateInfo.target_changelog) {
      setFallbackEntry(null);
      return;
    }
    let cancelled = false;
    const targetNorm = normalizeVersionTag(updateInfo.latest_version);
    void remoteApi
      .fetchAppChangelogs()
      .then((list) => {
        if (cancelled || !Array.isArray(list)) return;
        const matched =
          list.find((item) => normalizeVersionTag(item.version) === targetNorm) ?? null;
        setFallbackEntry(matched);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [updateInfo?.has_update, updateInfo?.latest_version, updateInfo?.target_changelog]);

  return updateInfo?.target_changelog ?? fallbackEntry;
}

function UpdateReleaseNotesAndProgress({
  updateInfo,
  changelog,
  progress,
  installing,
  isZh,
  t,
}: {
  updateInfo: AppUpdateCheckView;
  changelog: PublicChangelogEntry | null;
  progress: AppUpdateProgressEvent | null;
  installing: boolean;
  isZh: boolean;
  t: (key: string, params?: Record<string, string | number>) => string;
}) {
  const notesTitle = changelog
    ? (isZh ? changelog.title_zh || changelog.title_en : changelog.title_en || changelog.title_zh)
    : "";
  const notesItems = changelog
    ? isZh
      ? changelog.items_zh && changelog.items_zh.length > 0
        ? changelog.items_zh
        : changelog.items_en
      : changelog.items_en && changelog.items_en.length > 0
      ? changelog.items_en
      : changelog.items_zh
    : [];

  const showProgress =
    installing ||
    (progress != null &&
      (progress.stage === "downloading" ||
        progress.stage === "verifying" ||
        progress.stage === "applying" ||
        progress.stage === "error"));

  const pct = progress
    ? Math.min(
        100,
        Math.max(
          0,
          Math.round(
            progress.percent > 0
              ? progress.percent
              : progress.total_bytes > 0
              ? (progress.downloaded_bytes / progress.total_bytes) * 100
              : progress.stage === "verifying"
              ? 96
              : progress.stage === "applying" || progress.stage === "done"
              ? 100
              : 0
          )
        )
      )
    : 0;

  const stageLabel = !progress
    ? t("proHome.updStageDownloading")
    : progress.stage === "verifying"
    ? t("proHome.updStageVerifying")
    : progress.stage === "applying"
    ? t("proHome.updStageApplying")
    : progress.stage === "done"
    ? t("proHome.updStageDone")
    : progress.stage === "error"
    ? progress.detail || t("proHome.updStageError")
    : t("proHome.updStageDownloading");

  const totalBytes = progress?.total_bytes || updateInfo.file_size_bytes || 0;
  const dlBytes = progress?.downloaded_bytes || 0;
  const speedStr = progress ? formatSpeedPerSec(progress.speed_bps) : "";

  return (
    <>
      {changelog && (notesTitle || (notesItems && notesItems.length > 0)) && (
        <div
          style={{
            padding: "10px 12px",
            borderRadius: 9,
            background: "var(--bg-elevated)",
            border: "1px solid var(--border-subtle)",
            display: "flex",
            flexDirection: "column",
            gap: 5,
            maxHeight: 180,
            overflowY: "auto",
          }}
        >
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
            <span style={{ fontSize: 12, fontWeight: 700, color: "var(--text-strong)" }}>
              {t("proHome.updReleaseNotesHeading")}
              {notesTitle ? ` · ${notesTitle}` : ""}
            </span>
            {changelog.date && (
              <span style={{ fontSize: 11, color: "var(--text-muted)", flexShrink: 0 }}>
                {changelog.date}
              </span>
            )}
          </div>
          {notesItems && notesItems.length > 0 && (
            <ul
              style={{
                margin: 0,
                paddingLeft: 18,
                fontSize: 12,
                color: "var(--text-secondary)",
                lineHeight: 1.55,
              }}
            >
              {notesItems.map((line, idx) => (
                <li key={idx}>{line}</li>
              ))}
            </ul>
          )}
        </div>
      )}

      {showProgress && (
        <div
          style={{
            padding: "10px 12px",
            borderRadius: 9,
            background: "var(--bg-elevated)",
            border: `1px solid ${
              progress?.stage === "error" ? "var(--danger-border)" : "var(--accent-border)"
            }`,
            display: "flex",
            flexDirection: "column",
            gap: 6,
          }}
        >
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 8,
              fontSize: 12,
            }}
          >
            <span
              style={{
                fontWeight: 600,
                color:
                  progress?.stage === "error" ? "var(--danger-text)" : "var(--text-strong)",
              }}
            >
              {stageLabel}
            </span>
            <span
              style={{
                fontWeight: 700,
                color: "var(--accent-text)",
                fontVariantNumeric: "tabular-nums",
                flexShrink: 0,
              }}
            >
              {pct}%
            </span>
          </div>

          <div
            role="progressbar"
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={pct}
            style={{
              width: "100%",
              height: 7,
              borderRadius: 999,
              background: "rgba(148, 163, 184, 0.2)",
              overflow: "hidden",
            }}
          >
            <div
              style={{
                width: `${Math.max(progress ? pct : 8, pct)}%`,
                height: "100%",
                borderRadius: 999,
                background:
                  progress?.stage === "error"
                    ? "#ef4444"
                    : "var(--accent-btn-grad)",
                transition: "width 0.16s ease",
              }}
            />
          </div>

          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 8,
              fontSize: 11,
              color: "var(--text-muted)",
              fontVariantNumeric: "tabular-nums",
            }}
          >
            <span>
              {totalBytes > 0
                ? `${formatBytesSize(dlBytes)} / ${formatBytesSize(totalBytes)}`
                : dlBytes > 0
                ? formatBytesSize(dlBytes)
                : ""}
            </span>
            <span style={{ display: "flex", alignItems: "center", gap: 8 }}>
              {speedStr && <span>{speedStr}</span>}
              {updateInfo.download_url &&
                updateInfo.update_mode !== "ui_hot" &&
                updateInfo.update_mode !== "core_silent" &&
                (progress?.stage === "error" || (installing && dlBytes === 0)) && (
                  <Button variant="outline" size="sm"
                    type="button"
                    className="kr-btn"
                    style={{ height: 22, minHeight: 22, padding: "0 8px", fontSize: 11 }}
                    onClick={() => void remoteApi.openExternalUrl(updateInfo.download_url)}
                  >
                    {t("proHome.updBrowserDownloadBtn")}
                  </Button>
                )}
            </span>
          </div>
        </div>
      )}
    </>
  );
}

let sharedAnnouncementsCache: ClientAnnouncementItem[] | null = null;
let sharedAnnouncementsFetchedAt = 0;
let sharedAnnouncementsInflight: Promise<ClientAnnouncementItem[]> | null = null;
const ANNOUNCEMENTS_SYNC_EVENT = "kuku-official-announcements-data";

async function fetchAnnouncementsShared(force = false): Promise<ClientAnnouncementItem[]> {
  const now = Date.now();
  if (!force && sharedAnnouncementsCache && now - sharedAnnouncementsFetchedAt < 30_000) {
    return sharedAnnouncementsCache;
  }
  if (!sharedAnnouncementsInflight) {
    sharedAnnouncementsInflight = remoteApi
      .fetchOfficialAnnouncements()
      .then((list) => {
        sharedAnnouncementsCache = list;
        sharedAnnouncementsFetchedAt = Date.now();
        if (typeof window !== "undefined") {
          window.dispatchEvent(new CustomEvent(ANNOUNCEMENTS_SYNC_EVENT));
        }
        return list;
      })
      .finally(() => {
        sharedAnnouncementsInflight = null;
      });
  }
  return sharedAnnouncementsInflight;
}

export function useOfficialAnnouncementsState(enabled = true) {
  const [items, setItems] = useState<ClientAnnouncementItem[]>(() => sharedAnnouncementsCache ?? []);
  const [readIds, setReadIds] = useState<Set<string>>(() => loadReadAnnouncementIds());
  const [loading, setLoading] = useState(false);
  const [failed, setFailed] = useState(false);

  const refresh = useCallback(async (force = true) => {
    setLoading(true);
    setFailed(false);
    try {
      const list = await fetchAnnouncementsShared(force);
      setItems(list);
    } catch {
      // Keep the old list visible but retry on the next open, even within its TTL.
      sharedAnnouncementsFetchedAt = 0;
      setFailed(true);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!enabled) return;
    void refresh(false);
    const onSync = () => setReadIds(loadReadAnnouncementIds());
    const onDataSync = () => {
      if (sharedAnnouncementsCache) setItems(sharedAnnouncementsCache);
    };
    window.addEventListener(READ_SYNC_EVENT, onSync);
    window.addEventListener(ANNOUNCEMENTS_SYNC_EVENT, onDataSync);
    window.addEventListener("storage", onSync);
    return () => {
      window.removeEventListener(READ_SYNC_EVENT, onSync);
      window.removeEventListener(ANNOUNCEMENTS_SYNC_EVENT, onDataSync);
      window.removeEventListener("storage", onSync);
    };
  }, [enabled, refresh]);

  const unreadCount = items.filter((a) => !readIds.has(a.id)).length;

  return {
    items,
    readIds,
    unreadCount,
    loading,
    failed,
    refresh,
    markRead: (id: string) => markAnnouncementIdsRead([id]),
    markAllRead: () => markAnnouncementIdsRead(items.map((a) => a.id)),
  };
}

async function checkSessionActiveForUiHot(hasActiveRemoteSession?: boolean): Promise<boolean> {
  if (hasActiveRemoteSession) return true;
  try {
    const hosts = await remoteApi.listConnectedHosts();
    return hosts.some((h) => h.connected);
  } catch {
    return false;
  }
}

function UiHotReadyReloadBanner({
  version,
  t,
  onLater,
  onReloadNow,
}: {
  version: string;
  t: (key: string, params?: Record<string, string | number>) => string;
  onLater: () => void;
  onReloadNow: () => void;
}) {
  return (
    <div
      style={{
        padding: "10px 12px",
        borderRadius: 9,
        background: "rgba(34, 197, 94, 0.12)",
        border: "1px solid rgba(34, 197, 94, 0.38)",
        display: "flex",
        alignItems: "center",
        justifyContent: "space-between",
        gap: 10,
        flexWrap: "wrap",
      }}
    >
      <div style={{ display: "flex", flexDirection: "column", gap: 2, minWidth: 0 }}>
        <span style={{ fontSize: 12.5, fontWeight: 700, color: "var(--online-text)" }}>
          {t("proHome.updUiHotReadyTitle", { version })}
        </span>
        <span style={{ fontSize: 11.5, color: "var(--text-secondary)" }}>
          {t("proHome.updUiHotReadyDesc")}
        </span>
      </div>
      <div style={{ display: "flex", alignItems: "center", gap: 6, flexShrink: 0 }}>
        <Button variant="outline" size="sm"
          type="button"
          className="kr-btn"
          style={{ height: 28, minHeight: 28, fontSize: 11.5, padding: "0 10px" }}
          onClick={onLater}
        >
          {t("proHome.updReloadLaterBtn")}
        </Button>
        <Button variant="default" size="sm"
          type="button"
          className="kr-btn primary"
          style={{ height: 28, minHeight: 28, fontSize: 11.5, padding: "0 10px" }}
          onClick={onReloadNow}
        >
          {t("proHome.updReloadNowBtn")}
        </Button>
      </div>
    </div>
  );
}

export function StartupUpdateAndAnnouncementPopups({
  enabled,
  centerOpen,
  language,
  t,
  onShowToast,
  hasActiveRemoteSession = false,
}: {
  enabled: boolean;
  centerOpen: boolean;
  language: string;
  t: (key: string, params?: Record<string, string | number>) => string;
  onShowToast: (msg: string) => void;
  hasActiveRemoteSession?: boolean;
}) {
  const isZh = language.toLowerCase().startsWith("zh");
  const [updatePrompt, setUpdatePrompt] = useState<AppUpdateCheckView | null>(null);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [dismissedUpdateVer, setDismissedUpdateVer] = useState<string | null>(null);
  const [pendingUiHotVersion, setPendingUiHotVersion] = useState<string | null>(null);
  const [progress, setProgress] = useAppUpdateProgress(updatePrompt?.latest_version);
  const resolvedChangelog = useResolvedTargetChangelog(updatePrompt);

  const [popupItem, setPopupItem] = useState<ClientAnnouncementItem | null>(null);
  const [sessionDismissedIds, setSessionDismissedIds] = useState<Set<string>>(() => new Set());
  const [visitedCenter, setVisitedCenter] = useState(false);

  // A late startup response must not reopen a notice on top of the reader
  // or immediately after it closes. Only explicit acknowledgement persists.
  useEffect(() => {
    if (centerOpen) setVisitedCenter(true);
  }, [centerOpen]);

  useEffect(() => {
    if (!enabled) return;
    let cancelled = false;

    void Promise.all([
      remoteApi.checkAppUpdate().catch(() => null),
      getOtaRollbackStatus().catch(() => null),
    ]).then(([info, rb]) => {
      if (cancelled || !info || !info.has_update) return;
      const cleanLatest = normalizeVersionTag(info.latest_version);
      const suppressed = rb?.suppressedVersions?.some(
        (v) => normalizeVersionTag(v) === cleanLatest
      );
      if (!suppressed) {
        setUpdatePrompt(info);
      }
    });

    void fetchAnnouncementsShared()
      .then((list) => {
        if (cancelled) return;
        const readSet = loadReadAnnouncementIds();
        const candidate = list.find((a) => a.popup_on_launch && !readSet.has(a.id));
        if (candidate) {
          setPopupItem(candidate);
        }
      })
      .catch(() => {});

    return () => {
      cancelled = true;
    };
  }, [enabled]);

  if (centerOpen || (!enabled && !pendingUiHotVersion)) return null;

  if (pendingUiHotVersion) {
    return (
      <div
        className="kr-card"
        style={{
          position: "fixed",
          right: 16,
          bottom: 16,
          width: "min(380px, calc(100vw - 32px))",
          zIndex: 119,
          padding: 10,
          boxShadow: "0 14px 36px rgba(0, 0, 0, 0.42)",
        }}
      >
        <UiHotReadyReloadBanner
          version={pendingUiHotVersion}
          t={t}
          onLater={() => setPendingUiHotVersion(null)}
          onReloadNow={() => window.location.reload()}
        />
      </div>
    );
  }

  const showUpdateModal =
    updatePrompt && updatePrompt.has_update && dismissedUpdateVer !== updatePrompt.latest_version;
  const showAnnouncementModal =
    !visitedCenter &&
    !showUpdateModal &&
    popupItem != null &&
    !sessionDismissedIds.has(popupItem.id) &&
    !loadReadAnnouncementIds().has(popupItem.id);

  const dismissPopupUnread = (id: string) => {
    setSessionDismissedIds((prev) => {
      const next = new Set(prev);
      next.add(id);
      return next;
    });
    setPopupItem(null);
  };

  const confirmPopupRead = (id: string) => {
    markAnnouncementIdsRead([id]);
    dismissPopupUnread(id);
  };

  if (showUpdateModal && updatePrompt) {
    return (
      <DecisionDialog
        title={t("proHome.updAvailableTitle", { version: updatePrompt.latest_version })}
        description={updatePrompt.update_mode === "ui_hot"
              ? t("proHome.updUiHotDesc")
              : updatePrompt.update_mode === "core_silent"
                ? t("proHome.updCoreSilentDesc")
                : t("proHome.updAvailableDesc")}
        icon={Download}
        closeLabel={t("common.close")}
        onCancel={() => setDismissedUpdateVer(updatePrompt.latest_version)}
        busy={installingUpdate}
        actions={
          <>
            <Button
              type="button"
              variant="outline"
              data-initial-focus
              onClick={() => {
                setInstallingUpdate(false);
                setDismissedUpdateVer(updatePrompt.latest_version);
              }}
            >
              {t("proHome.updLaterBtn")}
            </Button>
            <Button
              type="button"
              disabled={installingUpdate}
              onClick={() => {
                setProgress(null);
                setInstallingUpdate(true);
                const stallTimer = window.setTimeout(() => {
                  setProgress((cur) => {
                    if (!cur || (cur.stage === "downloading" && cur.downloaded_bytes === 0)) {
                      setInstallingUpdate(false);
                      return {
                        stage: "error",
                        version: updatePrompt.latest_version,
                        downloaded_bytes: 0,
                        total_bytes: updatePrompt.file_size_bytes || 0,
                        percent: 0,
                        speed_bps: 0,
                        detail: t("proHome.updStageError"),
                      };
                    }
                    return cur;
                  });
                }, 20_000);
                void remoteApi
                  .downloadAndInstallAppUpdate()
                  .then((res) => {
                    if (res.startsWith("ui_hot_applied:")) {
                      const ver = res.slice("ui_hot_applied:".length);
                      setDismissedUpdateVer(updatePrompt.latest_version);
                      void checkSessionActiveForUiHot(hasActiveRemoteSession).then((sessionActive) => {
                        if (sessionActive) {
                          setPendingUiHotVersion(ver);
                          onShowToast(t("proHome.updUiHotReadyToast", { version: ver }));
                        } else {
                          onShowToast(t("proHome.updUiHotAppliedToast", { version: ver }));
                          window.setTimeout(() => window.location.reload(), 350);
                        }
                      });
                      return;
                    }
                    if (res.startsWith("core_restarting:")) {
                      const ver = res.slice("core_restarting:".length);
                      onShowToast(t("proHome.updCoreRestartToast", { version: ver }));
                      setDismissedUpdateVer(updatePrompt.latest_version);
                      return;
                    }
                    onShowToast(
                      t("proHome.updLaunchedToast", {
                        info: res.replace(/^(?:external(?:_opened)?|installer_silent):/, ""),
                      })
                    );
                    setDismissedUpdateVer(updatePrompt.latest_version);
                  })
                  .catch((e) => onShowToast(String(e)))
                  .finally(() => {
                    window.clearTimeout(stallTimer);
                    setInstallingUpdate(false);
                  });
              }}
            >
              {installingUpdate
                ? t("proHome.updInstallingBtn")
                : updatePrompt.update_mode === "ui_hot"
                  ? t("proHome.updUiHotBtn")
                  : updatePrompt.update_mode === "core_silent"
                    ? t("proHome.updCoreSilentBtn")
                    : t("proHome.updInstallNowBtn")}
            </Button>
          </>
        }
      >
        <div style={{ fontSize: 12, color: "var(--text-muted)" }}>
          {updatePrompt.current_version} → <strong>{updatePrompt.latest_version}</strong>
          {updatePrompt.file_size_bytes > 0
            ? updatePrompt.file_size_bytes < 1024 * 1024
              ? ` · ${Math.max(1, Math.round(updatePrompt.file_size_bytes / 1024))} KB`
              : ` · ${(updatePrompt.file_size_bytes / (1024 * 1024)).toFixed(1)} MB`
            : ""}
        </div>

        <UpdateReleaseNotesAndProgress
          updateInfo={updatePrompt}
          changelog={resolvedChangelog}
          progress={progress}
          installing={installingUpdate}
          isZh={isZh}
          t={t}
        />
      </DecisionDialog>
    );
  }

  if (showAnnouncementModal && popupItem) {
    const { webUrl, title, body: bodyText, posterUrl, date } = getAnnouncementContent(popupItem, language);
    const poster = popupItem.kind === "image_poster" && posterUrl;
    const dismiss = () => dismissPopupUnread(popupItem.id);
    return (
      <DecisionDialog
        title={title}
        description={date}
        icon={Bell}
        closeLabel={t("common.close")}
        onCancel={dismiss}
        actions={
          <>
            <Button type="button" variant="outline" data-initial-focus onClick={dismiss}>
              {t("proHome.annPopupCloseLater")}
            </Button>
            <Button type="button" onClick={() => confirmPopupRead(popupItem.id)}>
              {t("proHome.annPopupGotIt")}
            </Button>
          </>
        }
      >
        {poster ? (
          <Button type="button" variant="outline" className="h-auto w-full overflow-hidden p-0"
            aria-label={webUrl ? t("proHome.annOpenWebBtn") : t("common.close")}
            onClick={() => {
              if (webUrl) void remoteApi.openExternalUrl(webUrl);
              dismiss();
            }}>
            <img className="max-h-[60dvh] w-full object-contain" src={poster} alt={title} />
          </Button>
        ) : (
          <>
            <div className="whitespace-pre-wrap break-words text-sm leading-6">{bodyText}</div>
            {webUrl && (
              <Button type="button" variant="link" size="sm" className="h-auto max-w-full justify-self-start whitespace-normal p-0"
                onClick={() => void remoteApi.openExternalUrl(webUrl)}>
                <ExternalLink aria-hidden="true" />{t("proHome.annOpenWebBtn")}
              </Button>
            )}
          </>
        )}
      </DecisionDialog>
    );
  }

  return null;
}

export function AppUpdateCard({
  currentVersion,
  language = "zh-CN",
  t,
  onShowToast,
  hasActiveRemoteSession = false,
}: {
  currentVersion: string;
  language?: string;
  t: (key: string, params?: Record<string, string | number>) => string;
  onShowToast?: (msg: string) => void;
  hasActiveRemoteSession?: boolean;
}) {
  const isZh = language.toLowerCase().startsWith("zh");
  const [checking, setChecking] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [updateInfo, setUpdateInfo] = useState<AppUpdateCheckView | null>(null);
  const [pendingUiHotVersion, setPendingUiHotVersion] = useState<string | null>(null);
  const [progress, setProgress] = useAppUpdateProgress(updateInfo?.latest_version);
  const resolvedChangelog = useResolvedTargetChangelog(updateInfo);
  const [rollbackStatus, setRollbackStatus] = useState<OtaRollbackStatusView | null>(null);
  const [rollbackDialogOpen, setRollbackDialogOpen] = useState(false);

  const refreshRollbackStatus = useCallback(() => {
    void getOtaRollbackStatus()
      .then((rb) => setRollbackStatus(rb))
      .catch(() => {});
  }, []);

  const handleCheck = async (silent = false) => {
    setChecking(true);
    try {
      const info = await remoteApi.checkAppUpdate();
      setUpdateInfo(info);
      refreshRollbackStatus();
      if (!info.has_update && !silent) {
        onShowToast?.(t("proHome.updLatestToast", { version: info.current_version }));
      }
    } catch (e) {
      if (!silent) onShowToast?.(String(e));
    } finally {
      setChecking(false);
    }
  };

  useEffect(() => {
    void handleCheck(true);
    refreshRollbackStatus();
  }, [refreshRollbackStatus]);

  const isSuppressedTarget = Boolean(
    updateInfo?.has_update &&
      rollbackStatus?.suppressedVersions?.some(
        (v) => normalizeVersionTag(v) === normalizeVersionTag(updateInfo.latest_version)
      )
  );

  return (
    <Card className="overflow-visible p-5 shadow-none" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10, flexWrap: "wrap" }}>
        <div>
          <div style={{ fontSize: 14.5, fontWeight: 700 }}>{t("proHome.updCardTitle")}</div>
          <div style={{ fontSize: 12, color: "var(--text-secondary)", marginTop: 3 }}>
            v{currentVersion}
            {updateInfo?.has_update ? ` → v${updateInfo.latest_version}` : ""}
            {updateInfo?.has_update && updateInfo.file_size_bytes > 0
              ? ` · ${formatBytesSize(updateInfo.file_size_bytes)}`
              : ""}
            {rollbackStatus?.canRollback && rollbackStatus.fromVersion
              ? ` · ${t("otaRollback.updatedFromBadge", { version: rollbackStatus.fromVersion })}`
              : ""}
          </div>
        </div>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          {rollbackStatus?.canRollback &&
            rollbackStatus.allowRollback &&
            rollbackStatus.fromVersion &&
            rollbackStatus.toVersion && (
              <Button
                type="button"
                variant="outline"
                size="sm"
                disabled={checking || installing}
                onClick={() => setRollbackDialogOpen(true)}
              >
                <RotateCcw className="size-3.5" aria-hidden="true" />
                {t("otaRollback.rollbackBtn", { version: rollbackStatus.fromVersion })}
              </Button>
            )}
          <Button
            type="button"
            variant="outline" size="sm"
            disabled={checking || installing}
            onClick={() => void handleCheck(false)}
          >
            {checking ? t("proHome.updCheckingBtn") : t("proHome.updCheckBtn")}
          </Button>
          {pendingUiHotVersion && (
        <UiHotReadyReloadBanner
          version={pendingUiHotVersion}
          t={t}
          onLater={() => setPendingUiHotVersion(null)}
          onReloadNow={() => window.location.reload()}
        />
      )}
      {updateInfo?.has_update && (
            <Button
              type="button"
              size="sm"
              disabled={installing}
              onClick={() => {
                setProgress(null);
                setInstalling(true);
                const stallTimer = window.setTimeout(() => {
                  setProgress((cur) => {
                    if (!cur || (cur.stage === "downloading" && cur.downloaded_bytes === 0)) {
                      setInstalling(false);
                      return {
                        stage: "error",
                        version: updateInfo.latest_version,
                        downloaded_bytes: 0,
                        total_bytes: updateInfo.file_size_bytes || 0,
                        percent: 0,
                        speed_bps: 0,
                        detail: t("proHome.updStageError"),
                      };
                    }
                    return cur;
                  });
                }, 20_000);
                void remoteApi
                  .downloadAndInstallAppUpdate()
                  .then((res) => {
                    if (res.startsWith("ui_hot_applied:")) {
                      const ver = res.slice("ui_hot_applied:".length);
                      void checkSessionActiveForUiHot(hasActiveRemoteSession).then((sessionActive) => {
                        if (sessionActive) {
                          setPendingUiHotVersion(ver);
                          onShowToast?.(t("proHome.updUiHotReadyToast", { version: ver }));
                        } else {
                          onShowToast?.(t("proHome.updUiHotAppliedToast", { version: ver }));
                          window.setTimeout(() => window.location.reload(), 350);
                        }
                      });
                      return;
                    }
                    if (res.startsWith("core_restarting:")) {
                      const ver = res.slice("core_restarting:".length);
                      onShowToast?.(t("proHome.updCoreRestartToast", { version: ver }));
                      return;
                    }
                    onShowToast?.(
                      t("proHome.updLaunchedToast", {
                        info: res.replace(/^(?:external(?:_opened)?|installer_silent):/, ""),
                      })
                    );
                  })
                  .catch((e) => onShowToast?.(String(e)))
                  .finally(() => {
                    window.clearTimeout(stallTimer);
                    setInstalling(false);
                  });
              }}
            >
              {installing
                ? t("proHome.updInstallingBtn")
                : updateInfo.update_mode === "ui_hot"
                  ? t("proHome.updUiHotBtn")
                  : updateInfo.update_mode === "core_silent"
                    ? t("proHome.updCoreSilentBtn")
                    : t("proHome.updInstallNowBtn")}
            </Button>
          )}
        </div>
      </div>
      {pendingUiHotVersion && (
        <UiHotReadyReloadBanner
          version={pendingUiHotVersion}
          t={t}
          onLater={() => setPendingUiHotVersion(null)}
          onReloadNow={() => window.location.reload()}
        />
      )}
      {updateInfo?.has_update && (
        <>
          {isSuppressedTarget && (
            <div style={{ fontSize: 12, color: "var(--text-muted)" }}>
              {t("otaRollback.suppressedHint", { version: updateInfo.latest_version })}
            </div>
          )}
          <div style={{ fontSize: 12, color: "var(--online-text)" }}>
            {updateInfo.update_mode === "ui_hot"
              ? t("proHome.updUiHotDesc")
              : updateInfo.update_mode === "core_silent"
                ? t("proHome.updCoreSilentDesc")
                : t("proHome.updAvailableDesc")}
          </div>
          <UpdateReleaseNotesAndProgress
            updateInfo={updateInfo}
            changelog={resolvedChangelog}
            progress={progress}
            installing={installing}
            isZh={isZh}
            t={t}
          />
        </>
      )}
      {rollbackDialogOpen &&
        rollbackStatus?.canRollback &&
        rollbackStatus.fromVersion &&
        rollbackStatus.toVersion && (
          <ManualRollbackDialog
            fromVersion={rollbackStatus.fromVersion}
            toVersion={rollbackStatus.toVersion}
            track={rollbackStatus.track ?? "ui_hot"}
            onClose={() => setRollbackDialogOpen(false)}
            onShowToast={onShowToast}
            t={t}
          />
        )}
    </Card>
  );
}
