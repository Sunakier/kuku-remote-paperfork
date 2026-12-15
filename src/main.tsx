import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { confirmAppBootHealthy, confirmHotUiHealthy } from "./api/remote";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { I18nProvider } from "./i18n";
import { initThemeOnBoot } from "./theme/themeEngine";
import { installGlobalFrontendDiagHooks } from "./utils/diagLogger";
import "./ui.css";
import "./styles.css";
import "./workspace.css";
import { TooltipProvider } from "./components/ui/tooltip";

async function mountApp() {
  if (
    import.meta.env.VITE_KUKU_DEMO === "1" &&
    typeof window !== "undefined" &&
    new URLSearchParams(window.location.search).get("demo") === "1"
  ) {
    const demo = await import("./demo/readmeDemoRuntime");
    demo.seedDemoLocalStorage();
  }

  installGlobalFrontendDiagHooks();
  initThemeOnBoot();

  if (typeof window !== "undefined" && window.location.search.includes("view=host-guard")) {
    document.documentElement.dataset.guardView = "1";
  }

  const rootEl = document.getElementById("root") as HTMLElement;
  ReactDOM.createRoot(rootEl).render(
    <React.StrictMode>
      <ErrorBoundary>
        <I18nProvider>
          <TooltipProvider delayDuration={350}>
            <App />
          </TooltipProvider>
        </I18nProvider>
      </ErrorBoundary>
    </React.StrictMode>
  );

  if (typeof window !== "undefined") {
    const hotVer = window.__KUKU_ACTIVE_HOT_UI_VERSION__;
    window.requestAnimationFrame(() => {
      window.setTimeout(() => {
        if (!window.__KUKU_HOT_UI_FATAL__ && rootEl && rootEl.childElementCount > 0) {
          if (hotVer) {
            window.__KUKU_HOT_UI_CONFIRMED__ = true;
            window.__KUKU_CLEAR_HOT_UI_WATCHDOG__?.();
            void confirmHotUiHealthy(hotVer).catch(() => {});
          }
          void confirmAppBootHealthy().catch(() => {});
        }
      }, 150);
    });
  }
}

void mountApp();
