<script lang="ts">
  import Popover from './Popover.svelte';
  import AiGlyph from './AiGlyph.svelte';
  import ModelForm from './ModelForm.svelte';
  import { ensureModels, effortLabel, retryModels } from './models.svelte';
  import { modelsFor, myModels, setStart, startWith } from './myModels.svelte';
  import { findAccount } from './accounts.svelte';
  import { PROVIDERS, type ModelInfo, type Provider } from './types';

  /**
   * The model chip in the message box and its menu, in the sidebar's look:
   * a search box, models in folding groups (by family), Default pinned on
   * top, and the effort slider fixed at the bottom. "Add a model" keeps a
   * model id you type (myModels.ts); "Use for new chats" remembers the choice.
   */
  let {
    provider,
    accountId,
    model = $bindable(''),
    effort = $bindable(''),
    disabled = false,
    onchange,
    onmanage,
  }: {
    provider: Provider;
    accountId: string;
    model?: string;
    effort?: string;
    disabled?: boolean;
    onchange: () => void;
    /** Opens Settings → Models. */
    onmanage?: () => void;
  } = $props();

  let open = $state(false);
  let anchor = $state<HTMLButtonElement>();
  let query = $state('');
  let adding = $state(false);
  /** The id the add form starts with. */
  let addId = $state('');
  /** Just added: a note above the list. */
  let added = $state<{ id: string; label: string; replaced: string | null } | null>(null);
  let showInfo = $state(false);
  let listEl = $state<HTMLElement>();
  let track = $state<HTMLElement>();

  $effect(() => {
    ensureModels(provider, accountId);
  });
  $effect(() => {
    if (open) return;
    query = '';
    adding = false;
    added = null;
    showInfo = false;
  });

  const list = $derived(modelsFor(provider, accountId));
  const current = $derived(list?.find((m) => m.id === model) ?? (model ? list?.find((m) => m.resolved === model) : undefined));
  /** What "Default" means right now (Claude reports it exactly; Codex usually). */
  const defaultInfo = $derived(list?.find((m) => m.is_default));
  const efforts = $derived(current ? current.efforts : model ? [] : (defaultInfo?.efforts ?? list?.[0]?.efforts ?? []));
  const name = $derived(model ? (current?.label ?? model) : (defaultInfo?.label ?? 'Default model'));
  const defaultNote = $derived(
    defaultInfo ? `${provider === 'claude' ? 'currently' : 'usually'} ${defaultInfo.label}` : "the CLI's own choice",
  );
  const account = $derived(findAccount(accountId));
  const aiLabel = $derived(PROVIDERS[provider].label);

  const NOTE: Record<Provider, string> = {
    claude: 'Each Claude model follows the newest version of its family, so the version shown updates by itself.',
    codex: "The list comes from Codex itself. Default is Codex's own choice, usually its newest model.",
    antigravity: "The list comes from Antigravity. Models with an effort in their name (High, Thinking) don't take a separate effort.",
  };

  // ---- groups (folded state remembered per AI + group) ----
  const FOLD_KEY = 'wren.modelgroups.v1';
  let folded = $state<Record<string, boolean>>(readFolded());
  function readFolded(): Record<string, boolean> {
    try {
      return JSON.parse(localStorage.getItem(FOLD_KEY) ?? '{}');
    } catch {
      return {};
    }
  }
  function fold(key: string, shut: boolean) {
    folded[key] = shut;
    try {
      localStorage.setItem(FOLD_KEY, JSON.stringify(folded));
    } catch {}
  }

  function family(m: ModelInfo): string {
    if (provider === 'claude') return 'Claude';
    if (provider === 'codex') {
      const v = /^gpt-(\d+(?:\.\d+)?)/i.exec(m.id);
      return v ? `GPT-${v[1]}` : 'Other models';
    }
    const l = m.label.toLowerCase();
    if (l.startsWith('gemini')) return 'Gemini';
    if (l.startsWith('claude')) return 'Claude via Antigravity';
    if (l.startsWith('gpt')) return 'GPT via Antigravity';
    return 'Other models';
  }

  const matches = (m: ModelInfo, q: string) =>
    !q || m.label.toLowerCase().includes(q) || m.id.toLowerCase().includes(q) || !!m.description?.toLowerCase().includes(q);

  const q = $derived(query.trim().toLowerCase());
  const groups = $derived.by(() => {
    const map = new Map<string, ModelInfo[]>();
    for (const m of list ?? []) {
      if (!matches(m, q)) continue;
      const f = family(m);
      if (!map.has(f)) map.set(f, []);
      map.get(f)!.push(m);
    }
    if (model && list && !current && (!q || model.toLowerCase().includes(q))) {
      map.set('Your model id', [
        { id: model, label: model, efforts: [], default_effort: null, description: 'Click to add it to the list', resolved: null, is_default: false },
      ]);
    }
    return [...map.entries()].map(([gname, models], i) => {
      const key = `${provider}:${gname}`;
      // Codex lists many versions: the older ones start folded
      const shut = folded[key] ?? (provider === 'codex' && i >= 2);
      return { name: gname, key, models, open: !!q || !shut || models.some((m) => m.id === model) };
    });
  });
  const shownCount = $derived(groups.reduce((n, g) => n + g.models.length, 0));
  /** The CLI's own default, unless you replaced that version. */
  const showDefault = $derived(!defaultInfo?.mine && (!q || 'default'.includes(q) || defaultNote.toLowerCase().includes(q)));

  // ---- what new chats start with ----
  const start = $derived(startWith(provider, accountId));
  const isStart = $derived(!!start && start.model === model && start.effort === effort);
  const startsWith = (id: string) => !!myModels.start[provider] && start?.model === id;

  function pickModel(id: string) {
    if (id !== model) {
      model = id;
      const info = list?.find((m) => m.id === id);
      // keep the effort only if the new model supports it
      if (effort && (!info || !info.efforts.includes(effort))) effort = '';
      onchange();
    }
    adding = false;
  }

  /** Open the form, with this id filled in. */
  function startAdding(id = '') {
    addId = id.trim();
    added = null;
    adding = true;
  }

  /** Added: this chat uses it, unless the list just moved the chat along (see Pane.svelte). */
  function onAdded(m: { id: string; label: string; replaced: string | null }) {
    query = '';
    added = m;
    adding = false;
    if (!m.replaced) pickModel(m.id);
  }

  // ---- keyboard in the list: ↑↓ move, ←→ fold, Home/End ----
  function items() {
    return [...(listEl?.querySelectorAll<HTMLElement>('.row:not(:disabled), .ghead') ?? [])];
  }
  function listKeys(e: KeyboardEvent) {
    const all = items();
    const at = all.indexOf(document.activeElement as HTMLElement);
    if (at < 0) return;
    const el = all[at];
    const go = (i: number) => {
      e.preventDefault();
      e.stopPropagation();
      all[Math.max(0, Math.min(all.length - 1, i))]?.focus();
    };
    if (e.key === 'ArrowDown') go(at + 1);
    else if (e.key === 'ArrowUp') {
      if (at === 0 && searchEl) {
        e.preventDefault();
        e.stopPropagation();
        searchEl.focus();
      } else go(at - 1);
    } else if (e.key === 'Home') go(0);
    else if (e.key === 'End') go(all.length - 1);
    else if (el.classList.contains('ghead') && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) {
      e.preventDefault();
      e.stopPropagation();
      const isOpen = el.getAttribute('aria-expanded') === 'true';
      if ((e.key === 'ArrowLeft') === isOpen) fold(el.dataset.key!, isOpen);
    } else if (e.key === 'ArrowLeft' && el.dataset.group) {
      const head = listEl?.querySelector<HTMLElement>(`.ghead[data-key="${CSS.escape(el.dataset.group)}"]`);
      if (head) go(all.indexOf(head));
    }
  }

  let searchEl = $state<HTMLInputElement>();
  function searchKeys(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      e.stopPropagation();
      items()[0]?.focus();
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const first = groups.find((g) => g.models.length)?.models[0];
      if (first) pickModel(first.id);
      else if (query.trim()) startAdding(query);
      else pickModel('');
    } else if (e.key === 'Escape' && query) {
      e.preventDefault();
      e.stopPropagation();
      query = '';
    }
  }

  // ---- effort slider ----
  const MEAN: Record<string, string> = {
    '': "the model's own default",
    none: 'answers without extra thinking',
    minimal: 'barely thinks, fastest',
    low: 'quick, uses the least',
    medium: 'balanced',
    high: 'thinks more, a bit slower',
    xhigh: 'deep thinking, uses more of your plan',
    max: 'longest thinking, uses the most',
    ultra: 'the most thinking there is',
  };
  const idx = $derived(efforts.indexOf(effort));
  const pos = (i: number) => (efforts.length < 2 ? 50 : (i / (efforts.length - 1)) * 100);
  const tickLabel = (e: string) => (e === 'xhigh' && efforts.length > 4 ? 'X-high' : effortLabel(e));
  const noEffortWhy = $derived(
    !list
      ? 'Effort options appear when the model list has loaded.'
      : model && !current
        ? 'Add this model to the list to choose its effort levels.'
        : provider === 'antigravity'
          ? `${name} sets its own effort (it's in the model's name).`
          : `${name} has no effort setting.`,
  );

  /** While dragging, the effort changes on screen; the pane hears about it once, on release. */
  let dragging = false;
  function setEffort(e: string, tell = true) {
    if (e === effort) return;
    effort = e;
    if (tell) onchange();
  }
  function levelAt(x: number) {
    const r = track!.getBoundingClientRect();
    const k = Math.round(((x - r.left) / r.width) * (efforts.length - 1));
    return efforts[Math.max(0, Math.min(efforts.length - 1, k))];
  }
  function sliderDown(e: PointerEvent) {
    if (!efforts.length || !track || e.button !== 0) return;
    e.preventDefault();
    (e.currentTarget as HTMLElement).focus();
    const before = effort;
    dragging = true;
    setEffort(levelAt(e.clientX), false);
    const move = (m: PointerEvent) => setEffort(levelAt(m.clientX), false);
    const up = () => {
      dragging = false;
      removeEventListener('pointermove', move);
      removeEventListener('pointerup', up);
      removeEventListener('pointercancel', up);
      if (effort !== before) onchange();
    };
    addEventListener('pointermove', move);
    addEventListener('pointerup', up);
    addEventListener('pointercancel', up);
  }
  function sliderKeys(e: KeyboardEvent) {
    if (dragging || !efforts.length) return;
    let next: string | null = null;
    if (e.key === 'ArrowRight' || e.key === 'ArrowUp') next = effort ? efforts[Math.min(efforts.length - 1, idx + 1)] : efforts[0];
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') next = idx <= 0 ? '' : efforts[idx - 1];
    else if (e.key === 'Home') next = '';
    else if (e.key === 'End') next = efforts[efforts.length - 1];
    if (next === null) return;
    e.preventDefault();
    e.stopPropagation();
    setEffort(next);
  }
