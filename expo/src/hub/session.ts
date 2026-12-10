// The paired hub on this device: secure storage, the certificate pin, and a
// tiny store the provider and the pairing hook share. Android only; the web
// build has no pairing (the container holds the hub token).

import * as SecureStore from "expo-secure-store";

import { HubTls } from "../../modules/hub-tls";
import { STORAGE_KEY, hostKey, parseStoredHub, serializeHub, type StoredHub } from "./storage";

type Listener = (hub: StoredHub | null) => void;

let current: StoredHub | null = null;
let loaded: Promise<StoredHub | null> | null = null;
const listeners = new Set<Listener>();

function emit(): void {
  for (const l of listeners) l(current);
}

function applyPin(hub: StoredHub): void {
  HubTls?.setPin(hub.host, hub.port, hub.fp);
}

/** Reads the stored hub once and pins it. Later calls return the same answer. */
export function loadPairedHub(): Promise<StoredHub | null> {
  loaded ??= (async () => {
    let text: string | null = null;
    try {
      text = await SecureStore.getItemAsync(STORAGE_KEY);
    } catch {
      // A keystore that can't be read (e.g. after a backup restore) means unpaired.
    }
    current = parseStoredHub(text);
    if (current) applyPin(current);
    return current;
  })();
  return loaded;
}

export function pairedHub(): StoredHub | null {
  return current;
}

/** Stores a newly paired hub, pins it, and tells the provider. */
export async function savePairedHub(hub: StoredHub): Promise<void> {
  await SecureStore.setItemAsync(STORAGE_KEY, serializeHub(hub));
  if (current && hostKey(current.host, current.port) !== hostKey(hub.host, hub.port)) {
    HubTls?.clearPin(current.host, current.port);
  }
  current = hub;
  loaded = Promise.resolve(hub);
  applyPin(hub);
  emit();
}

/** Forgets the hub: storage and every pin. */
export async function clearPairedHub(): Promise<void> {
  current = null;
  loaded = Promise.resolve(null);
  HubTls?.clearAllPins();
  emit();
  await SecureStore.deleteItemAsync(STORAGE_KEY);
}

/**
 * After a failed pairing attempt pinned `host:port` temporarily, puts the
 * pin back as it was: the paired hub's, or none.
 */
export function restorePin(host: string, port: number): void {
  if (current && hostKey(current.host, current.port) === hostKey(host, port)) applyPin(current);
  else HubTls?.clearPin(host, port);
}

export function subscribePairedHub(listener: Listener): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}
