import { useState } from "react";
import { RotateCcw, ShieldAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Textarea } from "@/components/ui/textarea";
import { DecisionDialog } from "./DecisionDialog";
import {
  dismissAutoRollbackNotice,
  persistRollbackFeedbackTicketReceipt,
  rollbackLastHotUpdate,
  submitAutoRollbackFeedback,
} from "../api/remote";
import type { AutoRollbackNotice, RollbackFeedbackInput } from "../types/remote";

const REASON_OPTIONS = [
  { id: "crash", labelKey: "otaRollback.reasonCrash" },
  { id: "display_glitch", labelKey: "otaRollback.reasonDisplay" },
  { id: "connection", labelKey: "otaRollback.reasonConnection" },
  { id: "input_ime", labelKey: "otaRollback.reasonInput" },
  { id: "ui_broken", labelKey: "otaRollback.reasonUi" },
  { id: "other", labelKey: "otaRollback.reasonOther" },
] as const;

function RollbackReasonPicker({
  reasons,
  onToggleReason,
  userNote,
  onChangeNote,
  includeDiagLog,
  onToggleDiagLog,
  anonymous,
  onToggleAnonymous,
  diagLabel,
  t,
}: {
  reasons: string[];
  onToggleReason: (id: string) => void;
  userNote: string;
  onChangeNote: (val: string) => void;
  includeDiagLog: boolean;
  onToggleDiagLog: (checked: boolean) => void;
  anonymous: boolean;
  onToggleAnonymous: (checked: boolean) => void;
  diagLabel: string;
  t: (key: string, params?: Record<string, string | number>) => string;
}) {
  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-col gap-1.5">
        <span className="text-xs font-semibold text-foreground">
          {t("otaRollback.reasonsHeading")}
        </span>
        <div className="flex flex-wrap gap-1.5">
          {REASON_OPTIONS.map((opt) => {
            const active = reasons.includes(opt.id);
            return (
              <Button
                key={opt.id}
                type="button"
                size="sm"
                variant={active ? "default" : "outline"}
                className="h-7 px-2.5 text-xs"
                onClick={() => onToggleReason(opt.id)}
              >
                {t(opt.labelKey)}
              </Button>
            );
          })}
        </div>
      </div>

      <div className="flex flex-col gap-1.5">
        <span className="text-xs font-semibold text-foreground">
          {t("otaRollback.noteHeading")}
        </span>
        <Textarea
          value={userNote}
          onChange={(e) => onChangeNote(e.target.value)}
          placeholder={t("otaRollback.notePlaceholder")}
          rows={3}
          maxLength={2000}
          className="text-xs"
        />
      </div>

      <div className="flex flex-col gap-2 rounded-lg border border-border bg-muted/40 p-2.5">
        <label className="flex cursor-pointer items-start gap-2 text-xs leading-relaxed">
          <Checkbox
            checked={includeDiagLog}
            onCheckedChange={(checked) => onToggleDiagLog(checked === true)}
            className="mt-0.5"
          />
          <span>{diagLabel}</span>
        </label>
        <label className="flex cursor-pointer items-start gap-2 text-xs leading-relaxed">
          <Checkbox
            checked={anonymous}
            onCheckedChange={(checked) => onToggleAnonymous(checked === true)}
            className="mt-0.5"
          />
          <span>{t("otaRollback.anonymousCheck")}</span>
        </label>
      </div>
    </div>
  );
}

