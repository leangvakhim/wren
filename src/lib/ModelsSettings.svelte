<script lang="ts">
  import ModelForm from './ModelForm.svelte';
  import { bestAccountId } from './accounts.svelte';
  import { effortLabel, ensureModels } from './models.svelte';
  import { modelsFor, moveModel, myModels, removeModel, setStart, startWith } from './myModels.svelte';
  import { PROVIDERS, type ModelInfo, type Provider } from './types';

  /** Settings → Models: your own models, their order, and what new chats start with. */
  let provider = $state<Provider>('claude');
  let adding = $state(false);
  let editing = $state<string | null>(null);
  let removing = $state<string | null>(null);

  const accountId = $derived(bestAccountId(provider));
  $effect(() => ensureModels(provider, accountId));
  const list = $derived(modelsFor(provider, accountId));
  const label = $derived(PROVIDERS[provider].label);
  const chosen = $derived(myModels.start[provider] ? startWith(provider, accountId) : null);
  const defaultInfo = $derived(list?.find((m) => m.is_default));
  const startInfo = $derived(chosen ? (list?.find((m) => m.id === chosen.model || m.resolved === chosen.model) ?? (chosen.model ? undefined : defaultInfo)) : undefined);
  const isStart = (m: ModelInfo) => !!chosen && startInfo?.id === m.id;

  const LAST = '__last';
  function pickStart(id: string) {
    if (id === LAST) return setStart(provider, null);
    const m = list?.find((x) => x.id === id);
    setStart(provider, { model: id, effort: chosen && m?.efforts.includes(chosen.effort) ? chosen.effort : '' });
  }
  const range = (e: string[]) => (!e.length ? 'no effort levels' : e.length === 1 ? effortLabel(e[0]) : `${effortLabel(e[0])} to ${effortLabel(e[e.length - 1])}`);

  function show(p: Provider) {
    provider = p;
    adding = false;
    editing = removing = null;
  }
</script>

