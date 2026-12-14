import type { DesktopTouchMode } from "./kukuDesktopInput.ts";

export interface Point { x: number; y: number }
export type TouchSample = Point & { id: number; time: number };
type Contact = TouchSample & { start: TouchSample; travel: number; sampled: boolean };
type Single = "tap" | "move" | "pan" | "drag" | "hold" | "tail" | "blocked";
type Chord = "simple" | "touch" | "moving" | "holding" | "none";
type Pair = {
  first: TouchSample;
  second: TouchSample;
  chord: Chord;
  kind: "pending" | "wheel" | "zoom";
  observedAt: number | null;
  previousCenter: Point;
  previousSpan: number;
  allowScroll: boolean;
  pendingWheel?: { id: number; dx: number; dy: number };
};
export type GestureFeedback = "drag" | "scroll" | "right" | null;

/** All contact geometry is in local, orientation-corrected CSS pixels. */
export interface MouseSurface {
  mode: DesktopTouchMode;
  readOnly: boolean;
  mainButton: number;
  shortSide: number;
  held: () => number;
  cursor: () => Point;
  project: (p: Point, clamp: boolean) => Point | null;
  offset: (dx: number, dy: number) => Point;
  pointer: (p: Point, buttons: number, dragging: boolean) => void;
  wheel: (dx: number, dy: number) => void;
  canPan: boolean;
  pan: (dx: number, dy: number) => void;
  pinch: (factor: number, anchor: Point, dx: number, dy: number) => void;
  reveal: (p: Point) => void;
  commit: (settle?: boolean) => void;
  feedback: (state: GestureFeedback) => void;
  beforeRightClick: () => void;
}

const TAP_MS = 300;
const CLICK_HOLD_MS = 80;
const distance = (a: Point, b: Point) => Math.hypot(b.x - a.x, b.y - a.y);
const deviation = (a: Point, b: Point) => Math.max(Math.abs(b.x - a.x), Math.abs(b.y - a.y));
const center = (a: Point, b: Point) => ({ x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 });
const quick = (t: number) => t >= 0 && t < TAP_MS;

// Read once at contact start, never cross the WebView bridge for each MOVE.
export function touchMetrics() {
  const fallback = { slop: 8, halfSlop: 4, controlHold: 500 };
  if (typeof window === "undefined") return fallback;
  try {
    const ui = (window as Window & {
      __KUKU_ANDROID_UI__?: { touchSlopPx?: () => number; controlLongPressMs?: () => number };
    }).__KUKU_ANDROID_UI__;
    const px = ui?.touchSlopPx?.() ?? 0;
    const ms = ui?.controlLongPressMs?.() ?? 0;
    return {
      slop: px > 0 ? px / (window.devicePixelRatio || 1) : fallback.slop,
      halfSlop: px > 0 ? Math.floor(px / 2) / (window.devicePixelRatio || 1) : fallback.halfSlop,
      controlHold: ms > 0 ? ms : fallback.controlHold,
    };
  } catch {
    return fallback;
  }
}

export function readMouseInsets(wrap: HTMLElement) {
  const root = wrap.closest(".kr-stage-main");
  const landscape = root?.classList.contains("kr-landscape-mode");
  const rail = root?.querySelector<HTMLElement>(".kr-kuku-bottom-bar:not(.auto-hidden)");
  const keys = root?.querySelector<HTMLElement>(".kr-kuku-edge-zones");
  const style = getComputedStyle(wrap);
  const safe = (side: string) => parseFloat(style.getPropertyValue("--kr-stage-safe-" + side)) ||
    parseFloat(style.getPropertyValue("--kuku-safe-" + side)) || 0;
  const left = Math.max(safe("left"), parseFloat(style.paddingLeft) || 0);
  const right = Math.max(safe("right"), parseFloat(style.paddingRight) || 0);
  return {
    top: Math.max(safe("top"), parseFloat(style.paddingTop) || 0),
    left: keys?.offsetWidth ? Math.max(left, keys.offsetLeft + keys.offsetWidth) : left,
    right: landscape && rail?.offsetWidth ? Math.max(right, wrap.clientWidth - rail.offsetLeft) : right,
    bottom: !landscape && rail?.offsetHeight ? Math.max(safe("bottom"), rail.offsetHeight) : safe("bottom"),
  };
}

