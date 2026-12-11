/**
 * The small, safe part of Markdown that release notes use
 * (docs/releases/<version>.md, the GitHub release body): paragraphs,
 * `-` lists, headings, **bold**, *italic*, `code` and [links](url).
 * Everything else stays plain text: no HTML, no images, nothing that runs.
 *
 * GitHub alerts (`> [!NOTE]` and the quoted lines after it) are dropped:
 * they are for readers on GitHub (the AI disclosure banner). Any other
 * quote becomes a quiet note.
 *
 * Pure (no React Native) so node --test can run it: markdown.test.mts.
 */

export type Inline =
  | { kind: 'text'; text: string }
  | { kind: 'bold'; children: Inline[] }
  | { kind: 'italic'; children: Inline[] }
  | { kind: 'code'; text: string }
  | { kind: 'link'; url: string; children: Inline[] };

export type Block =
  | { kind: 'paragraph'; inlines: Inline[] }
  | { kind: 'heading'; inlines: Inline[] }
  | { kind: 'list'; items: Inline[][] }
  | { kind: 'note'; inlines: Inline[] };

const alert = /^\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\]\s*$/i;
const bullet = /^\s{0,3}[-*+]\s+(.*)$/;
const heading = /^\s{0,3}#{1,6}\s+(.*?)\s*#*\s*$/;

/** Links open only on these schemes; anything else (javascript:, data:, relative) is shown as its text. */
export function safeUrl(url: string): string | null {
  const u = url.trim();
  return /^(https?:\/\/|mailto:)/i.test(u) && !/\s/.test(u) ? u : null;
}

export function parseMarkdown(source: string | null | undefined): Block[] {
  if (!source) return [];
  const lines = source.replace(/\r\n?/g, '\n').split('\n');
  const blocks: Block[] = [];
  let paragraph: string[] = [];
  let list: string[] | null = null;

  const flush = () => {
    if (paragraph.length) blocks.push({ kind: 'paragraph', inlines: parseInline(paragraph.join(' ')) });
    paragraph = [];
    if (list?.length) blocks.push({ kind: 'list', items: list.map(parseInline) });
    list = null;
  };

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i]!;
    if (!line.trim()) {
      flush();
      continue;
    }
    if (/^\s{0,3}>/.test(line)) {
      flush();
      const quoted: string[] = [];
      while (i < lines.length && /^\s{0,3}>/.test(lines[i]!)) {
        quoted.push(lines[i]!.replace(/^\s{0,3}>\s?/, ''));
        i++;
      }
      i--;
      if (alert.test(quoted[0]!.trim())) continue;
      const text = quoted.map((q) => q.trim()).filter(Boolean).join(' ');
      if (text) blocks.push({ kind: 'note', inlines: parseInline(text) });
      continue;
    }
    const h = heading.exec(line);
    if (h) {
      flush();
      if (h[1]) blocks.push({ kind: 'heading', inlines: parseInline(h[1]) });
      continue;
    }
    const b = bullet.exec(line);
    if (b) {
      if (paragraph.length) {
        blocks.push({ kind: 'paragraph', inlines: parseInline(paragraph.join(' ')) });
        paragraph = [];
      }
      (list ??= []).push(b[1]!.trim());
      continue;
    }
    // An indented line under a list item continues it; otherwise it's prose.
    if (list && /^\s+\S/.test(line)) {
      list[list.length - 1] += ` ${line.trim()}`;
      continue;
    }
    if (list) flush();
    paragraph.push(line.trim());
  }
  flush();
  return blocks;
}

const token = /\*\*(.+?)\*\*|`([^`]+)`|\[([^\]]+)\]\(((?:[^()\s]|\([^()\s]*\))+)\)|(?<![\w*])\*(?!\s)([^*]+?)\*(?![\w*])/g;

export function parseInline(text: string): Inline[] {
  const out: Inline[] = [];
  const push = (t: string) => {
    if (!t) return;
    const last = out[out.length - 1];
    if (last?.kind === 'text') last.text += t;
    else out.push({ kind: 'text', text: t });
  };
  let at = 0;
  const re = new RegExp(token);
  for (let m = re.exec(text); m; m = re.exec(text)) {
    push(text.slice(at, m.index));
    if (m[1] !== undefined) out.push({ kind: 'bold', children: parseInline(m[1]) });
    else if (m[2] !== undefined) out.push({ kind: 'code', text: m[2] });
    else if (m[3] !== undefined) {
      const url = safeUrl(m[4]!);
      if (url) out.push({ kind: 'link', url, children: parseInline(m[3]) });
      else push(m[3]);
    } else if (m[5] !== undefined) out.push({ kind: 'italic', children: parseInline(m[5]) });
    at = m.index + m[0].length;
  }
  push(text.slice(at));
  return out;
}

/** The notes as plain text, for accessibility labels and one-line previews. */
export function plainText(inlines: Inline[]): string {
  return inlines.map((i) => (i.kind === 'text' || i.kind === 'code' ? i.text : plainText(i.children))).join('');
}

/**
 * The first `budget` lines of the notes (a paragraph, heading, note or
 * list item each count one), and whether anything was left out.
 */
export function clip(blocks: Block[], budget: number): { blocks: Block[]; clipped: boolean } {
  const out: Block[] = [];
  let left = budget;
  for (const block of blocks) {
    if (left <= 0) return { blocks: out, clipped: true };
    if (block.kind === 'list') {
      const items = block.items.slice(0, left);
      out.push({ kind: 'list', items });
      left -= items.length;
      if (items.length < block.items.length) return { blocks: out, clipped: true };
    } else {
      out.push(block);
      left -= 1;
    }
  }
  return { blocks: out, clipped: false };
}
