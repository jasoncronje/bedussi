// The hub client. Plain fetch, injectable: the transport decides how the
// connection is made (Android pins the hub natively; the web build talks to
// a same-origin proxy that adds the token), so this file never pins.

import {
  HubError,
  HubNetworkError,
  HubProtocolError,
  errorFromResponse,
} from "./errors.js";
import { hubEventsFrom, readServerSentEvents, type HubEvent } from "./events.js";
import type {
  DevicesReply,
  HealthReply,
  HubCommand,
  HubState,
  ImportRequest,
  ImportedNight,
  ImportedNightsQuery,
  ImportsReply,
  LogsReply,
  MetricsQuery,
  MetricsReply,
  MqttChange,
  MqttSettings,
  NewPresenceLabel,
  OkReply,
  PairReply,
  PairRequest,
  PairingCodeReply,
  PresenceLabel,
  PresenceLabelsQuery,
  PresenceView,
  ReleaseManifest,
  RestartReply,
  Session,
  SessionEdit,
  SessionReply,
  SessionSettingsChange,
  SessionSettingsReply,
  SessionsQuery,
  Side,
  SoundReply,
  StorageReply,
  UpdateChannel,
  UpdatePackage,
  UpdateStatus,
  UpdateSwitching,
} from "./types.js";

/** Anything shaped like the global `fetch`: browser, Node 18+, `expo/fetch`, a pinned native fetch. */
export type FetchLike = (input: string, init?: RequestInit) => Promise<Response>;

/** A request body: what `fetch` accepts. */
export type Body = NonNullable<RequestInit["body"]>;

export interface HubClientOptions {
  /**
   * Where `/v1` lives: `https://192.0.2.10:8790` for a direct connection, or
   * `""` for same-origin (the web build behind its proxy).
   */
  baseUrl: string;
  /** The device token from pairing. Leave out when a proxy adds it. */
  token?: string | null;
  /** Default: the global `fetch`. */
  fetch?: FetchLike;
  /** Merged into every request, e.g. `{ credentials: "include" }` for a session cookie. */
  init?: RequestInit;
}

type Query = Record<string, string | number | undefined>;

/** Encodes with %20 for spaces, as the hub expects (it does not read `+` as a space). */
function queryString(q: Query | undefined): string {
  if (!q) return "";
  const parts = Object.entries(q)
    .filter((kv): kv is [string, string | number] => kv[1] !== undefined)
    .map(([k, v]) => `${encodeURIComponent(k)}=${encodeURIComponent(String(v))}`);
  return parts.length ? `?${parts.join("&")}` : "";
}

const seg = (id: string | number): string => encodeURIComponent(String(id));

export class HubClient {
  readonly baseUrl: string;
  private token: string | null;
  private readonly fetchFn: FetchLike;
  private readonly init: RequestInit;

  constructor(options: HubClientOptions) {
    this.baseUrl = options.baseUrl.replace(/\/+$/, "");
    this.token = options.token ?? null;
    if (!options.fetch && typeof globalThis.fetch !== "function") {
      throw new HubError("no fetch: pass one in HubClientOptions.fetch");
    }
    // Calling an unbound global fetch throws "Illegal invocation" in browsers.
    this.fetchFn = options.fetch ?? ((input, init) => globalThis.fetch(input, init));
    this.init = options.init ?? {};
  }

  /** Changes the token, e.g. after pairing. */
  setToken(token: string | null): void {
    this.token = token;
  }

  // MARK: Transport

  /** Sends a request and returns the response, throwing a typed error for any non-2xx status. */
  async request(
    method: string,
    path: string,
    options: { query?: Query; json?: unknown; body?: Body; contentType?: string; accept?: string; signal?: AbortSignal; auth?: boolean } = {},
  ): Promise<Response> {
    const headers = new Headers(this.init.headers);
    if (options.auth !== false && this.token) headers.set("Authorization", `Bearer ${this.token}`);
    if (options.accept) headers.set("Accept", options.accept);
    let body: Body | undefined = options.body;
    if (options.json !== undefined) {
      body = JSON.stringify(options.json);
      headers.set("Content-Type", "application/json");
    } else if (options.contentType) {
      headers.set("Content-Type", options.contentType);
    }
    const init: RequestInit = { ...this.init, method, headers };
    if (body !== undefined) init.body = body;
    if (options.signal) init.signal = options.signal;
    // A streamed body needs half-duplex in browsers and Node.
    if (typeof ReadableStream !== "undefined" && body instanceof ReadableStream) {
      (init as RequestInit & { duplex: string }).duplex = "half";
    }
    let res: Response;
    try {
      res = await this.fetchFn(`${this.baseUrl}${path}${queryString(options.query)}`, init);
    } catch (cause) {
      if (options.signal?.aborted) throw cause;
      throw new HubNetworkError(`could not reach the hub: ${String((cause as Error)?.message ?? cause)}`, { cause });
    }
    if (!res.ok) throw errorFromResponse(res.status, await res.text().catch(() => ""));
    return res;
  }

