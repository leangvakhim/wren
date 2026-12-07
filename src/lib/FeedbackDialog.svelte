<script lang="ts">
  import { outsideClose } from './outsideClose';
  import { invoke } from '@tauri-apps/api/core';
  import { tick } from 'svelte';
  import Logo from './Logo.svelte';
  import Switch from './Switch.svelte';
  import { ICON } from './winIcons';
  import { open as openDialog } from '@tauri-apps/plugin-dialog';
  import {
    cliRows,
    clearDraft,
    draft,
    EMAIL_RE,
    FACES,
    FEEDBACK_MAX_CHARS,
    FEEDBACK_MAX_FILES,
    FEEDBACK_MAX_MB,
    feedback,
    feedbackFileOk,
    KINDS,
    loadDiagnostics,
    sendDraft,
    type Diagnostics,
  } from './feedback.svelte';
  import type { Attachment } from './types';

  let dlg: HTMLDialogElement | undefined = $state();
  let diag = $state<Diagnostics | null>(null);
  let diagError = $state(false);
  let sending = $state(false);
  let error = $state<string | null>(null);
  let fileError = $state<string | null>(null);
  let sent = $state(false);
  let dragging = $state(false);
  let box: HTMLTextAreaElement | undefined = $state();
  /** Two steps: 1 = type, message and rating; 2 = files, email and technical info. */
  let step = $state<1 | 2>(1);
  let diagOpen = $state(false);
  const MOD = navigator.userAgent.includes('Mac') ? '⌘' : 'Ctrl+';

  $effect(() => {
    if (!dlg) return;
    if (feedback.open && !dlg.open) {
      dlg.showModal();
      sent = false;
      step = 1;
      diagOpen = false;
      error = null;
      fileError = null;
      diagError = false;
      loadDiagnostics()
        .then((d) => (diag = d))
        .catch(() => (diagError = true));
      tick().then(() => box?.focus());
    }
    if (!feedback.open && dlg.open) dlg.close();
  });

  const placeholder = $derived(KINDS.find((k) => k.value === draft.kind)?.placeholder ?? '');
  const totalBytes = $derived(draft.files.reduce((n, f) => n + f.size, 0));
  const emailBad = $derived(draft.email.trim() !== '' && !EMAIL_RE.test(draft.email.trim()));
  const tooLong = $derived(draft.message.length > FEEDBACK_MAX_CHARS);
  const canContinue = $derived(draft.message.trim() !== '' && !tooLong);
  const canSend = $derived(!sending && canContinue && !emailBad);

  const fmtSize = (n: number) => (n < 1024 * 1024 ? `${Math.max(1, Math.round(n / 1024))} KB` : `${(n / 1024 / 1024).toFixed(1)} MB`);

  function admit(a: Attachment): boolean {
    if (!feedbackFileOk(a.name, a.mime)) {
      fileError = `"${a.name}" can't be sent with feedback. Attach pictures, PDFs, text files (txt, log, md, csv, json) or zip files.`;
      return false;
    }
    if (totalBytes + a.size > FEEDBACK_MAX_MB * 1024 * 1024) {
      fileError = `The files would be larger than ${FEEDBACK_MAX_MB} MB together. Leave one out, or make the screenshot smaller.`;
      return false;
    }
    draft.files.push(a);
    return true;
  }

  function roomFor(n: number): boolean {
    fileError = null;
    if (draft.files.length + n > FEEDBACK_MAX_FILES) {
      fileError = `At most ${FEEDBACK_MAX_FILES} files.`;
      return false;
    }
    return true;
  }

  async function addBlobs(files: File[]) {
    if (!files.length || !roomFor(files.length)) return;
    for (const f of files) {
      const name = f.name || (f.type.startsWith('image/') ? `screenshot.${f.type.split('/')[1] || 'png'}` : 'pasted-file');
      if (f.size > FEEDBACK_MAX_MB * 1024 * 1024) {
        fileError = `"${name}" is larger than ${FEEDBACK_MAX_MB} MB.`;
        continue;
      }
      try {
        const bytes = new Uint8Array(await f.arrayBuffer());
        admit(await invoke<Attachment>('attach_bytes', bytes, { headers: { 'x-file-name': encodeURIComponent(name) } }));
      } catch (e) {
        fileError = String(e);
      }
    }
  }

  async function pickFiles() {
    const picked = await openDialog({
      multiple: true,
      directory: false,
      title: 'Attach to your feedback',
      filters: [{ name: 'Pictures, PDFs, text and zip files', extensions: ['png', 'jpg', 'jpeg', 'gif', 'webp', 'pdf', 'txt', 'log', 'md', 'csv', 'json', 'zip'] }],
    });
    const paths = Array.isArray(picked) ? picked : picked ? [picked] : [];
    if (!paths.length || !roomFor(paths.length)) return;
    for (const p of paths) {
      try {
        admit(await invoke<Attachment>('attach_file', { path: p }));
      } catch (e) {
        fileError = String(e);
      }
    }
  }

  function onPaste(e: ClipboardEvent) {
    const files = [...(e.clipboardData?.files ?? [])];
    if (!files.length) return; // text pastes as usual
    e.preventDefault();
    addBlobs(files);
  }

  function onDrop(e: DragEvent) {
    e.preventDefault();
    dragging = false;
    addBlobs([...(e.dataTransfer?.files ?? [])]);
  }

  function setRating(n: number) {
    draft.rating = draft.rating === n ? null : n;
  }

  async function send() {
    if (!canSend) return;
    sending = true;
    error = null;
    try {
      await sendDraft();
      clearDraft();
      sent = true;
    } catch (e) {
      error = String(e);
    } finally {
      sending = false;
    }
  }

  function another() {
    sent = false;
    step = 1;
    tick().then(() => box?.focus());
  }

  function next() {
    if (!canContinue) return;
    step = 2;
  }

  function back() {
    step = 1;
    tick().then(() => box?.focus());
  }

  /** ⌘/Ctrl+Enter: Continue on step 1, Send on step 2. */
  function onKey(e: KeyboardEvent) {
    if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !sent) {
      e.preventDefault();
      if (step === 1) next();
      else send();
    }
  }
