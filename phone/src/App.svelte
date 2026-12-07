<script lang="ts">
  import { onMount } from 'svelte';
  import Logo from '../../src/lib/Logo.svelte';
  import { PROVIDERS } from '../../src/lib/types';
  import { boot, computerAway, deviceName, findWren, isIOS, link, pair, reconnect, reconnectNow, request, sendVisible, standalone, unpair, usePairLink, watch, type FoundWren } from './link.svelte';
  import Chat from './Chat.svelte';
  import NewTask from './NewTask.svelte';
  import Settings from './Settings.svelte';
  import Feedback from './Feedback.svelte';
  import Lock from './Lock.svelte';
  import { ago, folderOf, paneState } from './util';

  type View = { kind: 'home' } | { kind: 'pane'; slot: number } | { kind: 'new' } | { kind: 'chats' } | { kind: 'settings' } | { kind: 'feedback' };
  let view = $state<View>({ kind: 'home' });
  let name = $state(deviceName());
  let pasted = $state('');
  let pasteError = $state('');
  let busy = $state(false);
  let error = $state('');

  /** "3:12 PM", "yesterday 9:40 PM" or "Mon 2 Dec, 9:40 PM". */
  function seenAt(t: number): string {
    const d = new Date(t);
    const time = d.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
    const day = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
    const days = Math.round((day(new Date()) - day(d)) / 86_400_000);
    if (days === 0) return time;
    if (days === 1) return `yesterday ${time}`;
    return `${d.toLocaleDateString([], { weekday: 'short', day: 'numeric', month: 'short' })}, ${time}`;
  }

  function go(v: View) {
    view = v;
    watch(v.kind === 'pane' ? v.slot : null);
    error = '';
    window.scrollTo(0, 0);
  }

  onMount(() => {
    boot();
    const vis = () => {
      sendVisible();
      if (document.visibilityState === 'visible') reconnectNow();
    };
    document.addEventListener('visibilitychange', vis);
    window.addEventListener('online', reconnectNow);
    // A tapped notification opens its pane.
    const fromSw = (e: MessageEvent) => {
      const slot = Number(e.data?.open);
      if (e.data?.open !== undefined && e.data.open !== '' && !Number.isNaN(slot)) go({ kind: 'pane', slot });
    };
    navigator.serviceWorker?.addEventListener('message', fromSw);
    navigator.serviceWorker?.register('./sw.js').catch(() => {});
    const m = /#pane=(\d)/.exec(location.hash);
    if (m) go({ kind: 'pane', slot: Number(m[1]) });
    return () => {
      document.removeEventListener('visibilitychange', vis);
      window.removeEventListener('online', reconnectNow);
      navigator.serviceWorker?.removeEventListener('message', fromSw);
    };
  });

  // A pane closed on the computer: back home.
  $effect(() => {
    if (view.kind === 'pane' && link.app && !link.app.panes.some((p) => view.kind === 'pane' && p.slot === view.slot)) go({ kind: 'home' });
  });

  async function openChat(convId: string) {
    busy = true;
    error = '';
    try {
      const r = await request<{ slot: number }>({ op: 'open_chat', convId });
      go({ kind: 'pane', slot: r.slot });
    } catch (e) {
      error = (e as Error).message;
    } finally {
      busy = false;
    }
  }

  // ---- reconnect with the Wren id ----
  let showRe = $state(false);
  let wrenId = $state('');
  let finding = $state(false);
  let reError = $state('');
  let offline = $state<FoundWren | null>(null);

  async function tryReconnect() {
    finding = true;
    reError = '';
    offline = null;
    try {
      const f = await findWren(wrenId);
      if (!f.online) {
        offline = f;
        return;
      }
      await reconnect(f, name);
    } catch (e) {
      reError = (e as Error).message;
    } finally {
      finding = false;
    }
  }

  const DENIED: Record<string, string> = {
    declined: 'Pairing was refused on the computer.',
    removed: 'This phone was removed in Wren.',
    unknown: 'This phone was removed in Wren.',
    noreconnect: 'Reconnecting with the Wren id is turned off on that computer. Turn it on in Wren → Phone → Extra checks, or scan a new pairing code.',
    mismatch: 'The computer that answered isn’t the one with that Wren id. Check the id and try again.',
    busy: 'Other phones are reconnecting to that computer right now. Try again in a minute.',
  };

  function tryPaste() {
    pasteError = usePairLink(pasted.trim()) ? '' : "That isn't a Wren pairing link. Copy it from Wren → Phone → Copy link.";
  }

  const panes = $derived([...(link.app?.panes ?? [])].sort((a, b) => a.pos - b.pos));
  const mustAddFirst = $derived(isIOS() && !standalone());

  // ---- saved chats: search + groups by day ----
  let query = $state('');
  const history = $derived(link.app?.history ?? []);
  const found = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return history;
    return history.filter((h) => `${h.title} ${h.cwd} ${PROVIDERS[h.provider].label}`.toLowerCase().includes(q));
  });
  const groups = $derived.by(() => {
    const start = new Date();
    start.setHours(0, 0, 0, 0);
    const today = start.getTime();
    const bounds: [string, number][] = [
      ['Today', today],
      ['Yesterday', today - 86_400_000],
      ['Earlier this week', today - 6 * 86_400_000],
      ['Earlier this month', today - 29 * 86_400_000],
      ['Older', -Infinity],
    ];
    const out: { label: string; items: typeof history }[] = [];
    for (const h of [...found].sort((a, b) => b.updatedAt - a.updatedAt)) {
      const label = bounds.find(([, from]) => h.updatedAt >= from)![0];
      if (out.at(-1)?.label !== label) out.push({ label, items: [] });
      out.at(-1)!.items.push(h);
    }
    return out;
  });
