import { describe, expect, it } from "vitest";
import {
  fingerprintCheck,
  formatPairingUrl,
  hubBaseUrl,
  isPairingCode,
  parseHubAddress,
  parsePairingUrl,
} from "../src/index.js";
import { CODE, FP, pairingCode } from "./fixtures/replies.js";

describe("parsePairingUrl", () => {
  it("parses the hub's QR URL", () => {
    expect(parsePairingUrl(pairingCode.url)).toEqual({ host: "192.0.2.50", port: 8790, fp: FP, code: CODE, name: "eight-pod" });
  });

  it("decodes percent-escapes the way the hub writes them, and lower-cases hex", () => {
    const url = `BEDUSSI://Pair?host=pod.local&port=8790&fp=${FP.toUpperCase()}&code=${CODE.toUpperCase()}&name=Guest%20room%20%2B%20Pod`;
    expect(parsePairingUrl(url)).toEqual({ host: "pod.local", port: 8790, fp: FP, code: CODE, name: "Guest room + Pod" });
  });

  it("round-trips with formatPairingUrl, IPv6 host included", () => {
    const link = { host: "2001:db8::50", port: 8790, fp: FP, code: CODE, name: "Pod & co" };
    expect(formatPairingUrl(link)).toContain("host=2001%3Adb8%3A%3A50");
    expect(parsePairingUrl(formatPairingUrl(link))).toEqual(link);
  });

  it("names the hub after its host when the URL has no name", () => {
    expect(parsePairingUrl(`bedussi://pair?host=192.0.2.50&port=8790&fp=${FP}&code=${CODE}`)?.name).toBe("192.0.2.50");
  });

  it("refuses anything else", () => {
    const ok = `host=192.0.2.50&port=8790&fp=${FP}&code=${CODE}`;
    for (const bad of [
      `https://pair?${ok}`,
      `bedussi://other?${ok}`,
      `bedussi://pair?port=8790&fp=${FP}&code=${CODE}`,
      `bedussi://pair?host=192.0.2.50&fp=${FP}&code=${CODE}`,
      `bedussi://pair?host=192.0.2.50&port=0&fp=${FP}&code=${CODE}`,
      `bedussi://pair?host=192.0.2.50&port=70000&fp=${FP}&code=${CODE}`,
      `bedussi://pair?host=192.0.2.50&port=8790&fp=abc&code=${CODE}`,
      `bedussi://pair?host=192.0.2.50&port=8790&fp=${FP}&code=123456`,
      `bedussi://pair?host=192.0.2.50&port=8790&fp=${FP}&code=${CODE}&name=%E0%A4%A`,
      "",
    ]) {
      expect(parsePairingUrl(bad), bad).toBeNull();
    }
  });
});

describe("fingerprintCheck", () => {
  it("shows the first 8 hex characters as the Mac's check does", () => {
    expect(fingerprintCheck("a1b2c3d4e5f6")).toBe("A1B2 C3D4");
    expect(fingerprintCheck(FP)).toBe("3F2A 9C1D");
  });
});

describe("isPairingCode", () => {
  it("accepts a short or a long code", () => {
    expect(isPairingCode("123456")).toBe(true);
    expect(isPairingCode(CODE.toUpperCase())).toBe(true);
    expect(isPairingCode("12345")).toBe(false);
    expect(isPairingCode("abcdef")).toBe(false);
  });
});

describe("parseHubAddress", () => {
  it("reads typed addresses with the default port", () => {
    expect(parseHubAddress(" 192.0.2.50 ")).toEqual({ host: "192.0.2.50", port: 8790 });
    expect(parseHubAddress("192.0.2.50:9000")).toEqual({ host: "192.0.2.50", port: 9000 });
    expect(parseHubAddress("https://pod.local:8790/v1/health")).toEqual({ host: "pod.local", port: 8790 });
    expect(parseHubAddress("2001:db8::50")).toEqual({ host: "2001:db8::50", port: 8790 });
    expect(parseHubAddress("[2001:db8::50]:9000")).toEqual({ host: "2001:db8::50", port: 9000 });
    expect(parseHubAddress("192.0.2.50:x")).toBeNull();
    expect(parseHubAddress("192.0.2.50:0")).toBeNull();
    expect(parseHubAddress("my pod")).toBeNull();
    expect(parseHubAddress("")).toBeNull();
  });

  it("builds base URLs", () => {
    expect(hubBaseUrl("192.0.2.50")).toBe("https://192.0.2.50:8790");
    expect(hubBaseUrl("2001:db8::50", 9000)).toBe("https://[2001:db8::50]:9000");
  });
});
