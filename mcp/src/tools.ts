// The MCP server: tools that read the hub and tools that act on the bed.
// Every tool maps to one `/v1` route or one `HubCommand` (docs/API.md).

import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import type { CallToolResult } from "@modelcontextprotocol/sdk/types.js";
import {
  HubBadGatewayError,
  HubBadRequestError,
  HubConflictError,
  HubError,
  HubForbiddenError,
  HubHttpError,
  HubNetworkError,
  HubNotFoundError,
  HubNotImplementedError,
  HubProtocolError,
  HubTimeoutError,
  HubUnauthorizedError,
  HubUnavailableError,
  type HubClient,
  type HubCommand,
  type HubState,
  type Profile,
} from "@bedussi/hub-client";
import { z } from "zod";
import {
  WEEKDAY_NAMES,
  clockTime,
  parseClockTime,
  summarizeAlarms,
  summarizePresets,
  summarizeProfiles,
  summarizeSounds,
  summarizeState,
  weekdayNumbers,
} from "./summary.js";

export const VERSION = "0.1.0";

/** A problem with the tool's input that the hub never saw. */
export class ToolInputError extends Error {
  override readonly name = "ToolInputError";
}

/** No paired hub yet. */
export class NotPairedError extends Error {
  override readonly name = "NotPairedError";
}

export interface ServerDeps {
  /** The paired hub's client. Called per tool call; throw `NotPairedError` when there is none. */
  client: () => HubClient | Promise<HubClient>;
  /** For messages: "the hub at 192.168.1.50:8790". */
  hubLabel?: () => string;
}

const BED_WARNING = "Acts on the real bed immediately.";

const READ = { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false } as const;
const ACT = { readOnlyHint: false, destructiveHint: true, idempotentHint: false, openWorldHint: false } as const;
const ACT_IDEMPOTENT = { ...ACT, idempotentHint: true } as const;

function findCause(e: unknown, name: string): Error | null {
  let cur: unknown = e;
  for (let i = 0; i < 6 && cur && typeof cur === "object"; i++) {
    if ((cur as Error).name === name) return cur as Error;
    cur = (cur as { cause?: unknown }).cause;
  }
  return null;
}

/** One plain sentence for any error; never a stack trace. */
export function describeError(e: unknown, hubLabel = "the hub"): string {
  if (e instanceof ToolInputError || e instanceof NotPairedError) return e.message;
  if (e instanceof Error && e.name === "ConfigError") return e.message;
  const pin = findCause(e, "PinMismatchError");
  if (pin) {
    return `Refused to talk to ${hubLabel}: ${pin.message}. If the hub was reinstalled or reset, pair again with \`bedussi-mcp pair\`.`;
  }
  const detail = e instanceof HubHttpError && e.detail ? `: ${e.detail}` : "";
  if (e instanceof HubUnauthorizedError) {
    return "The hub no longer accepts this client's token (it was removed from the hub's devices). Pair again with `bedussi-mcp pair`.";
  }
  if (e instanceof HubConflictError) return `The hub refused this right now (409)${detail}.`;
  if (e instanceof HubBadRequestError) return `The hub rejected the request (400)${detail}.`;
  if (e instanceof HubNotFoundError) return `The hub doesn't know that (404)${detail}.`;
  if (e instanceof HubForbiddenError) return `The hub refused (403)${detail}.`;
  if (e instanceof HubNotImplementedError) return `This hub doesn't support that command yet; it may need an update${detail}.`;
  if (e instanceof HubBadGatewayError) return `The hub couldn't reach the bed's controller, the Base or the speaker (502)${detail}.`;
  if (e instanceof HubTimeoutError) return "The bed's controller didn't answer the hub within 10 s (504). Try again.";
  if (e instanceof HubUnavailableError) return "The hub's control thread isn't running (503).";
  if (e instanceof HubHttpError) return `The hub answered ${e.status}${detail}.`;
  if (e instanceof HubNetworkError) {
    const cause = (e.cause as Error | undefined)?.cause as Error | undefined;
    const why = cause?.message ?? (e.cause as Error | undefined)?.message ?? e.message;
    return `Couldn't reach ${hubLabel} (${why}). Check that it is on and on this network.`;
  }
  if (e instanceof HubProtocolError) return `${hubLabel} answered something that isn't the Bedussi API: ${e.message}.`;
  if (e instanceof HubError) return e.message;
  return `Unexpected error: ${e instanceof Error ? e.message : String(e)}`;
}