  /** Sends a request and parses the JSON reply. */
  async json<T>(method: string, path: string, options: Parameters<HubClient["request"]>[2] = {}): Promise<T> {
    const res = await this.request(method, path, options);
    const text = await res.text();
    try {
      return JSON.parse(text) as T;
    } catch (cause) {
      throw new HubProtocolError(`${method} ${path}: the reply is not JSON`, { cause });
    }
  }

  // MARK: Health and pairing (no token)

  /** `GET /v1/health`. Needs no token. */
  health(signal?: AbortSignal): Promise<HealthReply> {
    return this.json("GET", "/v1/health", { auth: false, ...(signal && { signal }) });
  }

  /**
   * `POST /v1/pair` with the long (QR) or short (typed) code. Throws
   * `HubForbiddenError` for a bad, used, expired or voided code and
   * `HubBadRequestError` for a bad device name. Does not store the token:
   * call `setToken` (and keep it somewhere safe).
   */
  async pair(body: PairRequest): Promise<PairReply> {
    const reply = await this.json<PairReply>("POST", "/v1/pair", { json: body, auth: false });
    if (typeof reply.token !== "string" || !/^[0-9a-f]{64}$/i.test(reply.token) || typeof reply.deviceId !== "string") {
      throw new HubProtocolError("the pairing reply has no token");
    }
    return reply;
  }

  /** `POST /v1/pairing-codes`: a new QR URL and short code for another device. */
  createPairingCode(): Promise<PairingCodeReply> {
    return this.json("POST", "/v1/pairing-codes");
  }

  // MARK: State and commands

  /** `GET /v1/state`. */
  state(signal?: AbortSignal): Promise<HubState> {
    return this.json("GET", "/v1/state", signal ? { signal } : {});
  }

  /**
   * `GET /v1/events`: the state on connect and after each change, plus
   * keepalives every 15 s of quiet. Ends when the hub closes the stream;
   * reconnecting is the caller's job (or use `watchState`). The transport's
   * fetch must stream `Response.body` (in Expo, `expo/fetch`).
   */
  async *events(signal?: AbortSignal): AsyncGenerator<HubEvent, void, undefined> {
    const res = await this.request("GET", "/v1/events", { accept: "text/event-stream", ...(signal && { signal }) });
    if (!res.body) {
      throw new HubProtocolError("this fetch does not stream response bodies; the events stream needs one that does");
    }
    yield* hubEventsFrom(readServerSentEvents(res.body, signal));
  }

  /** `POST /v1/commands`. Direct control answers `HubConflictError` (409) in shadow mode. */
  command(command: HubCommand): Promise<OkReply> {
    return this.json("POST", "/v1/commands", { json: command });
  }

  // MARK: Sounds

  /** `POST /v1/sounds?name=`: adds a custom alarm tone from an audio file (at most 25 MB). */
  addSound(name: string, audio: Body, contentType = "application/octet-stream"): Promise<SoundReply> {
    return this.json("POST", "/v1/sounds", { query: { name }, body: audio, contentType });
  }

  /** `PATCH /v1/sounds/<id>`. */
  renameSound(id: string, name: string): Promise<SoundReply> {
    return this.json("PATCH", `/v1/sounds/${seg(id)}`, { json: { name } });
  }

  /** `DELETE /v1/sounds/<id>`. */
  deleteSound(id: string): Promise<OkReply> {
    return this.json("DELETE", `/v1/sounds/${seg(id)}`);
  }

  // MARK: Presence

  /** `POST /v1/presence/calibrate`: "the bed is empty, calibrate now". */
  calibratePresence(side: Side | "both" = "both"): Promise<PresenceView> {
    return this.json("POST", "/v1/presence/calibrate", { json: { side } });
  }

  /** `POST /v1/presence/labels`. */
  async addPresenceLabel(label: NewPresenceLabel): Promise<PresenceLabel> {
    return (await this.json<{ label: PresenceLabel }>("POST", "/v1/presence/labels", { json: label })).label;
  }