</script>

{#snippet bars(i: number, n: number)}
  <span class="lv" aria-hidden="true">
    {#each Array.from({ length: Math.min(n, 5) }) as _, k}
      <i class:f={k <= Math.round((i * (Math.min(n, 5) - 1)) / Math.max(1, n - 1))} style:height="{4 + (8 * (k + 1)) / Math.min(n, 5)}px"></i>
    {/each}
  </span>
{/snippet}

<button
  bind:this={anchor}
  class="chip"
  {disabled}
  aria-haspopup="dialog"
  aria-expanded={open}
  title={`Model: ${model ? name : `default (${name})`}${effort ? ` · effort ${effortLabel(effort)}` : ''}. Click to change.`}
  onclick={() => (open = !open)}
>
  <span class="nm">{name}</span>
  {#if effort}
    <span class="eff">{#if idx >= 0}{@render bars(idx, efforts.length)}{/if}{effortLabel(effort)}</span>
  {/if}
  <svg class="cv" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg>
</button>

<Popover bind:open {anchor} width={344} label="Model and effort" role="dialog" bare>
  {#if adding}
    <div class="top">
      <button class="ib sm" onclick={() => (adding = false)} aria-label="Back to the models" title="Back">
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m15 6-6 6 6 6" /></svg>
      </button>
      <span class="t">Add a {aiLabel} model</span>
    </div>
    <div class="addform"><ModelForm {provider} {accountId} id={addId} oncancel={() => (adding = false)} ondone={onAdded} /></div>
  {:else}
  <div class="top">
    <AiGlyph {provider} size={18} />
    <span class="t"><span>{aiLabel}</span>{#if account}<small>· {account.name}</small>{/if}</span>
    {#if onmanage}<button class="lnk" onclick={() => { open = false; onmanage(); }} title="Settings → Models: edit, remove and sort">Manage</button>{/if}
    <button class="ib sm" aria-label="About models" title="About models" aria-expanded={showInfo} onclick={() => (showInfo = !showInfo)}>
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="9" /><path d="M12 11v5M12 8h.01" /></svg>
    </button>
  </div>
  {#if showInfo}
    <p class="tip">{NOTE[provider]} Changing the model or effort keeps this conversation. A newer version you add takes the place of the older one.</p>
  {/if}
  <label class="search">
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7" /><path d="m20 20-3.5-3.5" /></svg>
    <span class="sr">Search models</span>
    <input bind:this={searchEl} bind:value={query} placeholder="Search models" autocomplete="off" spellcheck="false" onkeydown={searchKeys} />
    {#if query}
      <button class="clear" onclick={() => { query = ''; searchEl?.focus(); }} aria-label="Clear the search">
        <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
      </button>
    {/if}
  </label>

  {#if added}
    <div class="added" role="status">
      <span><b>{added.label}</b> added{added.replaced ? `, ${added.replaced} replaced` : ''}.</span>
      <button class="lnk" onclick={() => startAdding()}>Add another</button>
    </div>
  {/if}

  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="list" bind:this={listEl} onkeydown={listKeys}>
    {#if showDefault}
      <button class="row def" aria-pressed={!model} onclick={() => pickModel('')} title={`Default: ${defaultNote}`}>
        <span class="dot ring" aria-hidden="true"></span>
        <span class="txt"><span class="nm">Default</span><span class="ds">{defaultNote}</span></span>
        {#if startsWith('')}<span class="newc">New chats</span>{/if}
        {@render check()}
      </button>
    {/if}

    {#if !list}
      <div role="status" aria-label="Loading models">
        {#each [62, 48, 70] as w}
          <div class="skel" aria-hidden="true"><i class="d"></i><i style:width="{w}%"></i></div>
        {/each}
      </div>
    {:else if list.length === 0 && !q}
      <div class="empty">
        <b>Couldn't read {aiLabel}'s model list</b>
        Default still works, or add a model by its id below.
        <button class="mini" onclick={() => retryModels(provider, accountId)}>Try again</button>
      </div>
    {/if}

    {#each groups as g (g.key)}
      <div class="grp" role="group" aria-label={g.name}>
        <button class="ghead" data-key={g.key} aria-expanded={g.open} onclick={() => fold(g.key, g.open)} disabled={!!q}>
          <svg class="caret" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg>
          <span class="gn">{g.name}</span>
          <span class="count">{g.models.length}</span>
        </button>
        {#if g.open}
          {#each g.models as m (m.id)}
            <button
              class="row"
              class:fresh={added?.id === m.id}
              data-group={g.key}
              aria-pressed={model === m.id || current === m}
              onclick={() => (g.name === 'Your model id' ? startAdding(m.id) : pickModel(m.id))}
              title={`${m.label}${m.resolved && m.resolved !== m.id ? ` → ${m.resolved}` : m.label !== m.id ? ` · ${m.id}` : ''}${m.description ? `\n${m.description}` : ''}`}
            >
              <span class="dot {provider}" aria-hidden="true"></span>
              <span class="txt"><span class="nm">{m.label}</span>{#if m.description}<span class="ds">{m.description}</span>{/if}</span>
              {#if startsWith(m.id)}<span class="newc">New chats</span>{/if}
              {@render check()}
            </button>
          {/each}
        {/if}
      </div>
    {/each}

    {#if q && list && shownCount === 0}
      <button class="row add" onclick={() => startAdding(query)}>
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>
        <span class="txt"><span class="nm">Add “{query.trim()}”</span><span class="ds">as a model</span></span>
      </button>
    {:else if !q}
      <button class="row add" onclick={() => startAdding()}>
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>
        <span class="txt"><span class="nm">Add a model…</span></span>
      </button>
    {/if}
  </div>

  <div class="foot" role="group" aria-label="Effort">
    <div class="eh">
      <b>Effort</b>
      {#if efforts.length}
        <span class="v">{effort ? effortLabel(effort) : 'Auto'}</span>
        <span class="mean">· {MEAN[effort] ?? effortLabel(effort)}</span>
      {/if}
    </div>
    {#if efforts.length}
      <div class="erow">
        <button class="autopill" aria-pressed={!effort} title="Let the model choose its effort" onclick={() => setEffort('')}>Auto</button>
        <div
          class="sl"
          class:auto={!effort}
          role="slider"
          tabindex="0"
          aria-label="Effort level"
          aria-valuemin={1}
          aria-valuemax={efforts.length}
          aria-valuenow={idx >= 0 ? idx + 1 : undefined}
          aria-valuetext={effort ? `${effortLabel(effort)}: ${MEAN[effort] ?? ''}` : 'Auto'}
          onpointerdown={sliderDown}
          onkeydown={sliderKeys}
        >
          <div class="track" bind:this={track}>
            <span class="fill" style:width="{effort && idx >= 0 ? pos(idx) : 0}%"></span>
            {#each efforts as e, i}
              <span class="tick" class:in={effort && i <= idx} style:left="{pos(i)}%"></span>
            {/each}
            {#if effort && idx >= 0}<span class="thumb" style:left="{pos(idx)}%"></span>{/if}
          </div>
          <div class="lbls" aria-hidden="true">
            {#each efforts as e, i}
              <span class:cur={e === effort} class:first={i === 0 && efforts.length > 1} class:last={i === efforts.length - 1 && efforts.length > 1} style:left="{pos(i)}%">{tickLabel(e)}</span>
            {/each}
          </div>
        </div>
      </div>
    {:else}
      <p class="noeff">
        <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="9" /><path d="M12 11v5M12 8h.01" /></svg>
        <span>{noEffortWhy}</span>
      </p>
    {/if}
    <div class="startrow">
      {#if isStart}
        <span class="is"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6 9 17l-5-5" /></svg>New chats start with {model ? name : 'Default'} · {effort ? effortLabel(effort) : 'Auto'}</span>
      {:else}
        <span>Only this chat</span>
        <button class="mini" onclick={() => setStart(provider, { model, effort })}>Use for new chats</button>
      {/if}
    </div>
  </div>
  {/if}
</Popover>

{#snippet check()}
  <svg class="ck" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6 9 17l-5-5" /></svg>
{/snippet}

<style>
  /* ---- chip ---- */
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    max-width: 100%;
    min-width: 0;
    flex: 0 1 auto;
    height: 30px;
    padding: 0 8px 0 9px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: 13px;
    cursor: pointer;
    transition: background 0.15s;
  }
  .chip .nm { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .chip .eff { display: inline-flex; align-items: center; gap: 5px; flex: none; color: var(--muted); padding-left: 7px; margin-left: 2px; border-left: 1px solid var(--border); white-space: nowrap; }
  .chip .cv { color: var(--muted); flex: none; }
  .chip:hover:not(:disabled), .chip[aria-expanded='true'] { background: var(--surface-2); }
  .chip:disabled { opacity: 0.55; cursor: default; }
  :global(.pane[data-w='xs']) .eff, :global(.pane.busy[data-w='s']) .eff { display: none; }
  .lv { display: inline-flex; align-items: flex-end; gap: 2px; height: 12px; flex: none; }
  .lv i { width: 3px; border-radius: 1px; background: var(--border); }
  .lv i.f { background: var(--accent-fill); }

  /* ---- menu (the left sidebar's look) ---- */
  .top { flex: none; display: flex; align-items: center; gap: 8px; padding: 10px 8px 6px 12px; }
  .t { flex: 1; min-width: 0; display: flex; align-items: baseline; gap: 6px; font-size: 13px; font-weight: 600; white-space: nowrap; }
  .t small { font-weight: 450; font-size: 12px; color: var(--muted); overflow: hidden; text-overflow: ellipsis; }
  .ib.sm { width: 24px; height: 24px; border-radius: 6px; }
  .tip { flex: none; margin: 0 10px 6px; padding: 8px 10px; border-radius: 8px; background: var(--surface-2); color: var(--muted); font-size: 12px; line-height: 1.45; }
  .search { flex: none; display: flex; align-items: center; gap: 7px; height: 32px; margin: 0 10px 6px; padding: 0 6px 0 9px; border-radius: 8px; background: var(--surface-2); color: var(--muted); }
  .search:focus-within { box-shadow: inset 0 0 0 2px var(--accent); }
  .search input { flex: 1; min-width: 0; border: 0; outline: 0; background: transparent; font: inherit; font-size: 13px; color: var(--text); }
  .clear { display: grid; place-items: center; width: 20px; height: 20px; border: 0; border-radius: 5px; background: transparent; color: var(--muted); cursor: pointer; padding: 0; }
  .clear:hover { background: var(--border); color: var(--text); }

  .list { flex: 1 1 auto; min-height: 60px; overflow-y: auto; padding: 0 6px 6px; }
  .grp { margin-top: 6px; }
  .ghead { display: flex; align-items: center; gap: 4px; width: 100%; min-height: 30px; padding: 0 8px 0 4px; border: 0; border-radius: 8px; background: transparent; color: var(--muted); font: inherit; text-align: left; cursor: pointer; }
  .ghead:hover:not(:disabled) { color: var(--text); }
  .ghead:disabled { cursor: default; }
  .ghead:focus-visible { outline: none; box-shadow: inset 0 0 0 2px var(--accent); }
  .caret { flex: none; width: 20px; transition: transform 0.15s; }
  .ghead[aria-expanded='false'] .caret { transform: rotate(-90deg); }
  .gn { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; font-size: 12.5px; }
  .count { font-size: 11.5px; font-weight: 500; font-variant-numeric: tabular-nums; }

  .row { display: flex; align-items: center; gap: 8px; width: 100%; min-height: 32px; padding: 0 8px 0 26px; border: 0; border-radius: 8px; background: transparent; color: var(--text); font: inherit; text-align: left; cursor: pointer; }
  .row:hover { background: var(--surface-2); }
  .row:focus-visible { outline: none; box-shadow: inset 0 0 0 2px var(--accent); }
  .row[aria-pressed='true'] { background: var(--surface); box-shadow: inset 0 0 0 1px var(--border); }
  .row[aria-pressed='true']:focus-visible { box-shadow: inset 0 0 0 2px var(--accent); }
  .row[aria-pressed='true'] .nm { font-weight: 600; }
  .row.def, .row.add { padding-left: 10px; }
  .row.add { color: var(--muted); }
  .row.add:hover { color: var(--text); }
  .row.add svg { flex: none; }
  .dot { width: 7px; height: 7px; border-radius: 50%; flex: none; background: var(--muted); }
  .dot.claude { background: var(--series-claude); }
  .dot.codex { background: var(--series-codex); }
  .dot.antigravity { background: var(--series-antigravity); }
  .dot.ring { background: transparent; box-shadow: inset 0 0 0 1.5px var(--muted); }
  .txt { flex: 1; min-width: 0; display: flex; align-items: baseline; gap: 8px; }
  .txt .nm { flex: none; font-size: 13px; white-space: nowrap; max-width: 100%; overflow: hidden; text-overflow: ellipsis; }
  .ds { flex: 1; min-width: 0; font-size: 12px; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ck { flex: none; color: var(--accent); visibility: hidden; }
  .row[aria-pressed='true'] .ck { visibility: visible; }
  .addform { overflow-y: auto; padding: 4px 14px 14px; }
  .lnk { flex: none; border: 0; background: transparent; padding: 2px 5px; border-radius: 5px; color: var(--accent); font: inherit; font-size: 12.5px; font-weight: 550; cursor: pointer; }
  .lnk:hover { background: var(--accent-soft); }
  .added { flex: none; display: flex; align-items: center; gap: 8px; margin: 0 10px 6px; padding: 6px 6px 6px 10px; border-radius: 8px; background: color-mix(in srgb, var(--ok) 11%, var(--surface)); font-size: 12.5px; line-height: 1.4; }
  .added span { flex: 1; min-width: 0; }
  .added b { font-weight: 600; }
  .newc { flex: none; padding: 0 7px; border-radius: 999px; background: var(--accent-soft); color: var(--accent); font-size: 11px; font-weight: 600; line-height: 18px; }
  .row.fresh { animation: fresh 1.8s ease-out; }
  @keyframes fresh { from { background: var(--accent-soft); } }
  .startrow { display: flex; align-items: center; justify-content: space-between; gap: 8px; min-height: 28px; margin-top: 10px; font-size: 12.5px; color: var(--muted); }
  .startrow .is { display: flex; align-items: center; gap: 7px; min-width: 0; }
  .startrow .is svg { flex: none; color: var(--ok); }
  .mini { font: inherit; font-size: 12px; border: 1px solid var(--border); background: var(--surface); color: var(--text); border-radius: 6px; padding: 3px 9px; cursor: pointer; }
  .mini:disabled { opacity: 0.5; cursor: default; }
  .empty { display: flex; flex-direction: column; align-items: center; gap: 2px; padding: 12px 10px 8px; font-size: 12.5px; color: var(--muted); line-height: 1.5; text-align: center; }
  .empty b { color: var(--text); font-weight: 600; }
  .empty .mini { margin-top: 6px; }
  .skel { height: 32px; display: flex; align-items: center; gap: 8px; padding: 0 8px 0 26px; }
  .skel i { display: block; height: 9px; border-radius: 5px; background: var(--surface-2); animation: sk 1.2s ease-in-out infinite; }
  .skel i.d { width: 7px; height: 7px; border-radius: 50%; }
  @keyframes sk { 50% { opacity: 0.45; } }

  /* ---- effort slider ---- */
  .foot { flex: none; border-top: 1px solid var(--border); padding: 10px 12px 12px; }
  .eh { display: flex; align-items: baseline; gap: 6px; min-width: 0; margin-bottom: 8px; font-size: 12px; }
  .eh b { font-size: 11.5px; font-weight: 650; color: var(--muted); flex: none; }
  .eh .v { font-weight: 600; color: var(--text); flex: none; }
  .eh .mean { color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
  .erow { display: flex; align-items: center; gap: 12px; }
  .autopill { flex: none; height: 26px; padding: 0 10px; border-radius: 999px; border: 1px solid var(--border); background: transparent; color: var(--muted); font: inherit; font-size: 12px; cursor: pointer; transition: background 0.15s, color 0.15s; }
  .autopill:hover { color: var(--text); background: var(--surface-2); }
  .autopill[aria-pressed='true'] { background: var(--accent-soft); color: var(--accent); border-color: transparent; font-weight: 600; }
  .autopill:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
  .sl { position: relative; flex: 1; min-width: 0; padding: 6px 8px 0; touch-action: none; cursor: pointer; border-radius: 6px; user-select: none; -webkit-user-select: none; }
  .sl:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  .track { position: relative; height: 4px; border-radius: 99px; background: var(--border); }
  .fill { position: absolute; left: 0; top: 0; bottom: 0; border-radius: 99px; background: var(--accent-fill); transition: width 0.15s; }
  .tick { position: absolute; top: 50%; width: 6px; height: 6px; margin: -3px 0 0 -3px; border-radius: 50%; background: var(--surface); box-shadow: 0 0 0 1px var(--border); }
  .tick.in { background: #fff; box-shadow: none; }
  .thumb { position: absolute; top: 50%; width: 16px; height: 16px; margin: -8px 0 0 -8px; border-radius: 50%; background: var(--surface); box-shadow: 0 0 0 2px var(--accent-fill), 0 1px 3px rgb(0 0 0 / 0.25); transition: left 0.15s; }
  .lbls { position: relative; height: 16px; margin-top: 8px; }
  .lbls span { position: absolute; transform: translateX(-50%); font-size: 10.5px; color: var(--muted); white-space: nowrap; }
  .lbls span.first { transform: none; margin-left: -8px; }
  .lbls span.last { transform: translateX(-100%); margin-left: 8px; }
  .lbls span.cur { color: var(--text); font-weight: 600; }
  .noeff { display: flex; gap: 6px; align-items: flex-start; margin: 0; font-size: 12px; color: var(--muted); line-height: 1.4; }
  .noeff svg { flex: none; margin-top: 2px; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
  @media (prefers-reduced-motion: reduce) {
    .caret, .fill, .thumb, .chip, .autopill { transition: none; }
    .skel i, .row.fresh { animation: none; }
  }
</style>
