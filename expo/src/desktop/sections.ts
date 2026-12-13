/** The desktop sidebar's sections, in order, with their group headings. */

export interface Section {
  label: string;
  href: '/' | '/nights' | '/alarms' | '/temperature' | '/elevation' | '/audio' | '/profiles' | '/recording' | '/hub' | '/settings';
  group: null | 'Setup' | 'System';
}

export const sections: Section[] = [
  { label: 'Bed', href: '/', group: null },
  { label: 'Nights', href: '/nights', group: null },
  { label: 'Alarms', href: '/alarms', group: null },
  { label: 'Temperature', href: '/temperature', group: 'Setup' },
  { label: 'Elevation', href: '/elevation', group: 'Setup' },
  { label: 'Audio', href: '/audio', group: 'Setup' },
  { label: 'Profiles', href: '/profiles', group: 'Setup' },
  { label: 'Recording', href: '/recording', group: 'System' },
  { label: 'Hub', href: '/hub', group: 'System' },
  { label: 'Settings', href: '/settings', group: 'System' },
];

/** Pages that live under a section without sharing its path: an alarm under Alarms, a profile under Profiles. */
const homes: [prefix: string, href: Section['href']][] = [
  ['/bedtime', '/temperature'],
  ['/routine/', '/temperature'],
  ['/alarm/', '/alarms'],
  ['/profile/', '/profiles'],
  ['/metric/', '/nights'],
  ['/labels', '/settings'],
  ['/sessions', '/settings'],
  ['/session/', '/settings'],
  ['/pairing', '/settings'],
];

/** The section a path is in: its own page, or one under it (/nights/2026-12-09, /alarm/<id>). */
export function sectionOf(path: string): Section | null {
  if (path === '/' || path === '/sleep') return sections[0]!;
  const home = homes.find(([prefix]) => path.startsWith(prefix))?.[1];
  if (home) return sections.find((s) => s.href === home) ?? null;
  return sections.find((s) => s.href !== '/' && (path === s.href || path.startsWith(`${s.href}/`))) ?? null;
}