  /** `GET /v1/presence/labels`, newest first. */
  async presenceLabels(query: PresenceLabelsQuery = {}): Promise<PresenceLabel[]> {
    return (await this.json<{ labels: PresenceLabel[] }>("GET", "/v1/presence/labels", { query: { ...query } })).labels;
  }

  /** `GET /v1/presence/labels.txt`: `<unix secs> <side> <in|out>` lines, oldest first. */
  async presenceLabelsText(): Promise<string> {
    return (await this.request("GET", "/v1/presence/labels.txt")).text();
  }

  /** `DELETE /v1/presence/labels/<id>`: the removed label. */
  async deletePresenceLabel(id: number): Promise<PresenceLabel> {
    return (await this.json<{ removed: PresenceLabel }>("DELETE", `/v1/presence/labels/${seg(id)}`)).removed;
  }

  // MARK: Storage, sessions and metrics

  /** `GET /v1/storage`. */
  storage(): Promise<StorageReply> {
    return this.json("GET", "/v1/storage");
  }

  /** `GET /v1/export`: the SQLite database. Read it with `.blob()` or `.body`. */
  exportDatabase(signal?: AbortSignal): Promise<Response> {
    return this.request("GET", "/v1/export", signal ? { signal } : {});
  }

  /** `GET /v1/sessions`, newest first. */
  async sessions(query: SessionsQuery = {}): Promise<Session[]> {
    const { deleted, ...rest } = query;
    const q = { ...rest, ...(deleted !== undefined && { deleted: String(deleted) }) };
    return (await this.json<{ sessions: Session[] }>("GET", "/v1/sessions", { query: q })).sessions;
  }

  /**
   * `PATCH /v1/sessions/<id>`: flips night and nap, moves the in and out
   * times or brings a deleted session back. The session as it is now.
   * `HubConflictError` (409) when the time overlaps another session.
   */
  async editSession(id: number, edit: SessionEdit): Promise<Session> {
    return (await this.json<{ session: Session }>("PATCH", `/v1/sessions/${seg(id)}`, { json: edit })).session;
  }

  /** `DELETE /v1/sessions/<id>`: marks it deleted; the hub keeps the row. `editSession(id, { deleted: false })` brings it back. */
  async deleteSession(id: number): Promise<Session> {
    return (await this.json<{ session: Session }>("DELETE", `/v1/sessions/${seg(id)}`)).session;
  }

  /** `GET /v1/sessions/settings`: the rules, the bed-mode setting and how the last rebuild went. 404 on hubs before 2026-12-11. */
  sessionSettings(signal?: AbortSignal): Promise<SessionSettingsReply> {
    return this.json("GET", "/v1/sessions/settings", signal ? { signal } : {});
  }

  /** `PUT /v1/sessions/settings`: changes only the fields sent. `rebuild.running` is true when the change started a rebuild. */
  setSessionSettings(change: SessionSettingsChange): Promise<SessionSettingsReply> {
    return this.json("PUT", "/v1/sessions/settings", { json: change });
  }

  /** `POST /v1/sessions/rebuild` (202). `HubConflictError` (409) while one is running. Poll `sessionSettings` for the result. */
  rebuildSessions(): Promise<SessionSettingsReply> {
    return this.json("POST", "/v1/sessions/rebuild");
  }

  /** `GET /v1/sessions/<id>` with its points. */
  session(id: number): Promise<SessionReply> {
    return this.json("GET", `/v1/sessions/${seg(id)}`);
  }

  /** `GET /v1/metrics`: 10 s points, at most 36 h. */
  metrics(query: MetricsQuery): Promise<MetricsReply> {
    return this.json("GET", "/v1/metrics", { query: { ...query } });
  }

  /**
   * `GET /v1/raw`: the raw-data feed as a streamed `text/plain` response,
   * until the caller aborts. Parse its lines with `parseRawLine`.
   */
  raw(options: { after?: number; epoch?: string; signal?: AbortSignal } = {}): Promise<Response> {
    const { after, epoch, signal } = options;
    return this.request("GET", "/v1/raw", { query: { after, epoch }, ...(signal && { signal }) });
  }

  // MARK: MQTT

  /** `GET /v1/mqtt`. The password is never returned. */
  mqtt(): Promise<MqttSettings> {
    return this.json("GET", "/v1/mqtt");
  }

  /** `PUT /v1/mqtt`: changes only the fields sent. */
  setMqtt(change: MqttChange): Promise<MqttSettings> {
    return this.json("PUT", "/v1/mqtt", { json: change });
  }

  // MARK: Devices

