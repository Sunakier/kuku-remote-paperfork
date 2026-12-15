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

import {
  canShowWakeButtonForCloudNode,
  isNodeWolConfigured,
} from "./wolVisibility.ts";

await describe("wolVisibility", async () => {
  await it("hides WoL button by default when host has not enabled WoL, even with legacy wol_macs", () => {
    const legacyOfflineWin = {
      online: false,
      node_kind: "windows_desktop" as const,
      wol_enabled: false,
      wol_macs: ["AA:BB:CC:DD:EE:01"],
    };
    assert.equal(isNodeWolConfigured(legacyOfflineWin), false);
    assert.equal(canShowWakeButtonForCloudNode(legacyOfflineWin, "windows"), false);

    const omittedWolFlag = {
      online: false,
      node_kind: "mac_os_desktop" as const,
      wol_macs: ["AA:BB:CC:DD:EE:02"],
    };
    assert.equal(isNodeWolConfigured(omittedWolFlag), false);
    assert.equal(canShowWakeButtonForCloudNode(omittedWolFlag, "macos"), false);
  });

  await it("hides WoL button when wol_enabled is true but MAC list is empty", () => {
    const noMacNode = {
      online: false,
      node_kind: "linux_server" as const,
      wol_enabled: true,
      wol_macs: [],
    };
    assert.equal(isNodeWolConfigured(noMacNode), false);
    assert.equal(canShowWakeButtonForCloudNode(noMacNode, "server"), false);
  });

  await it("shows WoL button for offline desktop when host verified & enabled WoL", () => {
    const readyDesktop = {
      online: false,
      node_kind: "windows_desktop" as const,
      wol_enabled: true,
      wol_macs: ["AA:BB:CC:DD:EE:01"],
    };
    assert.equal(isNodeWolConfigured(readyDesktop), true);
    assert.equal(canShowWakeButtonForCloudNode(readyDesktop, "windows"), true);
  });

  await it("shows wake button for offline desktop when client-side Power Webhook is active", () => {
    const unconfiguredHost = {
      online: false,
      node_kind: "windows_desktop" as const,
      wol_enabled: false,
      wol_macs: [],
    };
    assert.equal(
      canShowWakeButtonForCloudNode(unconfiguredHost, "windows", { hasActiveWebhook: true }),
      true
    );
  });

  await it("never shows WoL button for online hosts, VMs, handhelds, or browser nodes", () => {
    assert.equal(
      canShowWakeButtonForCloudNode(
        {
          online: true,
          node_kind: "windows_desktop",
          wol_enabled: true,
          wol_macs: ["AA:BB:CC:DD:EE:01"],
        },
        "windows",
        { hasActiveWebhook: true }
      ),
      false
    );
    assert.equal(
      canShowWakeButtonForCloudNode(
        {
          online: false,
          node_kind: "kuku_vm_instance",
          wol_enabled: true,
          wol_macs: ["AA:BB:CC:DD:EE:01"],
        },
        "vm",
        { hasActiveWebhook: true }
      ),
      false
    );
    assert.equal(
      canShowWakeButtonForCloudNode(
        {
          online: false,
          node_kind: "android_device",
          wol_enabled: true,
          wol_macs: ["AA:BB:CC:DD:EE:01"],
        },
        "android",
        { hasActiveWebhook: true }
      ),
      false
    );
    assert.equal(
      canShowWakeButtonForCloudNode(
        {
          online: false,
          node_kind: "mac_os_desktop",
          wol_enabled: true,
          wol_macs: ["AA:BB:CC:DD:EE:01"],
        },
        "web",
        { hasActiveWebhook: true }
      ),
      false
    );
  });
});
