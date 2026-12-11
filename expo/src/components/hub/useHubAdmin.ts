/**
 * The hub's admin side (HubAdminModel.swift): status, updates, logs, phones
 * and export. One store per hub client, shared by the Hub, Logs and Paired
 * phones screens. Nothing installs unless `install` is called, which the
 * screen does only after the person confirms.
 */

import type { DevicesReply, DeviceInfo, HubClient, LogsReply, StorageReply, UpdateChannel, UpdateLast, UpdateStatus } from '@bedussi/hub-client';
import Constants from 'expo-constants';
import { useMemo, useSyncExternalStore } from 'react';

import { useHub } from '@/hub/context';

import { handOnExport } from './exportFile';
import { errorText, isNotFound } from './format';
import { checkForUpdate, installRelease, rollbackRelease, type AvailableRelease, type UpdateOffer, type UpdateStep } from './release';

export type Install =
  | { kind: 'running'; target: string; step: UpdateStep; isRollback: boolean }
  | { kind: 'finished'; last: UpdateLast | null }
  | { kind: 'failed'; message: string };

export interface HubAdminState {
  update: UpdateStatus | null;
  logs: LogsReply | null;
  /** The phone's clock when `logs` arrived, to compare with the hub's. */
  logsReceivedAt: number | null;
  storage: StorageReply | null;
  devices: DevicesReply | null;
  offer: UpdateOffer | null;
  checkedAt: number | null;
  isChecking: boolean;
  checkError: string | null;
  install: Install | null;
  isRestarting: boolean;
  /** False on a hub too old for the logs route; false for updates on one too old for the update routes. */
  hasLogs: boolean;
  hasUpdates: boolean;
  errorMessage: string | null;
}

/** GitHub allows 60 requests an hour per address; check a few times a day. */
const checkIntervalMs = 6 * 3600 * 1000;

const appVersion = Constants.expoConfig?.version ?? '0.0.0';

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

const initial: HubAdminState = {
  update: null,
  logs: null,
  logsReceivedAt: null,
  storage: null,
  devices: null,
  offer: null,
  checkedAt: null,
  isChecking: false,
  checkError: null,
  install: null,
  isRestarting: false,
  hasLogs: true,
  hasUpdates: true,
  errorMessage: null,
};

class HubAdminStore {
  state: HubAdminState = initial;
  private listeners = new Set<() => void>();

  constructor(private readonly client: HubClient) {}

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  private set(change: Partial<HubAdminState>) {
    this.state = { ...this.state, ...change };
    this.listeners.forEach((l) => l());
  }

  get isInstalling() {
    return this.state.install?.kind === 'running';
  }

  // MARK: Loading

  /** Status, storage and update state; then a check for a new release if the last one is old. */
  refresh = async () => {
    await Promise.all([this.loadStatus(), this.loadStorage(), this.loadUpdate()]);
    const { checkedAt } = this.state;
    if (checkedAt !== null && Date.now() - checkedAt < checkIntervalMs) return;
    await this.checkForUpdate();
  };

  /** For Settings: reads the update state and checks GitHub if the last check is old. */
  checkIfDue = async () => {
    if (!this.state.update) await this.loadUpdate();
    const { checkedAt } = this.state;
    if (checkedAt !== null && Date.now() - checkedAt < checkIntervalMs) return;
    await this.checkForUpdate();
  };

  loadStatus = async () => {
    try {
      const received = Date.now();
      const logs = await this.client.logs(400);
      this.set({ logs, logsReceivedAt: received, hasLogs: true });
    } catch (e) {
      if (isNotFound(e)) this.set({ hasLogs: false });
      else if (!this.state.isRestarting) this.set({ errorMessage: errorText(e) });
    }
  };

  private loadStorage = async () => {
    try {
      this.set({ storage: await this.client.storage() });
    } catch {
      this.set({ storage: null });
    }
  };

  private loadUpdate = async () => {
    try {
      this.set({ update: await this.client.updateStatus(), hasUpdates: true });
    } catch (e) {
      if (isNotFound(e)) this.set({ hasUpdates: false });
    }
  };

  checkForUpdate = async () => {
    const { update, isChecking } = this.state;
    if (!update || isChecking || this.isInstalling) return;
    this.set({ isChecking: true });
    try {
      const offer = await checkForUpdate(update, appVersion);
      this.set({ offer, checkedAt: Date.now(), checkError: null, isChecking: false });
    } catch (e) {
      this.set({ checkError: errorText(e), isChecking: false });
    }
  };

  // MARK: Updates

