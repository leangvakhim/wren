<script lang="ts">
  import { onMount } from 'svelte';
  import type { Uploaded } from '../../src/lib/remoteTypes';
  import {
    cliRows,
    EMAIL_RE,
    FACES,
    FEEDBACK_MAX_CHARS,
    FEEDBACK_MAX_FILES,
    FEEDBACK_MAX_MB,
    feedbackFileOk,
    KINDS,
    type Diagnostics,
    type FeedbackKind,
  } from '../../src/lib/feedbackRules';
  import { link, request, standalone, upload } from './link.svelte';
  import { fmtSize } from './util';

  let { onback }: { onback: () => void } = $props();

  // Kept while the page is open, so a failed send can be retried.
  let kind = $state<FeedbackKind>('bug');
  let rating = $state<number | null>(null);
  let message = $state('');
  let email = $state('');
  let includeDiagnostics = $state(true);
  let files = $state<{ name: string; size: number; progress: number; done: Uploaded | null; error: string }[]>([]);
  let diag = $state<Diagnostics | null>(null);
  let sending = $state(false);
  let error = $state('');
  let fileError = $state('');
  let sent = $state(false);

  /** "iPhone · Safari": which phone and browser, for the technical info. */
  function device(): string {
    const ua = navigator.userAgent;
    const ipad = /iPad/.test(ua) || (/Macintosh/.test(ua) && navigator.maxTouchPoints > 1);
    const os = /iPhone/.test(ua) ? 'iPhone' : ipad ? 'iPad' : /Android/.test(ua) ? 'Android' : /Windows/.test(ua) ? 'Windows' : /Mac/.test(ua) ? 'Mac' : /Linux/.test(ua) ? 'Linux' : 'unknown';
    const browser = /EdgA?\/|EdgiOS/.test(ua) ? 'Edge' : /FxiOS|Firefox\//.test(ua) ? 'Firefox' : /CriOS|Chrome\//.test(ua) ? 'Chrome' : /Safari\//.test(ua) ? 'Safari' : 'browser';
    return `${os} · ${browser}${standalone() ? ' (Home Screen app)' : ''}`;
  }
  const thisPhone = device();

  onMount(() => {
    request<Diagnostics>({ op: 'feedback_info' })
      .then((d) => (diag = d))
      .catch(() => {});
  });

  const placeholder = $derived(KINDS.find((k) => k.value === kind)?.placeholder ?? '');
  const emailBad = $derived(email.trim() !== '' && !EMAIL_RE.test(email.trim()));
  const tooLong = $derived(message.length > FEEDBACK_MAX_CHARS);
  const uploading = $derived(files.some((f) => !f.done && !f.error));
  const total = $derived(files.reduce((n, f) => n + (f.error ? 0 : f.size), 0));
  const canSend = $derived(!sending && !uploading && message.trim() !== '' && !emailBad && !tooLong && link.stage === 'ready');

  function pickFiles(e: Event) {
    const list = [...((e.target as HTMLInputElement).files ?? [])];
    (e.target as HTMLInputElement).value = '';
    fileError = '';
    for (const f of list.slice(0, FEEDBACK_MAX_FILES - files.length)) {
      const name = f.name || 'photo.jpg';
      if (total + f.size > FEEDBACK_MAX_MB * 1024 * 1024) {
        fileError = `The files would be larger than ${FEEDBACK_MAX_MB} MB together.`;
        break;
      }
      if (!feedbackFileOk(name, f.type || '')) {
        fileError = `"${name}" can't be sent with feedback. Attach photos (PNG, JPEG, GIF, WebP), PDFs, text or zip files.`;
        continue;
      }
      files.push({ name, size: f.size, progress: 0, done: null, error: '' });
      const item = files[files.length - 1];
      upload(f, (p) => (item.progress = p))
        .then((u) => {
          if (feedbackFileOk(u.name, u.mime)) item.done = u;
          else item.error = "This kind of file can't be sent with feedback.";
        })
        .catch((err) => (item.error = (err as Error).message));
    }
  }

  async function send() {
    if (!canSend) return;
    sending = true;
    error = '';
    try {
      await request(
        {
          op: 'feedback',
          kind,
          rating,
          message,
          email: email.trim(),
          includeDiagnostics,
          files: files.flatMap((f) => (f.done ? [f.done] : [])),
          device: thisPhone,
        },
        120_000,
      );
      sent = true;
      kind = 'bug';
      rating = null;
      message = '';
      email = '';
      files = [];
      window.scrollTo(0, 0);
    } catch (e) {
      error = (e as Error).message;
    } finally {
      sending = false;
    }
  }
</script>

<header class="top chat">
  <button class="ghost icon" onclick={onback} aria-label="Back">
    <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m15 18-6-6 6-6" /></svg>
  </button>
  <div class="who"><b>Send feedback</b><small>To the maker of Wren</small></div>
</header>

