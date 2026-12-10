/** A random UUID in the form Swift's UUID().uuidString writes (upper case, v4). */
export function newID(): string {
  const random = globalThis.crypto?.randomUUID?.();
  if (random) return random.toUpperCase();
  const hex = '0123456789ABCDEF';
  let out = '';
  for (let i = 0; i < 36; i++) {
    if (i === 8 || i === 13 || i === 18 || i === 23) out += '-';
    else if (i === 14) out += '4';
    else if (i === 19) out += hex[8 + Math.floor(Math.random() * 4)];
    else out += hex[Math.floor(Math.random() * 16)];
  }
  return out;
}