</script>

<svelte:window onkeydown={(e) => feedback.open && onKey(e)} />

{#snippet svg(path: string, size = 15)}
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html path}</svg>
{/snippet}

<dialog
  bind:this={dlg}
  use:outsideClose={() => sending}
  class:dragging
  onclose={() => (feedback.open = false)}
  oncancel={(e) => sending && e.preventDefault()}
  onpaste={onPaste}
  ondragover={(e) => { e.preventDefault(); dragging = true; }}
  ondragleave={(e) => { if (e.target === dlg) dragging = false; }}
  ondrop={onDrop}
  aria-labelledby="fb-title"
>
  <div class="head">
    <h2 id="fb-title">Send feedback</h2>
    {#if !sent}
      <span class="stepper" aria-label={`Step ${step} of 2`}><i class="on"></i><i class:on={step === 2}></i><span aria-hidden="true">{step} of 2</span></span>
    {/if}
    <button class="w-icon" disabled={sending} onclick={() => (feedback.open = false)} aria-label="Close">{@render svg('<path d="M6 6l12 12M18 6 6 18"/>', 16)}</button>
  </div>

  {#if sent}
    <div class="done" role="status">
      <Logo size={60} color="var(--accent-fill)" hole="var(--surface)" />
      <h3>Thank you!</h3>
      <p>Your feedback went straight to the person who makes Wren. It helps decide what the next version improves.</p>
      <div class="acts">
        <button class="w-btn primary" onclick={() => (feedback.open = false)}>Close</button>
        <button class="w-btn" onclick={another}>Send more feedback</button>
      </div>
    </div>
  {:else if step === 1}
    <div class="body">
      <span class="label" id="fb-kind">What's it about?</span>
      <div class="kinds" role="radiogroup" aria-labelledby="fb-kind">
        {#each KINDS as k}
          <button class="kind" role="radio" aria-checked={draft.kind === k.value} onclick={() => (draft.kind = k.value)}>
            {#if k.value === 'bug'}
              {@render svg('<rect x="8" y="6" width="8" height="14" rx="4"/><path d="M19 7l-3 2M5 7l3 2M19 19l-3-2M5 19l3-2M20 13h-4M4 13h4M10 4l1 2M14 4l-1 2"/>')}
            {:else if k.value === 'idea'}
              {@render svg('<path d="M9 18h6M10 22h4M12 2a7 7 0 0 0-4 12.7V17h8v-2.3A7 7 0 0 0 12 2z"/>')}
            {:else}
              {@render svg(ICON.chat)}
            {/if}
            {k.label}
          </button>
        {/each}
      </div>

      <label class="label" for="fb-msg">Your message</label>
      <textarea id="fb-msg" bind:this={box} bind:value={draft.message} {placeholder} rows="6" aria-invalid={tooLong}></textarea>
      {#if draft.message.length > FEEDBACK_MAX_CHARS - 1000}
        <p class="count" class:bad={tooLong}>{draft.message.length.toLocaleString()} / {FEEDBACK_MAX_CHARS.toLocaleString()} characters</p>
      {/if}

      <span class="label" id="fb-rate">How do you like Wren so far? <small>(optional)</small></span>
      <div class="faces" role="group" aria-labelledby="fb-rate">
        {#each FACES as f}
          <button
            class="face"
            aria-pressed={draft.rating === f.value}
            aria-label={`${f.value} of 5: ${f.label}`}
            title={f.label}
            onclick={() => setRating(f.value)}>{f.face}</button>
        {/each}
      </div>
      {#if fileError}<p class="w-err" role="alert">{fileError}</p>{/if}
    </div>
    <div class="foot">
      <small>
        {draft.files.length ? `${draft.files.length} file${draft.files.length === 1 ? '' : 's'} attached · ` : ''}Next: screenshots, email and technical info
      </small>
      <span class="sp"></span>
      <button class="w-btn primary lg" disabled={!canContinue} onclick={next} title={`Continue (${MOD}Enter)`}>
        Continue {@render svg('<path d="m9 6 6 6-6 6"/>', 14)}
      </button>
    </div>
  {:else}
    <div class="body">
      <span class="label">Screenshots or files <small>(optional)</small></span>
      <div class="drop">
        {@render svg('<path d="M21.4 11.1l-9.2 9.2a6 6 0 0 1-8.5-8.5l9.2-9.2a4 4 0 0 1 5.7 5.7l-9.2 9.2a2 2 0 0 1-2.8-2.8l8.5-8.5"/>', 20)}
        <span>
          Paste ({MOD}V) or drop a screenshot here, or
          <button class="w-btn sm" disabled={draft.files.length >= FEEDBACK_MAX_FILES} onclick={pickFiles}>Choose files…</button>
        </span>
        <small>Pictures, PDFs, text and zip files · up to {FEEDBACK_MAX_FILES} files, {FEEDBACK_MAX_MB} MB together</small>
      </div>
      {#if draft.files.length}
        <div class="files">
          {#each draft.files as f, i (f.path)}
            <span class="file">
              {#if f.preview}<img src={f.preview} alt="" />{:else}<span class="tag">{(f.name.split('.').pop() ?? 'file').slice(0, 4)}</span>{/if}
              <span class="fname" title={f.name}>{f.name}</span>
              <small>{fmtSize(f.size)}</small>
              <button class="w-icon sm" aria-label={`Remove ${f.name}`} onclick={() => draft.files.splice(i, 1)}>{@render svg('<path d="M6 6l12 12M18 6 6 18"/>', 13)}</button>
            </span>
          {/each}
        </div>
      {/if}
      {#if fileError}<p class="w-err" role="alert">{fileError}</p>{/if}

      <label class="label" for="fb-email">Your email, if you'd like a reply <small>(optional)</small></label>
      <input id="fb-email" type="email" bind:value={draft.email} placeholder="you@example.com" autocomplete="email" aria-invalid={emailBad} />
      {#if emailBad}<p class="w-err">That doesn't look like an email address.</p>{/if}

      <div class="disclosure" class:open={diagOpen}>
        <div class="dtop">
          <button class="expand" onclick={() => (diagOpen = !diagOpen)} aria-expanded={diagOpen} aria-controls="fb-diag">
            <span class="chev">{@render svg('<path d="m9 6 6 6-6 6"/>', 14)}</span>
            <span>Technical info <small>· {draft.includeDiagnostics ? 'Wren, system and CLI versions' : 'not included'}</small></span>
          </button>
          <Switch bind:checked={draft.includeDiagnostics} label="Include technical info" />
        </div>
        {#if diagOpen}
          <div id="fb-diag" class="diagbox" class:off={!draft.includeDiagnostics}>
            {#if diag}
              <dl>
                <dt>Wren</dt><dd><code>{diag.app}</code></dd>
                <dt>System</dt><dd><code>{diag.os}</code></dd>
                {#each cliRows(diag.clis) as [name, v]}
                  <dt>{name}</dt><dd>{#if v}<code>{v}</code>{:else}<i>not installed</i>{/if}</dd>
                {/each}
              </dl>
            {:else if diagError}
              <p>Couldn't read the versions on this computer.</p>
            {:else}
              <p>Reading versions…</p>
            {/if}
            <p class="never">{draft.includeDiagnostics ? "This is everything that's added." : 'Nothing technical is added.'} Never your chats, folders, accounts or logins.</p>
          </div>
        {/if}
      </div>

      {#if error}<p class="w-err" role="alert">{error} Your message is still here.</p>{/if}
    </div>
    <div class="foot">
      <button class="w-btn lg" disabled={sending} onclick={back}>{@render svg('<path d="m15 6-6 6 6 6"/>', 14)} Back</button>
      <span class="sp"></span>
      <small class="private">Sent privately to the maker of Wren</small>
      <button class="w-btn primary lg" disabled={!canSend} onclick={send} title={`Send (${MOD}Enter)`}>{sending ? 'Sending…' : 'Send feedback'}</button>
    </div>
  {/if}
</dialog>

<style>
  dialog {
    width: min(560px, calc(100vw - 40px));
    max-height: calc(100vh - 60px);
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 14px;
    background: var(--surface);
    color: var(--text);
    box-shadow: 0 24px 60px rgb(0 0 0 / 0.18), 0 2px 8px rgb(0 0 0 / 0.08);
  }
  dialog[open] { display: flex; flex-direction: column; }
  dialog.dragging { outline: 2px dashed var(--accent); outline-offset: -6px; }
  dialog::backdrop { background: rgb(0 0 0 / 0.45); }
  .head { display: flex; align-items: center; gap: 10px; padding: 18px 16px 6px 24px; }
  h2 { flex: 1; margin: 0; font-size: 17px; font-weight: 650; letter-spacing: -0.01em; }
  .stepper { display: flex; align-items: center; gap: 6px; color: var(--muted); font-size: 12px; }
  .stepper i { width: 22px; height: 4px; border-radius: 999px; background: var(--grid); display: inline-block; }
  .stepper i.on { background: var(--accent-fill); }
  .stepper span { margin-left: 4px; }
  .body { padding: 6px 24px 4px; overflow-y: auto; min-height: 0; }
  .label { display: block; font-size: 12px; font-weight: 600; margin: 16px 0 6px; }
  .label:first-child { margin-top: 6px; }
  .label small { font-weight: 400; color: var(--muted); }
  .kinds { display: grid; grid-template-columns: repeat(3, 1fr); background: var(--surface-2); border: 1px solid var(--border); border-radius: 10px; padding: 3px; }
  .kind {
    display: flex; align-items: center; justify-content: center; gap: 7px; height: 32px; border: 0; border-radius: 7px;
    background: transparent; color: var(--muted); font: inherit; font-size: 13px; cursor: pointer;
  }
  .kind[aria-checked='true'] { background: var(--surface); color: var(--text); font-weight: 600; box-shadow: 0 1px 2px rgb(0 0 0 / 0.12); }
  textarea, input[type='email'] {
    width: 100%; font: inherit; font-size: 14px; color: var(--text); background: var(--surface);
    border: 1px solid var(--border); border-radius: 10px;
  }
  textarea { min-height: 150px; max-height: 40vh; resize: vertical; padding: 10px 12px; line-height: 1.5; }
  input[type='email'] { height: 36px; padding: 0 12px; }
  textarea:focus, input[type='email']:focus { outline: 2px solid var(--accent); outline-offset: -1px; border-color: transparent; }
  textarea[aria-invalid='true'], input[aria-invalid='true'] { border-color: var(--danger); }
  .count { margin: 4px 0 0; font-size: 12px; color: var(--muted); text-align: right; }
  .count.bad { color: var(--danger); }
  .faces { display: flex; gap: 6px; }
  .face {
    width: 40px; height: 40px; border-radius: 10px; border: 1px solid var(--border); background: var(--surface);
    font-size: 20px; line-height: 1; cursor: pointer; filter: grayscale(0.7); opacity: 0.8; transition: transform 0.1s;
  }
  .face:hover { filter: none; opacity: 1; transform: scale(1.06); }
  .face[aria-pressed='true'] { filter: none; opacity: 1; border-color: var(--accent); box-shadow: inset 0 0 0 1px var(--accent); background: color-mix(in srgb, var(--accent-fill) 8%, var(--surface)); }
  .drop {
    display: flex; flex-direction: column; align-items: center; gap: 6px; padding: 16px; text-align: center;
    border: 1.5px dashed var(--border); border-radius: 12px; color: var(--muted); font-size: 12.5px;
  }
  .drop span { display: inline-flex; align-items: center; gap: 6px; flex-wrap: wrap; justify-content: center; }
  .w-btn.sm { height: 26px; padding: 0 9px; font-size: 12.5px; }
  .files { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 8px; }
  .file { display: inline-flex; align-items: center; gap: 7px; max-width: 100%; padding: 3px 3px 3px 4px; border: 1px solid var(--border); border-radius: 8px; font-size: 12px; background: var(--surface-2); }
  .file img { width: 26px; height: 26px; object-fit: cover; border-radius: 5px; }
  .tag { font-size: 10px; text-transform: uppercase; font-weight: 700; color: var(--muted); border: 1px solid var(--border); border-radius: 4px; padding: 2px 4px; }
  .fname { max-width: 180px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .file small { color: var(--muted); }
  .disclosure { margin-top: 16px; border: 1px solid var(--border); border-radius: 12px; }
  .dtop { display: flex; align-items: center; gap: 10px; padding: 10px 12px; }
  .expand { flex: 1; display: flex; align-items: center; gap: 8px; border: 0; background: transparent; color: var(--text); text-align: left; padding: 0; font: inherit; font-size: 13px; cursor: pointer; }
  .expand small { color: var(--muted); }
  .chev { display: inline-flex; color: var(--muted); transition: transform 0.15s; }
  .disclosure.open .chev { transform: rotate(90deg); }
  .diagbox { padding: 0 14px 12px 34px; font-size: 12px; }
  .diagbox.off dl { opacity: 0.45; text-decoration: line-through; }
  .diagbox dl { margin: 0; display: grid; grid-template-columns: auto 1fr; gap: 4px 14px; }
  .diagbox dt { color: var(--muted); }
  .diagbox dd { margin: 0; min-width: 0; }
  .diagbox code { font-family: var(--mono); font-size: 11.5px; overflow-wrap: anywhere; }
  .diagbox i { color: var(--muted); }
  .diagbox p { margin: 0; color: var(--muted); }
  .diagbox .never { margin-top: 8px; }
  .foot { display: flex; align-items: center; gap: 10px; padding: 14px 24px 18px; margin-top: 16px; border-top: 1px solid var(--border); }
  .foot small { color: var(--muted); font-size: 11.5px; }
  .sp { flex: 1; }
  .done { padding: 26px 30px 26px; text-align: center; }
  .done h3 { margin: 10px 0 4px; font-size: 16px; }
  .done p { margin: 0 auto; max-width: 340px; color: var(--muted); font-size: 13px; line-height: 1.5; }
  .acts { display: flex; gap: 8px; justify-content: center; margin-top: 18px; }
  @media (max-width: 520px) { .private { display: none; } }
  @media (prefers-reduced-motion: reduce) { .face { transition: none; } .face:hover { transform: none; } .chev { transition: none; } }
</style>
