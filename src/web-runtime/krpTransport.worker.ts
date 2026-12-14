/**
 * Dedicated Web Worker running the KRP v1 E2EE WebSocket client & multi-lane media demuxer
 * for `https://web-remote.kukuvm.com` (`docs/19-KUKU-WEB-REMOTE-CONTROLLER-ARCHITECTURE.md` §2).
 *
 * Offloads all `WebSocket` binary framing, `ChaCha20-Poly1305` AEAD sealing/opening, striped
 * `__media` lane binding, and `ZlibRgb565Delta` decompression off the React UI thread, forwarding
 * ready-to-render `LIVE_H264_PACKET_MAGIC` / RGBA / Audio / Cursor packets zero-copy over a
 * dedicated `MessagePort` directly to `App.tsx`'s `VirtualFrameSocket`.
 */
import type {
  ConnectedHostView,
  EntitlementPolicy,
  RemoteAppEntry,
  RemoteDisplayModesView,
  RemoteFilesListing,
  RemoteSessionLiveMeta,
  RemoteSystemTelemetry,
  RemoteTargetSummary,
  RemoteTerminalAttachedView,
  RemoteTerminalPollView,
  RemoteTerminalSummary,
  TerminalAccessVerifyView,
  TerminalEnvironmentView,
  TransportPathKind,
} from "../types/remote";
import { isLanEndpointAddr } from "../utils/lanTransport";
import {
  E2EE_INNER_BINARY,
  E2EE_INNER_TEXT,
  type KukuWebWasmKernel,
  loadKukuWebWasm,
} from "./wasmCryptoBridge";
import {
  createNativeWsWireSocket,
  HttpTunnelWireSocket,
  type HttpWireMode,
  type KrpWireSocket,
  parseHttpTunnelEndpoint,
  WIRE_OPEN,
} from "./httpTunnelSocket";

const LIVE_H264_PACKET_MAGIC = 0x34363248; // "H264" LE
const OP_CURSOR_SHAPE_SYNC = 0x08;
const OP_INPUT_ACK = 0x09;
const OP_INPUT_RELEASE_ALL = 0x0a;
const OP_VIDEO_FRAME = 0x10;
const OP_VIDEO_ACK = 0x11;
const OP_QOS_TELEMETRY = 0x12;
const OP_AUDIO_FRAME = 0x13;
const OP_TERM_DATA = 0x20;
const OP_TERM_RESIZE = 0x21;
const OP_TERM_ACK = 0x22;
const OP_TERM_SIGNAL = 0x23;
const DEFAULT_TERM_WINDOW_BYTES = 256 * 1024;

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

function cursorShapeToCss(shape: number, visible: boolean): string {
  if (shape === 13) return "none";
  if (!visible || shape === 12) return "default";
  return CURSOR_KIND_CSS_MAP[shape] ?? "default";
}

function bytesToBase64(bytes: Uint8Array): string {
  let binary = "";
  const step = 0x6000;
  for (let i = 0; i < bytes.byteLength; i += step) {
    const slice = bytes.subarray(i, Math.min(bytes.byteLength, i + step));
    for (let j = 0; j < slice.byteLength; j++) {
      binary += String.fromCharCode(slice[j]);
    }
  }
  return btoa(binary);
}

const textEncoder = new TextEncoder();
const textDecoder = new TextDecoder();

export interface WorkerConnectOptions {
  attemptId: string;
  wsUrl: string;
  viaRelay: boolean;
  transportKind: TransportPathKind;
  expectedHostId: string | null;
  pinnedHostPubkeyHex: string | null;
  clientName: string;
  clientPlatform: string;
  controllerDeviceId?: string;
  securityPin: string | null;
  accountToken: string | null;
  accountUserId: string | null;
  accountLease: Record<string, unknown> | null;
  controllerSeed32: number[];
  reconnectTicket: string | null;
  mediaLaneCount?: number;
  wireMode?: "auto" | "wss_only" | "https_stream" | "https_poll";
}

interface RpcWaiter {
  reqId: number;
  match: (ev: string, data: Record<string, unknown>) => boolean;
  resolve: (data: Record<string, unknown>) => void;
  reject: (err: Error) => void;
  timer: ReturnType<typeof setTimeout>;
}

interface TerminalRingState {
  chunks: Uint8Array[];
  latestOffset: number;
  lastAckedOffset: number;
  exitCode: number | null;
  exitReason: string | null;
}

interface WorkerHostSession {
  hostId: string;
  hostName: string;
  hostPlatform: string;
  addr: string;
  viaRelay: boolean;
  transportKind: TransportPathKind;
  rttMs: number;
  policy: EntitlementPolicy;
  targets: RemoteTargetSummary[];
  hostIdentityPubkeyHex: string | null;
  reconnectTicket: string | null;
  wasmSid: number;
  transcriptId: Uint8Array;
  ws: KrpWireSocket;
  wireTransportMode: "wss" | HttpWireMode;
  mediaSockets: KrpWireSocket[];
  framePorts: Set<MessagePort>;
  nextRpcReqId: number;
  waiters: Set<RpcWaiter>;
  latestKeyframePacket: ArrayBuffer | null;
  latestRgbaFramePacket: ArrayBuffer | null;
  latestFrameSeq: number;
  expectedVideoSeq: number;
  pendingVideoReorder: Map<number, { buf: ArrayBuffer; keyframe: boolean }>;
  videoReorderTimer: ReturnType<typeof setTimeout> | null;
  streamSubscribed: boolean;
  viewerSendsAcks: boolean;
  lastInputSentAtMs: number;
  lastPointerButtons: number;
  pendingAbsMove: { buttons: number; x: number; y: number } | null;
  pendingRelMove: { buttons: number; dx: number; dy: number } | null;
  pendingWheel: { lineUnits: number; dx: number; dy: number } | null;
  pendingVideoAck: Uint8Array | null;
  coalesceTimer: ReturnType<typeof setTimeout> | null;
  lastCoalesceFlushAtMs: number;
  cursorCss: string;
  cursorVisible: boolean;
  clipboardSeq: number;
  clipboardText: string | null;
  qosCaptureMs: number;
  qosEncodeMs: number;
  qosPacerMs: number;
  qosFecActive: boolean;
  qosQualityTier: number;
  qosSessionState: string;
  hasExplicitQuality: boolean;
  terminals: Map<number, TerminalRingState>;
  closed: boolean;
}

interface PendingAuthSession {
  attemptId: string;
  hostId: string;
  hostName: string;
  wasmSid: number;
  transcriptId: Uint8Array;
  ws: KrpWireSocket;
  submit: (pin: string, trustDevice: boolean) => void;
  cancel: () => void;
}

const activeSessions = new Map<string, WorkerHostSession>();
const pendingAuthByAttempt = new Map<string, PendingAuthSession>();

const workerScope = self as unknown as {
  postMessage(message: unknown, transfer?: Transferable[]): void;
  onmessage: ((ev: MessageEvent) => void) | null;
};

function postWorkerEvent(event: string, payload: unknown): void {
  workerScope.postMessage({ kind: "event", event, payload });
}

function buildMediaWsUrl(primaryUrl: string, laneIdx: number): string | null {
  try {
    const parsed = new URL(primaryUrl);
    if (
      !parsed.pathname.includes("/v1/relay/") &&
      !parsed.pathname.includes("/v1/relay-http/")
    ) {
      return null;
    }
    const suffix = laneIdx === 0 ? "__media" : `__media_${laneIdx}`;
    parsed.pathname = `${parsed.pathname.replace(/\/+$/, "")}${suffix}`;
    return parsed.toString();
  } catch {
    return null;
  }
}

function constantTimeEqBytes(a: Uint8Array, b: Uint8Array): boolean {
  if (a.byteLength !== b.byteLength) return false;
  let diff = 0;
  for (let i = 0; i < a.byteLength; i++) {
    diff |= a[i] ^ b[i];
  }
  return diff === 0;
}

function sendSealedJson(
  wasm: KukuWebWasmKernel,
  sess: { wasmSid: number; ws: KrpWireSocket; closed?: boolean },
  rpcPayload: Record<string, unknown>
): void {
  if (sess.closed || sess.ws.readyState !== WIRE_OPEN) {
    throw new Error("remote connection closed");
  }
  const plain = textEncoder.encode(JSON.stringify(rpcPayload));
  const sealed = wasm.seal(sess.wasmSid, E2EE_INNER_TEXT, plain);
  sess.ws.send(sealed);
}

function sealAndSendBinaryNow(
  wasm: KukuWebWasmKernel,
  sess: WorkerHostSession,
  rawPacket: Uint8Array,
  buttonTransition = false
): void {
  if (sess.closed || sess.ws.readyState !== WIRE_OPEN) return;
  const op = rawPacket[0];
  if (
    sess.ws.bufferedAmount > 262_144 &&
    (op === OP_VIDEO_ACK || (op === 0x06 && !buttonTransition && rawPacket[2] === 0))
  ) {
    return;
  }
  if (op >= 0x01 && op <= 0x09 && sess.lastInputSentAtMs === 0) {
    sess.lastInputSentAtMs = performance.now();
  }
  try {
    const sealed = wasm.seal(sess.wasmSid, E2EE_INNER_BINARY, rawPacket);
    sess.ws.send(sealed);
  } catch {
    // ignore transient seal errors on closing socket
  }
}

function flushCoalescedUplink(wasm: KukuWebWasmKernel, sess: WorkerHostSession): void {
  if (sess.coalesceTimer !== null) {
    clearTimeout(sess.coalesceTimer);
    sess.coalesceTimer = null;
  }
  // Flushing a pointer burst must not evict the incoming video reorder queue.
  if (sess.closed || sess.ws.readyState !== WIRE_OPEN) {
    sess.pendingAbsMove = null;
    sess.pendingRelMove = null;
    sess.pendingWheel = null;
    sess.pendingVideoAck = null;
    return;
  }
  sess.lastCoalesceFlushAtMs = performance.now();

  if (sess.pendingVideoAck) {
    const ackPkt = sess.pendingVideoAck;
    sess.pendingVideoAck = null;
    sealAndSendBinaryNow(wasm, sess, ackPkt);
  }
  if (sess.pendingRelMove) {
    const rm = sess.pendingRelMove;
    sess.pendingRelMove = null;
    if (rm.dx !== 0 || rm.dy !== 0) {
      const buf = new ArrayBuffer(11);
      const dv = new DataView(buf);
      dv.setUint8(0, 0x06);
      dv.setUint8(1, 1);
      dv.setUint8(2, rm.buttons & 0xff);
      dv.setInt32(3, rm.dx | 0, true);
      dv.setInt32(7, rm.dy | 0, true);
      sealAndSendBinaryNow(wasm, sess, new Uint8Array(buf));
    }
  }
  if (sess.pendingAbsMove) {
    const am = sess.pendingAbsMove;
    sess.pendingAbsMove = null;
    const buf = new ArrayBuffer(11);
    const dv = new DataView(buf);
    dv.setUint8(0, 0x06);
    dv.setUint8(1, 0);
    dv.setUint8(2, am.buttons & 0xff);
    dv.setInt32(3, am.x | 0, true);
    dv.setInt32(7, am.y | 0, true);
    sealAndSendBinaryNow(wasm, sess, new Uint8Array(buf));
  }
  if (sess.pendingWheel) {
    const wh = sess.pendingWheel;
    sess.pendingWheel = null;
    if (wh.dx !== 0 || wh.dy !== 0) {
      const buf = new ArrayBuffer(10);
      const dv = new DataView(buf);
      dv.setUint8(0, 0x07);
      dv.setUint8(1, wh.lineUnits & 0xff);
      dv.setFloat32(2, wh.dx, true);
      dv.setFloat32(6, wh.dy, true);
      sealAndSendBinaryNow(wasm, sess, new Uint8Array(buf));
    }
  }
}

