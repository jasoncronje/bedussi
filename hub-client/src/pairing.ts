// Pairing helpers: the QR URL, typed addresses and the fingerprint check.
// They mirror BedussiKit's PairingLink, HubAddress and HubIdentity.

/** The hub's port when none is given. */
export const DEFAULT_HUB_PORT = 8790;

/** What a pairing QR code holds. */
export interface PairingLink {
  host: string;
  port: number;
  /** SHA-256 of the hub's certificate (DER), 64 lower-case hex. Pin this. */
  fp: string;
  /** One-time code, 32 lower-case hex, valid for 10 minutes. */
  code: string;
  /** The hub's name; the host when the URL has none. */
  name: string;
}

const HEX64 = /^[0-9a-f]{64}$/;
const HEX32 = /^[0-9a-f]{32}$/;

function decode(value: string): string | null {
  try {
    // The hub and iOS encode a space as %20; a `+` is a literal plus.
    return decodeURIComponent(value);
  } catch {
    return null;
  }
}

/**
 * Parses `bedussi://pair?host=<ip>&port=8790&fp=<hex>&code=<32 hex>&name=<name>`.
 * Returns null for anything else, like the iOS app: scheme and host must be
 * `bedussi` and `pair`, `host` non-empty, `port` 1-65535, `fp` 64 hex and
 * `code` 32 hex (both lower-cased). Does not use `URL`, which React Native
 * implements only partly.
 */
export function parsePairingUrl(text: string): PairingLink | null {
  const m = /^bedussi:\/\/pair\/?\?([^#]*)(#.*)?$/i.exec(text.trim());
  if (!m) return null;
  const params = new Map<string, string>();
  for (const part of (m[1] ?? "").split("&")) {
    if (!part) continue;
    const eq = part.indexOf("=");
    const key = decode(eq < 0 ? part : part.slice(0, eq));
    const value = decode(eq < 0 ? "" : part.slice(eq + 1));
    if (key === null || value === null) return null;
    if (!params.has(key)) params.set(key, value);
  }
  const host = params.get("host");
  const portText = params.get("port");
  const fp = params.get("fp")?.toLowerCase();
  const code = params.get("code")?.toLowerCase();
  if (!host || !portText || !/^\d{1,5}$/.test(portText) || !fp || !code) return null;
  const port = Number(portText);
  if (port < 1 || port > 65535 || !HEX64.test(fp) || !HEX32.test(code)) return null;
  return { host, port, fp, code, name: params.get("name") || host };
}

/** Builds the QR URL for a link, the way the hub does. */
export function formatPairingUrl(link: PairingLink): string {
  const q = (s: string): string => encodeURIComponent(s);
  return `bedussi://pair?host=${q(link.host)}&port=${link.port}&fp=${link.fp}&code=${link.code}&name=${q(link.name)}`;
}

/**
 * The start of a fingerprint as a person compares it: the first 8 hex
 * characters, upper case, as "A1B2 C3D4". Shown before pairing with a
 * typed short code; the hub's `pair.sh` prints the same as `check`.
 */
export function fingerprintCheck(fp: string): string {
  const head = fp.replace(/[^0-9a-fA-F]/g, "").slice(0, 8).toUpperCase();
  return `${head.slice(0, 4)} ${head.slice(4)}`;
}

/** Whether a typed code is a short code (6 digits) or a long one (32 hex). */
export function isPairingCode(code: string): boolean {
  return /^\d{6}$/.test(code) || HEX32.test(code.toLowerCase());
}

/**
 * A hub address as a person types it: "192.0.2.10", "pod.local",
 * "192.0.2.10:8790" or "https://192.0.2.10:8790/". The port defaults to 8790.
 * More than one colon is a bare IPv6 address (port 8790); use "[addr]:port"
 * for another port.
 */
export function parseHubAddress(text: string): { host: string; port: number } | null {
  let t = text.trim().replace(/^https?:\/\//i, "");
  t = t.split("/")[0] ?? "";
  let port = DEFAULT_HUB_PORT;
  const bracketed = /^\[([^\]]+)\](?::(\d+))?$/.exec(t);
  if (bracketed) {
    t = bracketed[1] ?? "";
    if (bracketed[2] !== undefined) port = Number(bracketed[2]);
  } else {
    const parts = t.split(":");
    if (parts.length === 2) {
      if (!/^\d{1,5}$/.test(parts[1] ?? "")) return null;
      port = Number(parts[1]);
      t = parts[0] ?? "";
    }
  }
  if (!t || /\s/.test(t) || port < 1 || port > 65535) return null;
  return { host: t, port };
}

/** `https://host:port`, with brackets around an IPv6 host. */
export function hubBaseUrl(host: string, port: number = DEFAULT_HUB_PORT): string {
  const h = host.includes(":") && !host.startsWith("[") ? `[${host}]` : host;
  return `https://${h}:${port}`;
}
