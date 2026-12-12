/**
 * How the app writes temperatures, times and counts, ported from
 * BedussiKit's TemperatureUnit and Temperature, and the iOS app's
 * Shared/Display.swift.
 */

import type { Alarm, Limits, Zone } from '@bedussi/hub-client';

// MARK: Temperature

/** How the app shows and steps temperature. The hub only knows levels. */
export type TemperatureUnit = 'scale' | 'celsius' | 'fahrenheit';

export const temperatureUnits: TemperatureUnit[] = ['scale', 'celsius', 'fahrenheit'];

export const unitNames: Record<TemperatureUnit, string> = {
  scale: '−10 to +10',
  celsius: '°C',
  fahrenheit: '°F',
};

/**
 * The hub's conversion between levels (−100 to 100) and water temperature
 * (`crates/bedussi-hub/src/level.rs`), kept identical so the app and the hub
 * show the same degrees for a level; iOS has the same in BedussiKit's
 * Temperature.swift.
 *
 * Provisional calibration, measured on a Pod 4 on 2026-12-08: level 0 is
 * 27.0 °C, +50 is 36.2 °C and −50 is 21.0 °C. The scale is not symmetric, so
 * warm and cool levels have their own slope (0.184 and 0.12 °C per level).
 * Levels beyond ±50 are extrapolated: −100 is 15.0 °C, +100 is 45.4 °C.
 */
const zeroCelsius = 27.0;
const warmCelsiusPerLevel = (36.2 - zeroCelsius) / 50;
const coolCelsiusPerLevel = (zeroCelsius - 21.0) / 50;

/** Rust's `f64::round`: the nearest whole number, halves away from zero. Math.round sends −2.5 to −2. */
export function roundHalfAway(x: number): number {
  return Math.sign(x) * Math.round(Math.abs(x)) || 0;
}

/** Water temperature in °C. Levels outside −100 to 100 count as the nearest end. */
export function celsiusOf(level: number): number {
  const l = Math.min(Math.max(level, -100), 100);
  return zeroCelsius + l * (l >= 0 ? warmCelsiusPerLevel : coolCelsiusPerLevel);
}

export const fahrenheitOf = (level: number): number => celsiusOf(level) * 1.8 + 32;

/** The level, −100 to 100, closest to a water temperature in °C. Halves round away from zero, as on the hub. */
export function levelOfCelsius(celsius: number): number {
  const delta = celsius - zeroCelsius;
  const level = delta / (delta >= 0 ? warmCelsiusPerLevel : coolCelsiusPerLevel);
  if (Number.isNaN(level)) return 0;
  return Math.min(Math.max(roundHalfAway(level), -100), 100);
}

export const levelOfFahrenheit = (fahrenheit: number): number => levelOfCelsius((fahrenheit - 32) / 1.8);

/** One tap of plus or minus: one point, half a degree Celsius or one degree Fahrenheit. */
export function unitStep(unit: TemperatureUnit): number {
  return unit === 'celsius' ? 0.5 : 1;
}

export function unitValue(unit: TemperatureUnit, level: number): number {
  const raw = unit === 'scale' ? level / 10 : unit === 'celsius' ? celsiusOf(level) : fahrenheitOf(level);
  const step = unitStep(unit);
  return Math.round(raw / step) * step;
}

export function unitLevel(unit: TemperatureUnit, value: number): number {
  return unit === 'scale' ? Math.round(value * 10) : unit === 'celsius' ? levelOfCelsius(value) : levelOfFahrenheit(value);
}

/** The level `steps` taps away from `level`. Stays put if that would leave `limits`. */
export function stepped(unit: TemperatureUnit, level: number, steps: number, limits: Limits): number {
  const candidate = unitLevel(unit, unitValue(unit, level) + steps * unitStep(unit));
  return candidate >= limits.minLevel && candidate <= limits.maxLevel ? candidate : level;
}

/** "+3", "−5", "0"; "24.5°"; "76°". The minus is a real minus sign. */
export function formatLevel(unit: TemperatureUnit, level: number): string {
  const value = unitValue(unit, level);
  switch (unit) {
    case 'scale': {
      const whole = Math.trunc(value);
      return whole > 0 ? `+${whole}` : whole < 0 ? `−${-whole}` : '0';
    }
    case 'celsius':
      return `${value.toFixed(1)}°`;
    case 'fahrenheit':
      return `${value.toFixed(0)}°`;
  }
}

