import { Stack } from 'expo-router';

import { AlarmNotifier } from '@/components/alarms/AlarmNotifier';
import { Waiting } from '@/components/Waiting';
import { useTheme } from '@/design';
import { useHub } from '@/hub/context';

/** Owns the connection to the hub and shows the app once the first state arrives (ConnectedView.swift). */
export default function AppLayout() {
  const { colors } = useTheme();
  const { state } = useHub();
  if (!state) return <Waiting />;
  return (
    <>
      <AlarmNotifier />
      <Stack screenOptions={{ headerShown: false, contentStyle: { backgroundColor: colors.background }, animation: 'ios_from_right' }}>
        {/* Sheets on iOS: they slide up over the screen they came from. */}
        <Stack.Screen name="profile/[id]" options={{ presentation: 'modal', animation: 'slide_from_bottom' }} />
        <Stack.Screen name="pairing" options={{ presentation: 'modal', animation: 'slide_from_bottom' }} />
        <Stack.Screen name="alarm/[id]" options={{ presentation: 'modal', animation: 'slide_from_bottom' }} />
        <Stack.Screen name="routine/[id]" options={{ presentation: 'modal', animation: 'slide_from_bottom' }} />
        <Stack.Screen name="eight-sleep" options={{ presentation: 'modal', animation: 'slide_from_bottom' }} />
      </Stack>
    </>
  );
}
