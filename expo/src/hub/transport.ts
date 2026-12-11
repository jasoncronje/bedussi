// How the app reaches the hub.
//
// Android: straight to https://<hub>:8790 through React Native's OkHttp,
// where the hub-tls module pins the hub's certificate. `expo/fetch` goes
// through that same OkHttp client and streams response bodies, so it serves
// both ordinary requests and the /v1/events stream.
//
// Web: same-origin /v1 on the container, which pins the hub and adds the
// token. `expo/fetch` is the browser's fetch there.

import { fetch as expoFetch } from "expo/fetch";
import { Platform } from "react-native";
import { HubClient, HubError, hubBaseUrl, type FetchLike } from "@bedussi/hub-client";

import { HubTls } from "../../modules/hub-tls";

export const isWeb = Platform.OS === "web";

export const hubFetch = expoFetch as unknown as FetchLike;

/** Thrown when this build can't pin, so nothing talks to a hub unpinned. */
export function requirePinning(): NonNullable<typeof HubTls> {
  if (!HubTls || !HubTls.isActive()) {
    throw new HubError("This build of the app can't check the hub's certificate. Install the latest build.");
  }
  return HubTls;
}

/** A client for a hub reached directly (Android). The caller sets the pin first. */
export function directClient(host: string, port: number, token: string | null = null): HubClient {
  return new HubClient({ baseUrl: hubBaseUrl(host, port), token, fetch: hubFetch });
}

/**
 * The web build's client: same origin, the container's session cookie, no
 * token. `onSignedOut` runs when the container answers 401 (the session
 * expired or was ended elsewhere), whichever request saw it.
 */
export function webClient(onSignedOut?: () => void): HubClient {
  const fetch: FetchLike = async (input, init) => {
    const res = await hubFetch(input, init);
    if (res.status === 401) onSignedOut?.();
    return res;
  };
  return new HubClient({ baseUrl: "", fetch, init: { credentials: "include" } });
}
