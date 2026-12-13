// The tool handlers end to end through an MCP client, against a fake fetch.

import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { InMemoryTransport } from "@modelcontextprotocol/sdk/inMemory.js";
import { HubClient, type FetchLike, type HubCommand } from "@bedussi/hub-client";
import { describe, expect, it } from "vitest";
import { ALARM_ID, PROFILE_ID, state } from "../../hub-client/test/fixtures/state.js";
import { NotPairedError, createServer } from "../src/tools.js";
import { PinMismatchError } from "../src/pin.js";

interface Req {
  method: string;
  url: string;
  body: unknown;
  auth: string | null;
}

function fakeHub(handler?: (req: Req) => Response | Error | undefined) {
  const requests: Req[] = [];
  const fetch: FetchLike = async (url, init = {}) => {
    const req: Req = {
      method: init.method ?? "GET",
      url,
      body: typeof init.body === "string" ? JSON.parse(init.body) : undefined,
      auth: new Headers(init.headers).get("Authorization"),
    };
    requests.push(req);
    const custom = handler?.(req);
    if (custom instanceof Error) throw custom;
    if (custom) return custom;
    if (url.endsWith("/v1/health")) return Response.json({ ok: true, name: "eight-pod", version: "0.1.0", mode: "control" });
    if (url.endsWith("/v1/state")) return Response.json(structuredClone(state));
    if (url.endsWith("/v1/commands")) return Response.json({ ok: true });
    return Response.json({ error: "not found" }, { status: 404 });
  };
  const hub = new HubClient({ baseUrl: "https://192.168.1.50:8790", token: "a".repeat(64), fetch });
  return { hub, requests, commands: () => requests.filter((r) => r.url.endsWith("/v1/commands")).map((r) => r.body as HubCommand) };
}

async function connect(client: () => HubClient) {
  const server = createServer({ client, hubLabel: () => "eight-pod (192.168.1.50:8790)" });
  const [a, b] = InMemoryTransport.createLinkedPair();
  await server.connect(a);
  const mcp = new Client({ name: "test", version: "0" });
  await mcp.connect(b);
  const call = async (name: string, args: Record<string, unknown> = {}) => {
    const res = (await mcp.callTool({ name, arguments: args })) as { isError?: boolean; content: Array<{ text: string }> };
    const text = res.content[0]?.text ?? "";
    let value: unknown = text;
    try {
      value = JSON.parse(text);
    } catch {
      // A plain error message.
    }
    return { isError: res.isError === true, text, value: value as any };
  };
  return { mcp, call };
}

describe("tool list", () => {
  it("marks reads read-only and bed actions destructive, with a warning", async () => {
    const { hub } = fakeHub();
    const { mcp } = await connect(() => hub);
    const { tools } = await mcp.listTools();
    const byName = new Map(tools.map((t) => [t.name, t]));
    for (const name of ["get_health", "get_state", "list_profiles", "list_alarms", "list_sounds", "list_elevation_presets"]) {
      expect(byName.get(name)?.annotations?.readOnlyHint, name).toBe(true);
    }
    const acting = tools.filter((t) => !t.annotations?.readOnlyHint);
    expect(acting.map((t) => t.name).sort()).toEqual(
      [
        "apply_elevation_preset", "cancel_nap", "cool_fast", "move_base", "play_sound", "set_alarm", "set_profile_paused",
        "set_side_power", "set_side_temperature", "set_volume", "snooze_alarm", "start_nap", "stop_alarm", "stop_sound",
      ].sort(),
    );
    for (const t of acting) {
      expect(t.annotations?.destructiveHint, t.name).toBe(true);
      expect(t.description, t.name).toContain("Acts on the real bed immediately");
    }
    for (const t of tools) expect(t.name).toMatch(/^[a-z]+(_[a-z]+)*$/);
  });
});

