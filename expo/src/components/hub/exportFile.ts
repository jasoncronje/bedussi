/**
 * Hands the hub's database on (Android): saved to the app's cache as
 * "Bedussi <day>.db", then the share sheet, as iOS does with a ShareLink
 * sheet (HubView.swift, NetworkHub+Admin.swift).
 */

import { Directory, File, Paths } from 'expo-file-system';
import * as Sharing from 'expo-sharing';

import { exportName } from './exportName';

export async function handOnExport(data: Response): Promise<void> {
  const folder = new Directory(Paths.cache, 'export');
  // Only today's file is kept; an older export would only take room.
  if (folder.exists) folder.delete();
  folder.create({ intermediates: true });
  const file = new File(folder, exportName());
  file.create();
  file.write(new Uint8Array(await data.arrayBuffer()));
  if (!(await Sharing.isAvailableAsync())) throw new Error('This phone has nowhere to share a file to.');
  await Sharing.shareAsync(file.uri, { mimeType: 'application/vnd.sqlite3', dialogTitle: 'Export data' });
}
