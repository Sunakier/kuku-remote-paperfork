interface NodeTestApi {
  describe(name: string, fn: () => void | Promise<void>): Promise<void>;
  it(name: string, fn: () => void | Promise<void>): Promise<void>;
}

interface NodeAssertStrict {
  equal<T>(actual: T, expected: T, message?: string): void;
}

const NODE_TEST_SPEC: string = "node:test";
const NODE_ASSERT_SPEC: string = "node:assert/strict";

const { describe, it }: NodeTestApi = (await import(NODE_TEST_SPEC)) as NodeTestApi;
const assert: NodeAssertStrict = (
  (await import(NODE_ASSERT_SPEC)) as { default: NodeAssertStrict }
).default;

import { localizeRemoteError } from "./errorLocalizer.ts";

const mockT = (key: string, params?: Record<string, string | number>): string =>
  params ? `${key}:${JSON.stringify(params)}` : key;

describe("errorLocalizer HiDPI & display topology codes", () => {
  it("maps HIDPI_UNSUPPORTED_RDP ahead of generic HIDPI_UNSUPPORTED", () => {
    assert.equal(
      localizeRemoteError(
        "HIDPI_UNSUPPORTED_RDP: dynamic DPI scaling is blocked inside an active RDP session",
        mockT
      ),
      "stage.errHiDpiUnsupportedRdp"
    );
  });

  it("maps HIDPI_UNSUPPORTED and HIDPI_MODE_UNSUPPORTED to stage.errHiDpiUnsupported", () => {
    assert.equal(
      localizeRemoteError(
        "HIDPI_UNSUPPORTED: display has no native 2x HiDPI mode",
        mockT
      ),
      "stage.errHiDpiUnsupported"
    );
    assert.equal(
      localizeRemoteError("HIDPI_MODE_UNSUPPORTED: no 2x mode", mockT),
      "stage.errHiDpiUnsupported"
    );
  });

  it("maps HIDPI_MODE_UNAVAILABLE and COMBINED_DESKTOP_FIXED_TOPOLOGY cleanly", () => {
    assert.equal(
      localizeRemoteError(
        "HIDPI_MODE_UNAVAILABLE: HiDPI mode unavailable at 1920x1080",
        mockT
      ),
      "stage.errHiDpiModeUnavailable"
    );
    assert.equal(
      localizeRemoteError(
        "COMBINED_DESKTOP_FIXED_TOPOLOGY: display resolution cannot be changed on combined All Displays view",
        mockT
      ),
      "stage.errCombinedDesktopFixedTopology"
    );
    assert.equal(
      localizeRemoteError(
        "DISPLAY_SCALE_UNSUPPORTED: display does not support OS scaling",
        mockT
      ),
      "stage.errSystemScaleUnsupported"
    );
    assert.equal(
      localizeRemoteError(
        "DISPLAY_SCALE_UNAVAILABLE: requested OS scale unavailable",
        mockT
      ),
      "stage.errSystemScaleUnavailable"
    );
  });
});

describe("errorLocalizer E2EE & relay/KRP handshake timeouts", () => {
  it("maps relay host join & handshake timeouts to errors.rpcTimedOut", () => {
    assert.equal(
      localizeRemoteError(
        "REMOTE_RPC_TIMED_OUT: waiting for remote host relay handshake timed out",
        mockT
      ),
      "errors.rpcTimedOut"
    );
    assert.equal(
      localizeRemoteError("remote host did not respond to E2EE handshake", mockT),
      "errors.rpcTimedOut"
    );
    assert.equal(
      localizeRemoteError("relay_host_join_timeout", mockT),
      "errors.rpcTimedOut"
    );
    assert.equal(
      localizeRemoteError("KRP handshake timed out", mockT),
      "errors.rpcTimedOut"
    );
  });

  it("maps legacy E2EE handshake timed out (without E2EE_REQUIRED prefix) to errors.rpcTimedOut", () => {
    assert.equal(
      localizeRemoteError(
        "E2EE handshake timed out (plaintext KRP fallback is strictly forbidden)",
        mockT
      ),
      "errors.rpcTimedOut"
    );
  });

  it("keeps E2EE_REQUIRED and unencrypted plaintext frame rejections mapped to errors.e2eeOrIdentityMismatch", () => {
    assert.equal(
      localizeRemoteError(
        "E2EE_REQUIRED: rejected unencrypted plaintext frame during E2EE handshake",
        mockT
      ),
      "errors.e2eeOrIdentityMismatch"
    );
    assert.equal(
      localizeRemoteError("rejected unencrypted plaintext frame", mockT),
      "errors.e2eeOrIdentityMismatch"
    );
  });
});

