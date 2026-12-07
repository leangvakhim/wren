<script lang="ts">
  import type { PreviewItem, PreviewPage, ProjectChanges, ProjectFile, ProjectListing } from '../../src/lib/remoteTypes';
  import { request } from './link.svelte';
  import { ago, fmtSize } from './util';

  let { slot, tab = $bindable(), label }: { slot: number; tab: 'chat' | 'changes' | 'files' | 'previews'; label: string } = $props();

  let loading = $state(false);
  let error = $state('');

  // ---- Changes ----
  let changes = $state<ProjectChanges | null>(null);
  let diffOf = $state<string | null>(null);
  let diffText = $state('');

  // ---- Files ----
  let dir = $state('');
  let listing = $state<ProjectListing | null>(null);
  let file = $state<ProjectFile | null>(null);
  let copied = $state(false);

  // ---- Previews ----
  let previews = $state<PreviewItem[] | null>(null);
  let page = $state<PreviewPage | null>(null);
  let frame: HTMLIFrameElement | undefined = $state();

  async function load<T>(r: Parameters<typeof request>[0], set: (v: T) => void) {
    loading = true;
    error = '';
    try {
      set(await request<T>(r, 90_000));
    } catch (e) {
      error = (e as Error).message;
    } finally {
      loading = false;
    }
  }

  function refresh() {
    if (tab === 'changes') {
      if (diffOf) openDiff(diffOf);
      else load<ProjectChanges>({ op: 'changes', slot }, (v) => (changes = v));
    } else if (tab === 'files') {
      if (file) openFile(file.path);
      else load<ProjectListing>({ op: 'files', slot, path: dir }, (v) => ((listing = v), (dir = v.path)));
    } else if (!page) {
      load<PreviewItem[]>({ op: 'previews', slot }, (v) => (previews = v));
    }
  }

  // Load when the tab opens (each tab keeps what it showed).
  $effect(() => {
    void tab;
    if ((tab === 'changes' && !changes) || (tab === 'files' && !listing) || (tab === 'previews' && !previews)) refresh();
  });

  function openDiff(path: string) {
    diffOf = path;
    load<string>({ op: 'diff', slot, path }, (v) => (diffText = v));
  }

  function openDir(path: string) {
    file = null;
    load<ProjectListing>({ op: 'files', slot, path }, (v) => ((listing = v), (dir = v.path)));
  }

  function openFile(path: string) {
    load<ProjectFile>({ op: 'file', slot, path }, (v) => (file = v));
  }

  function openPreview(it: PreviewItem) {
    load<PreviewPage>({ op: 'preview', slot, path: it.path }, (v) => (page = v));
  }

  /** The sealed frame asks for the page once it has loaded. */
  function onFrameMessage(e: MessageEvent) {
    if (!frame || e.source !== frame.contentWindow || !page) return;
    if ((e.data as { ready?: boolean })?.ready) frame.contentWindow?.postMessage({ kind: page.kind, name: page.name, text: page.text }, '*');
  }

  const crumbs = $derived(dir ? dir.split('/') : []);
  const STATUS: Record<string, string> = { modified: 'M', added: 'A', deleted: 'D', renamed: 'R', untracked: 'New' };

  type DiffLine = { cls: string; text: string };
  const diffLines = $derived<DiffLine[]>(
    diffText
      .split('\n')
      .filter((l) => !/^(diff --git|index |similarity index|rename from|rename to|new file mode|deleted file mode|--- |\+\+\+ )/.test(l))
      .map((l) => ({ cls: l.startsWith('@@') ? 'hunk' : l.startsWith('+') ? 'add' : l.startsWith('-') ? 'del' : l.startsWith('\\') ? 'meta' : '', text: l })),
  );

  async function copyFile() {
    if (!file?.text) return;
    try {
      await navigator.clipboard.writeText(file.text);
      copied = true;
      setTimeout(() => (copied = false), 2000);
    } catch {}
  }
</script>

<svelte:window onmessage={onFrameMessage} />

