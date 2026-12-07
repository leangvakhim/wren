<script lang="ts">
  import { onMount } from 'svelte';
  import Logo from '../../src/lib/Logo.svelte';
  import { link, request, unpair } from './link.svelte';
  import { platformAuthenticator, registerPasskey, usePasskey } from './passkey';
  import { ago } from './util';

  const lock = $derived(link.lock!);
  let code = $state('');
  let busy = $state(false);
  let error = $state('');
  /** Showing the code box instead of Face ID. */
  let useCode = $state(false);
  let canFaceId = $state(true);
  let confirmForget = $state(false);
  let codeBox: HTMLInputElement | undefined = $state();
  let keyCopied = $state(false);
  /** "Which phone is this?": the chosen paired phone ('' = a new phone). */
  let pick = $state<string | null>(null);
  let skipped = false;

  onMount(() => {
    platformAuthenticator().then((ok) => (canFaceId = ok));
  });

  // Face ID offered, but this phone has nothing browsers can use: skip it quietly.
  $effect(() => {
    if (lock.need === 'offer' && !canFaceId && !skipped) {
      skipped = true;
      request({ op: 'passkey_skip' }).catch(() => (skipped = false));
    }
  });

  // The phone whose Face ID was used is chosen already.
  $effect(() => {
    if (lock.need === 'which' && pick === null) pick = lock.via ?? (lock.phones?.length ? null : '');
  });

  // Every lock message from Wren (a new step, a new challenge, a refusal) replaces the message shown.
  $effect(() => {
    const l = link.lock;
    if (!l) return;
    error = l.error ?? '';
    if (l.need === 'code' || l.need === 'setup') useCode = true;
    if (l.need === 'reconnect') useCode = !l.creds?.length || !canFaceId;
  });

  $effect(() => {
    if ((useCode || lock.need === 'code' || lock.need === 'setup') && codeBox) codeBox.focus();
  });

  async function run(fn: () => Promise<unknown>) {
    busy = true;
    error = '';
    try {
      await fn();
    } catch (e) {
      error = (e as Error).message;
    } finally {
      busy = false;
    }
  }

  const sendCode = () =>
    run(async () => {
      const c = code.replace(/\s/g, '');
      code = '';
      await request({ op: lock.need === 'setup' ? 'totp_setup' : 'unlock_code', code: c });
      useCode = false;
    });
  const making = $derived(lock.need === 'register' || lock.need === 'offer');
  const faceId = () =>
    run(async () => {
      const r = making ? await registerPasskey(lock) : await usePasskey(lock);
      await request({ op: making ? 'passkey_register' : 'passkey_unlock', ...r });
      if (making) link.passkey = true;
    });
  const ask = () => run(() => request({ op: 'unlock_ask' }));
  const notNow = () => run(() => request({ op: 'passkey_skip' }));
  const choose = () => run(() => request({ op: 'reconnect_pick', device: pick || null }));

  async function copyKey() {
    try {
      await navigator.clipboard.writeText(lock.totp!.secret.replace(/\s/g, ''));
      keyCopied = true;
      setTimeout(() => (keyCopied = false), 2000);
    } catch {}
  }

  const title = $derived(
    ({
      code: 'Enter your code',
      setup: 'Set up your authenticator',
      register: 'Set up Face ID',
      offer: 'Use Face ID next time?',
      unlock: 'Wren is locked',
      ask: 'Wren is locked',
      asking: 'Allow on your computer',
      reconnect: 'Reconnect to Wren',
      which: 'Which phone is this?',
    })[lock.need] ?? 'Wren is locked',
  );

  // The code box keeps only digits (pasted "123 456" works too).
  function onCodeInput() {
    code = code.replace(/\D/g, '').slice(0, 6);
    if (code.length === 6 && !busy) sendCode();
  }
</script>

