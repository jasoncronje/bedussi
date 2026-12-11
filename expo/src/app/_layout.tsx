import {
  Inter_300Light,
  Inter_400Regular,
  Inter_500Medium,
  Inter_600SemiBold,
  Inter_700Bold,
  useFonts,
} from '@expo-google-fonts/inter';
import { router, Stack, useGlobalSearchParams, usePathname } from 'expo-router';
import { StatusBar } from 'expo-status-bar';
import { useEffect, useRef, type ReactNode } from 'react';
import { Platform } from 'react-native';

import { SettingsProvider } from '@/components/settings';
import { useTheme } from '@/design';
import { isMockHub, MockHubProvider } from '@/dev/MockHub';
import { hasHub, HubProvider, useHub } from '@/hub/context';

/** The real hub, or the pretend one while EXPO_PUBLIC_MOCK_HUB is set (development only). */
function Hub({ children }: { children: ReactNode }) {
  if (__DEV__ && isMockHub) return <MockHubProvider>{children}</MockHubProvider>;
  return <HubProvider>{children}</HubProvider>;
}

/** Where this page load asked to go: a deep link (/nights/2026-12-09) the sign-in screen stands in front of. */
const requestedPath = Platform.OS === 'web' && typeof window !== 'undefined' ? window.location.pathname + window.location.search : null;

const isDoor = (path: string) => path === '/sign-in' || path === '/onboarding';

/**
 * Web: the page to go back to once signed in. Sign-in takes the place of
 * whatever was asked for (a deep link, or the page open when the session
 * ran out); after it the app returns there rather than to Bed.
 */
function useReturnAfterSignIn(signingIn: boolean) {
  const path = usePathname();
  const params = useGlobalSearchParams();
  const target = useRef<string | null>(requestedPath && !isDoor(requestedPath) ? requestedPath : null);

  // Follow the page while the app shows; the browser's URL keeps the query too.
  useEffect(() => {
    if (Platform.OS !== 'web' || signingIn || isDoor(path)) return;
    target.current = window.location.pathname + window.location.search;
  }, [path, params, signingIn]);

  const wasSigningIn = useRef(signingIn);
  useEffect(() => {
    const was = wasSigningIn.current;
    wasSigningIn.current = signingIn;
    if (Platform.OS !== 'web' || !was || signingIn) return;
    const to = target.current;
    if (!to || to === '/') return;
    // After the guard has moved off sign-in, which lands on Bed.
    const t = setTimeout(() => router.replace(to as Parameters<typeof router.replace>[0]), 0);
    return () => clearTimeout(t);
  }, [signingIn]);
}

/** Onboarding until a hub is chosen (web: sign-in until signed in), then the bed (RootView.swift). */
function Root() {
  const { colors } = useTheme();
  const { connection } = useHub();
  const paired = hasHub(connection);
  const signingIn = connection === 'signedOut' || connection === 'webOff';
  useReturnAfterSignIn(signingIn);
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