<div class="proj">
  {#if tab === 'changes'}
    {#if diffOf}
      <div class="bar">
        <button class="ghost" onclick={() => ((diffOf = null), (diffText = ''))}>‹ Changes</button>
        <span class="ellipsis path">{diffOf}</span>
      </div>
      {#if loading}<p class="muted pad">Loading…</p>
      {:else if diffText.trim()}
        <pre class="diff">{#each diffLines as l}<span class={l.cls}>{l.text || ' '}</span>{/each}</pre>
      {:else if !error}<p class="muted pad">No differences.</p>{/if}
    {:else}
      <div class="bar">
        <b>Changes</b>
        <button class="ghost" disabled={loading} onclick={refresh}>{loading ? 'Loading…' : 'Refresh'}</button>
      </div>
      {#if changes?.git}
        {#if !changes.files.length}
          <p class="muted pad">No changes since the last commit.</p>
        {:else}
          <p class="muted small pad">Since the last commit · {changes.files.length} file{changes.files.length > 1 ? 's' : ''}</p>
          <ul class="rows">
            {#each changes.files as c (c.path)}
              <li>
                <button class="row" onclick={() => openDiff(c.path)}>
                  <span class="st {c.status}">{STATUS[c.status]}</span>
                  <span class="ellipsis grow">{c.path}</span>
                  {#if c.added !== null}<small class="add">+{c.added}</small>{/if}
                  {#if c.removed !== null}<small class="del">−{c.removed}</small>{/if}
                </button>
              </li>
            {/each}
          </ul>
          {#if changes.truncated}<p class="muted small pad">Only the first 500 files are listed.</p>{/if}
        {/if}
      {:else if changes}
        <p class="muted small pad">This folder isn't a git project, so Wren can't compare it with an earlier version. These are the files {label} edited in this chat:</p>
        {#if !changes.edits?.length}
          <p class="muted pad">No edits in this chat yet.</p>
        {:else}
          <ul class="rows">
            {#each changes.edits as e (e.path)}
              <li class="edit">
                <details>
                  <summary><span class="ellipsis">{e.path}</span><small class="muted">{e.results.length} edit{e.results.length === 1 ? '' : 's'}</small></summary>
                  {#each e.results as r}<pre class="out">{r}</pre>{/each}
                  {#if e.inside}<button class="ghost" onclick={() => { tab = 'files'; openFile(e.path); }}>Open the file</button>{/if}
                </details>
              </li>
            {/each}
          </ul>
        {/if}
      {/if}
    {/if}
  {:else if tab === 'files'}
    {#if file}
      <div class="bar">
        <button class="ghost" onclick={() => (file = null)}>‹ {crumbs.at(-1) ?? 'Files'}</button>
        <span class="ellipsis path">{file.name}</span>
        {#if file.text !== null}<button class="ghost" onclick={copyFile}>{copied ? '✓ Copied' : 'Copy'}</button>{/if}
      </div>
      <p class="muted small pad">{fmtSize(file.size)} · changed {ago(file.mtime)}</p>
      {#if file.kind === 'text' && file.text !== null}
        <pre class="code">{#each file.text.split('\n') as line, i}<span class="ln" data-n={i + 1}>{line || ' '}</span>{/each}</pre>
      {:else if file.kind === 'image' && file.data}
        <img class="pic" src={file.data} alt={file.name} />
      {:else if file.kind === 'too_big'}
        <p class="muted pad">This file is too large to show on the phone (text up to 1 MB, pictures up to 2 MB).</p>
      {:else}
        <p class="muted pad">This file isn't text or a picture, so it can't be shown here.</p>
      {/if}
    {:else}
      <div class="bar">
        <nav class="crumbs ellipsis" aria-label="Folder">
          <button class="linklike" onclick={() => openDir('')}>Project</button>
          {#each crumbs as c, i}<span>/</span><button class="linklike" onclick={() => openDir(crumbs.slice(0, i + 1).join('/'))}>{c}</button>{/each}
        </nav>
        <button class="ghost" disabled={loading} onclick={refresh}>{loading ? '…' : 'Refresh'}</button>
      </div>
      {#if listing}
        <ul class="rows">
          {#if dir}
            <li><button class="row" onclick={() => openDir(crumbs.slice(0, -1).join('/'))}><span class="ic" aria-hidden="true">↰</span><span class="grow">Up</span></button></li>
          {/if}
          {#each listing.entries as e (e.name)}
            <li>
              <button class="row" onclick={() => (e.dir ? openDir(dir ? `${dir}/${e.name}` : e.name) : openFile(dir ? `${dir}/${e.name}` : e.name))}>
                <span class="ic" aria-hidden="true">{e.dir ? '📁' : '📄'}</span>
                <span class="ellipsis grow">{e.name}</span>
                {#if !e.dir}<small class="muted">{fmtSize(e.size)}</small>{/if}
              </button>
            </li>
          {:else}
            <li class="muted pad">This folder is empty.</li>
          {/each}
        </ul>
        {#if listing.truncated}<p class="muted small pad">Only the first 2,000 entries are listed.</p>{/if}
        <p class="muted small pad">Read-only. Hidden files (like .env and .git) and key files aren't shown.</p>
      {/if}
    {/if}
  {:else}
    {#if page}
      <div class="bar">
        <button class="ghost" onclick={() => (page = null)}>‹ Previews</button>
        <span class="ellipsis path">{page.name}</span>
      </div>
      <!-- Sealed: no access to this page, its storage or the network (see public/preview.html). -->
      <iframe bind:this={frame} class="view" title={`Preview of ${page.name}`} src="./preview.html" sandbox="allow-scripts"></iframe>
    {:else}
      <div class="bar">
        <b>Visuals and designs</b>
        <button class="ghost" disabled={loading} onclick={refresh}>{loading ? 'Loading…' : 'Refresh'}</button>
      </div>
      {#if previews && !previews.length}
        <p class="muted pad">Nothing yet. Pages the AI makes in Visualize mode (visuals/) and Design mode (designs/) show up here.</p>
      {:else if previews}
        <ul class="rows">
          {#each previews as it (it.path)}
            <li>
              <button class="row" onclick={() => openPreview(it)}>
                <span class="st {it.kind}">{it.kind === 'design' ? 'Design' : 'Visual'}</span>
                <span class="ellipsis grow">{it.name}</span>
                <small class="muted">{ago(it.mtime)}</small>
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    {/if}
  {/if}
  {#if error}<p class="err pad" role="alert">{error}</p>{/if}
</div>

<style>
  .proj { padding-bottom: 24px; }
  .bar { display: flex; align-items: center; gap: 8px; padding: 8px 12px; border-bottom: 1px solid var(--border); position: sticky; top: 61px; background: var(--bg); z-index: 3; }
  .bar b { flex: 1; }
  .bar .path { flex: 1; font-size: 13px; color: var(--muted); }
  .rows { list-style: none; margin: 0; padding: 0; }
  .row { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 48px; padding: 8px 16px; border: 0; border-bottom: 1px solid var(--border); background: none; text-align: left; font-size: 15px; }
  .grow { flex: 1; min-width: 0; }
  .ic { width: 22px; text-align: center; }
  .st { font-size: 11px; font-weight: 700; border-radius: 6px; padding: 2px 6px; min-width: 22px; text-align: center; border: 1px solid var(--border); color: var(--muted); }
  .st.modified, .st.renamed { color: var(--accent); border-color: var(--accent); }
  .st.added, .st.untracked { color: var(--ok); border-color: var(--ok); }
  .st.deleted { color: var(--danger); border-color: var(--danger); }
  .st.design { color: var(--accent); border-color: var(--accent); }
  small.add { color: var(--ok); font-variant-numeric: tabular-nums; }
  small.del { color: var(--danger); font-variant-numeric: tabular-nums; }
  .edit details { border-bottom: 1px solid var(--border); padding: 10px 16px; }
  .edit summary { display: flex; gap: 8px; align-items: center; justify-content: space-between; font-size: 15px; }
  pre { margin: 0; font: 12px/1.55 ui-monospace, SFMono-Regular, Menlo, monospace; overflow-x: auto; }
  .out { background: var(--surface); border: 1px solid var(--border); border-radius: 10px; padding: 8px 10px; margin: 8px 0; white-space: pre-wrap; max-height: 320px; overflow: auto; }
  .diff, .code { padding: 8px 0; }
  .diff span { display: block; padding: 0 12px; white-space: pre; }
  .diff .add { background: color-mix(in srgb, var(--ok) 16%, transparent); }
  .diff .del { background: color-mix(in srgb, var(--danger) 16%, transparent); }
  .diff .hunk { color: var(--muted); background: var(--surface); margin-top: 6px; }
  .diff .meta { color: var(--muted); }
  .code .ln { display: block; white-space: pre; padding-right: 12px; }
  .code .ln::before { content: attr(data-n); display: inline-block; width: 3.5em; padding-right: 10px; margin-right: 8px; text-align: right; color: var(--muted); border-right: 1px solid var(--border); user-select: none; }
  .pic { display: block; max-width: calc(100% - 32px); margin: 8px 16px; border-radius: 8px; border: 1px solid var(--border); }
  .crumbs { flex: 1; display: flex; gap: 4px; align-items: center; font-size: 14px; }
  .crumbs span { color: var(--muted); }
  .view { display: block; width: 100%; height: calc(100dvh - 180px); border: 0; background: #fff; }
</style>
