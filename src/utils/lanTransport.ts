import type {
  ActiveControllerSessionView,
  ConnectedHostView,
  DirectCipherMode,
  TransportPathKind,
} from "../types/remote";

export type TranslateFn = (key: string, params?: Record<string, string | number>) => string;

/**
 * Canonical 3-tier transport classification (`docs/08` §5.1):
 * - `"lan"`   : Direct local LAN (`192.168.x.x` / `10.x.x.x` / `172.16..31.x.x` / `.local` / LAN IPv6)
 * - `"p2p"`   : Cross-network direct peer-to-peer (`udp://` NAT hole-punch, public IPv6/IPv4, SD-WAN)
 * - `"relay"` : Encrypted relay (`official_relay` or `self_hosted_relay`)
 */
export type TransportTier = "lan" | "p2p" | "relay";

function isPrivateIpv4Host(host: string): boolean {
  if (
    host.startsWith("198.18.") ||
    host.startsWith("198.19.") ||
    host.startsWith("172.19.")
  ) {
    return false;
  }
  const m100 = /^100\.(\d{1,3})\./.exec(host);
  if (m100) {
    const second100 = Number(m100[1]);
    if (second100 >= 64 && second100 <= 127) {
      return false;
    }
  }
  if (
    host.startsWith("127.") ||
    host.startsWith("10.") ||
    host.startsWith("192.168.") ||
    host.startsWith("169.254.")
  ) {
    return true;
  }
  const m172 = /^172\.(\d{1,3})\./.exec(host);
  if (m172) {
    const second = Number(m172[1]);
    return second >= 16 && second <= 31 && second !== 19;
  }
  return false;
}

/**
 * Returns true when `rawAddr` is a direct local LAN endpoint (RFC1918 private IPv4 excluding
 * Clash/Sing-box TUN `172.19.0.0/16`, loopback, link-local `169.254.x.x` / `fe80::/10`, or `.local`
 * mDNS, including `udp://192.168.x.x:port` and direct `ws://192.168.x.x:port`). Relay URLs
 * (`/v1/relay`, `/v1/self-relay`), Fake-IP pools (`198.18.0.0/15`), CGNAT (`100.64.0.0/10`), and
 * arbitrary `fc00::/7` / `fd00::/8` ULA prefixes return false unless verified via `host.is_lan === true`.
 */
