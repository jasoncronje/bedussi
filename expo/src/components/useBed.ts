/**
 * The bed as the screens read it: the hub's state, the profile this phone
 * shows, and the store's helpers (send, save, canControl), like BedStore.
 */

import type { HubCommand, HubState, Profile } from '@bedussi/hub-client';
import { useCallback, useState } from 'react';

import { useHub } from '@/hub/context';

import { useSettings } from './settings';

export function useBed() {
  const hub = useHub();
  const settings = useSettings();
  const [error, setError] = useState<string | null>(null);
  const state = hub.state;
  const profile: Profile | null = state ? (state.profiles.find((p) => p.id === settings.profileID) ?? state.profiles[0] ?? null) : null;

  const isOffline = hub.connection === 'offline' || hub.connection === 'connecting';
  /** Eight Sleep's software still runs the bed: the hub refuses bed commands. */
  const isReadOnly = !isOffline && state?.hub.mode === 'shadow';
  const canControl = !isOffline && !isReadOnly;

  const send = useCallback(
    (cmd: HubCommand) => {
      hub.send(cmd).catch((e: unknown) => setError(e instanceof Error ? e.message : String(e)));
    },
    [hub],
  );

  /** Saves a copy of `profile` with `edit` applied. */
  const save = useCallback((p: Profile, edit: (copy: Profile) => Profile) => send({ type: 'saveProfile', profile: edit(p) }), [send]);

  /** Pauses `others`, then saves `profile`, waiting for the hub at each step. Returns an error or null. */
  const claim = useCallback(
    async (p: Profile, others: Profile[]): Promise<string | null> => {
      try {
        for (const other of others) {
          if (!other.isPaused) await hub.send({ type: 'saveProfile', profile: { ...other, isPaused: true } });
        }
        await hub.send({ type: 'saveProfile', profile: p });
        return null;
      } catch (e) {
        return e instanceof Error ? e.message : String(e);
      }
    },
    [hub],
  );

  return {
    hub,
    state: state as HubState | null,
    profile,
    isOffline,
    isReadOnly,
    canControl,
    send,
    save,
    claim,
    error,
    clearError: () => setError(null),
  };
}
