// bedussi-mcp: the stdio MCP server, plus pair / unpair / status.
// In server mode nothing but the MCP protocol goes to stdout.

import { hostname } from "node:os";
import { createInterface } from "node:readline/promises";
import { StdioServerTransport } from "@modelcontextprotocol/sdk/server/stdio.js";
import {
  HubClient,
  HubUnauthorizedError,
  fingerprintCheck,
  hubBaseUrl,
  parseHubAddress,
  parsePairingUrl,
} from "@bedussi/hub-client";
import { configPath, readConfig, removeConfig, writeConfig, type PairedHub } from "./config.js";
import { pinnedFetch, probeFingerprint } from "./pin.js";
import { NotPairedError, VERSION, createServer, describeError } from "./tools.js";

const USAGE = `bedussi-mcp ${VERSION}: a local MCP server for the Bedussi hub.

Usage:
  bedussi-mcp                       Run the MCP server on stdio (what \`claude mcp add\` runs)
  bedussi-mcp pair '<bedussi://pair?...>'
                                    Pair with the URL tools/hub/pair.sh prints (pins its fingerprint)
  bedussi-mcp pair <address> <6-digit code> [--check "A1B2 C3D4"]
                                    Pair by hand: shows the hub's fingerprint check to compare
  bedussi-mcp status                Show the paired hub and check the token still works
  bedussi-mcp unpair [--local]      Remove this client from the hub, then forget it here
                                    (--local: only forget it here)

The pairing is kept in ${configPath()} (mode 600); set BEDUSSI_MCP_CONFIG to use another file.`;

/** "MCP (<this computer>)", at most 64 printable characters. */
export function clientName(host: string = hostname()): string {
  const short = host.replace(/\.local$/i, "").replace(/[^\x20-\x7e]/g, "").trim() || "computer";
  return `MCP (${short})`.slice(0, 64);
}

export function clientFor(hub: PairedHub): HubClient {
  return new HubClient({ baseUrl: hubBaseUrl(hub.host, hub.port), token: hub.token, fetch: pinnedFetch(hub.fingerprint) });
}

async function pairPinned(host: string, port: number, fingerprint: string, code: string, name: string): Promise<PairedHub> {
  const client = new HubClient({ baseUrl: hubBaseUrl(host, port), fetch: pinnedFetch(fingerprint) });
  const deviceName = clientName();
  const reply = await client.pair({ code, deviceName });
  const hub: PairedHub = { host, port, fingerprint, token: reply.token, name, deviceId: reply.deviceId, deviceName };
  writeConfig(hub);
  return hub;
}

async function pair(args: string[]): Promise<void> {
  const flags = new Map<string, string>();
  const rest: string[] = [];
  for (let i = 0; i < args.length; i++) {
    const a = args[i]!;
    if (a === "--check") flags.set("check", args[++i] ?? "");
    else rest.push(a);
  }
  let hub: PairedHub;
  if (rest.length === 1) {
    const link = parsePairingUrl(rest[0]!);
    if (!link) throw new Error("That isn't a bedussi://pair?... URL. Run tools/hub/pair.sh for one.");
    hub = await pairPinned(link.host, link.port, link.fp, link.code, link.name);
  } else if (rest.length === 2) {
    const addr = parseHubAddress(rest[0]!);
    if (!addr) throw new Error("Give the hub's address, like 192.168.1.50 or 192.168.1.50:8790.");
    const code = rest[1]!.replace(/\s+/g, "");
    if (!/^\d{6}$/.test(code)) throw new Error("The short code is 6 digits.");
    const fp = await probeFingerprint(addr.host, addr.port);
    const check = fingerprintCheck(fp);
    // Ask the hub its name through a connection pinned to what we just saw.
    const health = await new HubClient({ baseUrl: hubBaseUrl(addr.host, addr.port), fetch: pinnedFetch(fp) }).health();
    const given = flags.get("check");
    if (given !== undefined) {
      if (given.replace(/\s+/g, "").toUpperCase() !== check.replace(/\s+/g, "")) {
        throw new Error(`The hub's check is ${check}, not ${given}. Not paired: something else may be answering at that address.`);
      }
    } else {
      if (!process.stdin.isTTY) throw new Error(`The hub's check is ${check}. Compare it with pair.sh's and pass --check "${check}".`);
      const rl = createInterface({ input: process.stdin, output: process.stderr });
      const answer = await rl.question(`Hub "${health.name}" at ${addr.host}:${addr.port}, check ${check}.\nDoes this match the check pair.sh printed? [y/N] `);
      rl.close();
      if (!/^y(es)?$/i.test(answer.trim())) throw new Error("Not paired.");
    }
    hub = await pairPinned(addr.host, addr.port, fp, code, health.name || addr.host);
  } else {
    throw new Error(USAGE);
  }
  console.log(`Paired with ${hub.name} at ${hub.host}:${hub.port} as "${hub.deviceName}". Saved to ${configPath()}.`);
}

function requireConfig(): PairedHub {
  const hub = readConfig();
  if (!hub) throw new NotPairedError(`Not paired with a hub yet. Run: bedussi-mcp pair '<bedussi://pair?... URL>'`);
  return hub;
}

async function status(): Promise<void> {
  const hub = requireConfig();
  const client = clientFor(hub);
  const health = await client.health();
  const devices = await client.devices();
  const me = devices.devices.find((d) => d.id === devices.you);
  console.log(
    `Paired with ${health.name} (${hub.host}:${hub.port}), version ${health.version}, ${health.mode} mode. This client: "${me?.name ?? hub.deviceName ?? "?"}".`,
  );
}

async function unpair(args: string[]): Promise<void> {
  const path = configPath();
  const hub = readConfig(path);
  if (!hub) {
    console.log("Not paired; nothing to do.");
    return;
  }
  if (!args.includes("--local")) {
    const client = clientFor(hub);
    try {
      const { you } = await client.devices();
      await client.removeDevice(you);
      console.log(`Removed this client from ${hub.name}.`);
    } catch (e) {
      if (!(e instanceof HubUnauthorizedError)) {
        throw new Error(`${describeError(e, hub.name)} Nothing was changed; use --local to forget the hub here anyway.`);
      }
      console.log(`${hub.name} had already removed this client.`);
    }
  }
  removeConfig(path);
  console.log(`Deleted ${path}.`);
}

async function serve(): Promise<void> {
  const server = createServer({
    client: () => clientFor(requireConfig()),
    hubLabel: () => {
      try {
        const hub = readConfig();
        return hub ? `${hub.name} (${hub.host}:${hub.port})` : "the hub";
      } catch {
        return "the hub";
      }
    },
  });
  await server.connect(new StdioServerTransport());
}

export async function main(argv: string[]): Promise<number> {
  const [cmd, ...args] = argv;
  try {
    switch (cmd) {
      case undefined:
      case "serve":
        await serve();
        return 0;
      case "pair":
        await pair(args);
        return 0;
      case "unpair":
        await unpair(args);
        return 0;
      case "status":
        await status();
        return 0;
      case "-h":
      case "--help":
      case "help":
        console.log(USAGE);
        return 0;
      case "-v":
      case "--version":
        console.log(VERSION);
        return 0;
      default:
        console.error(USAGE);
        return 2;
    }
  } catch (e) {
    console.error(e instanceof Error && e.message === USAGE ? USAGE : describeError(e));
    return 1;
  }
}
