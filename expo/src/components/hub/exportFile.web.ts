/** Hands the hub's database on (web): a download. */

import { exportName } from './exportName';

export async function handOnExport(data: Response): Promise<void> {
  const url = URL.createObjectURL(await data.blob());
  const link = document.createElement('a');
  link.href = url;
  link.download = exportName();
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