describe("reads", () => {
  it("get_state summarises both sides with °C and °F", async () => {
    const { hub, requests } = fakeHub();
    const { call } = await connect(() => hub);
    const { isError, value } = await call("get_state");
    expect(isError).toBe(false);
    expect(value.hub.mode).toBe("control");
    expect(value.left).toMatchObject({ power: "on", targetLevel: -20, targetTemp: { c: 24.6, f: 76.3 }, inBed: { state: "in" } });
    expect(value.left.running).toEqual({ stage: "alarm", profile: "Alex" });
    expect(value.right.power).toBe("off");
    expect(value.room.temp).toEqual({ c: 25, f: 76.9 });
    expect(value.audio.playing).toEqual({ id: "ocean", name: "Ocean" });
    expect(value.elevation.presets).toEqual(["Flat", "Sleep"]);
    expect(value.activeAlarms[0]).toMatchObject({ alarmId: ALARM_ID, profile: "Alex", sides: ["left"] });
    expect(value.left.nextAlarm).toMatch(/^\d{4}-\d{2}-\d{2} \d{2}:\d{2} Europe\/London$/);
    expect(requests[0]?.auth).toBe(`Bearer ${"a".repeat(64)}`);
  });

  it("list_alarms flattens profiles' alarms", async () => {
    const { hub } = fakeHub();
    const { call } = await connect(() => hub);
    const { value } = await call("list_alarms");
    expect(value.alarms).toEqual([
      expect.objectContaining({ profile: "Alex", alarmId: ALARM_ID, time: "07:00", days: ["mon", "tue", "wed", "thu", "fri"], enabled: true, sound: "Awaken" }),
    ]);
  });

  it("list_profiles follows the first enabled routine on each evening", async () => {
    const profile = state.profiles[0]!;
    const late = { id: "late", weekdays: [6], bedtime: { minutes: 30 } };
    const disabled = { ...late, id: "disabled", isEnabled: false };
    const routines = [
      disabled,
      { ...late, bedtimeLevel: -20, basePresetID: profile.base!.bedtimePresetID!.toLowerCase(), audio: { soundID: "ocean", minutes: 0 } },
      { id: "early", weekdays: [6, 7], bedtime: { minutes: 1260 } },
      { ...late, id: "overlap" },
    ];
    const profiles = [routines, [], [disabled], [{ ...late, weekdays: [] }], [late]].map((list) => ({ ...profile, routines: list }));
    const { hub } = fakeHub(() => Response.json({ ...state, profiles }));
    const { call } = await connect(() => hub);
    const result = (await call("list_profiles")).value.profiles;
    expect(result[0]).toMatchObject({
      bedtime: null,
      elevationAtBedtime: null,
      routines: [
        { evenings: ["fri"], bedtime: "00:30", nextMorning: true, bedtimeLevel: -20, elevationAtBedtime: "Sleep", audio: { sound: "Ocean", minutes: 0 } },
        { evenings: ["sat"], bedtime: "21:00", nextMorning: false, bedtimeLevel: 0, elevationAtBedtime: null, audio: null },
      ],
    });
    for (const off of result.slice(1, 4)) {
      expect(off).toMatchObject({ routines: [], bedtime: null, elevationAtBedtime: null });
    }
    expect(result[4]).toMatchObject({ bedtime: "00:30", elevationAtBedtime: null });
  });

  it("list_profiles, list_sounds, list_elevation_presets and get_health", async () => {
    const { hub } = fakeHub();
    const { call } = await connect(() => hub);
    expect((await call("list_profiles")).value.profiles[0]).toMatchObject({ id: PROFILE_ID, name: "Alex", bedtime: "22:00", elevationAtBedtime: "Sleep" });
    expect((await call("list_sounds")).value.alarmTones).toContainEqual({ id: "custom-1a2b3c4d", name: "Birdsong", custom: true });
    expect((await call("list_elevation_presets")).value.presets[1]).toMatchObject({ name: "Sleep", head: 8, feet: 4 });
    expect((await call("get_health")).value).toMatchObject({ ok: true, mode: "control" });
  });

  it("serves bedussi://state", async () => {
    const { hub } = fakeHub();
    const { mcp } = await connect(() => hub);
    const res = await mcp.readResource({ uri: "bedussi://state" });
    expect(JSON.parse((res.contents[0] as { text: string }).text).left.power).toBe("on");
  });
});

