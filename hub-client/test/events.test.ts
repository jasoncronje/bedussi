import { describe, expect, it, vi } from "vitest";
import {
  HubClient,
  HubProtocolError,
  HubUnauthorizedError,
  SseParser,
  readServerSentEvents,
  watchState,
  type HubEvent,
  type HubState,
  type ServerSentEvent,
} from "../src/index.js";
import { fakeFetch, jsonResponse, streamResponse } from "./fake-fetch.js";
import { TOKEN } from "./fixtures/replies.js";
import { emptyShadowState, eventStreamText, state } from "./fixtures/state.js";

function parseAll(chunks: string[]): ServerSentEvent[] {
  const p = new SseParser();
  return chunks.flatMap((c) => p.feed(c));
}

describe("SseParser", () => {
  const text = eventStreamText([state, emptyShadowState]);

  it("parses the hub's stream: state, keepalive, state", () => {
    const out = parseAll([text]);
    expect(out.map((e) => e.kind)).toEqual(["event", "comment", "event"]);
    expect(out[1]).toEqual({ kind: "comment", text: "keepalive" });
    const first = out[0]!;
    expect(first.kind === "event" && first.event).toBe("state");
    expect(first.kind === "event" && JSON.parse(first.data)).toEqual(state);
  });

  it("gives the same result however the text is split", () => {
    const whole = parseAll([text]);
    for (const size of [1, 2, 3, 7, 64, 1000]) {
      const chunks: string[] = [];
      for (let i = 0; i < text.length; i += size) chunks.push(text.slice(i, i + size));
      expect(parseAll(chunks)).toEqual(whole);
    }
  });

  it("handles CRLF and CR line ends, split anywhere", () => {
    const crlf = text.replace(/\n/g, "\r\n");
    const cr = text.replace(/\n/g, "\r");
    const whole = parseAll([text]);
    expect(parseAll([crlf])).toEqual(whole);
    expect(parseAll([cr])).toEqual(whole);
    expect(parseAll(crlf.split(""))).toEqual(whole);
  });

  it("joins multi-line data and defaults the event name", () => {
    expect(parseAll(["data: a\ndata:b\nid: 7\n\n"])).toEqual([{ kind: "event", event: "message", data: "a\nb", id: "7" }]);
    expect(parseAll(["event: state\n\n"])).toEqual([]); // No data: no event.
    expect(parseAll(["event: state\ndata: {}"])).toEqual([]); // Not finished yet.
  });
});

describe("readServerSentEvents", () => {
  it("reads a byte stream, including multi-byte characters split across chunks", async () => {
    const bytes = new TextEncoder().encode('event: state\ndata: {"hub":{"name":"pod ☾"}}\n\n');
    const stream = new ReadableStream<Uint8Array>({
      start(c) {
        for (let i = 0; i < bytes.length; i += 5) c.enqueue(bytes.slice(i, i + 5));
        c.close();
      },
    });
    const out: ServerSentEvent[] = [];
    for await (const e of readServerSentEvents(stream)) out.push(e);
    expect(out).toEqual([{ kind: "event", event: "state", data: '{"hub":{"name":"pod ☾"}}' }]);
  });
});

describe("HubClient.events", () => {
  it("yields states and keepalives from /v1/events", async () => {
    const text = eventStreamText([state, emptyShadowState]);
    const f = fakeFetch(streamResponse([text.slice(0, 100), text.slice(100)]));
    const hub = new HubClient({ baseUrl: "https://192.0.2.50:8790", token: TOKEN, fetch: f.fetch });
    const out: HubEvent[] = [];
    for await (const e of hub.events()) out.push(e);
    expect(out.map((e) => e.type)).toEqual(["state", "keepalive", "state"]);
    expect(out[2]!.type === "state" && out[2]!.state.hub.mode).toBe("shadow");
    expect(f.requests[0]!.url).toBe("https://192.0.2.50:8790/v1/events");
    expect(f.requests[0]!.headers.get("Accept")).toBe("text/event-stream");
    expect(f.requests[0]!.headers.get("Authorization")).toBe(`Bearer ${TOKEN}`);
  });

  it("rejects bad data and a fetch that cannot stream", async () => {
    const bad = fakeFetch(streamResponse(["event: state\ndata: not json\n\n"]));
    const hub = new HubClient({ baseUrl: "", fetch: bad.fetch });
    await expect(async () => {
      for await (const _ of hub.events()) void _;
    }).rejects.toBeInstanceOf(HubProtocolError);

    const noBody = fakeFetch(new Response(null, { status: 200 }));
    const hub2 = new HubClient({ baseUrl: "", fetch: noBody.fetch });
    await expect(async () => {
      for await (const _ of hub2.events()) void _;
    }).rejects.toBeInstanceOf(HubProtocolError);
  });

  it("throws the typed error when the stream is refused", async () => {
    const f = fakeFetch(jsonResponse(401, { error: "unauthorized" }));
    const hub = new HubClient({ baseUrl: "", fetch: f.fetch });
    await expect(async () => {
      for await (const _ of hub.events()) void _;
    }).rejects.toBeInstanceOf(HubUnauthorizedError);
  });
});

describe("watchState", () => {
  it("reconnects after the stream ends and stops on 401", async () => {
    const f = fakeFetch(
      streamResponse([eventStreamText([state])]),
      new TypeError("network down"),
      streamResponse([eventStreamText([emptyShadowState])]),
      jsonResponse(401, { error: "unauthorized" }),
    );
    const hub = new HubClient({ baseUrl: "", fetch: f.fetch });
    const states: HubState[] = [];
    const connection: boolean[] = [];
    const errors: Array<[string, boolean]> = [];
    await watchState(hub, {
      onState: (s) => states.push(s),
      onConnection: (c) => connection.push(c),
      onError: (e, retry) => errors.push([(e as Error).constructor.name, retry]),
      minRetryMs: 1,
      maxRetryMs: 2,
    });
    expect(states.map((s) => s.hub.mode)).toEqual(["control", "shadow"]);
    expect(connection).toEqual([true, false, true, false]);
    expect(errors).toEqual([
      ["Error", true],
      ["HubNetworkError", true],
      ["Error", true],
      ["HubUnauthorizedError", false],
    ]);
    expect(f.requests).toHaveLength(4);
  });

  it("drops a connection that goes quiet and stops on abort", async () => {
    vi.useFakeTimers();
    try {
      const stop = new AbortController();
      const f = fakeFetch(
        (req) => {
          // Sends one state, then nothing: no keepalive either.
          const res = streamResponse([eventStreamText([state])], { endOpen: true });
          req.init.signal?.addEventListener("abort", () => void res.body?.cancel().catch(() => {}));
          return res;
        },
        () => {
          stop.abort();
          return streamResponse([]);
        },
      );
      const hub = new HubClient({ baseUrl: "", fetch: f.fetch });
      const errors: string[] = [];
      const done = watchState(hub, {
        onState: () => {},
        onError: (e) => errors.push((e as Error).message),
        idleTimeoutMs: 1000,
        minRetryMs: 10,
        signal: stop.signal,
      });
      await vi.advanceTimersByTimeAsync(1000);
      await vi.advanceTimersByTimeAsync(20);
      await done;
      expect(errors[0]).toBe("events stream went quiet");
      expect(f.requests).toHaveLength(2);
    } finally {
      vi.useRealTimers();
    }
  });
});