<div class="center intro lock">
  <div class="badge" aria-hidden="true">
    <Logo size={56} color="var(--accent-fill)" hole="var(--bg)" />
    <span class="padlock">
      <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="11" width="16" height="10" rx="2" /><path d="M8 11V7a4 4 0 0 1 8 0v4" /></svg>
    </span>
  </div>
  <h1>{title}</h1>
  {#if lock.need === 'reconnect' || lock.need === 'which'}
    <div class="found" role="status">
      <span class="dot on"></span>
      <span><small>Found</small><b>{lock.host}</b>{#if lock.wren}<small class="mono">{lock.wren}</small>{/if}</span>
    </div>
  {:else}
    <p class="host"><span class="dot on"></span>{lock.host}</p>
  {/if}

  {#if lock.need === 'setup'}
    <p>Every phone that uses Wren needs a 6-digit code from an authenticator app (Google Authenticator, Microsoft Authenticator…). With it, you can get back in even if this phone forgets Wren.</p>
    <ol class="setup">
      <li>
        <span class="n" aria-hidden="true">1</span>
        <div>
          <a class="primary addapp" href={lock.totp?.uri}>
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="11" width="16" height="10" rx="2" /><path d="M8 11V7a4 4 0 0 1 8 0v4" /></svg>
            Add to authenticator app
          </a>
        </div>
      </li>
      <li>
        <span class="n" aria-hidden="true">2</span>
        <div>
          <span>Or add it by hand with this key:</span>
          <code class="key">{lock.totp?.secret}</code>
          <button class="ghost copykey" onclick={copyKey}>{keyCopied ? '✓ Copied' : 'Copy key'}</button>
        </div>
      </li>
      <li>
        <span class="n" aria-hidden="true">3</span>
        <div><span>Type the 6-digit code it shows for <b>Wren</b>:</span></div>
      </li>
    </ol>
  {/if}

  {#if lock.need === 'which'}
    <p>Pick this phone to keep its name and notification settings, or add it as a new one.</p>
    <div class="picks" role="radiogroup" aria-label="Which phone is this?">
      {#each lock.phones ?? [] as p (p.id)}
        <button role="radio" aria-checked={pick === p.id} class="card pickrow" class:on={pick === p.id} onclick={() => (pick = p.id)}>
          <span class="title">{p.name}</span>
          <span class="sub">{p.last_seen ? `Last used ${ago(p.last_seen)}` : 'Never used'}{lock.via === p.id ? ' · its Face ID was used' : ''}</span>
        </button>
      {/each}
      <button role="radio" aria-checked={pick === ''} class="card pickrow" class:on={pick === ''} onclick={() => (pick = '')}>
        <span class="title">This is a new phone</span>
        <span class="sub">Added next to the others</span>
      </button>
    </div>
    <button class="primary big" disabled={busy || pick === null} onclick={choose}>{busy ? 'Saving…' : 'Continue'}</button>
  {:else if lock.need === 'offer'}
    <p>Get back into Wren with Face ID or fingerprint instead of typing a code. Your authenticator code keeps working too.</p>
    <button class="primary big" disabled={busy || !canFaceId} onclick={faceId}>{busy ? 'Waiting for Face ID…' : 'Set up Face ID / fingerprint'}</button>
    <button class="ghost wide" disabled={busy} onclick={notNow}>Not now</button>
  {:else if lock.need === 'asking'}
    <p>Wren on <b>{lock.host}</b> is asking whether to let this phone in. Click <b>Allow</b> there.</p>
    <div class="waiting" role="status"><span class="spin" aria-hidden="true"></span> Waiting…</div>
  {:else if lock.need === 'code' || lock.need === 'setup' || useCode}
    {#if lock.need === 'reconnect'}
      <p>Type the 6-digit code for <b>Wren</b> from your authenticator app.</p>
    {:else if lock.need !== 'setup'}<p>
      {#if lock.need === 'code' && !lock.cred}
        Open your authenticator app (Google Authenticator, Microsoft Authenticator…) and type the 6-digit code for <b>Wren</b>.
      {:else}
        Type the 6-digit code for <b>Wren</b> from your authenticator app.
      {/if}
    </p>{/if}
    <input
      class="otp"
      bind:this={codeBox}
      bind:value={code}
      oninput={onCodeInput}
      onkeydown={(e) => e.key === 'Enter' && code.length === 6 && sendCode()}
      inputmode="numeric"
      autocomplete="one-time-code"
      pattern="[0-9]*"
      maxlength="7"
      placeholder="••••••"
      aria-label="6-digit code"
      disabled={busy}
    />
    <button class="primary big" disabled={busy || code.length !== 6} onclick={sendCode}>{busy ? 'Checking…' : 'Continue'}</button>
    {#if lock.need !== 'code' && lock.need !== 'setup' && (lock.need !== 'reconnect' || (lock.creds?.length && canFaceId))}
      <button class="linklike" onclick={() => (useCode = false)}>Use Face ID instead</button>
    {/if}
  {:else if lock.need === 'reconnect'}
    <p>Unlock with Face ID or fingerprint, or type the code from your authenticator app.</p>
    <button class="primary big" disabled={busy} onclick={faceId}>{busy ? 'Waiting for Face ID…' : 'Use Face ID / fingerprint'}</button>
  {:else if lock.need === 'register'}
    <p>Wren on <b>{lock.host}</b> asks for Face ID, fingerprint or this phone's code each time you open it, and after 5 minutes away. Set it up once:</p>
    {#if !canFaceId}
      <p class="tip">This phone has no Face ID, fingerprint or screen lock that browsers can use. Turn on a screen lock in the phone's settings, then try again.</p>
    {/if}
    <button class="primary big" disabled={busy} onclick={faceId}>{busy ? 'Waiting for Face ID…' : 'Set up Face ID / fingerprint'}</button>
  {:else if lock.need === 'unlock'}
    <p>Unlock with Face ID, fingerprint or this phone's code.</p>
    <button class="primary big" disabled={busy} onclick={faceId}>{busy ? 'Waiting for Face ID…' : 'Unlock'}</button>
  {:else}
    <p>This phone needs your OK on <b>{lock.host}</b> before it can set up Face ID.</p>
  {/if}

  {#if error}<p class="err" role="alert">{error}</p>{/if}

  {#if !['asking', 'setup', 'offer', 'reconnect', 'which'].includes(lock.need)}
    <div class="other">
      {#if lock.code && lock.need !== 'code' && !useCode}
        <button class="ghost" onclick={() => (useCode = true)}>Use authenticator code</button>
      {/if}
      {#if lock.need !== 'code' || !lock.code}
        <button class={lock.need === 'ask' ? 'primary big' : 'ghost'} disabled={busy} onclick={ask}>Ask on {lock.host}</button>
      {/if}
    </div>
  {/if}

  {#if lock.need === 'reconnect' && !useCode}
    <div class="other"><button class="ghost" onclick={() => (useCode = true)}>Use authenticator code</button></div>
  {/if}

  <div class="foot">
    {#if lock.need === 'reconnect' || lock.need === 'which'}
      <button class="linklike muted" onclick={unpair}>Cancel</button>
    {:else if confirmForget}
      <p class="small">Unpair this phone? You'll need a new pairing code from Wren.</p>
      <div class="row">
        <button class="danger solid" onclick={unpair}>Unpair</button>
        <button class="ghost" onclick={() => (confirmForget = false)}>Keep</button>
      </div>
    {:else}
      <button class="linklike muted" onclick={() => (confirmForget = true)}>Not your phone? Unpair</button>
    {/if}
  </div>
</div>

<style>
  .lock { gap: 12px; padding-top: max(10vh, 24px); }
  .badge { position: relative; width: 72px; height: 72px; display: grid; place-items: center; border-radius: 22px; background: var(--surface); border: 1px solid var(--border); }
  .padlock { position: absolute; right: -8px; bottom: -8px; width: 30px; height: 30px; border-radius: 50%; display: grid; place-items: center; background: var(--accent-fill); color: #17181c; border: 3px solid var(--bg); }
  .host { display: flex; align-items: center; gap: 6px; color: var(--muted); font-size: 14px; margin: -6px 0 4px; }
  .otp { font-family: var(--mono); font-size: 28px; letter-spacing: 0.45em; text-align: center; padding: 12px 0 12px 0.45em; max-width: 260px; }
  .other { display: flex; flex-direction: column; align-items: center; gap: 8px; width: 100%; margin-top: 4px; }
  .other .ghost { width: 100%; max-width: 320px; text-align: center; }
  .foot { margin-top: auto; padding-top: 24px; display: flex; flex-direction: column; align-items: center; gap: 8px; }
  .row { display: flex; gap: 8px; }
  .waiting { display: flex; align-items: center; gap: 8px; color: var(--muted); }
  .found { display: flex; align-items: center; gap: 10px; padding: 10px 14px; border: 1px solid var(--border); border-radius: 12px; background: var(--surface); text-align: left; max-width: 100%; }
  .found > span:last-child { display: flex; flex-direction: column; min-width: 0; }
  .found b { overflow-wrap: anywhere; }
  .found small { color: var(--muted); font-size: 12px; }
  .mono { font-family: var(--mono); }
  .setup { list-style: none; text-align: left; width: 100%; padding: 0; margin: 4px 0 0; display: flex; flex-direction: column; gap: 14px; }
  .setup li { display: flex; gap: 12px; align-items: flex-start; }
  .setup li > div { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 8px; padding-top: 3px; }
  .setup .n { flex: none; width: 26px; height: 26px; border-radius: 50%; display: grid; place-items: center; background: var(--surface-2); color: var(--muted); font-size: 13px; font-weight: 700; }
  .copykey { align-self: flex-start; min-height: 36px; padding: 6px 12px; }
  .addapp { display: flex; align-items: center; justify-content: center; gap: 8px; text-decoration: none; margin-top: -3px; }
  .key { display: block; font-family: var(--mono); font-size: 14px; letter-spacing: 0.04em; background: var(--surface-2); border-radius: 8px; padding: 8px 10px; overflow-wrap: anywhere; user-select: all; }
  .picks { display: flex; flex-direction: column; gap: 8px; width: 100%; }
  .pickrow { gap: 2px; }
  .pickrow.on { border-color: var(--accent-fill); box-shadow: 0 0 0 1px var(--accent-fill); }
  .wide { width: 100%; max-width: 320px; }
  .spin { width: 16px; height: 16px; border-radius: 50%; border: 2px solid var(--border); border-top-color: var(--accent-fill); animation: spin 0.8s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  @media (prefers-reduced-motion: reduce) { .spin { animation: none; } }
</style>
