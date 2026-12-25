<script lang="ts">
  import { onMount } from 'svelte';
  import { effortLabel, modelLists, modelsKey } from './models.svelte';
  import { addModel, editModel, modelsFor, myModels, setStart, startWith } from './myModels.svelte';
  import { newerThan, parseModelId } from './myModels';
  import { PROVIDERS, type ModelInfo, type Provider } from './types';

  /**
   * Add a model by its id (or edit one you added). Wren reads the name and
   * version from the id, finds the version it takes the place of and copies
   * its effort levels. Used in the model menu and in Settings → Models.
   */
  let {
    provider,
    accountId,
    edit,
    id: firstId = '',
    ondone,
    oncancel,
  }: {
    provider: Provider;
    accountId: string;
    /** The model to edit (else a new one is added). */
    edit?: ModelInfo;
    /** Starts with this id filled in. */
    id?: string;
    ondone: (m: { id: string; label: string; replaced: string | null }) => void;
    oncancel: () => void;
  } = $props();

  const EXAMPLE: Record<Provider, string> = { claude: 'claude-opus-5-6', codex: 'gpt-6.3-sol', antigravity: 'gemini-4.1-carbon' };
  const LEVELS: Record<Provider, string[]> = {
    claude: ['low', 'medium', 'high', 'xhigh', 'max'],
    codex: ['low', 'medium', 'high', 'xhigh', 'ultra'],
    antigravity: ['low', 'medium', 'high'],
  };

  // svelte-ignore state_referenced_locally
  let id = $state(edit?.id ?? firstId);
  // svelte-ignore state_referenced_locally
  let name = $state(edit?.label ?? '');
  /** null = copied from the family */
  // svelte-ignore state_referenced_locally
  let picked = $state<string[] | null>(edit ? [...edit.efforts] : null);
  let asStart = $state(false);
  let input = $state<HTMLInputElement>();
  onMount(() => input?.focus({ preventScroll: true }));
  const uid = `mf-${Math.random().toString(36).slice(2, 8)}`;

  const text = $derived(id.trim());
  const list = $derived(modelsFor(provider, accountId) ?? []);
  const p = $derived(parseModelId(provider, text));
  /** The newest version of the same family that the menu shows. */
  const same = $derived(
    p
      ? list
          .map((m) => ({ m, v: parseModelId(provider, m.resolved ?? m.id) }))
          .filter((x) => x.v?.family === p.family && x.m.id !== text)
          .sort((a, b) => (newerThan(a.v!, b.v!) ? -1 : 1))[0]
      : undefined,
  );
  const old = $derived(same && p && newerThan(p, same.v!) ? same.m : null);
  /** Codex lists several versions: the older ones go too. */
  const alsoGone = $derived(old && p ? list.filter((m) => m !== old && m.id !== text && parseModelId(provider, m.resolved ?? m.id)?.family === p.family).length : 0);
  const error = $derived(
    edit || !text
      ? ''
      : /\s/.test(text)
        ? 'A model id has no spaces.'
        : text.startsWith('-')
          ? "A model id can't start with a dash."
          : list.some((m) => m.id === text || m.resolved === text) || myModels.added[provider].some((m) => m.id === text)
            ? `${p?.label ?? text} is already in the list.`
            : '',
  );
  /** Every level the AI knows, in order (its own models may have more than Wren lists). */
  const levels = $derived.by(() => {
    const seen = new Set(LEVELS[provider]);
    const extra = (modelLists[modelsKey(provider, accountId)] ?? []).flatMap((m) => m.efforts).filter((e) => !seen.has(e));
    const order = ['none', 'minimal', 'low', 'medium', 'high', 'xhigh', 'max', 'ultra'];
    const rank = (e: string) => (order.indexOf(e) + 100) % 100;
    return [...new Set([...LEVELS[provider], ...extra, ...(edit?.efforts ?? [])])].sort((a, b) => rank(a) - rank(b));
  });
  const inName = $derived(provider === 'antigravity' && /-(low|medium|high|xhigh|max|minimal|thinking)$/.test(text));
  const efforts = $derived(picked ?? (same ? same.m.efforts : inName ? [] : LEVELS[provider]));
  /** New chats start with the version this one replaces. */
  const follows = $derived.by(() => {
    const s = startWith(provider, accountId);
    return !!old && !!s && (s.model ? s.model === old.id || s.model === old.resolved : old.is_default);
  });
  const tick = (e: string) => (e === 'xhigh' ? 'X-high' : effortLabel(e));

  function toggle(e: string) {
    picked = levels.filter((l) => (l === e ? !efforts.includes(l) : efforts.includes(l)));
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!text || error) return;
    const label = name.trim() || p?.label || text;
    const chosen = $state.snapshot(efforts) as string[];
    if (edit) {
      editModel(provider, edit.id, { label, efforts: chosen });
      return ondone({ id: edit.id, label, replaced: null });
    }
    const replaced = old ? { id: old.id, label: old.label } : null;
    const before = startWith(provider, accountId);
    addModel(provider, { id: text, label, efforts: chosen, description: same?.m.description ?? 'Added by you', replaces: replaced });
    if (asStart && !follows) setStart(provider, { model: text, effort: before && chosen.includes(before.effort) ? before.effort : '' });
    ondone({ id: text, label, replaced: replaced?.label ?? null });
  }
