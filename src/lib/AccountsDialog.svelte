<script lang="ts">
  import { outsideClose } from './outsideClose';
  import { invoke } from '@tauri-apps/api/core';
  import LoginSheet from './LoginSheet.svelte';
  import { levelOf, planLimits, refreshLimits, resetsLine, sourceText, usedNow, type Level } from './planLimits.svelte';
  import { accounts, accountsFor, checkAccount, loadAccounts } from './accounts.svelte';
  import { checkGithub, github, installHint, loadGithub } from './github.svelte';
  import { copyText } from './markdown';
  import { PROVIDERS, type Account, type AccountLimits, type GithubAccount, type LimitWindow, type Provider } from './types';

  type Tab = Provider | 'github';

  let {
    open = $bindable(false),
    tab = $bindable<Tab>('claude'),
    installed,
  }: { open: boolean; tab?: Tab; installed: Partial<Record<Provider, string | null>> } = $props();

  let dlg: HTMLDialogElement | undefined = $state();
  let signingIn = $state<Account | GithubAccount | null>(null);
  const gh = installHint();
  /** Antigravity: its own /usage screen in the terminal sheet. */
  let agyUsage = $state<Account | null>(null);
  let now = $state(Date.now());
  let renaming = $state<string | null>(null);
  let renameText = $state('');
  let busyId = $state<string | null>(null);
  let error = $state<string | null>(null);
  /** Account whose ⋯ menu is open. */
  let menu = $state<string | null>(null);
  /** Account asking "Remove …?". */
  let removing = $state<string | null>(null);
  /** The "+ Add account" panel and its name. */
  let adding = $state(false);
  let addName = $state('');
  /** The ⓘ explanation. */
  let info = $state(false);
  let copied = $state(false);

  $effect(() => {
    if (!dlg) return;
    if (open && !dlg.open) {
      dlg.showModal();
      refreshSignedIn();
    }
    if (!open && dlg.open) dlg.close();
  });

  // keep "resets in …" current while open
  $effect(() => {
    if (!open) return;
    const t = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(t);
  });

  // Switching tabs closes whatever was open on the old one.
  $effect(() => {
    void tab;
    menu = removing = renaming = null;
    adding = info = false;
    addName = '';
    error = null;
  });

  /** Numbers older than 2 minutes are read again from each CLI. */
  function refreshSignedIn() {
    for (const a of accounts.list) {
      if (a.provider === 'antigravity' || installed[a.provider] === null) continue;
      if (a.status === 'signed_in' || (a.is_default && a.status === 'unknown')) refreshLimits(a.id, a.provider, 120_000);
    }
  }

  /** Usage window → "Open /usage": agy's own quota screen. */
  export function showAgyUsage() {
    tab = 'antigravity';
    openAgyUsage();
  }

  function openAgyUsage() {
    agyUsage = accounts.list.find((x) => x.id === accounts.activeAgy) ?? accounts.list.find((x) => x.id === 'default-agy') ?? null;
  }

  // ---- AI accounts ----

  async function add(p: Provider) {
    error = null;
    try {
      const a = await invoke<Account>('add_account', { provider: p, name: addName });
      addName = '';
      adding = false;
      await loadAccounts();
      signingIn = a; // start sign-in right away; Cancel keeps it for later
    } catch (e) {
      error = String(e);
    }
  }

  /** Adds the CLI's login that already exists on this computer (no new sign-in). */
  async function addExisting(p: Provider) {
    error = null;
    try {
      const a = await invoke<Account>('add_account', { provider: p, name: addName.trim() || 'This computer', existing: true });
      addName = '';
      adding = false;
      await loadAccounts();
      if (p !== 'antigravity' && installed[p]) await check(a);
    } catch (e) {
      error = String(e);
    }
  }

  async function check(a: Account) {
    busyId = a.id;
    error = null;
    try {
      await checkAccount(a.id);
    } catch (e) {
      error = String(e);
    }
    busyId = null;
  }

  async function remove(a: Account) {
    busyId = a.id;
    error = null;
    try {
      await invoke('remove_account', { id: a.id });
      await loadAccounts();
      removing = null;
    } catch (e) {
      error = String(e);
    }
    busyId = null;
  }

  // ---- GitHub (through gh) ----

  async function addGithub(existing: boolean) {
    error = null;
    try {
      const name = existing ? addName.trim() || 'This computer' : addName;
      const a = await invoke<GithubAccount>('add_github', { name, existing });
      addName = '';
      adding = false;
      await loadGithub();
      if (existing) await checkGh(a);
      else signingIn = a; // start sign-in right away; Cancel keeps it for later
    } catch (e) {
      error = String(e);
    }
  }

  async function checkGh(a: GithubAccount) {
    busyId = a.id;
    error = null;
    try {
      await checkGithub(a.id);
    } catch (e) {
      error = String(e);
    }
    busyId = null;
  }

  async function removeGh(a: GithubAccount) {
    busyId = a.id;
    error = null;
    try {
      await invoke('remove_github', { id: a.id });
      await loadGithub();
      removing = null;
    } catch (e) {
      error = String(e);
    }
    busyId = null;
  }

  async function saveRename(a: Account | GithubAccount) {
    error = null;
    if (!renameText.trim()) return void (renaming = null);
    try {
      const isAI = 'provider' in a;
      await invoke(isAI ? 'rename_account' : 'rename_github', { id: a.id, name: renameText });
      renaming = null;
      await (isAI ? loadAccounts() : loadGithub());
    } catch (e) {
      error = String(e);
    }
  }

  // ---- what each tab and row shows ----

  const TABS: Tab[] = ['claude', 'codex', 'antigravity', 'github'];
  const TAB_INFO: Record<Tab, { label: string; color: string; line: string; info: string[]; install: string | null; url?: string; vendor: string }> = {
    claude: {
      label: 'Claude Code',
      color: 'var(--series-claude)',
      vendor: 'Anthropic',
      line: "Each account signs in on Anthropic's own page.",
      info: [
        "Add as many Claude Code accounts as you like. Each one has its own private folder and signs in on Anthropic's own page.",
        "Wren never sees your password or tokens. Pick the account for a conversation in the pane's header.",
      ],
      install: 'curl -fsSL https://claude.ai/install.sh | bash',
    },
    codex: {
      label: 'Codex',
      color: 'var(--series-codex)',
      vendor: 'OpenAI',
      line: "Each account signs in on OpenAI's own page.",
      info: [
        "Add as many Codex accounts as you like. Each one has its own private folder and signs in on OpenAI's own page (or with a one-time code).",
        "Wren never sees your password or tokens. Pick the account for a conversation in the pane's header.",
      ],
      install: 'npm install -g @openai/codex',
    },
    antigravity: {
      label: 'Antigravity',
      color: 'var(--series-antigravity)',
      vendor: 'Google',
      line: 'One Google account is active at a time.',
      info: [
        "Antigravity keeps one Google account signed in per computer. Wren can save several, but only one is active; switching signs out and opens Google's own sign-in.",
        "Its 5-hour and weekly quota is only shown in agy's own /usage screen. Wren's own daily count is in the Usage window.",
      ],
      install: 'curl -fsSL https://antigravity.google/cli/install.sh | bash',
    },
    github: {
      label: 'GitHub',
      color: 'var(--text)',
      vendor: 'GitHub',
      line: 'Used by gh and git push in the panes you choose.',
      info: [
        "Pick a GitHub account per pane (menu in the pane's header). The AI's gh commands and git push / pull in that pane then use it.",
        "Sign-in happens on github.com through the GitHub CLI. Wren never sees your token, and your git settings on this computer aren't changed.",
      ],
      install: gh.command,
      url: gh.url,
    },
  };

  const isInstalled = (t: Tab) => (t === 'github' ? github.gh !== null : installed[t] !== null);
  const listFor = (t: Tab): (Account | GithubAccount)[] => (t === 'github' ? github.list : accountsFor(t));
  const needsSignIn = (a: Account | GithubAccount) => a.status === 'pending' || a.status === 'signed_out';
  const RANK: Record<Level, number> = { ok: 0, warn: 1, critical: 2 };

  /** Has the account's plan limits to show (signed in, or this computer's login not checked yet). */
  const showsLimits = (a: Account) =>
    a.provider !== 'antigravity' && (a.status === 'signed_in' || (a.is_default && a.status === 'unknown'));

  function worstLevel(lim: AccountLimits | undefined): Level {
    let worst: Level = 'ok';
    for (const w of lim?.windows ?? []) {
      const l = levelOf(usedNow(w, now));
      if (RANK[l] > RANK[worst]) worst = l;
    }
    return worst;
  }

  /** The dot next to a tab: something to sign in (warn) or a limit near / almost out. */
  function attention(t: Tab): Level {
    let worst: Level = 'ok';
    for (const a of listFor(t)) {
      if (t !== 'antigravity' && needsSignIn(a)) worst = RANK[worst] < 1 ? 'warn' : worst;
      if ('provider' in a && showsLimits(a)) {
        const l = worstLevel(planLimits.byAccount[a.id]);
        if (RANK[l] > RANK[worst]) worst = l;
      }
    }
    return worst;
  }

  const initials = (name: string) =>
    name
      .split(/\s+/)
      .filter(Boolean)
      .map((w) => [...w][0])
      .join('')
      .slice(0, 2)
      .toUpperCase() || '?';
  const cap = (s: string) => s[0].toUpperCase() + s.slice(1);

  type View = { badge: 'ok' | 'warn' | ''; line: string; need: boolean; primary: 'signin' | 'switch' | null; active: boolean };

  function viewOf(a: Account | GithubAccount): View {
    if (busyId === a.id && !removing) return { badge: '', line: 'Checking…', need: false, primary: null, active: false };
    if (!('provider' in a)) {
      if (a.status === 'signed_in') return { badge: 'ok', line: a.login ? `@${a.login}` : 'Signed in', need: false, primary: null, active: false };
      if (a.status === 'unknown') return { badge: '', line: 'Not checked yet', need: false, primary: null, active: false };
      return { badge: 'warn', line: a.status === 'pending' ? 'Not signed in yet' : 'Signed out', need: true, primary: 'signin', active: false };
    }
    if (a.provider === 'antigravity') {
      if (a.is_default) return { badge: 'ok', line: "Uses this computer's agy login", need: false, primary: null, active: false };
      return accounts.activeAgy === a.id
        ? { badge: 'ok', line: a.email ?? 'Signed in with Google', need: false, primary: null, active: true }
        : { badge: '', line: 'Saved · not active', need: false, primary: 'switch', active: false };
    }
    const plan = planLimits.byAccount[a.id]?.plan;
    if (a.status === 'signed_in') {
      const parts = [a.email, plan ? cap(plan) : null].filter(Boolean);
      return { badge: 'ok', line: parts.join(' · ') || 'Signed in', need: false, primary: null, active: false };
    }
    if (a.status === 'unknown') return { badge: '', line: a.email ?? 'Not checked yet', need: false, primary: null, active: false };
    return { badge: 'warn', line: a.status === 'pending' ? 'Not signed in yet' : 'Signed out', need: true, primary: 'signin', active: false };
  }

  /** Hover text of the meters: where the numbers came from, other limits, a failed read. */
  function limitsTitle(lim: AccountLimits): string {
    const lines = [cap(sourceText(lim, now))];
    for (const w of lim.windows.filter((x) => x.key !== 'five_hour' && x.key !== 'seven_day'))
      lines.push(`${w.label}: ${Math.round(usedNow(w, now))}% used · ${resetsLine(w.resets_at, now)}`);
    if (lim.error) lines.push(`Latest read failed: ${lim.error}`);
    return lines.join('\n');
  }

  function openMenu(id: string) {
    menu = menu === id ? null : id;
    removing = null;
  }

  function startRename(a: Account | GithubAccount) {
    menu = null;
    renaming = a.id;
    renameText = a.name;
  }

  function signIn(a: Account | GithubAccount) {
    menu = null;
    signingIn = a;
  }

  function openAdd() {
    adding = true;
    addName = '';
    error = null;
  }

  function submitAdd() {
    if (!addName.trim()) return;
    if (tab === 'github') addGithub(false);
    else add(tab);
  }

  function useThisComputer() {
    if (tab === 'github') addGithub(true);
    else addExisting(tab);
  }

  async function copyInstall(cmd: string) {
    copied = await copyText(cmd);
    setTimeout(() => (copied = false), 1800);
  }

  /** Focus (and select) a box once it's on screen, after the click that opened it. */
  function focusNow(node: HTMLInputElement, select = false) {
    const go = () => {
      if (document.activeElement === node) return;
      node.focus();
      if (select) node.select();
    };
    go();
    requestAnimationFrame(go);
  }

  /** Focus the first item when a menu opens; ↑/↓ move, Esc closes. */
  function menuKeys(node: HTMLElement) {
    const items = () => [...node.querySelectorAll<HTMLButtonElement>('[role="menuitem"]:not(:disabled)')];
    items()[0]?.focus();
    const onKey = (e: KeyboardEvent) => {
      const list = items();
      const i = list.indexOf(document.activeElement as HTMLButtonElement);
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        list[(i + (e.key === 'ArrowDown' ? 1 : -1) + list.length) % list.length]?.focus();
      }
    };
    node.addEventListener('keydown', onKey);
    return { destroy: () => node.removeEventListener('keydown', onKey) };
  }

  function tabKeys(e: KeyboardEvent) {
    if (!['ArrowDown', 'ArrowUp', 'ArrowLeft', 'ArrowRight'].includes(e.key)) return;
    e.preventDefault();
    const d = e.key === 'ArrowDown' || e.key === 'ArrowRight' ? 1 : -1;
    tab = TABS[(TABS.indexOf(tab) + d + TABS.length) % TABS.length];
    dlg?.querySelector<HTMLElement>(`[data-tab="${tab}"]`)?.focus();
  }

  /** A click elsewhere closes the ⋯ menu and the ⓘ text. */
  function onPointerDown(e: PointerEvent) {
    const t = e.target as HTMLElement;
    if (menu && !t.closest('.menu, .morebtn')) menu = null;
    if (info && !t.closest('.pop, .infobtn')) info = false;
  }

  /** Esc first closes what's open inside the window, then the window. */
  function onCancel(e: Event) {
    if (signingIn || agyUsage) {
      e.preventDefault();
      signingIn = agyUsage = null;
    } else if (menu || info || removing || renaming || adding) {
      e.preventDefault();
      menu = removing = renaming = null;
      info = adding = false;
    }
  }

  const t = $derived(TAB_INFO[tab]);
  const list = $derived(listFor(tab));
  const hasThisComputer = $derived(list.some((a) => a.is_default));
