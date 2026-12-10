// What this device keeps about its paired hub, and how it is written to
// secure storage. Pure: no React Native imports, so the unit tests run in Node.

/** The paired hub, as stored. */
export interface StoredHub {
  host: string;
  port: number;
  /** SHA-256 of the hub's certificate DER, 64 lower-case hex. Pinned. */
  fp: string;
  /** The device token, 64 hex. */
  token: string;
  name: string;
}

/** The secure-store key (letters, digits, ".", "-" and "_" only). */
export const STORAGE_KEY = "bedussi.hub.v1";

const HEX64 = /^[0-9a-f]{64}$/;

/** Whether `fp` is a pinnable fingerprint: 64 lower-case hex. */
export function isFingerprint(fp: unknown): fp is string {
  return typeof fp === "string" && HEX64.test(fp);
}

export function serializeHub(hub: StoredHub): string {
  const { host, port, fp, token, name } = hub;
  return JSON.stringify({ v: 1, host, port, fp, token, name });
}

/** Reads a stored hub back; null for anything missing, malformed or from another version. */
export function parseStoredHub(text: string | null | undefined): StoredHub | null {
  if (!text) return null;
  let raw: unknown;
  try {
    raw = JSON.parse(text);
  } catch {
    return null;
  }
  if (!raw || typeof raw !== "object") return null;
  const r = raw as Record<string, unknown>;
  if (r.v !== 1) return null;
  const { host, port, fp, token, name } = r;
  if (typeof host !== "string" || host.trim() === "") return null;
  if (typeof port !== "number" || !Number.isInteger(port) || port < 1 || port > 65535) return null;
  if (!isFingerprint(fp)) return null;
  if (typeof token !== "string" || !HEX64.test(token.toLowerCase())) return null;
  return { host, port, fp, token, name: typeof name === "string" && name ? name : host };
}

/** "host:port", the key a pin is kept under (lower case, no IPv6 brackets). */
export function hostKey(host: string, port: number): string {
  return `${host.trim().replace(/^\[|\]$/g, "").toLowerCase()}:${port}`;
}

/**
 * The name this device pairs under, e.g. "Android (Pixel 8)". The hub takes
 * 1 to 64 printable characters.
 */
export function deviceName(model: string | null | undefined): string {
  const clean = (model ?? "").replace(/[^\x20-\x7e]/g, "").replace(/\s+/g, " ").trim();
  if (!clean) return "Android";
  // "Android (" and ")" take 10 of the 64.
  return `Android (${clean.slice(0, 54).trimEnd()})`;
}
