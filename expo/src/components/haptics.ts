/**
 * The iOS app's sensoryFeedback, through expo-haptics. A build without the
 * native module (an older dev client) just stays quiet.
 */

import { native } from './native';

type HapticsModule = typeof import('expo-haptics');

// eslint-disable-next-line @typescript-eslint/no-require-imports -- loaded only when this build has the native module
const haptics: HapticsModule | null = native.haptics ? (require('expo-haptics') as HapticsModule) : null;

const quietly = (run: (h: HapticsModule) => Promise<void>) => {
  if (!haptics) return;
  try {
    run(haptics).catch(() => {});
  } catch {
    // No native module in this build.
  }
};

/** .sensoryFeedback(.selection) */
export const selection = () => quietly((h) => h.selectionAsync());
/** .sensoryFeedback(.impact(weight: .light)) */
export const lightImpact = () => quietly((h) => h.impactAsync(h.ImpactFeedbackStyle.Light));
/** .sensoryFeedback(.impact(weight: .medium)) */
export const mediumImpact = () => quietly((h) => h.impactAsync(h.ImpactFeedbackStyle.Medium));
/** .sensoryFeedback(.impact(flexibility: .rigid)) at a limit. */
export const rigidImpact = () => quietly((h) => h.impactAsync(h.ImpactFeedbackStyle.Rigid));
/** .sensoryFeedback(.success) */
export const success = () => quietly((h) => h.notificationAsync(h.NotificationFeedbackType.Success));
