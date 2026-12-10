/** Move the Base now, and choose when it moves by itself (ElevationView.swift). */

import type { BasePreset, BaseState } from '@bedussi/hub-client';
import { useEffect, useRef, useState } from 'react';
import { View } from 'react-native';

import { Dropdown, ToggleRow } from '@/components/Controls';
import { AngleRow } from '@/components/elevation/AngleRow';
import { Panel } from '@/components/Glass';
import * as Haptics from '@/components/haptics';
import { KeyPress } from '@/components/Press';
import { LinkRow, SectionLabel } from '@/components/Row';
import { Screen } from '@/components/Screen';
import { Sheet } from '@/components/Sheet';
import { T } from '@/components/Text';
import { PresetPicker } from '@/components/bed/PresetPicker';
import { presetSymbol } from '@/components/model';
import { useBed } from '@/components/useBed';
import { useTheme } from '@/design';

export default function ElevationScreen() {
  const { state, profile, send, save } = useBed();
  const [pendingHead, setPendingHead] = useState<number | null>(null);
  const [pendingFeet, setPendingFeet] = useState<number | null>(null);
  const [editing, setEditing] = useState<BasePreset | null>(null);
  const base = state?.base;
  const shownHead = pendingHead ?? base?.targetHead ?? base?.head ?? 0;
  const shownFeet = pendingFeet ?? base?.targetFeet ?? base?.feet ?? 0;
  const latest = useRef({ head: shownHead, feet: shownFeet });
  useEffect(() => {
    latest.current = { head: shownHead, feet: shownFeet };
  });

  // Taps gather for a moment, then go to the hub as one move.
  useEffect(() => {
    if (pendingHead === null && pendingFeet === null) return;
    Haptics.selection();
    let clear: ReturnType<typeof setTimeout> | undefined;
    const move = setTimeout(() => {
      send({ type: 'moveBase', head: latest.current.head, feet: latest.current.feet });
      clear = setTimeout(() => {
        setPendingHead(null);
        setPendingFeet(null);
      }, 5000);
    }, 400);
    return () => {
      clearTimeout(move);
      if (clear) clearTimeout(clear);
    };
  }, [pendingHead, pendingFeet, send]);

  // The hub took the move: show its own targets again.
  if (pendingHead !== null && base?.targetHead === pendingHead) setPendingHead(null);
  if (pendingFeet !== null && base?.targetFeet === pendingFeet) setPendingFeet(null);

  if (!state || !profile || !base) return null;

  /** Every preset but Flat, which is always 0° and 0°. */
  const editable = state.presets.filter((p) => p.name.toLowerCase() !== 'flat');
  const movesBaseBySchedule = state.presets.length > 0;
  const automation = profile.base ?? {};

  return (
    <Screen title="Elevation">
      <Panel>
        <View style={{ paddingVertical: 16 }}>
          <PresetPicker
            state={state}
            onMove={(preset) => {
              setPendingHead(null);
              setPendingFeet(null);
              send({ type: 'moveBase', head: preset.head, feet: preset.feet });
            }}
          />
        </View>
        <AngleRow name="Head" target={shownHead} current={base.head} limit={base.maxHead} set={setPendingHead} />
        <AngleRow name="Feet" target={shownFeet} current={base.feet} limit={base.maxFeet} set={setPendingFeet} />
      </Panel>

      <SectionLabel>Presets</SectionLabel>
      <Panel>
        {editable.map((preset, index) => (
          <LinkRow
            key={preset.id}
            title={preset.name}
            icon={presetSymbol(preset)}
            showsLine={index > 0}
            value={`${Math.round(preset.head)}° · ${Math.round(preset.feet)}°`}
            onPress={() => setEditing(preset)}
          />
        ))}
      </Panel>

      {movesBaseBySchedule ? (
        <>
          <SectionLabel>Automatic</SectionLabel>
          <Panel>
            <ToggleRow
              title="Move at bedtime"
              showsLine={false}
              value={!!automation.movesAtBedtime}
              onChange={(isOn) =>
                save(profile, (p) => ({
                  ...p,
                  base: {
                    ...p.base,
                    movesAtBedtime: isOn,
                    bedtimePresetID: p.base?.bedtimePresetID ?? state.presets.find((x) => x.name === 'Sleep')?.id ?? state.presets[0]?.id,
                  },
                }))
              }
            />
            {automation.movesAtBedtime ? (
              <Dropdown
                title="Moves to"
                selection={automation.bedtimePresetID ?? ''}
                valueText={state.presets.find((x) => x.id === automation.bedtimePresetID)?.name ?? 'Choose'}
                options={state.presets.map((x) => ({ value: x.id, name: x.name }))}
                onSelect={(id) => save(profile, (p) => ({ ...p, base: { ...p.base, bedtimePresetID: id } }))}
              />
            ) : null}
            <ToggleRow
              title="Flat after the alarm"
              value={!!automation.flatAfterAlarm}
              onChange={(isOn) => save(profile, (p) => ({ ...p, base: { ...p.base, flatAfterAlarm: isOn } }))}
            />
          </Panel>
        </>
      ) : null}

      {editing ? (
        <PresetEditor
          preset={editing}
          base={base}
          onCancel={() => setEditing(null)}
          onSave={(preset) => {
            send({ type: 'savePreset', preset });
            setEditing(null);
          }}
        />
      ) : null}
    </Screen>
  );
}

/** Sets the head and feet angles one preset moves the Base to (PresetEditor.swift). */
function PresetEditor({ preset: start, base, onCancel, onSave }: { preset: BasePreset; base: BaseState; onCancel: () => void; onSave: (p: BasePreset) => void }) {
  const { colors } = useTheme();
  const [preset, setPreset] = useState(start);
  const head = Math.round(base.head ?? 0);
  const feet = Math.round(base.feet ?? 0);
  const isAtBed = Math.round(preset.head) === head && Math.round(preset.feet) === feet;
  const edit = (change: Partial<BasePreset>) => {
    Haptics.selection();
    setPreset((p) => ({ ...p, ...change }));
  };
  return (
    <Sheet visible title={preset.name} onCancel={onCancel} confirm={{ title: 'Done', onPress: () => onSave(preset) }} height={360} scroll={false}>
      <Panel>
        <AngleRow name="Head" target={preset.head} limit={base.maxHead} showsLine={false} set={(h) => edit({ head: h })} />
        <AngleRow name="Feet" target={preset.feet} limit={base.maxFeet} set={(f) => edit({ feet: f })} />
      </Panel>
      <KeyPress
        onPress={() => edit({ head, feet })}
        disabled={isAtBed}
        style={{ marginTop: 16 }}
        accessibilityRole="button"
      >
        <View style={{ minHeight: 56, borderRadius: 12, backgroundColor: colors.key, alignItems: 'center', justifyContent: 'center' }}>
          <T variant="headline">Use the bed&apos;s position</T>
        </View>
      </KeyPress>
    </Sheet>
  );
}
