import { ArrowUpDown, ChevronsDown, Mouse, Move } from "lucide-react";
import { touchMetrics } from "../utils/mobileMouseGestures";
import { Button } from "@/components/ui/button";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type MutableRefObject,
  type PointerEvent as ReactPointerEvent,
  type RefObject,
} from "react";
import {
  capturePointerSafe,
  setMobileGestureExclusionRect,
  triggerHapticSafe,
} from "../api/remote";
import type { ViewportTransform } from "../utils/kukuDesktopInput";
import {
  CROSS_PAD_SIZE_PX,
  CURSOR_TIP_OFFSET_X_PX,
  CURSOR_TIP_OFFSET_Y_PX,
  MOUSE_BODY_HEIGHT_PX,
  MOUSE_BODY_WIDTH_PX,
  SILENT_FAB_SIZE_PX,
  clampExpandedMousePos,
  clampMousePanelPos,
  clampMouseToVideo,
  clampSilentButtonPos,
  computePalmQuickDragDelta,
  computeToggleMoveDelta,
  computeVirtualMouseEdgePan,
  computeWheelCrossVector,
  expandedMousePosToRatio,
  loadTouchVirtualMouseLayout,
  ratioToExpandedMousePos,
  ratioToSilentButtonPos,
  resetZoom1EdgePan,
  resolveCursorTipRemoteNorm,
  saveTouchVirtualMouseLayout,
  silentButtonPosToRatio,
  type TouchVirtualMouseSavedLayout,
  type VirtualMouseContainerBounds,
  type WheelCrossVector,
} from "../utils/touchVirtualMouseEngine";

export type TouchVirtualMouseMode = "silent" | "expanded" | "wheel_cross";

export interface TouchVirtualMouseOverlayProps {
  t: (key: string, params?: Record<string, string | number>) => string;
  visible: boolean;
  isLandscapeStage: boolean;
  cssRotated90: boolean | 0 | 90 | -90;
  pointerSpeed: number;
  bottomObstaclePx?: number;
  stageWrapRef: RefObject<HTMLDivElement | null>;
  stageBoxRef: RefObject<HTMLDivElement | null>;
  viewportLiveRef: RefObject<ViewportTransform>;
  onApplyEdgeViewportPan?: (nextVp: ViewportTransform, commitState?: boolean) => void;
  onPointerEvent: (buttonsMask: number, normX: number, normY: number) => void;
  onWheelDelta2D: (dx: number, dy: number) => void;
  backInterceptorRef?: MutableRefObject<(() => boolean) | null>;
}

const TOUCH_LOCK_STYLE: CSSProperties = {
  touchAction: "none",
  WebkitTouchCallout: "none",
  WebkitUserSelect: "none",
  userSelect: "none",
};

// Symmetric 132x132 rounded 4-way cross path with 13px outer corners and 7px concave inner fillets.
const WHEEL_CROSS_PATH =
  "M 56 4 H 76 A 13 13 0 0 1 89 17 V 36 A 7 7 0 0 0 96 43 H 115 A 13 13 0 0 1 128 56 V 76 A 13 13 0 0 1 115 89 H 96 A 7 7 0 0 0 89 96 V 115 A 13 13 0 0 1 76 128 H 56 A 13 13 0 0 1 43 115 V 96 A 7 7 0 0 0 36 89 H 17 A 13 13 0 0 1 4 76 V 56 A 13 13 0 0 1 17 43 H 36 A 7 7 0 0 0 43 36 V 17 A 13 13 0 0 1 56 4 Z";

function clearAndroidGestureExclusion(): void {
  setMobileGestureExclusionRect(null);
}

function updateAndroidGestureExclusionForElement(el: HTMLElement | null): void {
  if (typeof window === "undefined" || !el) return;
  try {
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const pad = 12;
    setMobileGestureExclusionRect({
      left: Math.max(0, Math.round(rect.left - pad)),
      top: Math.max(0, Math.round(rect.top - pad)),
      width: Math.round(rect.width + pad * 2),
      height: Math.round(rect.height + pad * 2),
    });
  } catch {
    // Ignore WebView measurement errors.
  }
}

