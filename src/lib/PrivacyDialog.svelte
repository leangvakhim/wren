<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import LoginSheet from './LoginSheet.svelte';
  import TabWindow, { type WinTab } from './TabWindow.svelte';
  import { accounts, findAccount } from './accounts.svelte';
  import { settings } from './settings.svelte';
  import { copyText } from './markdown';
  import { ICON } from './winIcons';
  import type { Account, Provider } from './types';

  let { open = $bindable(false), installed }: { open: boolean; installed: Partial<Record<Provider, string | null>> } = $props();

  let tab = $state('computer');
  let dataFolder = $state('');
  let agySettings = $state<Account | null>(null);
  let copied = $state(false);
  let revealError = $state<string | null>(null);

  const agyInstalled = $derived(installed.antigravity != null);
  const TABS = $derived<WinTab[]>([
    { key: 'computer', label: 'On this computer', icon: ICON.laptop },
    {
      key: 'off',
      label: 'Turned off',
      icon: ICON.toggle,
      att: agyInstalled ? 'warn' : '',
      attLabel: 'Antigravity needs one switch inside agy',
    },
    { key: 'training', label: 'Model training', icon: ICON.school },
  ]);

  const HEAD: Record<string, { heading: string; line: string }> = {
    computer: { heading: 'What stays on your computer', line: 'Wren has no server that sees your work.' },
    off: { heading: 'Turned off by Wren', line: "Telemetry and feedback in each AI's CLI." },
    training: { heading: 'Model training', line: "Set this once on each AI's website, for every account." },
  };

  function onOpen() {
    revealError = null;
    invoke<string>('data_folder').then((d) => (dataFolder = d)).catch(() => {});
  }

  const agyAccount = $derived(findAccount(accounts.activeAgy ?? '') ?? findAccount('default-agy') ?? null);
  function openAgySettings() {
    agySettings = agyAccount;
  }

  async function copyFolder() {
    copied = await copyText(dataFolder);
    setTimeout(() => (copied = false), 1800);
  }

  async function reveal() {
    revealError = null;
    try {
      await invoke('reveal_data_folder');
    } catch (e) {
      revealError = String(e);
    }
  }

  const TRAINING = [
    { label: 'Claude', color: 'var(--series-claude)', where: 'claude.ai', path: ['Settings', 'Privacy', 'Help improve Claude: off'] },
    { label: 'ChatGPT / Codex', color: 'var(--series-codex)', where: 'chatgpt.com', path: ['Settings', 'Data controls', 'Improve the model for everyone: off'] },
    { label: 'Google / Antigravity', color: 'var(--series-antigravity)', where: 'Inside agy (the switch in “Turned off”)', path: ['/config', 'Account', 'Enable Telemetry: off'] },
  ];
</script>

{#snippet icon(path: string)}
  <span class="w-ico"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html path}</svg></span>
{/snippet}