/** A tap gesture's step is ten levels (HubCommand.levelsPerStep). */
export const levelsPerTapStep = 10;

/**
 * What `steps` tap-gesture steps come to: "2 points", "1.8 °C", "3 °F". A
 * level is worth more degrees warm than cool, so the two directions differ.
 */
export function tapAmount(unit: TemperatureUnit, steps: number, warmer: boolean): string {
  if (unit === 'scale') return steps === 1 ? '1 point' : `${steps} points`;
  const levels = steps * levelsPerTapStep * (warmer ? 1 : -1);
  return unit === 'celsius'
    ? `${Math.abs(celsiusOf(levels) - celsiusOf(0)).toFixed(1)} °C`
    : `${Math.abs(fahrenheitOf(levels) - fahrenheitOf(0)).toFixed(0)} °F`;
}

// MARK: Time

/** A wall-clock time in minutes after midnight, on the day containing `day`. */
export function dateAt(minutes: number, day: Date): Date {
  const d = new Date(day);
  d.setHours(Math.floor(minutes / 60), minutes % 60, 0, 0);
  return d;
}

/** "6:30 AM", the way this phone writes times. */
export function clockText(date: Date): string {
  return date.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
}

/** A TimeOfDay's minutes as the phone writes times. */
export function timeText(minutes: number): string {
  const wrapped = ((minutes % 1440) + 1440) % 1440;
  return clockText(dateAt(wrapped, new Date()));
}

/** "in 6 h 49 min", "in 12 min". */
export function countdown(to: Date | number, from: Date = new Date()): string {
  const target = typeof to === 'number' ? to : to.getTime();
  const minutes = Math.max(Math.ceil((target - from.getTime()) / 60000), 0);
  const hours = Math.floor(minutes / 60);
  return hours > 0 ? `in ${hours} h ${minutes % 60} min` : `in ${minutes} min`;
}

/** "Off", "2 h", "45 min". */
export function minutesText(minutes: number): string {
  return minutes === 0 ? 'Off' : minutes % 60 === 0 ? `${minutes / 60} h` : `${minutes} min`;
}

/** A sleep timer: "Never" for 0 (plays until stopped), else `minutesText`. */
export function stopAfterText(minutes: number): string {
  return minutes === 0 ? 'Never' : minutesText(minutes);
}

/** The sleep timer to send with `playSound`: 0 ("Never") sends none. */
export function timerMinutes(minutes: number): number | undefined {
  return minutes > 0 ? minutes : undefined;
}

// MARK: Days

/** Calendar weekdays: 1 is Sunday. */
const shortDays = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
const longDays = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];

export function weekdayShort(weekday: number): string {
  return shortDays[weekday - 1] ?? '';
}

export function weekdayName(weekday: number): string {
  return longDays[weekday - 1] ?? '';
}

/** Monday first, as most calendars outside the US start the week. */
export const orderedWeekdays = [2, 3, 4, 5, 6, 7, 1];

export function daysText(alarm: Pick<Alarm, 'weekdays'>): string {
  const days = new Set(alarm.weekdays);
  if (days.size === 0) return 'Once';
  if (days.size === 7) return 'Every day';
  if (days.size === 5 && [2, 3, 4, 5, 6].every((d) => days.has(d))) return 'Weekdays';
  if (days.size === 2 && days.has(1) && days.has(7)) return 'Weekends';
  return orderedWeekdays.filter((d) => days.has(d)).map(weekdayShort).join(', ');
}

// MARK: Zones

export const zoneNames: Record<Zone, string> = {
  left: 'Left side',
  right: 'Right side',
  both: 'Both sides',
};

/** "the left side", for a sentence. */
export function zonePhrase(zone: Zone | null | undefined): string {
  return zone === 'left' ? 'the left side' : zone === 'right' ? 'the right side' : 'both sides';
}

/** "Sam", "Sam and Kim", "Sam, Kim and Lee". */
export function namesList(names: string[]): string {
  if (names.length <= 1) return names[0] ?? '';
  return `${names.slice(0, -1).join(', ')} and ${names[names.length - 1]}`;
}