<div class="pad">
  {#if sent}
    <div class="done" role="status">
      <div class="big" aria-hidden="true">🙏</div>
      <p><b>Thank you! Your feedback was sent.</b></p>
      <p class="muted small">It helps decide what the next version of Wren improves.</p>
      <div class="btns">
        <button class="primary" onclick={onback}>Done</button>
        <button class="ghost" onclick={() => (sent = false)}>Send more</button>
      </div>
    </div>
  {:else}
    <p class="muted small">What works, what doesn't, and what you'd like next. Your computer sends it for you.</p>

    <div class="kinds" role="radiogroup" aria-label="Type">
      {#each KINDS as k}
        <button role="radio" aria-checked={kind === k.value} class="ghost" class:on={kind === k.value} onclick={() => (kind = k.value)}>{k.label}</button>
      {/each}
    </div>

    <h3 id="ph-rate">How do you like Wren so far? <small class="muted">(optional)</small></h3>
    <div class="faces" role="group" aria-labelledby="ph-rate">
      {#each FACES as f}
        <button class="face" class:on={rating === f.value} aria-pressed={rating === f.value} aria-label={`${f.value} of 5: ${f.label}`} onclick={() => (rating = rating === f.value ? null : f.value)}>{f.face}</button>
      {/each}
    </div>

    <label class="field">
      <span>Message</span>
      <textarea bind:value={message} rows="6" {placeholder} aria-invalid={tooLong}></textarea>
    </label>
    {#if message.length > FEEDBACK_MAX_CHARS - 1000}<p class="small" class:err={tooLong}>{message.length.toLocaleString()} / {FEEDBACK_MAX_CHARS.toLocaleString()}</p>{/if}

    <div class="atts">
      {#each files as f, i (i)}
        <span class="fchip" class:bad={!!f.error} title={f.error || f.name}>
          <span class="fname">{f.name}</span>
          <small>{f.error ? 'failed' : f.done ? fmtSize(f.size) : `${Math.round(f.progress * 100)}%`}</small>
          <button class="x" aria-label={`Remove ${f.name}`} onclick={() => files.splice(i, 1)}>×</button>
        </span>
      {/each}
      {#if files.length < FEEDBACK_MAX_FILES}
        <label class="ghost addfile">
          <input type="file" multiple accept="image/png,image/jpeg,image/gif,image/webp,application/pdf,.txt,.log,.md,.csv,.json,.zip" onchange={pickFiles} />
          + Screenshot or file
        </label>
      {/if}
    </div>
    <p class="muted small">Photos, PDFs, text and zip files; up to {FEEDBACK_MAX_FILES} files, {FEEDBACK_MAX_MB} MB together.</p>
    {#if fileError}<p class="err small" role="alert">{fileError}</p>{/if}

    <label class="field">
      <span>Your email, if you'd like a reply <small class="muted">(optional)</small></span>
      <input type="email" bind:value={email} placeholder="you@example.com" autocomplete="email" aria-invalid={emailBad} />
    </label>
    {#if emailBad}<p class="err small">That doesn't look like an email address.</p>{/if}

    <label class="check">
      <input type="checkbox" bind:checked={includeDiagnostics} />
      Include technical info
    </label>
    <div class="diagbox" class:off={!includeDiagnostics}>
      <div><span>Sent from</span><code>{thisPhone}</code></div>
      {#if diag}
        <div><span>Wren</span><code>{diag.app}</code></div>
        <div><span>Computer</span><code>{diag.os}</code></div>
        {#each cliRows(diag.clis) as [name, v]}
          <div><span>{name}</span>{#if v}<code>{v}</code>{:else}<i>not installed</i>{/if}</div>
        {/each}
      {:else}
        <div class="muted">Reading the computer's versions…</div>
      {/if}
    </div>
    <p class="muted small">Never your chats, folders, accounts or logins.</p>

    {#if error}<p class="err" role="alert">{error} <span class="muted">Your message is still here.</span></p>{/if}
    <button class="primary big" disabled={!canSend} onclick={send}>{sending ? 'Sending…' : 'Send feedback'}</button>
  {/if}
</div>

<style>
  .kinds { display: flex; gap: 6px; flex-wrap: wrap; margin-top: 10px; }
  .kinds button { border-radius: 999px; }
  .faces { display: flex; gap: 6px; }
  .face { flex: 1; min-height: 48px; border-radius: 12px; border: 1px solid var(--border); background: transparent; font-size: 24px; filter: grayscale(0.85); opacity: 0.7; }
  .face.on { filter: none; opacity: 1; border-color: var(--accent); background: var(--surface); }
  textarea[aria-invalid='true'], input[aria-invalid='true'] { border-color: var(--danger); }
  .check { margin-top: 14px; }
  .diagbox { border: 1px solid var(--border); border-radius: 12px; background: var(--surface); padding: 8px 12px; font-size: 13px; display: grid; gap: 4px; }
  .diagbox.off { opacity: 0.45; text-decoration: line-through; }
  .diagbox div { display: flex; gap: 10px; }
  .diagbox span { min-width: 90px; color: var(--muted); }
  .diagbox code { font-size: 12px; overflow-wrap: anywhere; }
  .diagbox i { color: var(--muted); }
  .done { text-align: center; padding: 24px 0; }
  .done .big { font-size: 44px; }
  .done .btns { justify-content: center; }
</style>
