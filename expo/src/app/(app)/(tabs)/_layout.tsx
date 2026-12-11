import { TabList, TabSlot, TabTrigger, Tabs } from 'expo-router/ui';
import { View } from 'react-native';

import { AlarmNotifier } from '@/components/alarms/AlarmNotifier';
import { AlarmOverlay } from '@/components/alarms/AlarmRinging';
import { NoProfile } from '@/components/NoProfile';
import { TabBarFrame, TabButton } from '@/components/TabBar';
import { useBed } from '@/components/useBed';
import { useDesktop } from '@/desktop/useDesktop';

/** The two tabs for the profile this phone shows (MainView.swift). */
export default function TabsLayout() {
  const { profile } = useBed();
  // The web's desktop layout has its sidebar instead of the tab bar, and
  // shows the alarm over every page (desktop/Shell.tsx). Always false on native.
  const desktop = useDesktop();
  if (!profile) return <NoProfile />;
  const triggers = (
    <>
      <TabTrigger name="index" href="/" asChild>
        <TabButton symbol="bed.double.fill" label="Bed" />
      </TabTrigger>
      <TabTrigger name="sleep" href="/sleep" asChild>
        <TabButton symbol="moon.zzz.fill" label="Sleep" />
      </TabTrigger>
    </>
  );
  return (
    <Tabs>
      <TabSlot />
      {/* TabList must be a direct child of Tabs: that is where Tabs reads
          its triggers from. The capsule is its slot. */}
      <TabList asChild>
        {desktop ? <View style={{ display: 'none' }}>{triggers}</View> : <TabBarFrame>{triggers}</TabBarFrame>}
      </TabList>
      {desktop ? null : <AlarmOverlay />}
      <AlarmNotifier />
    </Tabs>
  );
}
