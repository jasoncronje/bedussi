/** Picks an audio file and reads it for the hub (Android): its bytes from the picker's cache copy. */

import * as DocumentPicker from 'expo-document-picker';
import { File } from 'expo-file-system';

export interface PickedAudio {
  name: string;
  /** Bytes, when the picker knows them before reading. */
  size: number | null;
  read: () => Promise<Uint8Array | Blob>;
  contentType: string;
}

export async function pickAudio(): Promise<PickedAudio | null> {
  const result = await DocumentPicker.getDocumentAsync({ type: 'audio/*', copyToCacheDirectory: true });
  const asset = result.canceled ? null : result.assets[0];
  if (!asset) return null;
  return {
    name: asset.name,
    size: asset.size ?? null,
    contentType: asset.mimeType ?? 'application/octet-stream',
    read: async () => {
      const file = new File(asset.uri);
      try {
        return await file.bytes();
      } finally {
        // The picker's copy is only needed until it is read.
        try {
          file.delete();
        } catch {}
      }
    },
  };
}
