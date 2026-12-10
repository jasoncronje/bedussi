import { Canvas, ImageSVG, Skia } from '@shopify/react-native-skia';
import { useMemo } from 'react';

import { wordmarkSvg } from './wordmarkSvg';

/** The wordmark drawn by Skia from its SVG, in the given colour. */
export default function WordmarkSkia({ width, color }: { width: number; color: string }) {
  const height = (width * 793) / 4503;
  const svg = useMemo(() => Skia.SVG.MakeFromString(wordmarkSvg.replace('<svg ', `<svg fill="${color}" `)), [color]);
  if (!svg) return null;
  return (
    <Canvas style={{ width, height }}>
      <ImageSVG svg={svg} x={0} y={0} width={width} height={height} />
    </Canvas>
  );
}
