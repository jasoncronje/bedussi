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
// On success the hub provider goes "connecting" then "live". This stand-in
// fails every call; the real implementation replaces the body.

import { useState } from "react";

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

export function usePairing(): PairingApi {
  const [status, setStatus] = useState<PairingStatus>("idle");
  const [error, setError] = useState<string | null>(null);
  const notYet = async (): Promise<never> => {
    setStatus("error");
    setError("Pairing isn't built yet");
    throw new Error("Pairing isn't built yet");
  };
  return {
    pairFromQr: notYet,
    checkHub: notYet,
    pairWithShortCode: notYet,
    status,
    error,
  };
}
