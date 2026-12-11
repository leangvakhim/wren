<script lang="ts">
  import Popover from './Popover.svelte';
  import { DEFAULT_CUSTOM, DPI_CHOICES, SIZE_PRESETS, aiPicturesOn, currentSize, pixels, sizeLabel, type Unit } from './imageSizes';
  import type { PaneConfig, Provider } from './types';

  /**
   * Illustrate mode's size chip in the message box: journal / print / screen
   * presets, a custom size, and whether the AI may paint pictures with an
   * image model. Changes apply from the next message (sent as a note); the
   * pane's settings are saved with the window state.
   */
  let {
    config = $bindable(),
    provider,
    disabled = false,
  }: { config: PaneConfig; provider: Provider; disabled?: boolean } = $props();

  let open = $state(false);
  let anchor = $state<HTMLElement>();
  let query = $state('');

  const size = $derived(currentSize(config));
  const ai = $derived(aiPicturesOn(config));
  const custom = $derived({ ...DEFAULT_CUSTOM, ...config.imageCustom });
  const list = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return q ? SIZE_PRESETS.filter((p) => `${p.name} ${p.group}`.toLowerCase().includes(q)) : SIZE_PRESETS;
  });

  $effect(() => {
    if (!open) query = '';
  });

  function set(patch: Partial<PaneConfig>) {
    Object.assign(config, patch);
  }
  function pick(id: string) {
    // A new size starts with its own picture rule.
    set({ imageSize: id, imageAi: null });
    if (id !== 'custom') open = false;
  }
  function setCustom(patch: Partial<NonNullable<PaneConfig['imageCustom']>>) {
    const next = { ...custom, ...patch };
    if (!(next.w > 0 && next.h > 0)) return;
    set({ imageSize: 'custom', imageCustom: next });
  }
  const dims = (w: number, h: number, unit: Unit, dpi: number) => {
    const px = pixels(w, h, unit, dpi);
    return unit === 'px' ? `${px.w} × ${px.h} px` : `${w} × ${h} ${unit} · ${px.w} × ${px.h} px`;
  };
  const noTool = $derived(provider === 'claude');
</script>

<button
  bind:this={anchor}
  type="button"
  class="chip"
  {disabled}
  aria-haspopup="dialog"
  aria-expanded={open}
  title={`Image size and pictures: ${sizeLabel(config)}${ai ? '' : ' · no AI pictures'}`}
  onclick={() => (open = !open)}