{#snippet agySheet()}
  {#if agySettings}<LoginSheet account={agySettings} purpose="settings" onclose={() => (agySettings = null)} />{/if}
{/snippet}

<TabWindow
  bind:open
  bind:tab
  id="priv"
  title="Privacy"
  tabs={TABS}
  foot="Wren never sees your passwords or tokens."
  heading={HEAD[tab].heading}
  line={HEAD[tab].line}
  sheetTitle={agySettings ? 'Antigravity settings' : ''}
  sheet={agySheet}
  onback={() => (agySettings = null)}
  busy={() => !!agySettings}
  onopen={onOpen}
  onclose={() => (agySettings = null)}
>
  {#if tab === 'computer'}
    <div class="w-card">
      <div class="w-srow top">
        {@render icon(ICON.folder)}
        <div class="t">
          <b>Your chats, settings and usage stay here</b>
          <small>Conversations (with the code lines each answer changed), settings, the accounts list and usage numbers are saved only in Wren's own folder. While a task runs, Wren also keeps a snapshot of the project there to show what changed; it's deleted when Wren starts again.</small>
          <div class="path">
            <code title={dataFolder}>{dataFolder || 'Wren app data folder'}</code>
            <button class="w-icon sm" onclick={copyFolder} disabled={!dataFolder} aria-label="Copy the folder path" title={copied ? 'Copied' : 'Copy'}>
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html copied ? ICON.check : ICON.copy}</svg>
            </button>
            <button class="w-icon sm" onclick={reveal} aria-label="Show the folder" title="Show the folder">
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html ICON.ext}</svg>
            </button>
          </div>
          {#if revealError}<p class="w-err" role="alert">{revealError}</p>{/if}
        </div>
      </div>
      <div class="w-srow top">
        {@render icon(ICON.key)}
        <div class="t"><b>Logins stay with each AI</b><small>Every CLI keeps its own sign-in on this computer. Wren never reads them.</small></div>
      </div>
      <div class="w-srow top">
        {@render icon(ICON.send)}
        <div class="t"><b>Your prompts go to the AI you chose</b><small>That's where the model runs, so your messages and the files you ask about go there.</small></div>
      </div>
      <div class="w-srow top">
        {@render icon(ICON.chat)}
        <div class="t">
          <b>Nothing goes to Wren's maker by itself</b>
          <small>Only when you send Feedback, and only what that form shows: your message, files you add, an optional email and (unless you turn it off) the Wren, system and CLI versions. Kept private at wren.leangvakhim.com.</small>
        </div>
      </div>
      <div class="w-srow top">
        {@render icon(ICON.phone)}
        <div class="t">
          <b>The phone link is end-to-end encrypted</b>
          <small>Through remote.wren.leangvakhim.com, which can't read it and stores nothing. A paired phone can read the open panes' project folders, never change them or see hidden files like .env or key files.</small>
        </div>
      </div>
      <div class="w-srow top">
        {@render icon(ICON.globe)}
        <div class="t"><b>Extra folder icons are an optional download</b><small>Only if you click Download for the Tabler icons, once from cdn.jsdelivr.net, with nothing about your work.</small></div>
      </div>
    </div>
  {:else if tab === 'off'}
    <div class="w-card">
      <div class="w-srow">
        <span class="w-ico ok"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html ICON.check}</svg></span>
        <div class="t"><b>Claude Code</b><small>Telemetry, error reports and feedback surveys are off.</small></div>
        <span class="w-chip ok">Automatic</span>
      </div>
      <div class="w-srow">
        <span class="w-ico ok"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html ICON.check}</svg></span>
        <div class="t">
          <b>Codex</b>
          <small>Analytics and feedback uploads are off{settings.codexPrivate ? ', and chats are kept only in Wren, not in Codex or the Codex app' : ''}.</small>
        </div>
        <span class="w-chip ok">Automatic</span>
      </div>
      <div class="w-srow top">
        <span class="w-ico warn"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html ICON.warn}</svg></span>
        <div class="t">
          <b>Antigravity</b>
          <small>Needs one switch inside agy, once.</small>
          <ol class="mini">
            <li>Open Antigravity settings</li>
            <li>Type <code>/config</code> and go to <b>Account</b></li>
            <li>Turn <b>Enable Telemetry</b> off</li>
          </ol>
        </div>
        <button
          class="w-btn"
          disabled={!agyInstalled || !agyAccount}
          title={!agyInstalled ? 'Antigravity isn’t installed' : !agyAccount ? 'Add an Antigravity account in Accounts first' : undefined}
          onclick={openAgySettings}>Open settings</button>
      </div>
    </div>
    <p class="w-note">Google says the Antigravity switch is also the one that stops your interactions being used to improve models.</p>
  {:else}
    <div class="w-card">
      {#each TRAINING as t}
        <div class="w-srow top">
          <span class="w-mark lead" style={`--c: ${t.color}`}></span>
          <div class="t">
            <b>{t.label}</b>
            <small>{t.where}</small>
            <div class="crumbs">
              {#each t.path as p, i}{#if i}<i aria-hidden="true">›</i>{/if}<span>{p}</span>{/each}
            </div>
          </div>
        </div>
      {/each}
    </div>
    <p class="w-note">Do this for every account you add. Menu names can change: look for the data or privacy controls.</p>
  {/if}
</TabWindow>

<style>
  .path { display: flex; align-items: center; gap: 4px; margin-top: 8px; padding: 4px 4px 4px 10px; border: 1px solid var(--border); border-radius: 8px; background: var(--surface-2); }
  .path code { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; }
  .mini { margin: 8px 0 0; padding-left: 18px; font-size: 12.5px; color: var(--muted); display: grid; gap: 3px; }
  .mini b { color: var(--text); font-weight: 600; }
  .crumbs { display: flex; flex-wrap: wrap; align-items: center; gap: 4px; margin-top: 6px; font-size: 12px; }
  .crumbs span { padding: 1px 7px; border-radius: 6px; background: var(--surface-2); }
  .crumbs i { font-style: normal; color: var(--muted); }
  .lead { margin-top: 5px; }
</style>
