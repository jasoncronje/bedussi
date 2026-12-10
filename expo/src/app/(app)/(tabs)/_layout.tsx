import { TabList, TabSlot, TabTrigger, Tabs } from 'expo-router/ui';

import { AlarmOverlay } from '@/components/alarms/AlarmRinging';
import { NoProfile } from '@/components/NoProfile';
import { TabBarFrame, TabButton } from '@/components/TabBar';
import { useBed } from '@/components/useBed';

/** The two tabs for the profile this phone shows (MainView.swift). */
export default function TabsLayout() {
  const { profile } = useBed();
  if (!profile) return <NoProfile />;
  return (
    <Tabs>
      <TabSlot />
      {/* TabList must be a direct child of Tabs: that is where Tabs reads
          its triggers from. The capsule is its slot. */}
      <TabList asChild>
        <TabBarFrame>
          <TabTrigger name="index" href="/" asChild>
            <TabButton symbol="bed.double.fill" label="Bed" />
          </TabTrigger>
          <TabTrigger name="sleep" href="/sleep" asChild>
            <TabButton symbol="moon.zzz.fill" label="Sleep" />
          </TabTrigger>
        </TabBarFrame>
      </TabList>
      <AlarmOverlay />
    </Tabs>
  );
}
