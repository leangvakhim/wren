<script lang="ts">
  import { onMount } from 'svelte';
  import { MODES, type Mode, type Provider } from './types';

  /** The "+" button in the message box: files, Study, Deep research, Visualize, and the AI's browser (like Claude Desktop). */
  let {
    mode = $bindable(null),
    aiBrowser = $bindable(false),
    provider,
    disabled = false,
    onchange,
    onaddfiles,
    onbrowser,
  }: {
    mode?: Mode | null;
    aiBrowser?: boolean;
    provider: Provider;
    disabled?: boolean;
    onchange: () => void;
    onaddfiles?: () => void;
    /** "Browser for the AI" switched on or off. */
    onbrowser?: () => void;
  } = $props();

  let open = $state(false);
  let root: HTMLDivElement | undefined = $state();

  /** What each AI uses for the mode (shown under the option). */
  const HOW: Record<Mode, Record<Provider, string>> = {
    study: {
      claude: "Claude Code's built-in Learning style + tutor instructions",
      codex: 'Tutor instructions for Codex',
      antigravity: 'Tutor instructions sent with each message',
    },
    research: {
      claude: 'Web search + fetch, parallel sub-agents, high effort',
      codex: 'Live web search, high reasoning effort',
      antigravity: "Antigravity's own web search + research instructions",
    },
    visualize: {
      claude: 'Visualization instructions; the page opens in the browser panel',
      codex: 'Visualization instructions; the page opens in the browser panel',
      antigravity: 'Visualization instructions sent with each message',
    },
    design: {
      claude: 'Design guide; React + Tailwind or HTML, live in the browser panel',
      codex: 'Design guide; React + Tailwind or HTML, live in the browser panel',
      antigravity: 'Design guide sent with each message',
    },
  };

  function toggleBrowser() {
    aiBrowser = !aiBrowser;
    open = false;
    onbrowser?.();
  }

  function pick(m: Mode) {
    mode = mode === m ? null : m;
    open = false;
    onchange();
  }

  function clear() {
    mode = null;
    onchange();
  }

  onMount(() => {
    const close = (e: PointerEvent) => {
      if (open && root && !root.contains(e.target as Node)) open = false;
    };
    window.addEventListener('pointerdown', close);
    return () => window.removeEventListener('pointerdown', close);
  });
</script>