<div class="w-seg ais" role="group" aria-label="AI">
  {#each Object.keys(PROVIDERS) as p (p)}
    <button aria-pressed={provider === p} onclick={() => show(p as Provider)}>{PROVIDERS[p as Provider].label}</button>
  {/each}
</div>

<div class="w-card">
  <div class="w-srow start">
    <div class="t"><b>New chats start with</b><small>Picking another model in one chat doesn't change this.</small></div>
    <span class="picks">
      <select aria-label="Model for new chats" value={chosen ? (startInfo?.id ?? chosen.model) : LAST} onchange={(e) => pickStart(e.currentTarget.value)}>
        <option value={LAST}>The pane's last model</option>
        {#if chosen && !startInfo && chosen.model}<option value={chosen.model}>{chosen.model}</option>{/if}
        {#each list ?? [] as m (m.id)}<option value={m.id}>{m.label}</option>{/each}
      </select>
      {#if chosen}
        <select aria-label="Effort for new chats" value={chosen.effort} disabled={!startInfo?.efforts.length} onchange={(e) => setStart(provider, { model: chosen.model, effort: e.currentTarget.value })}>
          <option value="">Auto</option>
          {#each startInfo?.efforts ?? [] as e (e)}<option value={e}>{effortLabel(e)}</option>{/each}
        </select>
      {/if}
    </span>
  </div>
</div>

<div class="lhead">
  <span>{list ? `${list.length} models` : 'Loading the models…'}</span>
  {#if !adding}
    <button class="w-btn" onclick={() => { adding = true; editing = removing = null; }}>
      <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>
      Add a model
    </button>
  {/if}
</div>

{#if adding}
  <div class="w-card pad">
    {#key provider}<ModelForm {provider} {accountId} oncancel={() => (adding = false)} ondone={() => (adding = false)} />{/key}
  </div>
{/if}

{#if list?.length}
  <ul class="w-card models">
    {#each list as m, i (m.id)}
      <li>
        {#if editing === m.id}
          <div class="edit"><b>{m.label}</b><ModelForm {provider} {accountId} edit={m} oncancel={() => (editing = null)} ondone={() => (editing = null)} /></div>
        {:else}
          <span class="dot {provider}" aria-hidden="true"></span>
          <div class="t">
            <div class="l1"><b>{m.label}</b>{#if isStart(m)}<span class="w-chip on">New chats</span>{/if}{#if m.mine}<span class="w-chip">{m.replaces ? `Added by you, replaces ${m.replaces}` : 'Added by you'}</span>{/if}</div>
            <div class="l2"><code>{m.resolved ?? m.id}</code> · {range(m.efforts)}</div>
          </div>
          <span class="acts">
            <button class="w-icon sm" disabled={i === 0} onclick={() => moveModel(provider, list.map((x) => x.id), m.id, -1)} aria-label={`Move ${m.label} up`} title="Move up"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 19V5M6 11l6-6 6 6" /></svg></button>
            <button class="w-icon sm" disabled={i === list.length - 1} onclick={() => moveModel(provider, list.map((x) => x.id), m.id, 1)} aria-label={`Move ${m.label} down`} title="Move down"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 5v14M6 13l6 6 6-6" /></svg></button>
            {#if m.mine}
              <button class="w-icon sm" onclick={() => { editing = m.id; adding = false; removing = null; }} aria-label={`Edit ${m.label}`} title="Edit the name and effort levels"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 20h9M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z" /></svg></button>
              <button class="w-icon sm" onclick={() => (removing = m.id)} aria-label={`Remove ${m.label}`} title="Remove"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 6h18M8 6V4h8v2M19 6l-1 14H6L5 6" /></svg></button>
            {:else}
              <span class="own" title={`This model comes from ${label} itself`}><svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="11" width="16" height="10" rx="2" /><path d="M8 11V7a4 4 0 0 1 8 0v4" /></svg><span class="sr">Comes from {label}</span></span>
            {/if}
          </span>
          {#if removing === m.id}
            <div class="w-confirm ask" role="alertdialog" aria-label={`Remove ${m.label}?`}>
              <div class="msg"><b>Remove {m.label}?</b>{m.replaces ? `${m.replaces} comes back in its place.` : `Chats that use it go back to ${label}'s default.`}</div>
              <button class="w-btn" onclick={() => (removing = null)}>Keep</button>
              <button class="w-btn danger" onclick={() => { removing = null; removeModel(provider, m.id); }}>Remove</button>
            </div>
          {/if}
        {/if}
      </li>
    {/each}
  </ul>
{:else if list}
  <p class="w-note">Couldn't read {label}'s model list. You can still add a model by its id.</p>
{/if}
<p class="w-note">When {label}'s own list has a model you added, Wren uses that entry and your chats continue with it.</p>

<style>
  .ais { margin-bottom: 14px; }
  .start { flex-wrap: wrap; }
  .start .t { min-width: 200px; }
  .picks { display: flex; gap: 6px; flex-wrap: wrap; }
  .picks select { max-width: 190px; font-size: 13px; }
  .lhead { display: flex; align-items: center; justify-content: space-between; margin: 18px 2px 8px; font-size: 12px; font-weight: 600; color: var(--muted); }
  .pad { padding: 14px; margin-bottom: 10px; }
  .models { list-style: none; margin: 0; padding: 0; }
  li { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; padding: 9px 8px 9px 14px; }
  li + li { border-top: 1px solid var(--border); }
  .dot { width: 7px; height: 7px; border-radius: 50%; flex: none; }
  .dot.claude { background: var(--series-claude); }
  .dot.codex { background: var(--series-codex); }
  .dot.antigravity { background: var(--series-antigravity); }
  li > .t { flex: 1; min-width: 160px; }
  .l1 { display: flex; align-items: center; gap: 3px 7px; flex-wrap: wrap; font-size: 13.5px; }
  .l1 b { font-weight: 600; }
  .w-chip.on { color: var(--accent); background: var(--accent-soft); border-color: transparent; font-weight: 600; }
  .l2 { font-size: 12px; color: var(--muted); overflow-wrap: anywhere; }
  .l2 code { font-size: 11.5px; }
  .acts { display: flex; align-items: center; gap: 2px; }
  .acts .w-icon.sm { width: 26px; height: 26px; }
  .acts .w-icon:disabled { opacity: 0.35; cursor: default; }
  .own { display: grid; place-items: center; width: 26px; height: 26px; color: var(--muted); }
  .edit { width: 100%; padding: 4px 6px 4px 0; display: grid; gap: 10px; }
  .edit > b { font-weight: 600; font-size: 13.5px; }
  .ask { width: 100%; margin: 2px 0 0; }
</style>
