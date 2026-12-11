/**
 * Alarm tones added from this phone (CustomTones.swift): pick one, open its
 * options, or add an audio file. The hub converts and keeps them
 * (POST /v1/sounds). Android shows no sending percentage: fetch has no
 * upload progress, so the row says it is sending until the hub answers.
 */

import type { SoundInfo, SoundReply } from '@bedussi/hub-client';
import Ionicons from '@expo/vector-icons/Ionicons';
import { useEffect, useRef, useState } from 'react';
import { ActivityIndicator, Pressable, StyleSheet, TextInput, View } from 'react-native';

import { Dialog } from '@/components/Dialog';
import { Panel } from '@/components/Glass';
import * as Haptics from '@/components/haptics';
import { errorText } from '@/components/hub/format';
import { Row } from '@/components/Row';
import { T, useBodyText } from '@/components/Text';
import { useHub } from '@/hub/context';
import { useTheme } from '@/design';

import { pickAudio } from './pickAudio';

/** The hub's limits, checked here first so a large file isn't sent. */
const maxBytes = 25 * 1024 * 1024;
const maxTones = 20;

/** A file on its way to the hub. */
interface Upload {
  name: string;
  /** The new tone's id once the hub has it, until its list shows it. */
  id?: string;
}

const nameOf = (file: string) => file.replace(/\.[^.]*$/, '').trim().slice(0, 40);

export function CustomTonesPanel({
  tones,
  soundID,
  onSelect,
  onOptions,
}: {
  tones: SoundInfo[];
  soundID: string | undefined;
  onSelect: (id: string) => void;
  onOptions: (tone: SoundInfo) => void;
}) {
  const { colors } = useTheme();
  const { client } = useHub();
  const [pending, setUpload] = useState<Upload | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const sending = useRef<AbortController | null>(null);

  // The row goes once the hub's state lists the new tone.
  const upload = pending?.id && tones.some((t) => t.id === pending.id) ? null : pending;

  useEffect(() => () => sending.current?.abort(), []);

  const canAdd = upload === null && tones.length < maxTones && client !== null;
  const addSubtitle =
    tones.length >= maxTones ? `${maxTones} tones at most: delete one to add another` : tones.length === 0 && !upload ? 'An audio file, up to 25 MB' : null;

  const add = async () => {
    if (!client) return;
    setProblem(null);
    let picked;
    try {
      picked = await pickAudio();
    } catch (e) {
      setProblem(errorText(e));
      return;
    }
    if (!picked) return;
    if (picked.size !== null && picked.size > maxBytes) {
      setProblem(`That file is ${Math.floor(picked.size / 1_048_576)} MB: a tone can be at most 25 MB.`);
      return;
    }
    const title = nameOf(picked.name) || 'My tone';
    setUpload({ name: title });
    const controller = new AbortController();
    sending.current = controller;
    try {
      const audio = await picked.read();
      const size = audio instanceof Uint8Array ? audio.byteLength : audio.size;
      if (size > maxBytes) {
        setUpload(null);
        setProblem(`That file is ${Math.floor(size / 1_048_576)} MB: a tone can be at most 25 MB.`);
        return;
      }
      const reply = await client.json<SoundReply>('POST', '/v1/sounds', {
        query: { name: title },
        body: audio as unknown as BodyInit,
        contentType: picked.contentType,
        signal: controller.signal,
      });
      const tone = reply.sound;
      onSelect(tone.id);
      Haptics.success();
      if (tones.some((t) => t.id === tone.id)) {
        setUpload(null);
      } else {
        setUpload({ name: tone.name, id: tone.id });
        setTimeout(() => setUpload((u) => (u?.id === tone.id ? null : u)), 5000);
      }
    } catch (e) {
      setUpload(null);
      if (!controller.signal.aborted) setProblem(errorText(e));
    } finally {
      if (sending.current === controller) sending.current = null;
    }
  };

  return (
    <View style={{ gap: 8 }}>
      <Panel>
        {tones.map((tone, index) => (
          // The row and its "…" key are siblings, not one inside the other:
          // on the web a Pressable is a <button>, and a button can't hold one.
          <View key={tone.id}>
            <Pressable
              onPress={() => {
                if (soundID !== tone.id) Haptics.selection();
                onSelect(tone.id);
              }}
              accessibilityRole="button"
              accessibilityState={{ selected: soundID === tone.id }}
            >
              <Row
                title={tone.name}
                showsLine={index > 0}
                trailing={
                  <View style={styles.trailing}>
                    {soundID === tone.id ? <Ionicons name="checkmark" size={20} color={colors.cool} /> : null}
                    <View style={styles.small} />
                  </View>
                }
              />
            </Pressable>
            <Pressable
              onPress={() => onOptions(tone)}
              hitSlop={8}
              style={[styles.small, styles.optionsKey]}
              accessibilityRole="button"
              accessibilityLabel={`Options for ${tone.name}`}
            >
              <Ionicons name="ellipsis-horizontal" size={20} color={colors.dim} />
            </Pressable>
          </View>
        ))}
        {upload ? (
          <Row
            title={upload.name}
            subtitle={upload.id ? 'Added' : 'Sending and preparing on the hub…'}
            showsLine={tones.length > 0}
            trailing={
              upload.id ? null : (
                <View style={styles.trailing}>
                  <ActivityIndicator color={colors.dim} />
                  <Pressable
                    onPress={() => sending.current?.abort()}
                    hitSlop={8}
                    style={styles.small}
                    accessibilityRole="button"
                    accessibilityLabel={`Stop adding ${upload.name}`}
                  >
                    <Ionicons name="close" size={20} color={colors.dim} />
                  </Pressable>
                </View>
              )
            }
          />
        ) : null}
        <Pressable onPress={() => void add()} disabled={!canAdd} accessibilityRole="button" accessibilityLabel="Add a tone">
          <Row
            title="Add a tone"
            subtitle={addSubtitle}
            showsLine={tones.length > 0 || upload !== null}
            trailing={<Ionicons name="add" size={22} color={canAdd ? colors.cool : colors.faint} />}
          />
        </Pressable>
      </Panel>
      {problem ? (
        <T variant="subheadline" tone="warm" style={styles.note}>
          {problem}
        </T>
      ) : null}
    </View>
  );
}

