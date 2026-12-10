/**
 * Hub releases as the app reads them, ported from BedussiKit's
 * ReleaseVersion, HubRelease (GitHubReleases) and HubUpdater: which release
 * to offer, and the install that downloads it, checks it, hands it to the
 * hub and follows the switch. Nothing installs unless `installRelease` is
 * called, which the screen does only after the person confirms.
 */

import type { HubClient, ReleaseManifest, UpdateChannel, UpdateLast, UpdateStatus } from '@bedussi/hub-client';
import { fetch as expoFetch } from 'expo/fetch';

import { sha256Hex } from './sha256';

// MARK: Versions

/** A semantic version as the hub's releases use them: `0.2.0`, `0.3.0-nightly.20261210`, `0.2.0-dev.gabc1234`. */
export interface ReleaseVersion {
  major: number;
  minor: number;
  patch: number;
  /** The parts after `-`, split on `.`. Empty for a release. */
  prerelease: string[];
}

/** Reads `1.2.3`, `v1.2.3`, `1.2.3-pre.1` and `1.2.3+build`; null for anything else. */
export function parseVersion(input: string | null | undefined): ReleaseVersion | null {
  if (!input) return null;
  let text = input.trim();
  if (text.startsWith('v')) text = text.slice(1);
  const plus = text.indexOf('+');
  if (plus >= 0) text = text.slice(0, plus);
  let core = text;
  let prerelease: string[] = [];
  const dash = text.indexOf('-');
  if (dash >= 0) {
    core = text.slice(0, dash);
    prerelease = text.slice(dash + 1).split('.');
    if (prerelease.some((p) => p === '')) return null;
  }
  const numbers = core.split('.');
  if (numbers.length !== 3 || !numbers.every((n) => /^[0-9]+$/.test(n))) return null;
  return { major: Number(numbers[0]), minor: Number(numbers[1]), patch: Number(numbers[2]), prerelease };
}

export const versionCore = (v: ReleaseVersion) => `${v.major}.${v.minor}.${v.patch}`;
export const versionText = (v: ReleaseVersion) => versionCore(v) + (v.prerelease.length ? `-${v.prerelease.join('.')}` : '');
export const isNightly = (v: ReleaseVersion) => v.prerelease[0] === 'nightly';
export const isDev = (v: ReleaseVersion) => v.prerelease[0] === 'dev';

/** Semver order: `0.2.0 < 0.3.0-nightly.1 < 0.3.0`. Negative when a comes first. */
export function compareVersions(a: ReleaseVersion, b: ReleaseVersion): number {
  if (a.major !== b.major) return a.major - b.major;
  if (a.minor !== b.minor) return a.minor - b.minor;
  if (a.patch !== b.patch) return a.patch - b.patch;
  // A pre-release sorts before its release.
  if (!a.prerelease.length || !b.prerelease.length) return (b.prerelease.length ? 1 : 0) - (a.prerelease.length ? 1 : 0);
  for (let i = 0; i < Math.min(a.prerelease.length, b.prerelease.length); i++) {
    const x = a.prerelease[i]!;
    const y = b.prerelease[i]!;
    if (x === y) continue;
    const xi = /^[0-9]+$/.test(x) ? Number(x) : null;
    const yi = /^[0-9]+$/.test(y) ? Number(y) : null;
    if (xi !== null && yi !== null) return xi - yi;
    if (xi !== null) return -1;
    if (yi !== null) return 1;
    return x < y ? -1 : 1;
  }
  return a.prerelease.length - b.prerelease.length;
}

export const channelNames: Record<UpdateChannel, string> = { stable: 'Stable', nightly: 'Nightly' };

// MARK: Releases

/** A release found online, ready to offer: its manifest as downloaded, and where its binary is. */
export interface AvailableRelease {
  manifest: ReleaseManifest;
  /** The manifest's text exactly as downloaded, to hand to the hub. */
  manifestText: string;
  binaryUrl: string;
  pageUrl: string | null;
}

/** What the phone has to offer the hub after a check. */
export type UpdateOffer =
  | { kind: 'upToDate'; newest: string | null }
  | { kind: 'available'; release: AvailableRelease }
  | { kind: 'needsNewerApp'; release: AvailableRelease };

/** Where an install stands, for the screen. */
export type UpdateStep = 'downloading' | 'sending' | 'switching' | 'waiting';

/** A failure with a sentence meant for the screen. */
export class UpdateError extends Error {}

const repository = 'jasoncronje/bedussi';

interface GitHubRelease {
  tag_name: string;
  draft: boolean;
  html_url?: string | null;
  assets: { name: string; browser_download_url: string }[];
}

const assetUrl = (release: GitHubRelease, name: string) => release.assets.find((a) => a.name === name)?.browser_download_url ?? null;

async function fetchGitHub(url: string, accept?: string): Promise<Response> {
  let res: Response;
  try {
    res = (await expoFetch(url, accept ? { headers: { Accept: accept } } : undefined)) as unknown as Response;
  } catch (e) {
    throw new UpdateError(`Couldn't reach GitHub: ${e instanceof Error ? e.message : String(e)}`);
  }
  if (res.status === 200) return res;
  if (res.status === 403 || res.status === 429) throw new UpdateError('GitHub asks to wait before checking again.');
  throw new UpdateError(`GitHub answered ${res.status}.`);
}

