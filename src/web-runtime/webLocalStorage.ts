/**
 * 100% Browser-Local Persistence & WebCrypto PIN Vault for `web-remote.kukuvm.com`
 * (`docs/19-KUKU-WEB-REMOTE-CONTROLLER-ARCHITECTURE.md` §3).
 *
 * Architectural guarantee: All login sessions, device identity keys, UI preferences, bookmarks,
 * TOFU pinned host Ed25519 keys, and self-hosted `wss://` relay configs remain exclusively in the
 * user's local browser storage (`localStorage` / `sessionStorage` / `IndexedDB`).
 */
import type {
  EntitlementPolicy,
  RelayLinkMode,
  SavedHostBookmark,
  SelfHostedRelayNode,
} from "../types/remote";

export const WEB_KEY_PREFIX = "kuku.web.v1.";
const KEY_DEVICE_IDENTITY = `${WEB_KEY_PREFIX}device_identity`;
const KEY_EPHEMERAL_MODE = `${WEB_KEY_PREFIX}ephemeral_mode`;
const KEY_AUTH_SESSION = `${WEB_KEY_PREFIX}auth_session`;
const KEY_UI_PREFS = `${WEB_KEY_PREFIX}ui_prefs`;
const KEY_BOOKMARKS = `${WEB_KEY_PREFIX}bookmarks`;
const KEY_PINNED_HOSTS = `${WEB_KEY_PREFIX}pinned_hosts`;
const KEY_SELF_HOSTED_RELAYS = `${WEB_KEY_PREFIX}self_hosted_relays`;
const KEY_PRIVATE_CLOUD = `${WEB_KEY_PREFIX}private_cloud`;
const KEY_TRANSPORT_MODE = `${WEB_KEY_PREFIX}transport_mode`;
const KEY_FALLBACK_VAULT_KEY = `${WEB_KEY_PREFIX}vault_fallback_k`;
const KEY_RELAY_SYNC_PASSPHRASE = `${WEB_KEY_PREFIX}relay_sync_passphrase`;

export type WebTransportMode = "auto" | "https_stream" | "https_poll";

const IDB_DB_NAME = "kuku_web_keystore_v1";
const IDB_STORE_NAME = "keys";
const IDB_MASTER_KEY_ID = "pin_vault_aes_gcm_256";

export const DEFAULT_CONTROL_REMOTE_URL = "https://control-remote.kukuvm.com";

export const PIONEER_FREE_POLICY: EntitlementPolicy = {
  plan_id: "pioneer_free",
  badge_label: "Pioneer Free",
  max_bound_nodes: 20,
  max_concurrent_streams: 4,
  max_lan_fps: 144,
  max_wan_height_px: 2160,
  max_wan_fps: 120,
  max_stream_bitrate_kbps: 100_000,
  relay_rate_limit_kbps: 50_000,
  max_desktop_shortcuts: 32,
  max_apk_upload_mb: 2048,
  allow_cross_device_sync: true,
  allow_self_hosted_relay: true,
};

export interface WebDeviceIdentity {
  device_id: string;
  device_name: string;
  controller_seed_32: number[];
  created_at_ms: number;
}

export interface PersistedWebAuthSession {
  cloud_base_url: string;
  access_token: string;
  refresh_token: string;
  user_id: string;
  email: string;
  display_name: string;
  avatar?: string | null;
  client_prefs_json?: string | null;
  trust_mode: "trusted" | "temporary" | string;
  temp_idle_timeout_mins: number;
  policy: EntitlementPolicy;
  lease: Record<string, unknown> | null;
  saved_at_ms: number;
}

export interface WebUiPreferences {
  language: string | null;
  theme: "dark" | "light" | null;
  prefer_official_relay_only: boolean;
  keep_connection_on_stage_exit: boolean;
  mobile_auto_pip_on_background: boolean;
  preferred_self_hosted_relay_id: string | null;
  relay_sync_enabled: boolean;
  relay_sync_include_keys: boolean;
  boss_key_enabled: boolean;
  boss_key_shortcut: string;
  boss_key_mute_audio: boolean;
  boss_key_hide_tray: boolean;
  connection_route_mode: "p2p_first" | "force_relay";
  relay_transport_mode: "auto" | "tcp_ws_only";
  relay_disable_dscp: boolean;
  direct_encryption_mode: "full" | "weak" | "none";
  allow_wan_p2p_unencrypted: boolean;
  host_min_direct_encryption_mode: "full" | "weak" | "none";
}

