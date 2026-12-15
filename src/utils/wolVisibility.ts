import type { MeshNodeSummary } from "../types/remote.ts";
import {
  isBrowserMarker,
  isHandheldMarker,
  type DeviceMarker,
} from "./deviceMarker.ts";

/**
 * Returns `true` only when the controlled host explicitly completed WoL setup, verified
 * readiness, and published `wol_enabled: true` alongside at least one hardware MAC.
 */
export function isNodeWolConfigured(
  node?: Pick<MeshNodeSummary, "wol_enabled" | "wol_macs"> | null
): boolean {
  return Boolean(node?.wol_enabled && (node.wol_macs?.length ?? 0) > 0);
}

/**
 * Single source of truth for whether a Wake-on-LAN / wake button may be rendered for an offline
 * cloud node. Devices without host-side WoL enabled (and without an active client-side Power
 * Webhook) remain hidden by default.
 */
export function canShowWakeButtonForCloudNode(
  node: Pick<MeshNodeSummary, "online" | "node_kind" | "wol_enabled" | "wol_macs">,
  marker: DeviceMarker,
  opts?: { hasActiveWebhook?: boolean }
): boolean {
  if (node.online) return false;
  if (node.node_kind === "kuku_vm_instance") return false;
  if (isHandheldMarker(marker) || isBrowserMarker(marker)) return false;
  return isNodeWolConfigured(node) || Boolean(opts?.hasActiveWebhook);
}