function scheduleOrFlushCoalescedUplink(wasm: KukuWebWasmKernel, sess: WorkerHostSession): void {
  if (sess.closed || sess.ws.readyState !== WIRE_OPEN) return;
  const minIntervalMs =
    sess.wireTransportMode === "wss" ? (sess.rttMs >= 160 ? 8 : 4) : 14;
  const now = performance.now();
  const elapsed = now - sess.lastCoalesceFlushAtMs;

  if (sess.coalesceTimer === null && sess.ws.bufferedAmount <= 4096 && elapsed >= minIntervalMs) {
    flushCoalescedUplink(wasm, sess);
    return;
  }
  if (sess.coalesceTimer === null) {
    const waitMs =
      sess.ws.bufferedAmount > 65_536
        ? Math.max(16, minIntervalMs)
        : Math.max(2, Math.round(minIntervalMs - elapsed));
    sess.coalesceTimer = setTimeout(() => {
      sess.coalesceTimer = null;
      flushCoalescedUplink(wasm, sess);
    }, waitMs);
  }
}

function sendSealedBinary(
  wasm: KukuWebWasmKernel,
  sess: WorkerHostSession,
  rawPacket: Uint8Array
): void {
  if (sess.closed || sess.ws.readyState !== WIRE_OPEN || rawPacket.byteLength === 0) return;
  const op = rawPacket[0];

  // 1. Latest-wins pre-seal coalescing for high-rate pointer moves (`0x06`), wheel (`0x07`),
  //    and non-PLI VideoFrameAck (`0x11`): prevents 60-240Hz mouse trail buildup across WAN/HTTPS!
  if (op === 0x06 && rawPacket.byteLength === 11) {
    const rel = rawPacket[1];
    const buttons = rawPacket[2];
    const dv = new DataView(rawPacket.buffer, rawPacket.byteOffset, 11);
    const xOrDx = dv.getInt32(3, true);
    const yOrDy = dv.getInt32(7, true);
    if (buttons !== sess.lastPointerButtons) {
      sess.lastPointerButtons = buttons;
      if (rel === 0 && sess.pendingAbsMove?.buttons === 0) {
        // Discard stale hover, but flush the final drag position before releasing.
        sess.pendingAbsMove = null;
      }
      flushCoalescedUplink(wasm, sess);
      sealAndSendBinaryNow(wasm, sess, rawPacket, true);
      return;
    }
    if (rel === 0) {
      sess.pendingAbsMove = { buttons, x: xOrDx, y: yOrDy };
    } else if (sess.pendingRelMove && sess.pendingRelMove.buttons === buttons) {
      sess.pendingRelMove.dx += xOrDx;
      sess.pendingRelMove.dy += yOrDy;
    } else {
      sess.pendingRelMove = { buttons, dx: xOrDx, dy: yOrDy };
    }
    scheduleOrFlushCoalescedUplink(wasm, sess);
    return;
  }

  if (op === 0x07 && rawPacket.byteLength === 10) {
    const lineUnits = rawPacket[1];
    const dv = new DataView(rawPacket.buffer, rawPacket.byteOffset, 10);
    const dx = dv.getFloat32(2, true);
    const dy = dv.getFloat32(6, true);
    if (sess.pendingWheel && sess.pendingWheel.lineUnits === lineUnits) {
      sess.pendingWheel.dx += dx;
      sess.pendingWheel.dy += dy;
    } else {
      sess.pendingWheel = { lineUnits, dx, dy };
    }
    scheduleOrFlushCoalescedUplink(wasm, sess);
    return;
  }

  if (op === OP_VIDEO_ACK && rawPacket.byteLength >= 8) {
    sess.viewerSendsAcks = true;
    const flags = rawPacket[5];
    if ((flags & 0x01) !== 0) {
      // Immediate PLI keyframe request
      sess.pendingVideoAck = null;
      sealAndSendBinaryNow(wasm, sess, rawPacket);
      return;
    }
    const dv = new DataView(rawPacket.buffer, rawPacket.byteOffset, rawPacket.byteLength);
    const seq = dv.getUint32(1, true);
    if (sess.pendingVideoAck) {
      const prevDv = new DataView(
        sess.pendingVideoAck.buffer,
        sess.pendingVideoAck.byteOffset,
        sess.pendingVideoAck.byteLength
      );
      const prevSeq = prevDv.getUint32(1, true);
      if (seq < prevSeq && prevSeq - seq < 0x8000_0000) {
        return;
      }
    }
    sess.pendingVideoAck = rawPacket.slice(0);
    scheduleOrFlushCoalescedUplink(wasm, sess);
    return;
  }

  // Immediate bypass for keyboard keys, multitouch, text commits, release-all, and PTY input
  flushCoalescedUplink(wasm, sess);
  sealAndSendBinaryNow(wasm, sess, rawPacket);
}

function callSessionRpc(
  wasm: KukuWebWasmKernel,
  sess: WorkerHostSession,
  requestObj: Record<string, unknown>,
  matcher: (ev: string, data: Record<string, unknown>) => boolean,
  timeoutMs = 20_000
): Promise<Record<string, unknown>> {
  return new Promise<Record<string, unknown>>((resolve, reject) => {
    const reqId = sess.nextRpcReqId++;
    const waiter: RpcWaiter = {
      reqId,
      match: matcher,
      resolve: (d) => {
        clearTimeout(waiter.timer);
        sess.waiters.delete(waiter);
        resolve(d);
      },
      reject: (e) => {
        clearTimeout(waiter.timer);
        sess.waiters.delete(waiter);
        reject(e);
      },
      timer: setTimeout(() => {
        sess.waiters.delete(waiter);
        reject(new Error("REMOTE_RPC_TIMED_OUT"));
      }, timeoutMs),
    };
    sess.waiters.add(waiter);
    try {
      sendSealedJson(wasm, sess, { ...requestObj, req_id: reqId });
    } catch (err) {
      clearTimeout(waiter.timer);
      sess.waiters.delete(waiter);
      reject(err instanceof Error ? err : new Error(String(err)));
    }
  });
}

function broadcastToFramePorts(sess: WorkerHostSession, buf: ArrayBuffer): void {
  if (sess.framePorts.size === 0) return;
  const ports = Array.from(sess.framePorts);
  for (let i = 0; i < ports.length; i++) {
    const p = ports[i];
    try {
      if (i === ports.length - 1) {
        p.postMessage(buf, [buf]);
      } else {
        const copy = buf.slice(0);
        p.postMessage(copy, [copy]);
      }
    } catch {
      sess.framePorts.delete(p);
    }
  }
}

function deliverOrderedVideoPacket(
  wasm: KukuWebWasmKernel,
  sess: WorkerHostSession,
  seq: number,
  keyframe: boolean,
  outBuf: ArrayBuffer
): void {
  if (keyframe) {
    sess.latestKeyframePacket = outBuf.slice(0);
  }
  if (seq > sess.latestFrameSeq || sess.latestFrameSeq - seq > 0x4000_0000) {
    sess.latestFrameSeq = seq;
  }
  broadcastToFramePorts(sess, outBuf);
  if (!sess.viewerSendsAcks && (keyframe || seq % 2 === 0)) {
    const earlyAck = new Uint8Array(8);
    earlyAck[0] = OP_VIDEO_ACK;
    new DataView(earlyAck.buffer).setUint32(1, seq >>> 0, true);
    sealAndSendBinaryNow(wasm, sess, earlyAck);
  }
}

function flushPendingVideoReorder(
  wasm: KukuWebWasmKernel,
  sess: WorkerHostSession,
  forceAdvanceGap: boolean
): void {
  if (sess.videoReorderTimer !== null) {
    clearTimeout(sess.videoReorderTimer);
    sess.videoReorderTimer = null;
  }
  while (sess.pendingVideoReorder.size > 0) {
    // Keyframe fast-forward: if a newer IDR keyframe is already queued across striped lanes,
    // skip stale missing/queued P-frames prior to that IDR immediately for zero burst lag!
    let newestKeySeq: number | null = null;
    for (const [k, item] of sess.pendingVideoReorder.entries()) {
      if (item.keyframe && k > sess.expectedVideoSeq && (newestKeySeq === null || k > newestKeySeq)) {
        newestKeySeq = k;
      }
    }
    if (newestKeySeq !== null) {
      for (const k of Array.from(sess.pendingVideoReorder.keys())) {
        if (k < newestKeySeq) {
          sess.pendingVideoReorder.delete(k);
        }
      }
      sess.expectedVideoSeq = newestKeySeq;
    }

    const exact = sess.pendingVideoReorder.get(sess.expectedVideoSeq);
    if (exact) {
      sess.pendingVideoReorder.delete(sess.expectedVideoSeq);
      const curSeq = sess.expectedVideoSeq;
      sess.expectedVideoSeq = (curSeq + 1) >>> 0;
      deliverOrderedVideoPacket(wasm, sess, curSeq, exact.keyframe, exact.buf);
      continue;
    }
    if (!forceAdvanceGap && sess.pendingVideoReorder.size < 16) {
      break;
    }
    // Advance across gap to lowest pending seq
    let minSeq: number | null = null;
    for (const k of sess.pendingVideoReorder.keys()) {
      if (minSeq === null || k < minSeq) {
        minSeq = k;
      }
    }
    if (minSeq === null) break;
    sess.expectedVideoSeq = minSeq;
    forceAdvanceGap = false;
  }
  if (sess.pendingVideoReorder.size > 0 && !sess.closed) {
    sess.videoReorderTimer = setTimeout(() => {
      sess.videoReorderTimer = null;
      flushPendingVideoReorder(wasm, sess, true);
    }, 65);
  }
}