  /** `GET /v1/devices`. */
  devices(): Promise<DevicesReply> {
    return this.json("GET", "/v1/devices");
  }

  /** `DELETE /v1/devices/<id>`: its token stops working at once. */
  removeDevice(id: string): Promise<OkReply> {
    return this.json("DELETE", `/v1/devices/${seg(id)}`);
  }

  // MARK: Eight Sleep import

  /** `POST /v1/imports/eight-sleep`: at most 60 nights; all or none are stored. */
  async importEightSleep(body: ImportRequest): Promise<number> {
    return (await this.json<{ saved: number }>("POST", "/v1/imports/eight-sleep", { json: body })).saved;
  }

  /** `GET /v1/imports/eight-sleep`. */
  eightSleepImports(): Promise<ImportsReply> {
    return this.json("GET", "/v1/imports/eight-sleep");
  }

  /** `GET /v1/imports/eight-sleep/<profile id>`, most recent first. */
  async eightSleepNights(profileId: string, query: ImportedNightsQuery = {}): Promise<ImportedNight[]> {
    const path = `/v1/imports/eight-sleep/${seg(profileId)}`;
    return (await this.json<{ nights: ImportedNight[] }>("GET", path, { query: { ...query } })).nights;
  }

  /** `DELETE /v1/imports/eight-sleep/<profile id>`: how many nights were removed. */
  async deleteEightSleepNights(profileId: string): Promise<number> {
    return (await this.json<{ removed: number }>("DELETE", `/v1/imports/eight-sleep/${seg(profileId)}`)).removed;
  }

  // MARK: Updates

  /** `GET /v1/update`. */
  updateStatus(): Promise<UpdateStatus> {
    return this.json("GET", "/v1/update");
  }

  /** `PUT /v1/update/package`: the release binary (at most 48 MB). Check the reply's `sha256`. */
  uploadUpdatePackage(binary: Body): Promise<UpdatePackage> {
    return this.json("PUT", "/v1/update/package", { body: binary, contentType: "application/octet-stream" });
  }

  /**
   * `POST /v1/update/install` (202). Pass the manifest text exactly as
   * downloaded; an object is re-serialised, which also works since the hub
   * checks the signed fields, not the bytes.
   */
  installUpdate(manifest: string | ReleaseManifest): Promise<UpdateSwitching> {
    const body = typeof manifest === "string" ? manifest : JSON.stringify(manifest);
    return this.json("POST", "/v1/update/install", { body, contentType: "application/json" });
  }

  /** `POST /v1/update/rollback` (202). */
  rollbackUpdate(): Promise<UpdateSwitching> {
    return this.json("POST", "/v1/update/rollback");
  }

  /** `POST /v1/update/channel`: the update status. */
  setUpdateChannel(channel: UpdateChannel): Promise<UpdateStatus> {
    return this.json("POST", "/v1/update/channel", { json: { channel } });
  }

  // MARK: Admin

  /** `GET /v1/logs`: the last `lines` journal lines (1-2000, default 200). */
  logs(lines?: number): Promise<LogsReply> {
    return this.json("GET", "/v1/logs", { query: { lines } });
  }

  /** `POST /v1/restart` (202): restarts the hub program about 2 s later. */
  restart(): Promise<RestartReply> {
    return this.json("POST", "/v1/restart");
  }
}

/** One parsed line of the `/v1/raw` feed. */
export type RawLine =
  | { kind: "header"; epoch: string; oldest: number; next: number; gap: boolean }
  | { kind: "gap"; from: number; to: number }
  | { kind: "record"; seq: number; atMs: number; subject: string; payloadHex: string }
  | { kind: "keepalive" }
  | { kind: "other"; text: string };

/** Parses one line of `/v1/raw` (without its line end). */
export function parseRawLine(line: string): RawLine {
  if (line.startsWith(":")) return { kind: "keepalive" };
  let m = /^# bedussi-raw epoch=(\S+) oldest=(\d+) next=(\d+) gap=([01])$/.exec(line);
  if (m) return { kind: "header", epoch: m[1]!, oldest: Number(m[2]), next: Number(m[3]), gap: m[4] === "1" };
  m = /^# gap from=(\d+) to=(\d+)$/.exec(line);
  if (m) return { kind: "gap", from: Number(m[1]), to: Number(m[2]) };
  m = /^(\d+) (\d+) (\S+) ([0-9a-fA-F]*)$/.exec(line);
  if (m) return { kind: "record", seq: Number(m[1]), atMs: Number(m[2]), subject: m[3]!, payloadHex: m[4]! };
  return { kind: "other", text: line };
}
