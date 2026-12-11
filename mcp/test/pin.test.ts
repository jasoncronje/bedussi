// The pin check, alone and against a real TLS server with a throwaway
// self-signed ECDSA certificate (like the hub's).

import { execFileSync } from "node:child_process";
import { X509Certificate } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { createServer, type Server } from "node:https";
import type { AddressInfo } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import {
  PinMismatchError,
  certFingerprint,
  checkPeerFingerprint,
  normalizeFingerprint,
  pinnedFetch,
  probeFingerprint,
} from "../src/pin.js";

describe("checkPeerFingerprint", () => {
  const der = new Uint8Array([1, 2, 3, 4]);
  const fp = certFingerprint(der);

  it("passes only the exact certificate", () => {
    expect(() => checkPeerFingerprint(der, fp)).not.toThrow();
    expect(() => checkPeerFingerprint(der, fp.toUpperCase().replace(/(..)/g, "$1:").slice(0, -1))).not.toThrow();
    expect(() => checkPeerFingerprint(new Uint8Array([1, 2, 3, 5]), fp)).toThrow(PinMismatchError);
  });

  it("fails without a certificate", () => {
    expect(() => checkPeerFingerprint(undefined, fp)).toThrow(PinMismatchError);
    expect(() => checkPeerFingerprint(new Uint8Array(), fp)).toThrow(PinMismatchError);
  });

  it("refuses a malformed pin", () => {
    expect(() => checkPeerFingerprint(der, "abc")).toThrow(/64 hex/);
    expect(() => pinnedFetch("abc")).toThrow(/64 hex/);
    expect(normalizeFingerprint("AB:".repeat(31) + "AB")).toBe("ab".repeat(32));
    expect(normalizeFingerprint("zz".repeat(32))).toBeNull();
  });
});

describe("pinnedFetch against a TLS server", () => {
  let dir: string;
  let server: Server;
  let url: string;
  let port: number;
  let fp: string;

  beforeAll(async () => {
    dir = mkdtempSync(join(tmpdir(), "bedussi-pin-"));
    const key = join(dir, "key.pem");
    const cert = join(dir, "cert.pem");
    execFileSync("openssl", [
      "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes",
      "-keyout", key, "-out", cert, "-days", "1", "-subj", "/CN=bedussi-test",
    ], { stdio: "ignore" });
    fp = certFingerprint(new X509Certificate(readFileSync(cert)).raw);
    server = createServer({ key: readFileSync(key), cert: readFileSync(cert) }, (_req, res) => {
      res.setHeader("Content-Type", "application/json");
      res.end(JSON.stringify({ ok: true }));
    });
    await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
    port = (server.address() as AddressInfo).port;
    url = `https://127.0.0.1:${port}/v1/health`;
  });

  afterAll(() => {
    server?.close();
    rmSync(dir, { recursive: true, force: true });
  });

  it("connects when the certificate matches the pin", async () => {
    const res = await pinnedFetch(fp)(url);
    expect(await res.json()).toEqual({ ok: true });
  });

  it("refuses a certificate that does not match", async () => {
    const wrong = fp.replace(/^./, (c) => (c === "0" ? "1" : "0"));
    const err = await pinnedFetch(wrong)(url).catch((e: unknown) => e);
    expect(err).toBeInstanceOf(TypeError);
    expect((err as Error).cause).toBeInstanceOf(PinMismatchError);
  });

  it("refuses plain HTTP", async () => {
    const err = await pinnedFetch(fp)(`http://127.0.0.1:${port}/v1/health`).catch((e: unknown) => e);
    expect(String((err as Error).cause)).toMatch(/without TLS/);
  });

  it("probes the fingerprint without a pin", async () => {
    expect(await probeFingerprint("127.0.0.1", port)).toBe(fp);
  });
});
