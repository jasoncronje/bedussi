/**
 * A hub release's notes, drawn from the small Markdown subset in
 * markdown.ts: paragraphs, lists, bold, code and links (which open in the
 * browser or the system's handler). Long notes show their first few lines
 * and a "Show all".
 */

import { useMemo, useState } from 'react';
import { Linking, Platform, StyleSheet, View } from 'react-native';

import { useTheme } from '@/design';

import { Tap } from '../Press';
import { T } from '../Text';

import { clip, parseMarkdown, type Block, type Inline } from './markdown';

const mono = Platform.select({ web: 'ui-monospace, Menlo, monospace', ios: 'Menlo', default: 'monospace' });

export function ReleaseNotes({ text, lines = 4 }: { text: string | null | undefined; /** Lines shown before "Show all". */ lines?: number }) {
  const { colors } = useTheme();
  const blocks = useMemo(() => parseMarkdown(text), [text]);
  const [open, setOpen] = useState(false);
  if (!blocks.length) return null;
  const short = clip(blocks, lines);
  const shown = open ? blocks : short.blocks;
  return (
    <View style={styles.notes}>
      {shown.map((block, i) => (
        <BlockView key={i} block={block} />
      ))}
      {short.clipped ? (
        <Tap onPress={() => setOpen(!open)} accessibilityRole="button" style={styles.more}>
          <T variant="subheadline" weight="semibold" color={colors.accent}>
            {open ? 'Show less' : 'Show all'}
          </T>
        </Tap>
      ) : null}
    </View>
  );
}

function BlockView({ block }: { block: Block }) {
  const { colors } = useTheme();
  const body = { color: colors.ink, opacity: 0.85 } as const;
  switch (block.kind) {
    case 'paragraph':
      return (
        <T variant="subheadline" style={body}>
          <Inlines inlines={block.inlines} />
        </T>
      );
    case 'heading':
      return (
        <T variant="subheadline" weight="semibold">
          <Inlines inlines={block.inlines} />
        </T>
      );
    case 'note':
      return (
        <T variant="footnote" tone="dim">
          <Inlines inlines={block.inlines} />
        </T>
      );
    case 'list':
      return (
        <View style={styles.list}>
          {block.items.map((item, i) => (
            <View key={i} style={styles.item}>
              <T variant="subheadline" style={[body, styles.bullet]} accessibilityElementsHidden importantForAccessibility="no">
                •
              </T>
              <T variant="subheadline" style={[body, styles.itemText]}>
                <Inlines inlines={item} />
              </T>
            </View>
          ))}
        </View>
      );
  }
}

/** Nested Text inherits the block's size and color; each kind changes only what it is. */
function Inlines({ inlines }: { inlines: Inline[] }) {
  const { colors } = useTheme();
  return (
    <>
      {inlines.map((inline, i) => {
        switch (inline.kind) {
          case 'text':
            return inline.text;
          case 'bold':
            return (
              <T key={i} variant="subheadline" weight="semibold" style={styles.inherit}>
                <Inlines inlines={inline.children} />
              </T>
            );
          case 'italic':
            return (
              <T key={i} variant="subheadline" style={[styles.inherit, styles.italic]}>
                <Inlines inlines={inline.children} />
              </T>
            );
          case 'code':
            return (
              <T key={i} variant="subheadline" style={[styles.inherit, { fontFamily: mono, fontSize: 13, backgroundColor: colors.key }]}>
                {inline.text}
              </T>
            );
          case 'link':
            return (
              <T
                key={i}
                variant="subheadline"
                color={colors.accent}
                accessibilityRole="link"
                // On the web a real <a> (new tab, no opener); elsewhere the system opens it.
                {...(Platform.OS === 'web'
                  ? ({ href: inline.url, hrefAttrs: { target: '_blank', rel: 'noopener noreferrer' } } as object)
                  : { onPress: () => void Linking.openURL(inline.url) })}
              >
                <Inlines inlines={inline.children} />
              </T>
            );
        }
      })}
    </>
  );
}

const styles = StyleSheet.create({
  notes: { gap: 8 },
  list: { gap: 6 },
  item: { flexDirection: 'row', gap: 8 },
  bullet: { width: 10 },
  itemText: { flex: 1 },
  more: { alignSelf: 'flex-start' },
  italic: { fontStyle: 'italic' },
  inherit: {},
});
