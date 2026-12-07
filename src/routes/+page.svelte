<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { onMount, tick } from 'svelte';
  import Logo from '$lib/Logo.svelte';
  import AiGlyph from '$lib/AiGlyph.svelte';
  import Popover from '$lib/Popover.svelte';
  import Pane from '$lib/Pane.svelte';
  import AccountsDialog from '$lib/AccountsDialog.svelte';
  import PrivacyDialog from '$lib/PrivacyDialog.svelte';
  import SettingsDialog from '$lib/SettingsDialog.svelte';
  import UsageDialog from '$lib/UsageDialog.svelte';
  import Sidebar from '$lib/Sidebar.svelte';
  import PhoneDialog from '$lib/PhoneDialog.svelte';
  import FeedbackDialog from '$lib/FeedbackDialog.svelte';
  import { openFeedback } from '$lib/feedback.svelte';
  import { listen } from '@tauri-apps/api/event';
  import { history, loadHistory } from '$lib/history.svelte';
  import { accounts, bestAccountId, checkAll, isUsable, loadAccounts } from '$lib/accounts.svelte';
  import { answerPhone, remote, scheduleApp, startRemote } from '$lib/remote.svelte';
  import { checkAllGithub, loadGithub } from '$lib/github.svelte';
  import { applyTheme, type Theme } from '$lib/theme';
  import { installUpdate, snoozeUpdate, startUpdateChecks, updater, whatsNew } from '$lib/updater.svelte';
  import { renderMarkdown } from '$lib/markdown';
  import { outsideClose } from '$lib/outsideClose';
  import { DEFAULT_CONFIG, normalizePermission, type PaneConfig, type Provider } from '$lib/types';

  // Everything Wren remembers lives in this computer's local app storage.
  const STORE = 'wren.state.v1';
  // `order` maps each on-screen position to a pane slot (0-3), so a pane keeps
  // its live session and settings when another pane is closed and it moves over.
  type Saved = { layout: number; theme: Theme; configs: PaneConfig[]; sidebar: boolean; sidebarWidth: number; order: number[] };
  // Sidebar width: drag its edge between these; double-click resets it.
  const SIDE_DEFAULT = 264;
  const SIDE_MIN = 200;
  const SIDE_MAX = 480;
  /** Dragging this far below the minimum hides the sidebar. */
  const SIDE_SHUT = 140;
  /** The panes always keep at least this much room. */
  const PANES_MIN = 360;
  const isOrder = (o: unknown): o is number[] =>
    Array.isArray(o) && o.length === 4 && [0, 1, 2, 3].every((n) => o.includes(n));

  function load(): Saved {
    const fallback: Saved = {
      layout: 1,
      theme: 'system',
      sidebar: true,
      sidebarWidth: SIDE_DEFAULT,
      order: [0, 1, 2, 3],
      configs: Array.from({ length: 4 }, () => ({ ...DEFAULT_CONFIG })),
    };
    try {
      const s = JSON.parse(localStorage.getItem(STORE) ?? 'null');
      if (s && Array.isArray(s.configs) && s.configs.length === 4) {
        // older saves may have no account: one is picked once accounts load
        s.configs = s.configs.map((c: PaneConfig) => ({ ...DEFAULT_CONFIG, ...c, permission: normalizePermission(c.permission), accountId: c.accountId ?? '' }));
        if (!isOrder(s.order)) s.order = [0, 1, 2, 3];
        if (typeof s.sidebarWidth !== 'number' || !Number.isFinite(s.sidebarWidth)) s.sidebarWidth = SIDE_DEFAULT;
        return { ...fallback, ...s };
      }
    } catch {}
    return fallback;
  }

  const saved = load();
  let layout = $state(saved.layout);
  let theme = $state<Theme>(saved.theme);
  let configs = $state<PaneConfig[]>(saved.configs);
  let order = $state<number[]>(saved.order);
  /** On-screen position of the focused pane. */
  let activePane = $state(0);
  let installed = $state<Partial<Record<Provider, string | null>>>({});
  let defaultFolder = $state('');
  let ready = $state(false);
  let showAccounts = $state(false);
  /** Tab the Accounts window opens on. */
  let accountsTab = $state<Provider | 'github'>('claude');
  let accountsDlg = $state<AccountsDialog>();
  let showPrivacy = $state(false);
  let showSettings = $state(false);
  let showUsage = $state(false);
  let showPhone = $state(false);
  let sidebar = $state(saved.sidebar);
  let sidebarWidth = $state(Math.min(SIDE_MAX, Math.max(SIDE_MIN, saved.sidebarWidth)));
  // Pane components by slot (to open a saved conversation in the active one).
  let panes = $state<(Pane | undefined)[]>([]);
  // Which saved conversation each slot is showing.
  let paneConv = $state<(string | null)[]>([null, null, null, null]);
  // Which slots are working / paused (for "Pause all").
  let work = $state([0, 1, 2, 3].map(() => ({ busy: false, paused: false })));

  $effect(() => {
    applyTheme(theme);
  });

  $effect(() => {
    try {
      localStorage.setItem(STORE, JSON.stringify({ layout, theme, sidebar, sidebarWidth, order: $state.snapshot(order), configs: $state.snapshot(configs) }));
    } catch {}
  });

  $effect(() => {
    if (activePane >= layout) activePane = layout - 1;
  });

  const visible = $derived(order.slice(0, layout));
  const activeSlot = $derived(visible[activePane] ?? visible[0]);

  const busySlots = $derived(visible.filter((s) => work[s].busy));
  const allPaused = $derived(busySlots.length > 0 && busySlots.every((s) => work[s].paused));

  /** Pause every working pane, or (when all are paused) resume them all. */
  function pauseAll() {
    const want = !allPaused;
    for (const s of busySlots) panes[s]?.pause(want);
  }

  let winWidth = $state(window.innerWidth);
  /** Widest the sidebar may be right now (the panes keep PANES_MIN). */
  const sideMax = $derived(Math.max(SIDE_MIN, Math.min(SIDE_MAX, winWidth - PANES_MIN)));
  /** Width while dragging (saved only when you let go), else the saved one. */
  let dragWidth = $state<number | null>(null);
  /** Dragged far enough left that letting go hides the sidebar. */
  let dragShut = $state(false);
  let dragFrom = { x: 0, w: 0 };
  const shownWidth = $derived(Math.min(dragWidth ?? sidebarWidth, sideMax));

  function resizeStart(e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    dragFrom = { x: e.clientX, w: shownWidth };
    dragWidth = shownWidth;
    document.documentElement.classList.add('resizing');
  }
  function resizeMove(e: PointerEvent) {
    if (dragWidth == null) return;
    const w = dragFrom.w + e.clientX - dragFrom.x;
    dragShut = w < SIDE_SHUT;
    dragWidth = Math.min(sideMax, Math.max(SIDE_MIN, w));
  }
  function resizeEnd() {
    if (dragWidth == null) return;
    // Hiding keeps the width you had, so showing it again brings that back.
    if (dragShut) sidebar = false;
    else sidebarWidth = dragWidth;
    dragWidth = null;
    dragShut = false;
    document.documentElement.classList.remove('resizing');
  }
  function resizeKey(e: KeyboardEvent) {
    const step = e.shiftKey ? 48 : 16;
    const to: Record<string, number> = { ArrowLeft: shownWidth - step, ArrowRight: shownWidth + step, Home: SIDE_MIN, End: sideMax };
    if (!(e.key in to)) return;
    e.preventDefault();
    sidebarWidth = Math.min(sideMax, Math.max(SIDE_MIN, to[e.key]));
  }

  const MAC = navigator.userAgent.includes('Mac');
  const MOD = MAC ? '⌘' : 'Ctrl+';

  /** ⌘P pauses / resumes the active pane, ⌘⇧P all panes (Ctrl on Windows / Linux). */
  async function onWindowKey(e: KeyboardEvent) {
    // ⌘K / Ctrl+K: search the conversations (shows the sidebar first).
    if (e.code === 'KeyK' && !e.altKey && !e.shiftKey && (MAC ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey)) {
      e.preventDefault();
      if (!sidebar) {
        sidebar = true;
        await tick();
      }
      document.querySelector<HTMLInputElement>('#side-q')?.focus();
      return;
    }
    if (e.code !== 'KeyP' || e.altKey || !(MAC ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey)) return;
    e.preventDefault();
    if (e.shiftKey) pauseAll();
    else panes[activeSlot]?.togglePause();
  }

  /** × on a pane: remove it; the panes after it move over (2 columns → 1 pane, etc.). */
  function closePane(pos: number) {
    if (layout <= 1) return;
    const slot = order[pos];
    paneConv[slot] = null;
    // The closed slot goes to the back, so it's the one a bigger layout brings back.
    order = [...order.slice(0, pos), ...order.slice(pos + 1), slot];
    if (activePane > pos) activePane -= 1;
    layout -= 1;
  }

  // A pane without an account (or whose account was removed) uses another
  // account of that AI, or none until one is added in Accounts.
  $effect(() => {
    if (!accounts.loaded) return;
    for (const c of configs) {
      if (!accounts.list.some((a) => a.id === c.accountId && a.provider === c.provider)) {
        c.accountId = bestAccountId(c.provider);
      }
    }
  });

  // Help → Send Feedback… in the macOS menu bar.
  onMount(() => {
    const off = listen('wren://feedback', () => openFeedback());
    return () => void off.then((f) => f());
  });

  onMount(async () => {
    // New panes start in ~/Desktop on macOS, the home folder on Windows/Linux.
    defaultFolder = await invoke<string>('default_folder').catch(() => '');
    for (const c of configs) if (!c.cwd) c.cwd = defaultFolder;
    await loadAccounts().catch(() => {});
    await loadGithub().catch(() => {});
    await loadHistory().catch(() => {});
    ready = true;
    installed = await invoke('detect_clis');
    checkAll(installed);
    checkAllGithub();
    startUpdateChecks();
    startRemote({
      app: () => ({
        accounts: accounts.list.map((a) => ({ id: a.id, provider: a.provider, name: a.name, usable: isUsable(a) })),
        installed: { claude: !!installed.claude, codex: !!installed.codex, antigravity: !!installed.antigravity },
        folders: [...new Set([...visible.map((s) => configs[s].cwd), ...history.list.map((h) => h.cwd), defaultFolder].filter(Boolean))].slice(0, 20),
        defaultFolder,
        history: $state.snapshot(history.list).slice(0, 100),
      }),
      position: (slot) => {
        const pos = visible.indexOf(slot);
        return pos;
      },
      visible: () => [...visible],
      addPane: async () => {
        if (layout >= 4) throw new Error('All 4 panes are in use on the computer. Close one first.');
        const slot = order[layout];
        configs[slot] = { ...DEFAULT_CONFIG, cwd: defaultFolder, accountId: bestAccountId(DEFAULT_CONFIG.provider) };
        paneConv[slot] = null;
        layout += 1;
        activePane = layout - 1;
        await tick();
        return slot;
      },
    });
  });

  // The phone's home screen follows accounts, saved chats and the layout.
  $effect(() => {
    if (!remote.phones) return;
    void JSON.stringify(accounts.list);
    void history.list.length;
    void history.list[0]?.updatedAt;
    void visible.length;
    void JSON.stringify(installed);
    scheduleApp();
  });

  // ---- a new phone asks to pair ----
  let askDlg: HTMLDialogElement | undefined = $state();
  const ask = $derived(remote.asks[0]);
  $effect(() => {
    if (!askDlg) return;
    if (ask && !askDlg.open) askDlg.showModal();
    if (!ask && askDlg.open) askDlg.close();
  });

  // ---- in-app update ----
  let updDlg: HTMLDialogElement | undefined = $state();
  const updating = $derived(updater.phase === 'downloading' || updater.phase === 'installing');
  const notes = $derived(whatsNew(updater.available?.body));
  // A newer version was found: open the update window by itself.
  $effect(() => {
    if (updater.popup && updater.available && updDlg && !updDlg.open) updDlg.showModal();
  });

  // ---- the ⚙ menu (Settings, Privacy, theme) ----
  let gearOpen = $state(false);
  let gearBtn = $state<HTMLElement>();
  const needSignIn = $derived(accounts.list.filter((a) => a.status === 'pending' || a.status === 'signed_out').length);
  const accountsTip = $derived(
    `Accounts · ${accounts.list.length} account${accounts.list.length === 1 ? '' : 's'}${needSignIn ? ` · ${needSignIn} not signed in` : ''}`,
  );

  const THEMES: { value: Theme; label: string }[] = [
    { value: 'light', label: 'Light' },
    { value: 'dark', label: 'Dark' },
    { value: 'system', label: 'System' },
  ];
