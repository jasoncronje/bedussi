// JS side of the hub-tls native module (android/). On web, and in a build
// without the module, `HubTls` is null: callers must then refuse to talk to
// a hub directly rather than fall back to an unpinned connection.

import { requireOptionalNativeModule } from "expo";

export interface HubProbe {
  /** SHA-256 of the leaf certificate's DER, 64 lower-case hex. */
  fingerprint: string;
  /** HTTP status of GET /v1/health over the probed session, or null. */
  status: number | null;
  /** Its body, or null when it could not be read. */
  health: string | null;
}

export interface HubTlsModule {
  /** Whether the pinning OkHttp factory is installed for React Native networking. */
  isActive(): boolean;
  /** Pins `fp` for host:port; replaces an earlier pin for the same host:port. */
  setPin(host: string, port: number, fp: string): void;
  clearPin(host: string, port: number): void;
  clearAllPins(): void;
  /** Connects without a pin and reports the certificate and /v1/health. */
  probe(host: string, port: number): Promise<HubProbe>;
}

export const HubTls = requireOptionalNativeModule<HubTlsModule>("HubTls");
