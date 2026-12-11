import {
  Inter_300Light,
  Inter_400Regular,
  Inter_500Medium,
  Inter_600SemiBold,
  Inter_700Bold,
  useFonts,
} from '@expo-google-fonts/inter';
import { Stack } from 'expo-router';
import { StatusBar } from 'expo-status-bar';
import type { ReactNode } from 'react';

import { SettingsProvider } from '@/components/settings';
import { useTheme } from '@/design';
import { isMockHub, MockHubProvider } from '@/dev/MockHub';
import { hasHub, HubProvider, useHub } from '@/hub/context';

/** The real hub, or the pretend one while EXPO_PUBLIC_MOCK_HUB is set (development only). */
function Hub({ children }: { children: ReactNode }) {
  if (__DEV__ && isMockHub) return <MockHubProvider>{children}</MockHubProvider>;
  return <HubProvider>{children}</HubProvider>;
}

/** Onboarding until a hub is chosen (web: sign-in until signed in), then the bed (RootView.swift). */
function Root() {
  const { colors } = useTheme();
  const { connection } = useHub();
  const paired = hasHub(connection);
  const signingIn = connection === 'signedOut' || connection === 'webOff';
  return (
    <Stack screenOptions={{ headerShown: false, contentStyle: { backgroundColor: colors.background }, animation: 'fade' }}>
      <Stack.Protected guard={paired}>
        <Stack.Screen name="(app)" />
      </Stack.Protected>
      <Stack.Protected guard={connection === 'unpaired'}>
        <Stack.Screen name="onboarding" />
      </Stack.Protected>
      <Stack.Protected guard={signingIn}>
        <Stack.Screen name="sign-in" />
      </Stack.Protected>
    </Stack>
  );
}

export default function RootLayout() {
  const [fontsLoaded, fontError] = useFonts({
    Inter_300Light,
    Inter_400Regular,
    Inter_500Medium,
    Inter_600SemiBold,
    Inter_700Bold,
  });

  // Render nothing until Inter is in, so no text flashes in the fallback face.
  if (!fontsLoaded && !fontError) return null;

  return (
    <SettingsProvider>
      <Hub>
        <StatusBar style="auto" />
        <Root />
      </Hub>
    </SettingsProvider>
  );
}
