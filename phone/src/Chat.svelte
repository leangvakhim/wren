<script lang="ts">
  import Project from './Project.svelte';
  import { onDestroy, tick } from 'svelte';
  import PeckingWren from '../../src/lib/PeckingWren.svelte';
  import QuestionCard from '../../src/lib/QuestionCard.svelte';
  import { copyMath, copyText, renderMarkdown } from '../../src/lib/markdown';
  import { BIRD_WORDS, cardLabel, fmtDuration, groupTurns, stepLabel, type Item } from '../../src/lib/chatView';
  import { MODES, PROVIDERS } from '../../src/lib/types';
  import type { PhoneMsg, Uploaded } from '../../src/lib/remoteTypes';
  import { link, request, upload } from './link.svelte';
  import PaneSettings from './PaneSettings.svelte';
  import { fmtSize, folderOf } from './util';

  let { slot, onback }: { slot: number; onback: () => void } = $props();

  const PANE_TABS = [
    { key: 'chat', label: 'Chat' },
    { key: 'changes', label: 'Changes' },
    { key: 'files', label: 'Files' },
    { key: 'previews', label: 'Previews' },
  ] as const;
  let tab = $state<'chat' | 'changes' | 'files' | 'previews'>('chat');

  const ps = $derived(link.panes[slot]);
  const meta = $derived(ps?.meta ?? link.app?.panes.find((p) => p.slot === slot));
  const messages = $derived(ps ? ps.ids.map((id) => ps.byId[id]).filter((m): m is PhoneMsg => !!m) : []);
  const items = $derived(groupTurns(messages, !!meta?.busy));
  const label = $derived(meta ? PROVIDERS[meta.provider].label : '');

  let input = $state('');
  let files = $state<{ name: string; size: number; progress: number; done: Uploaded | null; error: string }[]>([]);
  let error = $state('');
  let sending = $state(false);
  let showSettings = $state(false);
  let menu = $state(false);
  let openTurns = $state<Record<number, boolean>>({});

  // "Working… 0:42"
  let now = $state(Date.now());
  const timer = setInterval(() => (now = Date.now()), 1000);
  onDestroy(() => clearInterval(timer));
  const elapsed = $derived.by(() => {
    // While paused: how long the pause has lasted.
    const from = meta?.paused && meta.pausedAt ? meta.pausedAt : meta?.startedAt;
    const s = from ? Math.max(0, Math.floor((now - from) / 1000)) : 0;
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
  });
  const verb = $derived.by(() => {
    if (meta?.paused) return 'Paused';
    if (meta?.waitingFor === 'question') return 'Waiting for your answer';
    if (meta?.waitingFor === 'approval') return 'Waiting for your approval';
    if (meta?.thinking) return 'Thinking';
    const s = meta?.startedAt ? Math.floor((now - meta.startedAt) / 1000) : 0;
    return BIRD_WORDS[Math.floor(s / 3) % BIRD_WORDS.length];
  });

  // Follow new output while you're at the bottom. The whole page scrolls (sticky header and message box).
  let atBottom = true;
  /** You scrolled up: show the ↓ button. */
  let awayFromEnd = $state(false);
  /** Something new came in below while you were scrolled up. */
  let unseen = $state(false);
  /** The ↓ button's smooth scroll is still moving. */
  let jumping = false;
  let jumpTimer: ReturnType<typeof setTimeout> | undefined;
  onDestroy(() => clearTimeout(jumpTimer));
  const page = () => document.scrollingElement ?? document.documentElement;
  const toEnd = () => page().scrollHeight - window.scrollY - window.innerHeight;
  const smooth = () => !window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  function onScroll() {
    const near = toEnd() < 80;
    if (jumping && near) jumping = false;
    if (!jumping) atBottom = near;
    awayFromEnd = toEnd() > 100;
    if (!awayFromEnd) unseen = false;
  }
  $effect(() => {
    void messages.length;
    void messages.at(-1)?.text.length;
    if (atBottom) {
      tick().then(() => window.scrollTo({ top: page().scrollHeight, behavior: jumping && smooth() ? 'smooth' : 'auto' }));
    } else {
      unseen = true;
      tick().then(onScroll);
    }
  });
  /** The ↓ button: go to the end and follow new output again. */
  function jumpToEnd() {
    atBottom = true;
    jumping = true;
    unseen = false;
    clearTimeout(jumpTimer);
    jumpTimer = setTimeout(() => (jumping = false), 1500);
    window.scrollTo({ top: page().scrollHeight, behavior: smooth() ? 'smooth' : 'auto' });
  }

  async function act(r: Parameters<typeof request>[0]) {
    error = '';
    try {
      await request(r);
    } catch (e) {
      error = (e as Error).message;
    }
  }

  async function pickFiles(e: Event) {
    const list = [...((e.target as HTMLInputElement).files ?? [])];
    (e.target as HTMLInputElement).value = '';
    for (const f of list) {
      if (files.length >= 10) break;
      files.push({ name: f.name || 'photo.jpg', size: f.size, progress: 0, done: null, error: '' });
      const item = files[files.length - 1];
      upload(f, (p) => (item.progress = p))
        .then((u) => (item.done = u))
        .catch((err) => (item.error = (err as Error).message));
    }
  }

  const uploading = $derived(files.some((f) => !f.done && !f.error));

  async function send() {
    const text = input.trim();
    const ready = files.filter((f) => f.done).map((f) => f.done!);
    if ((!text && !ready.length) || sending || uploading) return;
    sending = true;
    error = '';
    try {
      await request({ op: 'send', slot, text, files: ready });
      input = '';
      files = [];
      atBottom = true;
    } catch (e) {
      error = (e as Error).message;
    } finally {
      sending = false;
    }
  }

  function onKey(e: KeyboardEvent) {
    // Enter = new line on a phone keyboard; the button sends. Cmd/Ctrl+Enter sends too.
    if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      send();
    }
  }

  function grow(node: HTMLTextAreaElement) {
    const fit = () => {
      node.style.height = 'auto';
      node.style.height = `${Math.min(node.scrollHeight, 180)}px`;
    };
    node.addEventListener('input', fit);
    $effect(() => {
      void input;
      tick().then(fit);
    });
    return { destroy: () => node.removeEventListener('input', fit) };
  }

  /** The copy button under an answer copies its Markdown text. */
  let copiedAnswer = $state<number | null>(null);
  async function copyAnswer(m: PhoneMsg) {
    if (!(await copyText(m.text.trim()))) return;
    copiedAnswer = m.id;
    setTimeout(() => {
      if (copiedAnswer === m.id) copiedAnswer = null;
    }, 1500);
  }
  /** Copy under your own messages. */
  async function copyMine(m: PhoneMsg) {
    if (!(await copyText(m.text))) return;
    copiedAnswer = m.id;
    setTimeout(() => {
      if (copiedAnswer === m.id) copiedAnswer = null;
    }, 1500);
  }

  // ---- Edit one of your messages (the computer stops the task, removes what came after, and sends it again) ----
  let editingId = $state<number | null>(null);
  let editText = $state('');
  let keepFiles = $state(true);
  let editConfirm = $state(false);
  let editing = $state(false);

  function startEdit(m: PhoneMsg) {
    editingId = m.id;
    editText = m.text;
    keepFiles = true;
    editConfirm = false;
  }

  const laterTurns = (id: number) => {
    const k = messages.findIndex((x) => x.id === id);
    return k < 0 ? 0 : messages.slice(k + 1).filter((x) => x.role === 'user').length;
  };

  async function sendEdit(m: PhoneMsg) {
    const text = editText.trim();
    if ((!text && !(keepFiles && m.files?.length)) || editing) return;
    if (!editConfirm && laterTurns(m.id) > 0) {
      editConfirm = true;
      return;
    }
    editing = true;
    error = '';
    try {
      await request({ op: 'edit', slot, msg: m.id, text, keepFiles });
      editingId = null;
      atBottom = true;
    } catch (e) {
      error = (e as Error).message;
    } finally {
      editing = false;
    }
  }

  /** While the pane works, its last answer may still be streaming. */
  const lastMsg = $derived(messages[messages.length - 1]);

  // Links in answers open in a new tab; copy buttons copy.
  async function onClick(e: MouseEvent) {
    const t = e.target as HTMLElement;
    const mcopy = t.closest<HTMLButtonElement>('button.mathcopy');
    if (mcopy) return void copyMath(mcopy);
    const btn = t.closest<HTMLButtonElement>('button.copybtn');
    if (btn) {
      const pre = btn.parentElement?.querySelector('pre');
      if (pre && (await copyText(pre.innerText.replace(/\n$/, '')))) {
        btn.textContent = '✓ Copied';
        setTimeout(() => (btn.innerHTML = '⧉'), 1500);
      }
      return;
    }
    const a = t.closest('a');
    if (!a) return;
    e.preventDefault();
    const href = a.getAttribute('href') ?? '';
    if (/^https?:\/\//i.test(href)) window.open(href, '_blank', 'noopener,noreferrer');
  }

  const others = $derived((link.app?.accounts ?? []).filter((a) => meta && a.provider === meta.provider && a.id !== meta.accountId && a.usable));
  let switchTo = $state('');
</script>

{#if !meta}
  <div class="center"><p class="muted">Loading…</p></div>
{:else}
  <header class="top chat">
    <button class="ghost icon" onclick={onback} aria-label="Back">
      <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m15 18-6-6 6-6" /></svg>
    </button>
    <div class="who">
      <b title={meta.title || 'New conversation'}>{meta.title || 'New conversation'}</b>
      <small>{label}{meta.modelLabel ? ` · ${meta.modelLabel}` : ''} · {folderOf(meta.cwd) || 'no folder'}</small>
    </div>
    {#if meta.busy}
      <button class="ghost icon ctl" class:on={meta.paused} onclick={() => act({ op: 'pause', slot, paused: !meta?.paused })} aria-pressed={!!meta.paused} aria-label={meta.paused ? 'Resume' : 'Pause'} title={meta.paused ? 'Resume' : 'Pause'}>
        {#if meta.paused}
          <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M7 4.5v15a1 1 0 0 0 1.5.86l12.5-7.5a1 1 0 0 0 0-1.72L8.5 3.64A1 1 0 0 0 7 4.5Z" /></svg>
        {:else}
          <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><rect x="6" y="4" width="4" height="16" rx="1.2" /><rect x="14" y="4" width="4" height="16" rx="1.2" /></svg>
        {/if}
      </button>
      <button class="ghost icon ctl" onclick={() => act({ op: 'stop', slot })} aria-label="Stop" title="Stop">
        <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><rect x="4" y="4" width="16" height="16" rx="2.5" /></svg>
      </button>
    {/if}
    <button class="ghost icon" onclick={() => (menu = !menu)} aria-label="More" aria-expanded={menu}>
      <svg width="20" height="20" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="2" /><circle cx="12" cy="12" r="2" /><circle cx="19" cy="12" r="2" /></svg>
    </button>
  </header>
  {#if menu}
    <div class="menu" role="menu">
      <button role="menuitem" onclick={() => { menu = false; showSettings = true; }}>AI, account, model, permission, folder…</button>
      <button role="menuitem" disabled={meta.busy} onclick={() => { menu = false; act({ op: 'new_chat', slot }); }}>New chat in this pane</button>
      {#if (link.app?.panes.length ?? 0) > 1}
        <button role="menuitem" class="danger" onclick={() => { menu = false; act({ op: 'close', slot }); }}>{meta.busy ? 'Stop & close pane' : 'Close pane'}</button>
      {/if}
    </div>
  {/if}

  <button class="chips" onclick={() => (showSettings = true)}>
    <span class="chip" style={`--c: var(--series-${meta.provider})`}>{meta.accountName || 'No account'}</span>
    <span class="chip" class:danger={meta.permission === 'full'}>{({ manual: 'Manual', auto: 'Auto', plan: 'Plan', full: 'Full access' })[meta.permission]}</span>
    {#if meta.skillNames?.length}{#each meta.skillNames as n (n)}<span class="chip">{n}</span>{/each}{:else if meta.mode}<span class="chip">{MODES[meta.mode].label}</span>{/if}
    <span class="chip muted">Change…</span>
  </button>

  <div class="tabs ptabs" role="tablist" aria-label="Pane views">
    {#each PANE_TABS as t (t.key)}
      <button role="tab" aria-selected={tab === t.key} class:on={tab === t.key} onclick={() => (tab = t.key)}>{t.label}</button>
    {/each}
  </div>

  {#if tab !== 'chat'}
    <Project {slot} bind:tab {label} />
  {:else}
  {#if meta.problem}<p class="banner">{meta.problem}</p>{/if}
  {#if meta.waitingLimit}
    <div class="banner">
      Usage limit reached. Wren continues by itself {meta.waitingLimit.known ? `at ${new Date(meta.waitingLimit.until).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' })}` : 'later'}.
      <div class="btns">
        <button class="ghost" onclick={() => act({ op: 'limit', slot, action: 'continue' })}>Continue now</button>
        <button class="ghost" onclick={() => act({ op: 'limit', slot, action: 'cancel' })}>Cancel</button>
      </div>
    </div>
  {/if}
  {#if meta.limitHit}
    <div class="banner">
      This account hit its usage limit.
      {#if others.length}
        <div class="btns">
          <select bind:value={switchTo} aria-label="Switch to account">
            <option value="" disabled>Pick an account…</option>
            {#each others as a (a.id)}<option value={a.id}>{a.name}</option>{/each}
          </select>
          <button class="primary" disabled={!switchTo} onclick={() => act({ op: 'limit', slot, action: 'switch', accountId: switchTo })}>Switch and continue</button>
        </div>
      {/if}
      <div class="btns"><button class="ghost" onclick={() => act({ op: 'limit', slot, action: 'dismiss' })}>Dismiss</button></div>
    </div>
  {/if}

  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="messages" onclick={onClick}>
    {#if !messages.length}
      <p class="muted center-text">Ask {label} anything about {folderOf(meta.cwd) || 'your project'}.</p>
    {/if}
    {#each items as it (it.kind === 'group' ? `g${it.key}` : it.m.id)}
      {@render row(it)}
    {/each}
  </div>

  {#if error}<p class="err pad" role="alert">{error}</p>{/if}

  <footer class="composer">
    {#if awayFromEnd}
      <button class="jumpend" onclick={jumpToEnd} aria-label={meta.busy || unseen ? 'Scroll to the end, new output below' : 'Scroll to the end'}>
        <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 5v14M19 12l-7 7-7-7" /></svg>
        {#if meta.busy || unseen}<span class="jumpdot" class:live={meta.busy}></span>{/if}
      </button>
    {/if}
    {#if files.length}
      <div class="atts">
        {#each files as f, i (i)}
          <span class="fchip" class:bad={!!f.error} title={f.error || f.name}>
            <span class="fname">{f.name}</span>
            <small>{f.error ? 'failed' : f.done ? fmtSize(f.size) : `${Math.round(f.progress * 100)}%`}</small>
            <button class="x" aria-label={`Remove ${f.name}`} onclick={() => files.splice(i, 1)}>×</button>
          </span>
        {/each}
      </div>
    {/if}
    {#if meta.queued}
      <p class="queued"><b>Queued</b> <span class="ellipsis">{meta.queued}</span> <small>sent when the task finishes</small></p>
    {/if}
    <div class="inrow">
      <label class="attach" aria-label="Attach photos or files">
        <input type="file" multiple onchange={pickFiles} />
        <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>
      </label>
      <textarea
        rows="1"
        bind:value={input}
        use:grow
        onkeydown={onKey}
        placeholder={meta.paused ? 'Paused · messages wait until the task finishes' : meta.busy ? 'Working…' : `Message ${label}`}
        disabled={meta.busy && !meta.paused}
        aria-label="Message"
      ></textarea>
      <button class="send" aria-label="Send" disabled={(meta.busy && !meta.paused) || sending || uploading || (!input.trim() && !files.some((f) => f.done))} onclick={send}>
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 19V5M6 11l6-6 6 6" /></svg>
      </button>
    </div>
  </footer>
  {/if}

  {#if showSettings}
    <PaneSettings {slot} {meta} onclose={() => (showSettings = false)} />
  {/if}
{/if}

{#snippet row(it: Item<PhoneMsg>)}
  {#if it.kind === 'group'}
    {@const open = openTurns[it.key] ?? it.live}
    <div class="steps" class:live={it.live}>
      <button class="shead" aria-expanded={open} onclick={() => (openTurns[it.key] = !open)}>
        {#if it.live}
          <PeckingWren size={18} hole="var(--bg)" still={!!meta?.paused} />
          <span>{verb}</span><span class="muted">{elapsed}</span>
        {:else}
          <span>{it.durationMs !== undefined ? `Worked for ${fmtDuration(it.durationMs)}` : `${it.steps.length} step${it.steps.length === 1 ? '' : 's'}`}</span>
        {/if}
        <span class="chev" class:open>›</span>
      </button>
      {#if open && it.steps.length}
        <div class="slist">
          {#each it.steps as m (m.id)}
            {#if m.role === 'tool'}
              {@const sl = stepLabel(m)}
              <details class="srow" class:bad={m.isError}>
                <summary><b>{sl.label}</b> <span class="muted">{sl.subject}</span>{#if m.result === undefined && it.live}<span class="muted"> · running</span>{:else if m.isError}<span class="bad"> · failed</span>{/if}</summary>
                {#if m.detail}<pre>{m.detail}</pre>{/if}
                {#if m.result !== undefined}<pre class="out">{m.result || '(no output)'}</pre>{/if}
              </details>
            {:else if m.role === 'approval' || m.role === 'question'}
              {@const cl = cardLabel(m)}
              <details class="srow" class:bad={cl.bad}>
                <summary><b>{cl.label}</b> <span class="muted">{cl.subject}</span></summary>
                {#if m.role === 'approval'}{@render approval(m)}{:else}{@render question(m)}{/if}
              </details>
            {:else if m.role === 'info'}
              <p class="snote">{m.text}</p>
            {:else}
              <div class="snote md">{@html renderMarkdown(m.text)}</div>
            {/if}
          {/each}
        </div>
      {/if}
    </div>
  {:else}
    {@const m = it.m}
    {#if m.role === 'user' && editingId === m.id}
      {@const later = laterTurns(m.id)}
      <div class="editbox">
        <textarea rows="3" bind:value={editText} use:grow aria-label="Edit your message"></textarea>
        {#if m.files?.length}
          <label class="keep"><input type="checkbox" bind:checked={keepFiles} /> Keep {m.files.length === 1 ? 'the attached file' : `the ${m.files.length} attached files`}</label>
        {/if}
        {#if editConfirm}
          <p class="editwarn">This removes {later === 1 ? 'your later message and its answer' : `your ${later} later messages and their answers`}. Files the AI changed stay as they are.</p>
        {/if}
        {#if meta?.busy}<p class="edithint">Sending stops the current task.</p>{/if}
        <div class="editbar">
          <button class="ghost" onclick={() => (editingId = null)}>Cancel</button>
          <button class="primary" disabled={editing || (!editText.trim() && !(keepFiles && m.files?.length))} onclick={() => sendEdit(m)}>{editConfirm ? 'Remove and send' : 'Send'}</button>
        </div>
      </div>
    {:else if m.role === 'user'}
      {#if m.files?.length}
        <div class="ufiles">{#each m.files as f, i (i)}<span class="fchip sent">{f.kind === 'image' ? '🖼 ' : ''}{f.name}</span>{/each}</div>
      {/if}
      {#if m.text}<div class="msg user">{m.text}</div>{/if}
      <div class="uactions">
        {#if m.edited}<small>Edited</small>{/if}
        {#if m.text}<button class="anscopy" onclick={() => copyMine(m)} aria-label="Copy message">{copiedAnswer === m.id ? '✓ Copied' : '⧉ Copy'}</button>{/if}
        {#if m.editable}<button class="anscopy" onclick={() => startEdit(m)} aria-label="Edit message">✎ Edit</button>{/if}
      </div>
    {:else if m.role === 'assistant'}
      <div class="msg assistant md">{@html renderMarkdown(m.text)}</div>
      {#if m.text.trim() && !(meta?.busy && m === lastMsg)}
        <button class="anscopy" onclick={() => copyAnswer(m)} aria-label="Copy response">{copiedAnswer === m.id ? '✓ Copied' : '⧉ Copy'}</button>
      {/if}
    {:else if m.role === 'error'}
      <div class="msg error" role="alert">{m.text}</div>
    {:else if m.role === 'approval'}
      {@render approval(m)}
    {:else if m.role === 'question'}
      {@render question(m)}
    {:else if m.role === 'visual'}
      <div class="msg info">Made a page: <b>{m.text}</b> (open it on the computer)</div>
    {:else if m.role === 'divider'}
      <div class="divider"><span>{m.text}</span></div>
    {:else if m.role === 'notice'}
      <div class="msg notice">{m.text}</div>
    {:else if m.role !== 'tool'}
      <div class="msg info">{m.text}</div>
    {/if}
  {/if}
{/snippet}

{#snippet approval(m: PhoneMsg)}
  <div class="card approval" class:waiting={m.approvalState === 'waiting' || m.approvalState === 'refused'}>
    <p class="ahead">
      {#if m.approvalState === 'refused' || m.approvalState === 'retried' || m.approvalState === 'kept'}<b>{m.tool}</b> refused an action that needs your permission
      {:else if m.tool === 'ExitPlanMode'}<b>Plan ready</b>: {m.text}
      {:else}<b>{m.tool}</b> wants to:{/if}
    </p>
    {#if m.tool !== 'ExitPlanMode'}<pre>{m.text}</pre>{/if}
    {#if m.detail}
      {#if m.tool === 'ExitPlanMode'}<div class="md plan">{@html renderMarkdown(m.detail)}</div>{:else}<p class="muted small">{m.detail}</p>{/if}
    {/if}
    {#if m.approvalState === 'waiting'}
      <div class="btns">
        <button class="primary" onclick={() => act({ op: 'approve', slot, msg: m.id, decision: 'allow' })}>{m.tool === 'ExitPlanMode' ? 'Start' : 'Allow'}</button>
        {#if m.allowSession && m.tool !== 'ExitPlanMode'}
          <button class="ghost" onclick={() => act({ op: 'approve', slot, msg: m.id, decision: 'allow_session' })}>Allow for this chat</button>
        {/if}
        <button class="ghost" onclick={() => act({ op: 'approve', slot, msg: m.id, decision: 'deny' })}>{m.tool === 'ExitPlanMode' ? 'Keep planning' : 'Deny'}</button>
      </div>
    {:else if m.approvalState === 'refused'}
      <div class="btns">
        <button class="primary" disabled={meta?.busy} onclick={() => act({ op: 'approve', slot, msg: m.id, decision: 'retry' })}>Allow &amp; retry</button>
        <button class="ghost" onclick={() => act({ op: 'approve', slot, msg: m.id, decision: 'keep' })}>Keep refused</button>
      </div>
    {:else}
      <p class="muted small">
        {#if m.approvalState === 'allowed'}✓ Allowed{:else if m.approvalState === 'allowed_session'}✓ Allowed for this chat{:else if m.approvalState === 'auto_allowed'}✓ Allowed by {m.autoBy ?? 'the new permission'}{:else if m.approvalState === 'denied'}✗ Denied{:else if m.approvalState === 'retried'}↻ Retried with Auto{:else if m.approvalState === 'kept'}✗ Kept refused{:else}No longer waiting{/if}
      </p>
    {/if}
  </div>
{/snippet}

{#snippet question(m: PhoneMsg)}
  <QuestionCard
    who={m.tool ?? label}
    questions={m.questions ?? []}
    status={m.questionState ?? 'expired'}
    answers={m.answers}
    onsubmit={(a) => act({ op: 'answer', slot, msg: m.id, answers: a })}
  />
{/snippet}

<svelte:window onscroll={onScroll} onresize={onScroll} />
