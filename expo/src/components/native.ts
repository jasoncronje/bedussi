/**
 * Whether this build has a native module, asked without loading the module.
 * A development client built before a library was added lacks it; the app
 * then draws a plainer stand-in instead of crashing.
 */

import { requireOptionalNativeModule } from 'expo';
import { Platform, TurboModuleRegistry } from 'react-native';

const expoModule = (name: string) => Platform.OS === 'web' || requireOptionalNativeModule(name) !== null;

export const native = {
  // On the web, Skia needs CanvasKit loaded first; the still gradient stands in for now.
  skia: Platform.OS !== 'web' && TurboModuleRegistry.get('RNSkiaModule') !== null,
  reanimated: Platform.OS === 'web' || TurboModuleRegistry.get('ReanimatedModule') !== null,
  haptics: expoModule('ExpoHaptics'),
  secureStore: expoModule('ExpoSecureStore'),
  camera: expoModule('ExpoCamera'),
  linearGradient: expoModule('ExpoLinearGradient'),
};