function handleDecryptedBinaryPacket(
  wasm: KukuWebWasmKernel,
  sess: WorkerHostSession,
  plain: Uint8Array
): void {
  if (plain.byteLength === 0) return;
  const op = plain[0];

  if (op === OP_VIDEO_FRAME && plain.byteLength >= 24) {
    const dv = new DataView(plain.buffer, plain.byteOffset, plain.byteLength);
    const codec = plain[1];
    const flags = plain[2];
    const keyframe = (flags & 0x01) !== 0;
    const width = dv.getUint32(8, true);
    const height = dv.getUint32(12, true);
    const seq = dv.getUint32(16, true);
    const payloadLen = dv.getUint32(20, true);
    if (plain.byteLength < 24 + payloadLen) return;
    const body = plain.subarray(24, 24 + payloadLen);

    if (codec === 3 || codec === 4) {
      // H264AnnexB (3) or HevcAnnexB (4) -> wrap 20B LIVE_H264_PACKET_MAGIC
      const isHevc = codec === 4;
      const pktFlags = (keyframe ? 1 : 0) | (isHevc ? 2 : 0);
      const outBuf = new ArrayBuffer(20 + body.byteLength);
      const outDv = new DataView(outBuf);
      outDv.setUint32(0, LIVE_H264_PACKET_MAGIC, true);
      outDv.setUint32(4, width, true);
      outDv.setUint32(8, height, true);
      outDv.setUint32(12, seq, true);
      outDv.setUint32(16, pktFlags, true);
      new Uint8Array(outBuf, 20).set(body);

      // Multi-lane WSS striping reorder window: ensures P-frames arriving slightly out-of-order
      // across parallel `kuku-relay` `__media_*` sockets are delivered in strict `seq` order.
      if (sess.mediaSockets.length <= 1) {
        sess.expectedVideoSeq = (seq + 1) >>> 0;
        deliverOrderedVideoPacket(wasm, sess, seq, keyframe, outBuf);
        return;
      }
      if (sess.expectedVideoSeq === 0 || keyframe) {
        if (keyframe) {
          for (const k of Array.from(sess.pendingVideoReorder.keys())) {
            if (k < seq) sess.pendingVideoReorder.delete(k);
          }
        }
        sess.expectedVideoSeq = (seq + 1) >>> 0;
        deliverOrderedVideoPacket(wasm, sess, seq, keyframe, outBuf);
        flushPendingVideoReorder(wasm, sess, false);
        return;
      }
      if (seq === sess.expectedVideoSeq) {
        sess.expectedVideoSeq = (seq + 1) >>> 0;
        deliverOrderedVideoPacket(wasm, sess, seq, keyframe, outBuf);
        flushPendingVideoReorder(wasm, sess, false);
        return;
      }
      if (seq > sess.expectedVideoSeq && seq - sess.expectedVideoSeq <= 64) {
        sess.pendingVideoReorder.set(seq, { buf: outBuf, keyframe });
        flushPendingVideoReorder(wasm, sess, false);
        return;
      }
      // Late frame older than expectedSeq after a gap jump -> drop silently to avoid decoder reset
      return;
    }

    if (codec === 1 || codec === 2 || codec === 6 || codec === 7) {
      try {
        const rgbaPkt = wasm.decodeRgbVideo(sess.wasmSid, plain);
        const outBuf = rgbaPkt.buffer.slice(
          rgbaPkt.byteOffset,
          rgbaPkt.byteOffset + rgbaPkt.byteLength
        ) as ArrayBuffer;
        sess.latestRgbaFramePacket = outBuf.slice(0);
        sess.latestFrameSeq = seq;
        broadcastToFramePorts(sess, outBuf);
        if (!sess.viewerSendsAcks) {
          const rgbAck = new Uint8Array(8);
          rgbAck[0] = OP_VIDEO_ACK;
          new DataView(rgbAck.buffer).setUint32(1, seq >>> 0, true);
          sealAndSendBinaryNow(wasm, sess, rgbAck);
        }
      } catch (err) {
        if (String(err).includes("NEED_KEYFRAME")) {
          const plAck = new Uint8Array(8);
          plAck[0] = OP_VIDEO_ACK;
          new DataView(plAck.buffer).setUint32(1, seq, true);
          plAck[5] = 0x01; // VIDEO_ACK_FLAG_REQUEST_KEYFRAME
          sendSealedBinary(wasm, sess, plAck);
        }
      }
      return;
    }
    return;
  }

  if (op === OP_AUDIO_FRAME && plain.byteLength >= 16) {
    const ab = plain.buffer.slice(
      plain.byteOffset,
      plain.byteOffset + plain.byteLength
    ) as ArrayBuffer;
    broadcastToFramePorts(sess, ab);
    return;
  }

  if (op === OP_CURSOR_SHAPE_SYNC && plain.byteLength >= 7) {
    const shape = plain[1];
    const visible = plain[2] !== 0;
    sess.cursorCss = cursorShapeToCss(shape, visible);
    sess.cursorVisible = visible;
    const ab = plain.buffer.slice(
      plain.byteOffset,
      plain.byteOffset + 7
    ) as ArrayBuffer;
    broadcastToFramePorts(sess, ab);
    return;
  }

  if (op === OP_QOS_TELEMETRY && plain.byteLength >= 12) {
    const dv = new DataView(plain.buffer, plain.byteOffset, plain.byteLength);
    const flags = plain[1];
    sess.qosQualityTier = plain[2];
    sess.qosCaptureMs = dv.getUint16(4, true) / 10;
    sess.qosEncodeMs = dv.getUint16(6, true) / 10;
    sess.qosPacerMs = dv.getUint16(8, true) / 10;
    sess.qosFecActive = (flags & 0x01) !== 0;
    sess.qosSessionState =
      (flags & 0x04) !== 0 ? "still" : (flags & 0x02) !== 0 ? "degraded" : "connected";
    return;
  }

  if (op === OP_TERM_DATA && plain.byteLength >= 11) {
    const dv = new DataView(plain.buffer, plain.byteOffset, plain.byteLength);
    const termNum = dv.getUint16(1, true);
    const lo = dv.getUint32(3, true);
    const hi = dv.getUint32(7, true);
    const streamOffset = hi * 4_294_967_296 + lo;
    const rawChunk = plain.slice(11);
    let ring = sess.terminals.get(termNum);
    if (!ring) {
      ring = {
        chunks: [],
        latestOffset: 0,
        lastAckedOffset: 0,
        exitCode: null,
        exitReason: null,
      };
      sess.terminals.set(termNum, ring);
    }
    if (rawChunk.byteLength > 0) {
      ring.chunks.push(rawChunk);
    }
    const endOffset = streamOffset + rawChunk.byteLength;
    if (endOffset > ring.latestOffset) {
      ring.latestOffset = endOffset;
    }
    if (ring.latestOffset - ring.lastAckedOffset >= 16_384) {
      ring.lastAckedOffset = ring.latestOffset;
      const ack = new Uint8Array(15);
      const ackDv = new DataView(ack.buffer);
      ack[0] = OP_TERM_ACK;
      ackDv.setUint16(1, termNum & 0xffff, true);
      const low32 = ring.latestOffset >>> 0;
      const high32 = Math.floor(ring.latestOffset / 4_294_967_296) >>> 0;
      ackDv.setUint32(3, low32, true);
      ackDv.setUint32(7, high32, true);
      ackDv.setUint32(11, DEFAULT_TERM_WINDOW_BYTES, true);
      sendSealedBinary(wasm, sess, ack);
    }
    return;
  }

  if (op === OP_INPUT_ACK) {
    if (sess.lastInputSentAtMs > 0) {
      const sample = performance.now() - sess.lastInputSentAtMs;
      sess.lastInputSentAtMs = 0;
      if (sample >= 1 && sample <= 5000) {
        sess.rttMs = Math.max(1, Math.round(sess.rttMs * 0.75 + sample * 0.25));
      }
    }
    return;
  }
}

function handleDecryptedRpcMessage(sess: WorkerHostSession, rawJson: string): void {
  let msg: { req_id?: number; event?: string; data?: Record<string, unknown> };
  try {
    msg = JSON.parse(rawJson) as {
      req_id?: number;
      event?: string;
      data?: Record<string, unknown>;
    };
  } catch {
    return;
  }
  const respId = typeof msg.req_id === "number" ? msg.req_id : null;
  const ev = msg.event ?? "";
  const data = (msg.data ?? {}) as Record<string, unknown>;

  if (ev === "targets_snapshot" && Array.isArray(data.targets)) {
    sess.targets = data.targets as RemoteTargetSummary[];
  } else if (ev === "host_identity_updated" && typeof data.host_name === "string") {
    const trimmed = data.host_name.trim();
    if (trimmed && trimmed !== sess.hostName) {
      sess.hostName = trimmed;
      postWorkerEvent("connected-hosts-updated", {
        host_id: sess.hostId,
        host_name: trimmed,
      });
    }
    return;
  } else if (ev === "clipboard_data" && typeof data.text === "string") {
    sess.clipboardSeq += 1;
    sess.clipboardText = data.text;
  } else if (ev === "terminal_exited") {
    const termNum = Number(data.term_num ?? 0);
    const ring = sess.terminals.get(termNum);
    if (ring) {
      ring.exitCode = typeof data.exit_code === "number" ? data.exit_code : 0;
      ring.exitReason = typeof data.reason === "string" ? data.reason : "exited";
    }
  } else if (ev === "session_kicked") {
    const reason = typeof data.message === "string" ? data.message : "session_kicked_by_host";
    teardownSession(sess.hostId, false);
    postWorkerEvent("remote-host-kicked-by-peer", { host_id: sess.hostId, reason });
    return;
  }

  if (respId !== null) {
    if (ev === "app_launch_progress" && Number(data.progress_pct ?? 0) < 100) {
      return;
    }
    for (const w of Array.from(sess.waiters)) {
      if (w.reqId === respId) {
        if (ev === "error") {
          const errCode = typeof data.code === "string" ? data.code : "rpc_error";
          const errMsg =
            typeof data.message === "string" ? data.message : "remote_request_failed";
          w.reject(new Error(`${errCode}: ${errMsg}`));
        } else if (w.match(ev, data)) {
          w.resolve(data);
        } else {
          w.reject(
            new Error(
              `unsupported_rpc_event: peer returned unrecognized KRP event '${ev || "unknown"}'`
            )
          );
        }
        return;
      }
    }
    return;
  }

  if (ev === "krp_extension") {
    return;
  }

  for (const w of Array.from(sess.waiters)) {
    if (ev === "error") {
      const errCode = typeof data.code === "string" ? data.code : "rpc_error";
      const errMsg = typeof data.message === "string" ? data.message : "remote_request_failed";
      w.reject(new Error(`${errCode}: ${errMsg}`));
      break;
    }
    if (w.match(ev, data)) {
      w.resolve(data);
      break;
    }
  }
}

function spawnMediaLanes(wasm: KukuWebWasmKernel, sess: WorkerHostSession, count: number): void {
  if (!sess.viaRelay || count <= 0) return;
  // In WSS mode, standalone v2 relay nodes stripe across up to 4 parallel TCP sockets;
  // in HTTPS (`KRP-HTTP v1`) mode, HTTP/2 multiplexes over a single ordered `__media` lane.
  const effectiveRequested = sess.wireTransportMode === "wss" ? count : 1;
  const capped = Math.min(4, Math.max(1, effectiveRequested));
  for (let lane = 0; lane < capped; lane++) {
    const mediaUrl = buildMediaWsUrl(sess.addr, lane);
    if (!mediaUrl) continue;
    let bindPair: { clientBind: Uint8Array; expectedHostBind: Uint8Array };
    try {
      bindPair = wasm.initMediaLane(sess.wasmSid, lane);
    } catch {
      continue;
    }
    let mws: KrpWireSocket;
    try {
      mws =
        sess.wireTransportMode === "wss"
          ? createNativeWsWireSocket(mediaUrl)
          : new HttpTunnelWireSocket(mediaUrl, sess.wireTransportMode);
    } catch {
      continue;
    }
    mws.binaryType = "arraybuffer";
    let bound = false;
    sess.mediaSockets.push(mws);

    mws.onopen = () => {
      if (sess.closed) {
        mws.close();
        return;
      }
      mws.send(bindPair.clientBind);
    };

    mws.onmessage = (ev) => {
      if (sess.closed || !(ev.data instanceof ArrayBuffer)) return;
      const u8 = new Uint8Array(ev.data);
      if (!bound) {
        if (constantTimeEqBytes(u8, bindPair.expectedHostBind)) {
          bound = true;
        } else {
          mws.close();
        }
        return;
      }
      try {
        const opened = wasm.openMedia(sess.wasmSid, lane, u8);
        if (opened.innerOp === E2EE_INNER_BINARY) {
          handleDecryptedBinaryPacket(wasm, sess, opened.plaintext);
        }
      } catch {
        mws.close();
      }
    };
  }
}