describe("actions", () => {
  it("maps each tool to one command", async () => {
    const { hub, commands } = fakeHub();
    const { call } = await connect(() => hub);
    await call("set_side_temperature", { side: "left", level: -30 });
    await call("set_side_power", { side: "both", on: false });
    await call("cool_fast", { side: "right", minutes: 15 });
    await call("start_nap", { profile: "alex", minutes: 20 });
    await call("cancel_nap", { profile: PROFILE_ID });
    await call("stop_alarm", {});
    await call("stop_alarm", { alarmId: ALARM_ID });
    await call("snooze_alarm", { alarmId: ALARM_ID, minutes: 5 });
    await call("move_base", { head: 10, feet: 5 });
    await call("apply_elevation_preset", { preset: "flat" });
    await call("play_sound", { id: "ocean", minutes: 30 });
    await call("stop_sound");
    await call("set_volume", { volume: 40 });
    expect(commands()).toEqual([
      { type: "setLevel", zone: "left", level: -30 },
      { type: "setPower", zone: "both", isOn: false },
      { type: "coolFast", zone: "right", minutes: 15 },
      { type: "startNap", profileId: PROFILE_ID, minutes: 20 },
      { type: "cancelNap", profileId: PROFILE_ID },
      { type: "stopAlarm" },
      { type: "stopAlarm", alarmId: ALARM_ID },
      { type: "snoozeAlarm", alarmId: ALARM_ID, minutes: 5 },
      { type: "moveBase", head: 10, feet: 5 },
      { type: "moveBase", head: 0, feet: 0 },
      { type: "playSound", id: "ocean", minutes: 30 },
      { type: "stopSound" },
      { type: "setVolume", volume: 40 },
    ]);
  });

  it("set_alarm saves the whole profile with only that alarm changed", async () => {
    const { hub, commands } = fakeHub();
    const { call } = await connect(() => hub);
    const res = await call("set_alarm", { profile: "Alex", time: "6:45", days: ["sat", "sun"], enabled: false });
    expect(res.isError).toBe(false);
    const [cmd] = commands();
    expect(cmd?.type).toBe("saveProfile");
    const saved = (cmd as Extract<HubCommand, { type: "saveProfile" }>).profile;
    const original = state.profiles[0]!;
    expect(saved).toEqual({
      ...original,
      alarms: [{ ...original.alarms[0]!, time: { minutes: 405 }, weekdays: [1, 7], isEnabled: false }],
    });
  });

  it("set_profile_paused changes only isPaused", async () => {
    const { hub, commands } = fakeHub();
    const { call } = await connect(() => hub);
    await call("set_profile_paused", { profile: "Alex", paused: true });
    expect(commands()[0]).toEqual({ type: "saveProfile", profile: { ...state.profiles[0], isPaused: true } });
  });

  it("refuses out-of-range input without calling the hub", async () => {
    const { hub, requests } = fakeHub();
    const { call } = await connect(() => hub);
    for (const [name, args] of [
      ["set_side_temperature", { side: "left", level: 101 }],
      ["set_side_temperature", { side: "middle", level: 0 }],
      ["cool_fast", { side: "left", minutes: 241 }],
      ["move_base", { head: 46, feet: 0 }],
      ["move_base", { head: 0, feet: -1 }],
      ["set_volume", { volume: 101 }],
      ["snooze_alarm", { alarmId: "x", minutes: 31 }],
      ["play_sound", { id: "ocean", minutes: 0 }],
      ["start_nap", { profile: "Alex", minutes: 241 }],
    ] as const) {
      expect((await call(name, args)).isError, `${name} ${JSON.stringify(args)}`).toBe(true);
    }
    expect(requests).toHaveLength(0);
  });

  it("names the profiles when one is unknown, without sending a command", async () => {
    const { hub, commands } = fakeHub();
    const { call } = await connect(() => hub);
    const res = await call("start_nap", { profile: "Sam", minutes: 10 });
    expect(res).toMatchObject({ isError: true, text: 'No profile called "Sam". Profiles on the hub: Alex.' });
    expect((await call("set_alarm", { profile: "Alex", time: "25:00" })).isError).toBe(true);
    expect((await call("set_alarm", { profile: "Alex" })).text).toContain("Nothing to change");
    expect(commands()).toHaveLength(0);
  });
});

describe("errors", () => {
  it("turns hub errors into plain messages", async () => {
    const { hub } = fakeHub((req) =>
      req.url.endsWith("/v1/commands") ? Response.json({ error: "direct control needs control mode" }, { status: 409 }) : undefined,
    );
    const { call } = await connect(() => hub);
    const res = await call("set_side_power", { side: "left", on: true });
    expect(res).toEqual({ isError: true, text: "The hub refused this right now (409): direct control needs control mode.", value: expect.anything() });
    expect(res.text).not.toMatch(/\n\s+at /);
  });

  it("says when the token was revoked", async () => {
    const { hub } = fakeHub(() => Response.json({ error: "unauthorized" }, { status: 401 }));
    const { call } = await connect(() => hub);
    expect((await call("get_state")).text).toContain("Pair again");
  });

  it("says when the certificate does not match the pin", async () => {
    const pin = new PinMismatchError("a".repeat(64), "b".repeat(64));
    const { hub } = fakeHub(() => new TypeError("fetch failed", { cause: pin }));
    const { call } = await connect(() => hub);
    const { isError, text } = await call("get_state");
    expect(isError).toBe(true);
    expect(text).toMatch(/^Refused to talk to eight-pod \(192\.168\.1\.50:8790\): the hub's certificate \(bbbbbbbb\.\.\.\) does not match/);
  });

  it("says when the hub can't be reached", async () => {
    const { hub } = fakeHub(() => new TypeError("fetch failed", { cause: new Error("connect ECONNREFUSED 192.168.1.50:8790") }));
    const { call } = await connect(() => hub);
    expect((await call("get_state")).text).toBe(
      "Couldn't reach eight-pod (192.168.1.50:8790) (connect ECONNREFUSED 192.168.1.50:8790). Check that it is on and on this network.",
    );
  });

  it("says how to pair when there is no pairing", async () => {
    const { call } = await connect(() => {
      throw new NotPairedError("Not paired with a hub yet. Run: bedussi-mcp pair '<bedussi://pair?... URL>'");
    });
    expect((await call("get_state")).text).toContain("bedussi-mcp pair");
  });
});