function SplitWingPointerGraphic({
  showMoveCross,
  leftPressed,
  rightPressed,
}: {
  showMoveCross: boolean;
  leftPressed: boolean;
  rightPressed: boolean;
}) {
  if (showMoveCross) {
    // Fig. 4: Crisp #a3a3a3 4-directional move cross centered near the top-left pointer anchor.
    return (
      <svg
        width="24"
        height="24"
        viewBox="0 0 24 24"
        aria-hidden="true"
        style={{
          position: "absolute",
          left: CURSOR_TIP_OFFSET_X_PX - 4,
          top: CURSOR_TIP_OFFSET_Y_PX - 3,
          zIndex: 1,
          pointerEvents: "none",
          filter: "drop-shadow(0 1.5px 2.5px rgba(0, 0, 0, 0.48))",
        }}
      >
        <path
          d="M12 1.8 L16.2 6.2 H13.6 V10.4 H17.8 V7.8 L22.2 12 L17.8 16.2 V13.6 H13.6 V17.8 H16.2 L12 22.2 L7.8 17.8 H10.4 V13.6 H6.2 V16.2 L1.8 12 L6.2 7.8 V10.4 H10.4 V6.2 H7.8 Z"
          fill="#a3a3a3"
          stroke="#404040"
          strokeWidth="1.25"
          strokeLinejoin="round"
        />
      </svg>
    );
  }

  // Fig. 3 / Fig. 5 / Fig. 7 / Fig. 8: Split-Wing Cursor Arrow whose exact apex (2, 2)
  // sits at (CURSOR_TIP_OFFSET_X_PX, CURSOR_TIP_OFFSET_Y_PX) = (-26, -2).
  return (
    <svg
      width="24"
      height="24"
      viewBox="0 0 24 24"
      aria-hidden="true"
      style={{
        position: "absolute",
        left: CURSOR_TIP_OFFSET_X_PX - 2,
        top: CURSOR_TIP_OFFSET_Y_PX - 2,
        zIndex: 1,
        pointerEvents: "none",
        filter: "drop-shadow(0 1.5px 2.6px rgba(0, 0, 0, 0.50))",
      }}
    >
      {/* Left wing along central spine: fills #a3a3a3 when Left Button is held (Fig. 8) */}
      <path
        d="M 2 2 L 3.4 21.4 L 10.5 15.0 Z"
        fill={leftPressed ? "#a3a3a3" : "#FFFFFF"}
      />
      {/* Right wing along central spine: fills #a3a3a3 when Right Button is held (Fig. 7) */}
      <path
        d="M 2 2 L 10.5 15.0 L 20.2 11.4 Z"
        fill={rightPressed ? "#a3a3a3" : "#FFFFFF"}
      />
      {/* Spine & outer contour so both wings remain crisp on pure white and pure black remote desktops */}
      <line
        x1="2"
        y1="2"
        x2="10.5"
        y2="15.0"
        stroke="#737373"
        strokeWidth="1.05"
        strokeLinecap="round"
      />
      <path
        d="M 2 2 L 3.4 21.4 L 10.5 15.0 L 20.2 11.4 Z"
        fill="none"
        stroke="#404040"
        strokeWidth="1.4"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function TouchVirtualMouseOverlay({
  t,
  visible,
  isLandscapeStage,
  cssRotated90,
  pointerSpeed,
  bottomObstaclePx = 0,
  stageWrapRef,
  stageBoxRef,
  viewportLiveRef,
  onApplyEdgeViewportPan,
  onPointerEvent,
  onWheelDelta2D,
  backInterceptorRef,
}: TouchVirtualMouseOverlayProps) {
  const [mode, setMode] = useState<TouchVirtualMouseMode>("silent");
  const [silentDragging, setSilentDragging] = useState(false);
  const [palmActive, setPalmActive] = useState(false);
  const [pressedMask, setPressedMask] = useState(0);
  const [crossHighlightMask, setCrossHighlightMask] = useState<number>(0);
  const [crossOffset, setCrossOffset] = useState<{ left: number; top: number }>({
    left: (MOUSE_BODY_WIDTH_PX - CROSS_PAD_SIZE_PX) / 2,
    top: (MOUSE_BODY_HEIGHT_PX - CROSS_PAD_SIZE_PX) / 2,
  });

  const modeRef = useRef<TouchVirtualMouseMode>("silent");
  modeRef.current = mode;

  const layoutRef = useRef<TouchVirtualMouseSavedLayout>(loadTouchVirtualMouseLayout());
  const safeProbeRef = useRef<HTMLDivElement | null>(null);
  const silentDomRef = useRef<HTMLButtonElement | null>(null);
  const activeClusterDomRef = useRef<HTMLDivElement | null>(null);
  const panelDomRef = useRef<HTMLDivElement | null>(null);
  const crossDomRef = useRef<HTMLDivElement | null>(null);
  const crossPuckDomRef = useRef<HTMLDivElement | null>(null);

  const silentPosRef = useRef<{ leftPx: number; topPx: number }>({ leftPx: 300, topPx: 260 });
  const mousePosRef = useRef<{ leftPx: number; topPx: number }>({ leftPx: 220, topPx: 240 });
  const heldButtonsMaskRef = useRef<number>(0);
  const lastNormRef = useRef<{ nx: number; ny: number }>({ nx: 0.5, ny: 0.5 });
  const didEdgePanDuringDragRef = useRef<boolean>(false);
  const lastExclusionSyncMsRef = useRef<number>(0);

  const silentGestureRef = useRef<{
    active: boolean;
    pointerId: number;
    startClientX: number;
    startClientY: number;
    startLeft: number;
    startTop: number;
    startTime: number;
    repositioning: boolean;
    timerId: number | null;
  }>({
    active: false,
    pointerId: -1,
    startClientX: 0,
    startClientY: 0,
    startLeft: 0,
    startTop: 0,
    startTime: 0,
    repositioning: false,
    timerId: null,
  });

  const bodyContacts = useRef(new Map<number, {
    mask: number; x: number; y: number; startX: number; startY: number; dragging: boolean; slop: number;
  }>());
  const driver = useRef<number | null>(null);
  const edgeTimer = useRef<number | undefined>(undefined);
  const edgeStep = useRef({ x: 0, y: 0 });
  const wheelGestureRef = useRef<{ pointerId: number; x: number; y: number } | null>(null);
  const wheelTimer = useRef<number | undefined>(undefined);
  const crossVecRef = useRef<WheelCrossVector>({
    puckX: 0, puckY: 0, wheelDx: 0, wheelDy: 0, activeDir: null,
  });

  const onWheelDelta2DRef = useRef(onWheelDelta2D);
  onWheelDelta2DRef.current = onWheelDelta2D;
  const onPointerEventRef = useRef(onPointerEvent);
  onPointerEventRef.current = onPointerEvent;
  const onApplyEdgeViewportPanRef = useRef(onApplyEdgeViewportPan);
  onApplyEdgeViewportPanRef.current = onApplyEdgeViewportPan;

  const orientKey = isLandscapeStage ? "landscape" : "portrait";

  const readContainerBounds = useCallback((): VirtualMouseContainerBounds => {
    const isCssRot = cssRotated90 === 90 || cssRotated90 === -90 || cssRotated90 === true;
    const wrapEl = stageWrapRef.current;
    let wrapWidth = 390;
    let wrapHeight = 844;
    if (wrapEl) {
      if (wrapEl.clientWidth > 0 && wrapEl.clientHeight > 0) {
        wrapWidth = wrapEl.clientWidth;
        wrapHeight = wrapEl.clientHeight;
      } else {
        const r = wrapEl.getBoundingClientRect();
        wrapWidth = Math.max(1, isCssRot ? r.height : r.width);
        wrapHeight = Math.max(1, isCssRot ? r.width : r.height);
      }
    } else if (typeof window !== "undefined") {
      wrapWidth = Math.max(1, isCssRot ? window.innerHeight : window.innerWidth);
      wrapHeight = Math.max(1, isCssRot ? window.innerWidth : window.innerHeight);
    }

    let safeTop = 0;
    let safeRight = 0;
    let safeBottom = 0;
    let safeLeft = 0;
    const probeEl = safeProbeRef.current;
    if (probeEl && typeof window !== "undefined") {
      const cs = window.getComputedStyle(probeEl);
      safeTop = parseFloat(cs.paddingTop) || 0;
      safeRight = parseFloat(cs.paddingRight) || 0;
      safeBottom = parseFloat(cs.paddingBottom) || 0;
      safeLeft = parseFloat(cs.paddingLeft) || 0;
    }

    let rightRailWidth = isLandscapeStage ? 68 : 0;
    let bottomBarHeight = isLandscapeStage ? 0 : 54;
    if (typeof document !== "undefined") {
      const stageMain =
        wrapEl?.closest(".kr-stage-main") ?? document.querySelector(".kr-stage-main");
      const barEl = stageMain?.querySelector(".kr-kuku-bottom-bar");
      if (!barEl || barEl.classList.contains("auto-hidden")) {
        rightRailWidth = isLandscapeStage ? 28 : 0;
        bottomBarHeight = isLandscapeStage ? 0 : 8;
      }
    }
    if (bottomObstaclePx > 0) {
      bottomBarHeight = Math.max(bottomBarHeight, Math.round(bottomObstaclePx));
      if (isLandscapeStage) {
        rightRailWidth = Math.min(rightRailWidth, 12);
      }
    }

    return {
      wrapWidth,
      wrapHeight,
      safeLeft,
      safeTop,
      safeRight,
      safeBottom,
      rightRailWidth,
      bottomBarHeight,
    };
  }, [stageWrapRef, cssRotated90, isLandscapeStage, bottomObstaclePx]);

  const syncDomTransforms = useCallback((bounds: VirtualMouseContainerBounds) => {
    if (silentDomRef.current) {
      const p = silentPosRef.current;
      silentDomRef.current.style.transform = `translate3d(${p.leftPx}px, ${p.topPx}px, 0)`;
    }
    if (activeClusterDomRef.current) {
      const p = mousePosRef.current;
      activeClusterDomRef.current.style.transform = `translate3d(${p.leftPx}px, ${p.topPx}px, 0)`;
      if (panelDomRef.current) {
        const panel = clampMousePanelPos(p.leftPx, p.topPx, bounds);
        panelDomRef.current.style.transform =
          `translate3d(${panel.leftPx - p.leftPx}px, ${panel.topPx - p.topPx}px, 0)`;
      }
    }
  }, []);

  const computeClampedCrossOffset = useCallback(
    (
      bodyLeft: number,
      bodyTop: number,
      bounds: VirtualMouseContainerBounds
    ): { left: number; top: number } => {
      const idealWrapLeft =
        bodyLeft + (MOUSE_BODY_WIDTH_PX - CROSS_PAD_SIZE_PX) / 2;
      const idealWrapTop =
        bodyTop + (MOUSE_BODY_HEIGHT_PX - CROSS_PAD_SIZE_PX) / 2;
      const minWrapLeft = Math.max(4, bounds.safeLeft + 4);
      const maxWrapLeft = Math.max(
        minWrapLeft,
        bounds.wrapWidth -
          bounds.safeRight -
          bounds.rightRailWidth -
          CROSS_PAD_SIZE_PX -
          4
      );
      const minWrapTop = Math.max(4, bounds.safeTop + 4);
      const maxWrapTop = Math.max(
        minWrapTop,
        bounds.wrapHeight -
          bounds.safeBottom -
          bounds.bottomBarHeight -
          CROSS_PAD_SIZE_PX -
          4
      );
      const clampedWrapLeft = Math.min(
        maxWrapLeft,
        Math.max(minWrapLeft, idealWrapLeft)
      );
      const clampedWrapTop = Math.min(
        maxWrapTop,
        Math.max(minWrapTop, idealWrapTop)
      );
      return {
        left: clampedWrapLeft - bodyLeft,
        top: clampedWrapTop - bodyTop,
      };
    },
    []
  );

  const syncAndroidExclusionNow = useCallback(
    (force = false) => {
      if (!visible) {
        clearAndroidGestureExclusion();
        return;
      }
      const now = typeof performance !== "undefined" ? performance.now() : Date.now();
      if (!force && now - lastExclusionSyncMsRef.current < 70) return;
      lastExclusionSyncMsRef.current = now;

      const activeEl =
        modeRef.current === "silent"
          ? silentDomRef.current
          : modeRef.current === "wheel_cross"
          ? crossDomRef.current ?? activeClusterDomRef.current
          : panelDomRef.current ?? activeClusterDomRef.current;
      updateAndroidGestureExclusionForElement(activeEl);
    },
    [visible]
  );

  const projectCurrentTipNorm = useCallback(
    (): { nx: number; ny: number } => {
      const wrapEl = stageWrapRef.current;
      const stageEl = stageBoxRef.current ?? wrapEl;
      if (!wrapEl || !stageEl) {
        return lastNormRef.current;
      }
      const wrapRect = wrapEl.getBoundingClientRect();
      const stageRect = stageEl.getBoundingClientRect();
      const vp = viewportLiveRef.current;
      const norm = resolveCursorTipRemoteNorm(
        mousePosRef.current.leftPx,
        mousePosRef.current.topPx,
        wrapRect,
        stageRect,
        bottomObstaclePx > 0 ? vp : resetZoom1EdgePan(vp),
        cssRotated90
      );
      lastNormRef.current = norm;
      return norm;
    },
    [stageWrapRef, stageBoxRef, viewportLiveRef, cssRotated90, bottomObstaclePx]
  );

  const saveCurrentSilentRatio = useCallback(() => {
    const bounds = readContainerBounds();
    const ratio = silentButtonPosToRatio(
      silentPosRef.current.leftPx,
      silentPosRef.current.topPx,
      bounds
    );
    const nextLayout: TouchVirtualMouseSavedLayout = {
      ...layoutRef.current,
      [orientKey]: {
        ...layoutRef.current[orientKey],
        silent: ratio,
      },
    };
    layoutRef.current = nextLayout;
    saveTouchVirtualMouseLayout(nextLayout);
  }, [readContainerBounds, orientKey]);

  const saveCurrentExpandedRatio = useCallback(() => {
    const bounds = readContainerBounds();
    const ratio = expandedMousePosToRatio(
      mousePosRef.current.leftPx,
      mousePosRef.current.topPx,
      bounds
    );
    const nextLayout: TouchVirtualMouseSavedLayout = {
      ...layoutRef.current,
      [orientKey]: {
        ...layoutRef.current[orientKey],
        expanded: ratio,
      },
    };
    layoutRef.current = nextLayout;
    saveTouchVirtualMouseLayout(nextLayout);
  }, [readContainerBounds, orientKey]);

  const stopEdge = useCallback(() => {
    window.clearTimeout(edgeTimer.current);
    edgeTimer.current = undefined;
    edgeStep.current = { x: 0, y: 0 };
  }, []);

  const stopWheel = useCallback(() => {
    window.clearTimeout(wheelTimer.current);
    wheelTimer.current = undefined;
    wheelGestureRef.current = null;
    crossVecRef.current = { puckX: 0, puckY: 0, wheelDx: 0, wheelDy: 0, activeDir: null };
    setCrossHighlightMask(0);
    if (modeRef.current === "wheel_cross") setMode("expanded");
  }, []);

  const releaseAllActiveInteractions = useCallback(() => {
    stopEdge();
    stopWheel();
    const silent = silentGestureRef.current;
    if (silent.timerId !== null) window.clearTimeout(silent.timerId);
    silent.timerId = null;
    silent.active = false;
    silent.repositioning = false;
    bodyContacts.current.clear();
    driver.current = null;
    if (heldButtonsMaskRef.current !== 0) {
      heldButtonsMaskRef.current = 0;
      const { nx, ny } = lastNormRef.current;
      onPointerEventRef.current(0, nx, ny);
    }
    if (didEdgePanDuringDragRef.current) {
      onApplyEdgeViewportPanRef.current?.(viewportLiveRef.current, true);
      didEdgePanDuringDragRef.current = false;
    }
    setSilentDragging(false);
    setPalmActive(false);
    setPressedMask(0);
  }, [stopEdge, stopWheel, viewportLiveRef]);

  const applyMouseTranslation = useCallback(function translate(dx: number, dy: number) {
    const wrapEl = stageWrapRef.current;
    const stageEl = stageBoxRef.current ?? wrapEl;
    if (!wrapEl || !stageEl || modeRef.current !== "expanded") {
      stopEdge();
      return;
    }
    const bounds = readContainerBounds();
    const wrapRect = wrapEl.getBoundingClientRect();
    const stageRect = stageEl.getBoundingClientRect();
    if (!stageRect.width || !stageRect.height || !wrapRect.width || !wrapRect.height) {
      stopEdge();
      return;
    }
    const viewport = viewportLiveRef.current;
    const tipBounds = bottomObstaclePx > bounds.safeBottom ? { ...bounds, safeBottom: bottomObstaclePx } : bounds;
    const geometry = { viewport, bounds: tipBounds, wrapRect, stageRect, cssRotated90 };
    const bodyLeftPx = mousePosRef.current.leftPx + dx;
    const bodyTopPx = mousePosRef.current.topPx + dy;
    const panel = clampMousePanelPos(bodyLeftPx, bodyTopPx, bounds);
    // Only the part of this stroke beyond the panel can pan the video.
    // A parked tip may already be past the panel when the finger reverses.
    const overflow = (d: number, excess: number) =>
      d > 0 ? Math.min(d, Math.max(0, excess)) : Math.max(d, Math.min(0, excess));
    const overflowDxPx = overflow(dx, bodyLeftPx - panel.leftPx);
    const overflowDyPx = overflow(dy, bodyTopPx - panel.topPx);
    const next = bottomObstaclePx > 0 && viewport.zoom <= 1.005
      ? viewport // Keep the keyboard's temporary clearance.
      : computeVirtualMouseEdgePan({ ...geometry, bodyLeftPx, bodyTopPx, overflowDxPx, overflowDyPx });
    const movedX = Math.abs(next.panX - viewport.panX) > 1e-7;
    const movedY = Math.abs(next.panY - viewport.panY) > 1e-7;
    if (movedX || movedY) {
      didEdgePanDuringDragRef.current = next.zoom > 1.005;
      onApplyEdgeViewportPanRef.current?.(next, next.zoom <= 1.005);
    }
    // Pan consumes part of the motion. The remaining distance moves the tip
    // independently of the panel once the viewport reaches its limit.
    const width = cssRotated90 ? stageRect.height : stageRect.width;
    const height = cssRotated90 ? stageRect.width : stageRect.height;
    const pos = clampMouseToVideo({ ...geometry, viewport: next,
      bodyLeftPx: bodyLeftPx + (next.panX - viewport.panX) * width * next.zoom,
      bodyTopPx: bodyTopPx + (next.panY - viewport.panY) * height * next.zoom,
    });
    mousePosRef.current = pos;
    syncDomTransforms(bounds);
    const norm = resolveCursorTipRemoteNorm(pos.leftPx, pos.topPx, wrapRect, stageRect, next, cssRotated90);
    lastNormRef.current = norm;
    onPointerEventRef.current(heldButtonsMaskRef.current, norm.nx, norm.ny);
    syncAndroidExclusionNow(false);

    // One scheduled step at most. New input replaces the direction rather than
    // enqueueing more work. A reverse stroke, release or exhausted axis stops it.
    if (driver.current === null || next.zoom <= 1.005 || (!movedX && !movedY)) {
      stopEdge();
      return;
    }
    const step = 10 / (window.devicePixelRatio || 1);
    edgeStep.current = {
      x: movedX ? Math.sign(overflowDxPx) * step : 0,
      y: movedY ? Math.sign(overflowDyPx) * step : 0,
    };
    if (edgeTimer.current === undefined) {
      edgeTimer.current = window.setTimeout(() => {
        edgeTimer.current = undefined;
        if (driver.current !== null) translate(edgeStep.current.x, edgeStep.current.y);
      }, 50);
    }
  }, [readContainerBounds, stageWrapRef, stageBoxRef, viewportLiveRef, cssRotated90,
    bottomObstaclePx, syncAndroidExclusionNow, syncDomTransforms, stopEdge]);

  const collapseToSilent = useCallback(() => {
    releaseAllActiveInteractions();
    const curVp = viewportLiveRef.current;
    if (
      curVp &&
      curVp.zoom <= 1.005 &&
      (Math.abs(curVp.panX) > 0.001 || Math.abs(curVp.panY) > 0.001)
    ) {
      onApplyEdgeViewportPanRef.current?.(resetZoom1EdgePan(curVp), true);
    }
    setMode("silent");
    triggerHapticSafe("light");
  }, [releaseAllActiveInteractions, viewportLiveRef]);

  const expandFromSilent = useCallback(() => {
    const bounds = readContainerBounds();
    const expPos = ratioToExpandedMousePos(layoutRef.current[orientKey].expanded, bounds);
    mousePosRef.current = expPos;
    setMode("expanded");
    triggerHapticSafe("light");
    syncAndroidExclusionNow(true);
  }, [readContainerBounds, orientKey, syncAndroidExclusionNow]);

  useLayoutEffect(() => {
    if (!visible) return;
    const bounds = readContainerBounds();
    silentPosRef.current = ratioToSilentButtonPos(
      layoutRef.current[orientKey].silent,
      bounds
    );
    mousePosRef.current = ratioToExpandedMousePos(
      layoutRef.current[orientKey].expanded,
      bounds
    );
    setCrossOffset(
      computeClampedCrossOffset(
        mousePosRef.current.leftPx,
        mousePosRef.current.topPx,
        bounds
      )
    );
    syncDomTransforms(bounds);
    syncAndroidExclusionNow(true);
  }, [
    visible,
    orientKey,
    cssRotated90,
    readContainerBounds,
    computeClampedCrossOffset,
    syncDomTransforms,
    syncAndroidExclusionNow,
  ]);

  // Sync DOM transforms and Android gesture exclusion whenever mode switches.
  useLayoutEffect(() => {
    if (!visible) {
      clearAndroidGestureExclusion();
      return;
    }
    if (mode === "expanded" && !bodyContacts.current.size) applyMouseTranslation(0, 0);
    const bounds = readContainerBounds();
    if (mode === "wheel_cross") {
      setCrossOffset(
        computeClampedCrossOffset(
          mousePosRef.current.leftPx,
          mousePosRef.current.topPx,
          bounds
        )
      );
    }
    syncDomTransforms(bounds);
    syncAndroidExclusionNow(true);
  }, [
    visible,
    mode,
    applyMouseTranslation,
    readContainerBounds,
    computeClampedCrossOffset,
    syncDomTransforms,
    syncAndroidExclusionNow,
  ]);

  // Re-clamp positions on viewport / foldable window metrics resize.
  useEffect(() => {
    if (!visible || typeof window === "undefined") return;
    const reclamp = () => {
      if (bodyContacts.current.size || wheelGestureRef.current) releaseAllActiveInteractions();
      const bounds = readContainerBounds();
      silentPosRef.current = clampSilentButtonPos(
        silentPosRef.current.leftPx,
        silentPosRef.current.topPx,
        bounds
      );
      mousePosRef.current = clampExpandedMousePos(
        mousePosRef.current.leftPx,
        mousePosRef.current.topPx,
        bounds
      );
      if (modeRef.current === "wheel_cross") {
        setCrossOffset(
          computeClampedCrossOffset(
            mousePosRef.current.leftPx,
            mousePosRef.current.topPx,
            bounds
          )
        );
      }
      syncDomTransforms(bounds);
      syncAndroidExclusionNow(true);
    };

    let ro: ResizeObserver | null = null;
    if (typeof ResizeObserver !== "undefined" && stageWrapRef.current) {
      ro = new ResizeObserver(reclamp);
      ro.observe(stageWrapRef.current);
    }
    const onOhosEvent = (ev: Event) => {
      const detail = (
        ev as CustomEvent<{
          event?: string;
          type?: string;
          payload?: { foreground?: boolean };
        }>
      ).detail;
      const evName = detail?.event ?? detail?.type;
      if (evName === "ohos-window-metrics") {
        reclamp();
      }
    };
    window.addEventListener("resize", reclamp, { passive: true });
    window.addEventListener("kuku:ohos-event", onOhosEvent);
    return () => {
      ro?.disconnect();
      window.removeEventListener("resize", reclamp);
      window.removeEventListener("kuku:ohos-event", onOhosEvent);
    };
  }, [
    visible,
    stageWrapRef,
    releaseAllActiveInteractions,
    readContainerBounds,
    computeClampedCrossOffset,
    syncDomTransforms,
    syncAndroidExclusionNow,
  ]);

  // Cancel before the next target mounts so a stale timer cannot address that session.
  useLayoutEffect(() => {
    if (!visible) {
      releaseAllActiveInteractions();
      clearAndroidGestureExclusion();
      return;
    }
    if (typeof window === "undefined") return;

    const handleBlurOrPip = () => {
      releaseAllActiveInteractions();
    };
    const handleVisibilityChange = () => {
      if (typeof document !== "undefined" && document.hidden) {
        releaseAllActiveInteractions();
      }
    };
    const handleOhosLifecycle = (ev: Event) => {
      const detail = (
        ev as CustomEvent<{
          event?: string;
          type?: string;
          foreground?: boolean;
          payload?: { foreground?: boolean };
        }>
      ).detail;
      const evName = detail?.event ?? detail?.type;
      if (
        evName === "ohos-app-lifecycle" &&
        (detail?.payload?.foreground === false || detail?.foreground === false)
      ) {
        releaseAllActiveInteractions();
      }
    };

    window.addEventListener("blur", handleBlurOrPip);
    window.addEventListener("pagehide", handleBlurOrPip);
    window.addEventListener("kuku-system-pip", handleBlurOrPip);
    window.addEventListener("kuku:ohos-event", handleOhosLifecycle);
    document.addEventListener("visibilitychange", handleVisibilityChange);

    return () => {
      window.removeEventListener("blur", handleBlurOrPip);
      window.removeEventListener("pagehide", handleBlurOrPip);
      window.removeEventListener("kuku-system-pip", handleBlurOrPip);
      window.removeEventListener("kuku:ohos-event", handleOhosLifecycle);
      document.removeEventListener("visibilitychange", handleVisibilityChange);
      releaseAllActiveInteractions();
      clearAndroidGestureExclusion();
    };
  }, [visible, releaseAllActiveInteractions]);

  useEffect(() => {
    if (!backInterceptorRef || !visible || mode !== "wheel_cross") return;
    backInterceptorRef.current = () => { stopWheel(); return true; };
    return () => { backInterceptorRef.current = null; };
  }, [visible, mode, backInterceptorRef, stopWheel]);

  if (!visible) {
    return null;
  }

  // --- Fig. 2: Silent Circular Button Gesture Handlers ---
  const handleSilentPointerDown = (e: ReactPointerEvent<HTMLButtonElement>) => {
    e.stopPropagation();
    if (silentGestureRef.current.active) return;
    e.preventDefault();
    capturePointerSafe(e.currentTarget, e.pointerId);
    if (silentGestureRef.current.timerId !== null) {
      window.clearTimeout(silentGestureRef.current.timerId);
    }
    const timerId = window.setTimeout(() => {
      if (!silentGestureRef.current.active) return;
      silentGestureRef.current.repositioning = true;
      setSilentDragging(true);
      triggerHapticSafe("medium");
    }, 220);

    silentGestureRef.current = {
      active: true,
      pointerId: e.pointerId,
      startClientX: e.clientX,
      startClientY: e.clientY,
      startLeft: silentPosRef.current.leftPx,
      startTop: silentPosRef.current.topPx,
      startTime: performance.now(),
      repositioning: false,
      timerId,
    };
  };

  const handleSilentPointerMove = (e: ReactPointerEvent<HTMLButtonElement>) => {
    e.stopPropagation();
    const g = silentGestureRef.current;
    if (!g.active || g.pointerId !== e.pointerId) return;
    const delta = computeToggleMoveDelta(
      e.clientX - g.startClientX,
      e.clientY - g.startClientY,
      cssRotated90
    );
    const dist = Math.hypot(delta.dx, delta.dy);
    if (!g.repositioning && dist >= 8) {
      if (g.timerId !== null) {
        window.clearTimeout(g.timerId);
        g.timerId = null;
      }
      g.repositioning = true;
      setSilentDragging(true);
      triggerHapticSafe("light");
    }
    if (g.repositioning) {
      const bounds = readContainerBounds();
      const clamped = clampSilentButtonPos(
        g.startLeft + delta.dx,
        g.startTop + delta.dy,
        bounds
      );
      silentPosRef.current = clamped;
      if (silentDomRef.current) {
        silentDomRef.current.style.transform = `translate3d(${clamped.leftPx}px, ${clamped.topPx}px, 0)`;
      }
      syncAndroidExclusionNow(false);
    }
  };

  const handleSilentPointerEnd = (
    e: ReactPointerEvent<HTMLButtonElement>,
    cancelled: boolean
  ) => {
    e.stopPropagation();
    const g = silentGestureRef.current;
    if (!g.active || g.pointerId !== e.pointerId) return;
    if (g.timerId !== null) {
      window.clearTimeout(g.timerId);
      g.timerId = null;
    }
    const elapsed = performance.now() - g.startTime;
    const delta = computeToggleMoveDelta(
      e.clientX - g.startClientX,
      e.clientY - g.startClientY,
      cssRotated90
    );
    const dist = Math.hypot(delta.dx, delta.dy);
    const wasRepositioning = g.repositioning;
    g.active = false;
    g.repositioning = false;
    setSilentDragging(false);

    if (cancelled) return;
    if (wasRepositioning) {
      saveCurrentSilentRatio();
      syncAndroidExclusionNow(true);
    } else if (dist < 8 && elapsed < 240) {
      expandFromSilent();
    }
  };

  // A single driver controls translation. The palm can take over a held
  // button drag and hand it back without replaying either contact's travel.
  const bodyDown = (e: ReactPointerEvent<HTMLButtonElement>, mask: number) => {
    e.stopPropagation();
    e.preventDefault();
    if (wheelGestureRef.current || bodyContacts.current.has(e.pointerId)) return;
    capturePointerSafe(e.currentTarget, e.pointerId);
    stopEdge();
    bodyContacts.current.set(e.pointerId, {
      mask, x: e.clientX, y: e.clientY, startX: e.clientX, startY: e.clientY,
      slop: touchMetrics().slop, dragging: mask === 0,
    });
    if (!mask || driver.current === null) driver.current = e.pointerId;
    if (mask) {
      heldButtonsMaskRef.current |= mask;
      setPressedMask(heldButtonsMaskRef.current);
      triggerHapticSafe("light");
      const norm = projectCurrentTipNorm();
      onPointerEvent(heldButtonsMaskRef.current, norm.nx, norm.ny);
    } else setPalmActive(true);
  };

  const bodyMove = (e: ReactPointerEvent<HTMLButtonElement>) => {
    e.stopPropagation();
    const c = bodyContacts.current.get(e.pointerId);
    if (!c) return;
    const { dx, dy } = computePalmQuickDragDelta(e.clientX - c.x, e.clientY - c.y, pointerSpeed, cssRotated90);
    c.x = e.clientX;
    c.y = e.clientY;
    if (driver.current !== e.pointerId) return;
    if (!c.dragging) {
      if (Math.hypot(c.x - c.startX, c.y - c.startY) > c.slop) c.dragging = true;
      return; // Establish a fresh baseline when the button becomes a drag.
    }
    if (dx || dy) applyMouseTranslation(dx, dy);
  };

  const bodyEnd = (e: ReactPointerEvent<HTMLButtonElement>) => {
    e.stopPropagation();
    const contacts = bodyContacts.current;
    const c = contacts.get(e.pointerId);
    if (!c) return;
    if (e.type === "pointercancel" || e.type === "lostpointercapture") {
      releaseAllActiveInteractions();
      return;
    }
    contacts.delete(e.pointerId);
    if (driver.current === e.pointerId) {
      stopEdge();
      driver.current = contacts.keys().next().value ?? null;
      const successor = driver.current !== null && contacts.get(driver.current);
      if (successor) {
        successor.startX = successor.x;
        successor.startY = successor.y;
        successor.dragging = true;
      }
    }
    let buttons = 0;
    let palm = false;
    for (const active of contacts.values()) {
      buttons |= active.mask;
      if (!active.mask) palm = true;
    }
    // If a drag changes fingers, keep its button down until the palm lifts.
    if (c.mask && c.dragging && palm) {
      const next = [...contacts.values()].find(active => !active.mask);
      if (next) {
        next.mask = c.mask;
        buttons |= c.mask;
      }
    }
    setPalmActive(palm);
    if (buttons !== heldButtonsMaskRef.current) {
      heldButtonsMaskRef.current = buttons;
      setPressedMask(buttons);
      const norm = projectCurrentTipNorm();
      onPointerEvent(buttons, norm.nx, norm.ny);
    }
    if (!contacts.size) {
      saveCurrentExpandedRatio();
      if (didEdgePanDuringDragRef.current) {
        didEdgePanDuringDragRef.current = false;
        onApplyEdgeViewportPanRef.current?.(viewportLiveRef.current, true);
      }
      syncAndroidExclusionNow(true);
    }
  };

  const bodyEvents = (mask: number) => ({
    onPointerDown: (e: ReactPointerEvent<HTMLButtonElement>) => bodyDown(e, mask),
    onPointerMove: bodyMove, onPointerUp: bodyEnd, onPointerCancel: bodyEnd, onLostPointerCapture: bodyEnd,
  });

  const wheelDown = (e: ReactPointerEvent<HTMLButtonElement>) => {
    e.stopPropagation();
    e.preventDefault();
    if (bodyContacts.current.size || wheelGestureRef.current) return;
    capturePointerSafe(activeClusterDomRef.current, e.pointerId);
    const norm = projectCurrentTipNorm();
    onPointerEvent(0, norm.nx, norm.ny);
    wheelGestureRef.current = { pointerId: e.pointerId, x: e.clientX, y: e.clientY };
    setMode("wheel_cross");
    triggerHapticSafe("light");
  };

  const wheelMove = (e: ReactPointerEvent<HTMLDivElement>) => {
    const w = wheelGestureRef.current;
    if (!w || w.pointerId !== e.pointerId) return;
    e.stopPropagation();
    const vec = computeWheelCrossVector(e.clientX - w.x, e.clientY - w.y, cssRotated90, crossVecRef.current);
    crossVecRef.current = vec;
    if (crossPuckDomRef.current) {
      crossPuckDomRef.current.style.transform = `translate3d(${vec.puckX}px,${vec.puckY}px,0)`;
    }
    setCrossHighlightMask(vec.activeDir ? { up: 1, down: 2, left: 4, right: 8 }[vec.activeDir] : 0);
    if (!vec.activeDir) {
      window.clearTimeout(wheelTimer.current);
      wheelTimer.current = undefined;
    } else if (wheelTimer.current === undefined) {
      const tick = () => {
        wheelTimer.current = undefined;
        const { wheelDx, wheelDy } = crossVecRef.current;
        if (!wheelGestureRef.current || (!wheelDx && !wheelDy)) return;
        onWheelDelta2DRef.current(wheelDx, wheelDy);
        wheelTimer.current = window.setTimeout(tick, 50);
      };
      tick();
    }
  };
  const wheelEnd = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (e.pointerId !== wheelGestureRef.current?.pointerId) return;
    e.stopPropagation();
    stopWheel();
  };

  const upBright = (crossHighlightMask & 1) !== 0;
  const downBright = (crossHighlightMask & 2) !== 0;
  const leftBright = (crossHighlightMask & 4) !== 0;
  const rightBright = (crossHighlightMask & 8) !== 0;

  return (
    <div
      className="kr-touch-vmouse-overlay kr-touch-vmouse-layer"
      aria-label={t("kuku.virtualMouse")}
      onContextMenu={(e) => e.preventDefault()}
      style={{
        ...TOUCH_LOCK_STYLE,
        position: "absolute",
        inset: 0,
        pointerEvents: "none",
        zIndex: 24,
        overflow: "visible",
      }}
    >
      {/* Zero-size CSS safe-area probe resolving --kr-stage-safe-*, --kuku-safe-*, and env(safe-area-inset-*) */}
      <div
        ref={safeProbeRef}
        aria-hidden="true"
        style={{
          position: "absolute",
          left: 0,
          top: 0,
          width: 0,
          height: 0,
          visibility: "hidden",
          pointerEvents: "none",
          paddingTop:
            "var(--kr-stage-safe-top, max(var(--kuku-safe-top, 0px), var(--safe-top, 0px), env(safe-area-inset-top, 0px)))",
          paddingRight:
            "var(--kr-stage-safe-right, max(var(--kuku-safe-right, 0px), var(--safe-right, 0px), env(safe-area-inset-right, 0px)))",
          paddingBottom:
            "var(--kr-stage-safe-bottom, max(var(--kuku-safe-bottom, 0px), var(--safe-bottom, 0px), env(safe-area-inset-bottom, 0px)))",
          paddingLeft:
            "var(--kr-stage-safe-left, max(var(--kuku-safe-left, 0px), var(--safe-left, 0px), env(safe-area-inset-left, 0px)))",
        }}
      />

      {/* Collapsed mouse */}
      {mode === "silent" && (
        <Button variant="ghost" size="icon"
          ref={silentDomRef}
          type="button"
          aria-label={t("kuku.vmouseSilentExpandAria")}
          className="kr-kuku-floating-ctl kr-touch-vmouse-ctl"
          onContextMenu={(e) => e.preventDefault()}
          onPointerDown={handleSilentPointerDown}
          onPointerMove={handleSilentPointerMove}
          onPointerUp={(e) => handleSilentPointerEnd(e, false)}
          onPointerCancel={(e) => handleSilentPointerEnd(e, true)}
          onLostPointerCapture={(e) => handleSilentPointerEnd(e, true)}
          style={{
            ...TOUCH_LOCK_STYLE,
            position: "absolute",
            left: 0,
            top: 0,
            width: SILENT_FAB_SIZE_PX,
            height: SILENT_FAB_SIZE_PX,
            padding: 0,
            borderRadius: 999,
            background: "rgb(23 23 23 / .9)",
            border: "1px solid rgba(255, 255, 255, 0.24)",
            boxShadow: silentDragging
              ? "0 8px 22px rgba(0, 0, 0, 0.52), 0 0 0 2px rgb(255 255 255 / .6)"
              : "0 4px 14px rgba(0, 0, 0, 0.42)",
            backdropFilter: "blur(10px)",
            WebkitBackdropFilter: "blur(10px)",
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            pointerEvents: "auto",
            cursor: "pointer",
            willChange: "transform",
            transform: `translate3d(${silentPosRef.current.leftPx}px, ${silentPosRef.current.topPx}px, 0)`,
          }}
        >
          <Mouse className="size-6" color="#fafafa" aria-hidden="true" />
        </Button>
      )}

      {/* Persistent Active Cluster for Expanded Mouse (Fig. 3/4/5/7/8) & 4-Way Wheel Cross (Fig. 6) */}
      {mode !== "silent" && (
        <div
          ref={activeClusterDomRef}
          className="kr-kuku-floating-ctl"
          onContextMenu={(e) => e.preventDefault()}
          onPointerMove={wheelMove}
          onPointerUp={wheelEnd}
          onPointerCancel={wheelEnd}
          onLostPointerCapture={wheelEnd}
          style={{
            ...TOUCH_LOCK_STYLE,
            position: "absolute",
            left: 0,
            top: 0,
            width: MOUSE_BODY_WIDTH_PX,
            height: MOUSE_BODY_HEIGHT_PX,
            pointerEvents: "none",
            willChange: "transform",
            transform: `translate3d(${mousePosRef.current.leftPx}px, ${mousePosRef.current.topPx}px, 0)`,
          }}
        >
          {mode === "expanded" && (
            <>
              <SplitWingPointerGraphic
                showMoveCross={palmActive}
                leftPressed={Boolean(pressedMask & 1)}
                rightPressed={Boolean(pressedMask & 2)}
              />
              <div ref={panelDomRef} className="kr-mouse-body" onPointerDown={(e) => e.stopPropagation()}>
                <button type="button" aria-label={t("kuku.vmouseLeftBtnAria")}
                  aria-pressed={Boolean(pressedMask & 1)} {...bodyEvents(1)}>L</button>
                <button type="button" aria-label={t("kuku.vmouseWheelAria")} onPointerDown={wheelDown}>
                  <ArrowUpDown size={20} />
                </button>
                <button type="button" aria-label={t("kuku.vmouseRightBtnAria")}
                  aria-pressed={Boolean(pressedMask & 2)} {...bodyEvents(2)}>R</button>
                <button type="button" aria-label={t("kuku.vmousePalmDragAria")}
                  aria-pressed={palmActive} {...bodyEvents(0)}><Move size={20} /></button>
                <button type="button" aria-label={t("desk.mouseMiddle")}
                  aria-pressed={Boolean(pressedMask & 4)} {...bodyEvents(4)}>M</button>
                <button type="button" aria-label={t("kuku.vmouseCollapseAria")}
                  title={t("kuku.vmouseCollapseAria")}
                  onClick={(e) => { e.stopPropagation(); collapseToSilent(); }}>
                  <ChevronsDown size={20} />
                </button>
              </div>
            </>
          )}

          {/* Fig. 6: 132x132 4-Way Scroll Cross D-Pad */}
          {mode === "wheel_cross" && (
            <div
              ref={crossDomRef}
              role="group"
              aria-label={t("kuku.vmouseCrossPadAria")}
              onPointerDown={(e) => e.stopPropagation()}
              style={{
                ...TOUCH_LOCK_STYLE,
                position: "absolute",
                left: crossOffset.left,
                top: crossOffset.top,
                width: CROSS_PAD_SIZE_PX,
                height: CROSS_PAD_SIZE_PX,
                pointerEvents: "auto",
              }}
            >
              <svg
                width={CROSS_PAD_SIZE_PX}
                height={CROSS_PAD_SIZE_PX}
                viewBox={`0 0 ${CROSS_PAD_SIZE_PX} ${CROSS_PAD_SIZE_PX}`}
                fill="none"
                aria-hidden="true"
                style={{
                  position: "absolute",
                  left: 0,
                  top: 0,
                  pointerEvents: "none",
                  filter: "drop-shadow(0 10px 24px rgba(0, 0, 0, 0.45))",
                }}
              >
                {/* Outer gray halo ring + frosted #808080 body + inner crisp white ring */}
                <path
                  d={WHEEL_CROSS_PATH}
                  fill="rgb(82 82 82 / .9)"
                  stroke="rgb(38 38 38 / .94)"
                  strokeWidth="3.2"
                />
                <path
                  d={WHEEL_CROSS_PATH}
                  fill="none"
                  stroke="rgba(255, 255, 255, 0.72)"
                  strokeWidth="1.35"
                />

                {/* Hollow directional arrows on the 4 arms */}
                <polygon
                  points="66,14 73.5,25.5 58.5,25.5"
                  fill={upBright ? "rgb(38 38 38 / .72)" : "none"}
                  stroke={upBright ? "#FFFFFF" : "rgba(255, 255, 255, 0.72)"}
                  strokeWidth="1.75"
                  strokeLinejoin="round"
                />
                <polygon
                  points="66,118 58.5,106.5 73.5,106.5"
                  fill={downBright ? "rgb(38 38 38 / .72)" : "none"}
                  stroke={downBright ? "#FFFFFF" : "rgba(255, 255, 255, 0.72)"}
                  strokeWidth="1.75"
                  strokeLinejoin="round"
                />
                <polygon
                  points="14,66 25.5,58.5 25.5,73.5"
                  fill={leftBright ? "rgb(38 38 38 / .72)" : "none"}
                  stroke={leftBright ? "#FFFFFF" : "rgba(255, 255, 255, 0.72)"}
                  strokeWidth="1.75"
                  strokeLinejoin="round"
                />
                <polygon
                  points="118,66 106.5,73.5 106.5,58.5"
                  fill={rightBright ? "rgb(38 38 38 / .72)" : "none"}
                  stroke={rightBright ? "#FFFFFF" : "rgba(255, 255, 255, 0.72)"}
                  strokeWidth="1.75"
                  strokeLinejoin="round"
                />
              </svg>

              {/* 34px #a3a3a3 circular center joystick puck with 3px crisp white ring */}
              <div
                ref={crossPuckDomRef}
                aria-hidden="true"
                style={{
                  position: "absolute",
                  left: (CROSS_PAD_SIZE_PX - 34) / 2,
                  top: (CROSS_PAD_SIZE_PX - 34) / 2,
                  width: 34,
                  height: 34,
                  boxSizing: "border-box",
                  borderRadius: 999,
                  background: "#a3a3a3",
                  border: "3px solid #FFFFFF",
                  boxShadow: "0 3px 10px rgba(0, 0, 0, 0.36)",
                  pointerEvents: "none",
                  willChange: "transform",
                  transform: `translate3d(${crossVecRef.current.puckX}px, ${crossVecRef.current.puckY}px, 0)`,
                }}
              />
            </div>
          )}
        </div>
      )}
    </div>
  );
}
