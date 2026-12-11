/**
 * SF Symbols used in ios/Bedussi, mapped to their closest Ionicons. SF Symbols
 * are licensed for Apple platforms only, so Android and web draw Ionicons
 * (via @expo/vector-icons). Add a line here when the iOS app starts using a
 * new symbol.
 */

import type Ionicons from '@expo/vector-icons/Ionicons';
import type { ComponentProps } from 'react';

export type IoniconName = ComponentProps<typeof Ionicons>['name'];

export const sfSymbolToIonicon = {
  plus: 'add',
  minus: 'remove',
  checkmark: 'checkmark',
  'checkmark.circle.fill': 'checkmark-circle',
  circle: 'ellipse-outline',
  xmark: 'close',
  trash: 'trash-outline',
  pencil: 'pencil',
  ellipsis: 'ellipsis-horizontal',
  'chevron.right': 'chevron-forward',
  'chevron.down': 'chevron-down',
  'arrow.clockwise': 'refresh',
  'arrow.uturn.backward.circle.fill': 'arrow-undo-circle',
  'square.and.arrow.up': 'share-outline',
  'text.alignleft': 'reorder-three-outline',
  'play.fill': 'play',
  'pause.fill': 'pause',
  'speaker.fill': 'volume-off',
  'speaker.wave.2': 'volume-medium-outline',
  'speaker.wave.3.fill': 'volume-high',
  waveform: 'pulse',
  'arrow.left.and.right': 'swap-horizontal',
  'waveform.path.ecg': 'pulse',
  'thermometer.medium': 'thermometer-outline',
  'bed.double.fill': 'bed',
  'moon.zzz.fill': 'moon',
  'figure.walk': 'walk',
  'person.2.fill': 'people',
  iphone: 'phone-portrait-outline',
  'server.rack': 'server-outline',
  'qrcode.viewfinder': 'qr-code-outline',
  gearshape: 'settings-outline',
  'chevron.left': 'chevron-back',
  'chevron.up': 'chevron-up',
  'moon.fill': 'moon',
  'sofa.fill': 'cafe',
  'book.fill': 'book',
  'bookmark.fill': 'bookmark',
  'water.waves': 'water',
  bell: 'notifications-outline',
  'bell.fill': 'notifications',
  sunrise: 'partly-sunny',
  'sun.max.fill': 'sunny',
  'music.note': 'musical-note',
  'cloud.rain': 'rainy',
  'cloud.rain.fill': 'rainy',
  leaf: 'leaf',
  'wind': 'leaf-outline',
  heart: 'heart-outline',
  lungs: 'fitness-outline',
  'alarm': 'alarm-outline',
  'clock': 'time-outline',
  'hand.tap': 'hand-left-outline',
  'doc.text': 'document-text-outline',
  'arrow.down.circle': 'cloud-download-outline',
  'square.and.arrow.down': 'download-outline',
  'person': 'person-outline',
  'snowflake': 'snow',
  'flame': 'flame',
  'repeat': 'repeat',
  'antenna.radiowaves.left.and.right': 'radio-outline',
} as const satisfies Record<string, IoniconName>;

export type SFSymbol = keyof typeof sfSymbolToIonicon;

/** The Ionicon for an SF Symbol name used on iOS. */
export function icon(symbol: SFSymbol): IoniconName {
  return sfSymbolToIonicon[symbol];
}

/** The Ionicon for any SF Symbol name the hub sends, with a plain dot for unknown ones. */
export function iconForSymbol(symbol: string | null | undefined): IoniconName {
  if (symbol && symbol in sfSymbolToIonicon) return sfSymbolToIonicon[symbol as SFSymbol];
  return 'ellipse-outline';
}
