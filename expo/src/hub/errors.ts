// Short, user-facing text for hub-client errors. Matches on the error's
// `name` (hub-client sets it to the class name) and `status`, so it works
// for errors from any copy of the package and stays testable in Node.

type Context = "pair" | "check" | "command" | "general";

interface ErrorLike {
  name?: unknown;
  message?: unknown;
  status?: unknown;
  code?: unknown;
  cause?: unknown;
}

function text(e: unknown): string {
  const parts: string[] = [];
  let cur: unknown = e;
  for (let i = 0; i < 4 && cur && typeof cur === "object"; i++) {
    const m = (cur as ErrorLike).message;
    if (typeof m === "string") parts.push(m);
    cur = (cur as ErrorLike).cause;
  }
  return parts.join(" ").toLowerCase();
}

function looksLikeCertificateFailure(e: unknown): boolean {
  return /certificate|trust anchor|handshake|ssl|peer not authenticated|hostname/.test(text(e));
}

/** One sentence for the screen. `context` picks wording for the pairing steps. */
export function describeHubError(e: unknown, context: Context = "general"): string {
  const err = (e && typeof e === "object" ? e : {}) as ErrorLike;
  const name = typeof err.name === "string" ? err.name : "";
  const status = typeof err.status === "number" ? err.status : null;

  if (err.code === "ERR_HUB_PROBE") return "Can't reach a hub at that address. Check it, and that this phone is on the same network.";
  if (name === "HubNetworkError" || name === "FetchError" || (e instanceof TypeError && status === null)) {
    if (looksLikeCertificateFailure(e)) {
      return context === "pair"
        ? "The hub's certificate doesn't match the code. Make a new code on the hub and try again."
        : "The hub's certificate has changed. Pair this phone again.";
    }
    return "Can't reach the hub. Check that this phone is on the same network.";
  }
  switch (status) {
    case 400:
      return context === "pair" ? "The hub didn't accept this request. Make a new code and try again." : "The hub didn't accept that.";
    case 401:
      return "This phone isn't paired with the hub any more. Pair it again.";
    case 403:
      return context === "pair"
        ? "That code didn't work. It may be mistyped, used or expired: make a new one on the hub."
        : "The hub refused that.";
    case 404:
      return "The hub doesn't know that.";
    case 409:
      return "The hub can't do that right now. It may not be in control of the bed.";
    case 413:
      return "That's too large for the hub.";
    case 501:
      return "The hub doesn't support that yet. It may need an update.";
    case 502:
      return "The hub can't reach the bed right now.";
    case 503:
    case 504:
      return "The hub is busy. Try again in a moment.";
    default:
      break;
  }
  if (status !== null) return "The hub had a problem. Try again.";
  if (name === "HubProtocolError") return "That doesn't look like a Bedussi hub.";
  // Our own input problems, and hub-client's plain HubError (e.g. a build
  // that can't pin), already carry a sentence for the screen.
  if ((name === "PairingInputError" || name === "HubError") && typeof err.message === "string") return err.message;
  return "Something went wrong. Try again.";
}

/** A user-facing pairing problem found before contacting the hub. */
export class PairingInputError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "PairingInputError";
  }
}
