<script lang="ts">
  import { onMount } from 'svelte';
  import Logo from '../../src/lib/Logo.svelte';
  import { link, request, unpair } from './link.svelte';
  import { platformAuthenticator, registerPasskey, usePasskey } from './passkey';

  const lock = $derived(link.lock!);
  let code = $state('');
  let busy = $state(false);
  let error = $state('');
  /** Showing the code box instead of Face ID. */
  let useCode = $state(false);
  let canFaceId = $state(true);
  let confirmForget = $state(false);
  let codeBox: HTMLInputElement | undefined = $state();

  onMount(() => {
    platformAuthenticator().then((ok) => (canFaceId = ok));
  });

  // Every lock message from Wren (a new step, a new challenge, a refusal) replaces the message shown.
  $effect(() => {
    const l = link.lock;
    if (!l) return;
    error = l.error ?? '';
    if (l.need === 'code') useCode = true;
  });

  $effect(() => {
    if ((useCode || lock.need === 'code') && codeBox) codeBox.focus();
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
      await request({ op: 'unlock_code', code: code.replace(/\s/g, '') });
      code = '';
      useCode = false;
    });
  const faceId = () =>
    run(async () => {
      const r = lock.need === 'register' ? await registerPasskey(lock) : await usePasskey(lock);
      await request({ op: lock.need === 'register' ? 'passkey_register' : 'passkey_unlock', ...r });
    });
  const ask = () => run(() => request({ op: 'unlock_ask' }));

  const title = $derived(
    ({
      code: 'Enter your code',
      register: 'Set up Face ID',
      unlock: 'Wren is locked',
      ask: 'Wren is locked',
      asking: 'Allow on your computer',
    })[lock.need],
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
  <p class="host"><span class="dot on"></span>{lock.host}</p>

  {#if lock.need === 'asking'}
    <p>Wren on <b>{lock.host}</b> is asking whether to let this phone in. Click <b>Allow</b> there.</p>
    <div class="waiting" role="status"><span class="spin" aria-hidden="true"></span> Waiting…</div>
  {:else if lock.need === 'code' || useCode}
    <p>
      {#if lock.need === 'code' && !lock.cred}
        Open your authenticator app (Google Authenticator, Microsoft Authenticator…) and type the 6-digit code for <b>Wren</b>.
      {:else}
        Type the 6-digit code for <b>Wren</b> from your authenticator app.
      {/if}
    </p>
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
    {#if lock.need !== 'code'}
      <button class="linklike" onclick={() => (useCode = false)}>Back to Face ID</button>
    {/if}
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

  {#if lock.need !== 'asking'}
    <div class="other">
      {#if lock.code && lock.need !== 'code' && !useCode}
        <button class="ghost" onclick={() => (useCode = true)}>Use authenticator code</button>
      {/if}
      {#if lock.need !== 'code' || !lock.code}
        <button class={lock.need === 'ask' ? 'primary big' : 'ghost'} disabled={busy} onclick={ask}>Ask on {lock.host}</button>
      {/if}
    </div>
  {/if}

  <div class="foot">
    {#if confirmForget}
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
  .spin { width: 16px; height: 16px; border-radius: 50%; border: 2px solid var(--border); border-top-color: var(--accent-fill); animation: spin 0.8s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  @media (prefers-reduced-motion: reduce) { .spin { animation: none; } }
</style>
