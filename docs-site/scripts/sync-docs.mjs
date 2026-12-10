// Copies ../docs into src/content/docs for Starlight, so the Markdown in docs/
// stays plain and readable on GitHub. Adds a title from each file's first
// heading and rewrites links between docs to site URLs.
import { cpSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join, posix, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const src = join(here, '../../docs');
const out = join(here, '../src/content/docs');
const base = '/docs';
const skipDirs = new Set(['brand']);
// Contributor notes (plans, research, work notes, release-note bodies): kept on
// GitHub, not published on the site. Links to them point at GitHub instead.
const githubOnlyFiles = new Set(['PRD.md', 'PHASE-1.md', 'DEFERRED.md', 'MEDIA-CHECKLIST.md', 'RESEARCH.md', 'TAPS.md', 'agent-runbook.md']);
const githubOnlyDirs = ['notes/', 'releases/', 'proposals/'];
const githubOnly = { has: (rel) => githubOnlyFiles.has(rel) || githubOnlyDirs.some((d) => rel.startsWith(d)) };
const repoBlob = 'https://github.com/jasoncronje/bedussi/blob/main/';
const editBase = 'https://github.com/jasoncronje/bedussi/edit/main/docs/';

const slug = (p) => p.replace(/\.md$/, '').split('/').map((s) => s.toLowerCase()).join('/');

function walk(dir) {
  return readdirSync(dir).flatMap((name) => {
    const full = join(dir, name);
    if (statSync(full).isDirectory()) return skipDirs.has(name) ? [] : walk(full);
    return [full];
  });
}

// GitHub alerts (> [!WARNING]) -> Starlight asides (:::caution), so the same
// file reads well on GitHub and on the site.
const alertKinds = { NOTE: 'note', TIP: 'tip', IMPORTANT: 'note', WARNING: 'caution', CAUTION: 'danger' };
function githubAlertsToAsides(text) {
  return text.replace(/^> \[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\]\n((?:>.*\n?)*)/gm, (_, kind, body) => {
    const inner = body.replace(/^> ?/gm, '').trimEnd();
    return `:::${alertKinds[kind]}\n${inner}\n:::\n`;
  });
}

rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });

for (const file of walk(src)) {
  const rel = relative(src, file).split('\\').join('/');
  const dest = join(out, rel);
  mkdirSync(dirname(dest), { recursive: true });
  if (!rel.endsWith('.md')) { cpSync(file, dest); continue; }
  if (rel.startsWith('media/')) continue; // photo notes, not a page
  if (githubOnly.has(rel)) continue;

  let text = readFileSync(file, 'utf8');
  if (!text.startsWith('---\n')) {
    const m = text.match(/^# (.+)\n+/);
    const title = m ? m[1].trim() : rel;
    if (m) text = text.slice(m[0].length);
    text = `---\ntitle: ${JSON.stringify(title)}\neditUrl: ${editBase}${rel}\n---\n\n${text}`;
  }
  text = githubAlertsToAsides(text);
  // [x](OTHER.md#part) -> [x](/bedussi/other/#part)
  text = text.replace(/\]\((?!https?:|#|\/)([^)\s#]+\.md)(#[^)]*)?\)/g, (_, target, hash = '') => {
    const resolved = posix.normalize(posix.join(posix.dirname(rel), target));
    if (githubOnly.has(resolved)) return `](${repoBlob}docs/${resolved}${hash})`;
    const page = slug(resolved) === 'index' ? '' : `${slug(resolved)}/`;
    return `](${base}/${page}${hash})`;
  });
  // [x](../crates/foo.rs) -> GitHub, since only docs/ is on the site.
  text = text.replace(/\]\((?!https?:|#|\/)([^)\s#]+)(#[^)]*)?\)/g, (match, target, hash = '') => {
    const resolved = posix.normalize(posix.join('docs', posix.dirname(rel), target));
    if (resolved.startsWith('docs/')) return match;
    return `](${repoBlob}${resolved}${hash})`;
  });
  writeFileSync(dest, text);
}
// The home page lives here, not in docs/, because it uses Starlight components.
cpSync(join(here, '../src/home.mdx'), join(out, 'index.mdx'));
console.log(`synced docs -> ${relative(process.cwd(), out)}`);