describe("errorLocalizer RPC connection closed & virtual display failure details", () => {
  it("maps 'remote connection closed while awaiting RPC' to errors.rpcConnectionClosed ahead of peerDisconnected", () => {
    assert.equal(
      localizeRemoteError("remote connection closed while awaiting RPC", mockT),
      "errors.rpcConnectionClosed"
    );
    assert.equal(
      localizeRemoteError(
        "create_virtual_display_failed: remote connection closed while awaiting RPC",
        mockT
      ),
      "errors.rpcConnectionClosed"
    );
    assert.equal(
      localizeRemoteError("remote connection closed", mockT),
      "errors.peerDisconnected"
    );
  });

  it("preserves non-empty descriptive detail on create_virtual_display_failed while hiding bare codes", () => {
    assert.equal(
      localizeRemoteError(
        "create_virtual_display_failed: Windows IDD driver install exited with code 1603",
        mockT
      ),
      "Windows IDD driver install exited with code 1603"
    );
    assert.equal(
      localizeRemoteError("create_virtual_display_failed", mockT),
      "stage.errVirtualDisplayFailed"
    );
    assert.equal(
      localizeRemoteError("create_virtual_display_failed:   ", mockT),
      "stage.errVirtualDisplayFailed"
    );
  });
});

describe("errorLocalizer peer connect & Error prefix normalization", () => {
  it("maps unauthenticated Web Peer ID errors and legacy Private WSS errors cleanly", () => {
    assert.equal(
      localizeRemoteError(new Error("PEER_CONNECT_LOGIN_OR_RELAY_REQUIRED"), mockT),
      "errors.peerConnectLoginOrRelayRequired"
    );
    assert.equal(
      localizeRemoteError(new Error("Private WSS relay URL is not configured"), mockT),
      "errors.peerConnectLoginOrRelayRequired"
    );
    assert.equal(
      localizeRemoteError("Error: Private WSS relay URL is not configured", mockT),
      "errors.peerConnectLoginOrRelayRequired"
    );
    assert.equal(
      localizeRemoteError(new Error("PEER_CODE_NOT_FOUND"), mockT),
      "errors.peerCodeNotFound"
    );
    assert.equal(
      localizeRemoteError(new Error("PEER_ID_REQUIRED"), mockT),
      "errors.peerIdRequired"
    );
  });
});

describe("errorLocalizer WoL host configuration errors", () => {
  it("maps wol_* backend errors to localized error keys", () => {
    assert.equal(
      localizeRemoteError("wol_verification_required: run check first", mockT),
      "errors.wolVerificationRequired"
    );
    assert.equal(
      localizeRemoteError("wol_bios_confirm_required: confirm BIOS", mockT),
      "errors.wolBiosConfirmRequired"
    );
    assert.equal(
      localizeRemoteError("wol_mac_required: select MAC", mockT),
      "errors.wolMacRequired"
    );
    assert.equal(
      localizeRemoteError("wol_not_configured", mockT),
      "errors.wolNotConfigured"
    );
    assert.equal(
      localizeRemoteError("wol_unsupported_os", mockT),
      "errors.wolUnsupportedOs"
    );
  });
});
