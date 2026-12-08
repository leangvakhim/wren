#!/usr/bin/env node
// Builds the website (wren.leangvakhim.com) from website/src into website/dist.
//
//   node website/build.mjs                       normal build (asks GitHub which releases are published)
//   node website/build.mjs --offline             no network: treats every git tag v* as published
//   node website/build.mjs --include-unreleased  preview: also shows CHANGELOG sections not released yet
//
// What it fills in:
//   {{version}}, {{latest_title}}, {{release_count}}, {{built}}   latest PUBLISHED release, so download
//                                                                  links never point at a draft
//   <!-- build:latest-releases -->   the newest three releases on the home page
//   /* build:releases */[]           every release for /releases/ (from CHANGELOG.md)
//   <!-- build:csp -->               a Content-Security-Policy allowing only the page's own scripts
//
// No dependencies; needs Node 18 or newer.
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { cpSync, existsSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync, appendFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const REPO = 'leangvakhim/wren-releases';   // the PUBLIC repo with the downloads (the code repo is private)
const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = join(HERE, '..');
const SRC = join(HERE, 'src');
const OUT = join(HERE, 'dist');
const args = new Set(process.argv.slice(2));
const OFFLINE = args.has('--offline');
const UNRELEASED = args.has('--include-unreleased');
const KINDS = { new: 'new', improved: 'improved', fixed: 'fixed' };

const warn = (m) => console.warn(`warning: ${m}`);
const fail = (m) => { console.error(`error: ${m}`); process.exit(1); };
const today = () => new Date().toISOString().slice(0, 10);
const cmpVersion = (a, b) => {
  const pa = a.split('.').map(Number), pb = b.split('.').map(Number);
  for (let i = 0; i < 3; i++) if (pa[i] !== pb[i]) return pa[i] - pb[i];
  return 0;
};

// ---------- CHANGELOG.md -> [{ v, title, summary, items: [[kind, text]] }] ----------
function parseChangelog(text) {
  const releases = [];
  let cur = null, kind = null, para = null, item = null;
  const endItem = () => { if (item) { cur.items.push([item.kind, item.text.trim()]); item = null; } };
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.replace(/\s+$/, '');
    const head = /^## (\d+\.\d+\.\d+)$/.exec(line);
    if (head) {
      endItem();
      cur = { v: head[1], title: '', summary: '', items: [], intro: [] };
      releases.push(cur); kind = null; para = cur.intro;
      continue;
    }
    if (!cur) continue;
    const group = /^### (.+)$/.exec(line);
    if (group) {
      endItem(); para = null;
      kind = KINDS[group[1].trim().toLowerCase()];
      if (!kind) warn(`${cur.v}: unknown group "### ${group[1]}" (use New, Improved or Fixed); its items count as New`);
      kind = kind || 'new';
      continue;
    }
    const bullet = /^[-*] (.*)$/.exec(line);
    if (bullet) {
      endItem(); para = null;
      // Items outside a group: "Fixed: ..." counts as fixed, anything else as new.
      item = { kind: kind || (/^fixed\b/i.test(bullet[1]) ? 'fixed' : 'new'), text: bullet[1] };
      continue;
    }
    if (line === '') { endItem(); if (para && para.length) para = null; continue; }
    if (item) item.text += ' ' + line.trim();
    else if (para) para.push(line.trim());
  }
  endItem();
  for (const r of releases) {
    const intro = r.intro.join(' ');
    const m = /^\*\*(.+?)\.?\*\*\.?\s*(.*)$/.exec(intro);
    if (m) { r.title = m[1].replace(/\.$/, ''); r.summary = m[2]; }
    else {
      warn(`${r.v}: no "**Title.** sentence" line under the heading; using the first item as the title`);
      const first = r.items[0]?.[1] ?? '';
      r.title = (/^\*\*(.+?)\*\*/.exec(first)?.[1]) || `Wren ${r.v}`;
      r.summary = intro;
    }
    delete r.intro;
    if (!r.items.length) warn(`${r.v}: no items`);
  }
  return releases;
}

// ---------- Which versions are published, and when ----------
async function githubReleases() {
  const headers = { Accept: 'application/vnd.github+json', 'User-Agent': 'wren-website-build' };
  if (process.env.GITHUB_TOKEN) headers.Authorization = `Bearer ${process.env.GITHUB_TOKEN}`;
  const res = await fetch(`https://api.github.com/repos/${REPO}/releases?per_page=100`, { headers, signal: AbortSignal.timeout(20000) });
  if (!res.ok) throw new Error(`GitHub answered ${res.status} ${res.statusText}`);
  const list = await res.json();
  const out = new Map();
  for (const r of list) {
    const v = /^v?(\d+\.\d+\.\d+)$/.exec(r.tag_name ?? '')?.[1];
    // Releases copied from the old repo keep their real date in a comment in the notes.
    const copied = /<!-- wren-published: (\d{4}-\d{2}-\d{2}) -->/.exec(r.body ?? '')?.[1];
    if (v && !r.draft && !r.prerelease) out.set(v, copied || (r.published_at ?? '').slice(0, 10) || null);
  }
  return out;
}

function gitTags() {
  const out = new Map();
  try {
    const text = execFileSync('git', ['-C', ROOT, 'for-each-ref', '--format=%(refname:short) %(creatordate:short)', 'refs/tags/v*'], { encoding: 'utf8' });
    for (const line of text.split('\n')) {
      const m = /^v(\d+\.\d+\.\d+) (\d{4}-\d{2}-\d{2})$/.exec(line.trim());
      if (m) out.set(m[1], m[2]);
    }
  } catch { warn('could not read git tags'); }
  return out;
}

