import { describe, expect, it } from "vitest";
import {
  HubBadGatewayError,
  HubBadRequestError,
  HubClient,
  HubConflictError,
  HubForbiddenError,
  HubNetworkError,
  HubNotFoundError,
  HubProtocolError,
  HubServerError,
  HubUnauthorizedError,
  errorFromResponse,
  parseRawLine,
  type HubCommand,
} from "../src/index.js";
import { fakeFetch, jsonResponse } from "./fake-fetch.js";
import { CODE, TOKEN, devices, health, logs, metrics, mqtt, pairingCode, session, sessionSettings, switching, updateStatus } from "./fixtures/replies.js";
import { PROFILE_ID, state } from "./fixtures/state.js";

const BASE = "https://192.0.2.50:8790";

function client(...answers: Parameters<typeof fakeFetch>) {
  const f = fakeFetch(...answers);
  return { hub: new HubClient({ baseUrl: `${BASE}/`, token: TOKEN, fetch: f.fetch }), requests: f.requests };
}

describe("HubClient", () => {
  it("gets health without the token", async () => {
    const { hub, requests } = client(jsonResponse(200, health));
    await expect(hub.health()).resolves.toEqual(health);
    expect(requests[0]!.url).toBe(`${BASE}/v1/health`);
    expect(requests[0]!.headers.get("Authorization")).toBeNull();
  });

  it("pairs with a long or short code and checks the reply", async () => {
    const reply = { deviceId: "d-3", token: TOKEN };
    const { hub, requests } = client(jsonResponse(200, reply), jsonResponse(200, reply));
    await expect(hub.pair({ code: CODE, deviceName: "Phone A" })).resolves.toEqual(reply);
    await hub.pair({ code: "123456", deviceName: "Phone A" });
    expect(requests[0]!.method).toBe("POST");
    expect(requests[0]!.url).toBe(`${BASE}/v1/pair`);
    expect(requests[0]!.headers.get("Content-Type")).toBe("application/json");
    expect(requests[0]!.headers.get("Authorization")).toBeNull();
    expect(JSON.parse(requests[1]!.body!)).toEqual({ code: "123456", deviceName: "Phone A" });
  });

  it("maps pairing failures to typed errors", async () => {
    const { hub } = client(
      jsonResponse(403, { error: "invalid or expired pairing code" }),
      jsonResponse(400, { error: "deviceName must be 1 to 64 printable characters" }),
      jsonResponse(200, { deviceId: "d-3" }),
    );
    const bad = await hub.pair({ code: CODE, deviceName: "x" }).catch((e: unknown) => e);
    expect(bad).toBeInstanceOf(HubForbiddenError);
    expect((bad as HubForbiddenError).status).toBe(403);
    expect((bad as HubForbiddenError).detail).toBe("invalid or expired pairing code");
    await expect(hub.pair({ code: CODE, deviceName: "" })).rejects.toBeInstanceOf(HubBadRequestError);
    await expect(hub.pair({ code: CODE, deviceName: "x" })).rejects.toBeInstanceOf(HubProtocolError);
  });

  it("sends the bearer token and reads the state", async () => {
    const { hub, requests } = client(jsonResponse(200, state));
    const s = await hub.state();
    expect(s.hub.mode).toBe("control");
    expect(s.profiles[0]!.alarms[0]!.soundID).toBe("awaken");
    expect(requests[0]!.headers.get("Authorization")).toBe(`Bearer ${TOKEN}`);
  });

  it("posts commands as JSON", async () => {
    const commands: HubCommand[] = [
      { type: "setLevel", zone: "left", level: -20 },
      { type: "snoozeAlarm", alarmId: "W1", minutes: 9 },
      { type: "previewAlarm", zone: "left", vibrationPattern: "double", seconds: 10 },
      { type: "setDailyPrime", enabled: true, time: { minutes: 840 } },
      { type: "setTapAction", zone: "both", gesture: "triple", action: { type: "warmer", steps: 1 } },
      { type: "saveProfile", profile: state.profiles[0]! },
    ];
    const { hub, requests } = client(...commands.map(() => jsonResponse(200, { ok: true })));
    for (const c of commands) await expect(hub.command(c)).resolves.toEqual({ ok: true });
    expect(requests.map((r) => [r.method, r.url])).toEqual(commands.map(() => ["POST", `${BASE}/v1/commands`]));
    expect(JSON.parse(requests[3]!.body!)).toEqual({ type: "setDailyPrime", enabled: true, time: { minutes: 840 } });
    expect(JSON.parse(requests[5]!.body!).profile.id).toBe(PROFILE_ID);
  });

  it("types command refusals", async () => {
    const { hub } = client(
      jsonResponse(409, { error: "shadow mode: Eight Sleep's software is running the bed, so this hub only reads" }),
      jsonResponse(502, { error: "frank has not reported its settings yet" }),
      jsonResponse(404, { error: "no such profile" }),
    );
    await expect(hub.command({ type: "setPower", zone: "both", isOn: true })).rejects.toBeInstanceOf(HubConflictError);
    await expect(hub.command({ type: "setLedBrightness", level: 30 })).rejects.toBeInstanceOf(HubBadGatewayError);
    await expect(hub.command({ type: "deleteProfile", id: "nope" })).rejects.toBeInstanceOf(HubNotFoundError);
  });

  it("throws HubUnauthorizedError on 401", async () => {
    const { hub } = client(jsonResponse(401, { error: "unauthorized" }));
    await expect(hub.state()).rejects.toBeInstanceOf(HubUnauthorizedError);
  });

  it("wraps transport failures and bad replies", async () => {
    const { hub } = client(new TypeError("fetch failed"), new Response("<html>", { status: 200 }));
    await expect(hub.state()).rejects.toBeInstanceOf(HubNetworkError);
    await expect(hub.state()).rejects.toBeInstanceOf(HubProtocolError);
  });

  it("encodes queries with %20 and leaves out unset values", async () => {
    const sound = { sound: { id: "custom-1a2b3c4d", name: "Bird song+1", symbol: "music.note", custom: true } };
    const { hub, requests } = client(
      jsonResponse(200, sound),
      jsonResponse(200, { sessions: [session.session] }),
      jsonResponse(200, metrics),
      jsonResponse(200, logs),
    );
    await hub.addSound("Bird song+1", new Uint8Array([1, 2, 3]));
    await hub.sessions({ side: "bed", from: "2026-12-01", limit: 10 });
    await hub.metrics({ fromMs: 1, toMs: 2 });
    await hub.logs();
    expect(requests[0]!.url).toBe(`${BASE}/v1/sounds?name=Bird%20song%2B1`);
    expect(requests[0]!.headers.get("Content-Type")).toBe("application/octet-stream");
    expect(requests[1]!.url).toBe(`${BASE}/v1/sessions?side=bed&from=2026-12-01&limit=10`);
    expect(requests[2]!.url).toBe(`${BASE}/v1/metrics?fromMs=1&toMs=2`);
    expect(requests[3]!.url).toBe(`${BASE}/v1/logs`);
  });

  it("covers the other routes", async () => {
    const label = { id: 7, side: "left", state: "in", atMs: 1796853600000, device: "d-1" };
    const { hub, requests } = client(
      jsonResponse(200, pairingCode),
      jsonResponse(200, devices),
      jsonResponse(200, { ok: true }),
      jsonResponse(200, state.presence),
      jsonResponse(200, { label }),
      jsonResponse(200, { labels: [label] }),
      new Response("1796853600 left in\n", { status: 200 }),
      jsonResponse(200, { removed: label }),
      jsonResponse(200, { retentionDays: 30, stats: { buckets: 1, oldestMs: null, newestMs: null, fileBytes: 4096 } }),
      jsonResponse(200, session),
      jsonResponse(200, mqtt),
      jsonResponse(200, mqtt),
      jsonResponse(200, { saved: 1 }),
      jsonResponse(200, { profiles: { [PROFILE_ID.toLowerCase()]: { nights: 1, first: "2026-12-07", last: "2026-12-07" } } }),
      jsonResponse(200, { nights: [] }),
      jsonResponse(200, { removed: 1 }),
      jsonResponse(200, updateStatus),
      jsonResponse(200, updateStatus.package),
      jsonResponse(202, switching),
      jsonResponse(202, { ...switching, kind: "rollback" }),
      jsonResponse(200, updateStatus),
      jsonResponse(202, { restarting: true, inSeconds: 2 }),
      jsonResponse(200, { ok: true }),
      jsonResponse(200, { sound: { id: "custom-1", name: "B", symbol: "music.note", custom: true } }),
      jsonResponse(200, { ok: true }),
      new Response("SQLite format 3", { status: 200 }),
    );
    expect((await hub.createPairingCode()).shortCode).toBe("123456");
    expect((await hub.devices()).you).toBe("d-1");
    await hub.removeDevice("d-2");
    expect((await hub.calibratePresence("left")).bedMode).toBe("twoSleepers");
    expect((await hub.addPresenceLabel({ side: "left", state: "in" })).id).toBe(7);
    expect(await hub.presenceLabels({ limit: 5 })).toHaveLength(1);
    expect(await hub.presenceLabelsText()).toContain("left in");
    expect((await hub.deletePresenceLabel(7)).id).toBe(7);
    expect((await hub.storage()).retentionDays).toBe(30);
    expect((await hub.session(12)).session.who).toBe("left");
    expect((await hub.mqtt()).status.state).toBe("connected");
    await hub.setMqtt({ username: null });
    expect(await hub.importEightSleep({ profileId: PROFILE_ID, nights: [{ day: "2026-12-07", presenceStartMs: 1, presenceEndMs: 2 }] })).toBe(1);
    expect(Object.keys((await hub.eightSleepImports()).profiles)).toHaveLength(1);
    expect(await hub.eightSleepNights(PROFILE_ID, { before: "2026-12-07" })).toEqual([]);
    expect(await hub.deleteEightSleepNights(PROFILE_ID)).toBe(1);
    expect((await hub.updateStatus()).last?.result).toBe("rolledBack");
    expect((await hub.uploadUpdatePackage(new Uint8Array(4))).size).toBe(4784360);
    expect((await hub.installUpdate('{"schema":1}')).switching).toBe(true);
    expect((await hub.rollbackUpdate()).kind).toBe("rollback");
    await hub.setUpdateChannel("nightly");
    expect((await hub.restart()).inSeconds).toBe(2);
    await hub.deleteSound("custom-1");
    await hub.renameSound("custom-1", "B");
    await hub.command({ type: "stopSound" });
    expect(await (await hub.exportDatabase()).text()).toBe("SQLite format 3");

    expect(requests.map((r) => `${r.method} ${r.url.slice(BASE.length)}`)).toEqual([
      "POST /v1/pairing-codes",
      "GET /v1/devices",
      "DELETE /v1/devices/d-2",
      "POST /v1/presence/calibrate",
      "POST /v1/presence/labels",
      "GET /v1/presence/labels?limit=5",
      "GET /v1/presence/labels.txt",
      "DELETE /v1/presence/labels/7",
      "GET /v1/storage",
      "GET /v1/sessions/12",
      "GET /v1/mqtt",
      "PUT /v1/mqtt",
      "POST /v1/imports/eight-sleep",
      "GET /v1/imports/eight-sleep",
      `GET /v1/imports/eight-sleep/${PROFILE_ID}?before=2026-12-07`,
      `DELETE /v1/imports/eight-sleep/${PROFILE_ID}`,
      "GET /v1/update",
      "PUT /v1/update/package",
      "POST /v1/update/install",
      "POST /v1/update/rollback",
      "POST /v1/update/channel",
      "POST /v1/restart",
      "DELETE /v1/sounds/custom-1",
      "PATCH /v1/sounds/custom-1",
      "POST /v1/commands",
      "GET /v1/export",
    ]);
    expect(requests[11]!.body).toBe('{"username":null}');
    expect(requests[18]!.body).toBe('{"schema":1}');
    expect(requests[18]!.headers.get("Content-Type")).toBe("application/json");
  });

  it("reads and changes the session settings and starts a rebuild", async () => {
    const changed = { ...sessionSettings, settings: { ...sessionSettings.settings, nightMinutes: 240 }, bedMode: "leftOnly", bedModeInUse: "leftOnly" };
    const running = { ...sessionSettings, rebuild: { ...sessionSettings.rebuild, running: true } };
    const { hub, requests } = client(
      jsonResponse(200, sessionSettings),
      jsonResponse(200, changed),
      jsonResponse(202, running),
      jsonResponse(409, { error: "a rebuild is already running" }),
      jsonResponse(400, { error: "nightMinutes must not be under shortestMinutes" }),
      jsonResponse(404, { error: "not found" }),
    );
    const got = await hub.sessionSettings();
    expect(got.settings).toEqual({ shortestMinutes: 15, nightMinutes: 180, longExitMinutes: 120, onChange: "forwardOnly" });
    expect([got.bedMode, got.bedModeInUse]).toEqual(["auto", "twoSleepers"]);
    expect(got.rebuild.last?.reason).toBe("settings");
    expect(got.rebuild.last?.protected).toBe(1);

    const after = await hub.setSessionSettings({ nightMinutes: 240, bedMode: "leftOnly" });
    expect(after.settings.nightMinutes).toBe(240);
    expect(after.bedModeInUse).toBe("leftOnly");
    expect((await hub.rebuildSessions()).rebuild.running).toBe(true);
    await expect(hub.rebuildSessions()).rejects.toBeInstanceOf(HubConflictError);
    const bad = await hub.setSessionSettings({ nightMinutes: 5 }).catch((e: unknown) => e);
    expect(bad).toBeInstanceOf(HubBadRequestError);
    expect((bad as HubBadRequestError).detail).toBe("nightMinutes must not be under shortestMinutes");
    // A hub from before the settings.
    await expect(hub.sessionSettings()).rejects.toBeInstanceOf(HubNotFoundError);

    expect(requests.map((r) => `${r.method} ${r.url.slice(BASE.length)}`)).toEqual([
      "GET /v1/sessions/settings",
      "PUT /v1/sessions/settings",
      "POST /v1/sessions/rebuild",
      "POST /v1/sessions/rebuild",
      "PUT /v1/sessions/settings",
      "GET /v1/sessions/settings",
    ]);
    // Only the fields sent, flat.
    expect(JSON.parse(requests[1]!.body!)).toEqual({ nightMinutes: 240, bedMode: "leftOnly" });
    expect(requests[1]!.headers.get("Content-Type")).toBe("application/json");
    expect(requests[2]!.body).toBeUndefined();
    expect(requests[2]!.headers.get("Authorization")).toBe(`Bearer ${TOKEN}`);
  });

  it("edits, deletes and brings back a session by hand", async () => {
    const s = session.session;
    const original = { kind: s.kind, inMs: s.inMs, outMs: s.outMs };
    const edited = { ...s, kind: "nap", outMs: s.outMs - 600000, edited: true, original };
    const { hub, requests } = client(
      jsonResponse(200, { session: edited }),
      jsonResponse(200, { session: { ...edited, deleted: true } }),
      jsonResponse(200, { sessions: [{ ...edited, deleted: true }] }),
      jsonResponse(200, { sessions: [] }),
      jsonResponse(200, { session: edited }),
      jsonResponse(409, { error: "overlaps session 13" }),
      jsonResponse(404, { error: "no such session" }),
    );
    const got = await hub.editSession(12, { kind: "nap", outMs: s.outMs - 600000 });
    expect([got.kind, got.edited, got.original]).toEqual(["nap", true, original]);
    expect((await hub.deleteSession(12)).deleted).toBe(true);
    expect((await hub.sessions({ side: "left", deleted: true }))[0]!.deleted).toBe(true);
    expect(await hub.sessions({ deleted: false })).toEqual([]);
    expect((await hub.editSession(12, { deleted: false })).deleted).toBe(false);
    const clash = await hub.editSession(12, { inMs: 1, outMs: 2 }).catch((e: unknown) => e);
    expect(clash).toBeInstanceOf(HubConflictError);
    expect((clash as HubConflictError).detail).toBe("overlaps session 13");
    await expect(hub.deleteSession(999)).rejects.toBeInstanceOf(HubNotFoundError);

    expect(requests.map((r) => `${r.method} ${r.url.slice(BASE.length)}`)).toEqual([
      "PATCH /v1/sessions/12",
      "DELETE /v1/sessions/12",
      "GET /v1/sessions?side=left&deleted=true",
      "GET /v1/sessions?deleted=false",
      "PATCH /v1/sessions/12",
      "PATCH /v1/sessions/12",
      "DELETE /v1/sessions/999",
    ]);
    expect(JSON.parse(requests[0]!.body!)).toEqual({ kind: "nap", outMs: s.outMs - 600000 });
    expect(requests[1]!.body).toBeUndefined();
    expect(JSON.parse(requests[4]!.body!)).toEqual({ deleted: false });
  });

  it("reads a state and sessions from a hub without the hand-edit fields", async () => {
    const { bedModeSetting: _, ...presence } = state.presence;
    const { edited: _e, deleted: _d, original: _o, ...old } = session.session;
    const { hub } = client(jsonResponse(200, { ...state, presence }), jsonResponse(200, { sessions: [old] }));
    expect((await hub.state()).presence.bedModeSetting).toBeUndefined();
    const [s] = await hub.sessions();
    expect([s!.edited, s!.deleted, s!.original]).toEqual([undefined, undefined, undefined]);
  });

  it("works same-origin with a cookie and no token", async () => {
    const f = fakeFetch(jsonResponse(200, state));
    const hub = new HubClient({ baseUrl: "", fetch: f.fetch, init: { credentials: "include", headers: { "X-Client": "web" } } });
    await hub.state();
    expect(f.requests[0]!.url).toBe("/v1/state");
    expect(f.requests[0]!.init.credentials).toBe("include");
    expect(f.requests[0]!.headers.get("X-Client")).toBe("web");
    expect(f.requests[0]!.headers.get("Authorization")).toBeNull();
    hub.setToken(TOKEN);
  });
});

