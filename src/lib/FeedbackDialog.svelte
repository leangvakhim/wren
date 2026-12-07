<script lang="ts">
  import { outsideClose } from './outsideClose';
  import { invoke } from '@tauri-apps/api/core';
  import { tick } from 'svelte';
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
  const MOD = navigator.userAgent.includes('Mac') ? '⌘' : 'Ctrl+';

  $effect(() => {
    if (!dlg) return;
    if (feedback.open && !dlg.open) {
      dlg.showModal();
      sent = false;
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
  const canSend = $derived(!sending && draft.message.trim() !== '' && !emailBad && !tooLong);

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
    tick().then(() => box?.focus());
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      send();
    }
  }
</script>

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
    <button class="ghost" disabled={sending} onclick={() => (feedback.open = false)}>Close</button>
  </div>

  {#if sent}
    <div class="done" role="status">
      <div class="big" aria-hidden="true">🙏</div>
      <p><b>Thank you! Your feedback was sent.</b></p>
      <p class="muted">It goes straight to the person who makes Wren and helps decide what the next version improves.</p>
      <div class="row center">
        <button class="primary" onclick={() => (feedback.open = false)}>Close</button>
        <button class="ghost" onclick={another}>Send more feedback</button>
      </div>
    </div>
  {:else}
    <p class="intro">Tell the maker of Wren what works, what doesn't, and what you'd like next.</p>

    <fieldset class="kinds">
      <legend class="sr">Type</legend>
      {#each KINDS as k}
        <label class="kind" class:on={draft.kind === k.value}>
          <input type="radio" name="fb-kind" value={k.value} bind:group={draft.kind} />
          {#if k.value === 'bug'}
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="8" y="6" width="8" height="14" rx="4" /><path d="M19 7l-3 2M5 7l3 2M19 19l-3-2M5 19l3-2M20 13h-4M4 13h4M10 4l1 2M14 4l-1 2" /></svg>
          {:else if k.value === 'idea'}
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 18h6M10 22h4M12 2a7 7 0 0 0-4 12.7V17h8v-2.3A7 7 0 0 0 12 2z" /></svg>
          {:else}
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 12a8 8 0 0 1-11.6 7.1L4 20l1-4.6A8 8 0 1 1 21 12z" /></svg>
          {/if}
          {k.label}
        </label>
      {/each}
    </fieldset>

    <div class="rating">
      <span id="fb-rate">How do you like Wren so far? <small>(optional)</small></span>
      <div class="faces" role="group" aria-labelledby="fb-rate">
        {#each FACES as f}
          <button
            class="face"
            class:on={draft.rating === f.value}
            aria-pressed={draft.rating === f.value}
            aria-label={`${f.value} of 5: ${f.label}`}
            title={f.label}
            onclick={() => setRating(f.value)}>{f.face}</button>
        {/each}
      </div>
    </div>

    <label class="field">
      <span class="sr">Message</span>
      <textarea bind:this={box} bind:value={draft.message} {placeholder} rows="6" onkeydown={onKey} aria-invalid={tooLong}></textarea>
    </label>
    {#if draft.message.length > FEEDBACK_MAX_CHARS - 1000}
      <p class="count" class:bad={tooLong}>{draft.message.length.toLocaleString()} / {FEEDBACK_MAX_CHARS.toLocaleString()} characters</p>
    {/if}

    <div class="files">
      {#each draft.files as f, i (f.path)}
        <span class="file">
          {#if f.preview}<img src={f.preview} alt="" />{:else}<span class="tag">{(f.name.split('.').pop() ?? 'file').slice(0, 4)}</span>{/if}
          <span class="fname" title={f.name}>{f.name}</span>
          <small>{fmtSize(f.size)}</small>
          <button class="x" aria-label={`Remove ${f.name}`} onclick={() => draft.files.splice(i, 1)}>×</button>
        </span>
      {/each}
      {#if draft.files.length < FEEDBACK_MAX_FILES}
        <button class="ghost add" onclick={pickFiles}>
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21.4 11.1l-9.2 9.2a6 6 0 0 1-8.5-8.5l9.2-9.2a4 4 0 0 1 5.7 5.7l-9.2 9.2a2 2 0 0 1-2.8-2.8l8.5-8.5" /></svg>
          Add screenshot or file…
        </button>
      {/if}
    </div>
    <p class="hint">Paste ({MOD}V) or drop a screenshot here. Pictures, PDFs, text and zip files; up to {FEEDBACK_MAX_FILES} files, {FEEDBACK_MAX_MB} MB together.</p>
    {#if fileError}<p class="err" role="alert">{fileError}</p>{/if}

    <label class="field">
      <span>Your email, if you'd like a reply <small>(optional)</small></span>
      <input type="email" bind:value={draft.email} placeholder="you@example.com" autocomplete="email" aria-invalid={emailBad} />
    </label>
    {#if emailBad}<p class="err">That doesn't look like an email address.</p>{/if}

    <div class="diag">
      <label class="check">
        <input type="checkbox" bind:checked={draft.includeDiagnostics} />
        <span>Include technical info</span>
      </label>
      <div class="diagbox" class:off={!draft.includeDiagnostics}>
        {#if diag}
          <ul>
            <li><span>Wren</span><code>{diag.app}</code></li>
            <li><span>System</span><code>{diag.os}</code></li>
            {#each cliRows(diag.clis) as [name, v]}
              <li><span>{name}</span>{#if v}<code>{v}</code>{:else}<i>not installed</i>{/if}</li>
            {/each}
          </ul>
        {:else if diagError}
          <p class="muted">Couldn't read the versions on this computer.</p>
        {:else}
          <p class="muted">Reading versions…</p>
        {/if}
      </div>
      <p class="hint">
        {draft.includeDiagnostics ? "This is everything that's added." : 'Nothing technical is added.'} Never your chats, folders, accounts or logins.
      </p>
    </div>

    {#if error}<p class="err box" role="alert">{error} <span class="muted">Your message is still here.</span></p>{/if}

    <div class="foot">
      <p class="hint">Sent privately to the maker of Wren through wren.leangvakhim.com.</p>
      <button class="primary" disabled={!canSend} onclick={send} title={`Send (${MOD}Enter)`}>{sending ? 'Sending…' : 'Send feedback'}</button>
    </div>
  {/if}
</dialog>

<style>
  dialog {
    width: min(560px, calc(100vw - 40px));
    max-height: calc(100vh - 40px);
    border: 1px solid var(--border);
    border-radius: 14px;
    background: var(--surface);
    color: var(--text);
    padding: 18px 20px;
  }
  dialog.dragging { outline: 2px dashed var(--accent); outline-offset: -6px; }
  dialog::backdrop { background: rgb(0 0 0 / 0.45); }
  .head { display: flex; align-items: center; justify-content: space-between; }
  h2 { margin: 0; font-size: 18px; }
  .intro { margin: 6px 0 12px; font-size: 13px; color: var(--muted); line-height: 1.5; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
  fieldset { border: 0; margin: 0; padding: 0; }
  .kinds { display: flex; gap: 6px; flex-wrap: wrap; }
  .kind {
    display: inline-flex; align-items: center; gap: 6px;
    padding: 6px 12px; border: 1px solid var(--border); border-radius: 999px;
    font-size: 13px; cursor: pointer; color: var(--muted);
  }
  .kind input { position: absolute; opacity: 0; pointer-events: none; }
  .kind:has(input:focus-visible) { outline: 2px solid var(--accent); outline-offset: 1px; }
  .kind.on { border-color: var(--accent); color: var(--text); background: var(--surface-2); }
  .rating { display: flex; align-items: center; justify-content: space-between; gap: 10px; flex-wrap: wrap; margin: 14px 0 10px; font-size: 13px; }
  .rating small, .field small { color: var(--muted); }
  .faces { display: flex; gap: 4px; }
  .face {
    width: 36px; height: 36px; border-radius: 10px; border: 1px solid transparent;
    background: transparent; font-size: 20px; line-height: 1; cursor: pointer;
    filter: grayscale(0.85); opacity: 0.7; transition: transform 0.1s, filter 0.1s, opacity 0.1s;
  }
  .face:hover { filter: none; opacity: 1; transform: scale(1.08); }
  .face.on { filter: none; opacity: 1; border-color: var(--accent); background: var(--surface-2); }
  @media (prefers-reduced-motion: reduce) { .face { transition: none; } .face:hover { transform: none; } }
  .field { display: flex; flex-direction: column; gap: 4px; font-size: 13px; margin-top: 10px; }
  textarea, input[type='email'] {
    width: 100%; box-sizing: border-box; font: inherit; font-size: 14px; color: var(--text);
    background: var(--bg); border: 1px solid var(--border); border-radius: 10px; padding: 8px 10px;
  }
  textarea { resize: vertical; min-height: 110px; max-height: 40vh; line-height: 1.45; }
  textarea[aria-invalid='true'], input[aria-invalid='true'] { border-color: var(--danger); }
  .count { margin: 4px 0 0; font-size: 12px; color: var(--muted); text-align: right; }
  .count.bad { color: var(--danger); }
  .files { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 10px; align-items: center; }
  .file {
    display: inline-flex; align-items: center; gap: 6px; max-width: 100%;
    border: 1px solid var(--border); border-radius: 8px; padding: 3px 4px 3px 4px; font-size: 12px; background: var(--surface-2);
  }
  .file img { width: 28px; height: 28px; object-fit: cover; border-radius: 5px; }
  .tag { font-size: 10px; text-transform: uppercase; font-weight: 700; color: var(--muted); border: 1px solid var(--border); border-radius: 4px; padding: 2px 4px; }
  .fname { max-width: 180px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .file small { color: var(--muted); }
  .x { border: 0; background: transparent; color: var(--muted); font-size: 16px; line-height: 1; cursor: pointer; padding: 0 4px; }
  .x:hover { color: var(--text); }
  .add { font-size: 13px; }
  .hint { margin: 6px 0 0; font-size: 12px; color: var(--muted); line-height: 1.5; }
  .diag { margin-top: 14px; border-top: 1px solid var(--border); padding-top: 10px; }
  .check { display: flex; gap: 8px; align-items: center; font-size: 13px; cursor: pointer; }
  .diagbox { margin-top: 6px; border: 1px solid var(--border); border-radius: 10px; background: var(--surface-2); padding: 6px 10px; font-size: 12px; }
  .diagbox.off { opacity: 0.45; text-decoration: line-through; }
  .diagbox ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 3px; }
  .diagbox li { display: flex; gap: 10px; }
  .diagbox li span { min-width: 92px; color: var(--muted); }
  .diagbox code { font-family: var(--mono); font-size: 11.5px; overflow-wrap: anywhere; }
  .diagbox i { color: var(--muted); }
  .diagbox p { margin: 0; }
  .muted { color: var(--muted); }
  .err { color: var(--danger); font-size: 12px; margin: 6px 0 0; }
  .err.box { background: var(--danger-bg); border-radius: 8px; padding: 8px 10px; font-size: 13px; margin-top: 12px; }
  .foot { display: flex; align-items: center; justify-content: space-between; gap: 12px; margin-top: 14px; }
  .foot .hint { margin: 0; }
  .foot .primary { flex: none; padding: 8px 16px; font-weight: 600; }
  .primary:disabled { opacity: 0.55; cursor: default; }
  .done { text-align: center; padding: 18px 6px 6px; }
  .done .big { font-size: 40px; }
  .done p { margin: 6px 0; font-size: 14px; line-height: 1.5; }
  .row { display: flex; gap: 8px; margin-top: 14px; }
  .row.center { justify-content: center; }
</style>