// ---------- Rendering helpers ----------
const esc = (s) => s.replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const md = (s) => esc(s).replace(/\*\*(.+?)\*\*/g, '<b>$1</b>').replace(/`(.+?)`/g, '<code>$1</code>');
const longDate = (iso) => new Date(iso + 'T12:00:00Z').toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric', timeZone: 'UTC' });
const sha256 = (s) => createHash('sha256').update(s, 'utf8').digest('base64');

function csp(html) {
  const hashes = [...html.matchAll(/<script>([\s\S]*?)<\/script>/g)].map((m) => `'sha256-${sha256(m[1])}'`);
  if (/<script\s+src=/i.test(html)) fail('external <script src> found; the site must stay self-contained');
  const policy = [
    "default-src 'self'",
    `script-src ${hashes.length ? hashes.join(' ') : "'none'"}`,
    "style-src 'self' 'unsafe-inline'",
    "img-src 'self' data:",
    "connect-src 'none'",
    "object-src 'none'",
    "base-uri 'none'",
    "form-action 'none'",
  ].join('; ');
  return `<meta http-equiv="Content-Security-Policy" content="${policy}">`;
}

function htmlFiles(dir) {
  return readdirSync(dir).flatMap((name) => {
    const p = join(dir, name);
    return statSync(p).isDirectory() ? htmlFiles(p) : /\.(html|xml)$/.test(name) ? [p] : [];
  });
}

// ---------- Build ----------
const changelog = parseChangelog(readFileSync(join(ROOT, 'CHANGELOG.md'), 'utf8'));
if (!changelog.length) fail('CHANGELOG.md has no "## x.y.z" sections');

let published;
if (OFFLINE) published = gitTags();
else {
  try { published = await githubReleases(); }
  catch (e) {
    if (process.env.CI) fail(`could not read the releases from GitHub: ${e.message}`);
    warn(`could not read the releases from GitHub (${e.message}); using git tags instead`);
    published = gitTags();
  }
}
const tags = gitTags();

// The newest published release decides the version and download links. Older versions are
// listed when they have a GitHub release or at least a git tag (0.1.0 was tagged, never published).
const newestPublished = [...published.keys()].sort(cmpVersion).pop();
if (!newestPublished) fail('GitHub has no published release yet');
const releases = changelog
  .filter((r) => UNRELEASED || (cmpVersion(r.v, newestPublished) <= 0 && (published.has(r.v) || tags.has(r.v))))
  .map((r) => ({ ...r, date: published.get(r.v) || tags.get(r.v) || today() }))
  .sort((a, b) => cmpVersion(b.v, a.v));
for (const v of published.keys()) if (!changelog.some((r) => r.v === v)) warn(`${v} is published but CHANGELOG.md has no section for it`);
for (const r of changelog) {
  if (cmpVersion(r.v, newestPublished) > 0) console.log(`note: ${r.v} is not published yet${UNRELEASED ? ' (shown, --include-unreleased)' : '; left out until you publish it'}`);
  else if (!published.has(r.v) && !tags.has(r.v)) warn(`${r.v} has no GitHub release and no git tag; left out`);
}
if (!releases.length) fail('no published release has a CHANGELOG.md section');

const latest = releases[0];
const values = {
  version: latest.v,
  latest_title: esc(latest.title),
  release_count: String(releases.length),
  built: today(),
};
const latestHtml = releases.slice(0, 3).map((r) => `        <li>
          <div class="ver">${r.v}<time datetime="${r.date}">${longDate(r.date)}</time></div>
          <div><h3>${md(r.title)}</h3><p>${md(r.summary)}</p></div>
        </li>`).join('\n');
const releasesJson = JSON.stringify(releases).replace(/</g, '\\u003c').replace(/\u2028/g, '\\u2028').replace(/\u2029/g, '\\u2029');

rmSync(OUT, { recursive: true, force: true });
cpSync(SRC, OUT, { recursive: true });
for (const file of htmlFiles(OUT)) {
  let s = readFileSync(file, 'utf8');
  // Functions, not strings: release notes may hold `$&`, `$'` or `$\`` (e.g. "`$…$`"),
  // which String.replace would read as patterns.
  s = s.replace('<!-- build:latest-releases -->', () => latestHtml);
  s = s.replace('/* build:releases */[]', () => releasesJson);
  s = s.replace(/\{\{(\w+)\}\}/g, (m, k) => (k in values ? values[k] : m));
  if (s.includes('<!-- build:csp -->')) {
    const meta = csp(s);
    s = s.replace('<!-- build:csp -->', () => meta);
  }
  const left = /\{\{\w+\}\}|build:(csp|releases|latest-releases)/.exec(s);
  if (left) fail(`${file.slice(OUT.length + 1)} still contains "${left[0]}"`);
  writeFileSync(file, s);
}

console.log(`Built website/dist: latest ${latest.v} (${latest.date}), ${releases.length} releases, ${releases.reduce((n, r) => n + r.items.length, 0)} changes.`);
if (process.env.GITHUB_OUTPUT) appendFileSync(process.env.GITHUB_OUTPUT, `version=${latest.v}\n`);
if (!existsSync(join(OUT, 'index.html'))) fail('website/dist/index.html is missing');