</script>

{#snippet meter(label: string, w: LimitWindow | undefined, color: string)}
  {#if w}
    {@const pct = usedNow(w, now)}
    {@const lv = levelOf(pct)}
    <!-- Focusable so the keyboard can show the reset time too. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div
      class={`meter ${lv}`}
      style={`--c: ${color}`}
      role="meter"
      tabindex="0"
      aria-label={label}
      aria-valuemin="0"
      aria-valuemax="100"
      aria-valuenow={Math.min(100, Math.round(pct))}
      aria-valuetext={`${Math.round(pct)}% used${lv === 'critical' ? ', almost out' : lv === 'warn' ? ', near the limit' : ''}. ${resetsLine(w.resets_at, now)}`}
    >
      <div class="mtop">
        <span>{label}</span>
        <span class="pct">
          {#if lv !== 'ok'}<svg width="11" height="11" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M12 2 1 21h22L12 2zm1 15h-2v2h2v-2zm0-7h-2v5h2v-5z" /></svg>{/if}
          {Math.round(pct)}%
        </span>
      </div>
      <div class="track"><span class="fill" style={`width: ${Math.min(100, Math.max(0, pct))}%`}></span></div>
      <span class="tip">{resetsLine(w.resets_at, now)}</span>
    </div>
  {:else}
    <div class="meter none">
      <div class="mtop"><span>{label}</span><span class="pct">–</span></div>
      <div class="track"></div>
    </div>
  {/if}
{/snippet}

{#snippet row(a: Account | GithubAccount)}
  {@const v = viewOf(a)}
  {@const ai = 'provider' in a ? a : null}
  {@const lim = ai && showsLimits(ai) ? planLimits.byAccount[a.id] : undefined}
  {@const canUse = isInstalled(tab)}
  <li class="acct">
    <div class="avatar" style={`--c: ${t.color}`} aria-hidden="true">
      {initials(a.name)}<span class={`badge ${v.badge}`}></span>
    </div>
    <div class="main">
      {#if renaming === a.id}
        <form class="rename" onsubmit={(e) => { e.preventDefault(); saveRename(a); }}>
          <label class="sr" for={`rn-${a.id}`}>New name</label>
          <input id={`rn-${a.id}`} bind:value={renameText} maxlength="40" use:focusNow={true} />
          <button class="btn" type="submit">Save</button>
        </form>
      {:else}
        <div class="l1">
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <span class="name" ondblclick={() => startRename(a)} title="Double-click to rename">{a.name}</span>
          {#if a.is_default}<span class="chip" title={`The ${ai ? PROVIDERS[ai.provider].bin : 'gh'} login you already use in Terminal`}>This computer</span>{/if}
          {#if v.active}<span class="chip active">Active</span>{/if}
        </div>
      {/if}
      <div class="l2" class:need={v.need}>{v.line}</div>
    </div>
    <div class="actions">
      {#if renaming !== a.id && removing !== a.id}
        {#if v.primary === 'signin'}
          <button class="btn primary" disabled={!canUse} onclick={() => signIn(a)}>Sign in</button>
        {:else if v.primary === 'switch'}
          <button class="btn" disabled={!canUse} onclick={() => signIn(a)}>Switch to this</button>
        {/if}
        <button
          class="iconbtn morebtn"
          onclick={() => openMenu(a.id)}
          aria-label={`More for ${a.name}`}
          aria-haspopup="menu"
          aria-expanded={menu === a.id}
        >
          <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="1.7" /><circle cx="12" cy="12" r="1.7" /><circle cx="19" cy="12" r="1.7" /></svg>
        </button>
      {/if}
    </div>

    {#if lim && lim.windows.length && removing !== a.id}
      <div class="meters" title={limitsTitle(lim)}>
        {@render meter('Session', lim.windows.find((w) => w.key === 'five_hour'), t.color)}
        {@render meter('Week', lim.windows.find((w) => w.key === 'seven_day'), t.color)}
      </div>
    {:else if ai && showsLimits(ai) && planLimits.busy[a.id]}
      <div class="limnote">Reading plan limits…</div>
    {:else if lim?.error && ai?.status === 'signed_in'}
      <div class="limnote" title={lim.error}>Plan limits unavailable right now</div>
    {/if}

    {#if removing === a.id}
      <div class="confirm" role="alertdialog" aria-labelledby={`rm-${a.id}`}>
        <div class="msg">
          <b id={`rm-${a.id}`}>Remove “{a.name}”?</b>
          {a.is_default
            ? `Only Wren's label goes. Your ${ai ? PROVIDERS[ai.provider].bin : 'gh'} login on this computer stays.`
            : "It's signed out and removed from Wren."}
        </div>
        <button class="btn" disabled={busyId === a.id} onclick={() => (removing = null)}>Cancel</button>
        <button class="btn danger" disabled={busyId === a.id} onclick={() => (ai ? remove(ai) : removeGh(a as GithubAccount))}>
          {busyId === a.id ? 'Removing…' : 'Remove'}
        </button>
      </div>
    {/if}

    {#if menu === a.id}
      <div class="menu" role="menu" aria-label={`${a.name} actions`} use:menuKeys>
        {#if !ai || ai.provider !== 'antigravity'}
          <button role="menuitem" disabled={!canUse || busyId === a.id} onclick={() => { menu = null; if (ai) check(ai); else checkGh(a as GithubAccount); }}>
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6 9 17l-5-5" /></svg>
            Check sign-in
          </button>
        {/if}
        {#if ai && showsLimits(ai)}
          <button role="menuitem" disabled={!canUse || planLimits.busy[a.id]} onclick={() => { menu = null; refreshLimits(ai.id, ai.provider); }}>
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 0 0-14.9-3M4 4v4h4M4 13a8 8 0 0 0 14.9 3M20 20v-4h-4" /></svg>
            Refresh limits
          </button>
        {/if}
        {#if !v.primary && !(ai?.provider === 'antigravity' && ai.is_default)}
          <button role="menuitem" disabled={!canUse} onclick={() => signIn(a)}>
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="8" cy="15" r="4" /><path d="m10.8 12.2 8.7-8.7M17 6l2 2M15 8l2 2" /></svg>
            Sign in again
          </button>
        {/if}
        <button role="menuitem" onclick={() => startRename(a)}>
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 20h9M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z" /></svg>
          Rename
        </button>
        <div class="sep" role="separator"></div>
        <button role="menuitem" class="del" onclick={() => { menu = null; removing = a.id; }}>
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 6h18M8 6V4h8v2M19 6l-1 14H6L5 6" /></svg>
          Remove…
        </button>
      </div>
    {/if}
  </li>
{/snippet}

{#snippet bird(size: number)}
  <svg class="bird" width={size} height={size} viewBox="0 0 100 100" aria-hidden="true">
    <g fill="currentColor">
      <ellipse cx="47" cy="57" rx="25" ry="20" /><circle cx="65" cy="41" r="14" /><path d="M77 36 L93 41 L77 46 Z" />
      <path d="M30 52 L13 20 Q12 16 16 15 L21 15 Q24 15 25 18 L40 46 Z" /><rect x="41" y="74" width="4" height="12" />
      <rect x="53" y="74" width="4" height="12" /><rect x="24" y="84" width="52" height="7" rx="3.5" />
    </g>
    <rect x="66" y="35" width="5" height="8" rx="1" fill="var(--surface)" />
  </svg>
{/snippet}

{#snippet installCmd()}
  {#if t.install}
    <div class="cmd">
      <code>{t.install}</code>
      <button class="iconbtn sm" onclick={() => copyInstall(t.install ?? '')} aria-label="Copy the command" title={copied ? 'Copied' : 'Copy'}>
        {#if copied}
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6 9 17l-5-5" /></svg>
        {:else}
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="9" width="11" height="11" rx="2" /><path d="M5 15V5a2 2 0 0 1 2-2h8" /></svg>
        {/if}
      </button>
    </div>
  {/if}
{/snippet}

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<dialog
  bind:this={dlg}
  use:outsideClose={() => !!signingIn || !!agyUsage || !!busyId}
  onclose={() => { open = false; signingIn = agyUsage = null; }}
  oncancel={onCancel}
  onpointerdown={onPointerDown}
  aria-labelledby="acc-title"
>
  {#if signingIn || agyUsage}
    <div class="sheethead">
      <button class="iconbtn" onclick={() => (signingIn = agyUsage = null)} aria-label="Back to accounts" title="Back">
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m15 6-6 6 6 6" /></svg>
      </button>
      <h2 id="acc-title">
        {#if agyUsage}Antigravity quota{:else if signingIn}Sign in · {'provider' in signingIn ? PROVIDERS[signingIn.provider].label : 'GitHub'} · {signingIn.name}{/if}
      </h2>
      <button class="iconbtn" onclick={() => (open = false)} aria-label="Close">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
      </button>
    </div>
    <div class="sheet">
      {#if agyUsage}
        {#key agyUsage.id}<LoginSheet account={agyUsage} purpose="usage" onclose={() => (agyUsage = null)} />{/key}
      {:else if signingIn}
        {#key signingIn.id}<LoginSheet account={signingIn} onclose={() => (signingIn = null)} />{/key}
      {/if}
    </div>
  {:else}
    <div class="win">
      <nav class="nav" aria-label="Account types">
        <h2 id="acc-title">Accounts</h2>
        <div class="tabs" role="tablist" aria-label="Account types" tabindex="-1" onkeydown={tabKeys}>
          {#each TABS as k (k)}
            {@const n = listFor(k).length}
            {@const att = attention(k)}
            {@const inst = isInstalled(k)}
            <button
              class="tab"
              role="tab"
              data-tab={k}
              id={`acc-tab-${k}`}
              aria-selected={tab === k}
              aria-controls="acc-panel"
              tabindex={tab === k ? 0 : -1}
              style={`--c: ${TAB_INFO[k].color}`}
              onclick={() => (tab = k)}
            >
              <span class="mark" aria-hidden="true"></span>
              <span class="lbl">{TAB_INFO[k].label}{#if !inst}<small>Not installed</small>{/if}</span>
              {#if att !== 'ok'}
                <span class={`att ${att}`} title={att === 'critical' ? 'An account is almost out of its limit' : 'Something needs a look'}></span>
                <span class="sr">{att === 'critical' ? ', an account is almost out of its limit' : ', needs a look'}</span>
              {/if}
              {#if inst && n}<span class="count"><span class="sr">, </span>{n}<span class="sr"> account{n === 1 ? '' : 's'}</span></span>{/if}
            </button>
          {/each}
        </div>
        <p class="trust">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="11" width="16" height="10" rx="2" /><path d="M8 11V7a4 4 0 0 1 8 0v4" /></svg>
          <span>Sign-in happens on each company's own page. Wren never sees your passwords or tokens.</span>
        </p>
      </nav>

      <div class="content" id="acc-panel" role="tabpanel" aria-labelledby={`acc-tab-${tab}`}>
        <div class="head">
          <div class="titles">
            <h3>
              {t.label}
              <span class="info">
                <button class="iconbtn sm infobtn" onclick={() => (info = !info)} aria-label={`About ${t.label} accounts`} aria-expanded={info}>
                  <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="9" /><path d="M12 11v5M12 8h.01" /></svg>
                </button>
                {#if info}
                  <div class="pop" role="note">{#each t.info as p}<p>{p}</p>{/each}</div>
                {/if}
              </span>
            </h3>
            <p>{t.line}</p>
          </div>
          {#if isInstalled(tab) && (list.length || adding)}
            <button class="btn" onclick={openAdd} disabled={adding}>
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>
              Add account
            </button>
          {/if}
          <button class="iconbtn" onclick={() => (open = false)} aria-label="Close">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
          </button>
        </div>

        <div class="scroll">
          {#if error}<p class="err" role="alert">{error}</p>{/if}

          {#if !isInstalled(tab) && list.length}
            <div class="banner">
              <span>{tab === 'github' ? 'The GitHub CLI' : t.label} isn't installed. Install it, then reopen Wren.</span>
              {@render installCmd()}
            </div>
          {/if}

          {#if !isInstalled(tab) && !list.length}
            <div class="empty off">
              {@render bird(56)}
              <h4>{tab === 'github' ? 'The GitHub CLI' : t.label} isn't installed</h4>
              <p>Install it in Terminal, then reopen Wren.</p>
              {@render installCmd()}
              {#if t.url}<p class="small">{t.install ? 'Or download it from' : 'Download it from'} {t.url.replace(/^https:\/\//, '')}</p>{/if}
            </div>
          {:else if !list.length && !adding}
            <div class="empty" style={`--c: ${t.color}`}>
              {@render bird(56)}
              <h4>No {t.label} accounts yet</h4>
              <p>{tab === 'github' ? 'Add one to let the AI push and open pull requests from a pane.' : `Add one to chat with ${t.label} in a pane.`}</p>
              <div class="acts">
                <button class="btn primary" onclick={openAdd}>
                  <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>
                  Sign in to an account
                </button>
                <button class="btn" onclick={useThisComputer}>
                  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="5" width="16" height="11" rx="1.5" /><path d="M2 19h20" /></svg>
                  Use this computer's login
                </button>
              </div>
            </div>
          {:else}
            {#if adding}
              <form class="add" onsubmit={(e) => { e.preventDefault(); submitAdd(); }}>
                <label for="acc-add-name">{tab === 'antigravity' ? 'Name for the Google account' : `Name for the new ${t.label} account`}</label>
                <div class="addrow">
                  <input id="acc-add-name" bind:value={addName} placeholder="e.g. Work" maxlength="40" use:focusNow />
                  <button class="btn primary" type="submit" disabled={!addName.trim()}>
                    Continue to sign in
                    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg>
                  </button>
                  <button class="iconbtn" type="button" onclick={() => (adding = false)} aria-label="Cancel">
                    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
                  </button>
                </div>
                {#if hasThisComputer}
                  <p class="hint">You'll sign in on {t.vendor}'s own page next.</p>
                {:else}
                  <div class="or">or</div>
                  <button class="existing" type="button" onclick={useThisComputer}>
                    <span class="ic">
                      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="5" width="16" height="11" rx="1.5" /><path d="M2 19h20" /></svg>
                    </span>
                    <span class="txt">
                      <b>Use this computer's login</b>
                      <small>The {tab === 'github' ? 'gh' : PROVIDERS[tab].bin} login you already use in Terminal. No new sign-in.</small>
                    </span>
                    <svg class="go" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg>
                  </button>
                {/if}
              </form>
            {/if}
            {#if list.length}
              <ul class="list">
                {#each list as a (a.id)}{@render row(a)}{/each}
              </ul>
            {/if}
            {#if tab === 'antigravity' && isInstalled(tab)}
              <div class="aside">
                <span>The 5-hour and weekly quota is shown in agy's own screen.</span>
                <button class="btn" onclick={openAgyUsage}>
                  Open /usage
                  <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5" /></svg>
                </button>
              </div>
            {/if}
          {/if}
        </div>
      </div>
    </div>
  {/if}
</dialog>

<style>
  dialog {
    width: min(840px, calc(100vw - 40px));
    height: min(620px, calc(100vh - 80px));
    max-height: none;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 14px;
    background: var(--surface);
    color: var(--text);
    overflow: hidden;
    box-shadow: 0 24px 60px rgb(0 0 0 / 0.18), 0 2px 8px rgb(0 0 0 / 0.08);
  }
  dialog[open] { display: flex; flex-direction: column; }
  dialog::backdrop { background: rgb(0 0 0 / 0.45); }

  .win { flex: 1; min-height: 0; display: grid; grid-template-columns: 208px minmax(0, 1fr); }

  /* left: tabs */
  .nav { background: var(--surface-2); border-right: 1px solid var(--border); display: flex; flex-direction: column; padding: 18px 10px 14px; min-height: 0; }
  .nav h2 { margin: 0 8px 14px; font-size: 17px; font-weight: 650; letter-spacing: -0.01em; }
  .tabs { display: flex; flex-direction: column; gap: 2px; outline: none; }
  .tab {
    width: 100%; display: flex; align-items: center; gap: 10px; border: 0; background: transparent; text-align: left;
    padding: 8px 10px; border-radius: 8px; color: var(--text); font-size: 13.5px; cursor: pointer;
  }
  .tab:hover { background: color-mix(in srgb, var(--surface) 60%, transparent); }
  .tab[aria-selected='true'] { background: var(--surface); box-shadow: 0 1px 2px rgb(0 0 0 / 0.08), inset 0 0 0 1px var(--border); font-weight: 600; }
  .mark { width: 10px; height: 10px; border-radius: 3px; background: var(--c); flex: none; }
  .lbl { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .lbl small { display: block; font-weight: 400; color: var(--muted); font-size: 11.5px; }
  .count { font-size: 12px; color: var(--muted); font-variant-numeric: tabular-nums; }
  .att { width: 7px; height: 7px; border-radius: 50%; background: var(--status-warning); flex: none; }
  .att.critical { background: var(--status-critical); }
  .trust { margin: auto 0 0; display: flex; gap: 8px; align-items: flex-start; color: var(--muted); font-size: 11.5px; line-height: 1.45; padding: 10px 8px 0; }
  .trust svg { flex: none; margin-top: 1px; }

  /* right: content */
  .content { display: flex; flex-direction: column; min-height: 0; min-width: 0; }
  .head { display: flex; align-items: flex-start; gap: 12px; padding: 18px 18px 14px 24px; }
  .titles { flex: 1; min-width: 0; }
  h3 { margin: 0; font-size: 17px; font-weight: 650; letter-spacing: -0.01em; display: flex; align-items: center; gap: 6px; }
  .titles > p { margin: 3px 0 0; color: var(--muted); font-size: 12.5px; }
  .scroll { flex: 1; min-height: 0; overflow-y: auto; padding: 0 24px 22px; }

  .iconbtn {
    display: inline-grid; place-items: center; width: 30px; height: 30px; padding: 0;
    border: 0; border-radius: 8px; background: transparent; color: var(--muted); flex: none; cursor: pointer;
  }
  .iconbtn:hover { background: var(--surface-2); color: var(--text); }
  .iconbtn.sm { width: 22px; height: 22px; border-radius: 6px; }
  .btn {
    display: inline-flex; align-items: center; gap: 6px; height: 30px; padding: 0 11px; border-radius: 8px;
    border: 1px solid var(--border); background: var(--surface); color: var(--text); font: inherit; font-size: 13px; font-weight: 500;
    white-space: nowrap; cursor: pointer; flex: none;
  }
  .btn:hover:not(:disabled) { background: var(--surface-2); }
  .btn.primary { background: var(--accent-fill); border-color: transparent; color: #17181c; font-weight: 600; }
  .btn.primary:hover:not(:disabled) { background: color-mix(in srgb, var(--accent-fill) 88%, #000); }
  .btn.danger { background: var(--danger); border-color: transparent; color: var(--surface); font-weight: 600; }

  /* ⓘ */
  .info { position: relative; display: inline-flex; }
  .pop {
    position: absolute; top: calc(100% + 6px); left: -8px; z-index: 20; width: 330px; padding: 12px 14px;
    background: var(--surface); border: 1px solid var(--border); border-radius: 10px;
    box-shadow: 0 12px 32px rgb(0 0 0 / 0.16); font-size: 12.5px; font-weight: 400; line-height: 1.55; letter-spacing: 0;
  }
  .pop p { margin: 0; }
  .pop p + p { margin-top: 8px; }

  /* rows */
  .list { list-style: none; margin: 0; padding: 0; border: 1px solid var(--border); border-radius: 12px; }
  .acct { position: relative; display: grid; grid-template-columns: 36px minmax(0, 1fr) auto; gap: 0 12px; align-items: center; padding: 12px 12px 12px 14px; }
  .acct + .acct { border-top: 1px solid var(--border); }
  .acct:first-child { border-radius: 11px 11px 0 0; }
  .acct:last-child { border-radius: 0 0 11px 11px; }
  .acct:only-child { border-radius: 11px; }
  .acct:hover { background: color-mix(in srgb, var(--surface-2) 45%, var(--surface)); }
  .avatar {
    position: relative; width: 36px; height: 36px; border-radius: 50%; display: grid; place-items: center;
    background: color-mix(in srgb, var(--c) 14%, var(--surface)); color: color-mix(in srgb, var(--c) 82%, var(--text));
    font-weight: 650; font-size: 14px;
  }
  :global([data-theme='dark']) .avatar { background: color-mix(in srgb, var(--c) 22%, var(--surface)); color: color-mix(in srgb, var(--c) 45%, #fff); }
  .badge { position: absolute; right: -1px; bottom: -1px; width: 12px; height: 12px; border-radius: 50%; border: 2px solid var(--surface); background: var(--muted); }
  .badge.ok { background: var(--ok); }
  .badge.warn { background: var(--status-warning); }
  .main { min-width: 0; }
  .l1 { display: flex; align-items: center; gap: 8px; min-width: 0; }
  .name { font-weight: 600; font-size: 14px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; cursor: default; }
  .chip { flex: none; font-size: 11px; color: var(--muted); border: 1px solid var(--border); border-radius: 999px; padding: 0 7px; line-height: 18px; }
  .chip.active { color: var(--ok); border-color: color-mix(in srgb, var(--ok) 45%, transparent); background: color-mix(in srgb, var(--ok) 9%, transparent); }
  .l2 { margin-top: 1px; color: var(--muted); font-size: 12.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .l2.need { color: color-mix(in srgb, var(--status-warning) 55%, var(--text)); }
  .actions { display: flex; align-items: center; gap: 4px; }

  /* slim meters */
  .meters { grid-column: 2 / 4; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 14px; margin-top: 10px; }
  .meter { position: relative; outline-offset: 3px; border-radius: 2px; }
  .mtop { display: flex; justify-content: space-between; font-size: 11.5px; color: var(--muted); margin-bottom: 5px; }
  .pct { font-variant-numeric: tabular-nums; color: var(--text); font-weight: 500; display: inline-flex; align-items: center; gap: 4px; }
  .meter.warn .pct { color: color-mix(in srgb, var(--status-warning) 55%, var(--text)); }
  .meter.critical .pct { color: var(--status-critical); }
  .meter.none .pct { color: var(--muted); }
  .track { height: 4px; border-radius: 999px; background: var(--grid); overflow: hidden; }
  .fill { display: block; height: 100%; border-radius: 999px; background: var(--c); }
  .meter.warn .fill { background: var(--status-warning); }
  .meter.critical .fill { background: var(--status-critical); }
  .tip {
    position: absolute; left: 0; bottom: calc(100% + 6px); z-index: 10; white-space: nowrap; pointer-events: none;
    background: var(--text); color: var(--surface); font-size: 11.5px; padding: 5px 8px; border-radius: 6px;
    opacity: 0; transform: translateY(2px); transition: opacity 0.12s, transform 0.12s;
  }
  .meter:hover .tip, .meter:focus-visible .tip { opacity: 1; transform: none; }
  .limnote { grid-column: 2 / 4; margin-top: 8px; font-size: 11.5px; color: var(--muted); }

  /* ⋯ menu */
  .menu {
    position: absolute; right: 10px; top: 46px; z-index: 30; min-width: 196px; padding: 5px;
    background: var(--surface); border: 1px solid var(--border); border-radius: 10px; box-shadow: 0 12px 32px rgb(0 0 0 / 0.16);
  }
  .menu button {
    width: 100%; display: flex; align-items: center; gap: 9px; border: 0; background: transparent; color: var(--text);
    border-radius: 6px; padding: 7px 9px; font: inherit; font-size: 13px; text-align: left; cursor: pointer;
  }
  .menu button:hover:not(:disabled), .menu button:focus-visible { background: var(--surface-2); outline: none; }
  .menu button svg { color: var(--muted); flex: none; }
  .menu .sep { height: 1px; background: var(--border); margin: 5px 4px; }
  .menu .del, .menu .del svg { color: var(--danger); }

  /* rename / remove */
  .rename { display: flex; gap: 6px; align-items: center; }
  .rename input {
    flex: 1; min-width: 0; height: 28px; padding: 0 8px; border: 1px solid var(--accent); border-radius: 7px;
    background: var(--surface); color: var(--text); font: inherit; font-weight: 600;
  }
  .confirm { grid-column: 1 / 4; display: flex; align-items: center; gap: 10px; margin: 10px -2px -2px; padding: 10px 12px; border-radius: 9px; background: var(--danger-bg); }
  .confirm .msg { flex: 1; min-width: 0; font-size: 12.5px; }
  .confirm .msg b { display: block; font-size: 13px; }

  /* + Add account */
  .add { margin-bottom: 14px; padding: 14px; border: 1px solid var(--border); border-radius: 12px; background: var(--surface-2); animation: drop 0.16s ease-out; }
  @keyframes drop { from { opacity: 0; transform: translateY(-4px); } }
  .add label { display: block; font-size: 12px; font-weight: 600; margin-bottom: 6px; }
  .addrow { display: flex; gap: 8px; align-items: center; }
  .add input {
    flex: 1; min-width: 0; height: 32px; padding: 0 10px; border: 1px solid var(--border); border-radius: 8px;
    background: var(--surface); color: var(--text); font: inherit;
  }
  .add input:focus { outline: 2px solid var(--accent); outline-offset: -1px; border-color: transparent; }
  .or { display: flex; align-items: center; gap: 10px; color: var(--muted); font-size: 11.5px; margin: 12px 0; }
  .or::before, .or::after { content: ''; flex: 1; height: 1px; background: var(--border); }
  .existing {
    width: 100%; display: flex; align-items: center; gap: 12px; text-align: left; padding: 10px 12px;
    border: 1px solid var(--border); border-radius: 10px; background: var(--surface); color: var(--text); font: inherit; cursor: pointer;
  }
  .existing:hover { border-color: color-mix(in srgb, var(--accent) 55%, var(--border)); }
  .existing .ic { width: 30px; height: 30px; border-radius: 8px; display: grid; place-items: center; background: var(--surface-2); color: var(--muted); flex: none; }
  .existing .txt { flex: 1; min-width: 0; }
  .existing b { display: block; font-size: 13px; font-weight: 600; }
  .existing small { color: var(--muted); font-size: 12px; }
  .existing .go { color: var(--muted); flex: none; }
  .hint { margin: 8px 0 0; color: var(--muted); font-size: 11.5px; }

  .aside { display: flex; align-items: center; gap: 12px; margin-top: 12px; padding: 10px 12px 10px 14px; border-radius: 10px; background: var(--surface-2); font-size: 12.5px; color: var(--muted); }
  .aside span { flex: 1; }
  .banner { display: flex; flex-direction: column; gap: 8px; margin-bottom: 14px; padding: 10px 12px; border-radius: 10px; background: var(--warn-bg); font-size: 12.5px; }
  .banner .cmd { margin: 0; align-self: flex-start; background: var(--surface); }
  .err { margin: 0 0 12px; padding: 8px 12px; border-radius: 9px; background: var(--danger-bg); color: var(--danger); font-size: 12.5px; }

  /* empty / not installed */
  .empty { min-height: 100%; display: flex; flex-direction: column; align-items: center; justify-content: center; text-align: center; padding: 10px 20px 30px; }
  .empty .bird { color: var(--c); margin-bottom: 14px; }
  .empty.off .bird { color: var(--muted); opacity: 0.55; }
  .empty h4 { margin: 0; font-size: 15px; font-weight: 650; }
  .empty p { margin: 6px 0 0; color: var(--muted); font-size: 13px; max-width: 340px; }
  .empty p.small { font-size: 12px; }
  .acts { display: flex; gap: 8px; margin-top: 18px; flex-wrap: wrap; justify-content: center; }
  .cmd { display: flex; align-items: center; gap: 4px; margin-top: 16px; max-width: 100%; padding: 4px 4px 4px 12px; border: 1px solid var(--border); border-radius: 9px; background: var(--surface-2); }
  .cmd code { overflow-x: auto; white-space: nowrap; text-align: left; font-size: 12px; }

  /* sign-in / quota sheet */
  .sheethead { display: flex; align-items: center; gap: 8px; padding: 14px 14px 10px 12px; border-bottom: 1px solid var(--border); }
  .sheethead h2 { flex: 1; min-width: 0; margin: 0; font-size: 15px; font-weight: 650; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sheet { flex: 1; min-height: 0; overflow-y: auto; padding: 16px 20px 20px; }

  /* small windows: the tabs go on top */
  @media (max-width: 700px) {
    .win { grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr); }
    .nav { border-right: 0; border-bottom: 1px solid var(--border); padding: 14px 12px 10px; }
    .nav h2 { margin: 0 4px 10px; }
    .tabs { flex-direction: row; overflow-x: auto; gap: 4px; }
    .tab { width: auto; flex: none; padding: 6px 10px; }
    .lbl small, .trust { display: none; }
    .head { flex-wrap: wrap; padding: 14px 14px 12px 16px; }
    .scroll { padding: 0 16px 16px; }
    .meters { grid-column: 1 / 4; }
  }
  @media (prefers-reduced-motion: reduce) {
    .add { animation: none; }
    .tip { transition: none; }
  }
</style>