/**
 * The newest release a hub on `channel` takes: tags `v<x.y.z>` (stable) and
 * `v<x.y.z>-nightly.<...>`, no drafts, with a manifest. Local and other
 * pre-release tags are skipped.
 */
export async function newestRelease(channel: UpdateChannel): Promise<AvailableRelease | null> {
  const res = await fetchGitHub(`https://api.github.com/repos/${repository}/releases?per_page=30`, 'application/vnd.github+json');
  let releases: GitHubRelease[];
  try {
    releases = (await res.json()) as GitHubRelease[];
    if (!Array.isArray(releases)) throw new Error('not a list');
  } catch {
    throw new UpdateError("GitHub sent a list of releases this app doesn't understand.");
  }
  let best: { release: GitHubRelease; version: ReleaseVersion } | null = null;
  for (const release of releases) {
    const version = parseVersion(release.tag_name);
    if (release.draft || !assetUrl(release, 'manifest.json') || !version) continue;
    if (version.prerelease.length && !(channel === 'nightly' && isNightly(version))) continue;
    if (!best || compareVersions(version, best.version) > 0) best = { release, version };
  }
  if (!best) return null;
  const manifestUrl = assetUrl(best.release, 'manifest.json')!;
  const manifestText = await (await fetchGitHub(manifestUrl)).text();
  let manifest: ReleaseManifest;
  try {
    manifest = JSON.parse(manifestText) as ReleaseManifest;
    if (typeof manifest.version !== 'string' || typeof manifest.file !== 'string') throw new Error('bad manifest');
  } catch {
    throw new UpdateError(`Release ${best.release.tag_name} has a manifest this app doesn't understand.`);
  }
  const binaryUrl = assetUrl(best.release, manifest.file);
  if (!binaryUrl) throw new UpdateError(`Release ${best.release.tag_name} is missing its hub program.`);
  return { manifest, manifestText, binaryUrl, pageUrl: best.release.html_url ?? null };
}

/**
 * Decides what to offer: only a release newer than the hub's version, and
 * only if this app is new enough to drive it.
 */
export function offerFor(release: AvailableRelease | null, hubVersion: string, appVersion: string): UpdateOffer {
  const newest = release ? parseVersion(release.manifest.version) : null;
  if (!release || !newest) return { kind: 'upToDate', newest: null };
  const running = parseVersion(hubVersion);
  if (running) {
    // A local build holds code at least as new as the release of its own
    // version, so only a later version replaces it.
    const floor = isDev(running) ? { ...running, prerelease: [] } : running;
    if (compareVersions(newest, floor) <= 0) return { kind: 'upToDate', newest: versionText(newest) };
  }
  const needed = parseVersion(release.manifest.minAppVersion);
  const app = parseVersion(appVersion);
  if (needed && app && compareVersions(app, needed) < 0) return { kind: 'needsNewerApp', release };
  return { kind: 'available', release };
}

export async function checkForUpdate(status: UpdateStatus, appVersion: string): Promise<UpdateOffer> {
  return offerFor(await newestRelease(status.channel), status.version, appVersion);
}

// MARK: Installing

const pollMs = 3000;
const timeoutMs = 120_000;
const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/**
 * Downloads `release`, checks it, sends it to the hub and installs it, then
 * waits for the outcome. Returns how the switch ended.
 */
export async function installRelease(client: HubClient, release: AvailableRelease, progress: (step: UpdateStep) => void): Promise<UpdateLast | null> {
  progress('downloading');
  const binary = new Uint8Array(await (await fetchGitHub(release.binaryUrl)).arrayBuffer());
  if (binary.byteLength !== release.manifest.size || (await sha256Hex(binary)) !== release.manifest.sha256.toLowerCase()) {
    throw new UpdateError("The download doesn't match the release's size and checksum. Nothing was installed.");
  }
  progress('sending');
  const received = await client.uploadUpdatePackage(binary);
  if (received.sha256.toLowerCase() !== release.manifest.sha256.toLowerCase()) {
    throw new UpdateError('The hub received a different file. Nothing was installed.');
  }
  progress('switching');
  await client.installUpdate(release.manifestText);
  progress('waiting');
  return waitForSwitch(client);
}

/** Goes back to the version before, under the same guard. */
export async function rollbackRelease(client: HubClient, progress: (step: UpdateStep) => void): Promise<UpdateLast | null> {
  progress('switching');
  await client.rollbackUpdate();
  progress('waiting');
  return waitForSwitch(client);
}

/** Polls the hub until no switch is pending. The hub drops connections while it restarts, so failed polls are retried. */
async function waitForSwitch(client: HubClient): Promise<UpdateLast | null> {
  const end = Date.now() + timeoutMs;
  while (Date.now() < end) {
    await sleep(pollMs);
    try {
      const status = await client.updateStatus();
      if (!status.pending) return status.last;
    } catch {
      // Restarting: try again.
    }
  }
  throw new UpdateError(
    "The hub hasn't finished switching after 2 minutes. It goes back to the previous version by itself if the new one doesn't start.",
  );
}
