# @bedussi/hub-client

A TypeScript client for the hub's local `/v1` API ([docs/API.md](../docs/API.md)). The Expo app (Android and web) and the local MCP server use it ([plan](../docs/proposals/android-and-web.md)).

It is plain TypeScript: no React, no React Native and no Node-only APIs. It needs `fetch`, `ReadableStream`, `TextDecoder` and `AbortController`. The package ships its sources (`src/index.ts`); the app's bundler compiles them.

## What's in it

| Module | What |
|---|---|
| `types.ts` | Request and reply bodies for every `/v1` route: the state, profiles, alarms, Base, speaker, presence, sessions, devices, MQTT, imports, updates, logs, and the `HubCommand` union for `POST /v1/commands` |
| `client.ts` | `HubClient`, with one method per route, and `parseRawLine` for `/v1/raw` |
| `events.ts` | An SSE parser (`SseParser`, `readServerSentEvents`) and `HubClient.events()` |
| `watch.ts` | `watchState`, an optional reconnecting watcher |
| `pairing.ts` | `parsePairingUrl` for the QR's `bedussi://pair?...`, `fingerprintCheck` ("A1B2 C3D4"), `parseHubAddress`, `hubBaseUrl` |
| `errors.ts` | Typed errors, one per status |

The field names follow the hub's Rust (`crates/bedussi-hub`, serde `camelCase`). Most state values are `null` until the hub has seen their source.

## Transport

The client never pins certificates. You pass the transport in:

```ts
import { HubClient, hubBaseUrl } from "@bedussi/hub-client";

// Android: straight to the hub. The pin is set natively for this host.
const hub = new HubClient({ baseUrl: hubBaseUrl(host, port), token, fetch });

// Web: same-origin /v1 on the container, which adds the token.
const web = new HubClient({ baseUrl: "", init: { credentials: "include" } });
```

`fetch` defaults to the global one. For the events stream it must stream `Response.body`; in Expo that is `expo/fetch`.

## Pairing

```ts
const link = parsePairingUrl(scanned);                // { host, port, fp, code, name } or null
const hub = new HubClient({ baseUrl: hubBaseUrl(link.host, link.port), fetch: pinnedFetch(link.fp) });
const { deviceId, token } = await hub.pair({ code: link.code, deviceName: "Pixel 9" });
hub.setToken(token);                                  // Keep the token in secure storage.
```

For a typed short code, call `health()` first through a fetch that reports the certificate, show `fingerprintCheck(fp)` next to the Mac's `check`, and pair only after the user confirms.

## Events

`GET /v1/events` is Server-Sent Events: `event: state` with the whole state as `data`, on connect and after each change (at most one a second), and `: keepalive` after 15 s of quiet.

```ts
for await (const e of hub.events(signal)) {
  if (e.type === "state") render(e.state);
}
```

The loop ends when the hub closes the stream. Reconnecting is up to you, or use the helper. It retries with backoff (1 s doubling to 30 s), drops a connection that is silent for 45 s, and stops on abort or on 401/403:

```ts
await watchState(hub, { onState: render, onConnection: setOnline, signal });
```

## Errors

Error replies are `{"error": "<text>"}`. Each status maps to its own class, all `HubHttpError` with `status` and `detail`. Every class extends `HubError`.

| Status | Class | Typical cause |
|---|---|---|
| 400 | `HubBadRequestError` | Bad body, command, profile, name or query |
| 401 | `HubUnauthorizedError` | No token, or the device was removed: pair again |
| 403 | `HubForbiddenError` | Bad, used, expired or voided pairing code; bad update signature |
| 404 | `HubNotFoundError` | Unknown route, profile, preset, device, label, session or sound |
| 405 | `HubMethodNotAllowedError` | Wrong method |
| 409 | `HubConflictError` | Direct control in shadow mode, profile conflict, update in progress |
| 413 | `HubPayloadTooLargeError` | Body too large |
| 501 | `HubNotImplementedError` | Command type the hub doesn't run yet |
| 502 | `HubBadGatewayError` | frank, the Base or the speaker not connected or refused |
| 503 | `HubUnavailableError` | The hub's control thread is not running |
| 504 | `HubTimeoutError` | frank did not answer within 10 s |
| other | `HubServerError` | |

`HubNetworkError` means the request never got an answer. `HubProtocolError` means the reply wasn't the API (not JSON, no stream body).

## Development

```sh
npm install
npm run typecheck
npm test
```

The tests use a fake `fetch` with fixtures taken from API.md and the Rust types. They never contact a hub. `test/fixtures/state.ts` is checked against `HubState` by the compiler.