</script>

<div class="app">
  {#if link.stage === 'loading'}
    <div class="center"><Logo size={56} color="var(--accent-fill)" hole="var(--bg)" /></div>
  {:else if link.stage === 'unpaired' || (link.stage === 'denied' && !link.everReady)}
    <div class="center intro">
      <Logo size={56} color="var(--accent-fill)" hole="var(--bg)" />
      <h1>wren</h1>
      {#if link.stage === 'denied'}
        <p class="err">{DENIED[link.why] ?? 'That pairing code was already used or has expired.'}</p>
      {/if}
      <p>To use Wren from this phone, open Wren on your computer → <b>Phone</b> → <b>Show pairing code</b>, and scan the code with the camera.</p>
      <div class="card recard">
        {#if !showRe}
          <b>Paired before?</b>
          <span class="muted small">If this phone forgot Wren (cleared data, a new browser), get back in with your Wren id and your authenticator code.</span>
          <button class="ghost reopen" onclick={() => (showRe = true)}>Reconnect with your Wren id</button>
        {:else}
          <form
            onsubmit={(e) => {
              e.preventDefault();
              if (wrenId.trim() && !finding) tryReconnect();
            }}
          >
            <label class="field">
              <span>Wren id or name</span>
              <input
                bind:value={wrenId}
                placeholder="WREN-XXXX-XXXX-XXXX-XXXX or amber-falcon-42"
                autocomplete="off"
                autocapitalize="off"
                spellcheck="false"
                enterkeyhint="go"
                oninput={() => (reError = '')}
              />
              <small class="muted">On your computer: Wren → <b>Phone</b> → Connection.</small>
            </label>
            <label class="field">
              <span>Name of this phone</span>
              <input bind:value={name} maxlength="60" />
            </label>
            {#if offline}
              <p class="tip" role="status">Found <b>{offline.name || offline.code}</b>, but that computer is asleep or Wren is closed. Open Wren there, then try again.</p>
            {/if}
            {#if reError}<p class="err" role="alert">{reError}</p>{/if}
            <button class="primary big" type="submit" disabled={finding || !wrenId.trim()}>{finding ? 'Looking…' : offline ? 'Try again' : 'Continue'}</button>
            <button class="linklike muted cancelre" type="button" onclick={() => { showRe = false; reError = ''; offline = null; }}>Cancel</button>
          </form>
        {/if}
      </div>
      <details class="paste">
        <summary>Or paste the pairing link</summary>
        <p class="muted">Use this in an app added to the Home Screen: copy the link with “Copy link” in Wren and paste it here.</p>
        <input bind:value={pasted} placeholder="https://…/#p=…" autocomplete="off" autocapitalize="off" spellcheck="false" />
        <button class="primary" onclick={tryPaste} disabled={!pasted.trim()}>Continue</button>
        {#if pasteError}<p class="err">{pasteError}</p>{/if}
      </details>
    </div>
  {:else if link.stage === 'offer'}
    <div class="center intro">
      <Logo size={56} color="var(--accent-fill)" hole="var(--bg)" />
      <h1>Pair with Wren</h1>
      {#if mustAddFirst}
        <div class="tip">
          <b>Want notifications?</b> Add Wren to your Home Screen <i>before</i> pairing: tap Share → <b>Add to Home Screen</b>, then open Wren from the Home Screen. (An iPhone keeps Home Screen apps separate from Safari.)
        </div>
      {/if}
      <label class="field">
        <span>Name of this phone (shown in Wren)</span>
        <input bind:value={name} maxlength="60" />
      </label>
      <button class="primary big" onclick={() => pair(name)}>Pair{mustAddFirst ? ' in Safari' : ''}</button>
      <p class="muted">Messages between this phone and your computer are end-to-end encrypted.</p>
    </div>
  {:else if link.stage === 'waiting'}
    <div class="center intro">
      <Logo size={56} color="var(--accent-fill)" hole="var(--bg)" />
      <h1>Allow on your computer</h1>
      <p>Wren is asking on your computer whether to allow <b>{name}</b>. Click <b>Allow</b> there.</p>
    </div>
  {:else if (link.stage === 'connecting' || (link.stage === 'offline' && link.reconnecting)) && !link.everReady}
    <div class="center intro">
      <Logo size={56} color="var(--accent-fill)" hole="var(--bg)" />
      <p>{link.stage === 'offline' && computerAway() ? 'That computer is asleep or Wren is closed. Waiting for it…' : 'Connecting to Wren…'}</p>
      {#if link.reconnecting}<button class="linklike muted" onclick={unpair}>Cancel</button>{/if}
    </div>
  {:else if link.lock && link.stage === 'ready'}
    <Lock />
  {:else}
    {#if link.stage !== 'ready'}
      <div class="offline" role="status">
        {#if link.stage === 'denied'}This phone is no longer allowed. <button class="linklike" onclick={unpair}>Pair again</button>
        {:else if computerAway()}
          <b>{link.host || 'Your computer'} is asleep or Wren is closed.</b>
          {#if link.lastSeen}<span class="seen">Last seen {seenAt(link.lastSeen)}.</span>{/if}
          <button class="linklike" onclick={reconnectNow}>Try now</button>
        {:else}Reconnecting to Wren… <button class="linklike" onclick={reconnectNow}>Try now</button>{/if}
      </div>
    {/if}

    {#if view.kind === 'pane'}
      <Chat slot={view.slot} onback={() => go({ kind: 'home' })} />
    {:else if view.kind === 'new'}
      <NewTask onback={() => go({ kind: 'home' })} onstarted={(slot) => go({ kind: 'pane', slot })} />
    {:else if view.kind === 'settings'}
      <Settings onback={() => go({ kind: 'home' })} onfeedback={() => go({ kind: 'feedback' })} />
    {:else if view.kind === 'feedback'}
      <Feedback onback={() => go({ kind: 'settings' })} />
    {:else}
      <header class="top home">
        <Logo size={28} color="var(--accent-fill)" hole="var(--bg)" />
        <div class="who">
          <b class="brand">wren</b>
          <small><span class="dot" class:on={link.stage === 'ready'}></span><span class="ellipsis">{link.host || 'Your computer'}</span></small>
        </div>
        <button class="ghost icon" onclick={() => go({ kind: 'settings' })} aria-label="Settings">
          <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="3" /><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z" /></svg>
        </button>
      </header>

      <div class="tabs seg" role="tablist" aria-label="Chats">
        <button role="tab" aria-selected={view.kind === 'home'} class:on={view.kind === 'home'} onclick={() => go({ kind: 'home' })}>
          Open now{#if panes.length}<span class="count">{panes.length}</span>{/if}
        </button>
        <button role="tab" aria-selected={view.kind === 'chats'} class:on={view.kind === 'chats'} onclick={() => go({ kind: 'chats' })}>
          Saved chats{#if history.length}<span class="count">{history.length}</span>{/if}
        </button>
      </div>

      {#if error}<p class="err pad" role="alert">{error}</p>{/if}

      {#snippet folderLine(cwd: string, extra: string)}
        <span class="sub">
          <svg class="ficon" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.7-.9l-.8-1.2A2 2 0 0 0 7.9 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z" /></svg>
          <span class="fname">{folderOf(cwd) || 'No folder'}{extra}</span>
        </span>
      {/snippet}

      {#if view.kind === 'home'}
        <ul class="list">
          {#each panes as p (p.slot)}
            {@const st = paneState(p)}
            <li>
              <button class="card chat-card" class:need={st.tone === 'need'} onclick={() => go({ kind: 'pane', slot: p.slot })}>
                <span class="row1">
                  <span class="ai" style={`--c: var(--series-${p.provider})`}><i class="aidot"></i>{PROVIDERS[p.provider].label}</span>
                  <span class={`state ${st.tone}`}>{st.text}</span>
                </span>
                <span class="title">{p.title || 'New conversation'}</span>
                {@render folderLine(p.cwd, p.accountName ? ` · ${p.accountName}` : '')}
              </button>
            </li>
          {:else}
            <li class="empty">
              <Logo size={40} color="var(--border)" hole="var(--bg)" />
              <p>Nothing is open on {link.host || 'the computer'} yet.</p>
            </li>
          {/each}
        </ul>
        <div class="pad newtask">
          <button class="primary big" disabled={link.stage !== 'ready' || !link.app?.canAdd} onclick={() => go({ kind: 'new' })}>
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>
            New task
          </button>
          {#if link.app && !link.app.canAdd}<p class="muted small">All 4 panes are in use on the computer. Open one and start a new chat there, or close a pane.</p>{/if}
        </div>
      {:else}
        {#if history.length > 5}
          <div class="search">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7" /><path d="m20 20-3.5-3.5" /></svg>
            <input type="search" bind:value={query} placeholder="Search chats" aria-label="Search saved chats" autocomplete="off" />
          </div>
        {/if}
        {#each groups as g (g.label)}
          <h2 class="group">{g.label}</h2>
          <ul class="list">
            {#each g.items as h (h.id)}
              <li>
                <button class="card chat-card" disabled={busy} onclick={() => openChat(h.id)}>
                  <span class="row1">
                    <span class="ai" style={`--c: var(--series-${h.provider})`}><i class="aidot"></i>{PROVIDERS[h.provider].label}</span>
                    <span class="when">{ago(h.updatedAt)}</span>
                  </span>
                  <span class="title">{h.title || 'Untitled'}</span>
                  {@render folderLine(h.cwd, '')}
                </button>
              </li>
            {/each}
          </ul>
        {:else}
          <div class="list">
            <div class="empty">
              <Logo size={40} color="var(--border)" hole="var(--bg)" />
              <p>{query.trim() ? `No saved chat matches “${query.trim()}”.` : 'No saved chats yet.'}</p>
            </div>
          </div>
        {/each}
      {/if}
    {/if}
  {/if}
</div>
