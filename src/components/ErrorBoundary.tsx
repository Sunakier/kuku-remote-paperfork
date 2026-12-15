import React from "react";
import { CircleAlert, RotateCw } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { reportHotUiBootFailure } from "../api/remote";
import { logDiag } from "../utils/diagLogger";
import enMessages from "../i18n/locales/en-US.json";
import zhMessages from "../i18n/locales/zh-CN.json";

interface ErrorBoundaryState {
  hasError: boolean;
  message: string;
}

export class ErrorBoundary extends React.Component<
  { children: React.ReactNode },
  ErrorBoundaryState
> {
  constructor(props: { children: React.ReactNode }) {
    super(props);
    this.state = { hasError: false, message: "" };
  }

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return {
      hasError: true,
      message: error?.message || String(error) || "Unexpected error",
    };
  }

  override componentDidCatch(error: Error, errorInfo: React.ErrorInfo): void {
    const errMsg = error?.message || String(error) || "render_crash";
    const stackSnippet = (errorInfo?.componentStack || "")
      .split("\n")
      .map((line) => line.trim())
      .filter(Boolean)
      .slice(0, 4)
      .join(" <- ");
    logDiag("error", "react.error", stackSnippet ? `${errMsg} | ${stackSnippet}` : errMsg);

    if (
      typeof window !== "undefined" &&
      window.__KUKU_ACTIVE_HOT_UI_VERSION__ &&
      !window.__KUKU_HOT_UI_CONFIRMED__
    ) {
      window.__KUKU_HOT_UI_FATAL__ = true;
      window.__KUKU_CLEAR_HOT_UI_WATCHDOG__?.();
      void reportHotUiBootFailure(
        window.__KUKU_ACTIVE_HOT_UI_VERSION__,
        errMsg
      ).finally(() => {
        window.location.reload();
      });
    }
  }

  override render() {
    if (this.state.hasError) {
      const lang =
        (typeof window !== "undefined" &&
          (window.localStorage.getItem("kuku_remote_lang") || navigator.language)) ||
        "en";
      const isZh = lang.toLowerCase().startsWith("zh");
      const dict = isZh ? zhMessages : enMessages;
      return (
        <main className="grid h-full min-h-0 w-full place-items-center overflow-auto bg-background p-5 text-foreground">
          <Card role="alert" className="flex w-full max-w-md flex-col items-start gap-4 p-6">
            <CircleAlert className="size-5 text-destructive" aria-hidden="true" />
            <h2 className="text-base font-semibold">{dict.app.errorTitle}</h2>
            <p className="w-full break-words text-sm leading-6 text-muted-foreground">{this.state.message}</p>
            <Button type="button" onClick={() => window.location.reload()}>
              <RotateCw aria-hidden="true" />{dict.app.errorReloadBtn}
            </Button>
          </Card>
        </main>
      );
    }
    return this.props.children;
  }
}

interface PanelErrorBoundaryProps {
  children: React.ReactNode;
  title?: string;
  resetLabel?: string;
  onReset?: () => void;
}

/** Sub-domain ErrorBoundary isolating modal/drawer/panel render crashes (e.g. React #310)
 *  so an unexpected bug in one panel degrades cleanly without tearing down the entire app. */
export class PanelErrorBoundary extends React.Component<
  PanelErrorBoundaryProps,
  ErrorBoundaryState
> {
  constructor(props: PanelErrorBoundaryProps) {
    super(props);
    this.state = { hasError: false, message: "" };
  }

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return {
      hasError: true,
      message: error?.message || String(error) || "Panel error",
    };
  }

  override componentDidCatch(error: Error, errorInfo: React.ErrorInfo): void {
    const errMsg = error?.message || String(error) || "panel_render_crash";
    const stackSnippet = (errorInfo?.componentStack || "")
      .split("\n")
      .map((line) => line.trim())
      .filter(Boolean)
      .slice(0, 4)
      .join(" <- ");
    logDiag("error", "react.panel_error", stackSnippet ? `${errMsg} | ${stackSnippet}` : errMsg);
  }

  override render() {
    if (this.state.hasError) {
      const lang =
        (typeof window !== "undefined" &&
          (window.localStorage.getItem("kuku_remote_lang") || navigator.language)) ||
        "en";
      const isZh = lang.toLowerCase().startsWith("zh");
      const dict = isZh ? zhMessages : enMessages;
      return (
        <Card role="alert" className="m-3 flex flex-col items-start gap-3 p-4">
          <div className="flex items-center gap-2 text-sm font-semibold text-destructive">
            <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
            <span>{this.props.title ?? dict.app.panelErrorTitle}</span>
          </div>
          <p className="w-full break-words text-xs leading-5 text-muted-foreground">
            {this.state.message}
          </p>
          <Button
            type="button"
            size="sm"
            variant="outline"
            onClick={() => {
              this.setState({ hasError: false, message: "" });
              this.props.onReset?.();
            }}
          >
            <RotateCw className="size-3.5" aria-hidden="true" />
            {this.props.resetLabel ?? dict.app.panelErrorResetBtn}
          </Button>
        </Card>
      );
    }
    return this.props.children;
  }
}
