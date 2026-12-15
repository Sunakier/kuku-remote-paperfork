export type TranslateFn = (
  key: string,
  params?: Record<string, string | number>
) => string;

function extractCooldownSeconds(raw: string): number | null {
  const m =
    /(?:retry_after_s=|locked_s=|in\s+|after\s+|\u8bf7\s*)(\d{1,4})\s*(?:s|sec|seconds|\u79d2)?/i.exec(
      raw
    ) ?? /\b(\d{1,4})\s*(?:s|sec|seconds|\u79d2)\b/i.exec(raw);
  if (!m) return null;
  const n = Number(m[1]);
  return Number.isFinite(n) && n > 0 ? n : null;
}

export interface HostKeyChangedInfo {
  hostId: string;
  oldFp: string;
  newFp: string;
}

/**
 * Parses the machine-readable TOFU key-change marker emitted by `kuku-remote` core
 * (`[HOST_KEY_CHANGED host=<id> old=<fp> new=<fp>]`) so the UI can offer an explicit re-trust action.
 */
export function parseHostKeyChangedError(err: unknown): HostKeyChangedInfo | null {
  const m = /\[HOST_KEY_CHANGED host=(\S+) old=([0-9A-Z-]+) new=([0-9A-Z-]+)\]/.exec(
    String(err ?? "")
  );
  if (!m) return null;
  return { hostId: m[1], oldFp: m[2], newFp: m[3] };
}

export function isPermissionDeniedError(err: unknown): boolean {
  const raw = String(err ?? "");
  return /PERMISSION_DENIED|permission denied|access is denied|operation not permitted|os error 13|os error 5|\u62d2\u7edd\u8bbf\u95ee|\u6743\u9650\u4e0d\u8db3/i.test(
    raw
  );
}

