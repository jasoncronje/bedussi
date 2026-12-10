import { TabList, TabSlot, TabTrigger, Tabs } from 'expo-router/ui';
import { View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { AlarmOverlay } from '@/components/alarms/AlarmRinging';
import { Glass } from '@/components/Glass';
import { NoProfile } from '@/components/NoProfile';
import { TabButton, tabBarStyles } from '@/components/TabBar';
import { useBed } from '@/components/useBed';

/** The two tabs for the profile this phone shows (MainView.swift). */
export default function TabsLayout() {
  const insets = useSafeAreaInsets();
  const { profile } = useBed();
  if (!profile) return <NoProfile />;
  return (
    <Tabs>
      <TabSlot />
      <View style={[tabBarStyles.wrap, { bottom: insets.bottom + 12 }]} pointerEvents="box-none">
        <Glass radius={32} style={tabBarStyles.bar}>
          <TabList style={{ flexDirection: 'row' }}>
            <TabTrigger name="index" href="/" asChild>
              <TabButton symbol="bed.double.fill" label="Bed" />
            </TabTrigger>
            <TabTrigger name="sleep" href="/sleep" asChild>
              <TabButton symbol="moon.zzz.fill" label="Sleep" />
            </TabTrigger>
          </TabList>
        </Glass>
      </View>
      <AlarmOverlay />
    </Tabs>
  );
}