export function ManualRollbackDialog({
  fromVersion,
  toVersion,
  track,
  onClose,
  onShowToast,
  t,
}: {
  fromVersion: string;
  toVersion: string;
  track: string;
  onClose: () => void;
  onShowToast?: (msg: string) => void;
  t: (key: string, params?: Record<string, string | number>) => string;
}) {
  const [reasons, setReasons] = useState<string[]>([]);
  const [userNote, setUserNote] = useState("");
  const [includeDiagLog, setIncludeDiagLog] = useState(true);
  const [anonymous, setAnonymous] = useState(false);
  const [busy, setBusy] = useState(false);

  const toggleReason = (id: string) => {
    setReasons((prev) =>
      prev.includes(id) ? prev.filter((item) => item !== id) : [...prev, id]
    );
  };

  const executeRollback = async (submitFeedback: boolean) => {
    if (busy) return;
    setBusy(true);
    try {
      const payload: RollbackFeedbackInput = {
        submitFeedback,
        reasons,
        userNote,
        includeDiagLog,
        anonymous,
      };
      const res = await rollbackLastHotUpdate(payload);
      if (res.startsWith("ui_rolled_back:")) {
        onShowToast?.(
          t("otaRollback.uiRolledBackToast", { version: fromVersion })
        );
        onClose();
        window.setTimeout(() => window.location.reload(), 300);
        return;
      }
      onShowToast?.(
        t("otaRollback.coreRollingBackToast", { version: fromVersion })
      );
      onClose();
    } catch (err) {
      onShowToast?.(String(err));
      setBusy(false);
    }
  };

  return (
    <DecisionDialog
      title={t("otaRollback.manualTitle", { from: toVersion, to: fromVersion })}
      description={
        track === "ui_hot"
          ? t("otaRollback.manualDescUi", { from: toVersion, to: fromVersion })
          : t("otaRollback.manualDescCore", { from: toVersion, to: fromVersion })
      }
      icon={RotateCcw}
      closeLabel={t("common.close")}
      onCancel={onClose}
      busy={busy}
      actions={
        <>
          <Button
            type="button"
            variant="outline"
            disabled={busy}
            data-initial-focus
            onClick={() => void executeRollback(false)}
          >
            {t("otaRollback.rollbackOnlyBtn")}
          </Button>
          <Button
            type="button"
            disabled={busy}
            onClick={() => void executeRollback(true)}
          >
            {busy
              ? t("otaRollback.rollingBackBtn")
              : t("otaRollback.submitAndRollbackBtn")}
          </Button>
        </>
      }
    >
      <RollbackReasonPicker
        reasons={reasons}
        onToggleReason={toggleReason}
        userNote={userNote}
        onChangeNote={setUserNote}
        includeDiagLog={includeDiagLog}
        onToggleDiagLog={setIncludeDiagLog}
        anonymous={anonymous}
        onToggleAnonymous={setAnonymous}
        diagLabel={t("otaRollback.includeDiagCheck")}
        t={t}
      />
    </DecisionDialog>
  );
}

export function AutoRollbackRecoveryDialog({
  notice,
  onResolved,
  onShowToast,
  t,
}: {
  notice: AutoRollbackNotice;
  onResolved: () => void;
  onShowToast?: (msg: string) => void;
  t: (key: string, params?: Record<string, string | number>) => string;
}) {
  const [reasons, setReasons] = useState<string[]>(["crash"]);
  const [userNote, setUserNote] = useState("");
  const [includeDiagLog, setIncludeDiagLog] = useState(true);
  const [anonymous, setAnonymous] = useState(false);
  const [busy, setBusy] = useState(false);

  const toggleReason = (id: string) => {
    setReasons((prev) =>
      prev.includes(id) ? prev.filter((item) => item !== id) : [...prev, id]
    );
  };

  const handleDismiss = async () => {
    if (busy) return;
    setBusy(true);
    try {
      await dismissAutoRollbackNotice();
    } catch {
      // ignore
    } finally {
      setBusy(false);
      onResolved();
    }
  };

  const handleSubmit = async () => {
    if (busy) return;
    setBusy(true);
    try {
      const resp = await submitAutoRollbackFeedback({
        submitFeedback: true,
        reasons,
        userNote,
        includeDiagLog,
        anonymous,
      });
      persistRollbackFeedbackTicketReceipt(resp);
      onShowToast?.(
        t("otaRollback.feedbackSubmittedToast", { id: resp.feedback_id })
      );
      onResolved();
    } catch (err) {
      onShowToast?.(String(err));
      setBusy(false);
    }
  };

  return (
    <DecisionDialog
      title={t("otaRollback.autoTitle", { version: notice.fromVersion })}
      description={t("otaRollback.autoDesc", {
        broken: notice.toVersion,
        restored: notice.fromVersion,
      })}
      icon={ShieldAlert}
      warning
      closeLabel={t("common.close")}
      onCancel={() => void handleDismiss()}
      busy={busy}
      actions={
        <>
          <Button
            type="button"
            variant="outline"
            disabled={busy}
            data-initial-focus
            onClick={() => void handleDismiss()}
          >
            {t("otaRollback.dismissOnlyBtn")}
          </Button>
          <Button
            type="button"
            disabled={busy}
            onClick={() => void handleSubmit()}
          >
            {busy
              ? t("otaRollback.submittingBtn")
              : t("otaRollback.sendFeedbackBtn")}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-3">
        {notice.crashSummary && (
          <div className="rounded-lg border border-border bg-muted/60 p-2.5 text-xs">
            <div className="mb-1 font-semibold text-foreground">
              {t("otaRollback.crashDigestLabel", {
                code: notice.reasonCode || notice.trigger,
              })}
            </div>
            <div className="max-h-20 overflow-y-auto break-words font-mono text-[11px] text-muted-foreground">
              {notice.crashSummary}
            </div>
          </div>
        )}
        <RollbackReasonPicker
          reasons={reasons}
          onToggleReason={toggleReason}
          userNote={userNote}
          onChangeNote={setUserNote}
          includeDiagLog={includeDiagLog}
          onToggleDiagLog={setIncludeDiagLog}
          anonymous={anonymous}
          onToggleAnonymous={setAnonymous}
          diagLabel={t("otaRollback.includeCrashAndDiagCheck")}
          t={t}
        />
      </div>
    </DecisionDialog>
  );
}
