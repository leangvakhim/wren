<script lang="ts">
  import { tick } from 'svelte';
  import AiGlyph from './AiGlyph.svelte';
  import Popover from './Popover.svelte';
  import { accounts, accountsFor, isUsable, STATUS_LABEL } from './accounts.svelte';
  import { filesChanged } from './changes';
  import { github } from './github.svelte';
  import { levelOf, planLimits, usedNow } from './planLimits.svelte';
  import { PERMISSIONS, PROVIDERS, type Account, type PaneConfig, type Permission, type Provider } from './types';

  /**
   * The top of a pane: one "who" chip (AI, account, GitHub), the permission
   * badge, the conversation title, and Browser / New / ⋯ / ×. It shrinks step
   * by step with the pane's width class `w` (l, m, s, xs) and never wraps.
   */
  let {
    config = $bindable(),
    installed,
    w,
    busy,
    paused,
    title,
    canRename,
    hasChat,
    browserOpen,
    closable,
    changeCount = 0,
    untracked = false,
    freshCount = 0,
    onfresh,
    onchanges,
    onprovider,
    onaccount,
    ongithub,
    onpermission,
    onbrowser,
    onaibrowser,
    onnew,
    onclose,
    onrename,
    onrefreshlimits,
    onreveal,
    oncopychat,
    onopenaccounts,
  }: {
    config: PaneConfig;
    installed: Partial<Record<Provider, string | null>>;
    w: 'l' | 'm' | 's' | 'xs';
    busy: boolean;
    paused: boolean;
    title: string;
    canRename: boolean;
    hasChat: boolean;
    browserOpen: boolean;
    closable: boolean;
    /** Answers in this chat that changed code. */
    changeCount?: number;
    /** Wren couldn't track the last answer. */
    untracked?: boolean;
    /** Changed files you haven't seen yet: the badge. */
    freshCount?: number;
    /** Goes to the block with those files. */
    onfresh: () => void;
    /** Shows the code changes in the side panel. */
    onchanges: () => void;
    onprovider: () => void;
    onaccount: () => void;
    ongithub: () => void;
    onpermission: () => void;
    /** Opens or closes the browser panel. */
    onbrowser: () => void;
    /** "Let the AI use a browser" switched. */
    onaibrowser: () => void;
    onnew: () => void;
    onclose: () => void;
    onrename: (title: string) => void;
    onrefreshlimits: () => void;
    onreveal: () => void;
    oncopychat: () => void;
    onopenaccounts: (tab?: Provider | 'github') => void;
  } = $props();

  let whoOpen = $state(false);
  let permOpen = $state(false);
  let browserMenu = $state(false);
  let moreOpen = $state(false);
  let whoBtn = $state<HTMLElement>();
  let permBtn = $state<HTMLElement>();
  let browserBtn = $state<HTMLElement>();
  let moreBtn = $state<HTMLElement>();

  const MAC = navigator.userAgent.includes('Mac');
  const WIN = navigator.userAgent.includes('Windows');
  const finder = MAC ? 'Finder' : WIN ? 'Explorer' : 'the file manager';

  const providerLabel = $derived(PROVIDERS[config.provider].label);
  const list = $derived(accountsFor(config.provider));
  const account = $derived(list.find((a) => a.id === config.accountId));
  const perm = $derived(PERMISSIONS.find((p) => p.value === config.permission) ?? PERMISSIONS[0]);
  const agy = $derived(config.provider === 'antigravity');
  const narrow = $derived(w === 'xs');

  const PERM_ICON: Record<Permission, string> = {
    manual: '<path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/><path d="m9 12 2 2 4-4"/>',
    auto: '<path d="M13 2 3 14h9l-1 8 10-12h-9z"/>',
    plan: '<rect x="8" y="2" width="8" height="4" rx="1"/><path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/><path d="M9 12h6M9 16h4"/>',
    full: '<path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/><path d="M12 8v4M12 16h.01"/>',
  };

  function accountsText(p: Provider) {
    if (installed[p] === null) return 'Not installed';
    const n = accountsFor(p).length;
    return n ? `${n} account${n === 1 ? '' : 's'}` : 'No account yet';
  }

  function accountLine(a: Account) {
    if (a.provider === 'antigravity' && !a.is_default && accounts.activeAgy !== a.id) return 'Not the active Antigravity account';
    if (a.status === 'pending' || a.status === 'signed_out') return `${STATUS_LABEL[a.status]} · sign in from Accounts`;
    return a.email || (a.is_default ? "This computer's login" : STATUS_LABEL[a.status]);
  }

  /** The session (5 hour) meter of an account, when Wren knows it. */
  function session(a: Account) {
    const win = planLimits.byAccount[a.id]?.windows.find((x) => x.key === 'five_hour');
    if (!win) return null;
    const pct = Math.round(usedNow(win));
    return { pct, level: levelOf(pct) };
  }

  function setProvider(p: Provider) {
    if (p === config.provider) return void (whoOpen = false);
    config.provider = p;
    onprovider();
  }
  function setAccount(id: string) {
    whoOpen = false;
    if (id === config.accountId) return;
    config.accountId = id;
    onaccount();
  }
  function setGithub(id: string) {
    whoOpen = false;
    if (id === (config.githubAccountId ?? '')) return;
    config.githubAccountId = id;
    ongithub();
  }
  function setPermission(p: Permission) {
    permOpen = false;
    if (p === config.permission) return;
    config.permission = p;
    onpermission();
  }
  function toggleAiBrowser() {
    config.aiBrowser = !config.aiBrowser;
    onaibrowser();
  }
  function openAccounts(tab: Provider | 'github') {
    whoOpen = false;
    onopenaccounts(tab);
  }

  // ---- renaming the conversation in place ----
  let renaming = $state(false);
  let renameText = $state('');
  let renameEl = $state<HTMLInputElement>();
  const renameId = `rename-${Math.random().toString(36).slice(2, 9)}`;
  async function startRename() {
    moreOpen = false;
    renameText = title;
    renaming = true;
    await tick();
    renameEl?.focus();
    renameEl?.select();
  }
  function finishRename(save: boolean) {
    if (!renaming) return;
    renaming = false;
    const t = renameText.replace(/\s+/g, ' ').trim();
    if (save && t && t !== title) onrename(t.slice(0, 120));
  }
  function more(fn: () => void) {
    moreOpen = false;
    fn();
  }
