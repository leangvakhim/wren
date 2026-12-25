<script lang="ts">
  import FolderIcon from './FolderIcon.svelte';
  import FolderIconPicker from './FolderIconPicker.svelte';
  import { deleteConversation, history, renameConversation } from './history.svelte';
  import { fmtClock } from './chatView';
  import { PROVIDERS, type ConversationMeta } from './types';

  let {
    activeConvId,
    openConvIds,
    onopen,
    onnew,
    onnewin,
    tasks = {},
    ondelete,
    width = 264,
  }: {
    /** Conversation shown in the active pane. */
    activeConvId: string | null;
    /** Conversations shown in any pane. */
    openConvIds: (string | null)[];
    onopen: (id: string) => void;
    onnew: () => void;
    /** "+" on a folder: a new conversation in that folder (active pane). */
    onnewin?: (cwd: string) => void;
    /** Chats whose task runs (or finished without a pane), by conversation id. */
    tasks?: Record<string, { state: 'running' | 'paused' | 'needs' | 'done' | 'failed'; since: number }>;
    /** Before a chat is deleted: its task has to stop. */
    ondelete?: (id: string) => Promise<void>;
    /** Width in px (dragged by the handle on its edge). */
    width?: number;
  } = $props();

  const FOLD_KEY = 'wren.sidebar.folded.v1';
  let folded = $state<Record<string, boolean>>(JSON.parse(localStorage.getItem(FOLD_KEY) ?? '{}'));
  let renaming = $state<string | null>(null);
  let renameText = $state('');
  let confirmDelete = $state<string | null>(null);
  /** The folder whose icon picker is open. */
  let picking = $state<string | null>(null);
  let query = $state('');

  $effect(() => {
    try {
      localStorage.setItem(FOLD_KEY, JSON.stringify(folded));
    } catch {}
  });

  /** Conversations grouped by project folder, newest folder first (filtered by the search box). */
  const groups = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const map = new Map<string, ConversationMeta[]>();
    for (const m of history.list) {
      if (q && !(m.title || 'Untitled').toLowerCase().includes(q) && !(m.cwd || '').toLowerCase().includes(q)) continue;
      const key = m.cwd || '(no folder)';
      if (!map.has(key)) map.set(key, []);
      map.get(key)!.push(m);
    }
    return [...map.entries()].map(([cwd, items]) => ({
      cwd,
      name: cwd.split(/[\\/]/).filter(Boolean).pop() || cwd,
      items: items.sort((a, b) => b.updatedAt - a.updatedAt),
    }));
  });

  // The running clocks tick only while something runs.
  let now = $state(Date.now());
  const ticking = $derived(Object.values(tasks).some((t) => t.state === 'running'));
  $effect(() => {
    if (!ticking) return;
    now = Date.now();
    const t = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(t);
  });

  function ago(t: number) {
    const s = Math.max(0, (Date.now() - t) / 1000);
    if (s < 60) return 'now';
    if (s < 3600) return `${Math.floor(s / 60)}m`;
    if (s < 86400) return `${Math.floor(s / 3600)}h`;
    if (s < 86400 * 7) return `${Math.floor(s / 86400)}d`;
    return new Date(t).toLocaleDateString();
  }

  async function saveRename(id: string) {
    if (renameText.trim()) await renameConversation(id, renameText).catch(() => {});
    renaming = null;
  }
</script>