</script>

<svelte:window onkeydown={onWindowKey} bind:innerWidth={winWidth} />

<div class="app">
  <header class="top">
    <button
      class="ghost iconbtn"
      onclick={() => (sidebar = !sidebar)}
      aria-label={sidebar ? 'Hide sidebar' : 'Show sidebar'}
      aria-expanded={sidebar}
      title={sidebar ? 'Hide sidebar' : 'Show sidebar'}
    >
      <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
        <rect x="3" y="4" width="18" height="16" rx="2" /><path d="M9 4v16" />
        {#if sidebar}<path d="m15 10-2 2 2 2" />{:else}<path d="m13 10 2 2-2 2" />{/if}
      </svg>
    </button>
    <div class="brand">
      <Logo size={28} color="var(--accent-fill)" hole="var(--bg)" />
      <span class="word">wren</span>
    </div>

    <div class="seg" role="group" aria-label="Number of conversations">
      {#each [1, 2, 3, 4] as n}
        <button class:on={layout === n} aria-pressed={layout === n} onclick={() => (layout = n)} title={`${n} conversation${n > 1 ? 's' : ''}`}>
          <svg width="22" height="16" viewBox="0 0 22 16" aria-hidden="true">
            {#if n === 1}<rect x="1" y="1" width="20" height="14" rx="2" />
            {:else if n === 2}<rect x="1" y="1" width="9" height="14" rx="2" /><rect x="12" y="1" width="9" height="14" rx="2" />
            {:else if n === 3}<rect x="1" y="1" width="5.3" height="14" rx="1.5" /><rect x="8.3" y="1" width="5.3" height="14" rx="1.5" /><rect x="15.7" y="1" width="5.3" height="14" rx="1.5" />
            {:else}<rect x="1" y="1" width="9" height="6" rx="1.5" /><rect x="12" y="1" width="9" height="6" rx="1.5" /><rect x="1" y="9" width="9" height="6" rx="1.5" /><rect x="12" y="9" width="9" height="6" rx="1.5" />{/if}
          </svg>
          <span class="sr">{n}</span>
        </button>
      {/each}
    </div>

    {#if layout > 1 && busySlots.length}
      <button class="pauseall" class:on={allPaused} onclick={pauseAll} aria-pressed={allPaused} title={allPaused ? `Resume every paused pane (${MOD}⇧P)` : `Pause every working pane (${MOD}⇧P)`}>
        {#if allPaused}
          <svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M7 4.5v15l12.5-7.5z" /></svg>
          Resume all
        {:else}
          <svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><rect x="6" y="4.5" width="4" height="15" rx="1" /><rect x="14" y="4.5" width="4" height="15" rx="1" /></svg>
          Pause all
        {/if}
      </button>
    {/if}

    <span class="spacer"></span>

    {#if updater.available}
      <button class="update" onclick={() => updDlg?.showModal()} title={`Wren ${updater.available.version} is available (you have ${updater.current})`}>
        <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v12M7 10l5 5 5-5M5 21h14" /></svg>
        <span class="upd-l">{updating ? (updater.phase === 'installing' ? 'Installing…' : `Updating${updater.percent != null ? ` ${updater.percent}%` : '…'}`) : 'Update'}</span>
      </button>
      <span class="tsep" aria-hidden="true"></span>
    {/if}

    <button class="ib" onclick={openFeedback} aria-label="Feedback" title="Feedback: tell the maker of Wren what works, what doesn't, and what you'd like next">
      <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z" /></svg>
    </button>
    <button class="ib" onclick={() => (showUsage = true)} aria-label="Usage" title="Usage and plan limits">
      <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 3v18h18" /><path d="M8 17v-5M13 17V8M18 17v-9" /></svg>
    </button>
    <button
      class="ib"
      onclick={() => (showPhone = true)}
      aria-label={remote.phones ? `Phone, ${remote.phones} connected` : 'Phone'}
      title={remote.phones ? `Phone · ${remote.phones} connected` : 'Phone: use Wren from your phone'}
    >
      <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="6" y="2" width="12" height="20" rx="2.5" /><path d="M11 18h2" /></svg>
      {#if remote.phones}<span class="live" aria-hidden="true"></span>{/if}
    </button>
    <button class="acct" onclick={() => (showAccounts = true)} title={accountsTip} aria-label="Accounts">
      <span class="stack" aria-hidden="true">
        <AiGlyph provider="claude" size={18} round />
        <AiGlyph provider="codex" size={18} round />
        <AiGlyph provider="antigravity" size={18} round />
      </span>
      <span class="acct-l">Accounts</span>
      {#if needSignIn}<span class="attn" aria-hidden="true"></span>{/if}
    </button>
    <button class="ib" bind:this={gearBtn} onclick={() => (gearOpen = !gearOpen)} aria-label="Settings, privacy and theme" aria-haspopup="menu" aria-expanded={gearOpen} title="Settings, privacy and theme">
      <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="3" /><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z" /></svg>
    </button>
    <Popover bind:open={gearOpen} anchor={gearBtn} width={260} label="Settings, privacy and theme">
      <button class="pm-item" role="menuitem" onclick={() => { gearOpen = false; showSettings = true; }}>
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M1 14h6M9 8h6M17 16h6" /></svg>
        <span class="pm-t"><span>Settings…</span></span>
      </button>
      <button class="pm-item" role="menuitem" onclick={() => { gearOpen = false; showPrivacy = true; }}>
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l8 3v6c0 4.5-3.4 8.3-8 9-4.6-.7-8-4.5-8-9V6z" /></svg>
        <span class="pm-t"><span>Privacy…</span></span>
      </button>
      <div class="pm-hr"></div>
      <div class="pm-sec">Theme</div>
      <div class="themes">
        <div class="seg" role="group" aria-label="Appearance">
          {#each THEMES as t}
            <button class:on={theme === t.value} aria-pressed={theme === t.value} onclick={() => (theme = t.value)}>{t.label}</button>
          {/each}
        </div>
      </div>
      <div class="pm-hr"></div>
      <p class="pm-foot">
        Wren {updater.current}{#if updater.available} · <button class="linkish" onclick={() => { gearOpen = false; updDlg?.showModal(); }}>{updater.available.version} is available</button>{/if}
      </p>
    </Popover>
  </header>

  <div class="body">
  {#if sidebar && ready}
    {#if !dragShut}
    <Sidebar
      width={shownWidth}
      activeConvId={paneConv[activeSlot]}
      openConvIds={visible.map((s) => paneConv[s])}
      onopen={(id) => panes[activeSlot]?.openConversation(id)}
      onnew={() => panes[activeSlot]?.startNew()}
      onnewin={(cwd) => panes[activeSlot]?.startNewIn(cwd)}
    />
    {/if}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div
      class="resizer"
      class:dragging={dragWidth != null}
      class:shut={dragShut}
      role="separator"
      aria-orientation="vertical"
      aria-label="Resize the sidebar"
      aria-valuenow={Math.round(shownWidth)}
      aria-valuemin={SIDE_MIN}
      aria-valuemax={sideMax}
      tabindex="0"
      title="Drag to resize · double-click to reset"
      onpointerdown={resizeStart}
      onpointermove={resizeMove}
      onpointerup={resizeEnd}
      onpointercancel={resizeEnd}
      ondblclick={() => (sidebarWidth = Math.min(SIDE_DEFAULT, sideMax))}
      onkeydown={resizeKey}
    ></div>
  {/if}
  <main class="grid" data-layout={layout}>
    {#if ready}
    {#each visible as slot, i (slot)}
      <Pane
        paneId={`pane-${slot + 1}`}
        index={i}
        bind:this={panes[slot]}
        bind:config={configs[slot]}
        {installed}
        active={layout > 1 && activePane === i}
        {defaultFolder}
        closable={layout > 1}
        onactivate={() => (activePane = i)}
        onopenaccounts={(p) => { if (p) accountsTab = p; showAccounts = true; }}
        onconv={(id) => (paneConv[slot] = id)}
        onclose={() => closePane(i)}
        onwork={(busy, paused) => (work[slot] = { busy, paused })}
      />
    {/each}
    {/if}
  </main>
  </div>
</div>

<PrivacyDialog bind:open={showPrivacy} {installed} />
<SettingsDialog bind:open={showSettings} {installed} onopenprivacy={() => (showPrivacy = true)} />
<UsageDialog
  bind:open={showUsage}
  onopenaccounts={() => (showAccounts = true)}
  onopenagyusage={() => { showAccounts = true; accountsDlg?.showAgyUsage(); }}
/>

<AccountsDialog bind:this={accountsDlg} bind:open={showAccounts} bind:tab={accountsTab} {installed} />
<PhoneDialog bind:open={showPhone} />
<FeedbackDialog />

<dialog class="upd" bind:this={askDlg} aria-labelledby="ask-title" oncancel={(e) => e.preventDefault()}>
  {#if ask}
    {#if ask.unlock}
      <h2 id="ask-title">Let "{ask.name}" in without Face ID?</h2>
      <p>The phone couldn't use Face ID / fingerprint{remote.view?.totp ? ' or the authenticator code' : ''} and asks you instead. Once allowed, it can use Wren as usual (and set up Face ID again if it needs to).</p>
      <p class="muted">Only allow it if you have that phone in your hand right now.</p>
    {:else}
      <h2 id="ask-title">Allow "{ask.name}" to use Wren?</h2>
      <p>A phone just scanned your pairing code. Once allowed, it can do everything you can do here: send messages, start tasks, answer approvals, even with Full access.</p>
      <p class="muted">Only allow it if it's your phone and you just scanned the code.{remote.view?.totp ? ' The phone will also ask for your authenticator code.' : ''}</p>
    {/if}
    <div class="row">
      <button class="primary" onclick={() => answerPhone(ask.conn, true)}>Allow</button>
      <button class="ghost" onclick={() => answerPhone(ask.conn, false)}>Don't allow</button>
    </div>
  {/if}
</dialog>

<dialog
  class="upd"
  bind:this={updDlg}
  aria-labelledby="upd-title"
  use:outsideClose={() => updating}
  oncancel={(e) => updating && e.preventDefault()}
  onclose={() => !updating && snoozeUpdate()}
>
  {#if updater.available}
    <h2 id="upd-title">Wren {updater.available.version} is available</h2>
    <p>You have {updater.current}. Wren downloads the update, installs it and restarts.</p>
    {#if notes}
      <h3 class="wn">What's new</h3>
      <div class="notes md">{@html renderMarkdown(notes)}</div>
    {/if}
    <p class="muted">Your accounts and conversations stay. Replies still running in a pane are stopped by the restart.</p>
    {#if updater.phase === 'error'}<p class="err" role="alert">The update didn't work: {updater.error}</p>{/if}
    <div class="row">
      <button class="primary" disabled={updating} onclick={installUpdate}>
        {updater.phase === 'installing' ? 'Installing…' : updater.phase === 'downloading' ? `Downloading${updater.percent != null ? ` ${updater.percent}%` : '…'}` : 'Update and restart'}
      </button>
      <button class="ghost" disabled={updating} onclick={() => updDlg?.close()}>Later</button>
    </div>
  {/if}
</dialog>

<style>
  .app { height: 100vh; display: flex; flex-direction: column; }
  .top {
    flex: none;
    height: 48px;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 10px;
    border-bottom: 1px solid var(--border);
    min-width: 0;
  }
  .brand { display: flex; align-items: center; gap: 7px; margin: 0 6px 0 2px; }
  .word { font-weight: 650; font-size: 17px; letter-spacing: -0.02em; }
  .spacer { flex: 1; }
  .seg {
    display: flex;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 9px;
    padding: 2px;
    gap: 2px;
  }
  .seg button {
    border: 0;
    background: transparent;
    color: var(--muted);
    padding: 3px 8px;
    min-height: 26px;
    border-radius: 7px;
    font: inherit;
    font-size: 13px;
    cursor: pointer;
    display: grid;
    place-items: center;
  }
  .seg button svg { fill: currentColor; }
  .seg button.on { background: var(--surface); color: var(--text); box-shadow: 0 1px 2px rgb(0 0 0 / 0.12); }
  .body { flex: 1; min-height: 0; display: flex; }
  /* Sits on the sidebar's border: 9 px to grab, a 2 px accent line when used. */
  .resizer {
    position: relative;
    z-index: 2;
    flex: none;
    width: 9px;
    margin: 0 -5px 0 -4px;
    cursor: col-resize;
    touch-action: none;
    outline: none;
  }
  .resizer::after {
    content: '';
    position: absolute;
    inset: 0 4px 0 3px;
    background: transparent;
    transition: background 0.12s 0.1s;
  }
  .resizer:hover::after, .resizer:focus-visible::after, .resizer.dragging::after { background: var(--accent); }
  .resizer.shut::after { background: var(--muted); }
  .resizer.shut { cursor: e-resize; }
  :global(html.resizing), :global(html.resizing *) { cursor: col-resize !important; user-select: none !important; }
  .pauseall {
    display: inline-flex; align-items: center; gap: 6px; height: 28px; padding: 0 10px; margin-left: 4px;
    border: 1px solid var(--border); border-radius: 8px; background: var(--surface); color: var(--text); font: inherit; font-size: 12.5px; cursor: pointer;
  }
  .pauseall:hover { background: var(--surface-2); }
  .pauseall.on { color: var(--accent); border-color: transparent; background: var(--accent-soft); }
  .live { position: absolute; top: 5px; right: 5px; width: 7px; height: 7px; border-radius: 50%; background: var(--ok); box-shadow: 0 0 0 2px var(--bg); }
  .update {
    display: inline-flex; align-items: center; gap: 6px; height: 28px; padding: 0 10px; flex: none;
    border: 0; border-radius: 999px; background: var(--accent-soft); color: var(--accent);
    font: inherit; font-size: 12.5px; font-weight: 600; cursor: pointer;
  }
  .update:hover { background: color-mix(in srgb, var(--accent-fill) 28%, var(--surface)); }
  .tsep { width: 1px; height: 20px; background: var(--border); margin: 0 4px; flex: none; }
  .acct {
    position: relative; display: inline-flex; align-items: center; gap: 8px; height: 30px; padding: 0 10px 0 6px; flex: none;
    border: 0; border-radius: 8px; background: transparent; color: var(--text); font: inherit; font-size: 13px; cursor: pointer;
  }
  .acct:hover { background: var(--surface-2); }
  .stack { display: inline-flex; }
  .stack :global(.glyph) { box-shadow: 0 0 0 2px var(--bg); }
  .stack :global(.glyph + .glyph) { margin-left: -5px; }
  .attn { position: absolute; top: 4px; right: 4px; width: 7px; height: 7px; border-radius: 50%; background: var(--status-warning); box-shadow: 0 0 0 2px var(--bg); }
  .themes { padding: 2px 8px 6px; }
  .themes .seg { width: 100%; }
  .themes .seg button { flex: 1; }
  .linkish { border: 0; background: transparent; padding: 0 2px; color: var(--accent); font: inherit; font-weight: 550; cursor: pointer; }
  @media (max-width: 980px) { .acct-l, .upd-l { display: none; } }
  @media (max-width: 640px) { .word, .tsep { display: none; } }
  .upd {
    width: min(480px, calc(100vw - 40px));
    border: 1px solid var(--border); border-radius: 14px;
    background: var(--surface); color: var(--text); padding: 18px 20px;
  }
  .upd::backdrop { background: rgb(0 0 0 / 0.45); }
  .upd h2 { margin: 0 0 8px; font-size: 17px; }
  .upd p { margin: 0 0 8px; font-size: 13px; line-height: 1.5; }
  .upd .muted { color: var(--muted); }
  .upd .err { color: var(--danger); }
  .upd .row { display: flex; gap: 8px; margin-top: 12px; }
  .upd .wn { margin: 12px 0 6px; font-size: 13px; font-weight: 600; }
  .upd .notes {
    max-height: 40vh; overflow: auto; margin-bottom: 8px;
    border: 1px solid var(--border); border-radius: 10px; background: var(--surface-2);
    padding: 8px 12px; font-size: 13px; line-height: 1.5;
  }
  .upd .notes :global(ul) { margin: 4px 0; padding-left: 18px; }
  .upd .notes :global(li + li) { margin-top: 4px; }
  .upd .notes :global(p) { margin: 4px 0; }
  .upd .primary:disabled { opacity: 0.7; cursor: default; }
  .grid {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: grid;
    gap: 10px;
    padding: 10px;
  }
  .grid[data-layout='1'] { grid-template-columns: minmax(0, 1fr); }
  .grid[data-layout='2'] { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .grid[data-layout='3'] { grid-template-columns: repeat(3, minmax(0, 1fr)); }
  .grid[data-layout='4'] { grid-template-columns: repeat(2, minmax(0, 1fr)); grid-template-rows: repeat(2, minmax(0, 1fr)); }
  @media (max-width: 900px) {
    .grid[data-layout='3'] { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  }
  /* A narrow window: the panes stack instead of squeezing side by side. */
  @media (max-width: 760px) {
    .grid[data-layout] { grid-template-columns: minmax(0, 1fr); grid-template-rows: none; grid-auto-rows: minmax(0, 1fr); }
  }
</style>
