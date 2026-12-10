// A fake fetch that records requests and answers from a script. No network.

import type { FetchLike } from "../src/index.js";

export interface Recorded {
  url: string;
  method: string;
  headers: Headers;
  body: string | undefined;
  init: RequestInit;
}

export type Answer = Response | Error | ((req: Recorded) => Response | Promise<Response>);

export function jsonResponse(status: number, value: unknown): Response {
  return new Response(JSON.stringify(value), { status, headers: { "Content-Type": "application/json" } });
}

/** A response whose body arrives in the given chunks. */
export function streamResponse(chunks: string[], options: { status?: number; endOpen?: boolean } = {}): Response {
  const enc = new TextEncoder();
  const body = new ReadableStream<Uint8Array>({
    start(controller) {
      for (const c of chunks) controller.enqueue(enc.encode(c));
      if (!options.endOpen) controller.close();
    },
  });
  return new Response(body, { status: options.status ?? 200, headers: { "Content-Type": "text/event-stream" } });
}

export function fakeFetch(...answers: Answer[]): { fetch: FetchLike; requests: Recorded[] } {
  const requests: Recorded[] = [];
  const fetch: FetchLike = async (url, init = {}) => {
    const body = typeof init.body === "string" ? init.body : init.body == null ? undefined : "<binary>";
    const req: Recorded = { url, method: init.method ?? "GET", headers: new Headers(init.headers), body, init };
    requests.push(req);
    const answer = answers.shift();
    if (answer === undefined) throw new Error(`unexpected request ${req.method} ${url}`);
    if (answer instanceof Error) throw answer;
    return typeof answer === "function" ? answer(req) : answer;
  };
  return { fetch, requests };
}
