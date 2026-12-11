import { Slot, Stack } from 'expo-router';

import { Waiting } from '@/components/Waiting';
import { Shell } from '@/desktop/Shell';
import { useDesktop } from '@/desktop/useDesktop';
import { useTheme } from '@/design';
import { useHub } from '@/hub/context';

/**
 * The web's version of _layout.tsx. A narrow window is the phone app, the
 * same stack and sheets. From 1024 px wide it is the desktop layout: the
 * sidebar and one page at a time beside it, the browser's own history for
 * back and forward, and sheets drawn in the page (Screen, SheetScreen and
 * Sheet read useDesktop()).
 */
export default function AppLayout() {
  const { colors } = useTheme();
  const { state } = useHub();
  const desktop = useDesktop();
  if (!state) return <Waiting />;
  if (desktop) {
    return (
      <Shell>
        <Slot />
      </Shell>
    );
  }
  return (
    <Stack screenOptions={{ headerShown: false, contentStyle: { backgroundColor: colors.background }, animation: 'ios_from_right' }}>
      <Stack.Screen name="profile/[id]" options={{ presentation: 'modal', animation: 'slide_from_bottom' }} />
      <Stack.Screen name="pairing" options={{ presentation: 'modal', animation: 'slide_from_bottom' }} />
      <Stack.Screen name="alarm/[id]" options={{ presentation: 'modal', animation: 'slide_from_bottom' }} />
      <Stack.Screen name="eight-sleep" options={{ presentation: 'modal', animation: 'slide_from_bottom' }} />
    </Stack>
  );
}
