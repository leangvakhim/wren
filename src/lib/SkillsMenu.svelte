<script lang="ts">
  import { untrack } from 'svelte';
  import CustomSkillDialog from './CustomSkillDialog.svelte';
  import Popover from './Popover.svelte';
  import SkillIcon from './SkillIcon.svelte';
  import { liveSkills, matchSkills, skillById, type Skill } from './skills';
  import type { CustomSkill } from './customSkills.svelte';
  import type { Mode, Provider } from './types';

  /**
   * The Skills button in the message box: a searchable, grouped list where any
   * mix of skills can be on. Typing "/" in the box turns on the same skills.
   */
  let {
    skills = $bindable([]),
    provider,
    disabled = false,
    onchange,
  }: {
    skills?: string[];
    provider: Provider;
    disabled?: boolean;
    /** Called once the choice changed (when the menu closes), with the skills that were on before. */
    onchange: (before: string[]) => void;
  } = $props();

  let open = $state(false);
  let query = $state('');
  let anchor = $state<HTMLElement>();
  let anchor2 = $state<HTMLElement>();
  /** The custom skill being written / edited (null = a new one); undefined = closed. */
  let editing = $state<CustomSkill | null | undefined>(undefined);
  /** The skills when the menu opened. */
  let before: string[] = [];
  let wasOpen = false;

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
    journal: {
      claude: 'Web search + fetch, high effort, a question form after each stage; files in journal/. Uses more of your plan.',
      codex: 'Live web search, high reasoning effort, a question form after each stage; files in journal/. Uses more of your plan.',
      antigravity: "Antigravity's own web search + journal instructions sent with each message; files in journal/",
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
    ask: {
      claude: "Claude Code's own question forms (at least 5 questions, in 2 or more forms)",
      codex: 'Codex writes the questions, Wren shows them as a clickable form',
      antigravity: 'Antigravity writes the questions, Wren shows them as a clickable form',
    },
    plan: {
      claude: 'Plan written to .wren/memory/plan-….md; waits for your OK',
      codex: 'Plan written to .wren/memory/plan-….md; waits for your OK',
      antigravity: 'Plan instructions sent with each message; waits for your OK',
    },
    review: {
      claude: 'Reviews git changes (or what you name) by severity; no edits unless asked',
      codex: 'Reviews git changes (or what you name) by severity; no edits unless asked',
      antigravity: 'Review instructions sent with each message',
    },
    tests: {
      claude: 'Follows your test setup, runs only the new tests, updates .wren/memory/tests.md',
      codex: 'Follows your test setup, runs only the new tests, updates .wren/memory/tests.md',
      antigravity: 'Test instructions sent with each message',
    },
    explain: {
      claude: 'Plain-words walkthrough with file:line links and a map; no edits',
      codex: 'Plain-words walkthrough with file:line links and a map; no edits',
      antigravity: 'Explain instructions sent with each message',
    },
  };
  const how = (s: Skill) => (s.custom ? s.custom.prompt.slice(0, 200) : HOW[s.id as Mode]?.[provider] ?? s.desc);

  const on = $derived(liveSkills(skills));
  const first = $derived(skillById(on[0]));
  const list = $derived(matchSkills(query, true));

  // Many skills can be toggled in one go: the change is applied once, when the menu closes.
  $effect(() => {
    const isOpen = open;
    untrack(() => {
      if (isOpen && !wasOpen) before = [...skills];
      if (!isOpen && wasOpen) {
        query = '';
        if (before.join() !== skills.join()) onchange(before);
      }
      wasOpen = isOpen;
    });
  });

  function toggle(id: string) {
    skills = skills.includes(id) ? skills.filter((x) => x !== id) : [...liveSkills(skills), id];
  }

  function clear() {
    const was = [...skills];
    const menuOpen = open;
    skills = [];
    // An open menu reports the change as it closes.
    open = false;
    if (!menuOpen && was.length) onchange(was);
  }

  function edit(c: CustomSkill | null) {
    open = false;
    editing = c;
  }

  function closeEditor(saved: string) {
    const wasNew = editing === null;
    editing = undefined;
    const was = [...skills];
    if (saved && wasNew) skills = [...liveSkills(skills), `c:${saved}`];
    else skills = liveSkills(skills);
    // New, edited or deleted: the AI gets the new instructions.
    if (saved || was.join() !== skills.join()) onchange(was);
  }

  function onsearchkey(e: KeyboardEvent) {
    if (e.key === 'Enter' && list[0]) {
      e.preventDefault();
      toggle(list[0].id);
    }
  }
</script>

