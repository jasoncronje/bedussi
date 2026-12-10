// The one way screens reach the hub. Screens use `useHub()` and nothing else.
//
// Contract (screens may rely on exactly this):
//   state       the hub's latest state, or null before the first event
//   connection  "unpaired" | "connecting" | "live" | "offline"
//   hubName     the paired hub's name, or null
//   send(cmd)   POST /v1/commands; rejects with a hub-client error
//   client      the HubClient for other routes (profiles, alarms, updates),
//               or null when unpaired
//   unpair()    forget the hub on this device
//
// The provider below is a stand-in that serves fixture state, so screens can
// be built before pairing and the live connection exist. The real provider
// (pairing, pinned transport, events stream) replaces its body and keeps
// this contract.

import { createContext, useContext, useMemo, type ReactNode } from "react";
import type { HubClient, HubCommand, HubState } from "@bedussi/hub-client";

export type HubConnection = "unpaired" | "connecting" | "live" | "offline";

export interface HubContextValue {
  state: HubState | null;
  connection: HubConnection;
  hubName: string | null;
  send(cmd: HubCommand): Promise<void>;
  client: HubClient | null;
  unpair(): Promise<void>;
}

const HubContext = createContext<HubContextValue | null>(null);

export function HubProvider({
  children,
  value,
}: {
  children: ReactNode;
  value?: HubContextValue;
}) {
  const fallback = useMemo<HubContextValue>(
    () => ({
      state: null,
      connection: "unpaired",
      hubName: null,
      async send() {
        throw new Error("Not paired with a hub");
      },
      client: null,
      async unpair() {},
    }),
    [],
  );
  return <HubContext.Provider value={value ?? fallback}>{children}</HubContext.Provider>;
}

export function useHub(): HubContextValue {
  const v = useContext(HubContext);
  if (!v) throw new Error("useHub() outside <HubProvider>");
  return v;
}