function json(value: unknown): CallToolResult {
  return { content: [{ type: "text", text: JSON.stringify(value, null, 2) }] };
}

function findProfile(state: HubState, ref: string): Profile {
  const key = ref.trim().toLowerCase();
  const profiles = state.profiles ?? [];
  const hit =
    profiles.find((p) => p.id.toLowerCase() === key) ?? profiles.find((p) => p.name.trim().toLowerCase() === key);
  if (!hit) {
    const names = profiles.map((p) => p.name).join(", ") || "none";
    throw new ToolInputError(`No profile called "${ref}". Profiles on the hub: ${names}.`);
  }
  return hit;
}

const sideSchema = z.enum(["left", "right", "both"]).describe("Which side of the bed: left, right or both (sides as you lie in bed).");
const profileSchema = z.string().min(1).describe("The profile's name or id (see list_profiles).");

export function createServer(deps: ServerDeps): McpServer {
  const server = new McpServer({ name: "bedussi", version: VERSION });
  const label = () => deps.hubLabel?.() ?? "the hub";

  const run = async (work: (hub: HubClient) => Promise<unknown>): Promise<CallToolResult> => {
    try {
      const hub = await deps.client();
      return json(await work(hub));
    } catch (e) {
      return { isError: true, content: [{ type: "text", text: describeError(e, label()) }] };
    }
  };

  const send = async (hub: HubClient, command: HubCommand, done: string) => {
    await hub.command(command);
    return { ok: true, done, sent: command };
  };

  // MARK: Reads

  server.registerTool(
    "get_health",
    {
      title: "Hub health",
      description: "Checks the hub answers: its name, software version and mode (control: Bedussi runs the bed; shadow: Eight Sleep's software does). Needs no pairing token.",
      annotations: READ,
    },
    () => run((hub) => hub.health()),
  );

  server.registerTool(
    "get_state",
    {
      title: "Bed state",
      description:
        "A compact summary of the whole bed: each side's power, target and current level, temperatures (°C and °F), who is in bed, the running schedule stage, Cool fast and alarm times; water, room, ringing or snoozed alarms, elevation (the adjustable Base) and audio (the Base speaker). Times are in the bed's time zone.",
      annotations: READ,
    },
    () => run(async (hub) => summarizeState(await hub.state())),
  );

  server.registerTool(
    "list_profiles",
    {
      title: "Sleep profiles",
      description:
        "Sleep profiles with side, paused/away, default levels, alarms, nap and enabled bedtime routines by evening. Each routine gives its start level, Base preset and audio (0 minutes plays until stopped). nextMorning means the bedtime falls after midnight. An empty list means no scheduled nights. Use the id or name with the profile tools.",
      annotations: READ,
    },
    () => run(async (hub) => summarizeProfiles(await hub.state())),
  );

  server.registerTool(
    "list_alarms",
    {
      title: "Alarms",
      description:
        "Every alarm in every profile (time, days, enabled, vibration, sound, thermal wake), the next alarm per side, and alarms ringing or snoozed now (their alarmId is what stop_alarm and snooze_alarm take).",
      annotations: READ,
    },
    () => run(async (hub) => summarizeAlarms(await hub.state())),
  );

  server.registerTool(
    "list_sounds",
    {
      title: "Sounds",
      description: "Soundscapes play_sound can play, alarm tones, and the speaker volume.",
      annotations: READ,
    },
    () => run(async (hub) => summarizeSounds(await hub.state())),
  );

  server.registerTool(
    "list_elevation_presets",
    {
      title: "Elevation presets",
      description: "The Base's saved positions (head and feet, in the Eight Sleep app's units) for apply_elevation_preset.",
      annotations: READ,
    },
    () => run(async (hub) => summarizePresets(await hub.state())),
  );

  // MARK: Temperature and power

  server.registerTool(
    "set_side_temperature",
    {
      title: "Set a side's temperature level",
      description: `${BED_WARNING} Sets the target level for a side: -100 (coldest) to 100 (warmest), 0 neutral; the iOS app's -10..+10 times 10, so +3 in the app is 30. The hub clamps it to its limits. Does not switch a side on (use set_side_power) and ends Cool fast there. Holds until the schedule's next phase. Control mode only (409 in shadow mode).`,
      inputSchema: { side: sideSchema, level: z.number().int().min(-100).max(100).describe("Level, -100..100.") },
      annotations: ACT_IDEMPOTENT,
    },
    ({ side, level }) => run((hub) => send(hub, { type: "setLevel", zone: side, level }, `Set ${side} to level ${level}.`)),
  );

  server.registerTool(
    "set_side_power",
    {
      title: "Switch a side on or off",
      description: `${BED_WARNING} Switches heating/cooling on or off for a side. On runs for 12 hours, starting at the profile's bedtime level if the side was off. Off stops it. Ends Cool fast there. Control mode only.`,
      inputSchema: { side: sideSchema, on: z.boolean().describe("true to switch on, false to switch off.") },
      annotations: ACT_IDEMPOTENT,
    },
    ({ side, on }) => run((hub) => send(hub, { type: "setPower", zone: side, isOn: on }, `Switched ${side} ${on ? "on" : "off"}.`)),
  );

  server.registerTool(
    "cool_fast",
    {
      title: "Cool fast",
      description: `${BED_WARNING} Runs a side at the coldest allowed level for 1-240 minutes, then back to the night's level (or off outside a night). Control mode only.`,
      inputSchema: { side: sideSchema, minutes: z.number().int().min(1).max(240).describe("1-240 minutes.") },
      annotations: ACT,
    },
    ({ side, minutes }) => run((hub) => send(hub, { type: "coolFast", zone: side, minutes }, `Cool fast on ${side} for ${minutes} minutes.`)),
  );

  // MARK: Profiles and naps

  server.registerTool(
    "start_nap",
    {
      title: "Start a nap",
      description: `${BED_WARNING} Switches a profile's sides on for a nap of 1-240 minutes (a side that was off starts at the bedtime level), off at the end unless a night runs. Control mode only.`,
      inputSchema: { profile: profileSchema, minutes: z.number().int().min(1).max(240).describe("1-240 minutes.") },
      annotations: ACT,
    },
    ({ profile, minutes }) =>
      run(async (hub) => {
        const p = findProfile(await hub.state(), profile);
        return send(hub, { type: "startNap", profileId: p.id, minutes }, `Started a ${minutes}-minute nap for ${p.name}.`);
      }),
  );

  server.registerTool(
    "cancel_nap",
    {
      title: "End a nap timer",
      description: `${BED_WARNING} Ends a profile's nap timer. The side keeps running until the night or another command changes it.`,
      inputSchema: { profile: profileSchema },
      annotations: ACT,
    },
    ({ profile }) =>
      run(async (hub) => {
        const p = findProfile(await hub.state(), profile);
        return send(hub, { type: "cancelNap", profileId: p.id }, `Ended the nap timer for ${p.name}.`);
      }),
  );

  server.registerTool(
    "set_profile_paused",
    {
      title: "Pause or resume a profile",
      description: `${BED_WARNING} Pauses a profile's schedule (no more bedtimes, levels or alarms from it) or resumes it, by saving the profile with only isPaused changed. Resuming fails (409) when another active profile already has that side; pause that one first.`,
      inputSchema: { profile: profileSchema, paused: z.boolean().describe("true pauses, false resumes.") },
      annotations: ACT_IDEMPOTENT,
    },
    ({ profile, paused }) =>
      run(async (hub) => {
        const p = structuredClone(findProfile(await hub.state(), profile));
        p.isPaused = paused;
        await hub.command({ type: "saveProfile", profile: p });
        return { ok: true, done: `${paused ? "Paused" : "Resumed"} ${p.name}.` };
      }),
  );

  // MARK: Alarms

  server.registerTool(
    "set_alarm",
    {
      title: "Change an alarm",
      description: `${BED_WARNING} Changes an existing alarm in a profile: switch it on or off, move its time, or change its days. Saves the whole profile with only that alarm changed. The bed vibrates (and plays the alarm's sound) at the new time. Creating or deleting alarms is left to the app.`,
      inputSchema: {
        profile: profileSchema,
        alarmId: z.string().min(1).optional().describe("The alarm's id from list_alarms. May be left out when the profile has one alarm."),
        enabled: z.boolean().optional().describe("Switch the alarm on or off."),
        time: z.string().regex(/^\d{1,2}:\d{2}$/).optional().describe('New time, 24-hour "HH:MM" in the bed\'s time zone.'),
        days: z
          .array(z.enum(WEEKDAY_NAMES))
          .optional()
          .describe("Days it repeats on (sun..sat). An empty list makes it ring once."),
      },
      annotations: ACT_IDEMPOTENT,
    },
    ({ profile, alarmId, enabled, time, days }) =>
      run(async (hub) => {
        if (enabled === undefined && time === undefined && days === undefined) {
          throw new ToolInputError("Nothing to change: give enabled, time or days.");
        }
        const minutes = time === undefined ? undefined : parseClockTime(time);
        if (minutes === null) throw new ToolInputError(`"${time}" isn't a time; use HH:MM from 00:00 to 23:59.`);
        const p = structuredClone(findProfile(await hub.state(), profile));
        const alarms = p.alarms ?? [];
        let alarm = alarmId ? alarms.find((a) => a.id.toLowerCase() === alarmId.toLowerCase()) : alarms.length === 1 ? alarms[0] : undefined;
        if (!alarm) {
          throw new ToolInputError(
            alarmId
              ? `${p.name} has no alarm ${alarmId}. Its alarms: ${alarms.map((a) => `${a.id} (${clockTime(a.time)})`).join(", ") || "none"}.`
              : `${p.name} has ${alarms.length} alarms; say which with alarmId (see list_alarms).`,
          );
        }
        if (enabled !== undefined) alarm.isEnabled = enabled;
        if (minutes !== undefined) alarm.time = { ...alarm.time, minutes };
        if (days !== undefined) alarm.weekdays = weekdayNumbers(days);
        await hub.command({ type: "saveProfile", profile: p });
        return {
          ok: true,
          done: `Saved ${p.name}'s alarm ${alarm.id}: ${clockTime(alarm.time)}, ${alarm.isEnabled ? "on" : "off"}.`,
        };
      }),
  );

  server.registerTool(
    "stop_alarm",
    {
      title: "Stop a ringing alarm",
      description: `${BED_WARNING} Stops a ringing alarm (vibration and sound) and cancels its snooze. Without alarmId, stops every ringing alarm on both sides. Control mode only.`,
      inputSchema: { alarmId: z.string().min(1).optional().describe("The ringing alarm's id (list_alarms → active). Leave out to stop all.") },
      annotations: ACT,
    },
    ({ alarmId }) =>
      run((hub) => send(hub, alarmId ? { type: "stopAlarm", alarmId } : { type: "stopAlarm" }, alarmId ? `Stopped alarm ${alarmId}.` : "Stopped all ringing alarms.")),
  );

  server.registerTool(
    "snooze_alarm",
    {
      title: "Snooze a ringing alarm",
      description: `${BED_WARNING} Stops a ringing alarm and rings it again after 1-30 minutes (default 9). Nothing happens if it isn't ringing. Control mode only.`,
      inputSchema: {
        alarmId: z.string().min(1).describe("The ringing alarm's id (list_alarms → active)."),
        minutes: z.number().int().min(1).max(30).optional().describe("1-30, default 9."),
      },
      annotations: ACT,
    },
    ({ alarmId, minutes }) =>
      run((hub) =>
        send(
          hub,
          minutes === undefined ? { type: "snoozeAlarm", alarmId } : { type: "snoozeAlarm", alarmId, minutes },
          `Snoozed alarm ${alarmId} for ${minutes ?? 9} minutes.`,
        ),
      ),
  );

  // MARK: Elevation

  server.registerTool(
    "move_base",
    {
      title: "Move the Base",
      description: `${BED_WARNING} The adjustable Base physically moves: make sure nothing and no one is caught. Sets head (0-45) and feet (0-20) in the Eight Sleep app's units; 0, 0 is flat. Works in either mode. 502 when the Base isn't connected.`,
      inputSchema: {
        head: z.number().min(0).max(45).describe("Head angle, 0-45."),
        feet: z.number().min(0).max(20).describe("Feet angle, 0-20."),
      },
      annotations: ACT_IDEMPOTENT,
    },
    ({ head, feet }) => run((hub) => send(hub, { type: "moveBase", head, feet }, `Moving the Base to head ${head}, feet ${feet}.`)),
  );

  server.registerTool(
    "apply_elevation_preset",
    {
      title: "Move the Base to a preset",
      description: `${BED_WARNING} The adjustable Base physically moves to a saved preset (e.g. Flat, Sleep, Relax, Read; see list_elevation_presets): make sure nothing and no one is caught. Works in either mode.`,
      inputSchema: { preset: z.string().min(1).describe("The preset's name or id.") },
      annotations: ACT_IDEMPOTENT,
    },
    ({ preset }) =>
      run(async (hub) => {
        const state = await hub.state();
        const key = preset.trim().toLowerCase();
        const presets = state.presets ?? [];
        const p = presets.find((x) => x.id.toLowerCase() === key) ?? presets.find((x) => x.name.trim().toLowerCase() === key);
        if (!p) throw new ToolInputError(`No preset called "${preset}". Presets: ${presets.map((x) => x.name).join(", ") || "none"}.`);
        return send(hub, { type: "moveBase", head: p.head, feet: p.feet }, `Moving the Base to ${p.name} (head ${p.head}, feet ${p.feet}).`);
      }),
  );

  // MARK: Audio

  server.registerTool(
    "play_sound",
    {
      title: "Play a soundscape",
      description: `${BED_WARNING} Plays a soundscape on the Base speaker, replacing what plays (see list_sounds for ids). With minutes (1-720) it fades out and stops then; without, it plays until stop_sound. Works in either mode.`,
      inputSchema: {
        id: z.string().min(1).describe("A soundscape id from list_sounds, e.g. brown-noise or ocean."),
        minutes: z.number().int().min(1).max(720).optional().describe("Sleep timer, 1-720 minutes."),
      },
      annotations: ACT,
    },
    ({ id, minutes }) =>
      run((hub) =>
        send(
          hub,
          minutes === undefined ? { type: "playSound", id } : { type: "playSound", id, minutes },
          minutes === undefined ? `Playing ${id}.` : `Playing ${id} for ${minutes} minutes.`,
        ),
      ),
  );

  server.registerTool(
    "stop_sound",
    {
      title: "Stop audio",
      description: `${BED_WARNING} Stops what the Base speaker plays, an alarm's sound included.`,
      annotations: ACT_IDEMPOTENT,
    },
    () => run((hub) => send(hub, { type: "stopSound" }, "Stopped the speaker.")),
  );

  server.registerTool(
    "set_volume",
    {
      title: "Set speaker volume",
      description: `${BED_WARNING} Sets the Base speaker's volume, 0-100, applied at once to what plays.`,
      inputSchema: { volume: z.number().int().min(0).max(100).describe("0-100.") },
      annotations: ACT_IDEMPOTENT,
    },
    ({ volume }) => run((hub) => send(hub, { type: "setVolume", volume }, `Volume ${volume}.`)),
  );

  // MARK: Resource

  server.registerResource(
    "state",
    "bedussi://state",
    { title: "Bed state", description: "The same summary as get_state.", mimeType: "application/json" },
    async (uri) => {
      try {
        const hub = await deps.client();
        return { contents: [{ uri: uri.href, mimeType: "application/json", text: JSON.stringify(summarizeState(await hub.state()), null, 2) }] };
      } catch (e) {
        throw new Error(describeError(e, label()));
      }
    },
  );

  return server;
}