{#snippet icon(m: Mode)}
  {#if m === 'study'}
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M22 9 12 4 2 9l10 5 10-5z" /><path d="M6 11v5c3 2 9 2 12 0v-5" /></svg>
  {:else if m === 'design'}
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 21a9 9 0 1 1 9-9c0 2.2-1.8 3.5-3.6 3.5h-2.1a1.8 1.8 0 0 0-1.3 3.1c.4.4.6.9.6 1.4 0 .6-.5 1-1.1 1z" /><circle cx="7.5" cy="11" r="1.2" fill="currentColor" stroke="none" /><circle cx="10.5" cy="7" r="1.2" fill="currentColor" stroke="none" /><circle cx="15" cy="7.5" r="1.2" fill="currentColor" stroke="none" /></svg>
  {:else if m === 'visualize'}
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="4" width="18" height="14" rx="2" /><path d="m10 8.5 4.5 2.5-4.5 2.5z" /><path d="M8 21h8" /></svg>
  {:else}
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="11" cy="11" r="7" /><path d="m20 20-3.5-3.5M8 11h6M11 8v6" /></svg>
  {/if}
{/snippet}

<div class="wrap" bind:this={root}>
  <button
    class="plus"
    {disabled}
    aria-haspopup="menu"
    aria-expanded={open}
    aria-label="Add files, modes and the AI's browser"
    title="Add files, Study, Deep research, Visualize, Design, Browser for the AI"
    onclick={() => (open = !open)}
    onkeydown={(e) => e.key === 'Escape' && (open = false)}
  >
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>
  </button>
  {#if open}
    <div class="pop" data-overlay role="menu" tabindex="-1" aria-label="Add or choose a mode" onkeydown={(e) => e.key === 'Escape' && (open = false)}>
      {#if onaddfiles}
        <button class="row" role="menuitem" onclick={() => { open = false; onaddfiles(); }}>
          <span class="title">
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m21.4 11.6-8.5 8.5a5.5 5.5 0 0 1-7.8-7.8l8.5-8.5a3.7 3.7 0 0 1 5.2 5.2l-8.5 8.5a1.8 1.8 0 0 1-2.6-2.6l7.8-7.8" /></svg>
            Add files…
          </span>
          <span class="hint">Images, PDFs, spreadsheets, documents, zips, code… up to 100 MB each. You can also paste (⌘V) or drop files in the message box.</span>
        </button>
        <div class="sep" role="separator"></div>
      {/if}
      {#each Object.keys(MODES) as k}
        {@const m = k as Mode}
        <button class="row" class:sel={mode === m} role="menuitemcheckbox" aria-checked={mode === m} onclick={() => pick(m)}>
          <span class="title">{@render icon(m)} {MODES[m].label}{#if mode === m}<span class="on">On</span>{/if}</span>
          <span class="hint">{MODES[m].hint}</span>
          <small>{HOW[m][provider]}</small>
        </button>
      {/each}
      <div class="sep" role="separator"></div>
      <button
        class="row"
        class:sel={aiBrowser}
        role="menuitemcheckbox"
        aria-checked={aiBrowser}
        disabled={provider === 'antigravity'}
        onclick={toggleBrowser}
      >
        <span class="title">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9" /><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18" /></svg>
          Browser for the AI{#if aiBrowser}<span class="on">On</span>{/if}
        </span>
        {#if provider === 'antigravity'}
          <span class="hint">Not available for Antigravity: it can only add tools to its settings for every project, which Wren doesn't change.</span>
        {:else}
          <span class="hint">The AI can open pages, click and take screenshots in its own Chrome window (a fresh profile, not your logins), e.g. to check a site it builds. Needs Node.js.</span>
        {/if}
      </button>
      <p class="note">Turning a mode or the browser on or off keeps the conversation.</p>
    </div>
  {/if}
</div>
{#if aiBrowser && provider !== 'antigravity'}
  <button class="chip on" {disabled} onclick={toggleBrowser} title="The AI has a browser in this pane. Click to turn it off." aria-label="Turn off Browser for the AI">
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9" /><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18" /></svg>
    <span>Browser</span>
    <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
  </button>
{/if}
{#if mode}
  <button class="chip on" {disabled} onclick={clear} title={`${MODES[mode].label} is on. Click to turn it off.`} aria-label={`Turn off ${MODES[mode].label}`}>
    {@render icon(mode)}
    <span>{MODES[mode].label}</span>
    <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
  </button>
{/if}

<style>
  .wrap { position: relative; }
  .plus {
    width: 30px;
    height: 30px;
    border: 1px solid var(--border);
    border-radius: 50%;
    background: var(--surface-2);
    color: var(--text);
    display: grid;
    place-items: center;
    cursor: pointer;
    padding: 0;
  }
  .plus:hover:not(:disabled) { border-color: var(--accent); }
  .pop {
    position: absolute;
    bottom: calc(100% + 8px);
    left: 0;
    z-index: 20;
    width: 300px;
    max-height: min(70vh, 620px);
    overflow-y: auto;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 12px;
    box-shadow: 0 10px 30px rgb(0 0 0 / 0.25);
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .row {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    text-align: left;
    border: 0;
    background: transparent;
    color: var(--text);
    padding: 8px;
    border-radius: 8px;
    cursor: pointer;
  }
  .row:hover:not(:disabled) { background: var(--surface-2); }
  .row:disabled { cursor: default; opacity: 0.6; }
  .row.sel { background: var(--surface-2); box-shadow: inset 3px 0 0 var(--accent-fill); }
  .title { display: inline-flex; align-items: center; gap: 6px; font-weight: 600; font-size: 13px; }
  .on { font-size: 11px; font-weight: 600; color: var(--accent); margin-left: 4px; }
  .hint { font-size: 12px; color: var(--muted); line-height: 1.4; }
  small { font-size: 11px; color: var(--muted); font-family: var(--mono); }
  .sep { height: 1px; background: var(--border); margin: 4px 6px; }
  .note { color: var(--muted); font-size: 11px; padding: 4px 8px 0; margin: 0; }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 30px;
    padding: 3px 10px;
    border: 1px solid var(--accent-fill);
    border-radius: 999px;
    background: color-mix(in oklab, var(--accent-fill) 18%, var(--surface));
    color: var(--text);
    font-size: 12.5px;
    font-weight: 600;
    cursor: pointer;
    flex-shrink: 0;
  }
</style>
