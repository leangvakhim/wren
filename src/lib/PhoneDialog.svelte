<script lang="ts">
  import { onDestroy } from 'svelte';
  import Logo from './Logo.svelte';
  import Switch from './Switch.svelte';
  import TabWindow, { type WinTab } from './TabWindow.svelte';
  import { ICON } from './winIcons';
  import { cancelPairing, configureRemote, enableTotp, pairPhone, remote, removePhone, renamePhone, resetPasskey, setPasskeyLock, setReconnect, setWrenName, startTotp, type TotpSetup } from './remote.svelte';
  import { copyText } from './markdown';

  let { open = $bindable(false) }: { open: boolean } = $props();
  let tab = $state('connection');

  const view = $derived(remote.view);
  let keepAwake = $state(true);
  let saving = $state(false);
  let error = $state<string | null>(null);

  function loadForm() {
    keepAwake = view?.keep_awake ?? true;
    error = null;
    totpSetup = null;
    totpCode = '';
    totpError = null;
    menu = removing = renaming = null;
    editingName = false;
    nameError = null;
    if (remote.code) tab = 'pair';
  }

  async function save(enabled: boolean) {
    saving = true;
    error = null;
    try {
      await configureRemote(enabled, keepAwake);
    } catch (e) {
      error = String(e);
    } finally {
      saving = false;
    }
  }

  let idCopied = $state<'' | 'code' | 'name'>('');
  async function copyId(what: 'code' | 'name') {
    if (view && (await copyText(what === 'code' ? view.wren_code : view.wren_name))) {
      idCopied = what;
      setTimeout(() => (idCopied = ''), 2000);
    }
  }

  // ---- Wren's readable name ----
  let editingName = $state(false);
  let nameDraft = $state('');
  let nameError = $state<string | null>(null);
  let nameSaving = $state(false);

  async function saveWrenName() {
    nameSaving = true;
    nameError = null;
    try {
      await setWrenName(nameDraft);
      editingName = false;
    } catch (e) {
      nameError = String(e);
    } finally {
      nameSaving = false;
    }
  }

  const NAME_STATE: Record<string, string> = {
    pending: 'Not checked with the relay yet (it is when the phone link is on).',
    taken: 'Another Wren has this name. Choose another.',
    invalid: "The relay didn't accept this name. Choose another.",
  };

  // ---- extra checks ----
  let totpSetup = $state<TotpSetup | null>(null);
  let totpCode = $state('');
  let totpError = $state<string | null>(null);
  let totpBusy = $state(false);

  async function beginTotp() {
    totpError = null;
    totpCode = '';
    try {
      totpSetup = await startTotp();
    } catch (e) {
      totpError = String(e);
    }
  }

  async function finishTotp() {
    totpBusy = true;
    totpError = null;
    try {
      await enableTotp(totpCode);
      totpSetup = null;
      totpCode = '';
    } catch (e) {
      totpError = String(e);
    } finally {
      totpBusy = false;
    }
  }

  // ---- QR code ----
  let now = $state(Date.now());
  const timer = setInterval(() => (now = Date.now()), 1000);
  onDestroy(() => clearInterval(timer));
  const left = $derived(remote.code ? Math.max(0, Math.round((remote.code.expires_at - now) / 1000)) : 0);
  $effect(() => {
    if (remote.code && left === 0) remote.code = null;
  });
  let copied = $state(false);

  async function pair() {
    error = null;
    try {
      await pairPhone();
    } catch (e) {
      error = String(e);
    }
  }

  async function copyLink() {
    if (remote.code && (await copyText(remote.code.url))) {
      copied = true;
      setTimeout(() => (copied = false), 2000);
    }
  }

  // ---- paired phones ----
  /** Phone whose ⋯ menu is open. */
  let menu = $state<string | null>(null);
  let renaming = $state<string | null>(null);
  let newName = $state('');
  let removing = $state<string | null>(null);

  async function saveName(id: string) {
    try {
      await renamePhone(id, newName);
      renaming = null;
    } catch (e) {
      error = String(e);
    }
  }

  function seen(ms: number): string {
    if (!ms) return 'never connected';
    const d = new Date(ms);
    const sameDay = d.toDateString() === new Date().toDateString();
    return `last seen ${sameDay ? d.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' }) : d.toLocaleDateString([], { month: 'short', day: 'numeric' })}`;
  }

  const STATUS: Record<string, { title: string; sub: string; tone: string }> = {
    off: { title: 'Phone link is off', sub: 'Turn it on to pair a phone and use Wren from it.', tone: '' },
    connecting: { title: 'Connecting to the relay…', sub: 'This takes a few seconds.', tone: 'wait' },
    online: { title: 'Connected to the relay', sub: 'Phones you paired can reach this Wren.', tone: 'ok' },
    offline: { title: 'Relay not reachable', sub: 'Trying again by itself.', tone: 'wait' },
    error: { title: "Can't connect", sub: '', tone: 'bad' },
  };

  function phoneLine(d: { locked: boolean; connected: boolean; last_seen: number; push: boolean; passkey: boolean }): string {
    const parts = [d.locked ? 'Connected, locked' : d.connected ? 'Connected' : cap(seen(d.last_seen))];
    if (d.push) parts.push('notifications on');
    if (d.passkey) parts.push('Face ID set up');
    else if (view?.passkey_lock) parts.push('Face ID not set up yet');
    return parts.join(' · ');
  }
  const cap = (s: string) => s[0].toUpperCase() + s.slice(1);

  const TABS = $derived<WinTab[]>([
    {
      key: 'connection',
      label: 'Connection',
      icon: ICON.signal,
      att: view?.status === 'error' || view?.status === 'offline' ? 'warn' : '',
      attLabel: 'Not connected to the relay',
    },
    { key: 'pair', label: 'Pair a phone', icon: ICON.qr },
    { key: 'phones', label: 'Paired phones', icon: ICON.phone, count: view?.devices.length || null },
    {
      key: 'checks',
      label: 'Extra checks',
      icon: ICON.lock,
      att: view && (!view.totp || view.reconnect_off_at) ? 'warn' : '',
      attLabel: view?.reconnect_off_at ? 'Reconnecting with the Wren id turned off by itself' : 'The authenticator code is set up by the first phone',
    },
  ]);

  const HEAD: Record<string, { heading: string; line: string; info?: string[] }> = {
    connection: {
      heading: 'Connection',
      line: 'Use Wren from your phone while this computer is on.',
      info: [
        'From your phone you can answer approvals and questions, send messages, start tasks and open saved chats. Keep Wren open on this computer.',
        "Nothing to set up: this Wren has its own key and its own place on the relay, so other people's Wren and phones can't reach it, and only phones you pair here get in. The relay can't read anything.",
        'The Wren id and name let a phone that forgot Wren (cleared data, a new browser) come back: it types one of them, then your authenticator code or uses Face ID. Keep them somewhere; they are not secret on their own.',
        "The relay keeps only the name and which Wren has it. The relay's owner may also ask for the Wren id if something is wrong.",
      ],
    },
    pair: { heading: 'Pair a phone', line: "Scan a one-time code with the phone's camera." },
    phones: { heading: 'Paired phones', line: 'Phones that can use this Wren.' },
    checks: { heading: 'Extra checks', line: 'The code every phone needs, coming back with the Wren id, and Face ID.' },
  };

  function onCancel(): boolean {
    if (menu || removing || renaming || editingName || totpSetup) {
      menu = removing = renaming = null;
      editingName = false;
      totpSetup = null;
      return true;
    }
    return false;
  }

  function onWindowDown(e: PointerEvent) {
    if (menu && !(e.target as HTMLElement).closest('.w-menu, .morebtn')) menu = null;
  }

  function focusNow(node: HTMLInputElement) {
    node.focus();
    node.select();
  }