describe("errorFromResponse", () => {
  it("reads the hub's error text, or the raw body", () => {
    const e = errorFromResponse(400, '{"error":"bad command: unknown variant"}');
    expect(e).toBeInstanceOf(HubBadRequestError);
    expect(e.detail).toBe("bad command: unknown variant");
    expect(e.message).toBe("hub answered 400: bad command: unknown variant");
    expect(errorFromResponse(500, "oops").detail).toBe("oops");
    expect(errorFromResponse(418, "")).toBeInstanceOf(HubServerError);
  });
});

describe("parseRawLine", () => {
  it("parses the raw feed's lines", () => {
    expect(parseRawLine("# bedussi-raw epoch=a1b2 oldest=10 next=42 gap=1")).toEqual({ kind: "header", epoch: "a1b2", oldest: 10, next: 42, gap: true });
    expect(parseRawLine("# gap from=10 to=20")).toEqual({ kind: "gap", from: 10, to: 20 });
    expect(parseRawLine("42 1796853600000 rawmem.frz.temp bf64ff")).toEqual({
      kind: "record", seq: 42, atMs: 1796853600000, subject: "rawmem.frz.temp", payloadHex: "bf64ff",
    });
    expect(parseRawLine(": keepalive")).toEqual({ kind: "keepalive" });
    expect(parseRawLine("??")).toEqual({ kind: "other", text: "??" });
  });
});