{#if first}
  <span class="on" class:disabled>
    <button
      class="name"
      bind:this={anchor2}
      {disabled}
      aria-haspopup="listbox"
      aria-expanded={open}
      title={`Skills on: ${on.map((id) => skillById(id)?.name).join(', ')} (click to change)`}
      onclick={() => (open = !open)}
    >
      <SkillIcon mode={first.id} />
      <span class="nm">{first.name}</span>
      {#if on.length > 1}<span class="more">+{on.length - 1}</span>{/if}
    </button>
    <button class="x" {disabled} onclick={clear} aria-label={on.length > 1 ? 'Turn off all skills' : `Turn off ${first.name}`} title="Turn off (keeps the conversation)">
      <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
    </button>
  </span>
{:else}
  <button class="skills" bind:this={anchor} {disabled} aria-haspopup="listbox" aria-expanded={open} title="Skills (or type / in the message box)" onclick={() => (open = !open)}>
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M11 3l1.9 4.9 4.9 1.9-4.9 1.9L11 16.6l-1.9-4.9-4.9-1.9 4.9-1.9z" /><path d="M19 14.5l.8 2 2 .8-2 .8-.8 2-.8-2-2-.8 2-.8z" /></svg>
    <span class="lbl">Skills</span>
  </button>
{/if}

<Popover bind:open anchor={first ? anchor2 : anchor} width={340} label="Skills" role="dialog">
  <label class="pm-search">
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7" /><path d="m20 20-3.5-3.5" /></svg>
    <span class="sr">Search skills</span>
    <input bind:value={query} placeholder="Search skills" autocomplete="off" spellcheck="false" onkeydown={onsearchkey} />
  </label>
  <div class="scroll" role="listbox" aria-label="Skills" aria-multiselectable="true">
    {#each list as s, i (s.id)}
      {#if !query && (i === 0 || list[i - 1].group !== s.group)}<div class="pm-sec">{s.group}</div>{/if}
      <div class="rowwrap">
        <button class="pm-item" role="option" aria-selected={skills.includes(s.id)} title={how(s)} onclick={() => toggle(s.id)}>
          <span class="pm-tile accent"><SkillIcon mode={s.id} /></span>
          <span class="pm-t"><span>{s.name}</span><small class="wrap">{s.desc}</small></span>
          {#if skills.includes(s.id)}
            <svg class="tick" width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m5 12 5 5 9-10" /></svg>
          {:else}
            <span class="pm-kbd">/{s.cmd}</span>
          {/if}
        </button>
        {#if s.custom}
          <button class="editb" aria-label={`Edit ${s.name}`} title="Edit or delete" onclick={() => edit(s.custom ?? null)}>
            <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 20h9" /><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z" /></svg>
          </button>
        {/if}
      </div>
    {:else}
      <p class="pm-foot">No skill matches “{query}”.</p>
    {/each}
  </div>
  <div class="pm-hr"></div>
  <button class="pm-item" onclick={() => edit(null)}>
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>
    <span class="pm-t"><span>New skill…</span></span>
  </button>
  {#if on.length && !query}
    <button class="pm-item" onclick={clear}>
      <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
      <span class="pm-t"><span>{on.length > 1 ? `Turn off all ${on.length} skills` : `Turn off ${first?.name}`}</span></span>
    </button>
  {/if}
  <p class="pm-foot">Pick as many as you like; they work together. Tip: type <span class="pm-kbd">/</span> in the message box, e.g. <span class="pm-kbd">/ask</span>. Turning skills on or off keeps the conversation.</p>
</Popover>

{#if editing !== undefined}
  <CustomSkillDialog skill={editing} onclose={closeEditor} />
{/if}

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
  .more { flex: none; font-size: 11.5px; padding: 1px 5px; border-radius: 6px; background: color-mix(in srgb, var(--accent-fill) 25%, transparent); }
  .scroll { max-height: min(420px, 52vh); overflow-y: auto; }
  .rowwrap { position: relative; }
  .rowwrap:has(.editb) .pm-item { padding-right: 34px; }
  .tick { flex: none; color: var(--accent); margin-left: auto; }
  .editb {
    position: absolute; right: 6px; top: 50%; transform: translateY(-50%); width: 24px; height: 24px; display: grid; place-items: center;
    border: 0; border-radius: 6px; background: transparent; color: var(--muted); cursor: pointer;
  }
  .editb:hover { background: var(--surface-2); color: var(--text); }
  :global(.pane[data-w='s']) .lbl, :global(.pane[data-w='xs']) .lbl { display: none; }
  :global(.pane[data-w='xs']) .nm { max-width: 8ch; }
</style>
