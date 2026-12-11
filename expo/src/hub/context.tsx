// The one way screens reach the hub. Screens use `useHub()` and nothing else.
//
// Contract (screens may rely on exactly this):
//   state       the hub's latest state, or null before the first event
//   connection  "unpaired" | "connecting" | "live" | "offline", and on the
//               web "signedOut" (show sign-in) | "webOff" (the container has
//               no BEDUSSI_WEB_PASSWORD, so it serves no control)
//   hubName     the paired hub's name, or null
//   send(cmd)   POST /v1/commands; rejects with a hub-client error
//   client      the HubClient for other routes (profiles, alarms, updates),
//               or null when unpaired
//   unpair()    forget the hub on this device (Android)
//   signIn(pw)  web: sign in to the container; rejects with a SignInError
//   signOut()   web: end this browser's session
//   sessionEnded  web: true when the container ended a session this tab
//               had (a 401 from /v1 or /api), until the next sign-in
//
// Android: the paired hub ({host, port, fp, token, name}) is kept in secure
// storage. On launch the provider pins its certificate (hub-tls) and follows
// /v1/events with hub-client's watchState, which reconnects with backoff.
// A 401 means this device was removed on the hub: it is forgotten and goes
// "unpaired". Web: same-origin /v1 on the container, no token, no pin, never
// "unpaired". It asks /auth/session first and only then follows the state;
// any 401 from /v1 (the session ran out) lands back on "signedOut".
//
// Pass `value` to serve fixed data instead (previews, tests).

import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { AppState } from "react-native";
import { HubError, HubUnauthorizedError, watchState } from "@bedussi/hub-client";
import type { HubClient, HubCommand, HubState } from "@bedussi/hub-client";

import { clearPairedHub, loadPairedHub, subscribePairedHub } from "./session";
import type { StoredHub } from "./storage";
import { directClient, isWeb, requirePinning, webClient } from "./transport";
import { onSessionEnded, webSession, webSignIn, webSignOut, type WebSession } from "./webAuth";

export type HubConnection = "unpaired" | "connecting" | "live" | "offline" | "signedOut" | "webOff";

/** Whether this connection belongs on the bed's screens rather than pairing or sign-in. */
export function hasHub(connection: HubConnection): boolean {
  return connection !== "unpaired" && connection !== "signedOut" && connection !== "webOff";
}

export interface HubContextValue {
  state: HubState | null;
  connection: HubConnection;
  hubName: string | null;
  send(cmd: HubCommand): Promise<void>;
  client: HubClient | null;
  unpair(): Promise<void>;
  signIn(password: string): Promise<void>;
  signOut(): Promise<void>;
  /** Web: the session ran out while signed in (not a sign-out of one's own). */
  sessionEnded?: boolean;
}

const HubContext = createContext<HubContextValue | null>(null);

export function HubProvider({
  children,
  value,
}: {
  children: ReactNode;
  value?: HubContextValue;
}) {
  if (value) return <HubContext.Provider value={value}>{children}</HubContext.Provider>;
  return <LiveHubProvider>{children}</LiveHubProvider>;
}

export function useHub(): HubContextValue {
  const v = useContext(HubContext);
  if (!v) throw new Error("useHub() outside <HubProvider>");
  return v;
}

/** The paired hub on Android; undefined while secure storage is read. */
function usePairedHub(): StoredHub | null | undefined {
  const [hub, setHub] = useState<StoredHub | null | undefined>(undefined);
  useEffect(() => {
    if (isWeb) return;
    let alive = true;
    const off = subscribePairedHub((h) => alive && setHub(h));
    loadPairedHub().then((h) => alive && setHub(h));
    return () => {
      alive = false;
      off();
    };
  }, []);
  return hub;
}

