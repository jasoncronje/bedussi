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
} as const satisfies Record<string, IoniconName>;

export type SFSymbol = keyof typeof sfSymbolToIonicon;

/** The Ionicon for an SF Symbol name used on iOS. */
export function icon(symbol: SFSymbol): IoniconName {
  return sfSymbolToIonicon[symbol];
}
