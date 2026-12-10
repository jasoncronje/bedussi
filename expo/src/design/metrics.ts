/**
 * Spacing, sizes, radii and motion, read from the iOS components in
 * ios/Bedussi/Design/ (Screen, Panel, Row, SectionLabel, ActionStyle,
 * GlassKey, KeyPressStyle, Segments, Ground). Values are points / dp / px.
 */

export const spacing = {
  /** Screen: side margin. */
  screenGutter: 16,
  /** Screen: space above the first item. */
  screenTop: 8,
  /** Screen: space below the last item. */
  screenBottom: 32,
  /** Panel: inner side padding. */
  panelX: 20,
  /** Panel: inner top and bottom padding. */
  panelY: 8,
  /** Row: gap between icon, text and trailing. */
  rowGap: 12,
  /** Row: gap between title and subtitle. */
  rowLines: 3,
  /** SectionLabel: space above. */
  sectionTop: 28,
  /** SectionLabel: space below. */
  sectionBottom: 10,
  /** SectionLabel: leading inset (lines up with Panel text). */
  sectionLeading: 20,
  /** RowValue: gap between value and chevron. */
  valueGap: 8,
  /** Segments: minimum gap between words. */
  segmentGap: 8,
  /** ActionStyle: side padding of an action word. */
  actionX: 14,
} as const;

export const sizes = {
  /** Screen: content never grows wider than this. */
  screenMaxWidth: 560,
  /** Row: minimum height. */
  row: 56,
  /** Row: icon column width. */
  rowIcon: 26,
  /** SectionHeader: minimum height. */
  sectionHeader: 48,
  /** Minimum tap target. */
  tap: 44,
  /** ActionStyle: height of the action word's fill. */
  action: 34,
  /** GlassKey: default diameter; its symbol is 0.34 of this. */
  glassKey: 64,
  glassKeySymbolRatio: 0.34,
  /** Segments: underline thickness. */
  segmentUnderline: 2,
} as const;

export const radii = {
  /** Panel and GlassKey. */
  panel: 12,
  key: 12,
  /** Medium cards and fields. */
  card: 10,
  /** ActionStyle fill. */
  action: 8,
} as const;

export const motion = {
  /** Segments: the underline moving to the chosen word. */
  segmentMs: 350,
  /** Ground: crossfade when the mood changes. */
  moodMs: 1000,
  /** KeyPressStyle: the dip while a key is held. */
  pressMs: 150,
  pressScale: 0.92,
  pressBrightness: 0.12,
  /** ActionStyle: opacity while pressed. */
  actionPressedOpacity: 0.6,
  /** KeyPressStyle: opacity when disabled. */
  disabledOpacity: 0.4,
} as const;