export function localizeRemoteError(err: unknown, t: TranslateFn): string {
  const raw = (err instanceof Error ? err.message : String(err ?? ""))
    .replace(/^Error:\s*/i, "")
    .trim();
  if (!raw) return t("errors.genericOperationFailed");

  // 1. Authentication, Cooldown & Manual Approval
  if (/AUTH_COOLDOWN|rate_limited|auth_brute_force_locked/i.test(raw)) {
    const secs = extractCooldownSeconds(raw);
    return secs != null ? t("errors.authCooldown", { sec: secs }) : t("errors.authCooldownNoSec");
  }
  if (
    /HOST_UNCONFIGURED_SECURITY|remote_control_disabled|auth_remote_control_disabled/i.test(raw)
  ) {
    return t("errors.hostUnconfiguredSecurity");
  }
  if (
    /MANUAL_APPROVAL_TIMEOUT|manual_approval_timeout|auth_manual_timeout/i.test(raw) ||
    (/manual_rejected|MANUAL_APPROVAL_REJECTED/i.test(raw) &&
      /timeout|\u8d85\u65f6/i.test(raw))
  ) {
    return t("errors.manualApprovalTimeout");
  }
  if (/MANUAL_APPROVAL_REJECTED|manual_rejected|auth_manual_rejected/i.test(raw)) {
    return t("errors.manualApprovalRejected");
  }
  if (/PIN_OR_TOKEN_REQUIRED|pin_or_token_required/i.test(raw)) {
    return t("errors.pinOrTokenRequired");
  }
  if (/INVALID_PIN_OR_TOKEN|invalid_pin_or_token|\bunauthorized\b/i.test(raw)) {
    return t("errors.invalidPinOrToken");
  }
  const keyChanged = parseHostKeyChangedError(raw);
  if (keyChanged) {
    return t("errors.hostKeyChanged", { oldFp: keyChanged.oldFp, newFp: keyChanged.newFp });
  }
  if (
    /E2EE_REQUIRED|e2ee_required|rejected unencrypted plaintext frame|plaintext frame rejected|HOST_IDENTITY_MISMATCH|host_identity_mismatch|invalid_controller_signature|INVALID_CONTROLLER_SIGNATURE/i.test(
      raw
    )
  ) {
    return t("errors.e2eeOrIdentityMismatch");
  }

  // 2. Host Shield, Routing & Session Lifecycle
  if (/AGENT_SHIELD_PAUSED|agent_shield_paused/i.test(raw)) {
    return t("errors.agentShieldPaused");
  }
  if (/lan_only_mode|Host is in LAN-Only Mode/i.test(raw)) {
    return t("errors.hostLanOnlyRejected");
  }
  if (/target_hosting_disabled|TARGET_HOSTING_DISABLED/i.test(raw)) {
    return t("kuku.targetHostingDisabledToast");
  }
  if (/kicked_by_host_user|KICKED_BY_HOST_USER/i.test(raw)) {
    return t("kuku.kickedByHostToast");
  }
  if (
    /target_offline_signaling|TARGET_OFFLINE_SIGNALING|not currently connected to signaling gateway/i.test(
      raw
    )
  ) {
    return t("kuku.targetOfflineSignalingToast");
  }
  if (/self_connection_forbidden|SELF_CONNECTION_FORBIDDEN/i.test(raw)) {
    return t("kuku.selfConnectionForbiddenToast");
  }
  if (/cross_account_forbidden|CROSS_ACCOUNT_FORBIDDEN|cross-account control is disabled/i.test(raw)) {
    return t("kuku.crossAccountForbiddenToast");
  }
  if (/RELAY_QUOTA_EXCEEDED|relay_quota_exceeded|BPU_INSUFFICIENT/i.test(raw)) {
    return t("errors.relayQuotaExceeded");
  }
  if (
    /PEER_CONNECT_LOGIN_OR_RELAY_REQUIRED|Private WSS relay URL is not configured/i.test(
      raw
    )
  ) {
    return t("errors.peerConnectLoginOrRelayRequired");
  }
  if (/PEER_CODE_NOT_FOUND/i.test(raw)) {
    return t("errors.peerCodeNotFound");
  }
  if (/PEER_ID_REQUIRED/i.test(raw)) {
    return t("errors.peerIdRequired");
  }

  // 3. Terminal & MCP Capabilities
  if (raw.includes("PERM_TERMINAL_DISABLED")) {
    return t("terminal.errTerminalDisabled");
  }
  if (raw.includes("PERM_MCP_DISABLED")) {
    return t("errors.mcpDisabled");
  }
  if (raw.includes("PERM_PRIVILEGED_PORT_BLOCKED")) {
    return t("errors.privilegedPortBlocked");
  }
  if (raw.includes("HOST_USER_NOT_LOGGED_IN")) {
    return t("terminal.errHostUserNotLoggedIn");
  }
  if (raw.includes("HOST_SCREEN_LOCKED")) {
    return t("terminal.errHostScreenLocked");
  }
  if (raw.includes("TERM_VERIFY_RATE_LIMITED")) {
    return t("terminal.errVerifyRateLimited");
  }
  if (raw.includes("TERM_VERIFY_FAILED")) {
    return t("terminal.errVerifyFailed");
  }
  if (raw.includes("PLATFORM_CAP_UNSUPPORTED") || raw.includes("CAPABILITY_UNSUPPORTED")) {
    return t("terminal.errPlatformUnsupported");
  }
  if (raw.includes("SESSION_TERMINAL_LIMIT")) {
    return t("terminal.errSessionLimit");
  }

  // 4. Virtual Display & Resolution Errors
  if (raw.includes("VIRTUAL_DISPLAY_LIMIT_REACHED")) {
    return t("stage.errVirtualDisplayLimit");
  }
  if (raw.includes("VIRTUAL_DISPLAY_AUTO_FETCH_FAILED")) {
    return t("stage.errVirtualDisplayAutoFetchFailed");
  }
  if (raw.includes("VIRTUAL_DISPLAY_AUTO_INSTALL_FAILED")) {
    return t("stage.errVirtualDisplayAutoInstallFailed");
  }
  if (
    raw.includes("VIRTUAL_DISPLAY_IDD_MISSING") ||
    raw.includes("VIRTUAL_DISPLAY_DRIVER_MISSING")
  ) {
    return t("stage.errVirtualDisplayIddMissing");
  }
  if (
    raw.includes("VIRTUAL_DISPLAY_UNSUPPORTED") ||
    raw.includes("VIRTUAL_DISPLAY_DESKTOP_ONLY") ||
    raw.includes("VIRTUAL_DISPLAY_OS_UNSUPPORTED") ||
    raw.includes("VIRTUAL_DISPLAY_NO_FREE_OUTPUT") ||
    raw.includes("VIRTUAL_DISPLAY_XRANDR_MISSING") ||
    raw.includes("VIRTUAL_DISPLAY_X11_UNAVAILABLE")
  ) {
    return t("stage.errVirtualDisplayUnsupported");
  }
  if (raw.includes("VIRTUAL_DISPLAY_PHYSICAL_PROTECTED")) {
    return t("stage.errVirtualDisplayPhysicalProtected");
  }
  if (raw.includes("VIRTUAL_DISPLAY_NOT_FOUND")) {
    return t("stage.errVirtualDisplayNotFound");
  }
  if (
    raw.includes("VIRTUAL_DISPLAY_CREATE_FAILED") ||
    raw.includes("VIRTUAL_DISPLAY_REMOVE_FAILED") ||
    raw.includes("VIRTUAL_DISPLAY_ENABLE_FAILED") ||
    /^(?:create_virtual_display_failed|remove_virtual_display_failed)(?::\s*(?:[A-Za-z0-9]+(?:_[A-Za-z0-9]+)+)?)?$/i.test(
      raw
    )
  ) {
    return t("stage.errVirtualDisplayFailed");
  }
  if (raw.includes("HIDPI_UNSUPPORTED_RDP")) {
    return t("stage.errHiDpiUnsupportedRdp");
  }
  if (
    raw.includes("HIDPI_UNSUPPORTED") ||
    raw.includes("HIDPI_MODE_UNSUPPORTED") ||
    raw.includes("DISPLAY_HIDPI_UNSUPPORTED")
  ) {
    return t("stage.errHiDpiUnsupported");
  }
  if (raw.includes("HIDPI_MODE_UNAVAILABLE")) {
    return t("stage.errHiDpiModeUnavailable");
  }
  if (raw.includes("DISPLAY_SCALE_UNSUPPORTED")) {
    return t("stage.errSystemScaleUnsupported");
  }
  if (raw.includes("DISPLAY_SCALE_UNAVAILABLE")) {
    return t("stage.errSystemScaleUnavailable");
  }
  if (raw.includes("COMBINED_DESKTOP_FIXED_TOPOLOGY")) {
    return t("stage.errCombinedDesktopFixedTopology");
  }
  if (/set_display_resolution_failed|display_modes_failed/i.test(raw)) {
    return t("errors.displayResolutionFailed");
  }
  if (/wol_bios_confirm_required/i.test(raw)) {
    return t("errors.wolBiosConfirmRequired");
  }
  if (/wol_verification_required/i.test(raw)) {
    return t("errors.wolVerificationRequired");
  }
  if (/wol_mac_required/i.test(raw)) {
    return t("errors.wolMacRequired");
  }
  if (/wol_not_configured|wol_disabled_on_host|wake-on-lan has not been configured/i.test(raw)) {
    return t("errors.wolNotConfigured");
  }
  if (/wol_unsupported_os/i.test(raw)) {
    return t("errors.wolUnsupportedOs");
  }

  // 5. File Transfer & Transport Errors
  if (/path traversal|PATH_TRAVERSAL_FORBIDDEN/i.test(raw)) {
    return t("errors.pathTraversalForbidden");
  }
  if (/exceeds 16 GiB safety limit|FILE_TOO_LARGE/i.test(raw)) {
    return t("errors.fileTooLarge");
  }
  if (isPermissionDeniedError(raw)) {
    return t("errors.permissionDenied");
  }
  if (/BROWSER_WSS_REQUIRED/i.test(raw)) {
    return t("webLocal.browserWssRequired");
  }
  if (/HOST_KEY_CHANGED/i.test(raw)) {
    return t("webLocal.hostKeyChanged");
  }
  if (
    /remote RPC timed out|REMOTE_RPC_TIMED_OUT|pre-auth WS upgrade timeout|waiting for remote host relay handshake timed out|remote host did not respond to E2EE handshake|relay_host_join_timeout|KRP handshake timed out|E2EE handshake timed out/i.test(
      raw
    )
  ) {
    return t("errors.rpcTimedOut");
  }
  if (/remote connection closed while awaiting RPC/i.test(raw)) {
    return t("errors.rpcConnectionClosed");
  }
  if (
    /^(?:disconnected|remote peer disconnected|remote connection closed|relay_session_expired)$/i.test(
      raw
    )
  ) {
    return t("errors.peerDisconnected");
  }

  // 6. Never leak bare snake_case / UPPER_SNAKE_CASE error codes to end users
  const stripped = raw.replace(/^[A-Za-z0-9]+(?:_[A-Za-z0-9]+)+:\s*/, "").trim();
  if (/^[A-Za-z0-9]+(?:_[A-Za-z0-9]+)+$/.test(stripped)) {
    return t("errors.genericOperationFailed");
  }
  return stripped || t("errors.genericOperationFailed");
}