  /** Installs `release` on the hub. Call only after the person agreed. */
  install = async (release: AvailableRelease) => {
    const target = release.manifest.version;
    this.set({ install: { kind: 'running', target, step: 'downloading', isRollback: false } });
    try {
      const last = await installRelease(this.client, release, (step) =>
        this.set({ install: { kind: 'running', target, step, isRollback: false } }),
      );
      this.set({ install: { kind: 'finished', last } });
    } catch (e) {
      this.set({ install: { kind: 'failed', message: errorText(e) } });
    }
    await this.loadUpdate();
    await this.loadStatus();
    const { install } = this.state;
    if (install?.kind === 'finished' && install.last && install.last.result !== 'rolledBack') {
      this.set({ offer: { kind: 'upToDate', newest: install.last.to } });
    }
  };

  rollback = async () => {
    const previous = this.state.update?.previous;
    if (!previous) return;
    this.set({ install: { kind: 'running', target: previous, step: 'switching', isRollback: true } });
    try {
      const last = await rollbackRelease(this.client, (step) =>
        this.set({ install: { kind: 'running', target: previous, step, isRollback: true } }),
      );
      this.set({ install: { kind: 'finished', last } });
    } catch (e) {
      this.set({ install: { kind: 'failed', message: errorText(e) } });
    }
    await this.loadUpdate();
    await this.loadStatus();
    this.set({ offer: null });
    await this.checkForUpdate();
  };

  dismissInstall = () => this.set({ install: null });

  setChannel = async (channel: UpdateChannel) => {
    if (channel === this.state.update?.channel) return;
    try {
      this.set({ update: await this.client.setUpdateChannel(channel), offer: null });
      await this.checkForUpdate();
    } catch (e) {
      this.set({ errorMessage: errorText(e) });
    }
  };

  // MARK: Restart, phones, export

  /** Restarts the hub program and waits until it answers again. */
  restart = async () => {
    this.set({ isRestarting: true });
    const before = this.state.logs?.startedMs;
    try {
      await this.client.restart();
    } catch (e) {
      this.set({ errorMessage: errorText(e), isRestarting: false });
      return;
    }
    for (let i = 0; i < 20; i++) {
      await sleep(2000);
      await this.loadStatus();
      const started = this.state.logs?.startedMs;
      if (started !== undefined && started !== before) break;
    }
    this.set({ isRestarting: false });
  };

  loadDevices = async () => {
    try {
      this.set({ devices: await this.client.devices() });
    } catch (e) {
      this.set({ errorMessage: errorText(e) });
    }
  };

  remove = async (device: DeviceInfo) => {
    try {
      await this.client.removeDevice(device.id);
      const list = this.state.devices;
      if (list) this.set({ devices: { ...list, devices: list.devices.filter((d) => d.id !== device.id) } });
    } catch (e) {
      this.set({ errorMessage: errorText(e) });
    }
  };

  /** Fetches the hub's database and hands it on: the share sheet on Android, a download on the web. */
  export = async (): Promise<void> => {
    try {
      await handOnExport(await this.client.exportDatabase());
    } catch (e) {
      this.set({ errorMessage: errorText(e) });
    }
  };

  /** A message for an error the screen hit itself. */
  showError = (message: string) => this.set({ errorMessage: message });

  dismissError = () => this.set({ errorMessage: null });
}

const stores = new WeakMap<HubClient, HubAdminStore>();
const offline: HubAdminState = initial;
const noop = () => () => {};

function storeFor(client: HubClient | null): HubAdminStore | null {
  if (!client) return null;
  let store = stores.get(client);
  if (!store) {
    store = new HubAdminStore(client);
    stores.set(client, store);
  }
  return store;
}

const idle = async () => {};

export function useHubAdmin() {
  const { client } = useHub();
  const store = useMemo(() => storeFor(client), [client]);
  const state = useSyncExternalStore(store?.subscribe ?? noop, () => store?.state ?? offline);

  const isInstalling = state.install?.kind === 'running';
  const availableRelease = state.offer?.kind === 'available' ? state.offer.release : null;
  /** How far the hub's clock is from this phone's, in ms (positive: ahead). */
  const clockOffset = state.logs && state.logsReceivedAt !== null ? state.logs.nowMs - state.logsReceivedAt : null;

  return {
    ...state,
    isInstalling,
    availableRelease,
    clockOffset,
    refresh: store?.refresh ?? idle,
    checkIfDue: store?.checkIfDue ?? idle,
    loadStatus: store?.loadStatus ?? idle,
    checkForUpdate: store?.checkForUpdate ?? idle,
    startInstall: store?.install ?? idle,
    rollback: store?.rollback ?? idle,
    dismissInstall: store?.dismissInstall ?? (() => {}),
    setChannel: store?.setChannel ?? idle,
    restart: store?.restart ?? idle,
    loadDevices: store?.loadDevices ?? idle,
    remove: store?.remove ?? idle,
    export: store?.export ?? idle,
    showError: store?.showError ?? (() => {}),
    dismissError: store?.dismissError ?? (() => {}),
  };
}
