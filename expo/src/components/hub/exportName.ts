/** "Bedussi 2026-12-10.db": the hub names the file by Unix time; a local date reads better (NetworkHub+Admin.swift). */
export function exportName(now = new Date()): string {
  const pad = (n: number) => String(n).padStart(2, '0');
  return `Bedussi ${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}.db`;
}
