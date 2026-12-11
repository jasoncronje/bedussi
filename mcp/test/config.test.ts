import { mkdtempSync, rmSync, statSync, writeFileSync, chmodSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { ConfigError, configPath, readConfig, removeConfig, writeConfig, type PairedHub } from "../src/config.js";

const hub: PairedHub = {
  host: "192.168.1.50",
  port: 8790,
  fingerprint: "ab".repeat(32),
  token: "cd".repeat(32),
  name: "eight-pod",
  deviceId: "dev-1",
  deviceName: "MCP (laptop)",
};

let dir: string;
beforeEach(() => {
  dir = mkdtempSync(join(tmpdir(), "bedussi-mcp-"));
});
afterEach(() => rmSync(dir, { recursive: true, force: true }));

describe("config file", () => {
  it("round-trips with mode 600 in a 700 folder", () => {
    const path = join(dir, "nested", "mcp.json");
    writeConfig(hub, path);
    expect(statSync(path).mode & 0o777).toBe(0o600);
    expect(statSync(join(dir, "nested")).mode & 0o777).toBe(0o700);
    expect(readConfig(path)).toEqual(hub);
    writeConfig({ ...hub, name: "pod 2" }, path);
    expect(readConfig(path)?.name).toBe("pod 2");
    expect(statSync(path).mode & 0o777).toBe(0o600);
  });

  it("is null when missing and gone after remove", () => {
    const path = join(dir, "mcp.json");
    expect(readConfig(path)).toBeNull();
    writeConfig(hub, path);
    removeConfig(path);
    expect(readConfig(path)).toBeNull();
    removeConfig(path);
  });

  it("refuses a file others can read", () => {
    const path = join(dir, "mcp.json");
    writeConfig(hub, path);
    chmodSync(path, 0o644);
    expect(() => readConfig(path)).toThrow(/chmod 600/);
  });

  it("refuses a file without a valid fingerprint or token", () => {
    const path = join(dir, "mcp.json");
    for (const bad of [{ ...hub, fingerprint: "xyz" }, { ...hub, token: "short" }, { ...hub, port: 0 }, "not json"]) {
      writeFileSync(path, typeof bad === "string" ? bad : JSON.stringify(bad), { mode: 0o600 });
      expect(() => readConfig(path)).toThrow(ConfigError);
    }
  });

  it("finds its path from the environment", () => {
    expect(configPath({ BEDUSSI_MCP_CONFIG: "/x/y.json" })).toBe("/x/y.json");
    expect(configPath({ XDG_CONFIG_HOME: "/cfg" })).toBe("/cfg/bedussi/mcp.json");
    expect(configPath({})).toMatch(/\.config\/bedussi\/mcp\.json$/);
  });
});
