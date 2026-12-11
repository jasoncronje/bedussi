// The paired hub, kept in one JSON file only this user can read (0600). The
// token in it controls the bed, so the file is refused when others can read it.

import { chmodSync, mkdirSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import { normalizeFingerprint } from "./pin.js";

export interface PairedHub {
  host: string;
  port: number;
  /** SHA-256 of the hub's certificate DER, 64 lower-case hex. */
  fingerprint: string;
  /** 64 hex. Sent as `Authorization: Bearer`. */
  token: string;
  /** The hub's name. */
  name: string;
  /** This client's id on the hub (`GET /v1/devices`), for unpairing. */
  deviceId?: string;
  /** What the hub lists this client as. */
  deviceName?: string;
}

export class ConfigError extends Error {
  override readonly name = "ConfigError";
}

/** `$BEDUSSI_MCP_CONFIG`, else `$XDG_CONFIG_HOME/bedussi/mcp.json`, else `~/.config/bedussi/mcp.json`. */
export function configPath(env: NodeJS.ProcessEnv = process.env): string {
  if (env.BEDUSSI_MCP_CONFIG) return env.BEDUSSI_MCP_CONFIG;
  const base = env.XDG_CONFIG_HOME || join(homedir(), ".config");
  return join(base, "bedussi", "mcp.json");
}

function parse(text: string, path: string): PairedHub {
  let v: Record<string, unknown>;
  try {
    v = JSON.parse(text) as Record<string, unknown>;
  } catch {
    throw new ConfigError(`${path} is not valid JSON. Pair again: bedussi-mcp pair <url>`);
  }
  const fingerprint = typeof v.fingerprint === "string" ? normalizeFingerprint(v.fingerprint) : null;
  const ok =
    v &&
    typeof v === "object" &&
    typeof v.host === "string" &&
    v.host.length > 0 &&
    typeof v.port === "number" &&
    Number.isInteger(v.port) &&
    v.port >= 1 &&
    v.port <= 65535 &&
    fingerprint !== null &&
    typeof v.token === "string" &&
    /^[0-9a-f]{64}$/i.test(v.token);
  if (!ok) throw new ConfigError(`${path} is missing the hub's address, fingerprint or token. Pair again: bedussi-mcp pair <url>`);
  const hub: PairedHub = {
    host: v.host as string,
    port: v.port as number,
    fingerprint,
    token: v.token as string,
    name: typeof v.name === "string" && v.name ? v.name : (v.host as string),
  };
  if (typeof v.deviceId === "string") hub.deviceId = v.deviceId;
  if (typeof v.deviceName === "string") hub.deviceName = v.deviceName;
  return hub;
}

/** The paired hub, or null when there is no file. Throws `ConfigError` for a bad or readable-by-others file. */
export function readConfig(path: string = configPath()): PairedHub | null {
  let text: string;
  try {
    const mode = statSync(path).mode;
    if (process.platform !== "win32" && (mode & 0o077) !== 0) {
      throw new ConfigError(`${path} can be read by other users; it holds the hub's token. Run: chmod 600 "${path}"`);
    }
    text = readFileSync(path, "utf8");
  } catch (e) {
    if ((e as NodeJS.ErrnoException).code === "ENOENT") return null;
    throw e;
  }
  return parse(text, path);
}

/** Writes the file with mode 0600 (its folder 0700), replacing it whole. */
export function writeConfig(hub: PairedHub, path: string = configPath()): void {
  mkdirSync(dirname(path), { recursive: true, mode: 0o700 });
  const tmp = `${path}.${process.pid}.tmp`;
  writeFileSync(tmp, `${JSON.stringify(hub, null, 2)}\n`, { mode: 0o600, flag: "w" });
  chmodSync(tmp, 0o600);
  renameSync(tmp, path);
}

export function removeConfig(path: string = configPath()): void {
  rmSync(path, { force: true });
}