function teardownSession(hostId: string, manual: boolean): void {
  const sess = activeSessions.get(hostId);
  if (!sess) return;
  activeSessions.delete(hostId);
  sess.closed = true;
  if (sess.coalesceTimer !== null) {
    clearTimeout(sess.coalesceTimer);
    sess.coalesceTimer = null;
  }
  if (sess.videoReorderTimer !== null) {
    clearTimeout(sess.videoReorderTimer);
    sess.videoReorderTimer = null;
  }
  sess.pendingVideoReorder.clear();

  for (const w of Array.from(sess.waiters)) {
    w.reject(new Error("remote connection closed"));
  }
  sess.waiters.clear();

  for (const mws of sess.mediaSockets) {
    mws.onmessage = null;
    mws.onclose = null;
    mws.onerror = null;
    try {
      mws.close();
    } catch {
      // ignore
    }
  }
  sess.mediaSockets.length = 0;

  sess.ws.onmessage = null;
  sess.ws.onclose = null;
  sess.ws.onerror = null;
  try {
    sess.ws.close();
  } catch {
    // ignore
  }

  for (const port of sess.framePorts) {
    try {
      port.postMessage({ kind: "closed" });
      port.close();
    } catch {
      // ignore
    }
  }
  sess.framePorts.clear();

  void loadKukuWebWasm()
    .then((w) => w.destroySession(sess.wasmSid))
    .catch(() => {});

  if (manual) {
    postWorkerEvent("remote-host-manually-disconnected", { host_id: hostId });
  } else {
    postWorkerEvent("remote-host-transport-dropped", { host_id: hostId });
  }
}

function toHostView(sess: WorkerHostSession): ConnectedHostView {
  return {
    host_id: sess.hostId,
    host_name: sess.hostName,
    host_platform: sess.hostPlatform,
    addr: sess.addr,
    connected: !sess.closed && sess.ws.readyState === WIRE_OPEN,
    transport_kind: sess.transportKind,
    rtt_ms: sess.rttMs,
    policy: sess.policy,
    targets: sess.targets,
    is_lan: sess.transportKind === "direct_p2p" && isLanEndpointAddr(sess.addr),
    effective_encryption_mode: "full",
  };
}

async function connectKrpSessionOverWire(
  opts: WorkerConnectOptions,
  wireTransportMode: "wss" | HttpWireMode,
  fastWssProbeOnly: boolean
): Promise<{
  view: ConnectedHostView;
  hostIdentityPubkeyHex: string | null;
  reconnectTicket: string | null;
  activeTransportLabel: string;
}> {
  const wasm = await loadKukuWebWasm();
  const ctrlSeed = new Uint8Array(opts.controllerSeed32);
  const { sid, clientInitFrame } = wasm.createE2eeSession();

  return new Promise((resolve, reject) => {
    let ws: KrpWireSocket;
    try {
      ws =
        wireTransportMode === "wss"
          ? createNativeWsWireSocket(opts.wsUrl)
          : new HttpTunnelWireSocket(opts.wsUrl, wireTransportMode);
    } catch (err) {
      wasm.destroySession(sid);
      reject(
        new Error(
          fastWssProbeOnly
            ? `WSS_UPGRADE_BLOCKED: ${err instanceof Error ? err.message : String(err)}`
            : err instanceof Error
              ? err.message
              : String(err)
        )
      );
      return;
    }
    ws.binaryType = "arraybuffer";

    let stage: "e2ee" | "hello_wait" | "established" = "e2ee";
    let wsOpened = false;
    let transcriptId: Uint8Array | null = null;
    let helloSentAt = 0;
    let settled = false;
    let establishedSession: WorkerHostSession | null = null;
    let wssUpgradeProbeTimer: ReturnType<typeof setTimeout> | null = null;

    const failHandshake = (message: string) => {
      if (settled) return;
      settled = true;
      clearTimeout(hsTimer);
      if (wssUpgradeProbeTimer !== null) {
        clearTimeout(wssUpgradeProbeTimer);
        wssUpgradeProbeTimer = null;
      }
      pendingAuthByAttempt.delete(opts.attemptId);
      ws.onmessage = null;
      ws.onerror = null;
      ws.onclose = null;
      try {
        ws.close();
      } catch {
        // ignore
      }
      wasm.destroySession(sid);
      reject(new Error(message));
    };

    if (fastWssProbeOnly && wireTransportMode === "wss") {
      wssUpgradeProbeTimer = setTimeout(() => {
        wssUpgradeProbeTimer = null;
        if (!wsOpened && stage === "e2ee") {
          failHandshake("WSS_UPGRADE_BLOCKED: WebSocket upgrade timed out");
        }
      }, 2600);
    }

    let hsTimer = setTimeout(() => {
      if (stage !== "established") {
        failHandshake("REMOTE_RPC_TIMED_OUT: waiting for remote host relay handshake timed out");
      }
    }, 15_000);

    ws.onopen = () => {
      wsOpened = true;
      if (wssUpgradeProbeTimer !== null) {
        clearTimeout(wssUpgradeProbeTimer);
        wssUpgradeProbeTimer = null;
      }
      ws.send(clientInitFrame);
    };

    ws.onerror = () => {
      if (stage !== "established") {
        failHandshake(
          fastWssProbeOnly && !wsOpened
            ? "WSS_UPGRADE_BLOCKED: WebSocket upgrade rejected by network or proxy"
            : "WebSocket WSS handshake failed"
        );
      } else if (establishedSession) {
        teardownSession(establishedSession.hostId, false);
      }
    };

    ws.onclose = () => {
      if (stage !== "established") {
        failHandshake(
          fastWssProbeOnly && !wsOpened
            ? "WSS_UPGRADE_BLOCKED: WebSocket closed before HTTP 101 upgrade"
            : "remote connection closed"
        );
      } else if (establishedSession) {
        teardownSession(establishedSession.hostId, false);
      }
    };

    ws.onmessage = (ev) => {
      if (stage === "e2ee") {
        if (!(ev.data instanceof ArrayBuffer)) return;
        const u8 = new Uint8Array(ev.data);
        if (u8.byteLength !== 34 || u8[0] !== 0x7e || u8[1] !== 0x02) {
          failHandshake("E2EE_REQUIRED: malformed host E2EE accept frame");
          return;
        }
        try {
          transcriptId = wasm.finishHandshake(sid, u8);
        } catch (err) {
          failHandshake(err instanceof Error ? err.message : String(err));
          return;
        }

        clearTimeout(hsTimer);
        hsTimer = setTimeout(() => {
          if (stage !== "established") {
            failHandshake("REMOTE_RPC_TIMED_OUT: KRP hello authentication timed out");
          }
        }, 45_000);
        stage = "hello_wait";
        helloSentAt = performance.now();
        const clientId =
          (opts.controllerDeviceId && opts.controllerDeviceId.trim()) || crypto.randomUUID();
        const ctrlPubkey = wasm.ctrlPubkeyFromSeed(ctrlSeed);
        const ctrlSig = wasm.ctrlSignTranscript(ctrlSeed, transcriptId, clientId);
        const pinBinding =
          opts.securityPin && opts.securityPin.trim()
            ? wasm.computePinBinding(transcriptId, opts.securityPin.trim())
            : null;
        const wireReconn =
          opts.reconnectTicket && opts.reconnectTicket.trim()
            ? `${opts.reconnectTicket.trim()}:${wasm.computePinBinding(
                transcriptId,
                opts.reconnectTicket.trim()
              )}`
            : null;
        const wireAccountToken =
          !opts.viaRelay && opts.wsUrl.trim().startsWith("wss://") ? opts.accountToken : null;

        const helloPayload: Record<string, unknown> = {
          method: "hello",
          params: {
            client_id: clientId,
            client_name: opts.clientName,
            client_platform: opts.clientPlatform,
            security_pin: null,
            account_token: wireAccountToken,
            account_user_id: opts.accountUserId,
            ...(pinBinding ? { pin_channel_binding_hex: pinBinding } : {}),
            ...(wireReconn ? { reconnect_ticket: wireReconn } : {}),
            controller_pubkey_hex: ctrlPubkey,
            controller_transcript_sig_hex: ctrlSig,
            trust_this_device: true,
            ...(opts.accountLease ? { account_lease: opts.accountLease } : {}),
            interactive_auth: true,
          },
        };

        try {
          sendSealedJson(wasm, { wasmSid: sid, ws }, helloPayload);
        } catch (err) {
          failHandshake(err instanceof Error ? err.message : String(err));
        }
        return;
      }

      if (!(ev.data instanceof ArrayBuffer)) {
        if (stage !== "established") {
          failHandshake("E2EE_REQUIRED: plaintext frame rejected");
        }
        return;
      }

      let opened: { innerOp: number; plaintext: Uint8Array };
      try {
        opened = wasm.open(sid, new Uint8Array(ev.data));
      } catch (err) {
        if (stage !== "established") {
          failHandshake(err instanceof Error ? err.message : String(err));
        } else if (establishedSession) {
          teardownSession(establishedSession.hostId, false);
        }
        return;
      }

      if (stage === "hello_wait") {
        if (opened.innerOp !== E2EE_INNER_TEXT) return;
        const txt = textDecoder.decode(opened.plaintext);
        let msg: { event?: string; data?: Record<string, unknown> };
        try {
          msg = JSON.parse(txt) as { event?: string; data?: Record<string, unknown> };
        } catch {
          failHandshake("invalid handshake JSON");
          return;
        }

        const evName = msg.event ?? "";
        const d = (msg.data ?? {}) as Record<string, unknown>;

        if (evName === "error") {
          const code = typeof d.code === "string" ? d.code : "auth_failed";
          const message = typeof d.message === "string" ? d.message : "unauthorized";
          failHandshake(`${code}: ${message}`);
          return;
        }

        if (evName === "auth_pending") {
          const pendingHostId = String(d.host_id ?? "");
          const pendingHostName = String(d.host_name ?? "Remote Host");
          if (
            opts.expectedHostId &&
            opts.expectedHostId.trim() &&
            pendingHostId !== opts.expectedHostId.trim()
          ) {
            failHandshake(
              `HOST_IDENTITY_MISMATCH: expected ${opts.expectedHostId}, got ${pendingHostId}`
            );
            return;
          }
          const timeoutSecs = Number(d.timeout_secs ?? 60);
          clearTimeout(hsTimer);
          const tidRef = transcriptId!;
          pendingAuthByAttempt.set(opts.attemptId, {
            attemptId: opts.attemptId,
            hostId: pendingHostId,
            hostName: pendingHostName,
            wasmSid: sid,
            transcriptId: tidRef,
            ws,
            submit: (pin: string, trustDevice: boolean) => {
              const boundPin = wasm.computePinBinding(tidRef, pin.trim());
              sendSealedJson(
                wasm,
                { wasmSid: sid, ws },
                {
                  method: "submit_auth",
                  params: {
                    pin_channel_binding_hex: boundPin,
                    trust_this_device: trustDevice,
                  },
                }
              );
            },
            cancel: () => {
              failHandshake("auth_cancelled");
            },
          });
          postWorkerEvent("remote-auth-pending", {
            attempt_id: opts.attemptId,
            host_id: pendingHostId,
            host_name: pendingHostName,
            request_id: String(d.request_id ?? ""),
            timeout_secs: timeoutSecs,
            credential_accepted: Boolean(d.credential_accepted),
            manual_approval_active: Boolean(d.manual_approval_active),
          });
          return;
        }

        if (evName === "welcome") {
          clearTimeout(hsTimer);
          pendingAuthByAttempt.delete(opts.attemptId);
          const hostId = String(d.host_id ?? "");
          const hostName = String(d.host_name ?? "Remote Host");
          const hostPlatform = String(d.host_platform ?? "unknown");
          if (
            opts.expectedHostId &&
            opts.expectedHostId.trim() &&
            hostId !== opts.expectedHostId.trim()
          ) {
            failHandshake(
              `HOST_IDENTITY_MISMATCH: expected ${opts.expectedHostId}, got ${hostId}`
            );
            return;
          }

          const hostIdentityPubkeyHex =
            typeof d.host_identity_pubkey_hex === "string" && d.host_identity_pubkey_hex.trim()
              ? d.host_identity_pubkey_hex.trim().toLowerCase()
              : null;
          const hostTranscriptSigHex =
            typeof d.host_transcript_sig_hex === "string" && d.host_transcript_sig_hex.trim()
              ? d.host_transcript_sig_hex.trim()
              : null;

          if (hostIdentityPubkeyHex && hostTranscriptSigHex && transcriptId) {
            const sigOk = wasm.verifyHostTranscript(
              hostIdentityPubkeyHex,
              transcriptId,
              hostTranscriptSigHex
            );
            if (!sigOk) {
              failHandshake("HOST_IDENTITY_MISMATCH: invalid host Ed25519 transcript signature");
              return;
            }
            if (
              opts.pinnedHostPubkeyHex &&
              opts.pinnedHostPubkeyHex.trim() &&
              opts.pinnedHostPubkeyHex.trim().toLowerCase() !== hostIdentityPubkeyHex
            ) {
              failHandshake("HOST_KEY_CHANGED");
              return;
            }
          }

          // Replace any older session for the same hostId cleanly
          if (activeSessions.has(hostId)) {
            teardownSession(hostId, false);
          }

          const rttMs = Math.max(1, Math.round(performance.now() - helloSentAt));
          const reconnectTicket =
            typeof d.reconnect_ticket === "string" && d.reconnect_ticket.trim()
              ? d.reconnect_ticket.trim()
              : null;

          const effectiveSubMode: "wss" | HttpWireMode =
            wireTransportMode === "wss"
              ? "wss"
              : ws.transportLabel === "https-long-poll"
                ? "http_poll"
                : wireTransportMode;

          const sess: WorkerHostSession = {
            hostId,
            hostName,
            hostPlatform,
            addr: opts.wsUrl,
            viaRelay: opts.viaRelay,
            transportKind: opts.transportKind,
            rttMs,
            policy: d.policy as EntitlementPolicy,
            targets: (Array.isArray(d.targets) ? d.targets : []) as RemoteTargetSummary[],
            hostIdentityPubkeyHex,
            reconnectTicket,
            wasmSid: sid,
            transcriptId: transcriptId!,
            ws,
            wireTransportMode: effectiveSubMode,
            mediaSockets: [],
            framePorts: new Set(),
            nextRpcReqId: 1,
            waiters: new Set(),
            latestKeyframePacket: null,
            latestRgbaFramePacket: null,
            latestFrameSeq: 0,
            expectedVideoSeq: 0,
            pendingVideoReorder: new Map(),
            videoReorderTimer: null,
            streamSubscribed: false,
            viewerSendsAcks: false,
            lastInputSentAtMs: 0,
            lastPointerButtons: 0,
            pendingAbsMove: null,
            pendingRelMove: null,
            pendingWheel: null,
            pendingVideoAck: null,
            coalesceTimer: null,
            lastCoalesceFlushAtMs: 0,
            cursorCss: "default",
            cursorVisible: true,
            clipboardSeq: 0,
            clipboardText: null,
            qosCaptureMs: 0,
            qosEncodeMs: 0,
            qosPacerMs: 0,
            qosFecActive: false,
            qosQualityTier: 0,
            qosSessionState: "connected",
            hasExplicitQuality: false,
            terminals: new Map(),
            closed: false,
          };

          stage = "established";
          settled = true;
          establishedSession = sess;
          activeSessions.set(hostId, sess);
          spawnMediaLanes(wasm, sess, opts.mediaLaneCount ?? 1);

          resolve({
            view: toHostView(sess),
            hostIdentityPubkeyHex,
            reconnectTicket,
            activeTransportLabel: ws.transportLabel,
          });
          return;
        }
        return;
      }

      // Established data loop
      if (!establishedSession || establishedSession.closed) return;
      if (opened.innerOp === E2EE_INNER_BINARY) {
        handleDecryptedBinaryPacket(wasm, establishedSession, opened.plaintext);
      } else if (opened.innerOp === E2EE_INNER_TEXT) {
        handleDecryptedRpcMessage(establishedSession, textDecoder.decode(opened.plaintext));
      }
    };
  });
}

