/**
 * Presence labels from the hub (BedStore's labels, loadLabels, addLabel,
 * removeLabel), shared by every screen that shows them.
 */

import type { HubClient, PresenceLabel, Side } from '@bedussi/hub-client';
import { useMemo, useSyncExternalStore } from 'react';

import { useHub } from '@/hub/context';

import { errorText, isNotFound } from '../hub/format';

interface LabelsState {
  labels: PresenceLabel[];
  /** False on a hub too old for the labels routes. */
  hasLabels: boolean;
  errorMessage: string | null;
}

class LabelsStore {
  state: LabelsState = { labels: [], hasLabels: true, errorMessage: null };
  private listeners = new Set<() => void>();

  constructor(private readonly client: HubClient) {}

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  private set(change: Partial<LabelsState>) {
    this.state = { ...this.state, ...change };
    this.listeners.forEach((l) => l());
  }

  load = async () => {
    try {
      this.set({ labels: await this.client.presenceLabels({ limit: 200 }), hasLabels: true });
    } catch (e) {
      if (isNotFound(e)) this.set({ hasLabels: false });
      else this.set({ errorMessage: errorText(e) });
    }
  };

  /** Records "in bed" or "out of bed" on a side now. Changes nothing on the bed. */
  add = async (side: Side, state: 'in' | 'out'): Promise<PresenceLabel | null> => {
    try {
      const label = await this.client.addPresenceLabel({ side, state });
      this.set({ labels: [label, ...this.state.labels] });
      return label;
    } catch (e) {
      this.set({ errorMessage: errorText(e) });
      return null;
    }
  };

  remove = async (label: PresenceLabel) => {
    try {
      await this.client.deletePresenceLabel(label.id);
      this.set({ labels: this.state.labels.filter((l) => l.id !== label.id) });
    } catch (e) {
      this.set({ errorMessage: errorText(e) });
    }
  };

  dismissError = () => this.set({ errorMessage: null });
}

const stores = new WeakMap<HubClient, LabelsStore>();
const empty: LabelsState = { labels: [], hasLabels: true, errorMessage: null };
const noop = () => () => {};

/** The newest label on each side, from a list in any order. */
export function latestOn(labels: PresenceLabel[], side: Side): PresenceLabel | null {
  let best: PresenceLabel | null = null;
  for (const l of labels) {
    if (l.side !== side) continue;
    if (!best || l.atMs > best.atMs || (l.atMs === best.atMs && l.id > best.id)) best = l;
  }
  return best;
}

export function useLabels() {
  const { client } = useHub();
  const store = useMemo(() => {
    if (!client) return null;
    let s = stores.get(client);
    if (!s) {
      s = new LabelsStore(client);
      stores.set(client, s);
    }
    return s;
  }, [client]);
  const state = useSyncExternalStore(store?.subscribe ?? noop, () => store?.state ?? empty);
  return {
    ...state,
    load: store?.load ?? (async () => {}),
    add: store?.add ?? (async () => null),
    remove: store?.remove ?? (async () => {}),
    dismissError: store?.dismissError ?? (() => {}),
  };
}