</script>

<form onsubmit={submit}>
  {#if !edit}
    <div>
      <label class="fl" for={`${uid}-id`}>Model id</label>
      <input id={`${uid}-id`} class="inp mono" bind:this={input} bind:value={id} placeholder={EXAMPLE[provider]} autocomplete="off" autocapitalize="off" spellcheck="false" aria-invalid={!!error} aria-describedby={`${uid}-say`} />
    </div>
    <p class="say" class:ok={!!old && !error} class:bad={!!error} id={`${uid}-say`} role="status">
      {#if error}{error}
      {:else if !text}You type the id once. Wren keeps it for every chat.
      {:else if old}<b>{p!.label}</b> takes the place of {old.label}{alsoGone ? ' and its older versions' : ''}. Chats that use {old.label} continue with {p!.label}.
      {:else if same}<b>{p!.label}</b> is older than {same.m.label}, so it's added next to it.
      {:else if p}<b>{p.label}</b> is a new model for Wren. It's added to the end of the list.
      {:else}Wren doesn't know this kind of id, so give the model a name below.{/if}
    </p>
  {/if}
  {#if edit || (text && !p && !error)}
    <div>
      <label class="fl" for={`${uid}-name`}>Name in the menu</label>
      <input id={`${uid}-name`} class="inp" bind:value={name} placeholder={text} maxlength="60" autocomplete="off" />
    </div>
  {/if}
  <div role="group" aria-label="Effort levels">
    <span class="fl">Effort levels <span class="how">{picked === null && same ? `· copied from ${same.m.label}` : !efforts.length ? '· none: the model has no effort setting' : ''}</span></span>
    <div class="pills">
      {#each levels as l (l)}
        <button type="button" class="pill" role="checkbox" aria-checked={efforts.includes(l)} onclick={() => toggle(l)}>
          {#if efforts.includes(l)}<svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6 9 17l-5-5" /></svg>{/if}{tick(l)}
        </button>
      {/each}
    </div>
  </div>
  {#if !edit}
    {#if follows}
      <p class="note">New chats will start with {p!.label}, because they used {old!.label}.</p>
    {:else}
      <label class="tickbox"><input type="checkbox" bind:checked={asStart} /> Use for new chats</label>
    {/if}
  {/if}
  <div class="acts">
    <button type="button" class="w-btn" onclick={oncancel}>Cancel</button>
    <button class="w-btn primary" disabled={!text || !!error}>{edit ? 'Save' : `Add to ${PROVIDERS[provider].label}`}</button>
  </div>
</form>

<style>
  form { display: grid; gap: 12px; }
  .fl { display: block; margin-bottom: 5px; font-size: 12px; font-weight: 600; color: var(--muted); }
  .how { font-weight: 400; }
  .inp { width: 100%; height: 34px; padding: 0 10px; border: 1px solid var(--border); border-radius: 8px; background: var(--surface); color: var(--text); font: inherit; font-size: 13px; }
  .inp.mono { font-family: var(--mono); font-size: 12.5px; }
  .inp:focus { outline: none; border-color: var(--accent); box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent-fill) 18%, transparent); }
  .inp[aria-invalid='true'] { border-color: var(--danger); }
  .say { margin: 0; padding: 8px 10px; border-radius: 8px; background: var(--surface-2); font-size: 12.5px; line-height: 1.45; overflow-wrap: anywhere; }
  .say b { font-weight: 600; }
  .say.ok { background: color-mix(in srgb, var(--ok) 11%, var(--surface)); }
  .say.bad { background: var(--danger-bg); color: var(--danger); }
  .pills { display: flex; flex-wrap: wrap; gap: 6px; }
  .pill { display: inline-flex; align-items: center; gap: 5px; height: 26px; padding: 0 10px; border: 1px solid var(--border); border-radius: 999px; background: transparent; color: var(--muted); font: inherit; font-size: 12px; cursor: pointer; }
  .pill:hover { color: var(--text); background: var(--surface-2); }
  .pill[aria-checked='true'] { background: var(--accent-soft); color: var(--accent); border-color: transparent; font-weight: 600; }
  .note { margin: 0; font-size: 12.5px; color: var(--muted); line-height: 1.45; }
  .tickbox { display: flex; align-items: center; gap: 8px; font-size: 13px; cursor: pointer; }
  .tickbox input { width: 15px; height: 15px; margin: 0; accent-color: var(--accent-fill); }
  .acts { display: flex; justify-content: flex-end; gap: 8px; }
</style>
