// The `/v1/events` stream. The hub sends Server-Sent Events
// (`text/event-stream`, api.rs `events`):
//
//   event: state
//   data: {...the whole state on one line...}
//   <blank line>
//
// once on connect and after each change (at most one a second), and the
// comment line `: keepalive` (plus a blank line) after 15 s without a change.

import { HubProtocolError } from "./errors.js";
import type { HubState } from "./types.js";

/** One parsed event, or a comment line (the hub's keepalives). */
export type ServerSentEvent =
  | { kind: "event"; event: string; data: string; id?: string }
  | { kind: "comment"; text: string };

/**
 * An incremental `text/event-stream` parser (WHATWG rules: `\n`, `\r\n` or
 * `\r` line ends; a blank line ends an event; `event`, `data` and `id`
 * fields; `:` starts a comment). Feed it text in any chunking.
 */
export class SseParser {
  private buffer = "";
  private event = "";
  private data: string[] = [];
  private id: string | undefined;
  private sawCR = false;

  /** Feeds decoded text; returns the events and comments it completed. */
  feed(text: string): ServerSentEvent[] {
    const out: ServerSentEvent[] = [];
    let start = 0;
    for (let i = 0; i < text.length; i++) {
      const c = text.charCodeAt(i);
      if (c === 10 /* \n */) {
        if (this.sawCR) {
          // Second half of \r\n: the line was already taken at the \r.
          this.sawCR = false;
          start = i + 1;
          continue;
        }
        this.line(this.buffer + text.slice(start, i), out);
        this.buffer = "";
        start = i + 1;
      } else if (c === 13 /* \r */) {
        this.line(this.buffer + text.slice(start, i), out);
        this.buffer = "";
        this.sawCR = true;
        start = i + 1;
      } else {
        this.sawCR = false;
      }
    }
    this.buffer += text.slice(start);
    return out;
  }

  /** Ends the stream. A partly received event is dropped, as browsers do. */
  end(): ServerSentEvent[] {
    this.buffer = "";
    this.event = "";
    this.data = [];
    return [];
  }

  private line(line: string, out: ServerSentEvent[]): void {
    if (line === "") {
      if (this.data.length > 0) {
        const e: ServerSentEvent = { kind: "event", event: this.event || "message", data: this.data.join("\n") };
        if (this.id !== undefined) e.id = this.id;
        out.push(e);
      }
      this.event = "";
      this.data = [];
      return;
    }
    if (line.startsWith(":")) {
      out.push({ kind: "comment", text: line.slice(1).trimStart() });
      return;
    }
    const colon = line.indexOf(":");
    const field = colon < 0 ? line : line.slice(0, colon);
    let value = colon < 0 ? "" : line.slice(colon + 1);
    if (value.startsWith(" ")) value = value.slice(1);
    switch (field) {
      case "event":
        this.event = value;
        break;
      case "data":
        this.data.push(value);
        break;
      case "id":
        if (!value.includes("\0")) this.id = value;
        break;
      default:
        break; // `retry` and unknown fields: ignored.
    }
  }
}

/** Reads a byte stream (a fetch `Response.body`) as server-sent events. */
export async function* readServerSentEvents(
  stream: ReadableStream<Uint8Array>,
  signal?: AbortSignal,
): AsyncGenerator<ServerSentEvent, void, undefined> {
  const reader = stream.getReader();
  const decoder = new TextDecoder();
  const parser = new SseParser();
  const onAbort = (): void => {
    reader.cancel().catch(() => {});
  };
  signal?.addEventListener("abort", onAbort, { once: true });
  try {
    while (!signal?.aborted) {
      const { done, value } = await reader.read();
      if (done) break;
      yield* parser.feed(decoder.decode(value, { stream: true }));
    }
    if (!signal?.aborted) yield* parser.feed(decoder.decode());
  } finally {
    signal?.removeEventListener("abort", onAbort);
    reader.releaseLock();
  }
}

/** What `/v1/events` yields to a caller: a new state, or a keepalive. */
export type HubEvent = { type: "state"; state: HubState } | { type: "keepalive" };

/** Turns server-sent events into hub events. Unknown event names are skipped. */
export async function* hubEventsFrom(events: AsyncIterable<ServerSentEvent>): AsyncGenerator<HubEvent, void, undefined> {
  for await (const e of events) {
    if (e.kind === "comment") {
      yield { type: "keepalive" };
    } else if (e.event === "state") {
      yield { type: "state", state: parseStateEvent(e.data) };
    }
  }
}

/** Parses a `state` event's data. */
export function parseStateEvent(data: string): HubState {
  let state: unknown;
  try {
    state = JSON.parse(data);
  } catch (cause) {
    throw new HubProtocolError("a state event's data is not JSON", { cause });
  }
  if (!state || typeof state !== "object" || !("hub" in state)) {
    throw new HubProtocolError("a state event's data is not a hub state");
  }
  return state as HubState;
}
