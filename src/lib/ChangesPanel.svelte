<script lang="ts">
  import { tick } from 'svelte';
  import ChangeBlock from './ChangeBlock.svelte';
  import type { LineRef } from './changes';
  import type { ChangedFile, ChangeHunk, Msg } from './types';

  /** The side panel's Changes tab: every code change of the chat, answer by answer. */
  let {
    answers,
    untracked = false,
    locked,
    onundo,
    onask,
  }: {
    /** The messages with changes, and what you had asked. */
    answers: { m: Msg; asked: string }[];
    /** Wren couldn't track the last answer (the chat says why). */
    untracked?: boolean;
    locked: boolean;
    onundo: (m: Msg, picks: { file: ChangedFile; hunks: ChangeHunk[] }[], undo: boolean) => Promise<string>;
    onask: (m: Msg, ref: LineRef) => void;
  } = $props();

  let last = $state(false);
  let at = $state(-1);
  let box = $state<HTMLElement>();
  let blocks = $state<Record<number, ChangeBlock | undefined>>({});
  const shown = $derived(last ? answers.slice(-1) : answers);
  const stops = $derived(shown.flatMap((x) => x.m.changes!.files.flatMap((f) => f.hunks.map((_, i) => ({ id: x.m.id, path: f.path, key: `${f.path}#${i}` })))));
  const pos = $derived(Math.min(at, stops.length - 1));

  async function go(by: number) {
    at = Math.max(0, Math.min(stops.length - 1, pos + by));
    const s = stops[at];
    if (!s) return;
    blocks[s.id]?.reveal(s.path);
    await tick();
    const el = box?.querySelector<HTMLElement>(`[data-answer="${s.id}"] [data-hunk="${CSS.escape(s.key)}"]`);
    if (!el || !box) return;
    const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
    box.scrollTo({ top: box.scrollTop + el.getBoundingClientRect().top - box.getBoundingClientRect().top - 60, behavior: still ? 'auto' : 'smooth' });
    if (!still) el.animate([{ boxShadow: 'inset 0 0 0 2px var(--accent-fill)' }, { boxShadow: 'inset 0 0 0 2px transparent' }], { duration: 1200, easing: 'ease-out' });
  }
</script>

<div class="cp" role="tabpanel" aria-label="Changes">
  {#if untracked}<p class="empty warn" role="status">Code changes of the last answer were not tracked. The note under it in the chat says why.</p>{/if}
  {#if !answers.length}
    {#if !untracked}<p class="empty">No code changes in this chat yet. When the AI changes a file, the lines appear here.</p>{/if}
  {:else}
    <div class="bar">
      <div class="w-seg" role="group" aria-label="Which changes">
        <button aria-pressed={!last} onclick={() => { last = false; at = -1; }}>Whole chat</button>
        <button aria-pressed={last} onclick={() => { last = true; at = -1; }}>Last answer</button>
      </div>
      <span class="nav">
        <button class="w-icon sm" disabled={pos <= 0} onclick={() => go(-1)} aria-label="Previous change" title="Previous change"><svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 15 6-6 6 6" /></svg></button>
        <span aria-live="polite">{pos < 0 ? `${stops.length} change${stops.length === 1 ? '' : 's'}` : `${pos + 1} of ${stops.length}`}</span>
        <button class="w-icon sm" disabled={pos >= stops.length - 1} onclick={() => go(1)} aria-label="Next change" title="Next change"><svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg></button>
      </span>
    </div>
    <div class="list" bind:this={box}>
      {#each shown as x (x.m.id)}
        <div data-answer={x.m.id}>
          <div class="asked" title={x.asked}>{x.asked}</div>
          <ChangeBlock bind:this={blocks[x.m.id]} changes={x.m.changes!} {locked} allOpen onundo={(p, u) => onundo(x.m, p, u)} onask={(r) => onask(x.m, r)} />
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .cp { position: absolute; inset: 0; display: flex; flex-direction: column; min-width: 0; background: var(--surface); }
  .empty { margin: auto; padding: 20px; max-width: 36ch; text-align: center; color: var(--muted); font-size: 13px; line-height: 1.5; }
  .empty.warn { margin: 12px auto; padding: 10px 14px; border-radius: 8px; background: var(--warn-bg); color: var(--text); }
  .bar { flex: none; display: flex; align-items: center; justify-content: space-between; gap: 6px; flex-wrap: wrap; padding: 6px 8px; border-bottom: 1px solid var(--border); }
  .nav { display: flex; align-items: center; gap: 4px; font-size: 12.5px; color: var(--muted); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .nav button:disabled { opacity: 0.35; cursor: default; }
  .list { position: relative; flex: 1; min-height: 0; overflow-y: auto; padding: 10px; display: flex; flex-direction: column; gap: 12px; }
  .asked { margin: 0 2px 5px; font-size: 12px; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