function LiveHubProvider({ children }: { children: ReactNode }) {
  const paired = usePairedHub();
  const [state, setState] = useState<HubState | null>(null);
  const [connection, setConnection] = useState<HubConnection>(isWeb ? "connecting" : "unpaired");
  const [webName, setWebName] = useState<string | null>(null);
  // Web: the container's answer about this browser's session.
  const [webAuth, setWebAuth] = useState<WebSession | "checking" | "unreachable">("checking");
  const [sessionCheck, setSessionCheck] = useState(0);
  // Web: the container ended a session this tab had, so sign-in says so.
  const [sessionEnded, setSessionEnded] = useState(false);
  // Bumped to restart the watcher (app back in the foreground while offline).
  const [attempt, setAttempt] = useState(0);
  // The connection as shown (web sign-in states included), for the retry on resume.
  const connectionRef = useRef<HubConnection>(connection);

  useEffect(() => {
    if (!isWeb) return;
    const stop = new AbortController();
    webSession(stop.signal)
      .then((s) => !stop.signal.aborted && setWebAuth(s))
      .catch(() => !stop.signal.aborted && setWebAuth("unreachable"));
    return () => stop.abort();
  }, [sessionCheck]);

  const signedIn = webAuth === "signedIn";

  // A 401 from /v1 (webClient) or /api (loggerApi) while signed in.
  // Only a signed-in tab makes these requests (the client and the data pages
  // exist only then), so this is always a session that was there.
  const endSession = useCallback(() => {
    setSessionEnded(true);
    setWebAuth("signedOut");
  }, []);
  useEffect(() => (isWeb ? onSessionEnded(endSession) : undefined), [endSession]);

  const client = useMemo<HubClient | null>(() => {
    if (isWeb) return signedIn ? webClient(endSession) : null;
    if (!paired) return null;
    return directClient(paired.host, paired.port, paired.token);
  }, [paired, signedIn, endSession]);

  // The client the shown state came from. A retry with the same client keeps
  // the state on screen: clearing it showed Waiting and unmounted the whole
  // stack, so coming back from the file picker or share sheet while the
  // stream had dropped closed the sheet that opened it.
  const stateClient = useRef<HubClient | null>(null);

  useEffect(() => {
    if (stateClient.current !== client) {
      stateClient.current = client;
      // Resetting on a new hub is the point of this effect.
      setState(null);
    }
    if (!client) {
      if (isWeb) return; // the web's connection comes from webAuth below
      // Native only: "connecting" while secure storage is read, then "unpaired".
      // eslint-disable-next-line react-hooks/set-state-in-effect
      setConnection(paired === null ? "unpaired" : "connecting");
      return;
    }
    if (!isWeb) {
      try {
        requirePinning();
      } catch (e) {
        console.warn(String((e as Error).message));
        setConnection("offline");
        return;
      }
    }
    setConnection("connecting");
    const stop = new AbortController();
    // A hub with no time zone runs its schedules in UTC. Tell it this
    // device's, once per connection, as the iOS app does (NetworkHub.receive).
    let sentTimeZone = false;
    if (isWeb) {
      client
        .health(stop.signal)
        .then((h) => setWebName(h.name))
        .catch(() => {});
    }
    void watchState(client, {
      signal: stop.signal,
      // A stopped watcher still reports its last "disconnected"; ignore it, or
      // leaving the hub would land on "Can't reach the hub" instead of pairing.
      onState: (s) => {
        if (stop.signal.aborted) return;
        if (s.timeZone == null && !sentTimeZone) {
          sentTimeZone = true;
          const timeZone = Intl.DateTimeFormat().resolvedOptions().timeZone;
          if (timeZone) void client.command({ type: "setTimeZone", timeZone }).catch(() => {});
        }
        setState(s);
        setConnection("live");
      },
      onConnection: (live) => {
        if (!stop.signal.aborted) setConnection(live ? "live" : "offline");
      },
      onError: (error, willRetry) => {
        if (stop.signal.aborted) return;
        if (error instanceof HubUnauthorizedError) {
          // Web: the session ran out (webClient already went "signedOut").
          // Android: removed on the hub (or the token is gone): pair again.
          if (!isWeb) void clearPairedHub();
          return;
        }
        if (!willRetry || connectionRef.current !== "live") setConnection("offline");
      },
    });
    return () => stop.abort();
  }, [client, paired, attempt]);

  useEffect(() => {
    const sub = AppState.addEventListener("change", (s) => {
      if (s !== "active" || connectionRef.current !== "offline") return;
      setAttempt((n) => n + 1);
      if (isWeb) setSessionCheck((n) => n + 1);
    });
    return () => sub.remove();
  }, []);

  const send = useCallback(
    async (cmd: HubCommand): Promise<void> => {
      if (!client) throw new HubError("Not paired with a hub");
      await client.command(cmd);
    },
    [client],
  );

  const unpair = useCallback(async (): Promise<void> => {
    if (isWeb) return;
    await clearPairedHub();
  }, []);

  const signIn = useCallback(async (password: string): Promise<void> => {
    await webSignIn(password);
    setSessionEnded(false);
    setWebAuth("signedIn");
  }, []);

  const signOut = useCallback(async (): Promise<void> => {
    await webSignOut();
    setSessionEnded(false);
    setWebAuth("signedOut");
  }, []);

  const hubName = state?.hub.name ?? (isWeb ? webName : (paired?.name ?? null));

  // Web, before or without a session: the sign-in states stand in for the stream's.
  const shown: HubConnection = !isWeb || signedIn
    ? connection
    : webAuth === "off"
      ? "webOff"
      : webAuth === "signedOut"
        ? "signedOut"
        : webAuth === "unreachable"
          ? "offline"
          : "connecting";
  // Keeps the shown state from a signed-out session off the screen.
  const shownState = !isWeb || signedIn ? state : null;

  useEffect(() => {
    connectionRef.current = shown;
  }, [shown]);

  const value = useMemo<HubContextValue>(
    () => ({ state: shownState, connection: shown, hubName, send, client, unpair, signIn, signOut, sessionEnded }),
    [shownState, shown, hubName, send, client, unpair, signIn, signOut, sessionEnded],
  );
  return <HubContext.Provider value={value}>{children}</HubContext.Provider>;
}
