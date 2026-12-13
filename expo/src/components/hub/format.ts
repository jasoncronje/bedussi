/** How the hub screens write durations, sizes and dates, as Foundation's formatters do on iOS. */

import type { HubClient } from '@bedussi/hub-client';

import { describeHubError } from '@/hub/errors';

import { UpdateError } from './release';

/** "45 s", "12 min", "3 h 5 min", "2 d 4 h" (HubView.duration). */
export function duration(ms: number): string {
  const seconds = Math.round(ms / 1000);
  if (seconds < 60) return `${seconds} s`;
  if (seconds < 3600) return `${Math.floor(seconds / 60)} min`;
  if (seconds < 86_400) return `${Math.floor(seconds / 3600)} h ${Math.floor((seconds % 3600) / 60)} min`;
  return `${Math.floor(seconds / 86_400)} d ${Math.floor((seconds % 86_400) / 3600)} h`;
}

/** `.byteCount(style: .file)`: decimal units, "48 MB", "1.25 GB". */
export function byteCount(bytes: number): string {
  if (bytes < 1000) return `${bytes} bytes`;
  const units: [string, number, number][] = [
    ['KB', 1e3, 0],
    ['MB', 1e6, 1],
    ['GB', 1e9, 2],
    ['TB', 1e12, 2],
  ];
  let unit = units[0]!;
  for (const u of units) if (bytes >= u[1]) unit = u;
  return `${(bytes / unit[1]).toLocaleString(undefined, { maximumFractionDigits: unit[2] })} ${unit[0]}`;
}

/** `.dateTime.day().month()`: "10 Dec". */
export const dayMonth = (date: Date) => date.toLocaleDateString(undefined, { day: 'numeric', month: 'short' });

/** `.dateTime.day().month().hour().minute()`: "Dec 6 at 8:37 AM", as iOS joins them. */
export const dayMonthTime = (date: Date) =>
  `${dayMonth(date)} at ${date.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' })}`;

/** `.dateTime.hour().minute().second()`. */
export const timeWithSeconds = (date: Date) => date.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit', second: '2-digit' });

/** `.relative(presentation: .named)`: "now", "5 minutes ago", "yesterday". */
export function relative(date: Date, now: Date = new Date()): string {
  const seconds = Math.round((date.getTime() - now.getTime()) / 1000);
  const abs = Math.abs(seconds);
  const [value, unit]: [number, Intl.RelativeTimeFormatUnit] =
    abs < 60
      ? [seconds, 'second']
      : abs < 3600
        ? [Math.round(seconds / 60), 'minute']
        : abs < 86_400
          ? [Math.round(seconds / 3600), 'hour']
          : abs < 7 * 86_400
            ? [Math.round(seconds / 86_400), 'day']
            : abs < 30 * 86_400
              ? [Math.round(seconds / (7 * 86_400)), 'week']
              : [Math.round(seconds / (30 * 86_400)), 'month'];
  try {
    return new Intl.RelativeTimeFormat(undefined, { numeric: 'auto' }).format(value, unit);
  } catch {
    if (abs < 60) return 'now';
    const n = Math.abs(value);
    return `${n} ${unit}${n === 1 ? '' : 's'} ${value < 0 ? 'ago' : 'from now'}`;
  }
}

/** One sentence for an error: ours as written, the hub's own reason, or hub-client's wording. */
export function errorText(e: unknown): string {
  if (e instanceof UpdateError) return e.message;
  const detail = (e as { detail?: unknown } | null)?.detail;
  if (typeof detail === 'string' && detail.length > 0) return detail;
  return describeHubError(e);
}

/** A 404: the hub is too old for the route. */
export const isNotFound = (e: unknown) => (e as { status?: unknown } | null)?.status === 404;

/** Calls a client route, turning a route the client lacks into a rejection rather than a throw. */
export async function call<T>(client: HubClient | null, run: (c: HubClient) => Promise<T>): Promise<T> {
  if (!client) throw new Error("This phone isn't paired with a hub.");
  return run(client);
}

/** The flash wear gauge in words: "10–20% used", "Past rated life" (FlashRow, HubView.flashStatus). */
export function flashWear(step: number | null | undefined): string {
  if (!step) return '–';
  if (step >= 11) return 'Past rated life';
  return `${(step - 1) * 10}–${step * 10}% used`;
}

/** The flash row's second line: spare blocks, then the write rate. */
export function flashDetail(flash: { preEol: number | null; writesPerDay: number | null }): string {
  const spare =
    flash.preEol === 3 ? 'Spare blocks nearly gone' : flash.preEol === 2 ? 'Spare blocks running low' : flash.preEol === 1 ? 'Spare blocks normal' : null;
  const writes = flash.writesPerDay === null ? null : `${byteCount(flash.writesPerDay)} a day`;
  return [spare, writes].filter(Boolean).join(' · ');
}