export interface WebPrivateCloudConfig {
  ws_url: string;
  https_url?: string | null;
  link_mode?: RelayLinkMode;
  access_key: string | null;
}

interface StoredBookmarkRecord {
  host_id: string;
  host_name: string;
  addr: string;
  encrypted_pin?: string | null;
  peer_code?: string | null;
  updated_at_ms?: number;
}

function safeGetStorage(kind: "local" | "session"): Storage | null {
  if (typeof window === "undefined") return null;
  try {
    return kind === "local" ? window.localStorage : window.sessionStorage;
  } catch {
    return null;
  }
}

function readJson<T>(storage: Storage | null, key: string): T | null {
  if (!storage) return null;
  try {
    const raw = storage.getItem(key);
    if (!raw) return null;
    return JSON.parse(raw) as T;
  } catch {
    return null;
  }
}

function writeJson(storage: Storage | null, key: string, value: unknown): void {
  if (!storage) return;
  try {
    storage.setItem(key, JSON.stringify(value));
  } catch {
    // ignore storage quota errors
  }
}

function detectBrowserDeviceName(): string {
  if (typeof navigator === "undefined") return "KuKu Web Controller";
  const ua = navigator.userAgent || "";
  let browser = "Browser";
  if (/Edg\//i.test(ua)) browser = "Edge";
  else if (/Chrome\//i.test(ua)) browser = "Chrome";
  else if (/Firefox\//i.test(ua)) browser = "Firefox";
  else if (/Safari\//i.test(ua)) browser = "Safari";

  let os = "Web";
  if (/Windows/i.test(ua)) os = "Windows";
  else if (/iPad/i.test(ua) || (/macintosh/i.test(ua) && navigator.maxTouchPoints > 1)) os = "iPadOS";
  else if (/iPhone|iPod/i.test(ua)) os = "iOS";
  else if (/Android/i.test(ua)) os = "Android";
  else if (/Macintosh|Mac OS X/i.test(ua)) os = "macOS";
  else if (/Linux/i.test(ua)) os = "Linux";

  return `KuKu Web (${browser} · ${os})`;
}

export function getOrCreateWebDeviceIdentity(): WebDeviceIdentity {
  const ephemeral = getWebEphemeralLoginMode();
  const primary = safeGetStorage(ephemeral ? "session" : "local");
  const secondary = safeGetStorage("local");
  const existing =
    readJson<WebDeviceIdentity>(primary, KEY_DEVICE_IDENTITY) ??
    (!ephemeral ? readJson<WebDeviceIdentity>(secondary, KEY_DEVICE_IDENTITY) : null);

  if (
    existing &&
    typeof existing.device_id === "string" &&
    existing.device_id.startsWith("web-") &&
    Array.isArray(existing.controller_seed_32) &&
    existing.controller_seed_32.length === 32
  ) {
    return existing;
  }

  const seed = Array.from(crypto.getRandomValues(new Uint8Array(32)));
  const created: WebDeviceIdentity = {
    device_id: `web-${crypto.randomUUID()}`,
    device_name: detectBrowserDeviceName(),
    controller_seed_32: seed,
    created_at_ms: Date.now(),
  };
  writeJson(primary, KEY_DEVICE_IDENTITY, created);
  return created;
}

export function updateWebDeviceName(nextName: string | null): WebDeviceIdentity {
  const cur = getOrCreateWebDeviceIdentity();
  const cleaned = nextName && nextName.trim() ? nextName.trim().slice(0, 64) : detectBrowserDeviceName();
  const updated: WebDeviceIdentity = {
    ...cur,
    device_name: cleaned,
  };
  const target = safeGetStorage(getWebEphemeralLoginMode() ? "session" : "local");
  writeJson(target, KEY_DEVICE_IDENTITY, updated);
  return updated;
}

/**
 * Returns `true` when the user enabled "公共电脑临时登录（关页即焚）" (`sessionStorage`-only mode).
 */
export function getWebEphemeralLoginMode(): boolean {
  const ss = safeGetStorage("session");
  return ss?.getItem(KEY_EPHEMERAL_MODE) === "1";
}

/**
 * Switches between persistent local storage (`false`, default) and tab-scoped ephemeral mode (`true`),
 * migrating any active auth session cleanly between `localStorage` and `sessionStorage`.
 */
export function setWebEphemeralLoginMode(ephemeral: boolean): void {
  const currentSession = loadWebAuthSession();
  const ss = safeGetStorage("session");
  const ls = safeGetStorage("local");
  if (ephemeral) {
    ss?.setItem(KEY_EPHEMERAL_MODE, "1");
    ls?.removeItem(KEY_AUTH_SESSION);
    if (currentSession) {
      writeJson(ss, KEY_AUTH_SESSION, currentSession);
    }
  } else {
    ss?.removeItem(KEY_EPHEMERAL_MODE);
    ss?.removeItem(KEY_AUTH_SESSION);
    if (currentSession) {
      writeJson(ls, KEY_AUTH_SESSION, currentSession);
    }
  }
}

export function loadWebAuthSession(): PersistedWebAuthSession | null {
  const ss = safeGetStorage("session");
  const ls = safeGetStorage("local");
  if (getWebEphemeralLoginMode()) {
    return readJson<PersistedWebAuthSession>(ss, KEY_AUTH_SESSION);
  }
  return (
    readJson<PersistedWebAuthSession>(ls, KEY_AUTH_SESSION) ??
    readJson<PersistedWebAuthSession>(ss, KEY_AUTH_SESSION)
  );
}

export function saveWebAuthSession(session: PersistedWebAuthSession | null): void {
  const ss = safeGetStorage("session");
  const ls = safeGetStorage("local");
  if (!session) {
    ss?.removeItem(KEY_AUTH_SESSION);
    ls?.removeItem(KEY_AUTH_SESSION);
    return;
  }
  if (getWebEphemeralLoginMode() || session.trust_mode === "temporary") {
    ls?.removeItem(KEY_AUTH_SESSION);
    writeJson(ss, KEY_AUTH_SESSION, session);
  } else {
    ss?.removeItem(KEY_AUTH_SESSION);
    writeJson(ls, KEY_AUTH_SESSION, session);
  }
}

export function loadWebUiPreferences(): WebUiPreferences {
  const ls = safeGetStorage("local");
  const parsed = readJson<Partial<WebUiPreferences>>(ls, KEY_UI_PREFS);
  return {
    language: typeof parsed?.language === "string" ? parsed.language : null,
    theme:
      parsed?.theme === "dark" || parsed?.theme === "light" ? parsed.theme : null,
    prefer_official_relay_only: Boolean(parsed?.prefer_official_relay_only),
    keep_connection_on_stage_exit:
      typeof parsed?.keep_connection_on_stage_exit === "boolean"
        ? parsed.keep_connection_on_stage_exit
        : true,
    mobile_auto_pip_on_background:
      typeof parsed?.mobile_auto_pip_on_background === "boolean"
        ? parsed.mobile_auto_pip_on_background
        : true,
    preferred_self_hosted_relay_id:
      typeof parsed?.preferred_self_hosted_relay_id === "string" &&
      parsed.preferred_self_hosted_relay_id.trim()
        ? parsed.preferred_self_hosted_relay_id.trim()
        : null,
    relay_sync_enabled: Boolean(parsed?.relay_sync_enabled),
    relay_sync_include_keys: Boolean(parsed?.relay_sync_include_keys),
    boss_key_enabled: Boolean(parsed?.boss_key_enabled),
    boss_key_shortcut:
      typeof parsed?.boss_key_shortcut === "string" && parsed.boss_key_shortcut.trim()
        ? parsed.boss_key_shortcut.trim()
        : "Ctrl+Alt+Q",
    boss_key_mute_audio:
      typeof parsed?.boss_key_mute_audio === "boolean" ? parsed.boss_key_mute_audio : true,
    boss_key_hide_tray: Boolean(parsed?.boss_key_hide_tray),
    connection_route_mode:
      parsed?.connection_route_mode === "force_relay" ? "force_relay" : "p2p_first",
    relay_transport_mode:
      parsed?.relay_transport_mode === "tcp_ws_only" ? "tcp_ws_only" : "auto",
    relay_disable_dscp: Boolean(parsed?.relay_disable_dscp),
    direct_encryption_mode:
      parsed?.direct_encryption_mode === "full" || parsed?.direct_encryption_mode === "none"
        ? parsed.direct_encryption_mode
        : "weak",
    allow_wan_p2p_unencrypted: Boolean(parsed?.allow_wan_p2p_unencrypted),
    host_min_direct_encryption_mode:
      parsed?.host_min_direct_encryption_mode === "full" ||
      parsed?.host_min_direct_encryption_mode === "weak"
        ? parsed.host_min_direct_encryption_mode
        : "none",
  };
}

export function saveWebUiPreferences(partial: Partial<WebUiPreferences>): WebUiPreferences {
  const cur = loadWebUiPreferences();
  const next: WebUiPreferences = {
    language: partial.language !== undefined ? partial.language : cur.language,
    theme: partial.theme !== undefined ? partial.theme : cur.theme,
    prefer_official_relay_only:
      partial.prefer_official_relay_only !== undefined
        ? Boolean(partial.prefer_official_relay_only)
        : cur.prefer_official_relay_only,
    keep_connection_on_stage_exit:
      partial.keep_connection_on_stage_exit !== undefined
        ? Boolean(partial.keep_connection_on_stage_exit)
        : cur.keep_connection_on_stage_exit,
    mobile_auto_pip_on_background:
      partial.mobile_auto_pip_on_background !== undefined
        ? Boolean(partial.mobile_auto_pip_on_background)
        : cur.mobile_auto_pip_on_background,
    preferred_self_hosted_relay_id:
      partial.preferred_self_hosted_relay_id !== undefined
        ? partial.preferred_self_hosted_relay_id &&
          partial.preferred_self_hosted_relay_id.trim()
          ? partial.preferred_self_hosted_relay_id.trim()
          : null
        : cur.preferred_self_hosted_relay_id,
    relay_sync_enabled:
      partial.relay_sync_enabled !== undefined
        ? Boolean(partial.relay_sync_enabled)
        : cur.relay_sync_enabled,
    relay_sync_include_keys:
      partial.relay_sync_include_keys !== undefined
        ? Boolean(partial.relay_sync_include_keys)
        : cur.relay_sync_include_keys,
    boss_key_enabled:
      partial.boss_key_enabled !== undefined
        ? Boolean(partial.boss_key_enabled)
        : cur.boss_key_enabled,
    boss_key_shortcut:
      partial.boss_key_shortcut !== undefined && partial.boss_key_shortcut.trim()
        ? partial.boss_key_shortcut.trim()
        : cur.boss_key_shortcut,
    boss_key_mute_audio:
      partial.boss_key_mute_audio !== undefined
        ? Boolean(partial.boss_key_mute_audio)
        : cur.boss_key_mute_audio,
    boss_key_hide_tray:
      partial.boss_key_hide_tray !== undefined
        ? Boolean(partial.boss_key_hide_tray)
        : cur.boss_key_hide_tray,
    connection_route_mode:
      partial.connection_route_mode !== undefined
        ? partial.connection_route_mode === "force_relay"
          ? "force_relay"
          : "p2p_first"
        : cur.connection_route_mode,
    relay_transport_mode:
      partial.relay_transport_mode !== undefined
        ? partial.relay_transport_mode === "tcp_ws_only"
          ? "tcp_ws_only"
          : "auto"
        : cur.relay_transport_mode,
    relay_disable_dscp:
      partial.relay_disable_dscp !== undefined
        ? Boolean(partial.relay_disable_dscp)
        : cur.relay_disable_dscp,
    direct_encryption_mode:
      partial.direct_encryption_mode !== undefined
        ? partial.direct_encryption_mode === "full" || partial.direct_encryption_mode === "none"
          ? partial.direct_encryption_mode
          : "weak"
        : cur.direct_encryption_mode,
    allow_wan_p2p_unencrypted:
      partial.allow_wan_p2p_unencrypted !== undefined
        ? Boolean(partial.allow_wan_p2p_unencrypted)
        : cur.allow_wan_p2p_unencrypted,
    host_min_direct_encryption_mode:
      partial.host_min_direct_encryption_mode !== undefined
        ? partial.host_min_direct_encryption_mode === "full" ||
          partial.host_min_direct_encryption_mode === "weak"
          ? partial.host_min_direct_encryption_mode
          : "none"
        : cur.host_min_direct_encryption_mode,
  };
  writeJson(safeGetStorage("local"), KEY_UI_PREFS, next);
  return next;
}

export function loadWebRelaySyncPassphrase(): string | null {
  const ss = safeGetStorage("session");
  try {
    const raw = ss?.getItem(KEY_RELAY_SYNC_PASSPHRASE);
    return raw && raw.trim() ? raw.trim() : null;
  } catch {
    return null;
  }
}

export function saveWebRelaySyncPassphrase(passphrase: string | null): void {
  const ss = safeGetStorage("session");
  if (!ss) return;
  try {
    const clean = passphrase && passphrase.trim() ? passphrase.trim() : null;
    if (clean) {
      ss.setItem(KEY_RELAY_SYNC_PASSPHRASE, clean);
    } else {
      ss.removeItem(KEY_RELAY_SYNC_PASSPHRASE);
    }
  } catch {
    // ignore sessionStorage error
  }
}

export function getWebTransportMode(): WebTransportMode {
  const raw = safeGetStorage("local")?.getItem(KEY_TRANSPORT_MODE) ?? "";
  if (raw === "https_stream" || raw === "https_poll") {
    return raw;
  }
  return "auto";
}

export function setWebTransportMode(mode: WebTransportMode): WebTransportMode {
  const clean: WebTransportMode =
    mode === "https_stream" || mode === "https_poll" ? mode : "auto";
  try {
    safeGetStorage("local")?.setItem(KEY_TRANSPORT_MODE, clean);
  } catch {
    // ignore storage errors
  }
  return clean;
}

export function loadPinnedHostPubkeys(): Record<string, string> {
  return readJson<Record<string, string>>(safeGetStorage("local"), KEY_PINNED_HOSTS) ?? {};
}

export function savePinnedHostPubkey(hostId: string, pubkeyHex: string): void {
  if (!hostId || !pubkeyHex) return;
  const map = loadPinnedHostPubkeys();
  map[hostId] = pubkeyHex.trim().toLowerCase();
  writeJson(safeGetStorage("local"), KEY_PINNED_HOSTS, map);
}

export function resetPinnedHostIdentities(hostId?: string): number {
  const map = loadPinnedHostPubkeys();
  if (hostId) {
    if (!(hostId in map)) return 0;
    delete map[hostId];
    writeJson(safeGetStorage("local"), KEY_PINNED_HOSTS, map);
    return 1;
  }
  const count = Object.keys(map).length;
  safeGetStorage("local")?.removeItem(KEY_PINNED_HOSTS);
  return count;
}

export function loadSelfHostedRelays(): SelfHostedRelayNode[] {
  const list = readJson<SelfHostedRelayNode[]>(safeGetStorage("local"), KEY_SELF_HOSTED_RELAYS);
  return Array.isArray(list) ? list : [];
}

export function saveSelfHostedRelays(nodes: SelfHostedRelayNode[]): SelfHostedRelayNode[] {
  writeJson(safeGetStorage("local"), KEY_SELF_HOSTED_RELAYS, nodes);
  return nodes;
}

export function loadPrivateCloudConfig(): WebPrivateCloudConfig {
  const cfg = readJson<WebPrivateCloudConfig>(safeGetStorage("local"), KEY_PRIVATE_CLOUD);
  const linkMode: RelayLinkMode =
    cfg?.link_mode === "https_stream" || cfg?.link_mode === "https_poll"
      ? cfg.link_mode
      : "auto";
  return {
    ws_url: typeof cfg?.ws_url === "string" ? cfg.ws_url : "",
    https_url: typeof cfg?.https_url === "string" ? cfg.https_url : null,
    link_mode: linkMode,
    access_key: typeof cfg?.access_key === "string" ? cfg.access_key : null,
  };
}

export function savePrivateCloudConfig(cfg: WebPrivateCloudConfig | null): void {
  const ls = safeGetStorage("local");
  if (!cfg || !cfg.ws_url.trim()) {
    ls?.removeItem(KEY_PRIVATE_CLOUD);
    return;
  }
  writeJson(ls, KEY_PRIVATE_CLOUD, cfg);
}

// =============================================================================
// Non-Extractable IndexedDB AES-GCM-256 PIN Vault
// =============================================================================

let cachedVaultKeyPromise: Promise<CryptoKey | null> | null = null;

function getOrCreateVaultMasterKey(): Promise<CryptoKey | null> {
  if (cachedVaultKeyPromise) return cachedVaultKeyPromise;
  cachedVaultKeyPromise = (async () => {
    if (typeof crypto === "undefined" || !crypto.subtle) return null;

    // Prefer IndexedDB non-extractable CryptoKey so raw key bytes cannot be serialized out of JS
    if (typeof indexedDB !== "undefined") {
      try {
        const db = await new Promise<IDBDatabase>((resolve, reject) => {
          const req = indexedDB.open(IDB_DB_NAME, 1);
          req.onupgradeneeded = () => {
            if (!req.result.objectStoreNames.contains(IDB_STORE_NAME)) {
              req.result.createObjectStore(IDB_STORE_NAME);
            }
          };
          req.onsuccess = () => resolve(req.result);
          req.onerror = () => reject(req.error);
        });

        const existing = await new Promise<CryptoKey | undefined>((resolve) => {
          const tx = db.transaction(IDB_STORE_NAME, "readonly");
          const getReq = tx.objectStore(IDB_STORE_NAME).get(IDB_MASTER_KEY_ID);
          getReq.onsuccess = () => resolve(getReq.result as CryptoKey | undefined);
          getReq.onerror = () => resolve(undefined);
        });

        if (existing) {
          db.close();
          return existing;
        }

        const freshKey = await crypto.subtle.generateKey(
          { name: "AES-GCM", length: 256 },
          false,
          ["encrypt", "decrypt"]
        );
        await new Promise<void>((resolve) => {
          const tx = db.transaction(IDB_STORE_NAME, "readwrite");
          tx.objectStore(IDB_STORE_NAME).put(freshKey, IDB_MASTER_KEY_ID);
          tx.oncomplete = () => resolve();
          tx.onerror = () => resolve();
        });
        db.close();
        return freshKey;
      } catch {
        // Fall through to localStorage fallback key (e.g. Safari strict Private Browsing)
      }
    }

    try {
      const storage = safeGetStorage("session") ?? safeGetStorage("local");
      let b64 = storage?.getItem(KEY_FALLBACK_VAULT_KEY) ?? null;
      let raw: Uint8Array;
      if (b64) {
        const bin = atob(b64);
        raw = new Uint8Array(bin.length);
        for (let i = 0; i < bin.length; i++) raw[i] = bin.charCodeAt(i);
      } else {
        raw = crypto.getRandomValues(new Uint8Array(32));
        let bin = "";
        for (let i = 0; i < raw.length; i++) bin += String.fromCharCode(raw[i]);
        b64 = btoa(bin);
        storage?.setItem(KEY_FALLBACK_VAULT_KEY, b64);
      }
      return await crypto.subtle.importKey(
        "raw",
        raw.buffer.slice(raw.byteOffset, raw.byteOffset + raw.byteLength) as ArrayBuffer,
        { name: "AES-GCM" },
        false,
        ["encrypt", "decrypt"]
      );
    } catch {
      return null;
    }
  })();
  return cachedVaultKeyPromise;
}

async function sealBookmarkPin(pin: string): Promise<string | null> {
  const clean = pin.trim();
  if (!clean || getWebEphemeralLoginMode()) return null;
  const key = await getOrCreateVaultMasterKey();
  if (!key) return null;
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const pt = new TextEncoder().encode(clean);
  const ct = new Uint8Array(
    await crypto.subtle.encrypt(
      { name: "AES-GCM", iv },
      key,
      pt.buffer.slice(pt.byteOffset, pt.byteOffset + pt.byteLength) as ArrayBuffer
    )
  );
  const combined = new Uint8Array(12 + ct.byteLength);
  combined.set(iv, 0);
  combined.set(ct, 12);
  let bin = "";
  for (let i = 0; i < combined.length; i++) bin += String.fromCharCode(combined[i]);
  return `gcm1:${btoa(bin)}`;
}

async function openBookmarkPin(sealed: string | null | undefined): Promise<string | null> {
  if (!sealed || !sealed.startsWith("gcm1:")) return null;
  const key = await getOrCreateVaultMasterKey();
  if (!key) return null;
  try {
    const bin = atob(sealed.slice(5));
    if (bin.length <= 12) return null;
    const raw = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) raw[i] = bin.charCodeAt(i);
    const iv = raw.subarray(0, 12);
    const ct = raw.subarray(12);
    const plainBuf = await crypto.subtle.decrypt(
      { name: "AES-GCM", iv },
      key,
      ct.buffer.slice(ct.byteOffset, ct.byteOffset + ct.byteLength) as ArrayBuffer
    );
    return new TextDecoder().decode(plainBuf);
  } catch {
    return null;
  }
}

export async function loadWebBookmarks(): Promise<SavedHostBookmark[]> {
  const records =
    readJson<StoredBookmarkRecord[]>(safeGetStorage("local"), KEY_BOOKMARKS) ?? [];
  const out: SavedHostBookmark[] = [];
  for (const r of records) {
    const pin = await openBookmarkPin(r.encrypted_pin);
    out.push({
      host_id: r.host_id,
      host_name: r.host_name,
      addr: r.addr,
      security_pin: pin,
      ...(r.peer_code ? { peer_code: r.peer_code } : {}),
      ...(typeof r.updated_at_ms === "number" ? { updated_at_ms: r.updated_at_ms } : {}),
    });
  }
  return out;
}

export async function upsertWebBookmark(bookmark: SavedHostBookmark): Promise<void> {
  if (getWebEphemeralLoginMode()) return;
  const ls = safeGetStorage("local");
  const records = readJson<StoredBookmarkRecord[]>(ls, KEY_BOOKMARKS) ?? [];
  const encryptedPin = bookmark.security_pin
    ? await sealBookmarkPin(bookmark.security_pin)
    : null;
  const cleanPeerCode = bookmark.peer_code?.trim() || null;
  const idx = records.findIndex(
    (r) =>
      (bookmark.host_id && r.host_id === bookmark.host_id) ||
      (bookmark.addr && r.addr === bookmark.addr) ||
      (cleanPeerCode && r.peer_code === cleanPeerCode)
  );
  const existing = idx >= 0 ? records[idx] : undefined;
  const nextPeerCode = cleanPeerCode ?? existing?.peer_code ?? null;
  const nextRec: StoredBookmarkRecord = {
    host_id: bookmark.host_id || existing?.host_id || "",
    host_name: bookmark.host_name || existing?.host_name || bookmark.addr,
    addr: bookmark.addr || existing?.addr || "",
    encrypted_pin: encryptedPin ?? existing?.encrypted_pin ?? null,
    ...(nextPeerCode ? { peer_code: nextPeerCode } : {}),
    updated_at_ms: bookmark.updated_at_ms ?? Date.now(),
  };
  if (idx >= 0) {
    records.splice(idx, 1);
  }
  records.unshift(nextRec);
  writeJson(ls, KEY_BOOKMARKS, records.slice(0, 64));
}

export async function removeWebBookmark(
  hostId?: string | null,
  addr?: string | null
): Promise<SavedHostBookmark[]> {
  const ls = safeGetStorage("local");
  const records = readJson<StoredBookmarkRecord[]>(ls, KEY_BOOKMARKS) ?? [];
  const filtered = records.filter((r) => {
    if (hostId && r.host_id === hostId) return false;
    if (addr && r.addr === addr) return false;
    return true;
  });
  writeJson(ls, KEY_BOOKMARKS, filtered);
  return loadWebBookmarks();
}

// =============================================================================
// Settings Export / Import & One-Click Complete Local Data Wipe
// =============================================================================

export interface ExportedWebSettingsBundle {
  schema: "kuku-web-remote-settings-v1";
  exported_at: string;
  ui_prefs: WebUiPreferences;
  transport_mode?: WebTransportMode;
  self_hosted_relays: SelfHostedRelayNode[];
  bookmarks: Array<{
    host_id: string;
    host_name: string;
    addr: string;
    peer_code?: string | null;
    updated_at_ms?: number;
  }>;
  pinned_hosts: Record<string, string>;
  stage_prefs: unknown;
  screen_wall: unknown;
}

export function exportWebLocalSettingsJson(): string {
  const ls = safeGetStorage("local");
  const rawRecords = readJson<StoredBookmarkRecord[]>(ls, KEY_BOOKMARKS) ?? [];
  const bundle: ExportedWebSettingsBundle = {
    schema: "kuku-web-remote-settings-v1",
    exported_at: new Date().toISOString(),
    ui_prefs: loadWebUiPreferences(),
    transport_mode: getWebTransportMode(),
    self_hosted_relays: loadSelfHostedRelays().map((n) => ({
      id: n.id,
      name: n.name,
      ws_url: n.ws_url,
      server_pubkey_hex: n.server_pubkey_hex ?? null,
    })),
    bookmarks: rawRecords.map((r) => ({
      host_id: r.host_id,
      host_name: r.host_name,
      addr: r.addr,
      ...(r.peer_code ? { peer_code: r.peer_code } : {}),
      ...(typeof r.updated_at_ms === "number" ? { updated_at_ms: r.updated_at_ms } : {}),
    })),
    pinned_hosts: loadPinnedHostPubkeys(),
    stage_prefs: readJson<unknown>(ls, "kuku-remote-stage-shortcut-prefs-v1"),
    screen_wall: readJson<unknown>(ls, "kuku-remote-screen-wall-v2"),
  };
  return JSON.stringify(bundle, null, 2);
}

export function importWebLocalSettingsJson(rawJson: string): void {
  const parsed = JSON.parse(rawJson) as Partial<ExportedWebSettingsBundle>;
  if (parsed.schema !== "kuku-web-remote-settings-v1") {
    throw new Error("Invalid KuKu Web Remote settings backup JSON");
  }
  const ls = safeGetStorage("local");
  if (parsed.ui_prefs) {
    saveWebUiPreferences(parsed.ui_prefs);
  }
  if (parsed.transport_mode) {
    setWebTransportMode(parsed.transport_mode);
  }
  if (Array.isArray(parsed.self_hosted_relays)) {
    saveSelfHostedRelays(parsed.self_hosted_relays);
  }
  if (Array.isArray(parsed.bookmarks)) {
    const existing = readJson<StoredBookmarkRecord[]>(ls, KEY_BOOKMARKS) ?? [];
    for (const b of parsed.bookmarks) {
      if (
        b &&
        typeof b.addr === "string" &&
        !existing.some((e) => e.host_id === b.host_id || e.addr === b.addr)
      ) {
        existing.push({
          host_id: String(b.host_id ?? ""),
          host_name: String(b.host_name ?? b.addr),
          addr: b.addr,
          encrypted_pin: null,
          ...(typeof b.peer_code === "string" && b.peer_code.trim()
            ? { peer_code: b.peer_code.trim() }
            : {}),
          ...(typeof b.updated_at_ms === "number" ? { updated_at_ms: b.updated_at_ms } : {}),
        });
      }
    }
    writeJson(ls, KEY_BOOKMARKS, existing.slice(0, 64));
  }
  if (parsed.pinned_hosts && typeof parsed.pinned_hosts === "object") {
    const cur = loadPinnedHostPubkeys();
    writeJson(ls, KEY_PINNED_HOSTS, { ...cur, ...parsed.pinned_hosts });
  }
  if (parsed.stage_prefs) {
    writeJson(ls, "kuku-remote-stage-shortcut-prefs-v1", parsed.stage_prefs);
  }
  if (parsed.screen_wall) {
    writeJson(ls, "kuku-remote-screen-wall-v2", parsed.screen_wall);
  }
}

export async function wipeAllWebLocalData(): Promise<void> {
  const ls = safeGetStorage("local");
  const ss = safeGetStorage("session");

  if (ls) {
    const toRemove: string[] = [];
    for (let i = 0; i < ls.length; i++) {
      const k = ls.key(i);
      if (k && (k.startsWith(WEB_KEY_PREFIX) || k.startsWith("kuku-remote-") || k.startsWith("kuku."))) {
        toRemove.push(k);
      }
    }
    for (const k of toRemove) ls.removeItem(k);
  }
  if (ss) {
    ss.clear();
  }
  cachedVaultKeyPromise = null;
  if (typeof indexedDB !== "undefined") {
    await new Promise<void>((resolve) => {
      try {
        const req = indexedDB.deleteDatabase(IDB_DB_NAME);
        req.onsuccess = () => resolve();
        req.onerror = () => resolve();
        req.onblocked = () => resolve();
      } catch {
        resolve();
      }
    });
  }
}