</script>

<header class="ph" class:renaming>
  <button
    class="who"
    bind:this={whoBtn}
    aria-haspopup="dialog"
    aria-expanded={whoOpen}
    title={`${providerLabel} · ${account?.name ?? 'no account'}${config.githubAccountId ? ' · GitHub set' : ''}. Click to change the AI, account or GitHub account.`}
    onclick={() => (whoOpen = !whoOpen)}
  >
    <AiGlyph provider={config.provider} github={!!config.githubAccountId} live={busy && !paused} />
    <span class="who-t">
      <span class="who-ai">{providerLabel}</span><span class="who-sep" aria-hidden="true">·</span><span class="who-acc">{account?.name ?? 'No account'}</span>
    </span>
    <svg class="cv" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg>
  </button>

  <button
    class="perm {config.permission}"
    bind:this={permBtn}
    aria-haspopup="menu"
    aria-expanded={permOpen}
    aria-label={`Permission: ${perm.label}`}
    title={`${perm.label}: ${perm.hint}${busy ? ' You can change it while it works.' : ''}`}
    onclick={() => (permOpen = !permOpen)}
  >
    <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html PERM_ICON[config.permission]}</svg>
    <span class="perm-l">{perm.label}</span>
  </button>

  {#if renaming}
    <label class="sr" for={renameId}>Conversation title</label>
    <input
      id={renameId}
      class="ren"
      bind:this={renameEl}
      bind:value={renameText}
      maxlength="120"
      onkeydown={(e) => { if (e.key === 'Enter') finishRename(true); if (e.key === 'Escape') { e.stopPropagation(); finishRename(false); } }}
      onblur={() => finishRename(true)}
    />
  {:else}
    <span class="ptitle" class:none={!title} title={title || undefined}>{title || 'New conversation'}</span>
  {/if}

  <span class="ph-r">
    {#if freshCount}
      <button class="fresh" onclick={onfresh} aria-label={`${filesChanged(freshCount)}. Show the code changes`} title={`${filesChanged(freshCount)}: show the code changes`}>
        <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8zM9 10h6M12 13V7M9 17h6" /></svg>
        <span>{freshCount}<span class="fresh-l">{filesChanged(freshCount).slice(String(freshCount).length)}</span></span>
      </button>
    {/if}
    {#if !narrow}
      <button
        class="ib"
        class:on={browserOpen}
        bind:this={browserBtn}
        aria-haspopup="menu"
        aria-expanded={browserMenu}
        aria-label="Browser"
        title="Browser: the panel next to this chat, and whether the AI may use a browser"
        onclick={() => (browserMenu = !browserMenu)}
      >
        <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9" /><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18" /></svg>
        {#if config.aiBrowser && !agy}<span class="bdot" aria-hidden="true"></span>{/if}
      </button>
      <button class="ib" onclick={onnew} aria-label="New conversation" title="New conversation (or type \new)">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7" /><path d="M18.4 2.6a2.1 2.1 0 1 1 3 3L12 15l-4 1 1-4z" /></svg>
      </button>
    {/if}
    <button class="ib" bind:this={moreBtn} aria-haspopup="menu" aria-expanded={moreOpen} aria-label="More" title="More" onclick={() => (moreOpen = !moreOpen)}>
      <svg width="17" height="17" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="1.6" /><circle cx="12" cy="12" r="1.6" /><circle cx="19" cy="12" r="1.6" /></svg>
    </button>
    {#if closable}
      <button class="ib" onclick={onclose} aria-label="Close this pane" title={busy ? 'Close this pane (the task keeps running)' : 'Close this pane (the conversation stays in the sidebar)'}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
      </button>
    {/if}
  </span>
</header>

{#snippet check()}
  <svg class="pm-ck" width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m5 12 5 5L20 7" /></svg>
{/snippet}

{#snippet browserRows()}
  <div class="pm-row">
    <span class="pm-tile"><svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9" /><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18" /></svg></span>
    <span class="pm-t"><span>Browser panel</span><small class="wrap">Web pages and your designs next to this chat</small></span>
    <button class="pm-btn" onclick={() => { browserMenu = false; moreOpen = false; onbrowser(); }}>{browserOpen ? 'Close' : 'Open'}</button>
  </div>
  <button class="pm-item" role="menuitem" onclick={() => { browserMenu = false; moreOpen = false; onchanges(); }}>
    <span class="pm-tile"><svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8zM9 10h6M12 13V7M9 17h6" /></svg></span>
    <span class="pm-t"><span>Code changes</span><small class="wrap">{untracked ? 'The last answer was not tracked: see the note under it' : changeCount ? 'Every line this chat changed, with undo' : 'Nothing changed in this chat yet'}</small></span>
  </button>
  <div class="pm-row" class:off={agy}>
    <span class="pm-tile"><svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m4 4 7 17 2.5-7.5L21 11z" /></svg></span>
    <span class="pm-t">
      <span>Let {providerLabel} use a browser</span>
      <small class="wrap">
        {#if agy}
          Not available for Antigravity: it can only add tools to its settings for every project, which Wren doesn't change.
        {:else}
          It opens, clicks and screenshots pages in its own Chrome window (a fresh profile, not your logins){config.permission === 'manual' ? ' and asks first' : ''}. Needs Node.js.
        {/if}
      </small>
    </span>
    <button class="pm-switch" role="switch" aria-checked={!!config.aiBrowser && !agy} aria-label={`Let ${providerLabel} use a browser`} disabled={agy} onclick={toggleAiBrowser}></button>
  </div>
{/snippet}

<Popover bind:open={whoOpen} anchor={whoBtn} width={340} label="AI, account and GitHub" role="dialog">
  {#if busy}
    <p class="pm-lock">
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="11" width="16" height="10" rx="2" /><path d="M8 11V7a4 4 0 0 1 8 0v4" /></svg>
      <span>Locked while {providerLabel} works. Stop or wait for the task to finish to switch.</span>
    </p>
  {/if}
  <div class="pm-sec">AI</div>
  {#each Object.keys(PROVIDERS) as k (k)}
    {@const p = k as Provider}
    <button class="pm-item" role="menuitemradio" aria-checked={config.provider === p} disabled={busy} onclick={() => setProvider(p)}>
      <AiGlyph provider={p} size={22} />
      <span class="pm-t"><span>{PROVIDERS[p].label}</span><small>{accountsText(p)}</small></span>
      {@render check()}
    </button>
  {/each}
  <div class="pm-sec">Account <span>· {providerLabel}</span></div>
  {#each list as a (a.id)}
    {@const s = session(a)}
    {@const ok = isUsable(a)}
    <button class="pm-item" role="menuitemradio" aria-checked={config.accountId === a.id} disabled={busy || (!ok && config.accountId !== a.id)} onclick={() => setAccount(a.id)} title={a.email ?? a.name}>
      <span class="pm-av">{a.name.slice(0, 1).toUpperCase()}</span>
      <span class="pm-t"><span>{a.name}</span><small>{accountLine(a)}</small></span>
      {#if s && ok}
        <span class="pm-side" class:warn={s.level !== 'ok'} title={`Current session: ${s.pct}% used`}>
          <span class="pm-mm" style:--c={`var(--series-${a.provider})`}><i class={s.level} style:width="{Math.min(100, s.pct)}%"></i></span>{s.pct}%
        </span>
      {/if}
      {@render check()}
    </button>
  {:else}
    <p class="pm-foot">There's no {providerLabel} account in Wren yet.</p>
  {/each}
  <button class="pm-item" role="menuitem" onclick={() => openAccounts(config.provider)}>
    <span class="pm-av"><svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg></span>
    <span class="pm-t"><span>Add or manage accounts…</span></span>
  </button>
  <div class="pm-sec">GitHub <span>· for git push and pull in this pane</span></div>
  <button class="pm-item" role="menuitemradio" aria-checked={!config.githubAccountId} disabled={busy} onclick={() => setGithub('')}>
    <span class="pm-av">–</span>
    <span class="pm-t"><span>None</span><small>Your computer's normal git setup</small></span>
    {@render check()}
  </button>
  {#each github.list as g (g.id)}
    <button class="pm-item" role="menuitemradio" aria-checked={config.githubAccountId === g.id} disabled={busy} onclick={() => setGithub(g.id)}>
      <span class="pm-av"><svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 19c-4.3 1.4-4.3-2.5-6-3m12 5v-3.5c0-1 .1-1.4-.5-2 2.8-.3 5.5-1.4 5.5-6a4.6 4.6 0 0 0-1.3-3.2 4.2 4.2 0 0 0-.1-3.2s-1.1-.3-3.5 1.3a12.3 12.3 0 0 0-6.2 0C6.5 2.8 5.4 3.1 5.4 3.1a4.2 4.2 0 0 0-.1 3.2A4.6 4.6 0 0 0 4 9.5c0 4.6 2.7 5.7 5.5 6-.6.6-.6 1.2-.5 2V21" /></svg></span>
      <span class="pm-t"><span>{g.name}</span><small>{g.login ? `@${g.login}` : STATUS_LABEL[g.status]}</small></span>
      {@render check()}
    </button>
  {/each}
  {#if !github.list.length}
    <button class="pm-item" role="menuitem" onclick={() => openAccounts('github')}>
      <span class="pm-av"><svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg></span>
      <span class="pm-t"><span>Add a GitHub account…</span></span>
    </button>
  {/if}
  <p class="pm-foot">Switching keeps the conversation.</p>
</Popover>

<Popover bind:open={permOpen} anchor={permBtn} width={320} label="Permission">
  <div class="pm-sec">Permission</div>
  {#each PERMISSIONS as p (p.value)}
    <button class="pm-item" role="menuitemradio" aria-checked={config.permission === p.value} onclick={() => setPermission(p.value)}>
      <span class="pm-tile" class:accent={p.value === 'auto'} class:danger={p.value === 'full'}>
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html PERM_ICON[p.value]}</svg>
      </span>
      <span class="pm-t"><span>{p.label}</span><small class="wrap">{p.hint}</small></span>
      {@render check()}
    </button>
  {/each}
  <p class="pm-foot">You can change this while it works. The conversation continues.</p>
</Popover>

<Popover bind:open={browserMenu} anchor={browserBtn} width={330} label="Browser">
  {@render browserRows()}
</Popover>

<Popover bind:open={moreOpen} anchor={moreBtn} width={270} label="More">
  {#if narrow}
    {@render browserRows()}
    <button class="pm-item" role="menuitem" onclick={() => more(onnew)}>
      <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7" /><path d="M18.4 2.6a2.1 2.1 0 1 1 3 3L12 15l-4 1 1-4z" /></svg>
      <span class="pm-t"><span>New conversation</span></span><span class="pm-kbd">\new</span>
    </button>
    <div class="pm-hr"></div>
  {/if}
  <button class="pm-item" role="menuitem" disabled={!canRename} onclick={startRename}>
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M17 3a2.8 2.8 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5z" /></svg>
    <span class="pm-t"><span>Rename conversation</span></span>
  </button>
  {#if !agy}
    <button class="pm-item" role="menuitem" disabled={!account} onclick={() => more(onrefreshlimits)}>
      <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 12a9 9 0 1 1-2.6-6.4L21 8" /><path d="M21 3v5h-5" /></svg>
      <span class="pm-t"><span>Refresh plan limits</span></span>
    </button>
  {/if}
  <button class="pm-item" role="menuitem" disabled={!config.cwd} onclick={() => more(onreveal)}>
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.7-.9l-.8-1.2A2 2 0 0 0 7.9 3H4a2 2 0 0 0-2 2v13c0 1.1.9 2 2 2z" /></svg>
    <span class="pm-t"><span>Show folder in {finder}</span></span>
  </button>
  <button class="pm-item" role="menuitem" disabled={!hasChat} onclick={() => more(oncopychat)}>
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="9" width="12" height="12" rx="2" /><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" /></svg>
    <span class="pm-t"><span>Copy conversation as Markdown</span></span>
  </button>
</Popover>

<style>
  .ph { flex: none; height: 46px; display: flex; align-items: center; gap: 6px; padding: 0 6px 0 8px; border-bottom: 1px solid var(--border); min-width: 0; }
  .who {
    display: inline-flex; align-items: center; gap: 8px; height: 32px; padding: 0 6px; min-width: 0; border: 0; border-radius: 9px;
    background: transparent; color: var(--text); font: inherit; font-size: 13px; cursor: pointer; transition: background 0.15s; flex: 0 1 auto;
  }
  .who:hover, .who[aria-expanded='true'] { background: var(--surface-2); }
  .who-t { display: inline-flex; align-items: baseline; gap: 5px; min-width: 0; white-space: nowrap; }
  .who-ai { font-weight: 600; }
  .who-sep { color: var(--muted); }
  .who-acc { color: var(--muted); overflow: hidden; text-overflow: ellipsis; }
  .cv { color: var(--muted); flex: none; }
  .perm {
    display: inline-flex; align-items: center; gap: 5px; height: 24px; padding: 0 9px 0 7px; border-radius: 999px; border: 1px solid var(--border);
    background: var(--surface); color: var(--muted); font: inherit; font-size: 12px; font-weight: 600; flex: none; cursor: pointer; transition: background 0.15s;
  }
  .perm:hover, .perm[aria-expanded='true'] { background: var(--surface-2); }
  .perm.auto { color: var(--accent); background: var(--accent-soft); border-color: transparent; }
  .perm.full { color: var(--danger); background: var(--danger-bg); border-color: transparent; }
  .ptitle { flex: 1; min-width: 0; padding: 0 6px; color: var(--muted); font-size: 12.5px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .ptitle.none { opacity: 0.7; }
  .ren { flex: 1; min-width: 80px; height: 28px; padding: 0 8px; border: 1px solid var(--accent); border-radius: 7px; background: var(--bg); color: var(--text); font: inherit; font-size: 13px; outline: none; }
  .ph-r { display: flex; align-items: center; gap: 1px; margin-left: auto; flex: none; }
  .fresh { display: inline-flex; align-items: center; gap: 5px; height: 24px; margin-right: 4px; padding: 0 9px 0 7px; border: 0; border-radius: 999px; background: var(--accent-soft); color: var(--accent); font: inherit; font-size: 12px; font-weight: 600; white-space: nowrap; cursor: pointer; }
  .fresh:hover { background: var(--surface-2); }
  .fresh:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
  .bdot { position: absolute; top: 5px; right: 5px; width: 6px; height: 6px; border-radius: 50%; background: var(--accent-fill); }

  /* step by step, never wrapping: title, then the permission word, then the AI name */
  :global(.pane:not([data-w='l'])) .ptitle { visibility: hidden; padding: 0; }
  :global(.pane[data-w='s']) .perm-l, :global(.pane[data-w='xs']) .perm-l { display: none; }
  :global(.pane[data-w='s']) .perm, :global(.pane[data-w='xs']) .perm { padding: 0; width: 26px; justify-content: center; }
  :global(.pane[data-w='xs']) .who-ai, :global(.pane[data-w='xs']) .who-sep { display: none; }
  :global(.pane[data-w='s']) .fresh-l, :global(.pane[data-w='xs']) .fresh-l { display: none; }
  @media (prefers-reduced-motion: reduce) { .who, .perm { transition: none; } }
</style>
