<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { canUndo, counts, filesChanged, isUndone, LATE, othersText, rowsOf, span, type LineRef, type Row } from './changes';
  import { copyText } from './markdown';
  import { settings } from './settings.svelte';
  import type { AnswerChanges, ChangedFile, ChangeHunk } from './types';

  /**
   * The code one answer changed: files, their lines, undo / redo, "Ask about
   * these lines" and "Open in my editor". Under the answer in the chat, and
   * once per answer in the side panel's Changes tab.
   */
  let {
    changes,
    locked = false,
    allOpen = false,
    onundo,
    onask,
    onpanel,
  }: {
    changes: AnswerChanges;
    /** The AI is working: undo waits. */
    locked?: boolean;
    /** Starts with every file's lines shown. */
    allOpen?: boolean;
    /** Undo / redo; returns what went wrong ('' = fine). */
    onundo: (picks: { file: ChangedFile; hunks: ChangeHunk[] }[], undo: boolean) => Promise<string>;
    onask: (ref: LineRef) => void;
    /** Shows every change of the chat in the side panel. */
    onpanel?: () => void;
  } = $props();

  let shut = $state(false);
  // svelte-ignore state_referenced_locally
  let open = $state<Record<string, boolean>>(allOpen ? Object.fromEntries(changes.files.map((f) => [f.path, true])) : {});
  let confirming = $state(false);
  let working = $state(false);
  let problem = $state('');
  let said = $state('');
  let saidTimer: ReturnType<typeof setTimeout> | undefined;
  /** Selected lines: file path, hunk, first and last row. */
  let sel = $state<{ h: ChangeHunk; a: number; b: number } | null>(null);

  const files = $derived(changes.files);
  const total = $derived(counts(files));
  const undoable = $derived(files.filter(canUndo));
  const allUndone = $derived(undoable.length > 0 && undoable.every(isUndone));
  const everyOpen = $derived(files.every((f) => open[f.path]));
  const LOCK = 'Wait until the task finishes';

  /** Show this file's lines (the panel's next / previous change). */
  export function reveal(path: string) {
    shut = false;
    open[path] = true;
  }

  function showAll(on: boolean) {
    for (const f of files) open[f.path] = on;
    if (on) shut = false;
  }

  async function change(picks: { file: ChangedFile; hunks: ChangeHunk[] }[], undo: boolean) {
    if (working || locked) return;
    working = true;
    confirming = false;
    sel = null;
    problem = await onundo(picks.filter((p) => p.hunks.length), undo);
    working = false;
  }
  const undoFile = (f: ChangedFile) => change([{ file: f, hunks: f.hunks.filter((h) => !h.undone) }], true);
  const redoFile = (f: ChangedFile) => change([{ file: f, hunks: f.hunks.filter((h) => h.undone) }], false);
  const undoAll = (undo: boolean) => change(undoable.map((f) => ({ file: f, hunks: f.hunks.filter((h) => !!h.undone !== undo) })), undo);

  function say(text: string) {
    said = text;
    clearTimeout(saidTimer);
    saidTimer = setTimeout(() => (said = ''), 2500);
  }
  async function copyPath(f: ChangedFile) {
    say((await copyText(f.path)) ? `Copied ${f.path}` : "Couldn't copy the path");
  }
  async function editor(f: ChangedFile, line: number) {
    problem = '';
    try {
      await invoke('open_in_editor', { root: changes.root, path: f.path, line: Math.max(1, line), editor: settings.editor });
    } catch (e) {
      problem = String(e);
    }
  }

  const code = (rows: Row[]) => rows.map((r) => r.text).join('\n');
  function ask(f: ChangedFile, rows: Row[]) {
    onask({ path: f.path, lines: span(rows), code: rows.map((r) => `${r.sign} ${r.text}`).join('\n') });
    sel = null;
  }
  async function copyLines(rows: Row[]) {
    say((await copyText(code(rows))) ? 'Copied the lines' : "Couldn't copy the lines");
    sel = null;
  }

  function pickLine(e: PointerEvent, h: ChangeHunk, i: number) {
    if (e.button !== 0) return;
    e.preventDefault();
    sel = e.shiftKey && sel?.h === h ? { ...sel, b: i } : { h, a: i, b: i };
    const box = (e.currentTarget as HTMLElement).closest('.code');
    const move = (m: PointerEvent) => {
      const row = (document.elementFromPoint(m.clientX, m.clientY) as HTMLElement | null)?.closest<HTMLElement>('.ln');
      if (row && box?.contains(row) && sel) sel = { ...sel, b: Number(row.dataset.i) };
    };
    const up = () => {
      removeEventListener('pointermove', move);
      removeEventListener('pointerup', up);
      removeEventListener('pointercancel', up);
    };
    addEventListener('pointermove', move);
    addEventListener('pointerup', up);
    addEventListener('pointercancel', up);
  }

  const name = (p: string) => p.slice(p.lastIndexOf('/') + 1);
  const dir = (p: string) => p.slice(0, Math.max(0, p.lastIndexOf('/')));
  const KIND = { M: 'Changed', A: 'New file', D: 'Deleted' } as const;
