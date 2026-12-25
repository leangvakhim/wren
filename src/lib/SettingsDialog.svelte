<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import Logo from './Logo.svelte';
  import Switch from './Switch.svelte';
  import ModelsSettings from './ModelsSettings.svelte';
  import TabWindow, { type WinTab } from './TabWindow.svelte';
  import { ICON } from './winIcons';
  import { saveSettings, settings, type OnLimit } from './settings.svelte';
  import { checkForUpdate, updater } from './updater.svelte';
  import { notifyState, testNotification } from './notify.svelte';
  import { openFeedback } from './feedback.svelte';
  import { disable as disableAutostart, enable as enableAutostart, isEnabled as autostartEnabled } from '@tauri-apps/plugin-autostart';
  import { PROVIDERS, type Provider } from './types';

  let {
    open = $bindable(false),
    tab = $bindable('general'),
    installed,
    onopenprivacy,
  }: { open: boolean; tab?: string; installed: Partial<Record<Provider, string | null>>; onopenprivacy?: () => void } = $props();

  const TABS: WinTab[] = [
    { key: 'general', label: 'General', icon: ICON.gauge },
    { key: 'models', label: 'Models', icon: '<path d="M12 3 4 7.5v9L12 21l8-4.5v-9z"/><path d="M4 7.5 12 12l8-4.5M12 12v9"/>' },
    { key: 'notifications', label: 'Notifications', icon: ICON.bell },
    { key: 'privacy', label: 'Privacy', icon: ICON.shield },
    { key: 'start', label: 'Start & updates', icon: ICON.refresh },
    { key: 'feedback', label: 'Feedback', icon: ICON.chat },
    { key: 'reset', label: 'Reset Wren', icon: ICON.reset, danger: true, gap: true },
  ];
  // Leaving the Reset tab forgets a half-done confirm.
  $effect(() => {
    if (tab !== 'reset') confirmReset = false;
  });

  const OPTIONS: { value: OnLimit; label: string; hint: string }[] = [
    { value: 'switch', label: 'Continue with another AI', hint: 'Moves the conversation to the next AI below, with a recap, and carries on.' },
    { value: 'wait', label: 'Wait and continue', hint: 'Waits for the limit to reset, then sends your last message again.' },
    { value: 'off', label: 'Just tell me', hint: 'Shows the limit in the pane and does nothing else.' },
  ];

  const EDITORS = [
    ['auto', 'The first one found'],
    ['vscode', 'VS Code'],
    ['cursor', 'Cursor'],
    ['windsurf', 'Windsurf'],
    ['zed', 'Zed'],
    ['sublime', 'Sublime Text'],
    ['system', "The computer's text editor"],
  ];

  const NOTIFY_KINDS = [
    { key: 'approval', label: 'An AI needs your approval', hint: 'Also a plan ready to start, or a pane paused for 10 minutes.' },
    { key: 'question', label: 'An AI asks you something', hint: '' },
    { key: 'done', label: 'A task is done', hint: 'With the first line of the answer.' },
    { key: 'problems', label: 'Something went wrong', hint: 'Errors, limits and stopped AIs.' },
  ] as const;

  const SYSTEM_SETTINGS = navigator.userAgent.includes('Mac')
    ? 'System Settings → Notifications → Wren'
    : navigator.userAgent.includes('Windows')
      ? 'Settings → System → Notifications → Wren'
      : "your desktop's notification settings";

  let testState = $state<'idle' | 'sent' | 'failed'>('idle');
  async function sendTest() {
    testState = (await testNotification()) ? 'sent' : 'failed';
  }

  // ---- Open at login ----
  let atLogin = $state(false);
  let atLoginError = $state<string | null>(null);
  function onOpen() {
    autostartEnabled().then((v) => (atLogin = v)).catch(() => {});
  }
  async function setAtLogin(on: boolean) {
    atLoginError = null;
    try {
      await (on ? enableAutostart() : disableAutostart());
      atLogin = await autostartEnabled();
    } catch (e) {
      atLogin = !on;
      atLoginError = String(e);
    }
  }

  // ---- Reset Wren ----
  let confirmReset = $state(false);
  let resetting = $state(false);
  let resetError = $state<string | null>(null);

  async function resetWren() {
    resetting = true;
    resetError = null;
    try {
      // Wren's own saved settings in this window (layout, theme, limits, ...).
      localStorage.clear();
      sessionStorage.clear();
      await invoke('reset_wren'); // deletes Wren's data and restarts Wren
    } catch (e) {
      resetError = String(e);
      resetting = false;
    }
  }

  const COLOR: Record<Provider, string> = { claude: 'var(--series-claude)', codex: 'var(--series-codex)', antigravity: 'var(--series-antigravity)' };

  const HEAD: Record<string, { heading: string; line: string; info?: string[] }> = {
    general: {
      heading: 'When an account runs out',
      line: 'What Wren does when a pane hits its usage limit.',
      info: [
        'Wren never switches between accounts of the same AI by itself, because the AI companies treat that as getting around their limits. You can still pick another account yourself in the pane.',
        'Waiting only works while Wren is open.',
      ],
    },
    models: { heading: 'Models', line: 'The models in the menu of each chat, and what new chats start with.' },
    notifications: {
      heading: 'Notifications',
      line: 'Only while Wren is in the background.',
      info: [
        'Coming back to Wren makes the pane that notified you the active one.',
        'This is saved on this computer only, so everyone on your team chooses their own.',
      ],
    },
    privacy: { heading: 'Privacy', line: 'Where your chats are kept.' },
    start: { heading: 'Start & updates', line: 'How Wren opens and stays up to date.' },
    feedback: { heading: 'Feedback', line: "Tell the maker of Wren what works and what doesn't." },
    reset: { heading: 'Reset Wren', line: 'Start over as a new user on this computer.' },
  };

  function move(i: number, d: number) {
    const o = settings.fallbackOrder;
    const j = i + d;
    if (j < 0 || j >= o.length) return;
    [o[i], o[j]] = [o[j], o[i]];
    saveSettings();
  }
