// Typed errors. The hub answers errors as `{"error": "<text>"}` with an
// HTTP status (docs/API.md, crates/bedussi-hub/src/api.rs).

/** Base class for every error this package throws. */
export class HubError extends Error {
  constructor(message: string, options?: { cause?: unknown }) {
    super(message, options);
    this.name = new.target.name;
  }
}

/** The hub answered with an error status. */
export class HubHttpError extends HubError {
  /** The hub's `error` text, or the body when it was not the usual JSON. */
  readonly detail: string;
  constructor(
    readonly status: number,
    detail: string,
  ) {
    super(detail ? `hub answered ${status}: ${detail}` : `hub answered ${status}`);
    this.detail = detail;
  }
}

/** 400: malformed body, command, profile, time zone, name, query. */
export class HubBadRequestError extends HubHttpError {}
/** 401: no token, or the hub no longer knows it (revoked). Pair again. */
export class HubUnauthorizedError extends HubHttpError {}
/** 403: wrong, used, expired or voided pairing code; bad update signature. */
export class HubForbiddenError extends HubHttpError {}
/** 404: unknown route, profile, preset, device, label, session or sound. */
export class HubNotFoundError extends HubHttpError {}
/** 405: the route exists but not with this method. */
export class HubMethodNotAllowedError extends HubHttpError {}
/**
 * 409: direct control in shadow mode, a profile conflict, an update in
 * progress, too many custom tones, presence calibration without data, an
 * alarm ringing during a preview.
 */
export class HubConflictError extends HubHttpError {}
/** 413: body too large. */
export class HubPayloadTooLargeError extends HubHttpError {}
/** 501: a command `type` the hub does not handle yet. */
export class HubNotImplementedError extends HubHttpError {}
/** 502: frank, the Base or the speaker is not connected or refused. */
export class HubBadGatewayError extends HubHttpError {}
/** 503: the hub's control thread is not running. */
export class HubUnavailableError extends HubHttpError {}
/** 504: frank did not answer within 10 s. */
export class HubTimeoutError extends HubHttpError {}
/** 500 or any other status. */
export class HubServerError extends HubHttpError {}

/** The request did not reach the hub, or the connection dropped. */
export class HubNetworkError extends HubError {}

/** The hub answered something that is not the API (bad JSON, wrong shape, no stream body). */
export class HubProtocolError extends HubError {}

const byStatus: Record<number, new (status: number, detail: string) => HubHttpError> = {
  400: HubBadRequestError,
  401: HubUnauthorizedError,
  403: HubForbiddenError,
  404: HubNotFoundError,
  405: HubMethodNotAllowedError,
  409: HubConflictError,
  413: HubPayloadTooLargeError,
  501: HubNotImplementedError,
  502: HubBadGatewayError,
  503: HubUnavailableError,
  504: HubTimeoutError,
};

/** The typed error for an error status and its body text. */
export function errorFromResponse(status: number, body: string): HubHttpError {
  let detail = body.trim().slice(0, 500);
  try {
    const parsed: unknown = JSON.parse(body);
    if (parsed && typeof parsed === "object" && typeof (parsed as { error?: unknown }).error === "string") {
      detail = (parsed as { error: string }).error;
    }
  } catch {
    // Not JSON: keep the text.
  }
  const Kind = byStatus[status] ?? HubServerError;
  return new Kind(status, detail);
}