async function connectKrpSession(opts: WorkerConnectOptions): Promise<{
  view: ConnectedHostView;
  hostIdentityPubkeyHex: string | null;
  reconnectTicket: string | null;
  activeTransportLabel: string;
}> {
  const mode = opts.wireMode ?? "auto";
  const supportsHttpTunnel = parseHttpTunnelEndpoint(opts.wsUrl) !== null;

  if (mode === "https_stream") {
    return connectKrpSessionOverWire(opts, "auto_http", false);
  }
  if (mode === "https_poll") {
    return connectKrpSessionOverWire(opts, "http_poll", false);
  }
  if (mode === "wss_only" || !supportsHttpTunnel) {
    return connectKrpSessionOverWire(opts, "wss", false);
  }
  if (typeof WebSocket === "undefined") {
    postWorkerEvent("web-transport-fallback", {
      mode: "https-h2-stream",
      reason: "WebSocket API unavailable in browser environment",
    });
    return connectKrpSessionOverWire(opts, "auto_http", false);
  }

  try {
    return await connectKrpSessionOverWire(opts, "wss", true);
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    if (msg.startsWith("WSS_UPGRADE_BLOCKED")) {
      postWorkerEvent("web-transport-fallback", {
        mode: "https-h2-stream",
        reason: msg,
      });
      return connectKrpSessionOverWire(opts, "auto_http", false);
    }
    throw err;
  }
}

function requireSession(hostId: string): WorkerHostSession {
  const sess = activeSessions.get(hostId);
  if (!sess || sess.closed || sess.ws.readyState !== WIRE_OPEN) {
    throw new Error("remote connection closed");
  }
  return sess;
}