</script>

<svelte:window onpointerdown={onWindowDown} />

{#snippet svg(path: string, size = 16)}
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html path}</svg>
{/snippet}

<TabWindow
  bind:open
  bind:tab
  id="phone"
  title="Phone"
  tabs={TABS}
  foot="End-to-end encrypted. The relay can't read anything."
  heading={HEAD[tab].heading}
  line={HEAD[tab].line}
  info={HEAD[tab].info ?? []}
  busy={() => !!remote.code || !!totpSetup || saving || totpBusy || nameSaving || editingName}
  onopen={loadForm}
  onclose={cancelPairing}
  oncancel={onCancel}
>
  {#if !view}
    <p class="w-note">Loading…</p>
  {:else if tab === 'connection'}
    {@const st = STATUS[view.status] ?? STATUS.off}
    <div class="hero" role="status">
      <span class={`ring ${st.tone}`}>{@render svg(ICON.signal, 18)}</span>
      <div class="t">
        <b>{st.title}</b>
        <small>{view.error || st.sub}</small>
      </div>
      {#if view.enabled}
        <button class="w-btn" disabled={saving} onclick={() => save(false)}>Turn off</button>
      {:else}
        <button class="w-btn primary" disabled={saving} onclick={() => save(true)}>Turn on</button>
      {/if}
    </div>
    {#if error}<p class="w-err" role="alert">{error}</p>{/if}
    {#if view.repair_note}
      <p class="w-banner" style="margin: 14px 0 0">Phones paired with an older version of Wren have to be paired again: show the pairing code and scan it.</p>
    {/if}

    <div class="w-card" style="margin-top: 14px">
      <div class="w-srow">
        <div class="t"><b>Keep this computer awake</b><small>While the phone link is on. Closing a laptop's lid still makes it sleep.</small></div>
        <Switch bind:checked={keepAwake} label="Keep this computer awake" disabled={saving} onchange={() => { if (view?.enabled) save(true); }} />
      </div>
    </div>

    <div class="w-label">Details</div>
    <div class="w-card">
      <div class="w-copyrow">
        <span>Relay</span>
        <code title="Wren's phone relay. It can't be changed.">{view.relay.replace(/^https?:\/\//, '')}</code>
      </div>
      <div class="w-copyrow">
        <span>Wren id</span>
        <code title="Type it on a phone that forgot Wren">{view.wren_code}</code>
        <button class="w-icon sm" onclick={() => copyId('code')} aria-label="Copy the Wren id" title={idCopied === 'code' ? 'Copied' : 'Copy'}>{@render svg(idCopied === 'code' ? ICON.check : ICON.copy, 14)}</button>
      </div>
      <div class="w-copyrow">
        <span>Wren name</span>
        {#if editingName}
          <form class="rename" onsubmit={(e) => { e.preventDefault(); saveWrenName(); }}>
            <input bind:value={nameDraft} maxlength="32" aria-label="Wren name" use:focusNow autocapitalize="off" spellcheck="false" oninput={() => (nameError = null)} />
            <button class="w-btn primary" type="submit" disabled={nameSaving || !nameDraft.trim()}>{nameSaving ? 'Checking…' : 'Save'}</button>
            <button class="w-btn" type="button" onclick={() => { editingName = false; nameError = null; }}>Cancel</button>
          </form>
        {:else}
          <code title="A phone that forgot Wren can type this instead of the id">{view.wren_name}</code>
          <button class="w-icon sm" onclick={() => copyId('name')} aria-label="Copy the Wren name" title={idCopied === 'name' ? 'Copied' : 'Copy'}>{@render svg(idCopied === 'name' ? ICON.check : ICON.copy, 14)}</button>
          <button class="w-icon sm" onclick={() => { nameDraft = view?.wren_name ?? ''; editingName = true; nameError = null; }} aria-label="Rename" title="Rename">{@render svg(ICON.pen, 14)}</button>
        {/if}
      </div>
      {#if nameError}<p class="w-err namehint" role="alert">{nameError}</p>
      {:else if editingName}<p class="w-note namehint">3 to 32 letters a-z, numbers and “-”. The old name stops working at once.</p>
      {:else if view.name_state !== 'ok' && NAME_STATE[view.name_state]}<p class="w-note namehint">{NAME_STATE[view.name_state]}</p>{/if}
    </div>
  {:else if tab === 'pair'}
    {#if !view.enabled}
      <div class="w-empty">
        <Logo size={52} color="var(--accent-fill)" hole="var(--surface)" />
        <h4>Turn on the phone link first</h4>
        <p>Then show a pairing code here and scan it with your phone.</p>
        <div class="acts"><button class="w-btn primary" disabled={saving} onclick={() => save(true)}>Turn on</button></div>
        {#if error}<p class="w-err" role="alert">{error}</p>{/if}
      </div>
    {:else if remote.code}
      <div class="qrbox">
        <!-- Made by Wren from its own link (no outside content). -->
        <div class="code" aria-label="QR code to pair a phone">{@html remote.code.svg}</div>
        <div class="steps">
          <ol class="w-steps">
            <li><span>Open the phone's camera and point it at the code.</span></li>
            <li><span>Tap the link, then <b>Pair</b>.</span></li>
            <li><span>Allow the phone here when Wren asks.</span></li>
            <li><span>{view.totp ? 'Type the code from your authenticator app on the phone.' : 'The phone sets up the authenticator code (once for this computer).'}</span></li>
            <li><span>iPhone: tap Share → <b>Add to Home Screen</b> to get notifications.</span></li>
          </ol>
          <p class="timer">{@render svg(ICON.lock, 13)} Works once · {Math.floor(left / 60)}:{String(left % 60).padStart(2, '0')} left. Don't share it.</p>
          <div class="btnrow">
            <button class="w-btn" onclick={copyLink}>{copied ? '✓ Copied' : 'Copy link'}</button>
            <button class="w-btn" onclick={cancelPairing}>Cancel</button>
          </div>
        </div>
      </div>
    {:else}
      <div class="w-empty">
        <Logo size={52} color="var(--accent-fill)" hole="var(--surface)" />
        <h4>Pair a new phone</h4>
        <p>{view.status === 'online' ? "The code works once, for 10 minutes. Don't share it." : 'Available once Wren is connected to the relay.'}</p>
        <div class="acts">
          <button class="w-btn primary" disabled={view.status !== 'online'} onclick={pair}>{@render svg(ICON.qr, 15)} Show pairing code</button>
        </div>
        {#if error}<p class="w-err" role="alert">{error}</p>{/if}
      </div>
    {/if}
  {:else if tab === 'phones'}
    {#if !view.devices.length}
      <div class="w-empty">
        <Logo size={52} color="var(--accent-fill)" hole="var(--surface)" />
        <h4>No phones yet</h4>
        <p>Pair a phone to answer approvals and send messages on the go.</p>
        <div class="acts"><button class="w-btn primary" onclick={() => (tab = 'pair')}>Pair a phone</button></div>
      </div>
    {:else}
      {#if error}<p class="w-err" role="alert" style="margin: 0 0 12px">{error}</p>{/if}
      <ul class="w-list">
        {#each view.devices as d (d.id)}
          <li class="w-row">
            <span class="w-avatar" aria-hidden="true">{@render svg(ICON.phone, 17)}<span class="w-badge" class:ok={d.connected}></span></span>
            <div style="min-width: 0">
              {#if renaming === d.id}
                <form class="rename" onsubmit={(e) => { e.preventDefault(); saveName(d.id); }}>
                  <input bind:value={newName} maxlength="60" aria-label="Phone name" use:focusNow />
                  <button class="w-btn" type="submit">Save</button>
                </form>
              {:else}
                <div class="w-l1"><span class="w-name">{d.name}</span></div>
              {/if}
              <div class="w-l2">{phoneLine(d)}</div>
            </div>
            <div class="w-actions">
              {#if renaming !== d.id && removing !== d.id}
                <button class="w-icon morebtn" onclick={() => { menu = menu === d.id ? null : d.id; removing = null; }} aria-label={`More for ${d.name}`} aria-haspopup="menu" aria-expanded={menu === d.id}>
                  <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="1.7" /><circle cx="12" cy="12" r="1.7" /><circle cx="19" cy="12" r="1.7" /></svg>
                </button>
              {/if}
            </div>
            {#if removing === d.id}
              <div class="w-confirm" role="alertdialog" aria-labelledby={`rmp-${d.id}`}>
                <div class="msg"><b id={`rmp-${d.id}`}>Remove “{d.name}”?</b>It can't reach Wren any more.</div>
                <button class="w-btn" onclick={() => (removing = null)}>Keep</button>
                <button class="w-btn danger" onclick={() => { removePhone(d.id); removing = null; }}>Remove</button>
              </div>
            {/if}
            {#if menu === d.id}
              <div class="w-menu" role="menu" aria-label={`${d.name} actions`}>
                <button role="menuitem" onclick={() => { menu = null; renaming = d.id; newName = d.name; }}>{@render svg(ICON.pen, 15)}Rename</button>
                {#if view.passkey_lock && d.passkey}
                  <button role="menuitem" title="Forget this phone's passkey; it sets up a new one next time" onclick={() => { menu = null; resetPasskey(d.id); }}>{@render svg(ICON.face, 15)}Reset Face ID</button>
                {/if}
                <div class="sep" role="separator"></div>
                <button role="menuitem" class="del" onclick={() => { menu = null; removing = d.id; }}>{@render svg(ICON.trash, 15)}Remove…</button>
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  {:else}
    <div class="w-card">
      <div class="w-srow">
        <span class="w-ico">{@render svg(ICON.key)}</span>
        <div class="t">
          <b>Authenticator code</b>
          <small>
            Every phone types the 6-digit code from Google Authenticator, Microsoft Authenticator or a similar app when it pairs, and when it comes back with the Wren id.
            {view.totp ? '' : ' Not set up yet: the first phone that connects sets it up, or set it up here.'}
          </small>
        </div>
        {#if view.totp && !totpSetup}
          <span class="w-chip ok">On</span>
          <button class="w-btn" onclick={beginTotp} title="Use a new authenticator entry (the old one stops working)">Set up again…</button>
        {:else if !totpSetup}
          <button class="w-btn" onclick={beginTotp}>Set up…</button>
        {/if}
      </div>
      {#if totpSetup}
        <div class="w-srow top">
          <div class="code small" aria-label="QR code for your authenticator app">{@html totpSetup.svg}</div>
          <div class="steps">
            <ol class="w-steps">
              <li><span>In your authenticator app, add an account and scan this code.</span></li>
              <li><span>Or type this key: <code class="secret">{totpSetup.secret}</code></span></li>
              <li>
                <span>
                  Type the 6-digit code the app shows:
                  <span class="btnrow">
                    <input
                      class="otp"
                      bind:value={totpCode}
                      inputmode="numeric"
                      autocomplete="one-time-code"
                      maxlength="7"
                      placeholder="123456"
                      aria-label="6-digit code"
                      onkeydown={(e) => e.key === 'Enter' && finishTotp()}
                    />
                    <button class="w-btn primary" disabled={totpBusy || totpCode.replace(/\s/g, '').length !== 6} onclick={finishTotp}>{view.totp ? 'Replace' : 'Turn on'}</button>
                    <button class="w-btn" onclick={() => (totpSetup = null)}>Cancel</button>
                  </span>
                </span>
              </li>
            </ol>
            {#if totpError}<p class="w-err" role="alert">{totpError}</p>{/if}
            <p class="w-note">{view.totp ? 'The old entry in your authenticator app stops working; delete it there afterwards.' : 'Keep the app: phones need its code to pair and to come back.'}</p>
          </div>
        </div>
      {/if}
      <div class="w-srow">
        <span class="w-ico">{@render svg(ICON.phone)}</span>
        <div class="t">
          <b>Reconnect with the Wren id</b>
          <small>
            A phone that forgot Wren gets back in with the Wren id or name, then the code or Face ID. Turns off by itself after 10 wrong codes in a day.
            {#if view.reconnect_off_at && !view.reconnect}
              <span class="offnote">{@render svg(ICON.warn, 13)} Turned off by itself {new Date(view.reconnect_off_at).toLocaleString([], { weekday: 'short', hour: 'numeric', minute: '2-digit' })} after 10 wrong codes.</span>
            {/if}
          </small>
        </div>
        <Switch checked={view.reconnect} label="Reconnect with the Wren id" onchange={(v) => setReconnect(v)} />
      </div>
      <div class="w-srow">
        <span class="w-ico">{@render svg(ICON.face)}</span>
        <div class="t">
          <b>Ask for Face ID when Wren opens on the phone</b>
          <small>Also after 5 minutes away. Phones that set up Face ID use it to come back with the Wren id too; the code always works as well.</small>
        </div>
        <Switch checked={view.passkey_lock} label="Ask for Face ID when Wren opens on the phone" onchange={(v) => setPasskeyLock(v)} />
      </div>
    </div>
    {#if totpError && !totpSetup}<p class="w-err" role="alert">{totpError}</p>{/if}
  {/if}
</TabWindow>

<style>
  .hero { display: flex; align-items: center; gap: 14px; padding: 16px; border: 1px solid var(--border); border-radius: 12px; }
  .ring { width: 42px; height: 42px; border-radius: 50%; display: grid; place-items: center; flex: none; background: var(--surface-2); color: var(--muted); }
  .ring.ok { background: color-mix(in srgb, var(--ok) 14%, var(--surface)); color: var(--ok); }
  .ring.wait { background: var(--warn-bg); color: color-mix(in srgb, var(--status-warning) 55%, var(--text)); }
  .ring.bad { background: var(--danger-bg); color: var(--danger); }
  .hero .t { flex: 1; min-width: 0; }
  .hero b { display: block; font-size: 15px; font-weight: 650; }
  .hero small { color: var(--muted); font-size: 12.5px; }
  .qrbox { display: flex; gap: 20px; align-items: flex-start; flex-wrap: wrap; padding: 18px; border: 1px solid var(--border); border-radius: 12px; }
  .code { background: #fff; border-radius: 12px; padding: 8px; line-height: 0; flex: none; }
  .code :global(svg) { width: 184px; height: 184px; }
  .code.small :global(svg) { width: 132px; height: 132px; }
  .steps { flex: 1; min-width: 220px; }
  .timer { display: flex; align-items: center; gap: 6px; margin: 14px 0 0; font-size: 12px; color: var(--muted); }
  .btnrow { display: flex; gap: 8px; margin-top: 10px; flex-wrap: wrap; align-items: center; }
  .rename { display: flex; gap: 6px; align-items: center; }
  .rename input, .otp {
    height: 30px; padding: 0 9px; border: 1px solid var(--border); border-radius: 8px;
    background: var(--surface); color: var(--text); font: inherit;
  }
  .rename input { flex: 1; min-width: 0; border-color: var(--accent); font-weight: 600; }
  .otp { width: 10ch; font-family: var(--mono); letter-spacing: 0.12em; }
  .secret { user-select: all; overflow-wrap: anywhere; font-size: 12px; }
  .rename input[maxlength="32"] { font-family: var(--mono); font-weight: 500; }
  .namehint { margin: 2px 0 6px; padding: 0 12px; }
  .offnote { display: flex; align-items: center; gap: 5px; margin-top: 4px; color: color-mix(in srgb, var(--status-warning) 60%, var(--text)); }
</style>
