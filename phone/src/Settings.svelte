<script lang="ts">
  import { isIOS, link, pushSupported, request, setPush, standalone, unpair } from './link.svelte';
  import { setThemePref, themePref, type ThemePref } from './theme';

  let { onback, onfeedback }: { onback: () => void; onfeedback: () => void } = $props();

  const KINDS = [
    { key: 'approval', label: 'Needs your approval' },
    { key: 'question', label: 'Asks you a question' },
    { key: 'done', label: 'Task done' },
    { key: 'problems', label: 'Problems (errors, out of usage)' },
  ];
  let kinds = $state<string[]>(link.pushKinds.length ? [...link.pushKinds] : KINDS.map((k) => k.key));
  let on = $state(link.pushKinds.length > 0);
  let saving = $state(false);
  let error = $state('');
  let saved = $state(false);
  let confirmForget = $state(false);
  let idCopied = $state(false);
  let faceError = $state('');

  async function copyId() {
    if (!link.wren) return;
    try {
      await navigator.clipboard.writeText(link.wren.code);
      idCopied = true;
      setTimeout(() => (idCopied = false), 2000);
    } catch {}
  }

  async function setUpFace() {
    faceError = '';
    try {
      // Wren shows the Face ID step (the lock screen) right away.
      await request({ op: 'face_setup' });
    } catch (e) {
      faceError = (e as Error).message;
    }
  }

  async function save(enable: boolean) {
    saving = true;
    error = '';
    saved = false;
    try {
      await setPush(enable ? kinds : []);
      on = enable;
      saved = true;
    } catch (e) {
      error = (e as Error).message;
    } finally {
      saving = false;
    }
  }

  const needsHomeScreen = $derived(isIOS() && !standalone());

  let theme = $state<ThemePref>(themePref());
  const THEMES: { key: ThemePref; label: string }[] = [
    { key: 'system', label: 'System' },
    { key: 'light', label: 'Light' },
    { key: 'dark', label: 'Dark' },
  ];
  function pickTheme(t: ThemePref) {
    theme = t;
    setThemePref(t);
  }
</script>

<header class="top chat">
  <button class="ghost icon" onclick={onback} aria-label="Back">
    <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m15 18-6-6 6-6" /></svg>
  </button>
  <div class="who"><b>Settings</b><small>{link.host}{link.version ? ` · Wren ${link.version}` : ''}</small></div>
</header>

<div class="pad">
  <h3 id="appearance">Appearance</h3>
  <div class="seg3" role="radiogroup" aria-labelledby="appearance">
    {#each THEMES as t (t.key)}
      <button role="radio" aria-checked={theme === t.key} class:on={theme === t.key} onclick={() => pickTheme(t.key)}>
        <span class={`swatch ${t.key}`} aria-hidden="true"></span>
        {t.label}
      </button>
    {/each}
  </div>
  <p class="muted small">{theme === 'system' ? "Follows this phone's light / dark setting." : 'Only on this phone.'}</p>

  <h3>Notifications on this phone</h3>
  {#if needsHomeScreen}
    <p class="tip">On iPhone, notifications only work in the Home Screen app. Tap Share → <b>Add to Home Screen</b>, open Wren from there, and pair it (Wren → Phone → Copy link, then paste it).</p>
  {:else if !pushSupported()}
    <p class="muted">This browser can't receive notifications from a web page.</p>
  {:else}
    <p class="muted small">Sent by your computer when a pane needs you, while this page isn't open.</p>
    {#each KINDS as k}
      <label class="check">
        <input type="checkbox" value={k.key} bind:group={kinds} />
        {k.label}
      </label>
    {/each}
    <div class="btns">
      <button class="primary" disabled={saving || !kinds.length} onclick={() => save(true)}>{on ? 'Save' : 'Turn on'}</button>
      {#if on}<button class="ghost" disabled={saving} onclick={() => save(false)}>Turn off</button>{/if}
    </div>
    {#if saved}<p class="ok small">✓ Saved</p>{/if}
    {#if error}<p class="err" role="alert">{error}</p>{/if}
  {/if}

  {#if link.wren}
    <h3>Getting back in</h3>
    <p class="muted small">If this phone ever forgets Wren (cleared data, a new browser), open this page, tap <b>Reconnect with your Wren id</b> and type the id or the name, then your authenticator code{link.passkey ? ' or Face ID' : ''}.</p>
    <div class="idcard card">
      <span class="muted small">Wren id</span>
      <span class="idrow"><code>{link.wren.code}</code><button class="ghost" onclick={copyId}>{idCopied ? '✓ Copied' : 'Copy'}</button></span>
      {#if link.wren.name}<span class="muted small">Name: <code>{link.wren.name}</code></span>{/if}
    </div>
    {#if !link.passkey}
      <button class="ghost" onclick={setUpFace}>Set up Face ID / fingerprint…</button>
      {#if faceError}<p class="err" role="alert">{faceError}</p>{/if}
    {:else}
      <p class="ok small">✓ Face ID / fingerprint is set up on this phone.</p>
    {/if}
  {/if}

  <h3>Feedback</h3>
  <p class="muted small">Found a bug, missing something, or like how it works? Tell the maker of Wren.</p>
  <button class="ghost" onclick={onfeedback}>Send feedback…</button>

  <h3>This phone</h3>
  <p class="muted small">Paired with {link.host || 'your computer'}. Messages are end-to-end encrypted; the relay can't read them.</p>
  {#if confirmForget}
    <p>Unpair this phone? You'll need a new pairing code from Wren. (Also remove it in Wren → Phone.)</p>
    <div class="btns">
      <button class="danger solid" onclick={unpair}>Unpair</button>
      <button class="ghost" onclick={() => (confirmForget = false)}>Keep</button>
    </div>
  {:else}
    <button class="ghost" onclick={() => (confirmForget = true)}>Unpair this phone…</button>
  {/if}
</div>

<style>
  .idcard { gap: 4px; margin-bottom: 10px; }
  .idrow { display: flex; align-items: center; gap: 8px; }
  .idrow code { flex: 1; min-width: 0; font-family: var(--mono); font-size: 15px; overflow-wrap: anywhere; user-select: all; }
  .seg3 { display: grid; grid-template-columns: repeat(3, 1fr); gap: 3px; padding: 3px; background: var(--surface-2); border-radius: 12px; }
  .seg3 button { border: 0; background: transparent; border-radius: 9px; min-height: 64px; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 6px; color: var(--muted); font-size: 14px; }
  .seg3 button.on { background: var(--surface); color: var(--text); font-weight: 600; box-shadow: 0 1px 2px rgb(0 0 0 / 0.12); }
  .swatch { width: 30px; height: 20px; border-radius: 6px; border: 1px solid var(--border); }
  .swatch.light { background: #f6f6f3; }
  .swatch.dark { background: #111216; }
  .swatch.system { background: linear-gradient(135deg, #f6f6f3 50%, #111216 50%); }
  .seg3 button.on .swatch { box-shadow: 0 0 0 2px var(--accent-fill); }
</style>
