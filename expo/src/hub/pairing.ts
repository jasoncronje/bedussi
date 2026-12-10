// Pairing, as screens see it. Screens use `usePairing()` and nothing else.
//
// Contract (screens may rely on exactly this):
//   pairFromQr(url)          pair from a scanned bedussi://pair?... URL
//                            (certificate pinned from its fp)
//   checkHub(address)        GET /v1/health without a pin; returns the hub's
//                            name and its certificate fingerprint as "A1B2 C3D4"
//                            for the user to compare with the Mac's `check`
//   pairWithShortCode(address, code)
//                            pair with the 6-digit code, pinning the
//                            fingerprint checkHub() returned
//   status / error           for the screen's busy and error states
//
// On success the hub provider goes "connecting" then "live".
//
// Every call that reaches a hub before pairing is pinned: the QR's `fp`, or
// the fingerprint the probe saw and the user confirmed. A failed attempt
// puts the pin back as it was. Errors reach the screen as one short
// sentence (`error`, and the rejected Error's message).

import { useCallback, useState } from "react";
import { Platform } from "react-native";
import { fingerprintCheck, parseHubAddress, parsePairingUrl, type HealthReply } from "@bedussi/hub-client";

import { describeHubError, PairingInputError } from "./errors";
import { restorePin, savePairedHub } from "./session";
import { deviceName, hostKey, isFingerprint } from "./storage";
import { directClient, isWeb, requirePinning } from "./transport";

export interface HubCheck {
  name: string;
  fingerprint: string;
}

export type PairingStatus = "idle" | "working" | "error";

export interface PairingApi {
  pairFromQr(url: string): Promise<void>;
  checkHub(address: string): Promise<HubCheck>;
  pairWithShortCode(address: string, code: string): Promise<void>;
  status: PairingStatus;
  error: string | null;
}

/** What checkHub() saw, per host:port, for pairWithShortCode() to pin. */
const checked = new Map<string, { fp: string; name: string }>();

function thisDevice(): string {
  const model = Platform.OS === "android" ? (Platform.constants as { Model?: string }).Model : undefined;
  return deviceName(model);
}

function address(text: string): { host: string; port: number } {
  const a = parseHubAddress(text);
  if (!a) throw new PairingInputError("Enter the hub's address, like 192.168.1.50.");
  return a;
}

/** Pins `fp` for host:port, pairs with `code`, and stores the hub. */
async function pairPinned(host: string, port: number, fp: string, code: string, name: string): Promise<void> {
  const tls = requirePinning();
  tls.setPin(host, port, fp);
  try {
    const client = directClient(host, port);
    const { token } = await client.pair({ code, deviceName: thisDevice() });
    await savePairedHub({ host, port, fp, token, name });
  } catch (e) {
    restorePin(host, port);
    throw e;
  }
}

function parseHealth(body: string | null): HealthReply | null {
  if (!body) return null;
  try {
    const h = JSON.parse(body) as Partial<HealthReply>;
    return h && typeof h === "object" && typeof h.name === "string" ? (h as HealthReply) : null;
  } catch {
    return null;
  }
}

export function usePairing(): PairingApi {
  const [status, setStatus] = useState<PairingStatus>("idle");
  const [error, setError] = useState<string | null>(null);

  const run = useCallback(
    async <T,>(context: "pair" | "check", work: () => Promise<T>): Promise<T> => {
      setStatus("working");
      setError(null);
      try {
        if (isWeb) throw new PairingInputError("The web app is paired through its server, not here.");
        const result = await work();
        setStatus("idle");
        return result;
      } catch (e) {
        const message = describeHubError(e, context);
        setStatus("error");
        setError(message);
        throw new Error(message, { cause: e });
      }
    },
    [],
  );

  const pairFromQr = useCallback(
    (url: string) =>
      run("pair", async () => {
        const link = parsePairingUrl(url);
        if (!link) throw new PairingInputError("That isn't a Bedussi pairing code.");
        await pairPinned(link.host, link.port, link.fp, link.code, link.name);
      }),
    [run],
  );

  const checkHub = useCallback(
    (text: string) =>
      run("check", async (): Promise<HubCheck> => {
        const { host, port } = address(text);
        const tls = requirePinning();
        const probe = await tls.probe(host, port);
        if (!isFingerprint(probe.fingerprint)) throw new PairingInputError("The hub's certificate couldn't be read.");
        const health = probe.status === 200 ? parseHealth(probe.health) : null;
        if (!health) throw new PairingInputError("That address answered, but it isn't a Bedussi hub.");
        const name = health.name || host;
        checked.set(hostKey(host, port), { fp: probe.fingerprint, name });
        return { name, fingerprint: fingerprintCheck(probe.fingerprint) };
      }),
    [run],
  );

  const pairWithShortCode = useCallback(
    (text: string, code: string) =>
      run("pair", async () => {
        const { host, port } = address(text);
        const digits = code.replace(/\s+/g, "");
        if (!/^\d{6}$/.test(digits)) throw new PairingInputError("The code is 6 digits.");
        const seen = checked.get(hostKey(host, port));
        if (!seen) throw new PairingInputError("Check the hub's fingerprint first.");
        await pairPinned(host, port, seen.fp, digits, seen.name);
        checked.delete(hostKey(host, port));
      }),
    [run],
  );

  return { pairFromQr, checkHub, pairWithShortCode, status, error };
}
