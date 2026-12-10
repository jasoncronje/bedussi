/**
 * What this phone remembers, like the iOS app's @AppStorage (SettingsKey):
 * the temperature unit and which profile it shows. Kept in expo-secure-store,
 * which is only a small key-value store here; nothing in it is secret.
 */

import { createContext, useContext, useEffect, useMemo, useState, type ReactNode } from 'react';

import type { TemperatureUnit } from '@/design/format';

import { native } from './native';

type Store = { getItemAsync(key: string): Promise<string | null>; setItemAsync(key: string, value: string): Promise<void> };

// eslint-disable-next-line @typescript-eslint/no-require-imports -- loaded only when this build has the native module
const store: Store | null = native.secureStore ? (require('expo-secure-store') as Store) : null;

const keys = { unit: 'temperatureUnit', profileID: 'profileID', ringProfileID: 'ringProfileID' } as const;

interface Settings {
  unit: TemperatureUnit;
  setUnit(unit: TemperatureUnit): void;
  /** The profile this phone shows; empty until one is picked. */
  profileID: string;
  setProfileID(id: string): void;
  /** The profile whose alarms ring on this phone. */
  ringProfileID: string;
  setRingProfileID(id: string): void;
}

const SettingsContext = createContext<Settings | null>(null);

function remember(key: string, value: string) {
  store?.setItemAsync(key, value).catch(() => {});
}

export function SettingsProvider({ children }: { children: ReactNode }) {
  const [unit, setUnitState] = useState<TemperatureUnit>('scale');
  const [profileID, setProfileState] = useState('');
  const [ringProfileID, setRingState] = useState('');

  useEffect(() => {
    if (!store) return;
    const s = store;
    Promise.all([s.getItemAsync(keys.unit), s.getItemAsync(keys.profileID), s.getItemAsync(keys.ringProfileID)])
      .then(([u, p, r]) => {
        if (u === 'scale' || u === 'celsius' || u === 'fahrenheit') setUnitState(u);
        if (p) setProfileState(p);
        if (r) setRingState(r);
      })
      .catch(() => {});
  }, []);

  const value = useMemo<Settings>(
    () => ({
      unit,
      setUnit(next) {
        setUnitState(next);
        remember(keys.unit, next);
      },
      profileID,
      setProfileID(id) {
        setProfileState(id);
        remember(keys.profileID, id);
      },
      ringProfileID,
      setRingProfileID(id) {
        setRingState(id);
        remember(keys.ringProfileID, id);
      },
    }),
    [unit, profileID, ringProfileID],
  );

  return <SettingsContext.Provider value={value}>{children}</SettingsContext.Provider>;
}

export function useSettings(): Settings {
  const value = useContext(SettingsContext);
  if (!value) throw new Error('useSettings() outside <SettingsProvider>');
  return value;
}
