/** Picks an audio file (web): the browser's File goes to the hub as it is. */

import * as DocumentPicker from 'expo-document-picker';

import type { PickedAudio } from './pickAudio';

export type { PickedAudio } from './pickAudio';

export async function pickAudio(): Promise<PickedAudio | null> {
  const result = await DocumentPicker.getDocumentAsync({ type: 'audio/*', base64: false });
  const asset = result.canceled ? null : result.assets[0];
  if (!asset?.file) return null;
  const file = asset.file;
  return { name: asset.name, size: file.size, contentType: file.type || 'application/octet-stream', read: async () => file };
}
