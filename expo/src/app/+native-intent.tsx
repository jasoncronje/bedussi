/**
 * A bedussi://pair?... link opened from another app pairs with that hub, as
 * the iOS app's onOpenURL does (RootView.swift). The router would read "pair"
 * as a page and find none, so send the whole link to onboarding, which pairs
 * from it. A phone already paired lands on the bed instead: onboarding only
 * shows while unpaired.
 */
export function redirectSystemPath({ path }: { path: string; initial: boolean }): string {
  try {
    const url = new URL(path, 'bedussi://app');
    const isPair = url.protocol === 'bedussi:' && (url.hostname === 'pair' || url.pathname.replace(/^\/+/, '') === 'pair');
    if (!isPair) return path;
    const link = `bedussi://pair${url.search}`;
    return `/onboarding?link=${encodeURIComponent(link)}`;
  } catch {
    return path;
  }
}