/** One added tone: its name, and deleting it (ToneOptionsPage). Renames when the name is submitted or the page goes. */
export function ToneOptionsPage({
  tone,
  tones,
  soundID,
  fallbackID,
  onSelect,
  onDeleted,
}: {
  tone: SoundInfo;
  tones: SoundInfo[];
  soundID: string | undefined;
  /** What the alarm plays when its tone is deleted. */
  fallbackID: string | undefined;
  onSelect: (id: string | undefined) => void;
  onDeleted: () => void;
}) {
  const { colors } = useTheme();
  const bodyText = useBodyText();
  const { client } = useHub();
  const current = tones.find((t) => t.id === tone.id) ?? tone;
  const [name, setName] = useState(current.name);
  const [isConfirmingDelete, setConfirmingDelete] = useState(false);
  const [isDeleting, setDeleting] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  const latest = useRef({ name, current: current.name, isDeleting });
  useEffect(() => {
    latest.current = { name, current: current.name, isDeleting };
  });

  const save = () => {
    const { name: typed, current: was, isDeleting: deleting } = latest.current;
    const next = typed.trim().slice(0, 40);
    if (!client || !next || next === was || deleting) return;
    client.renameSound(tone.id, next).catch((e: unknown) => setProblem(errorText(e)));
  };

  // Saves on the way out, as iOS does on disappear.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => () => save(), []);

  const remove = async () => {
    if (!client) return;
    setDeleting(true);
    try {
      await client.deleteSound(tone.id);
      if (soundID === tone.id) onSelect(fallbackID);
      onDeleted();
    } catch (e) {
      setProblem(errorText(e));
      setDeleting(false);
    }
  };

  return (
    <>
      <Panel>
        <Row
          title="Name"
          showsLine={false}
          trailing={
            <TextInput
              value={name}
              onChangeText={setName}
              onSubmitEditing={save}
              onBlur={save}
              maxLength={40}
              placeholder="Name"
              placeholderTextColor={colors.faint}
              returnKeyType="done"
              style={[bodyText, styles.input, { color: colors.ink }]}
              accessibilityLabel="Name"
            />
          }
        />
      </Panel>
      <Panel style={{ marginTop: 16 }}>
        <Pressable onPress={() => setConfirmingDelete(true)} disabled={isDeleting} accessibilityRole="button">
          <Row title="Delete tone" titleColor={colors.warm} showsLine={false} trailing={isDeleting ? <ActivityIndicator color={colors.dim} /> : null} />
        </Pressable>
      </Panel>
      <T variant="subheadline" tone="dim" style={[styles.note, { paddingTop: 8 }]}>
        Alarms that play it ring Chimes instead.
      </T>
      {problem ? (
        <T variant="subheadline" tone="warm" style={[styles.note, { paddingTop: 8 }]}>
          {problem}
        </T>
      ) : null}
      <Dialog
        visible={isConfirmingDelete}
        title={`Delete “${current.name}”?`}
        message="Alarms that play it ring Chimes instead."
        onDismiss={() => setConfirmingDelete(false)}
        actions={[
          { title: 'Delete', destructive: true, onPress: () => void remove() },
          { title: 'Cancel', cancel: true, onPress: () => {} },
        ]}
      />
    </>
  );
}

const styles = StyleSheet.create({
  trailing: { flexDirection: 'row', alignItems: 'center', gap: 16 },
  small: { width: 32, height: 44, alignItems: 'center', justifyContent: 'center' },
  /** Over the room the row keeps for it at its right end, centred on the row. */
  optionsKey: { position: 'absolute', right: 0, top: 0, bottom: 0, height: 'auto' },
  note: { paddingHorizontal: 20 },
  input: { flex: 1, textAlign: 'right', paddingVertical: 8, marginLeft: 16 },
});