export function isLanEndpointAddr(rawAddr: string | undefined | null): boolean {
  if (!rawAddr) return false;
  const trimmed = rawAddr.trim().toLowerCase();
  if (!trimmed) return false;
  if (
    trimmed === "relay" ||
    trimmed === "cloud-relay" ||
    trimmed === "self-hosted-relay" ||
    trimmed.startsWith("relay://") ||
    trimmed.includes("/v1/relay") ||
    trimmed.includes("/v1/self-relay") ||
    trimmed.includes("kukuvm.com")
  ) {
    return false;
  }
  const withoutScheme = trimmed
    .replace(/^udp:\/\//, "")
    .replace(/^tcp:\/\//, "")
    .replace(/^wss?:\/\//, "")
    .replace(/^https?:\/\//, "");
  const authority = (withoutScheme.split(/[/?]/)[0] ?? "").trim();
  if (!authority) return false;

  let host = authority;
  if (host.startsWith("[")) {
    const end = host.indexOf("]");
    if (end > 1) {
      host = host.slice(1, end);
    }
  } else {
    const lastColon = host.lastIndexOf(":");
    if (lastColon > 0 && host.indexOf(":") === lastColon) {
      host = host.slice(0, lastColon);
    }
  }
  const zoneIdx = host.indexOf("%");
  if (zoneIdx > 0) {
    host = host.slice(0, zoneIdx);
  }
  if (host.startsWith("::ffff:")) {
    const mappedV4 = host.slice("::ffff:".length);
    if (/^\d+\.\d+\.\d+\.\d+$/.test(mappedV4)) {
      return isPrivateIpv4Host(mappedV4);
    }
  }

  if (
    host === "localhost" ||
    host === "::1" ||
    host.endsWith(".local") ||
    host.startsWith("fe80:")
  ) {
    return true;
  }
  if (isPrivateIpv4Host(host)) {
    return true;
  }
  return false;
}

/**
 * Checks whether a direct session is on the same subnet or a routed LAN. The native
 * `host.is_lan` verdict (true for both LAN types, false for other connections) is
 * authoritative; `isLanEndpointAddr(host.addr)` is only used as a fallback when `host.is_lan == null`.
 */
export function isHostOnLan(
  host:
    | Pick<ConnectedHostView, "addr" | "transport_kind" | "is_lan">
    | { addr?: string | null; transport_kind?: TransportPathKind | null; is_lan?: boolean | null }
    | null
    | undefined
): boolean {
  if (!host || host.transport_kind !== "direct_p2p") {
    return false;
  }
  if (typeof host.is_lan === "boolean") {
    return host.is_lan;
  }
  return isLanEndpointAddr(host.addr);
}

/**
 * Returns true strictly when `host` is connected via cross-network direct P2P (`direct_p2p` and NOT local LAN).
 */
export function isHostDirectWanP2p(
  host:
    | Pick<ConnectedHostView, "addr" | "transport_kind" | "is_lan">
    | { addr?: string | null; transport_kind?: TransportPathKind | null; is_lan?: boolean | null }
    | null
    | undefined
): boolean {
  return Boolean(host && host.transport_kind === "direct_p2p" && !isHostOnLan(host));
}

/**
 * Classifies a connected host session into one of the three distinct transport tiers:
 * `"lan"` (LAN direct), `"p2p"` (WAN P2P direct), or `"relay"` (Official / Self-Hosted relay).
 */
export function resolveHostTransportTier(
  host:
    | Pick<ConnectedHostView, "addr" | "transport_kind" | "is_lan">
    | { addr?: string | null; transport_kind?: TransportPathKind | null; is_lan?: boolean | null }
    | null
    | undefined
): TransportTier {
  if (!host) return "relay";
  if (host.transport_kind === "direct_p2p") {
    return isHostOnLan(host) ? "lan" : "p2p";
  }
  return "relay";
}

/**
 * Normalizes a direct peer address for human-readable display (`"udp://192.168.1.6:17582"` -> `"192.168.1.6:17582"`).
 * Returns `""` for relay endpoints (`relay://...`, `/v1/relay`, `/v1/self-relay`).
 */
export function formatCleanPeerAddr(rawAddr: string | undefined | null): string {
  if (!rawAddr) return "";
  const trimmed = rawAddr.trim();
  if (!trimmed) return "";
  const lower = trimmed.toLowerCase();
  if (
    lower === "relay" ||
    lower === "cloud-relay" ||
    lower === "self-hosted-relay" ||
    lower.startsWith("relay://") ||
    lower.includes("/v1/relay") ||
    lower.includes("/v1/self-relay")
  ) {
    return "";
  }
  const withoutScheme = trimmed
    .replace(/^udp:\/\//i, "")
    .replace(/^tcp:\/\//i, "")
    .replace(/^wss?:\/\//i, "")
    .replace(/^https?:\/\//i, "");
  return (withoutScheme.split(/[/?]/)[0] ?? "").trim();
}

/**
 * Resolves a consistent 3-tier transport chip summary (`lan` green / `p2p` sky-blue / `relay` amber)
 * for device cards, sidebars, workbenches, terminal headers, and file-transfer selectors.
 */
export function resolveHostTransportSummary(
  t: TranslateFn,
  host: {
    addr?: string | null;
    transport_kind?: TransportPathKind | null;
    is_lan?: boolean | null;
    rtt_ms?: number | null;
  },
  options?: { compact?: boolean; includeRtt?: boolean }
): {
  tier: TransportTier;
  tone: "lan" | "p2p" | "relay";
  label: string;
  shortLabel: string;
  peerAddr: string;
} {
  const tier = resolveHostTransportTier(host);
  const compact = Boolean(options?.compact);
  const rttMs = typeof host.rtt_ms === "number" && host.rtt_ms > 0 ? Math.max(1, Math.round(host.rtt_ms)) : 0;
  const rttSuffix = options?.includeRtt && rttMs > 0 ? ` · ${rttMs}ms` : "";

  if (tier === "lan") {
    const shortLabel = t("hosts.badgeLanShort");
    const base = compact ? shortLabel : t("hosts.pathLanDirect");
    return {
      tier: "lan",
      tone: "lan",
      label: `${base}${rttSuffix}`,
      shortLabel,
      peerAddr: formatCleanPeerAddr(host.addr),
    };
  }
  if (tier === "p2p") {
    const shortLabel = t("hosts.badgeP2pShort");
    const base = compact ? shortLabel : t("hosts.pathDirectP2p");
    return {
      tier: "p2p",
      tone: "p2p",
      label: `${base}${rttSuffix}`,
      shortLabel,
      peerAddr: formatCleanPeerAddr(host.addr),
    };
  }
  const isSelfRelay = host.transport_kind === "self_hosted_relay";
  const shortLabel = isSelfRelay ? t("hosts.badgeSelfRelayShort") : t("hosts.badgeRelayShort");
  const base = compact
    ? shortLabel
    : isSelfRelay
    ? t("hosts.pathSelfHosted")
    : t("hosts.pathOfficialRelay");
  return {
    tier: "relay",
    tone: "relay",
    label: `${base}${rttSuffix}`,
    shortLabel,
    peerAddr: "",
  };
}

/**
 * Classifies an incoming controller session on the controlled host side (`HostGuardBanner`,
 * `NowDeviceControllingListView`, `SettingsCenterView`) into `LAN` / `P2P` / `Relay`.
 */
export function resolveIncomingControllerTransport(
  t: TranslateFn,
  ctrl: Pick<ActiveControllerSessionView, "is_relay" | "is_lan" | "peer_addr">
): {
  tier: TransportTier;
  tone: "lan" | "p2p" | "relay";
  label: string;
} {
  if (ctrl.is_relay) {
    return {
      tier: "relay",
      tone: "relay",
      label: t("hosts.badgeRelayShort"),
    };
  }
  const onLan =
    typeof ctrl.is_lan === "boolean" ? ctrl.is_lan : isLanEndpointAddr(ctrl.peer_addr);
  if (onLan) {
    return {
      tier: "lan",
      tone: "lan",
      label: t("hosts.badgeLanShort"),
    };
  }
  return {
    tier: "p2p",
    tone: "p2p",
    label: t("hosts.badgeP2pShort"),
  };
}

// Native clients report the socket's network scope. Web and older clients
// omit the field and keep their existing address-based display.
function directNetworkLabel(
  t: TranslateFn,
  host: Pick<ConnectedHostView, "transport_kind" | "direct_network">
): string | undefined {
  if (host.transport_kind !== "direct_p2p") return;
  switch (host.direct_network) {
    case "lan": return t("stage.badgeSameSubnetDirect");
    case "routed_lan": return t("stage.badgeRoutedLanDirect");
    case "wan": return t("stage.badgeWanDirect");
    case "other": return t("stage.badgeOffLanDirect");
    case null: return t("stage.badgeUnknownDirect");
  }
}

function formatEncryptionSuffix(
  t: TranslateFn,
  tier: TransportTier,
  mode?: DirectCipherMode | null
): { short: string; tooltip: string } | null {
  // Relay sessions are unconditionally locked to Full E2EE regardless of any field value.
  const effective: DirectCipherMode | null = tier === "relay" ? "full" : (mode ?? null);
  if (!effective) return null;
  switch (effective) {
    case "weak":
      return {
        short: t("stage.encWeakShort"),
        tooltip: t("stage.encWeakTooltip"),
      };
    case "none":
      return {
        short: t("stage.encNoneShort"),
        tooltip: t("stage.encNoneTooltip"),
      };
    case "full":
      return {
        short: t("stage.encFullShort"),
        tooltip:
          tier === "relay"
            ? t("stage.encFullRelayForcedTooltip")
            : t("stage.encFullTooltip"),
      };
  }
}

export function formatHostEncryptionShortLabel(
  t: TranslateFn,
  host: Pick<ConnectedHostView, "addr" | "transport_kind" | "is_lan" | "direct_network" | "effective_encryption_mode">
): string | null {
  const tier = resolveHostTransportTier(host);
  return formatEncryptionSuffix(t, tier, host.effective_encryption_mode)?.short ?? null;
}

export function resolveStageTransportBadge(
  t: TranslateFn,
  host: Pick<
    ConnectedHostView,
    | "addr"
    | "host_name"
    | "transport_kind"
    | "is_lan"
    | "direct_network"
    | "effective_encryption_mode"
  >,
  udpFastActive: boolean
): { label: string; tooltip: string; tone: "lan" | "p2p" | "udp" | "relay" } {
  const cleanAddr = formatCleanPeerAddr(host.addr) || host.addr || host.host_name;
  const tier = resolveHostTransportTier(host);
  const enc = formatEncryptionSuffix(t, tier, host.effective_encryption_mode);
  const withEnc = (base: {
    label: string;
    tooltip: string;
    tone: "lan" | "p2p" | "udp" | "relay";
  }) =>
    enc
      ? {
          label: `${base.label} · ${enc.short}`,
          tooltip: `${base.tooltip} · ${enc.tooltip}`,
          tone: base.tone,
        }
      : base;

  const path = directNetworkLabel(t, host);
  if (path) {
    return withEnc({
      label: udpFastActive ? `${path} · UDP` : path,
      tooltip: udpFastActive
        ? t("stage.transportTooltipDirectUdp", { path, addr: cleanAddr })
        : t("stage.transportTooltipDirect", { path, addr: cleanAddr }),
      tone: tier,
    });
  }

  if (tier === "lan") {
    return withEnc({
      label: udpFastActive ? t("stage.badgeLanUdp") : t("stage.badgeLanDirect"),
      tooltip: udpFastActive
        ? t("stage.transportTooltipLanUdp", { addr: cleanAddr })
        : t("stage.transportTooltipLan", { addr: cleanAddr }),
      tone: "lan",
    });
  }

  if (tier === "p2p") {
    return withEnc({
      label: udpFastActive ? t("stage.badgeP2pUdp") : t("stage.badgeP2pDirect"),
      tooltip: udpFastActive
        ? t("stage.transportTooltipUdp", { addr: cleanAddr })
        : t("stage.transportTooltipP2p", { addr: cleanAddr }),
      tone: "p2p",
    });
  }

  const isSelfRelay = host.transport_kind === "self_hosted_relay";
  if (isSelfRelay) {
    return withEnc({
      label: udpFastActive ? t("stage.badgeSelfRelayUdp") : t("stage.badgeSelfRelay"),
      tooltip: udpFastActive
        ? t("stage.transportTooltipSelfRelayUdp")
        : t("stage.transportTooltipSelfRelay"),
      tone: "relay",
    });
  }

  if (udpFastActive) {
    return withEnc({
      label: t("stage.badgeRelayUdp"),
      tooltip: t("stage.transportTooltipRelayUdp"),
      tone: "relay",
    });
  }
  return withEnc({
    label: t("stage.badgeRelay"),
    tooltip: t("stage.transportTooltipOfficialRelay"),
    tone: "relay",
  });
}

export function formatStageConnectionMode(
  t: TranslateFn,
  host: Pick<ConnectedHostView, "addr" | "transport_kind" | "is_lan" | "direct_network">,
  udpFastActive: boolean
): string {
  const path = directNetworkLabel(t, host);
  if (path) return udpFastActive ? t("kuku.signalDualChannelDirectUdp", { path }) : path;
  const tier = resolveHostTransportTier(host);
  if (tier === "lan") {
    return udpFastActive ? t("kuku.signalDualChannelLanUdp") : t("stage.transportLanDirect");
  }
  if (tier === "p2p") {
    return udpFastActive ? t("kuku.signalDualChannelP2pUdp") : t("stage.transportDirect");
  }
  if (host.transport_kind === "self_hosted_relay") {
    return udpFastActive
      ? t("kuku.signalDualChannelSelfRelayUdp")
      : t("kuku.signalDualChannelSelfRelay");
  }
  if (udpFastActive) {
    return t("kuku.signalDualChannelRelayUdp");
  }
  return t("kuku.signalDualChannelRelay");
}