function wheelAmount(d: number) {
  const physical = Math.abs(d) * (window.devicePixelRatio || 1);
  return Math.sign(d) * Math.ceil(physical * (physical < 20 ? 1 : physical < 40 ? 2 : 4));
}

/**
 * One recognizer per session. A hold owns one physical contact, whereas a
 * separate mouse button may stay down across any number of pointer strokes.
 */
export class MobileMouseGestures {
  private contacts = new Map<number, Contact>();
  private single: Single = "blocked";
  private pair: Pair | null = null;
  private surface: MouseSurface | null = null;
  private slop = 8;
  private halfSlop = 4;
  private button = 1;
  private down: Point | null = null;
  private holdTimer: number | undefined;
  private pulseTimer: number | undefined;
  private pulse: Point | null = null;
  private lastClick: { point: Point; screen: Point; time: number; button: number } | null = null;
  private pendingRight: number | null = null;
  private resumeZoom = false;
  private adjustedViewport = false;

  get active() { return this.contacts.size > 0; }
  get busy() { return this.active || this.pulse !== null; }
  get buttons() { return this.down ? this.button : 0; }

  private disarm() {
    window.clearTimeout(this.holdTimer);
    this.holdTimer = undefined;
  }

  private finishPulse() {
    window.clearTimeout(this.pulseTimer);
    this.pulseTimer = undefined;
    if (this.pulse && this.surface) {
      const p = this.pulse;
      this.pulse = null;
      this.surface.pointer(p, this.surface.held(), false);
      this.surface.feedback(null);
    }
  }

  private release() {
    if (!this.down || !this.surface) return;
    const p = this.down;
    this.down = null;
    this.surface.pointer(p, this.surface.held(), false);
    this.surface.feedback(null);
  }

  cancel() {
    this.disarm();
    this.finishPulse();
    this.release();
    if (this.active) {
      this.surface?.feedback(null);
      this.surface?.commit();
    }
    this.contacts.clear();
    this.surface = null;
    this.pair = null;
    this.single = "blocked";
    this.pendingRight = null;
    this.resumeZoom = false;
    this.adjustedViewport = false;
    this.lastClick = null;
  }

  // An explicit button owns the mask from here on. A finger on the canvas
  // may keep moving the cursor, but must never also click on lift.
  buttonChanged() {
    this.disarm();
    this.finishPulse();
    this.release();
    this.lastClick = null;
    this.pendingRight = null;
    if (this.pair) this.pair.chord = "none";
    if (this.active) this.single = this.surface?.mode === "trackpad" ? "move" : "blocked";
  }

  private click(io: MouseSurface, position: Point, button: number, tap?: Contact) {
    if (io.readOnly || io.held()) return;
    this.finishPulse();
    this.release();
    let p = position;
    const prev = this.lastClick;
    if (tap && prev && prev.button === button && quick(tap.time - prev.time) &&
        deviation(tap.start, prev.screen) <= this.slop) {
      p = prev.point;
    }
    this.lastClick = tap ? { point: p, screen: tap.start, time: tap.time, button } : null;
    if (button === 2) {
      io.beforeRightClick();
      io.feedback("right");
    }
    this.pulse = p;
    io.pointer(p, button, false);
    this.pulseTimer = window.setTimeout(() => this.finishPulse(), CLICK_HOLD_MS);
    if (tap) io.reveal(p);
  }

  private beginDrag(io: MouseSurface, contact: Contact, hold: boolean) {
    if (io.readOnly || io.held() || this.down) return;
    const p = io.mode === "trackpad" ? io.cursor() : io.project(contact.start, false);
    if (!p) {
      this.single = "blocked";
      return;
    }
    this.lastClick = null;
    this.single = hold ? "hold" : "drag";
    this.down = p;
    if (this.button === 2) io.beforeRightClick();
    io.pointer(p, this.button, true);
    io.feedback("drag");
  }

