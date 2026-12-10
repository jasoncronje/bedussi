/** A profile's nights from the hub, newest last (BedStore.loadNights). */

import type { Session, Zone } from '@bedussi/hub-client';
import { useEffect, useState } from 'react';

import { useHub } from '@/hub/context';

import { profileSide } from '../model';

const cache = new Map<string, Session[]>();

export function useNights(zone: Zone): { nights: Session[]; loading: boolean } {
  const { client } = useHub();
  const who = zone === 'both' ? 'bed' : profileSide(zone);
  const [nights, setNights] = useState<Session[]>(() => cache.get(who) ?? []);
  const [loading, setLoading] = useState(!cache.has(who));
  const [seenWho, setSeenWho] = useState(who);
  if (seenWho !== who) {
    setSeenWho(who);
    setNights(cache.get(who) ?? []);
    setLoading(!cache.has(who));
  }
  useEffect(() => {
    if (!client) return;
    let live = true;
    client
      .sessions({ side: who, limit: 30 })
      .then((list) => {
        const sorted = list.filter((s) => s.kind === 'night').sort((a, b) => a.outMs - b.outMs);
        cache.set(who, sorted);
        if (live) setNights(sorted);
      })
      .catch(() => {})
      .finally(() => live && setLoading(false));
    return () => {
      live = false;
    };
  }, [client, who]);
  return { nights, loading };
}
