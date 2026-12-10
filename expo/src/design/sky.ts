/**
 * The sky's four colours for a mood, in dark and in light, ported from
 * SkyPalette.swift. Kept close to the screen's own background so type and
 * glass read on top of it. The shader that draws them (Skia port of
 * SkyRenderer.swift) is a later task; this only computes the colours.
 */

import type { ColorScheme } from './colors';
import type { Mood } from './mood';

type Four = readonly [number, number, number, number];

interface SkySet {
  neutral: Four;
  cool: Four;
  warm: Four;
  night: Four;
}

export const skyPalettes: Record<ColorScheme, SkySet> = {
  dark: {
    neutral: [0x0b0b0e, 0x1b1c21, 0x2c2d34, 0x101114],
    cool: [0x060a1e, 0x122a7c, 0x2f62d6, 0x0a1232],
    warm: [0x180506, 0x7a1410, 0xd0342a, 0x230708],
    night: [0x0a0816, 0x271e66, 0x5044b4, 0x120e2c],
  },
  light: {
    neutral: [0xf7f7f8, 0xe8e8ec, 0xd9dae0, 0xffffff],
    cool: [0xeef3ff, 0xb4cbfa, 0x7aa0f0, 0xffffff],
    warm: [0xffeeec, 0xfab4ac, 0xf0756a, 0xffffff],
    night: [0xf1efff, 0xc8c2f5, 0x9a90e6, 0xffffff],
  },
};

/** Red, green, blue, each 0 to 1. */
export type RGB = readonly [number, number, number];

const clamp01 = (value: number) => Math.min(Math.max(value, 0), 1);

function rgb(hex: number): RGB {
  return [((hex >> 16) & 0xff) / 255, ((hex >> 8) & 0xff) / 255, (hex & 0xff) / 255];
}

function mix(a: RGB, b: RGB, t: number): RGB {
  return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
}

/** The four sky colours for a mood, as 0-1 RGB triples. */
export function skyColors(mood: Mood, scheme: ColorScheme): [RGB, RGB, RGB, RGB] {
  const set = skyPalettes[scheme];
  const side = mood.warmth < 0 ? set.cool : set.warm;
  const amount = Math.min(Math.abs(mood.warmth), 1);
  const night = clamp01(mood.night);
  const strength = clamp01(mood.strength);
  // The screen's own background, which the sky fades to.
  const plain: RGB = scheme === 'dark' ? [0, 0, 0] : [1, 1, 1];
  const at = (index: 0 | 1 | 2 | 3) => {
    const temperature = mix(rgb(set.neutral[index]), rgb(side[index]), amount);
    return mix(plain, mix(temperature, rgb(set.night[index]), night), strength);
  };
  return [at(0), at(1), at(2), at(3)];
}

/** A 0-1 RGB triple as a CSS hex string. */
export function toHex([r, g, b]: RGB): string {
  const byte = (v: number) => Math.round(clamp01(v) * 255).toString(16).padStart(2, '0');
  return `#${byte(r)}${byte(g)}${byte(b)}`;
}