</script>

{#snippet num(c: { add: number; del: number })}
  <span class="num">{#if c.add}<span class="plus">+{c.add}</span>{/if}{#if c.del} <span class="minus">−{c.del}</span>{/if}<span class="sr"> lines</span></span>
{/snippet}
{#snippet undoIcon(redo: boolean)}
  <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style:transform={redo ? 'scaleX(-1)' : undefined}><path d="M9 14 4 9l5-5" /><path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H11" /></svg>
{/snippet}
{#snippet editorIcon()}
  <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M15 3h6v6M10 14 21 3M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" /></svg>
{/snippet}

<section class="chg" aria-label="Code changes">
  <div class="chead">
    <button class="tg" aria-expanded={!shut} onclick={() => (shut = !shut)}>
      <svg class="caret" class:shut width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg>
      <svg class="fi" width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8zM9 10h6M12 13V7M9 17h6" /></svg>
      <span>{filesChanged(files.length + changes.more)}</span>
    </button>
    {#if allUndone}<span class="mut">All undone</span>{:else}{@render num(total)}{/if}
    <span class="acts">
      <button class="lnk" onclick={() => showAll(!everyOpen || shut)}>{everyOpen && !shut ? 'Hide all code' : 'Show all code'}</button>
      {#if onpanel}<button class="lnk" onclick={onpanel} title="Every change of this chat, in the side panel">Open in panel</button>{/if}
      {#if undoable.length}
        <button class="lnk" disabled={locked || working} title={locked ? LOCK : undefined} onclick={() => (allUndone ? undoAll(false) : (confirming = true))}>{allUndone ? 'Redo all' : 'Undo all'}</button>
      {/if}
    </span>
  </div>
  {#if confirming}
    <div class="bar warn" role="alertdialog" aria-label="Undo all changes of this answer?">
      <span>Put {undoable.length === 1 ? 'this file' : `these ${undoable.length} files`} back to how {undoable.length === 1 ? 'it was' : 'they were'} before this answer? Your own later edits stay, and you can redo it.</span>
      <button class="mini" onclick={() => (confirming = false)}>Cancel</button>
      <button class="mini red" onclick={() => undoAll(true)}>Undo all</button>
    </div>
  {/if}
  {#if problem}
    <div class="bar bad" role="alert"><span>{problem}</span><button class="mini" onclick={() => (problem = '')}>OK</button></div>
  {/if}
  {#if said}<div class="bar" role="status"><span>{said}</span></div>{/if}
  {#if changes.late}<div class="bar warn" role="status"><span>{LATE}</span></div>{/if}

  {#if !shut}
    {#each files as f (f.path)}
      {@const off = isUndone(f)}
      <div class="frow">
        <button class="op" aria-expanded={!!open[f.path]} onclick={() => (open[f.path] = !open[f.path])} title={`${KIND[f.kind]}: ${f.path}`}>
          <svg class="caret" class:shut={!open[f.path]} width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg>
          <span class="knd {f.kind}">
            <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={f.kind === 'A' ? 'M12 5v14M5 12h14' : f.kind === 'D' ? 'M5 12h14' : 'M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z'} /></svg>
            <span class="sr">{KIND[f.kind]}</span>
          </span>
          <span class="path" class:gone={off}><b>{name(f.path)}</b> <span class="mut">{dir(f.path)}</span></span>
          {#if off}<span class="mut">Undone</span>{:else if f.binary}<span class="mut">Not text</span>{:else}{@render num(counts([f]))}{/if}
        </button>
        <button class="ic opt" onclick={() => copyPath(f)} aria-label={`Copy the path of ${f.path}`} title="Copy the path">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="9" width="12" height="12" rx="2" /><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" /></svg>
        </button>
        {#if f.kind !== 'D'}<button class="ic" onclick={() => editor(f, f.hunks[0]?.new ?? 1)} aria-label={`Open ${f.path} in my editor`} title="Open in my editor">{@render editorIcon()}</button>{/if}
        {#if canUndo(f)}
          <button class="ic" disabled={locked || working} onclick={() => (off ? redoFile(f) : undoFile(f))} aria-label={`${off ? 'Redo' : 'Undo'} the changes in ${f.path}`} title={locked ? LOCK : off ? 'Redo this file' : 'Undo this file'}>{@render undoIcon(off)}</button>
        {/if}
      </div>
      {#if open[f.path]}
        {#if !f.hunks.length}
          <p class="none">{f.binary ? 'This file is not text, so there are no lines to show.' : f.big ? 'Too many changed lines to show here. Open the file in your editor.' : 'No lines changed (an empty file, or only its settings).'}</p>
        {/if}
        {#each f.hunks as h, hi (hi)}
          {@const rows = rowsOf(h)}
          {#if h.undone}
            <div class="hh undone" data-hunk={`${f.path}#${hi}`}>
              <span>Lines {span(rows)}: change undone</span>
              <button class="mini" disabled={locked || working} title={locked ? LOCK : undefined} onclick={() => change([{ file: f, hunks: [h] }], false)}>Redo</button>
            </div>
          {:else}
            <div data-hunk={`${f.path}#${hi}`}>
              <div class="hh">
                <span>Lines {span(rows)}{h.where ? ` · ${h.where}` : ''}</span>
                <button class="ic" onclick={() => ask(f, rows)} aria-label={`Ask about lines ${span(rows)}`} title="Ask the AI about these lines">
                  <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2zM8 9h8M8 13h5" /></svg>
                </button>
                {#if f.kind !== 'D'}<button class="ic" onclick={() => editor(f, rows.find((r) => r.sign === '+')?.now ?? h.new)} aria-label={`Open line ${h.new} in my editor`} title="Open here in my editor">{@render editorIcon()}</button>{/if}
                <button class="ic" disabled={locked || working} onclick={() => change([{ file: f, hunks: [h] }], true)} aria-label={`Undo the change in lines ${span(rows)}`} title={locked ? LOCK : 'Undo this change'}>{@render undoIcon(false)}</button>
              </div>
              <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
              <div class="code" tabindex="0" role="group" aria-label={`Changed lines in ${f.path}`}>
                <div>
                  {#each rows as r, i (i)}
                    <div class="ln" class:a={r.sign === '+'} class:d={r.sign === '-'} class:s={sel?.h === h && i >= Math.min(sel.a, sel.b) && i <= Math.max(sel.a, sel.b)} data-i={i}>
                      <button class="no" tabindex="-1" title="Click to select, drag or Shift+click for more lines" aria-label={`Select line ${r.now ?? r.old}`} onpointerdown={(e) => pickLine(e, h, i)}>{r.now ?? r.old}</button>
                      <span class="sg">{r.sign === '-' ? '−' : r.sign}</span>
                      <span class="tx">{#if r.mark}{r.text.slice(0, r.mark[0])}<mark>{r.text.slice(...r.mark)}</mark>{r.text.slice(r.mark[1])}{:else}{r.text || ' '}{/if}</span>
                    </div>
                  {/each}
                </div>
              </div>
              {#if sel?.h === h}
                {@const part = rows.slice(Math.min(sel.a, sel.b), Math.max(sel.a, sel.b) + 1)}
                <div class="bar pick" role="status">
                  <span>{span(part).includes('–') ? 'Lines' : 'Line'} {span(part)} selected</span>
                  <button class="mini pri" onclick={() => ask(f, part)}>Ask about {part.length === 1 ? 'this line' : 'these lines'}</button>
                  <button class="mini" onclick={() => copyLines(part)}>Copy</button>
                  <button class="mini" onclick={() => (sel = null)}>Cancel</button>
                </div>
              {/if}
            </div>
          {/if}
        {/each}
      {/if}
    {/each}
    {#if changes.more}<p class="none">And {changes.more} more file{changes.more === 1 ? '' : 's'}.</p>{/if}
    {#if changes.others?.length}<p class="none">{othersText(changes.others)}</p>{/if}
  {/if}
</section>

<style>
  .chg { container-type: inline-size; min-width: 0; border: 1px solid var(--border); border-radius: 12px; overflow: hidden; background: var(--surface); font-size: 13px; --add: color-mix(in srgb, var(--ok) 13%, var(--surface)); --add-w: color-mix(in srgb, var(--ok) 34%, var(--surface)); --del: color-mix(in srgb, var(--danger) 11%, var(--surface)); --del-w: color-mix(in srgb, var(--danger) 30%, var(--surface)); }
  .mut { color: var(--muted); font-size: 12px; }
  .chead { display: flex; align-items: center; flex-wrap: wrap; gap: 2px 6px; padding: 5px 8px 5px 5px; background: var(--surface-2); }
  .tg { display: flex; align-items: center; gap: 7px; padding: 4px 6px; border: 0; border-radius: 7px; background: transparent; color: var(--text); font: inherit; font-weight: 600; cursor: pointer; white-space: nowrap; }
  .tg:hover { background: var(--border); }
  .fi { color: var(--accent); flex: none; }
  .caret { flex: none; transition: transform 0.15s; }
  .caret.shut { transform: rotate(-90deg); }
  .num { flex: none; display: inline-flex; gap: 5px; font-size: 12.5px; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .plus { color: var(--ok); }
  .minus { color: var(--danger); }
  .acts { margin-left: auto; display: flex; flex-wrap: wrap; gap: 2px; }
  .lnk { border: 0; background: transparent; padding: 3px 6px; border-radius: 5px; color: var(--accent); font: inherit; font-size: 12.5px; font-weight: 550; cursor: pointer; white-space: nowrap; }
  .lnk:hover:not(:disabled) { background: var(--accent-soft); }
  .lnk:disabled { opacity: 0.5; cursor: default; }
  .frow { display: flex; align-items: center; gap: 1px; min-height: 36px; padding: 0 6px 0 4px; border-top: 1px solid var(--border); }
  .frow:hover { background: color-mix(in srgb, var(--surface-2) 55%, transparent); }
  .op { flex: 1; min-width: 0; display: flex; align-items: center; gap: 8px; height: 36px; padding: 0 6px; border: 0; background: transparent; color: var(--text); font: inherit; text-align: left; cursor: pointer; }
  .path { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .path b { font-weight: 600; }
  .path.gone { text-decoration: line-through; opacity: 0.6; }
  .knd { flex: none; display: grid; place-items: center; width: 18px; height: 18px; border-radius: 5px; background: var(--accent-soft); color: var(--accent); }
  .knd.A { background: var(--add); color: var(--ok); }
  .knd.D { background: var(--del); color: var(--danger); }
  .ic { flex: none; display: grid; place-items: center; width: 26px; height: 26px; padding: 0; border: 0; border-radius: 6px; background: transparent; color: var(--muted); cursor: pointer; }
  .ic:hover:not(:disabled) { background: var(--border); color: var(--text); }
  .ic:disabled { opacity: 0.35; cursor: default; }
  .hh { display: flex; align-items: center; gap: 3px; min-height: 32px; padding: 2px 6px 2px 12px; border-top: 1px solid var(--border); background: var(--bg); color: var(--muted); font-size: 12px; }
  .hh > span { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .code { overflow-x: auto; font: 12px/20px var(--mono); }
  .code > div { min-width: max-content; }
  .ln { display: flex; white-space: pre; padding-right: 12px; tab-size: 4; }
  .ln.a { background: var(--add); }
  .ln.d { background: var(--del); }
  .ln.s { background: var(--accent-soft); box-shadow: inset 3px 0 0 var(--accent-fill); }
  .ln mark { color: inherit; border-radius: 3px; background: transparent; }
  .ln.a mark { background: var(--add-w); }
  .ln.d mark { background: var(--del-w); }
  .no { flex: none; min-width: 42px; padding: 0 8px 0 0; border: 0; background: transparent; color: var(--muted); font: inherit; text-align: right; cursor: pointer; user-select: none; -webkit-user-select: none; touch-action: none; }
  .no:hover { color: var(--accent); text-decoration: underline; }
  .sg { flex: none; width: 18px; text-align: center; user-select: none; -webkit-user-select: none; }
  .ln.a .sg { color: var(--ok); }
  .ln.d .sg { color: var(--danger); }
  .bar { display: flex; align-items: center; flex-wrap: wrap; gap: 6px; padding: 6px 8px 6px 12px; border-top: 1px solid var(--border); background: var(--surface-2); font-size: 12.5px; line-height: 1.45; }
  .bar > span { flex: 1; min-width: min(180px, 100%); overflow-wrap: anywhere; }
  .bar.pick { background: var(--accent-soft); }
  .bar.warn { background: var(--warn-bg); }
  .bar.bad { background: var(--danger-bg); color: var(--danger); }
  .mini { flex: none; height: 26px; padding: 0 9px; border: 1px solid var(--border); border-radius: 7px; background: var(--surface); color: var(--text); font: inherit; font-size: 12.5px; cursor: pointer; }
  .mini:hover:not(:disabled) { background: var(--surface-2); }
  .mini:disabled { opacity: 0.5; cursor: default; }
  .mini.pri { background: var(--accent-fill); border-color: transparent; color: #17181c; font-weight: 600; }
  .mini.red { color: var(--danger); }
  .none { margin: 0; padding: 8px 12px; border-top: 1px solid var(--border); color: var(--muted); font-size: 12.5px; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
  @container (max-width: 480px) { .opt { display: none; } .acts { margin-left: 0; } }
  @media (prefers-reduced-motion: reduce) { .caret { transition: none; } }
</style>
