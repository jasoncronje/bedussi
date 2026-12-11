/**
 * Whether the web app shows its desktop layout: a sidebar and a wide content
 * column (the owner's mockup A). Only a browser window at least this wide;
 * narrower windows and Android keep the phone layout. On native this is
 * always false, so every branch on it leaves the phone app as it was.
 */

import { createContext, useContext } from 'react';
import { Platform, useWindowDimensions } from 'react-native';

export const desktopMinWidth = 1024;

export function useDesktop(): boolean {
  const { width } = useWindowDimensions();
  return Platform.OS === 'web' && width >= desktopMinWidth;
}

/**
 * True inside the desktop layout's Shell (dialogs it opens included). The
 * phone's parts read it to draw at the desktop's size: 14 pt rows instead
 * of 17, shorter lines, square keys. A context rather than useDesktop() so
 * every T doesn't listen to the window's size.
 */
export const DesktopScale = createContext(false);

export function useDesktopScale(): boolean {
  return useContext(DesktopScale);
}