  private begin(io: MouseSurface, c: Contact) {
    this.button = io.mainButton;
    const metrics = touchMetrics();
    this.slop = metrics.slop;
    this.halfSlop = metrics.halfSlop;
    this.pendingRight = null;
    this.resumeZoom = false;
    this.adjustedViewport = false;
    this.single = io.readOnly ? "move" : io.held() ? (io.mode === "trackpad" ? "move" : "blocked") : "tap";
    if (this.single !== "tap") return;
    this.holdTimer = window.setTimeout(() => {
      this.holdTimer = undefined;
      if (this.contacts.size === 1 && this.contacts.get(c.id) === c &&
          this.single === "tap" && this.surface) {
        this.beginDrag(this.surface, c, true);
      }
    }, TAP_MS);
  }

  private addSecond(io: MouseSurface, primary: Contact, secondary: Contact) {
    this.disarm();
    this.lastClick = null;
    this.pendingRight = null;
    // A finger left on the glass keeps the scroll target and gesture. Rebase
    // both contacts without interpreting the new span as a pinch or right-click.
    const kind = this.single === "tail" ? "wheel" : this.resumeZoom ? "zoom" : "pending";
    let chord: Chord = "none";
    if (kind === "pending" && !io.readOnly && !io.held()) {
      if (this.single === "hold") chord = "holding";
      else if (this.single === "drag" || this.single === "pan" ||
               (io.mode === "trackpad" && primary.travel > this.slop)) chord = "moving";
      else if (this.single === "tap" && primary.travel <= this.halfSlop &&
               quick(secondary.time - primary.start.time)) {
        chord = io.mode === "trackpad" ? "simple" : "touch";
      }
    }
    if (this.single === "drag") this.release();
    const first = { x: primary.x, y: primary.y, id: primary.id, time: primary.time };
    const second = secondary.start;
    this.pair = {
      first, second, chord, kind, observedAt: null,
      previousCenter: center(first, second), previousSpan: distance(first, second),
      allowScroll: primary.travel <= this.slop,
    };
    this.resumeZoom = false;
  }

  private moveOne(io: MouseSurface, c: Contact, dx: number, dy: number, dt: number) {
    if (this.single === "blocked") return;
    if (this.single === "tail") {
      if (dt > 0 && Math.max(Math.abs(dx), Math.abs(dy)) * (window.devicePixelRatio || 1) * 1000 / dt >= 50) {
        this.scroll(io, dx, dy);
      }
      return;
    }
    if (this.pendingRight !== null) {
      if (c.travel <= this.halfSlop && quick(c.time - this.pendingRight)) return;
      this.pendingRight = null;
    }
    if (c.travel > this.halfSlop) this.disarm();
    if (this.single === "tap" && c.travel > this.slop) this.single = "move";
    if (this.single !== "tap") this.lastClick = null;

    if (io.mode === "trackpad" && !io.readOnly) {
      if (!c.sampled && !this.down && !io.held() && c.travel <= this.halfSlop) return;
      if (!dx && !dy) return;
      this.finishPulse();
      const target = io.offset(dx, dy);
      if (this.down) this.down = target;
      const mask = io.held() | this.buttons;
      io.pointer(target, mask, mask !== 0);
      return;
    }

    if (this.single === "pan") {
      io.pan(dx, dy);
      return;
    }
    if (!this.down) {
      if (distance(c, c.start) < this.slop) return;
      this.disarm();
      if (io.canPan || io.readOnly) {
        this.single = "pan";
        this.adjustedViewport = true;
        io.pan(c.x - c.start.x, c.y - c.start.y);
        return;
      }
      this.beginDrag(io, c, false);
    }
    if (this.down && (dx || dy)) {
      const target = io.project(c, true);
      if (target) {
        this.down = target;
        io.pointer(target, this.button, true);
      }
    }
  }

