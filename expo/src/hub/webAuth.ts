// The web build's login with the logger container (logger/webserver.py).
// Same origin, session cookie. /v1 goes through hub-client; only /auth is here.
//
//   GET  /auth/session  -> {enabled, loggedIn}
//   POST /auth/login    {password} -> 200, 401 wrong, 429 too many (Retry-After), 503 off
//   POST /auth/logout

export type WebSession = "off" | "signedOut" | "signedIn";

export type SignInProblem = "wrong" | "limited" | "off" | "unreachable";

/** Why a sign-in failed, in words for the sign-in screen. */
export class SignInError extends Error {
  constructor(
    readonly problem: SignInProblem,
    message: string,
    readonly retryAfterSeconds: number | null = null,
  ) {
    super(message);
    this.name = "SignInError";
  }
}

const json = { "Content-Type": "application/json", Accept: "application/json" };

/** What the container says about this browser's session. Throws when it doesn't answer. */
export async function webSession(signal?: AbortSignal): Promise<WebSession> {
  const res = await fetch("/auth/session", { credentials: "include", headers: { Accept: "application/json" }, signal });
  if (!res.ok) throw new Error(`/auth/session answered ${res.status}`);
  const body = (await res.json()) as { enabled?: unknown; loggedIn?: unknown };
  if (body.enabled !== true) return "off";
  return body.loggedIn === true ? "signedIn" : "signedOut";
}

function waitWords(seconds: number): string {
  if (seconds < 90) return "a minute";
  return `${Math.ceil(seconds / 60)} minutes`;
}

/** Signs in with the container's password. Rejects with a SignInError. */
export async function webSignIn(password: string): Promise<void> {
  let res: Response;
  try {
    res = await fetch("/auth/login", { method: "POST", credentials: "include", headers: json, body: JSON.stringify({ password }) });
  } catch {
    throw new SignInError("unreachable", "Can't reach Bedussi. Check your connection and try again.");
  }
  if (res.ok) return;
  if (res.status === 401) throw new SignInError("wrong", "That's not the password. Try again.");
  if (res.status === 429) {
    const header = Number(res.headers.get("Retry-After"));
    let seconds = Number.isFinite(header) && header > 0 ? header : null;
    if (seconds === null) {
      try {
        const body = (await res.json()) as { retryAfterSeconds?: unknown };
        if (typeof body.retryAfterSeconds === "number") seconds = body.retryAfterSeconds;
      } catch {
        // no body: the generic wait below
      }
    }
    throw new SignInError("limited", `Too many tries. Wait ${waitWords(seconds ?? 600)} and try again.`, seconds);
  }
  if (res.status === 503) throw new SignInError("off", "Web control is off on this server.");
  throw new SignInError("unreachable", `Bedussi couldn't sign you in (error ${res.status}). Try again.`);
}

// A 401 "login required" from /api (the logger's data) ends the session as
// one from /v1 does; the data client reports it here and the hub context listens.
const endedListeners = new Set<() => void>();

/** Tells the app the container refused this browser's session (it expired or was ended elsewhere). */
export function reportSessionEnded(): void {
  endedListeners.forEach((l) => l());
}

export function onSessionEnded(listener: () => void): () => void {
  endedListeners.add(listener);
  return () => {
    endedListeners.delete(listener);
  };
}

/** Ends this browser's session. Best effort: the app signs out locally either way. */
export async function webSignOut(): Promise<void> {
  try {
    await fetch("/auth/logout", { method: "POST", credentials: "include", headers: json, body: "{}" });
  } catch {
    // The cookie stays until it expires; the app still shows sign-in.
  }
}