<nav class="side" aria-label="Conversations" style:width="{width}px">
  <div class="top">
    <label class="search">
      <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7" /><path d="m20 20-3.5-3.5" /></svg>
      <span class="sr">Search conversations</span>
      <input id="side-q" bind:value={query} placeholder="Search chats" autocomplete="off" spellcheck="false" onkeydown={(e) => e.key === 'Escape' && (query = '')} />
      {#if query}
        <button class="clear" onclick={() => (query = '')} aria-label="Clear the search">
          <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
        </button>
      {:else}
        <kbd>{navigator.userAgent.includes('Mac') ? '⌘K' : 'Ctrl K'}</kbd>
      {/if}
    </label>
    <button class="ib" onclick={onnew} aria-label="New conversation in the active pane" title="New conversation in the active pane">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7" /><path d="M18.4 2.6a2.1 2.1 0 1 1 3 3L12 15l-4 1 1-4z" /></svg>
    </button>
  </div>

  {#if history.list.length === 0}
    <p class="empty">Your conversations will appear here, grouped by folder. They're saved only on this computer.</p>
  {:else if groups.length === 0}
    <p class="empty center">No chats match “{query}”.</p>
  {/if}

  <ul class="folders">
    {#each groups as g (g.cwd)}
      {@const open = !folded[g.cwd] || !!query.trim()}
      <li class="grp">
        <div class="folder">
          <button class="fold" aria-expanded={open} title={g.cwd} onclick={() => (folded[g.cwd] = !folded[g.cwd])}>
            <svg class="caret" class:shut={!open} width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg>
            <span class="sr">{open ? 'Collapse' : 'Expand'}</span>
          </button>
          {#if g.cwd !== '(no folder)'}
            <button class="ficon" aria-label={`Change the icon of ${g.name}`} title="Change icon" aria-expanded={picking === g.cwd} onclick={() => (picking = picking === g.cwd ? null : g.cwd)}>
              <FolderIcon cwd={g.cwd} />
            </button>
          {:else}
            <span class="ficon" aria-hidden="true"><FolderIcon cwd="" /></span>
          {/if}
          <button class="fname" title={g.cwd} onclick={() => (folded[g.cwd] = !folded[g.cwd])} tabindex="-1">
            <span class="fn">{g.name}</span>
            <span class="count">{g.items.length}</span>
          </button>
          {#if onnewin && g.cwd !== '(no folder)'}
            <button class="ib sm add" onclick={() => onnewin(g.cwd)} aria-label={`New conversation in ${g.name}`} title={`New conversation in ${g.name} (active pane)`}>
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>
            </button>
          {/if}
          {#if picking === g.cwd}
            <FolderIconPicker cwd={g.cwd} name={g.name} onclose={() => (picking = null)} />
          {/if}
        </div>
        {#if open}
          <ul class="convs">
            {#each g.items as c (c.id)}
              {@const pane = openConvIds.indexOf(c.id)}
              {@const task = tasks[c.id]}
              <li class="conv" class:active={c.id === activeConvId} class:confirming={confirmDelete === c.id}>
                {#if renaming === c.id}
                  <label class="sr" for={`ren-${c.id}`}>Conversation title</label>
                  <!-- svelte-ignore a11y_autofocus -->
                  <input
                    id={`ren-${c.id}`}
                    class="ren"
                    bind:value={renameText}
                    autofocus
                    onkeydown={(e) => { if (e.key === 'Enter') saveRename(c.id); if (e.key === 'Escape') renaming = null; }}
                    onblur={() => saveRename(c.id)}
                  />
                {:else if confirmDelete === c.id}
                  <span class="confirm">{task && task.state !== 'done' && task.state !== 'failed' ? 'Still running. Stop and delete?' : 'Delete this chat?'}</span>
                  <button class="mini danger" onclick={async () => { await ondelete?.(c.id); await deleteConversation(c.id); confirmDelete = null; }}>Delete</button>
                  <button class="mini" onclick={() => (confirmDelete = null)}>Keep</button>
                {:else}
                  <button class="open" onclick={() => onopen(c.id)} title={`${c.title || 'Untitled'}\n${PROVIDERS[c.provider]?.label ?? c.provider} · ${ago(c.updatedAt)}`}>
                    <span class="dot {c.provider}" aria-hidden="true"></span>
                    <span class="sr">{PROVIDERS[c.provider]?.label ?? c.provider}:</span>
                    <span class="ctitle">{c.title || 'Untitled'}</span>
                    {#if task?.state === 'needs'}
                      <span class="tk need"><i class="pip" aria-hidden="true"></i>Needs you</span>
                    {:else if task?.state === 'running'}
                      <span class="tk"><i class="wspin" aria-hidden="true"></i><span class="sr">Running</span>{fmtClock(now - task.since)}</span>
                    {:else if task?.state === 'paused'}
                      <span class="tk">Paused</span>
                    {:else if task?.state === 'done'}
                      <span class="tk ok"><i class="pip" aria-hidden="true"></i>Done</span>
                    {:else if task?.state === 'failed'}
                      <span class="tk bad"><i class="pip" aria-hidden="true"></i>Stopped</span>
                    {:else if pane >= 0}
                      <span class="inp" title={`Open in pane ${pane + 1}`}>P{pane + 1}</span>
                    {:else}
                      <span class="meta">{ago(c.updatedAt)}</span>
                    {/if}
                  </button>
                  <span class="actions">
                    <button class="icon" aria-label="Rename" title="Rename" onclick={() => { renaming = c.id; renameText = c.title; }}>
                      <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 20h9M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z" /></svg>
                    </button>
                    <button class="icon" aria-label="Delete" title="Delete" onclick={() => (confirmDelete = c.id)}>
                      <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 6h18M8 6V4h8v2M19 6l-1 14H6L5 6" /></svg>
                    </button>
                  </span>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      </li>
    {/each}
  </ul>
</nav>

<style>
  .side {
    flex-shrink: 0;
    border-right: 1px solid var(--border);
    background: var(--bg);
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow-y: auto;
    padding: 10px 6px 14px;
  }
  .top { display: flex; align-items: center; gap: 6px; padding: 0 4px 8px; position: sticky; top: -10px; z-index: 1; background: var(--bg); }
  .search { flex: 1; min-width: 0; display: flex; align-items: center; gap: 7px; height: 32px; padding: 0 6px 0 9px; border-radius: 8px; background: var(--surface-2); color: var(--muted); }
  .search:focus-within { box-shadow: inset 0 0 0 2px var(--accent); }
  .search input { flex: 1; min-width: 0; border: 0; outline: 0; background: transparent; font: inherit; font-size: 13px; color: var(--text); }
  .search kbd { flex: none; font-family: var(--sans); font-size: 11px; padding: 1px 5px; border-radius: 5px; border: 1px solid var(--border); color: var(--muted); }
  .clear { display: grid; place-items: center; width: 20px; height: 20px; border: 0; border-radius: 5px; background: transparent; color: var(--muted); cursor: pointer; padding: 0; }
  .clear:hover { background: var(--border); color: var(--text); }
  .empty { color: var(--muted); font-size: 12px; padding: 4px 8px; margin: 0; line-height: 1.5; }
  .empty.center { text-align: center; padding: 16px 8px; }
  ul { list-style: none; margin: 0; padding: 0; }
  .grp + .grp { margin-top: 6px; }
  .folder { position: relative; display: flex; align-items: center; gap: 0; border-radius: 8px; min-height: 30px; }
  .folder:hover .add, .folder:focus-within .add { opacity: 1; }
  .fold { display: grid; place-items: center; width: 20px; height: 28px; flex: none; border: 0; background: transparent; color: var(--muted); cursor: pointer; padding: 0; border-radius: 6px; }
  .fold:hover { color: var(--text); }
  .caret { transition: transform 0.15s; }
  .caret.shut { transform: rotate(-90deg); }
  .ficon {
    display: grid; place-items: center; width: 26px; height: 26px; flex-shrink: 0;
    border: 0; border-radius: 6px; background: transparent; color: var(--text); cursor: pointer; padding: 0;
  }
  .ficon:hover, .ficon[aria-expanded='true'] { background: var(--surface-2); }
  .fname {
    flex: 1; min-width: 0; display: flex; align-items: center; gap: 6px; border: 0; background: transparent; padding: 0 4px; height: 28px;
    cursor: pointer; font: inherit; font-weight: 600; font-size: 12.5px; color: var(--muted); text-align: left;
  }
  .fname:hover { color: var(--text); }
  .fn { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .count { font-weight: 500; font-size: 11.5px; font-variant-numeric: tabular-nums; }
  .ib.sm { width: 24px; height: 24px; border-radius: 6px; }
  .add { opacity: 0; transition: opacity 0.15s; }
  .convs { margin: 2px 0 0; }
  .conv { position: relative; display: flex; align-items: center; gap: 2px; border-radius: 8px; padding-right: 4px; min-height: 32px; }
  .conv:hover { background: var(--surface-2); }
  .conv.active { background: var(--surface); box-shadow: inset 0 0 0 1px var(--border); }
  .conv.confirming { background: var(--danger-bg); }
  .open {
    flex: 1; min-width: 0; display: flex; align-items: center; gap: 8px; border: 0; background: transparent;
    padding: 0 6px 0 24px; height: 32px; cursor: pointer; text-align: left; font: inherit; color: var(--text);
  }
  .dot { width: 7px; height: 7px; border-radius: 50%; flex: none; background: var(--muted); }
  .dot.claude { background: var(--series-claude); }
  .dot.codex { background: var(--series-codex); }
  .dot.antigravity { background: var(--series-antigravity); }
  .ctitle { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 13px; }
  .conv.active .ctitle { font-weight: 550; }
  .meta { flex: none; font-size: 11.5px; color: var(--muted); font-variant-numeric: tabular-nums; }
  .inp { flex: none; font-size: 10.5px; font-weight: 650; padding: 1px 6px; border-radius: 999px; background: var(--accent-soft); color: var(--accent); }
  .tk { flex: none; display: inline-flex; align-items: center; gap: 5px; font-size: 11.5px; color: var(--muted); font-variant-numeric: tabular-nums; }
  .tk.need { color: var(--warn-text); }
  .tk.ok { color: var(--ok); }
  .tk.bad { color: var(--danger); }
  .pip { width: 7px; height: 7px; border-radius: 50%; background: currentColor; }
  .tk.need .pip { background: var(--status-warning); }
  .wspin { width: 10px; height: 10px; }
  .actions { display: none; gap: 0; }
  .conv:hover .actions, .conv:focus-within .actions { display: flex; }
  .conv:hover .meta, .conv:focus-within .meta, .conv:hover .tk, .conv:focus-within .tk { display: none; }
  .icon { display: grid; place-items: center; width: 24px; height: 24px; border: 0; background: transparent; padding: 0; border-radius: 6px; cursor: pointer; color: var(--muted); }
  .icon:hover { color: var(--text); background: var(--border); }
  .confirm { font-size: 12px; padding: 0 8px 0 24px; flex: 1; color: var(--danger); }
  .mini { font: inherit; font-size: 12px; border: 1px solid var(--border); background: var(--surface); color: var(--text); border-radius: 6px; padding: 2px 8px; cursor: pointer; }
  .mini.danger { color: var(--danger); }
  .ren {
    flex: 1; min-width: 0; font: inherit; font-size: 13px; margin: 3px 0 3px 20px; padding: 4px 8px;
    border: 1px solid var(--accent); border-radius: 6px; background: var(--surface); color: var(--text); outline: none;
  }
  @media (prefers-reduced-motion: reduce) { .caret, .add { transition: none; } }
</style>