</script>

<TabWindow
  bind:open
  bind:tab
  id="set"
  title="Settings"
  tabs={TABS}
  foot="Settings are saved on this computer only."
  heading={HEAD[tab].heading}
  line={HEAD[tab].line}
  info={HEAD[tab].info ?? []}
  busy={() => resetting}
  onopen={onOpen}
  oncancel={() => (confirmReset ? ((confirmReset = false), true) : false)}
>
  {#if tab === 'general'}
    <div class="w-choices" role="radiogroup" aria-label="When an account runs out">
      {#each OPTIONS as o}
        <button
          class="w-choice"
          role="radio"
          aria-checked={settings.onLimit === o.value}
          onclick={() => { settings.onLimit = o.value; saveSettings(); }}
        >
          <span class="dot" aria-hidden="true"></span>
          <span><b>{o.label}</b><small>{o.hint}</small></span>
        </button>
      {/each}
    </div>

    {#if settings.onLimit === 'switch'}
      <div class="w-label">Order to try</div>
      <div class="w-card">
        <ol class="order">
          {#each settings.fallbackOrder as p, i (p)}
            <li>
              <span class="n">{i + 1}</span>
              <span class="w-mark" style={`--c: ${COLOR[p]}`}></span>
              <span class="nm">{PROVIDERS[p].label}</span>
              {#if installed[p] === null}<span class="w-chip">Not installed · skipped</span>{/if}
              <button class="w-icon sm" aria-label={`Move ${PROVIDERS[p].label} up`} disabled={i === 0} onclick={() => move(i, -1)}>
                <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html ICON.up}</svg>
              </button>
              <button class="w-icon sm" aria-label={`Move ${PROVIDERS[p].label} down`} disabled={i === settings.fallbackOrder.length - 1} onclick={() => move(i, 1)}>
                <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html ICON.down}</svg>
              </button>
            </li>
          {/each}
        </ol>
      </div>
      <div class="w-card">
        <div class="w-srow">
          <div class="t"><b>If no other AI is available, wait</b><small>Waits for the reset and continues, like “Wait and continue”.</small></div>
          <Switch bind:checked={settings.waitIfNoOther} label="If no other AI is available, wait" onchange={saveSettings} />
        </div>
      </div>
    {/if}
    <div class="w-label">Saving tokens</div>
    <div class="w-card">
      <div class="w-srow">
        <div class="t">
          <b>Lean project memory</b>
          <small>The AIs keep project notes in small files in .wren/memory/ and read only the ones a task needs, and run only the tests for what they changed. New projects get the starter files; projects with one big CLAUDE.md / AGENTS.md or large test files offer to split them.</small>
        </div>
        <Switch bind:checked={settings.leanMemory} label="Lean project memory" onchange={saveSettings} />
      </div>
    </div>
    <div class="w-label">Code changes</div>
    <div class="w-card">
      <div class="w-srow">
        <div class="t"><b>Open files in</b><small>“Open in my editor” in the block with the code changes.</small></div>
        <select aria-label="Code editor" bind:value={settings.editor} onchange={saveSettings}>
          {#each EDITORS as [v, l]}<option value={v}>{l}</option>{/each}
        </select>
      </div>
    </div>
  {:else if tab === 'models'}
    <ModelsSettings />
  {:else if tab === 'notifications'}
    <div class="w-card">
      <div class="w-srow">
        <div class="t"><b>Allow notifications</b></div>
        <Switch bind:checked={settings.notify.enabled} label="Allow notifications" onchange={saveSettings} />
      </div>
    </div>
    <div class="w-label">Tell me when</div>
    <div class="w-card">
      {#each NOTIFY_KINDS as k}
        <div class="w-srow" class:off={!settings.notify.enabled}>
          <div class="t"><b>{k.label}</b>{#if k.hint}<small>{k.hint}</small>{/if}</div>
          <Switch bind:checked={settings.notify[k.key]} label={k.label} disabled={!settings.notify.enabled} onchange={saveSettings} />
        </div>
      {/each}
    </div>
    <div class="w-card">
      <div class="w-srow" class:off={!settings.notify.enabled}>
        <div class="t"><b>Play a sound</b></div>
        <Switch bind:checked={settings.notify.sound} label="Play a sound" disabled={!settings.notify.enabled} onchange={saveSettings} />
      </div>
    </div>
    <div class="testrow">
      <button class="w-btn" disabled={!settings.notify.enabled} onclick={sendTest}>Send a test notification</button>
      <span role="status">{#if testState === 'sent'}Sent. If nothing appeared, check {SYSTEM_SETTINGS}.{/if}</span>
    </div>
    {#if notifyState.blocked}
      <p class="w-err" role="alert">Notifications are blocked for Wren. To turn them back on, open {SYSTEM_SETTINGS}.</p>
    {:else if notifyState.error}
      <p class="w-err" role="alert">Couldn't show a notification: {notifyState.error}</p>
    {/if}
  {:else if tab === 'privacy'}
    <div class="w-card">
      <div class="w-srow">
        <div class="t"><b>Keep Codex chats only in Wren</b><small>Codex doesn't save them in its own history or the Codex app.</small></div>
        <Switch bind:checked={settings.codexPrivate} label="Keep Codex chats only in Wren" onchange={saveSettings} />
      </div>
    </div>
    <p class="w-note">
      When Codex has to start again in the middle of a chat, Wren gives it the earlier messages from its own copy: Codex then remembers what
      was said, but not the full output of commands it ran before. Applies the next time a pane starts Codex. Chats Wren made earlier stay in
      Codex's history.
    </p>
    {#if onopenprivacy}
      <div class="w-aside">
        <span>What Wren keeps on this computer, what it turns off, and how to opt out of model training.</span>
        <button class="w-btn" onclick={() => { open = false; onopenprivacy?.(); }}>
          Open Privacy
          <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html ICON.ext}</svg>
        </button>
      </div>
    {/if}
  {:else if tab === 'start'}
    <div class="w-card">
      <div class="w-srow">
        <div class="t"><b>Open Wren when I log in</b><small>After a restart Wren opens by itself and the phone link reconnects.</small></div>
        <Switch checked={atLogin} label="Open Wren when I log in" onchange={setAtLogin} />
      </div>
    </div>
    {#if atLoginError}<p class="w-err" role="alert">{atLoginError}</p>{/if}
    <div class="w-label">Updates</div>
    <div class="w-card">
      <div class="w-srow">
        <div class="w-ico" class:ok={updater.phase === 'latest'}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html updater.phase === 'latest' ? ICON.check : ICON.refresh}</svg>
        </div>
        <div class="t">
          <b>Wren {updater.current || '…'}</b>
          <small role="status">
            {#if updater.available}Version {updater.available.version} is ready: use “Update available” at the top.
            {:else if updater.phase === 'checking'}Checking…
            {:else if updater.phase === 'latest'}You have the latest version.
            {:else if updater.phase === 'error'}Couldn't check: {updater.error}
            {:else}Checks when Wren starts and every 6 hours.{/if}
          </small>
        </div>
        <button class="w-btn" disabled={updater.phase === 'checking' || updater.phase === 'downloading' || updater.phase === 'installing'} onclick={() => checkForUpdate(false)}>
          {updater.phase === 'checking' ? 'Checking…' : 'Check for updates'}
        </button>
      </div>
    </div>
  {:else if tab === 'feedback'}
    <div class="w-empty">
      <Logo size={52} color="var(--accent-fill)" hole="var(--surface)" />
      <h4>Found a bug, or missing something?</h4>
      <p>Your feedback goes straight to the person who makes Wren and helps decide what the next version improves.</p>
      <div class="acts">
        <button class="w-btn primary" onclick={() => { open = false; openFeedback(); }}>
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html ICON.chat}</svg>
          Send feedback…
        </button>
      </div>
    </div>
  {:else}
    <div class="danger-card">
      <h4>Delete everything Wren keeps here</h4>
      <p>Wren then restarts as if it was just installed. This can't be undone.</p>
      <dl>
        <dt>Deleted</dt><dd>All accounts in Wren, conversations, attachments, usage history and settings</dd>
        <dt>Signed out</dt><dd>Accounts you added in Wren, first</dd>
        <dt>Kept</dt><dd>The <code>claude</code>, <code>codex</code> and <code>agy</code> logins you use in Terminal, and your project files (including research reports)</dd>
      </dl>
      {#if confirmReset}
        <div class="w-confirm" role="alertdialog" aria-labelledby="reset-q">
          <div class="msg"><b id="reset-q">Reset Wren now?</b>Everything above is deleted, then Wren restarts.</div>
          <button class="w-btn" disabled={resetting} onclick={() => (confirmReset = false)}>Cancel</button>
          <button class="w-btn danger" disabled={resetting} onclick={resetWren}>{resetting ? 'Resetting…' : 'Delete everything and restart'}</button>
        </div>
      {:else}
        <button class="w-btn dangerline" onclick={() => (confirmReset = true)}>Reset Wren…</button>
      {/if}
      {#if resetError}<p class="w-err" role="alert">{resetError}</p>{/if}
    </div>
  {/if}
</TabWindow>

<style>
  .order { list-style: none; margin: 0; padding: 0; }
  .order li { display: flex; align-items: center; gap: 10px; padding: 9px 10px 9px 14px; font-size: 13.5px; }
  .order li + li { border-top: 1px solid var(--border); }
  .n { width: 18px; color: var(--muted); font-size: 12px; font-variant-numeric: tabular-nums; }
  .nm { flex: 1; min-width: 0; }
  .testrow { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; margin-top: 14px; font-size: 12.5px; color: var(--muted); }
  .danger-card { border: 1px solid color-mix(in srgb, var(--danger) 35%, var(--border)); border-radius: 12px; padding: 16px; }
  .danger-card h4 { margin: 0 0 4px; font-size: 14px; }
  .danger-card > p { margin: 0; color: var(--muted); font-size: 12.5px; }
  dl { display: grid; grid-template-columns: auto 1fr; gap: 6px 14px; margin: 12px 0 14px; font-size: 12.5px; }
  dt { color: var(--muted); }
  dd { margin: 0; }
  .danger-card .w-confirm { margin: 0; }
</style>
