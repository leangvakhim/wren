<script lang="ts">
  import AiGlyph from './AiGlyph.svelte';
  import Popover from './Popover.svelte';
  import { fmtClock } from './chatView';
  import type { PaneWork } from './types';

  /** Top bar: the tasks that go on after their pane was closed, with Reopen, Stop and Allow / Deny. */
  export interface Task extends PaneWork {
    slot: number;
    folder: string;
  }
  let {
    tasks,
    onopen,
    onstop,
    ondismiss,
    onanswer,
  }: {
    tasks: Task[];
    onopen: (slot: number) => void;
    onstop: (slot: number) => void;
    ondismiss: (slot: number) => void;
    onanswer: (slot: number, id: number, allow: boolean) => void;
  } = $props();

  let open = $state(false);
  let btn = $state<HTMLElement>();
  let now = $state(Date.now());

  const live = (t: Task) => t.busy || t.waiting;
  const needs = $derived(tasks.filter((t) => t.needs).length);
  const running = $derived(tasks.filter(live).length);
  $effect(() => {
    if (!open || !running) return;
    now = Date.now();
    const t = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(t);
  });
  $effect(() => {
    if (!tasks.length) open = false;
  });

  function line(t: Task): string {
    if (t.needs === 'approval') return t.ask ? 'Needs your approval' : 'Has a plan ready';
    if (t.needs === 'question') return 'Asked you a question';
    if (t.needs === 'limit') return 'Hit its usage limit';
    if (t.waiting) return 'Waits for the usage reset';
    if (t.paused) return 'Paused';
    if (t.busy) return `${t.now} · ${fmtClock(now - t.since)}`;
    return t.failed ? 'Stopped with an error' : 'Finished';
  }
</script>

<button class="run" class:need={needs > 0} class:done={!needs && !running} bind:this={btn} aria-haspopup="dialog" aria-expanded={open} onclick={() => (open = !open)} title="Tasks that run without a pane">
  {#if needs}<i class="pip" aria-hidden="true"></i>{needs} need{needs === 1 ? 's' : ''} you
  {:else if running}<i class="wspin" aria-hidden="true"></i>{running} running
  {:else}<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6 9 17l-5-5" /></svg>{tasks.length} done{/if}
</button>

<Popover bind:open anchor={btn} width={390} label="Background tasks" role="dialog">
  <div class="pm-sec">Background tasks</div>
  {#each tasks as t (t.slot)}
    <div class="task">
      <AiGlyph provider={t.provider} size={20} live={t.busy && !t.paused && !t.needs} />
      <div class="t">
        <b title={t.title}>{t.title}</b>
        <small title={line(t)}>{t.folder ? `${t.folder} · ` : ''}{line(t)}</small>
      </div>
      <button class="pm-btn" onclick={() => { open = false; onopen(t.slot); }}>{live(t) ? 'Reopen' : 'Open'}</button>
      {#if live(t)}
        <button class="pm-btn red" onclick={() => onstop(t.slot)}>Stop</button>
      {:else}
        <button class="pm-btn" onclick={() => ondismiss(t.slot)} title="Remove from this list (the chat stays in the sidebar)">Clear</button>
      {/if}
      {#if t.ask}
        <div class="ask">
          <code>{t.ask.title}</code>
          <button class="pm-btn pri" onclick={() => onanswer(t.slot, t.ask!.id, true)}>Allow</button>
          <button class="pm-btn" onclick={() => onanswer(t.slot, t.ask!.id, false)}>Deny</button>
        </div>
      {/if}
    </div>
  {/each}
  <p class="pm-foot">Tasks run while Wren is open. Wren asks before it quits with tasks still running.</p>
</Popover>

<style>
  .run { display: inline-flex; align-items: center; gap: 7px; height: 28px; padding: 0 10px; margin-left: 4px; flex: none; border: 1px solid var(--border); border-radius: 8px; background: var(--surface); color: var(--text); font: inherit; font-size: 12.5px; font-weight: 550; white-space: nowrap; cursor: pointer; }
  .run:hover { background: var(--surface-2); }
  .run.need { background: var(--warn-bg); border-color: transparent; color: var(--warn-text); }
  .run.done { color: var(--ok); }
  .pip { width: 8px; height: 8px; border-radius: 50%; background: var(--status-warning); }
  .task { display: flex; align-items: center; flex-wrap: wrap; gap: 6px 10px; padding: 8px; }
  .task + .task { border-top: 1px solid var(--border); }
  .t { flex: 1; min-width: 120px; line-height: 1.35; }
  .t b, .t small { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .t b { font-size: 13px; font-weight: 600; }
  .t small { font-size: 12px; color: var(--muted); font-variant-numeric: tabular-nums; }
  .red { color: var(--danger); }
  .pri { background: var(--accent-fill); border-color: transparent; color: #17181c; font-weight: 600; }
  .pri:hover { background: color-mix(in srgb, var(--accent-fill) 88%, #000) !important; }
  .ask { width: 100%; display: flex; align-items: center; gap: 6px; padding: 8px; border: 1px solid var(--accent-fill); border-radius: 9px; background: var(--surface-2); }
  .ask code { flex: 1; min-width: 0; max-height: 80px; overflow: auto; font-size: 12px; overflow-wrap: anywhere; }
</style>
