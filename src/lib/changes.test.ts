// @ts-nocheck -- plain Node test, run with: node --experimental-strip-types --no-warnings src/lib/changes.test.ts
import assert from 'node:assert/strict';
import { couldChange, counts, filesChanged, folderKnown, folderRead, isUndone, namedIn, nothingText, pathFor, rowsOf, shared, span, untrackedText, withRefs, workEnded, workStarted } from './changes.ts';

const h = { old: 38, new: 38, where: '', lines: [' fn() {', '-  let a = round(x);', '-  b();', '+  let a = floor(x);', '+  completely different', ' }'] };
const rows = rowsOf(h);
assert.deepEqual(rows.map((r) => [r.old, r.now]), [[38, 38], [39, null], [40, null], [null, 39], [null, 40], [41, 41]]);
assert.equal(rows[1].text.slice(...rows[1].mark), 'round');
assert.equal(rows[3].text.slice(...rows[3].mark), 'floor');
assert.equal(rows[2].mark, null, 'lines with little in common are not marked');
assert.equal(span(rows), '38–41');
assert.equal(span(rows.slice(0, 3)), '38–40');
assert.equal(span(rows.slice(3, 4)), '39');

const f = (path, over = {}) => ({ path, kind: 'M', binary: false, big: false, add: 2, del: 2, hunks: [{ ...h }, { ...h, undone: true }], ...over });
assert.deepEqual(counts([f('a')]), { add: 2, del: 2 });
assert.deepEqual(counts([f('a', { hunks: [], big: true, add: 900 })]), { add: 900, del: 2 });
assert.equal(isUndone(f('a')), false);
assert.equal(isUndone(f('a', { hunks: [{ ...h, undone: true }] })), true);
assert.equal(isUndone(f('a', { hunks: [], binary: true })), false);

assert.equal(pathFor('/p/app', '/p', 'app/src/a.ts'), 'src/a.ts');
assert.equal(pathFor('/p/app/', '/p', 'other/a.ts'), '/p/other/a.ts');
assert.equal(pathFor('C:\\p', 'C:\\p', 'src/a.ts'), 'src/a.ts');

assert.equal(withRefs([], 'hi'), 'hi');
assert.equal(withRefs([{ path: 'a.ts', lines: '3–4', code: 'x\ny' }], 'fix it'), 'About a.ts, lines 3–4:\nx\ny\n\nfix it');
assert.match(withRefs([{ path: 'a.ts', lines: '1–40', code: Array(40).fill('x').join('\n') }], 'q'), /10 more lines/);

// two panes in one folder: each block keeps its own files
const from = Date.now();
workStarted('pane-1', '/p');
assert.equal(shared('pane-1', '/p', from), false);
workStarted('pane-2', '/p');
workEnded('pane-2');
assert.equal(shared('pane-1', '/p', from), true);
assert.equal(shared('pane-1', '/other', from), false);
const set = { root: '/p', more: 0, files: [f('src/a.ts'), f('src/b.ts')] };
assert.deepEqual(namedIn(set, '/p', [{ role: 'tool', detail: '/p/src/a.ts' }, { role: 'assistant', detail: 'src/b.ts' }]).files.map((x) => x.path), ['src/a.ts']);
// ... and names what it left out, instead of dropping it silently
assert.deepEqual(namedIn({ ...set, more: 3 }, '/p', [{ role: 'tool', detail: '/p/src/a.ts' }]).others, ['src/b.ts', '3 more']);
assert.equal(namedIn(set, '/p', [{ role: 'tool', detail: 'src/a.ts src/b.ts' }]).others, undefined);

// an answer without a block always gets a reason
for (const why of ['git', 'gone', 'home', 'large', 'many', 'failed', 'compare', 'late']) assert.match(untrackedText(why), /^Code changes not tracked: .{20,}\.$/);
assert.equal(untrackedText('something new'), untrackedText('failed'));
const tool = (text) => ({ role: 'tool', text });
assert.equal(couldChange([{ role: 'user', text: 'Bash' }, tool('Read'), tool('Grep'), tool('read_file'), tool('web_search'), tool('AskUserQuestion'), tool('ToolSearch')]), false);
for (const t of ['Bash', 'Edit', 'Write', 'shell', 'edit', 'run_command', 'write_file', 'mcp__x__do', 'NotebookEdit']) assert.equal(couldChange([tool(t)]), true, t);
assert.equal(nothingText({ root: '/p', files: [], more: 0 }), 'No tracked files changed.');
assert.match(nothingText({ root: '/p', files: [], more: 0, others: ['a', 'b', 'c', 'd', 'e', 'f'] }), /a, b, c, d, e and 1 more\.$/);
assert.match(nothingText({ root: '/p', files: [], more: 0, late: true }), /may be missing/);
assert.deepEqual([filesChanged(1), filesChanged(3)], ['1 file changed', '3 files changed']);
assert.equal(folderKnown('/p'), false);
folderRead('/p/');
assert.equal(folderKnown('/p'), true);
console.log('changes: ok');