>
  <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 9V5a2 2 0 0 1 2-2h4M15 3h4a2 2 0 0 1 2 2v4M21 15v4a2 2 0 0 1-2 2h-4M9 21H5a2 2 0 0 1-2-2v-4" /></svg>
  <span class="nm">{size ? size.name : 'Size: automatic'}</span>
  {#if size}<span class="px">{dims(size.w, size.h, size.unit, size.dpi).split(' · ').pop()}</span>{/if}
  {#if !ai}<span class="vec" title="Vector only: no AI-painted pictures">vector</span>{/if}
</button>

<Popover bind:open {anchor} width={360} label="Image size" role="dialog">
  <label class="pm-search">
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7" /><path d="m20 20-3.5-3.5" /></svg>
    <span class="sr">Search sizes</span>
    <input bind:value={query} placeholder="Search sizes (journal, poster, slide…)" autocomplete="off" spellcheck="false" />
  </label>
  <div class="list" role="listbox" aria-label="Sizes">
    {#if !query}
      <button class="pm-item" role="option" aria-selected={!size} onclick={() => pick('auto')}>
        <span class="pm-t"><span>Automatic</span><small>The AI picks a size that fits, at 300 dpi</small></span>
        <svg class="pm-ck" width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" aria-hidden="true"><path d="m5 12 5 5 9-10" /></svg>
      </button>
    {/if}
    {#each list as p, i (p.id)}
      {#if i === 0 || list[i - 1].group !== p.group}<div class="pm-sec">{p.group}</div>{/if}
      <button class="pm-item" role="option" aria-selected={config.imageSize === p.id} onclick={() => pick(p.id)} title={p.rules ?? ''}>
        <span class="pm-t"><span>{p.name}</span><small>{dims(p.w, p.h, p.unit, p.dpi)} · {p.dpi} dpi</small></span>
        <svg class="pm-ck" width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" aria-hidden="true"><path d="m5 12 5 5 9-10" /></svg>
      </button>
    {:else}
      <p class="pm-foot">No size matches “{query}”. Use a custom size below.</p>
    {/each}
    <div class="pm-sec">Custom</div>
    <button class="pm-item" role="option" aria-selected={config.imageSize === 'custom'} onclick={() => pick('custom')}>
      <span class="pm-t"><span>Custom size</span><small>{dims(custom.w, custom.h, custom.unit, custom.dpi)} · {custom.dpi} dpi</small></span>
      <svg class="pm-ck" width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" aria-hidden="true"><path d="m5 12 5 5 9-10" /></svg>
    </button>
    {#if config.imageSize === 'custom'}
      <div class="custom">
        <label>W <input type="number" min="0.1" step="any" value={custom.w} onchange={(e) => setCustom({ w: Number(e.currentTarget.value) })} /></label>
        <span aria-hidden="true">×</span>
        <label>H <input type="number" min="0.1" step="any" value={custom.h} onchange={(e) => setCustom({ h: Number(e.currentTarget.value) })} /></label>
        <select aria-label="Unit" value={custom.unit} onchange={(e) => setCustom({ unit: e.currentTarget.value as Unit })}>
          <option value="px">px</option><option value="mm">mm</option><option value="in">in</option>
        </select>
        <select aria-label="Resolution" value={custom.dpi} onchange={(e) => setCustom({ dpi: Number(e.currentTarget.value) })}>
          {#each DPI_CHOICES as d (d)}<option value={d}>{d} dpi</option>{/each}
        </select>
      </div>
    {/if}
  </div>
  <div class="pm-hr"></div>
  <div class="pm-row">
    <span class="pm-t">
      <span>AI-painted pictures</span>
      <small class="wrap">
        {#if noTool}Claude Code has no image generator: it draws everything as vector art either way.
        {:else if ai}Pictorial parts may come from {provider === 'codex' ? "Codex's image generator" : 'the AI’s image tool'}; text and layout stay vector.
        {:else}Off: every element is drawn as vector art, no image model.{/if}
      </small>
    </span>
    <button class="pm-switch" role="switch" aria-checked={ai && !noTool} aria-label="AI-painted pictures" disabled={noTool} onclick={() => set({ imageAi: !ai })}></button>
  </div>
  {#if size?.preset?.policy}
    <p class="pm-lock">
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M12 9v4M12 17h.01" /><path d="M10.3 3.9 1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z" /></svg>
      <span>{size.preset.policy}{ai ? ' AI pictures are on for this size.' : ''} Rules change: check the journal's own page.</span>
    </p>
  {/if}
  <p class="pm-foot">Wren exports every new version to images/export/ as PNG and TIFF (at this dpi), PDF and SVG.</p>
</Popover>

<style>
  .chip {
    display: inline-flex; align-items: center; gap: 6px; height: 30px; padding: 0 9px; border: 0; border-radius: 8px;
    background: transparent; color: var(--muted); font: inherit; font-size: 13px; cursor: pointer; min-width: 0; flex: 0 1 auto;
  }
  .chip:hover:not(:disabled), .chip[aria-expanded='true'] { background: var(--surface-2); color: var(--text); }
  .chip:disabled { opacity: 0.5; cursor: default; }
  .chip svg { flex: none; }
  .nm { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 22ch; }
  .px { font-variant-numeric: tabular-nums; font-size: 12px; white-space: nowrap; }
  .vec { font-size: 11px; padding: 1px 6px; border-radius: 99px; border: 1px solid var(--border); white-space: nowrap; }
  .list { max-height: min(360px, 50vh); overflow: auto; }
  .custom { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; padding: 4px 8px 8px; font-size: 12px; color: var(--muted); }
  .custom label { display: inline-flex; align-items: center; gap: 4px; }
  .custom input { width: 68px; }
  .custom input, .custom select {
    height: 28px; padding: 0 6px; border: 1px solid var(--border); border-radius: 6px; background: var(--surface); color: var(--text); font: inherit; font-size: 12px;
  }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); }
  :global(.pane[data-w='s']) .px, :global(.pane[data-w='xs']) .px { display: none; }
  :global(.pane[data-w='xs']) .nm { max-width: 9ch; }
</style>