async function dispatchWorkerRpc(
  action: string,
  params: Record<string, unknown>,
  ports: readonly MessagePort[]
): Promise<unknown> {
  const wasm = await loadKukuWebWasm();

  switch (action) {
    case "connect": {
      return connectKrpSession(params as unknown as WorkerConnectOptions);
    }

    case "submit_pending_auth": {
      const attemptId = typeof params.attemptId === "string" ? params.attemptId : "";
      const hostId = typeof params.hostId === "string" ? params.hostId : "";
      const pin = String(params.securityPin ?? "");
      const trustDevice = params.trustDevice !== false;
      let entry = attemptId ? pendingAuthByAttempt.get(attemptId) : undefined;
      if (!entry && hostId) {
        for (const cand of pendingAuthByAttempt.values()) {
          if (cand.hostId === hostId) {
            entry = cand;
            break;
          }
        }
      }
      if (!entry) {
        throw new Error("PIN_OR_TOKEN_REQUIRED: auth session expired");
      }
      entry.submit(pin, trustDevice);
      return null;
    }

    case "cancel_pending_auth": {
      const attemptId = typeof params.attemptId === "string" ? params.attemptId : "";
      const hostId = typeof params.hostId === "string" ? params.hostId : "";
      for (const [k, cand] of pendingAuthByAttempt.entries()) {
        if ((attemptId && k === attemptId) || (hostId && cand.hostId === hostId)) {
          pendingAuthByAttempt.delete(k);
          cand.cancel();
        }
      }
      return null;
    }

    case "attach_frame_port": {
      const hostId = String(params.hostId ?? "");
      const sess = requireSession(hostId);
      const port = ports[0];
      if (!port) throw new Error("missing MessagePort");
      sess.framePorts.add(port);

      port.onmessage = (ev) => {
        if (sess.closed) return;
        if (ev.data instanceof ArrayBuffer) {
          sendSealedBinary(wasm, sess, new Uint8Array(ev.data));
        } else if (ArrayBuffer.isView(ev.data)) {
          sendSealedBinary(
            wasm,
            sess,
            new Uint8Array(ev.data.buffer, ev.data.byteOffset, ev.data.byteLength)
          );
        } else if (ev.data && typeof ev.data === "object" && ev.data.kind === "detach") {
          sess.framePorts.delete(port);
          try {
            port.close();
          } catch {
            // ignore
          }
        }
      };

      // Send latest cached keyframe or RGBA frame immediately for 0ms visual bootstrap
      const bootFrame = sess.latestKeyframePacket ?? sess.latestRgbaFramePacket;
      if (bootFrame) {
        const copy = bootFrame.slice(0);
        port.postMessage(copy, [copy]);
      }
      if (sess.streamSubscribed) {
        const kfReq = new Uint8Array(8);
        kfReq[0] = OP_VIDEO_ACK;
        kfReq[5] = 0x01;
        sendSealedBinary(wasm, sess, kfReq);
      }
      return true;
    }

    case "disconnect": {
      const hostId = String(params.hostId ?? "");
      teardownSession(hostId, true);
      return null;
    }

    case "disconnect_all": {
      for (const hostId of Array.from(activeSessions.keys())) {
        teardownSession(hostId, true);
      }
      return null;
    }

    case "list_connected_hosts": {
      const out: ConnectedHostView[] = [];
      for (const sess of activeSessions.values()) {
        if (!sess.closed && sess.ws.readyState === WIRE_OPEN) {
          out.push(toHostView(sess));
        }
      }
      return out;
    }

    case "refresh_targets": {
      const sess = requireSession(String(params.hostId ?? ""));
      const res = await callSessionRpc(
        wasm,
        sess,
        { method: "list_targets" },
        (ev) => ev === "targets_snapshot"
      );
      sess.targets = (Array.isArray(res.targets) ? res.targets : []) as RemoteTargetSummary[];
      return sess.targets;
    }

    case "control_target": {
      const sess = requireSession(String(params.hostId ?? ""));
      const targetId = String(params.targetId ?? "");
      const act = String(params.targetAction ?? "");
      const extra = typeof params.extra === "string" ? params.extra : null;
      let req: Record<string, unknown>;
      if (act === "start") {
        req = { method: "start_target", params: { target_id: targetId } };
      } else if (act === "stop") {
        req = { method: "stop_target", params: { target_id: targetId } };
      } else if (act === "clone") {
        req = { method: "clone_target", params: { target_id: targetId, new_name: extra } };
      } else if (act === "blackout_on" || act === "blackout_off") {
        req = {
          method: "set_blackout_keep_awake",
          params: { target_id: targetId, enabled: act === "blackout_on" },
        };
      } else {
        throw new Error(`unsupported target control action: ${act}`);
      }
      const res = await callSessionRpc(
        wasm,
        sess,
        req,
        (ev) => ev === "targets_snapshot" || ev === "action_ok"
      );
      if (Array.isArray(res.targets)) {
        sess.targets = res.targets as RemoteTargetSummary[];
        return sess.targets;
      }
      const snap = await callSessionRpc(
        wasm,
        sess,
        { method: "list_targets" },
        (ev) => ev === "targets_snapshot"
      );
      sess.targets = (Array.isArray(snap.targets) ? snap.targets : []) as RemoteTargetSummary[];
      return sess.targets;
    }

    case "subscribe_stream": {
      const sess = requireSession(String(params.hostId ?? ""));
      const targetId = String(params.targetId ?? "");
      const rawMaxFps = Number(params.maxFps ?? 60);
      const maxFps = sess.viaRelay
        ? sess.wireTransportMode === "http_poll"
          ? Math.min(rawMaxFps, 24)
          : sess.rttMs >= 160 || sess.wireTransportMode !== "wss"
            ? Math.min(rawMaxFps, 30)
            : Math.min(rawMaxFps, 60)
        : rawMaxFps;
      const preferH264 = Boolean(params.preferH264);
      const preferHevc = Boolean(params.preferHevc);
      const acceptedCodecs: string[] = [];
      if (preferHevc) acceptedCodecs.push("HevcAnnexB");
      if (preferH264) acceptedCodecs.push("H264AnnexB");
      acceptedCodecs.push("ZlibRgb565Delta", "ZlibRgb565", "ZlibRgba", "RawRgba");
      sess.streamSubscribed = true;
      // Pre-tune fallback HTTP long-poll or severely degraded relay links BEFORE `subscribe_stream`
      // emits a huge IDR, without clobbering viewer-screen-aware 2K/4K `set_stream_quality` on healthy WSS/H2 relays.
      const subSeverelyDegraded =
        sess.wireTransportMode === "http_poll" ||
        (sess.qosSessionState === "degraded" &&
          (sess.qosQualityTier >= 2 || sess.qosPacerMs >= 120));
      if (sess.viaRelay && !sess.hasExplicitQuality && subSeverelyDegraded) {
        const isPoll = sess.wireTransportMode === "http_poll";
        sendSealedJson(wasm, sess, {
          method: "set_stream_quality",
          params: {
            target_id: targetId,
            preset: "auto",
            max_fps: isPoll ? 24 : 30,
            max_height_px: isPoll ? 900 : 1080,
            bitrate_kbps: isPoll ? 1600 : 2400,
            dynamic_fps: true,
          },
        });
      }
      sendSealedJson(wasm, sess, {
        method: "subscribe_stream",
        params: {
          target_id: targetId,
          max_fps: maxFps,
          accepted_codecs: acceptedCodecs,
        },
      });
      return null;
    }

    case "unsubscribe_stream": {
      const sess = activeSessions.get(String(params.hostId ?? ""));
      if (sess && !sess.closed && sess.ws.readyState === WIRE_OPEN) {
        sess.streamSubscribed = false;
        sendSealedJson(wasm, sess, { method: "unsubscribe_stream" });
      }
      return null;
    }

    case "send_binary_input": {
      const sess = activeSessions.get(String(params.hostId ?? ""));
      if (sess && !sess.closed && params.packet instanceof ArrayBuffer) {
        sendSealedBinary(wasm, sess, new Uint8Array(params.packet));
      }
      return null;
    }

    case "release_modifiers": {
      const sess = activeSessions.get(String(params.hostId ?? ""));
      if (sess && !sess.closed) {
        sendSealedBinary(wasm, sess, new Uint8Array([OP_INPUT_RELEASE_ALL]));
      }
      return null;
    }

    case "set_cursor_capture": {
      const sess = activeSessions.get(String(params.hostId ?? ""));
      if (sess && !sess.closed) {
        sendSealedJson(wasm, sess, {
          method: "set_cursor_capture",
          params: {
            target_id: String(params.targetId ?? ""),
            capture_cursor: Boolean(params.captureCursor),
          },
        });
      }
      return null;
    }

    case "set_stream_quality": {
      const sess = requireSession(String(params.hostId ?? ""));
      sess.hasExplicitQuality = true;
      const preset = String(params.preset ?? "auto");
      const userLockedHigh =
        preset === "original" ||
        preset === "ultra" ||
        preset === "4k" ||
        preset === "2k" ||
        preset === "qhd" ||
        preset === "uhd";
      let effMaxFps =
        params.maxFps != null ? Number(params.maxFps) : null;
      let effMaxHeight =
        params.maxHeightPx != null ? Number(params.maxHeightPx) : null;
      let effBitrate =
        params.bitrateKbps != null ? Number(params.bitrateKbps) : null;
      let effDynamicFps =
        typeof params.dynamicFps === "boolean" ? params.dynamicFps : undefined;
      const requestedHiRes =
        userLockedHigh ||
        (effMaxHeight != null && (effMaxHeight >= 1440 || effMaxHeight === 0));
      const severelyDegraded =
        sess.qosSessionState === "degraded" &&
        (sess.qosQualityTier >= 2 || sess.qosPacerMs >= 120);

      if (sess.viaRelay && !userLockedHigh && effBitrate == null) {
        if (sess.wireTransportMode === "http_poll") {
          effMaxFps = effMaxFps != null ? Math.min(effMaxFps, 24) : 24;
          effMaxHeight =
            effMaxHeight != null && effMaxHeight > 0 ? Math.min(effMaxHeight, 900) : 900;
          effBitrate = 1600;
          effDynamicFps = true;
        } else if (severelyDegraded) {
          effMaxFps = effMaxFps != null ? Math.min(effMaxFps, 30) : 30;
          const capH = requestedHiRes || preset === "balanced" ? 1080 : 900;
          effMaxHeight =
            effMaxHeight != null && effMaxHeight > 0 ? Math.min(effMaxHeight, capH) : capH;
          effBitrate = requestedHiRes ? 3200 : preset === "balanced" ? 2600 : 2000;
          effDynamicFps = true;
        } else if (requestedHiRes) {
          // Preserve requested >=1440p (`2K` / `4K` / `Original`) resolution & host BWE bitrate curve
          // on steady relays even when baseline geographic `rttMs >= 80`.
          if (sess.rttMs >= 180 || sess.wireTransportMode !== "wss") {
            effMaxFps = effMaxFps != null ? Math.min(effMaxFps, 30) : 30;
          } else if (sess.rttMs >= 110) {
            effMaxFps = effMaxFps != null ? Math.min(effMaxFps, 45) : 45;
          }
          effDynamicFps = effDynamicFps ?? true;
        } else if (sess.rttMs >= 180 || sess.wireTransportMode !== "wss") {
          effMaxFps = effMaxFps != null ? Math.min(effMaxFps, 30) : 30;
          const capH = preset === "balanced" || effMaxHeight === 1080 ? 1080 : 900;
          effMaxHeight = effMaxHeight != null ? Math.min(effMaxHeight, capH) : capH;
          effBitrate = capH >= 1080 ? 2800 : 2000;
          effDynamicFps = true;
        } else if (sess.rttMs >= 80) {
          effMaxFps = effMaxFps != null ? Math.min(effMaxFps, 45) : 45;
          effMaxHeight = effMaxHeight != null ? Math.min(effMaxHeight, 1080) : 1080;
          effBitrate = 4000;
          effDynamicFps = true;
        }
      }

      sendSealedJson(wasm, sess, {
        method: "set_stream_quality",
        params: {
          target_id: String(params.targetId ?? ""),
          preset,
          max_fps: effMaxFps,
          max_height_px: effMaxHeight,
          bitrate_kbps: effBitrate,
          ...(typeof effDynamicFps === "boolean" ? { dynamic_fps: effDynamicFps } : {}),
        },
      });
      return null;
    }

    case "list_display_modes": {
      const sess = requireSession(String(params.hostId ?? ""));
      const targetId = String(params.targetId ?? "");
      const d = await callSessionRpc(
        wasm,
        sess,
        { method: "list_display_modes", params: { target_id: targetId } },
        (ev, data) => ev === "display_modes" && data.target_id === targetId
      );
      return d as unknown as RemoteDisplayModesView;
    }

    case "set_display_resolution": {
      const sess = requireSession(String(params.hostId ?? ""));
      const d = await callSessionRpc(
        wasm,
        sess,
        {
          method: "set_display_resolution",
          params: {
            target_id: String(params.targetId ?? ""),
            width: Number(params.width ?? 0),
            height: Number(params.height ?? 0),
            ...(typeof params.hiDpi === "boolean" ? { hi_dpi: params.hiDpi } : {}),
            ...(params.permanent === true ? { permanent: true } : {}),
          },
        },
        (ev) => ev === "action_ok" || ev === "targets_snapshot"
      );
      if (Array.isArray(d.targets)) {
        sess.targets = d.targets as RemoteTargetSummary[];
      }
      return typeof d.detail === "string" ? d.detail : "ok";
    }

    case "create_virtual_display": {
      const sess = requireSession(String(params.hostId ?? ""));
      const d = await callSessionRpc(
        wasm,
        sess,
        {
          method: "create_virtual_display",
          params: {
            width: Number(params.width ?? 1920),
            height: Number(params.height ?? 1080),
            refresh_rate: Number(params.refreshRate ?? 60),
            hi_dpi: params.hiDpi !== undefined ? Boolean(params.hiDpi) : true,
            ...(params.name ? { name: String(params.name) } : {}),
          },
        },
        (ev) => ev === "targets_snapshot" || ev === "action_ok"
      );
      if (Array.isArray(d.targets)) {
        sess.targets = d.targets as RemoteTargetSummary[];
        return sess.targets;
      }
      const snap = await callSessionRpc(
        wasm,
        sess,
        { method: "list_targets" },
        (ev) => ev === "targets_snapshot"
      );
      sess.targets = (Array.isArray(snap.targets) ? snap.targets : []) as RemoteTargetSummary[];
      return sess.targets;
    }

    case "remove_virtual_display": {
      const sess = requireSession(String(params.hostId ?? ""));
      const d = await callSessionRpc(
        wasm,
        sess,
        {
          method: "remove_virtual_display",
          params: { target_id: String(params.targetId ?? "") },
        },
        (ev) => ev === "targets_snapshot" || ev === "action_ok"
      );
      if (Array.isArray(d.targets)) {
        sess.targets = d.targets as RemoteTargetSummary[];
        return sess.targets;
      }
      const snap = await callSessionRpc(
        wasm,
        sess,
        { method: "list_targets" },
        (ev) => ev === "targets_snapshot"
      );
      sess.targets = (Array.isArray(snap.targets) ? snap.targets : []) as RemoteTargetSummary[];
      return sess.targets;
    }

    case "send_key_combo": {
      const sess = requireSession(String(params.hostId ?? ""));
      const d = await callSessionRpc(
        wasm,
        sess,
        {
          method: "send_key_combo",
          params: {
            target_id: String(params.targetId ?? ""),
            combo: String(params.combo ?? ""),
          },
        },
        (ev) => ev === "action_ok"
      );
      return typeof d.detail === "string" ? d.detail : "ok";
    }

    case "host_power_control": {
      const sess = requireSession(String(params.hostId ?? ""));
      const d = await callSessionRpc(
        wasm,
        sess,
        {
          method: "host_power_control",
          params: {
            target_id: String(params.targetId ?? ""),
            action: String(params.action ?? ""),
          },
        },
        (ev) => ev === "action_ok"
      );
      return typeof d.detail === "string" ? d.detail : "ok";
    }

    case "set_auto_clipboard": {
      const sess = activeSessions.get(String(params.hostId ?? ""));
      if (sess && !sess.closed) {
        sendSealedJson(wasm, sess, {
          method: "set_auto_clipboard",
          params: { enabled: Boolean(params.enabled) },
        });
      }
      return null;
    }

    case "get_clipboard": {
      const sess = requireSession(String(params.hostId ?? ""));
      const targetId = String(params.targetId ?? "");
      const d = await callSessionRpc(
        wasm,
        sess,
        { method: "get_clipboard", params: { target_id: targetId } },
        (ev) => ev === "clipboard_data"
      );
      return typeof d.text === "string" ? d.text : "";
    }

    case "get_clipboard_bundle": {
      const sess = requireSession(String(params.hostId ?? ""));
      const targetId = String(params.targetId ?? "");
      const d = await callSessionRpc(
        wasm,
        sess,
        { method: "get_clipboard_bundle", params: { target_id: targetId } },
        (ev) => ev === "clipboard_data"
      );
      const text = typeof d.text === "string" ? d.text : "";
      const files = Array.isArray(d.files) ? d.files : [];
      return {
        kind:
          typeof d.kind === "string" && d.kind
            ? d.kind
            : files.length > 0
            ? "files"
            : text
            ? "text"
            : "empty",
        text,
        files,
        seq: Number(d.seq ?? 0) || 0,
        updated_at_ms: Number(d.updated_at_ms ?? 0) || 0,
        age_ms: typeof d.age_ms === "number" ? d.age_ms : null,
      };
    }

    case "set_clipboard": {
      const sess = requireSession(String(params.hostId ?? ""));
      sendSealedJson(wasm, sess, {
        method: "set_clipboard",
        params: {
          target_id: String(params.targetId ?? ""),
          text: String(params.text ?? ""),
        },
      });
      return null;
    }

    case "poll_live_meta": {
      const sess = activeSessions.get(String(params.hostId ?? ""));
      const sinceSeq = Number(params.sinceClipboardSeq ?? 0);
      if (!sess || sess.closed) {
        return {
          cursor_css: "default",
          cursor_visible: true,
          clipboard_seq: sinceSeq,
          clipboard_text: null,
        } satisfies RemoteSessionLiveMeta;
      }
      let targetsHash = 0;
      for (const t of sess.targets) {
        for (let i = 0; i < t.id.length; i++) {
          targetsHash = ((targetsHash << 5) - targetsHash + t.id.charCodeAt(i)) | 0;
        }
        targetsHash = ((targetsHash << 5) - targetsHash + t.resolution[0] + t.resolution[1]) | 0;
      }
      return {
        cursor_css: sess.cursorCss,
        cursor_visible: sess.cursorVisible,
        clipboard_seq: sess.clipboardSeq,
        clipboard_text: sess.clipboardSeq > sinceSeq ? sess.clipboardText : null,
        live_rtt_ms: sess.rttMs,
        udp_active: false,
        transport_kind: sess.transportKind,
        addr: sess.addr,
        is_lan: sess.transportKind === "direct_p2p" && isLanEndpointAddr(sess.addr),
        capture_ms: sess.qosCaptureMs,
        encode_ms: sess.qosEncodeMs,
        pacer_ms: sess.qosPacerMs,
        fec_active: sess.qosFecActive,
        quality_tier: sess.qosQualityTier,
        session_state: sess.qosSessionState,
        targets_hash: targetsHash >>> 0,
      } satisfies RemoteSessionLiveMeta;
    }

    case "poll_frame": {
      const sess = activeSessions.get(String(params.hostId ?? ""));
      const lastSeq = Number(params.lastSeq ?? 0);
      if (
        !sess ||
        sess.closed ||
        !sess.latestRgbaFramePacket ||
        sess.latestFrameSeq <= lastSeq
      ) {
        return new ArrayBuffer(0);
      }
      return sess.latestRgbaFramePacket.slice(0);
    }

    case "capture_thumbnail": {
      const sess = requireSession(String(params.hostId ?? ""));
      const targetId = String(params.targetId ?? "");
      const maxWidth = Number(params.maxWidth ?? 384);
      const d = await callSessionRpc(
        wasm,
        sess,
        {
          method: "capture_thumbnail",
          params: { target_id: targetId, max_width: maxWidth, mcp_origin: false },
        },
        (ev, data) => ev === "thumbnail_frame" && data.target_id === targetId,
        12_000
      );
      const b64 = typeof d.png_base64 === "string" ? d.png_base64 : "";
      return b64.startsWith("data:") ? b64 : b64 ? `data:image/png;base64,${b64}` : "";
    }

    case "list_apps": {
      const sess = requireSession(String(params.hostId ?? ""));
      const targetId = String(params.targetId ?? "");
      const d = await callSessionRpc(
        wasm,
        sess,
        { method: "list_apps", params: { target_id: targetId } },
        (ev, data) => ev === "apps_list" && data.target_id === targetId
      );
      return (Array.isArray(d.apps) ? d.apps : []) as RemoteAppEntry[];
    }

    case "launch_app": {
      const sess = requireSession(String(params.hostId ?? ""));
      await callSessionRpc(
        wasm,
        sess,
        {
          method: "launch_app",
          params: {
            target_id: String(params.targetId ?? ""),
            package_name: String(params.packageName ?? ""),
            auto_start: Boolean(params.autoStart ?? true),
            orientation: params.orientation ?? null,
          },
        },
        (ev) => ev === "action_ok" || ev === "app_launch_progress"
      );
      return null;
    }

    case "list_files": {
      const sess = requireSession(String(params.hostId ?? ""));
      const targetId = String(params.targetId ?? "");
      const d = await callSessionRpc(
        wasm,
        sess,
        {
          method: "list_files",
          params: { target_id: targetId, path: params.path ?? null },
        },
        (ev, data) => ev === "files_list" && data.target_id === targetId
      );
      return d as unknown as RemoteFilesListing;
    }

    case "create_dir": {
      const sess = requireSession(String(params.hostId ?? ""));
      await callSessionRpc(
        wasm,
        sess,
        {
          method: "create_dir",
          params: {
            target_id: String(params.targetId ?? ""),
            path: String(params.path ?? ""),
          },
        },
        (ev) => ev === "action_ok"
      );
      return null;
    }

    case "delete_file": {
      const sess = requireSession(String(params.hostId ?? ""));
      await callSessionRpc(
        wasm,
        sess,
        {
          method: "delete_file",
          params: {
            target_id: String(params.targetId ?? ""),
            path: String(params.path ?? ""),
          },
        },
        (ev) => ev === "action_ok"
      );
      return null;
    }

    case "upload_init": {
      const sess = requireSession(String(params.hostId ?? ""));
      const uploadId = String(params.uploadId ?? "");
      return callSessionRpc(
        wasm,
        sess,
        {
          method: "upload_package_init",
          params: {
            upload_id: uploadId,
            target_id: String(params.targetId ?? ""),
            file_name: String(params.fileName ?? ""),
            total_bytes: Number(params.totalBytes ?? 0),
            sha256: String(params.sha256 ?? ""),
            auto_launch: Boolean(params.autoLaunch),
            transfer_kind: params.transferKind ?? null,
            dest_dir: params.destDir ?? null,
          },
        },
        (ev, d) => ev === "upload_ready" && d.upload_id === uploadId,
        30_000
      );
    }

    case "upload_chunk": {
      const sess = requireSession(String(params.hostId ?? ""));
      const uploadId = String(params.uploadId ?? "");
      return callSessionRpc(
        wasm,
        sess,
        {
          method: "upload_package_chunk",
          params: {
            upload_id: uploadId,
            offset: Number(params.offset ?? 0),
            data_base64: String(params.dataBase64 ?? ""),
          },
        },
        (ev, d) => ev === "upload_ack" && d.upload_id === uploadId,
        30_000
      );
    }

    case "upload_commit": {
      const sess = requireSession(String(params.hostId ?? ""));
      const uploadId = String(params.uploadId ?? "");
      return callSessionRpc(
        wasm,
        sess,
        {
          method: "upload_package_commit",
          params: { upload_id: uploadId },
        },
        (ev, d) =>
          ev === "install_status" &&
          d.upload_id === uploadId &&
          (d.status === "succeeded" ||
            d.status === "failed" ||
            d.status === "user_confirm_required"),
        120_000
      );
    }

    case "download_init": {
      const sess = requireSession(String(params.hostId ?? ""));
      const transferId = String(params.transferId ?? "");
      return callSessionRpc(
        wasm,
        sess,
        {
          method: "download_file_init",
          params: {
            transfer_id: transferId,
            target_id: String(params.targetId ?? ""),
            remote_path: String(params.remotePath ?? ""),
          },
        },
        (ev, d) => ev === "download_ready" && d.transfer_id === transferId,
        30_000
      );
    }

    case "download_chunk": {
      const sess = requireSession(String(params.hostId ?? ""));
      const transferId = String(params.transferId ?? "");
      return callSessionRpc(
        wasm,
        sess,
        {
          method: "download_file_chunk",
          params: {
            transfer_id: transferId,
            offset: Number(params.offset ?? 0),
            length: Number(params.length ?? 262_144),
          },
        },
        (ev, d) => ev === "download_chunk" && d.transfer_id === transferId,
        30_000
      );
    }

    case "download_close": {
      const sess = activeSessions.get(String(params.hostId ?? ""));
      if (sess && !sess.closed) {
        sendSealedJson(wasm, sess, {
          method: "download_file_close",
          params: { transfer_id: String(params.transferId ?? "") },
        });
      }
      return null;
    }

    case "check_terminal_env": {
      const sess = requireSession(String(params.hostId ?? ""));
      const targetId = String(params.targetId ?? "");
      const d = await callSessionRpc(
        wasm,
        sess,
        { method: "check_terminal_environment", params: { target_id: targetId } },
        (ev, data) => ev === "terminal_environment" && data.target_id === targetId
      );
      return d as unknown as TerminalEnvironmentView;
    }

    case "verify_terminal_access": {
      const sess = requireSession(String(params.hostId ?? ""));
      const targetId = String(params.targetId ?? "");
      const d = await callSessionRpc(
        wasm,
        sess,
        {
          method: "verify_terminal_access",
          params: {
            target_id: targetId,
            credential: String(params.credential ?? ""),
            unlock_desktop: Boolean(params.unlockDesktop),
          },
        },
        (ev, data) => ev === "terminal_access_result" && data.target_id === targetId
      );
      return d as unknown as TerminalAccessVerifyView;
    }

    case "open_local_terminal_coview": {
      const sess = requireSession(String(params.hostId ?? ""));
      const d = await callSessionRpc(
        wasm,
        sess,
        {
          method: "open_local_terminal_co_view",
          params: {
            target_id: String(params.targetId ?? ""),
            term_id: String(params.termId ?? ""),
          },
        },
        (ev) => ev === "action_ok"
      );
      return typeof d.detail === "string" ? d.detail : "ok";
    }

    case "list_terminals": {
      const sess = requireSession(String(params.hostId ?? ""));
      const targetId = String(params.targetId ?? "");
      const d = await callSessionRpc(
        wasm,
        sess,
        { method: "list_terminals", params: { target_id: targetId } },
        (ev, data) => ev === "terminals_snapshot" && data.target_id === targetId
      );
      return (Array.isArray(d.sessions) ? d.sessions : []) as RemoteTerminalSummary[];
    }

    case "open_terminal": {
      const sess = requireSession(String(params.hostId ?? ""));
      const targetId = String(params.targetId ?? "");
      const d = await callSessionRpc(
        wasm,
        sess,
        {
          method: "open_terminal",
          params: {
            target_id: targetId,
            ...(params.customTitle ? { custom_title: String(params.customTitle) } : {}),
            ...(params.shell ? { shell: String(params.shell) } : {}),
            cols: Number(params.cols ?? 100),
            rows: Number(params.rows ?? 30),
            ...(params.cwd ? { cwd: String(params.cwd) } : {}),
            persistent: params.persistent !== false,
            mcp_origin: false,
          },
        },
        (ev, data) => ev === "terminal_attached" && data.target_id === targetId
      );
      const termNum = Number(d.term_num ?? 0);
      const summary = d.summary as RemoteTerminalSummary;
      sess.terminals.set(termNum, {
        chunks: [],
        latestOffset: summary.current_offset ?? 0,
        lastAckedOffset: summary.current_offset ?? 0,
        exitCode: null,
        exitReason: null,
      });
      return {
        summary,
        term_num: termNum,
        hydrate_mode: String(d.hydrate_mode ?? "delta"),
        payload_base64: String(d.payload_base64 ?? ""),
      } satisfies RemoteTerminalAttachedView;
    }

    case "attach_terminal": {
      const sess = requireSession(String(params.hostId ?? ""));
      const targetId = String(params.targetId ?? "");
      const d = await callSessionRpc(
        wasm,
        sess,
        {
          method: "attach_terminal",
          params: {
            target_id: targetId,
            term_id: String(params.termId ?? ""),
            cols: Number(params.cols ?? 100),
            rows: Number(params.rows ?? 30),
            ...(typeof params.knownOffset === "number" ? { known_offset: params.knownOffset } : {}),
          },
        },
        (ev, data) => ev === "terminal_attached" && data.target_id === targetId
      );
      const termNum = Number(d.term_num ?? 0);
      const summary = d.summary as RemoteTerminalSummary;
      sess.terminals.set(termNum, {
        chunks: [],
        latestOffset: summary.current_offset ?? 0,
        lastAckedOffset: summary.current_offset ?? 0,
        exitCode: summary.exit_code ?? null,
        exitReason: null,
      });
      return {
        summary,
        term_num: termNum,
        hydrate_mode: String(d.hydrate_mode ?? "delta"),
        payload_base64: String(d.payload_base64 ?? ""),
      } satisfies RemoteTerminalAttachedView;
    }

    case "detach_terminal": {
      const sess = requireSession(String(params.hostId ?? ""));
      const targetId = String(params.targetId ?? "");
      const d = await callSessionRpc(
        wasm,
        sess,
        {
          method: "detach_terminal",
          params: { target_id: targetId, term_id: String(params.termId ?? "") },
        },
        (ev, data) => ev === "terminals_snapshot" && data.target_id === targetId
      );
      return (Array.isArray(d.sessions) ? d.sessions : []) as RemoteTerminalSummary[];
    }

    case "rename_terminal": {
      const sess = requireSession(String(params.hostId ?? ""));
      const targetId = String(params.targetId ?? "");
      const d = await callSessionRpc(
        wasm,
        sess,
        {
          method: "rename_terminal",
          params: {
            target_id: targetId,
            term_id: String(params.termId ?? ""),
            custom_title: params.customTitle ?? null,
          },
        },
        (ev, data) => ev === "terminals_snapshot" && data.target_id === targetId
      );
      return (Array.isArray(d.sessions) ? d.sessions : []) as RemoteTerminalSummary[];
    }

    case "close_terminal": {
      const sess = requireSession(String(params.hostId ?? ""));
      const targetId = String(params.targetId ?? "");
      const d = await callSessionRpc(
        wasm,
        sess,
        {
          method: "close_terminal",
          params: {
            target_id: targetId,
            term_id: String(params.termId ?? ""),
            force_kill: params.forceKill !== false,
          },
        },
        (ev, data) => ev === "terminals_snapshot" && data.target_id === targetId
      );
      return (Array.isArray(d.sessions) ? d.sessions : []) as RemoteTerminalSummary[];
    }

    case "write_terminal": {
      const sess = requireSession(String(params.hostId ?? ""));
      const termNum = Number(params.termNum ?? 0);
      let raw: Uint8Array;
      if (typeof params.dataBase64 === "string" && params.dataBase64) {
        const bin = atob(params.dataBase64);
        raw = new Uint8Array(bin.length);
        for (let i = 0; i < bin.length; i++) raw[i] = bin.charCodeAt(i);
      } else if (typeof params.text === "string" && params.text) {
        raw = textEncoder.encode(params.text);
      } else {
        return null;
      }
      const maxChunk = 32 * 1024;
      for (let off = 0; off < raw.byteLength; off += maxChunk) {
        const slice = raw.subarray(off, Math.min(raw.byteLength, off + maxChunk));
        const pkt = new Uint8Array(11 + slice.byteLength);
        const dv = new DataView(pkt.buffer);
        pkt[0] = OP_TERM_DATA;
        dv.setUint16(1, termNum & 0xffff, true);
        dv.setUint32(3, 0, true);
        dv.setUint32(7, 0, true);
        pkt.set(slice, 11);
        sendSealedBinary(wasm, sess, pkt);
      }
      return null;
    }

    case "resize_terminal": {
      const sess = activeSessions.get(String(params.hostId ?? ""));
      if (sess && !sess.closed) {
        const pkt = new Uint8Array(11);
        const dv = new DataView(pkt.buffer);
        pkt[0] = OP_TERM_RESIZE;
        dv.setUint16(1, Number(params.termNum ?? 0) & 0xffff, true);
        dv.setUint16(3, Number(params.cols ?? 80) & 0xffff, true);
        dv.setUint16(5, Number(params.rows ?? 24) & 0xffff, true);
        dv.setUint16(7, Number(params.pixelWidth ?? 0) & 0xffff, true);
        dv.setUint16(9, Number(params.pixelHeight ?? 0) & 0xffff, true);
        sendSealedBinary(wasm, sess, pkt);
      }
      return null;
    }

    case "signal_terminal": {
      const sess = requireSession(String(params.hostId ?? ""));
      const termNum = Number(params.termNum ?? 0);
      const sigName = String(params.signal ?? "sigint").toLowerCase();
      if (sigName === "eof") {
        const pkt = new Uint8Array(12);
        const dv = new DataView(pkt.buffer);
        pkt[0] = OP_TERM_DATA;
        dv.setUint16(1, termNum & 0xffff, true);
        pkt[11] = 0x04; // Ctrl+D
        sendSealedBinary(wasm, sess, pkt);
        return null;
      }
      if (sigName === "sigquit") {
        const pkt = new Uint8Array(12);
        const dv = new DataView(pkt.buffer);
        pkt[0] = OP_TERM_DATA;
        dv.setUint16(1, termNum & 0xffff, true);
        pkt[11] = 0x1c; // Ctrl+\
        sendSealedBinary(wasm, sess, pkt);
        return null;
      }
      const codeMap: Record<string, number> = {
        sigint: 1,
        sigterm: 2,
        sigkill: 3,
        sigtstp: 4,
        sighup: 5,
      };
      const pkt = new Uint8Array(4);
      const dv = new DataView(pkt.buffer);
      pkt[0] = OP_TERM_SIGNAL;
      dv.setUint16(1, termNum & 0xffff, true);
      pkt[3] = codeMap[sigName] ?? 1;
      sendSealedBinary(wasm, sess, pkt);
      return null;
    }

    case "poll_terminal": {
      const sess = activeSessions.get(String(params.hostId ?? ""));
      const termNum = Number(params.termNum ?? 0);
      const ring = sess?.terminals.get(termNum);
      if (!ring) {
        return {
          data_base64: "",
          latest_offset: null,
          exit_code: null,
          exit_reason: null,
        } satisfies RemoteTerminalPollView;
      }
      let dataBase64 = "";
      if (ring.chunks.length > 0) {
        let total = 0;
        for (const c of ring.chunks) total += c.byteLength;
        const merged = new Uint8Array(total);
        let pos = 0;
        for (const c of ring.chunks) {
          merged.set(c, pos);
          pos += c.byteLength;
        }
        ring.chunks.length = 0;
        dataBase64 = bytesToBase64(merged);
      }
      return {
        data_base64: dataBase64,
        latest_offset: ring.latestOffset,
        exit_code: ring.exitCode,
        exit_reason: ring.exitReason,
      } satisfies RemoteTerminalPollView;
    }

    case "exec_command": {
      const sess = requireSession(String(params.hostId ?? ""));
      const reqTag = crypto.randomUUID();
      const d = await callSessionRpc(
        wasm,
        sess,
        {
          method: "exec_command",
          params: {
            req_tag: reqTag,
            target_id: String(params.targetId ?? ""),
            command: String(params.command ?? ""),
            ...(params.shell ? { shell: String(params.shell) } : {}),
            ...(params.cwd ? { cwd: String(params.cwd) } : {}),
            ...(typeof params.timeoutMs === "number" ? { timeout_ms: params.timeoutMs } : {}),
            mcp_origin: false,
          },
        },
        (ev, data) => ev === "exec_command_result" && data.req_tag === reqTag,
        65_000
      );
      return d;
    }

    case "get_system_telemetry": {
      const sess = requireSession(String(params.hostId ?? ""));
      const targetId = String(params.targetId ?? "");
      const d = await callSessionRpc(
        wasm,
        sess,
        { method: "get_system_telemetry", params: { target_id: targetId } },
        (ev, data) => ev === "system_telemetry" && data.target_id === targetId
      );
      return d.telemetry as RemoteSystemTelemetry;
    }

    default:
      throw new Error(`unsupported worker RPC action: ${action}`);
  }
}

workerScope.onmessage = async (ev: MessageEvent) => {
  const msg = ev.data as {
    id?: number;
    action?: string;
    params?: Record<string, unknown>;
  };
  if (!msg || typeof msg.id !== "number" || typeof msg.action !== "string") {
    return;
  }
  try {
    const result = await dispatchWorkerRpc(msg.action, msg.params ?? {}, ev.ports);
    if (result instanceof ArrayBuffer) {
      workerScope.postMessage({ kind: "reply", id: msg.id, ok: true, result }, [result]);
    } else {
      workerScope.postMessage({ kind: "reply", id: msg.id, ok: true, result });
    }
  } catch (err) {
    workerScope.postMessage({
      kind: "reply",
      id: msg.id,
      ok: false,
      error: err instanceof Error ? err.message : String(err),
    });
  }
};
