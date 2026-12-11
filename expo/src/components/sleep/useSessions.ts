/**
 * The hub's sessions as the settings screens edit them: the rules and the
 * bed-mode setting, the rebuild and how it went, and every night and nap
 * with the deleted ones (docs/API.md "Session settings", "Hand edits",
 * "Rebuilds and hindsight"). One store per hub, shared by the screens.
 */

import type { HubClient, Session, SessionEdit, SessionSettingsChange, SessionSettingsReply } from '@bedussi/hub-client';
import { useMemo, useSyncExternalStore } from 'react';

import { useHub } from '@/hub/context';

import { errorText, isNotFound } from '../hub/format';
import { invalidateNights } from './useNights';

interface SessionsState {
  /** Null until read. */
  settings: SessionSettingsReply | null;
  /** Every session the list shows, deleted ones too; null until read. */
  sessions: Session[] | null;
  /** False on a hub too old for these routes. */
  hasRoutes: boolean;
  /** A change or an edit is on its way to the hub. */
  saving: boolean;
  errorMessage: string | null;
}

const empty: SessionsState = { settings: null, sessions: null, hasRoutes: true, saving: false, errorMessage: null };

/** How many sessions the list reads: about a month for two sleepers who nap. */
const listLimit = 120;
/** How often the rebuild is asked how it is going. It takes a few seconds. */
const pollMs = 1000;

class SessionsStore {
  state: SessionsState = empty;
  private listeners = new Set<() => void>();
  private poll: ReturnType<typeof setTimeout> | null = null;

  constructor(private readonly client: HubClient) {}

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  private set(change: Partial<SessionsState>) {
    this.state = { ...this.state, ...change };
    this.listeners.forEach((l) => l());
  }

  /** Takes the hub's answer, and keeps asking while a rebuild runs. When it ends the sessions are read again. */
  private took(settings: SessionSettingsReply) {
    const wasRunning = this.state.settings?.rebuild.running ?? false;
    this.set({ settings, hasRoutes: true });
    if (settings.rebuild.running) {
      if (this.poll) clearTimeout(this.poll);
      this.poll = setTimeout(() => {
        this.poll = null;
        void this.loadSettings();
      }, pollMs);
    } else if (wasRunning) {
      invalidateNights();
      void this.loadSessions();
    }
  }

  loadSettings = async () => {
    try {
      this.took(await this.client.sessionSettings());
    } catch (e) {
      if (isNotFound(e)) this.set({ hasRoutes: false });
      else this.set({ errorMessage: errorText(e) });
    }
  };

  loadSessions = async () => {
    try {
      this.set({ sessions: await this.client.sessions({ deleted: true, limit: listLimit }) });
    } catch (e) {
      this.set({ errorMessage: errorText(e) });
    }
  };

  /** Changes rules or the bed mode. The hub starts a rebuild itself when the rules say so. */
  change = async (change: SessionSettingsChange) => {
    this.set({ saving: true });
    try {
      this.took(await this.client.setSessionSettings(change));
    } catch (e) {
      this.set({ errorMessage: errorText(e) });
    } finally {
      this.set({ saving: false });
    }
  };

  rebuild = async () => {
    try {
      this.took(await this.client.rebuildSessions());
    } catch (e) {
      this.set({ errorMessage: errorText(e) });
    }
  };

  private put(session: Session) {
    const list = this.state.sessions ?? [];
    const known = list.some((s) => s.id === session.id);
    this.set({ sessions: known ? list.map((s) => (s.id === session.id ? session : s)) : [session, ...list] });
    invalidateNights();
  }

  /** One session, read from the hub when the list doesn't have it. */
  find = async (id: number): Promise<Session | null> => {
    const known = this.state.sessions?.find((s) => s.id === id);
    if (known) return known;
    try {
      const { session } = await this.client.session(id);
      const list = this.state.sessions ?? [];
      if (!list.some((s) => s.id === id)) this.set({ sessions: [session, ...list] });
      return session;
    } catch (e) {
      if (!isNotFound(e)) this.set({ errorMessage: errorText(e) });
      return null;
    }
  };

  private async send(run: () => Promise<Session>): Promise<Session | null> {
    this.set({ saving: true });
    try {
      const session = await run();
      this.put(session);
      return session;
    } catch (e) {
      this.set({ errorMessage: errorText(e) });
      return null;
    } finally {
      this.set({ saving: false });
    }
  }

  /** Flips night and nap or moves the times. */
  edit = (id: number, edit: SessionEdit) => this.send(() => this.client.editSession(id, edit));

  /** Marks it deleted. The hub keeps it, so `restore` brings it back. */
  remove = (id: number) => this.send(() => this.client.deleteSession(id));

  restore = (id: number) => this.send(() => this.client.editSession(id, { deleted: false }));

  dismissError = () => this.set({ errorMessage: null });
}

const stores = new WeakMap<HubClient, SessionsStore>();
const noop = () => () => {};

export function useSessions() {
  const { client } = useHub();
  const store = useMemo(() => {
    if (!client) return null;
    let s = stores.get(client);
    if (!s) {
      s = new SessionsStore(client);
      stores.set(client, s);
    }
    return s;
  }, [client]);
  const state = useSyncExternalStore(store?.subscribe ?? noop, () => store?.state ?? empty);
  return useMemo(
    () => ({
      ...state,
      loadSettings: store?.loadSettings ?? (async () => {}),
      loadSessions: store?.loadSessions ?? (async () => {}),
      change: store?.change ?? (async () => {}),
      rebuild: store?.rebuild ?? (async () => {}),
      find: store?.find ?? (async () => null),
      edit: store?.edit ?? (async () => null),
      remove: store?.remove ?? (async () => null),
      restore: store?.restore ?? (async () => null),
      dismissError: store?.dismissError ?? (() => {}),
    }),
    [state, store],
  );
}
