/** One night for the shown profile, by its evening's date (YYYY-MM-DD), from the logger's summary (web). */

import { Redirect, useLocalSearchParams } from 'expo-router';

import { NightPage } from '@/desktop/NightPage';

export default function NightScreen() {
  const { day } = useLocalSearchParams<{ day: string }>();
  if (!/^\d{4}-\d{2}-\d{2}$/.test(day ?? '')) return <Redirect href="/nights" />;
  return <NightPage key={day} day={day} />;
}
