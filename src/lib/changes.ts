import type { AnswerChanges, ChangedFile, ChangeHunk, Msg } from './types';

/** What each answer changed in the code (src-tauri/src/changes.rs): helpers for the block in the chat and the panel. */

export interface Row {
  sign: ' ' | '+' | '-';
  text: string;
  /** Line number in the old / new file. */
  old: number | null;
  now: number | null;
  /** The part of the line that differs from its counterpart [from, to). */
  mark: [number, number] | null;
}

/** The part of two versions of a line that differs, or null when they have little in common. */
function differ(a: string, b: string): [[number, number], [number, number]] | null {
  let s = 0;
  const max = Math.min(a.length, b.length);
  while (s < max && a[s] === b[s]) s++;
  let e = 0;
  while (e < max - s && a[a.length - 1 - e] === b[b.length - 1 - e]) e++;
  const same = a.slice(0, s).trim().length + (e ? a.slice(-e).trim().length : 0);
  if (same * 3 < Math.max(a.trim().length, b.trim().length)) return null;
  return [
    [s, a.length - e],
    [s, b.length - e],
  ];
}

export function rowsOf(h: Pick<ChangeHunk, 'old' | 'new' | 'lines'>): Row[] {
  let old = h.old;
  let now = h.new;
  const rows: Row[] = h.lines.map((l) => {
    const sign = (l[0] ?? ' ') as Row['sign'];
    return { sign, text: l.slice(1), old: sign === '+' ? null : old++, now: sign === '-' ? null : now++, mark: null };
  });
  // Removed lines followed by as many added ones: the same lines, changed.
  for (let i = 0; i < rows.length; ) {
    let d = i;
    while (rows[d]?.sign === '-') d++;
    let a = d;
    while (rows[a]?.sign === '+') a++;
    if (d > i && a - d === d - i) {
      for (let k = 0; k < d - i; k++) {
        const m = differ(rows[i + k].text, rows[d + k].text);
        if (m) [rows[i + k].mark, rows[d + k].mark] = m;
      }
    }
    i = Math.max(a, i + 1);
  }
  return rows;
}

/** "38–41": the new line numbers, or the old ones when only removed lines are in it. */
export function span(rows: Row[]): string {
  const removed = rows.some((r) => r.sign === '-') && !rows.some((r) => r.sign === '+');
  const n = rows.map((r) => (removed ? r.old : r.now)).filter((x): x is number => x !== null);
  if (!n.length) return '1';
  return n[0] === n[n.length - 1] ? `${n[0]}` : `${n[0]}–${n[n.length - 1]}`;
}

export const canUndo = (f: ChangedFile) => !f.binary && !f.big && f.hunks.length > 0;
export const isUndone = (f: ChangedFile) => canUndo(f) && f.hunks.every((h) => h.undone);

/** Added / removed lines, without the undone ones. */
export function counts(files: ChangedFile[]): { add: number; del: number } {
  let add = 0;
  let del = 0;
  for (const f of files) {
    if (!f.hunks.length) {
      add += f.add;
      del += f.del;
    }
    for (const h of f.hunks) {
      if (h.undone) continue;
      for (const l of h.lines) {
        if (l[0] === '+') add++;
        else if (l[0] === '-') del++;
      }
    }
  }
  return { add, del };
}

const clean = (p: string) => p.replace(/\\/g, '/').replace(/\/+$/, '');

/** A changed file's path as the AI knows it: inside its folder, or the full path. */
export function pathFor(cwd: string, root: string, path: string): string {
  const full = `${clean(root)}/${path}`;
  const base = `${clean(cwd)}/`;
  return full.startsWith(base) ? full.slice(base.length) : full;
}

/** Lines you pointed at, for the next message. */
export interface LineRef {
  path: string;
  lines: string;
  code: string;
}

const MAX_CODE = 30;
/** The message with the lines it is about. */
export function withRefs(refs: LineRef[], text: string): string {
  const parts = refs.map((r) => {
    const code = r.code.split('\n');
    const more = code.length > MAX_CODE ? `\n… (${code.length - MAX_CODE} more lines)` : '';
    return `About ${r.path}, ${/[–-]/.test(r.lines) ? 'lines' : 'line'} ${r.lines}:\n${code.slice(0, MAX_CODE).join('\n')}${more}`;
  });
  return [...parts, text].join('\n\n');
}

// ---- two panes working in the same folder at the same time ----

interface Work {
  pane: string;
  root: string;
  from: number;
  to: number | null;
}
let work: Work[] = [];

export function workStarted(pane: string, root: string) {
  const now = Date.now();
  workEnded(pane);
  work = work.filter((w) => w.to === null || now - w.to < 6 * 3600_000);
  work.push({ pane, root, from: now, to: null });
}
export function workEnded(pane: string) {
  for (const w of work) if (w.pane === pane && w.to === null) w.to = Date.now();
}
/** Another pane worked in this folder since `from`. */
export const shared = (pane: string, root: string, from: number) => work.some((w) => w.pane !== pane && w.root === root && (w.to === null || w.to >= from));

/** Only the files this answer's own steps name (another pane changed the rest). */
export function namedIn(c: AnswerChanges, cwd: string, steps: Pick<Msg, 'role' | 'detail'>[]): AnswerChanges {
  const text = steps
    .filter((m) => m.role === 'tool' && m.detail)
    .map((m) => clean(m.detail!))
    .join('\n');
  return { ...c, more: 0, files: c.files.filter((f) => text.includes(pathFor(cwd, c.root, f.path)) || text.includes(f.path)) };
}
