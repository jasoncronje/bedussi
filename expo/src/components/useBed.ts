/**
 * The bed as the screens read it: the hub's state, the profile this phone
 * shows, and the store's helpers (send, save, canControl), like BedStore.
 */

import { HubHttpError, profileSaveCommand, type HubCommand, type HubState, type Profile } from '@bedussi/hub-client';
import { useCallback, useState } from 'react';

import { useHub } from '@/hub/context';

import { useSettings } from './settings';

function commandError(error: unknown): string {
  if (error instanceof HubHttpError && error.detail) return error.detail;
  return error instanceof Error ? error.message : String(error);
}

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
      setError(null);
      hub.send(cmd).catch((e: unknown) => setError(commandError(e)));
    },
    [hub],
  );

  /** Saves a copy of `profile` with `edit` applied. */
  const save = useCallback((p: Profile, edit: (copy: Profile) => Profile) => send({ type: 'saveProfile', profile: edit(p) }), [send]);

  /** The hub checks the original revisions before it switches either sleeper. */
  const claim = useCallback(
    async (p: Profile, others: Profile[] = []): Promise<string | null> => {
      try {
        await hub.send(profileSaveCommand(p, others));
        return null;
      } catch (e) {
        return commandError(e);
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
