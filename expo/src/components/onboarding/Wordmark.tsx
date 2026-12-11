import { Image } from 'react-native';

import { useTheme } from '@/design';

const wordmark = require('../../../assets/wordmark.png');

export function Wordmark({ width = 208 }: { width?: number }) {
  const { colors } = useTheme();
  return (
    <Image
      source={wordmark}
      accessibilityLabel="Bedussi"
      tintColor={colors.ink}
      style={{ width, height: width * 108 / 527 }}
    />
  );
}
