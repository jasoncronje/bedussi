// Certificate pinning for Node. The hub's certificate is self-signed, so the
// usual CA check is switched off, and in its place every connection is
// checked against the SHA-256 of the leaf certificate's DER, as the iOS and
// Android apps do (docs/API.md, Security). A connection whose certificate
// does not match is closed before a single byte of HTTP is sent.

import { createHash } from "node:crypto";
import tls, { type TLSSocket } from "node:tls";
import { Agent, buildConnector, fetch as undiciFetch } from "undici";
import type { FetchLike } from "@bedussi/hub-client";

/** The connection's certificate is not the pinned one. */
export class PinMismatchError extends Error {
  override readonly name = "PinMismatchError";
  readonly code = "ERR_BEDUSSI_PIN_MISMATCH";
  constructor(
    readonly expected: string,
    readonly actual: string | null,
  ) {
    super(
      actual
        ? `the hub's certificate (${actual.slice(0, 8)}...) does not match the pinned one (${expected.slice(0, 8)}...)`
        : "the hub sent no certificate to check against the pin",
    );
  }
}

/** 64 lower-case hex, with colons and spaces dropped; null for anything else. */
export function normalizeFingerprint(text: string): string | null {
  const fp = text.replace(/[\s:]/g, "").toLowerCase();
  return /^[0-9a-f]{64}$/.test(fp) ? fp : null;
}

/** SHA-256 of a certificate's DER, 64 lower-case hex. */
export function certFingerprint(der: Uint8Array): string {
  return createHash("sha256").update(der).digest("hex");
}

/**
 * Throws `PinMismatchError` unless `der` (the peer's leaf certificate) hashes
 * to `pinned`. The only check that stands in for CA validation, so it has no
 * way to pass without a certificate.
 */
export function checkPeerFingerprint(der: Uint8Array | null | undefined, pinned: string): void {
  const expected = normalizeFingerprint(pinned);
  if (!expected) throw new Error("the pinned fingerprint is not 64 hex characters");
  if (!der || der.length === 0) throw new PinMismatchError(expected, null);
  const actual = certFingerprint(der);
  if (actual !== expected) throw new PinMismatchError(expected, actual);
}

/**
 * An undici connector for TLS without CA validation, paired with the pin
 * check. Session resumption is off so every connection shows its
 * certificate. Plain HTTP is refused.
 */
export function pinnedConnector(fingerprint: string): buildConnector.connector {
  const pin = normalizeFingerprint(fingerprint);
  if (!pin) throw new Error("the pinned fingerprint is not 64 hex characters");
  const base = buildConnector({ rejectUnauthorized: false, maxCachedSessions: 0 });
  return (options, callback) => {
    if (options.protocol !== "https:") {
      callback(new Error("refusing a connection to the hub without TLS"), null);
      return;
    }
    base(options, (err, socket) => {
      if (err || !socket) {
        callback(err ?? new Error("no connection"), null);
        return;
      }
      try {
        if (!(socket instanceof tls.TLSSocket)) throw new Error("the connection is not TLS");
        checkPeerFingerprint((socket as TLSSocket).getPeerCertificate()?.raw, pin);
      } catch (e) {
        socket.destroy();
        callback(e as Error, null);
        return;
      }
      callback(null, socket);
    });
  };
}

/** A `fetch` that talks only to a server whose certificate matches `fingerprint`. */
export function pinnedFetch(fingerprint: string): FetchLike {
  const dispatcher = new Agent({ connect: pinnedConnector(fingerprint) });
  return (input, init) =>
    undiciFetch(input, { ...(init as Parameters<typeof undiciFetch>[1]), dispatcher }) as unknown as Promise<Response>;
}

/**
 * Connects without a pin, only to read the hub's certificate fingerprint for
 * a person to compare with the Mac's `check` (pairing with a short code).
 * Sends nothing over the connection.
 */
export function probeFingerprint(host: string, port: number, timeoutMs = 10_000): Promise<string> {
  return new Promise((resolve, reject) => {
    const isIp = /^[\d.]+$/.test(host) || host.includes(":");
    const socket = tls.connect({ host, port, rejectUnauthorized: false, ...(isIp ? {} : { servername: host }) });
    const timer = setTimeout(() => {
      socket.destroy();
      reject(new Error(`no answer from ${host}:${port} within ${timeoutMs / 1000} s`));
    }, timeoutMs);
    socket.once("secureConnect", () => {
      clearTimeout(timer);
      const raw = socket.getPeerCertificate()?.raw;
      socket.end();
      if (!raw || raw.length === 0) reject(new Error("the server sent no certificate"));
      else resolve(certFingerprint(raw));
    });
    socket.once("error", (e) => {
      clearTimeout(timer);
      reject(e);
    });
  });
}