  private scroll(io: MouseSurface, dx: number, dy: number) {
    if (io.readOnly || (!dx && !dy)) return;
    // KRP negates horizontal wheel data on the Windows host.
    if (Math.abs(dx) > Math.abs(dy)) io.wheel(wheelAmount(dx), 0);
    else io.wheel(0, wheelAmount(dy));
  }

  // Android's two contacts arrive as separate PointerEvents. Use the longer
  // displacement of each pair, rather than doubling or averaging the motion.
  private queueWheel(io: MouseSurface, pair: Pair, id: number, dx: number, dy: number) {
    const prev = pair.pendingWheel;
    if (prev && prev.id !== id) {
      const stronger = Math.hypot(dx, dy) >= Math.hypot(prev.dx, prev.dy);
      this.scroll(io, stronger ? dx : prev.dx, stronger ? dy : prev.dy);
      pair.pendingWheel = undefined;
    } else {
      if (prev) this.scroll(io, prev.dx, prev.dy);
      pair.pendingWheel = { id, dx, dy };
    }
  }

  private movePair(io: MouseSurface, pair: Pair, contact: Contact, dx: number, dy: number) {
    if (io.held() || this.single === "blocked") return;
    const a = this.contacts.get(pair.first.id)!;
    const b = this.contacts.get(pair.second.id)!;
    if ((pair.chord === "simple" && a.travel > this.halfSlop) ||
        (pair.chord === "touch" && Math.max(a.travel, b.travel) > this.halfSlop) ||
        b.travel > this.slop) pair.chord = "none";

    if (this.single === "hold") {
      if (contact === a) this.moveOne(io, a, dx, dy, 0);
      return;
    }
    if (this.single === "tail") {
      // The parked finger may never send a matching MOVE. Deliver the new
      // stroke immediately and ignore tiny shifts of the parked finger.
      if (deviation(a, pair.first) <= this.halfSlop) {
        if (contact === b) this.scroll(io, dx, dy);
        return;
      }
      // Both fingers can drive the wheel again. Don't count a step twice
      // when the returning finger already sent it on its own.
      this.single = "move";
      if (b.sampled && a.time === b.time) return;
    }
    const mid = center(a, b);
    const span = distance(a, b);
    if (pair.kind === "pending") {
      pair.observedAt ??= contact.time;
      const elapsed = contact.time - pair.observedAt;
      const da = distance(a, pair.first);
      const db = distance(b, pair.second);
      const high = Math.max(da, db);
      const low = Math.min(da, db);
      if (high < this.slop && (elapsed < 50 || high <= this.halfSlop)) return;
      if (low < 1 && (high < this.slop || (high < io.shortSide / 5 && elapsed < 500))) return;
      const dot = (a.x - pair.first.x) * (b.x - pair.second.x) +
                  (a.y - pair.first.y) * (b.y - pair.second.y);
      // Two independent pointer streams arrive interleaved in a WebView.
      // Lock only once both directions are known or the pinch is unambiguous.
      const parallel = low >= 1 && dot >= 0.5 * da * db;
      if (parallel && !pair.allowScroll && !io.readOnly) return;
      pair.kind = parallel && !io.readOnly ? "wheel" : "zoom";
      pair.chord = "none";
      if (pair.kind === "wheel") {
        if (io.mode === "touch") {
          const target = io.project(mid, false);
          if (target) io.pointer(target, 0, false);
        }
        io.feedback("scroll");
        this.queueWheel(io, pair, a.id, a.x - pair.first.x, a.y - pair.first.y);
        this.queueWheel(io, pair, b.id, b.x - pair.second.x, b.y - pair.second.y);
        return;
      }
    }
    const mx = mid.x - pair.previousCenter.x;
    const my = mid.y - pair.previousCenter.y;
    if (pair.kind === "wheel") {
      this.queueWheel(io, pair, contact.id, dx, dy);
    } else {
      this.adjustedViewport = true;
      const factor = span > this.slop && pair.previousSpan > this.slop ? span / pair.previousSpan : 1;
      io.pinch(factor, pair.previousCenter, mx, my);
    }
    pair.previousCenter = mid;
    pair.previousSpan = span;
  }

