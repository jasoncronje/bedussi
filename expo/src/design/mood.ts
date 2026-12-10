/**
 * What the ground's sky is coloured by, ported from Mood.swift: how cool or
 * warm the bed is set, or the night's own violet on the sleep screens.
 */

export interface Mood {
  /** -1 (coldest) to 1 (warmest); 0 is neutral. */
  warmth: number;
  /** 0 to 1: how much of the night's violet replaces the temperature. */
  night: number;
  /** 0 to 1: how much sky shows; 0 is the plain background. */
  strength: number;
}

export interface TemperatureLimits {
  minLevel: number;
  maxLevel: number;
}

export const defaultLimits: TemperatureLimits = { minLevel: -100, maxLevel: 100 };

export const moods = {
  neutral: { warmth: 0, night: 0, strength: 1 },
  /** No sky at all: the bed is off. */
  off: { warmth: 0, night: 0, strength: 0 },
  cool: { warmth: -0.6, night: 0, strength: 1 },
  warm: { warmth: 0.6, night: 0, strength: 1 },
  night: { warmth: 0, night: 1, strength: 1 },
} as const satisfies Record<string, Mood>;

/**
 * The sky for a temperature level: any set level reads as cool or warm at
 * once, and deepens toward the limit.
 */
export function moodForTemperature(level: number, limits: TemperatureLimits = defaultLimits): Mood {
  if (level === 0) return moods.neutral;
  const limit = level > 0 ? limits.maxLevel : -limits.minLevel;
  const share = limit > 0 ? Math.min(Math.abs(level) / limit, 1) : 1;
  const warmth = 0.4 + 0.6 * share;
  return { warmth: level > 0 ? warmth : -warmth, night: 0, strength: 1 };
}
