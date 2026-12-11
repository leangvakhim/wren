<script lang="ts">
  import Popover from './Popover.svelte';
  import SkillIcon from './SkillIcon.svelte';
  import { matchSkills, skillById } from './skills';
  import type { Mode, Provider } from './types';

  /** The Skills button in the message box: a searchable, grouped list. Typing "/" in the box opens the same skills. */
  let {
    mode = $bindable(null),
    provider,
    disabled = false,
    onchange,
  }: {
    mode?: Mode | null;
    provider: Provider;
    disabled?: boolean;
    onchange: () => void;
  } = $props();

  let open = $state(false);
  let query = $state('');
  let anchor = $state<HTMLElement>();
  let anchor2 = $state<HTMLElement>();

  /** What each AI uses for the skill (shown when you hover a row). */
  const HOW: Record<Mode, Record<Provider, string>> = {
    study: {
      claude: "Claude Code's built-in Learning style + tutor instructions",
      codex: 'Tutor instructions for Codex',
      antigravity: 'Tutor instructions sent with each message',
    },
    research: {
      claude: 'Web search + fetch, parallel sub-agents, high effort. Uses more of your plan.',
      codex: 'Live web search, high reasoning effort. Uses more of your plan.',
      antigravity: "Antigravity's own web search + research instructions",
    },
    visualize: {
      claude: 'Visualization instructions; the page opens in the browser panel',
      codex: 'Visualization instructions; the page opens in the browser panel',
      antigravity: 'Visualization instructions sent with each message',
    },
    design: {
      claude: 'Design guide; React + Tailwind or HTML, live in the browser panel, every version kept',
      codex: 'Design guide; React + Tailwind or HTML, live in the browser panel, every version kept',
      antigravity: 'Design guide sent with each message',
    },
    illustrate: {
      claude: 'Image guide; Claude draws everything as exact vector art (SVG). Wren exports PNG, TIFF, PDF, SVG',
      codex: "Image guide; text and layout in SVG, pictures with Codex's built-in image generator. Wren exports PNG, TIFF, PDF, SVG",
      antigravity: "Image guide sent with each message; pictures with Antigravity's image tool if it has one",
    },
  };

  const current = $derived(skillById(mode));
  const list = $derived(matchSkills(query, true));

  $effect(() => {
    if (!open) query = '';
  });

  function pick(m: Mode) {
    open = false;
    if (mode === m) return;
    mode = m;
    onchange();
  }

  function clear() {
    open = false;
    mode = null;
    onchange();
  }

  function onsearchkey(e: KeyboardEvent) {
    if (e.key === 'Enter' && list[0]) {
      e.preventDefault();
      pick(list[0].id);
    }
  }
</script>

{#if current}
  <span class="on" class:disabled>
    <button
      class="name"
      bind:this={anchor2}
      {disabled}
      aria-haspopup="listbox"
      aria-expanded={open}
      title={`Skill: ${current.name} (click to change)`}
      onclick={() => (open = !open)}
    >
      <SkillIcon mode={current.id} />
      <span class="nm">{current.name}</span>
    </button>
    <button class="x" {disabled} onclick={clear} aria-label={`Turn off ${current.name}`} title="Turn off (keeps the conversation)">
      <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
    </button>
  </span>
{:else}
  <button class="skills" bind:this={anchor} {disabled} aria-haspopup="listbox" aria-expanded={open} title="Skills (or type / in the message box)" onclick={() => (open = !open)}>
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M11 3l1.9 4.9 4.9 1.9-4.9 1.9L11 16.6l-1.9-4.9-4.9-1.9 4.9-1.9z" /><path d="M19 14.5l.8 2 2 .8-2 .8-.8 2-.8-2-2-.8 2-.8z" /></svg>
    <span class="lbl">Skills</span>
  </button>
{/if}

<Popover bind:open anchor={current ? anchor2 : anchor} width={330} label="Skills" role="dialog">
  <label class="pm-search">
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7" /><path d="m20 20-3.5-3.5" /></svg>
    <span class="sr">Search skills</span>
    <input bind:value={query} placeholder="Search skills" autocomplete="off" spellcheck="false" onkeydown={onsearchkey} />
  </label>
  <div role="listbox" aria-label="Skills">
    {#each list as s, i (s.id)}
      {#if !query && (i === 0 || list[i - 1].group !== s.group)}<div class="pm-sec">{s.group}</div>{/if}
      <button class="pm-item" role="option" aria-selected={mode === s.id} title={HOW[s.id][provider]} onclick={() => pick(s.id)}>
        <span class="pm-tile accent"><SkillIcon mode={s.id} /></span>
        <span class="pm-t"><span>{s.name}</span><small class="wrap">{s.desc}</small></span>
        <span class="pm-kbd">/{s.id}</span>
      </button>
    {:else}
      <p class="pm-foot">No skill matches “{query}”.</p>
    {/each}
  </div>
  {#if current && !query}
    <div class="pm-hr"></div>
    <button class="pm-item" onclick={clear}>
      <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
      <span class="pm-t"><span>Turn off {current.name}</span></span>
    </button>
  {/if}
  <p class="pm-foot">Tip: type <span class="pm-kbd">/</span> in the message box, e.g. <span class="pm-kbd">/design</span>. Turning a skill on or off keeps the conversation.</p>
</Popover>

<style>
  .skills {
    display: inline-flex; align-items: center; gap: 6px; height: 30px; padding: 0 9px; border: 0; border-radius: 8px;
    background: transparent; color: var(--muted); font: inherit; font-size: 13px; cursor: pointer; flex: none;
  }
  .skills:hover:not(:disabled), .skills[aria-expanded='true'] { background: var(--surface-2); color: var(--text); }
  .skills:disabled { opacity: 0.5; cursor: default; }
  .on { display: inline-flex; align-items: center; height: 30px; border-radius: 8px; background: var(--accent-soft); color: var(--accent); min-width: 0; flex: 0 1 auto; }
  .on button { border: 0; background: transparent; color: inherit; display: inline-flex; align-items: center; gap: 6px; height: 30px; font: inherit; font-size: 13px; font-weight: 600; cursor: pointer; min-width: 0; }
  .on button:disabled { cursor: default; }
  .on.disabled { opacity: 0.7; }
  .name { padding: 0 4px 0 9px; border-radius: 8px 0 0 8px; }
  .x { width: 26px; justify-content: center; border-radius: 0 8px 8px 0; flex: none; }
  .on button:hover:not(:disabled) { background: color-mix(in srgb, var(--accent-fill) 22%, transparent); }
  .nm { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  :global(.pane[data-w='s']) .lbl, :global(.pane[data-w='xs']) .lbl { display: none; }
  :global(.pane[data-w='xs']) .nm { max-width: 8ch; }
</style>