  private liftPair(io: MouseSurface, pair: Pair, lifted: Contact) {
    if (pair.pendingWheel) this.scroll(io, pair.pendingWheel.dx, pair.pendingWheel.dy);
    const primary = this.contacts.get(pair.first.id)!;
    const secondary = this.contacts.get(pair.second.id)!;
    const secondUp = lifted === secondary;
    const remaining = secondUp ? primary : secondary;
    const shortSecond = quick(lifted.time - secondary.start.time);
    const inRange = secondary.travel <= this.slop;
    let right: Point | null = null;
    if (pair.chord === "simple" && primary.travel <= this.halfSlop && inRange) {
      this.pendingRight = primary.start.time;
    } else if (pair.chord === "touch" && Math.max(primary.travel, secondary.travel) <= this.halfSlop &&
               (!secondUp || shortSecond)) {
      right = io.project(primary.start, false);
    } else if (secondUp && shortSecond && inRange &&
               (pair.chord === "moving" || (pair.chord === "holding" && this.down))) {
      right = this.down ?? io.cursor();
    }
    if (right) this.click(io, right, 2);
    this.pair = null;
    if (this.single === "hold" && this.down) {
      if (secondUp) return;
      this.release();
    }
    this.resumeZoom = pair.kind === "zoom";
    this.single = pair.kind === "wheel" ? "tail" :
      right && io.mode === "touch" ? "blocked" : "move";
    remaining.start = { x: remaining.x, y: remaining.y, id: remaining.id, time: lifted.time };
    remaining.travel = 0;
    remaining.time = lifted.time;
    remaining.sampled = true;
  }

  handle(phase: "down" | "move" | "up" | "cancel", sample: TouchSample, io: MouseSurface) {
    const { id, x, y, time } = sample;
    if (phase === "cancel") {
      if (this.contacts.has(id)) this.cancel();
      return;
    }
    if (phase === "down") {
      if (this.contacts.has(id)) return;
      this.finishPulse();
      this.surface = io;
      const c: Contact = { ...sample, start: sample, travel: 0, sampled: false };
      this.contacts.set(id, c);
      if (this.contacts.size === 1) this.begin(io, c);
      else if (this.contacts.size === 2) this.addSecond(io, this.contacts.values().next().value!, c);
      else this.cancel(); // A third finger must never complete an old click.
      return;
    }
    const c = this.contacts.get(id);
    if (!c) return;
    this.surface = io;
    const dx = x - c.x;
    const dy = y - c.y;
    const dt = time - c.time;
    c.x = x;
    c.y = y;
    c.time = time;
    c.travel = Math.max(c.travel, deviation(c.start, c));
    if (phase === "move") {
      if (this.pair) this.movePair(io, this.pair, c, dx, dy);
      else this.moveOne(io, c, dx, dy, dt);
      c.sampled = true;
      return;
    }
    this.disarm();
    if (this.pair) {
      this.liftPair(io, this.pair, c);
    } else {
      if (this.down) {
        if (io.mode === "touch") this.down = io.project(c, true) ?? this.down;
        this.release();
      } else if (this.pendingRight !== null && quick(time - this.pendingRight) &&
                 c.travel <= this.halfSlop) {
        this.click(io, io.cursor(), 2);
      } else if (this.single === "tap" && quick(time - c.start.time) && c.travel <= this.slop) {
        const p = io.mode === "trackpad" ? io.cursor() : io.project(c.start, false);
        if (p) this.click(io, p, this.button, c);
      }
      if (!this.pulse) io.feedback(null);
      this.pendingRight = null;
      this.single = "blocked";
      io.commit(this.adjustedViewport);
      this.adjustedViewport = false;
    }
    this.contacts.delete(id);
  }
}
