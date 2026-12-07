<script lang="ts" module>
  export type WinTab = {
    key: string;
    label: string;
    /** Inner SVG markup (paths) of a 24×24 line icon. */
    icon: string;
    /** Dot after the label: something needs a look (warn) or is urgent (critical). */
    att?: 'warn' | 'critical' | '';
    attLabel?: string;
    count?: number | null;
    /** Red tab (Reset Wren). */
    danger?: boolean;
    /** Space above this tab. */
    gap?: boolean;
  };
</script>

<script lang="ts">
  /**
   * The window layout shared by Accounts-style windows: tabs on the left, a
   * header (title + ⓘ + one short line + actions + ×), and the tab's content.
   * Esc and a click outside close the ⓘ first, then the window; `busy()`
   * keeps it open (a sign-in or a reset running).
   */
  import type { Snippet } from 'svelte';
  import { outsideClose } from './outsideClose';

  let {
    open = $bindable(false),
    tab = $bindable(''),
    id,
    title,
    tabs,
    foot = '',
    heading,
    line = '',
    info = [],
    infoBody,
    right,
    children,
    sheetTitle = '',
    sheet,
    onback,
    busy = () => false,
    wide = false,
    onopen,
    onclose,
    oncancel,
  }: {
    open: boolean;
    tab: string;
    /** Prefix for element ids (unique per window). */
    id: string;
    title: string;
    tabs: WinTab[];
    /** Quiet line at the bottom of the tab column (with a lock). */
    foot?: string;
    heading: string;
    line?: string;
    /** Paragraphs behind the ⓘ next to the heading. */
    info?: string[];
    infoBody?: Snippet;
    /** Actions on the right of the header (before ×). */
    right?: Snippet;
    children: Snippet;
    /** When set, the window shows `sheet` full width with a Back button instead of the tabs. */
    sheetTitle?: string;
    sheet?: Snippet;
    onback?: () => void;
    busy?: () => boolean;
    wide?: boolean;
    onopen?: () => void;
    onclose?: () => void;
    /** Esc: return true when the window handled it itself (e.g. closed an inner confirm). */
    oncancel?: () => boolean;
  } = $props();

  let dlg: HTMLDialogElement | undefined = $state();
  let showInfo = $state(false);

  $effect(() => {
    if (!dlg) return;
    if (open && !dlg.open) {
      dlg.showModal();
      onopen?.();
    }
    if (!open && dlg.open) dlg.close();
  });

  // A new tab starts with the ⓘ closed.
  $effect(() => {
    void tab;
    showInfo = false;
  });

  function onCancel(e: Event) {
    if (showInfo) {
      e.preventDefault();
      showInfo = false;
    } else if (sheetTitle) {
      e.preventDefault();
      onback?.();
    } else if (oncancel?.()) {
      e.preventDefault();
    }
  }

  function onPointerDown(e: PointerEvent) {
    if (showInfo && !(e.target as HTMLElement).closest('.pop, .infobtn')) showInfo = false;
  }

  function tabKeys(e: KeyboardEvent) {
    if (!['ArrowDown', 'ArrowUp', 'ArrowLeft', 'ArrowRight'].includes(e.key)) return;
    e.preventDefault();
    const d = e.key === 'ArrowDown' || e.key === 'ArrowRight' ? 1 : -1;
    const i = tabs.findIndex((t) => t.key === tab);
    tab = tabs[(i + d + tabs.length) % tabs.length].key;
    dlg?.querySelector<HTMLElement>(`[data-tab="${tab}"]`)?.focus();
  }

  const hasInfo = $derived(info.length > 0 || !!infoBody);
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<dialog
  bind:this={dlg}
  class:wide
  use:outsideClose={busy}
  onclose={() => { open = false; onclose?.(); }}
  oncancel={onCancel}
  onpointerdown={onPointerDown}
  aria-labelledby={`${id}-title`}
>
  {#if sheetTitle && sheet}
    <div class="sheethead">
      <button class="w-icon" onclick={() => onback?.()} aria-label="Back" title="Back">
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m15 6-6 6 6 6" /></svg>
      </button>
      <h2 id={`${id}-title`}>{sheetTitle}</h2>
      <button class="w-icon" onclick={() => (open = false)} aria-label="Close">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
      </button>
    </div>
    <div class="sheet">{@render sheet()}</div>
  {:else}
    <div class="win">
      <nav class="nav" aria-label={title}>
        <h2 id={`${id}-title`}>{title}</h2>
        <div class="tabs" role="tablist" aria-label={title} tabindex="-1" onkeydown={tabKeys}>
          {#each tabs as t (t.key)}
            <button
              class="tab"
              class:danger={t.danger}
              class:gap={t.gap}
              role="tab"
              data-tab={t.key}
              id={`${id}-tab-${t.key}`}
              aria-selected={tab === t.key}
              aria-controls={`${id}-panel`}
              tabindex={tab === t.key ? 0 : -1}
              onclick={() => (tab = t.key)}
            >
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html t.icon}</svg>
              <span class="lbl">{t.label}</span>
              {#if t.att}
                <span class={`att ${t.att}`} title={t.attLabel ?? 'Needs a look'}></span>
                <span class="sr">, {t.attLabel ?? 'needs a look'}</span>
              {/if}
              {#if t.count}<span class="count">{t.count}</span>{/if}
            </button>
          {/each}
        </div>
        {#if foot}
          <p class="foot">
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="11" width="16" height="10" rx="2" /><path d="M8 11V7a4 4 0 0 1 8 0v4" /></svg>
            <span>{foot}</span>
          </p>
        {/if}
      </nav>

      <div class="content" id={`${id}-panel`} role="tabpanel" aria-labelledby={`${id}-tab-${tab}`}>
        <div class="head">
          <div class="titles">
            <h3>
              {heading}
              {#if hasInfo}
                <span class="info">
                  <button class="w-icon sm infobtn" onclick={() => (showInfo = !showInfo)} aria-label={`About ${heading}`} aria-expanded={showInfo}>
                    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="9" /><path d="M12 11v5M12 8h.01" /></svg>
                  </button>
                  {#if showInfo}
                    <div class="pop" role="note">
                      {#each info as p}<p>{p}</p>{/each}
                      {#if infoBody}{@render infoBody()}{/if}
                    </div>
                  {/if}
                </span>
              {/if}
            </h3>
            {#if line}<p>{line}</p>{/if}
          </div>
          {#if right}<div class="right">{@render right()}</div>{/if}
          <button class="w-icon" onclick={() => (open = false)} aria-label="Close">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
          </button>
        </div>
        <div class="scroll">{@render children()}</div>
      </div>
    </div>
  {/if}
</dialog>

<style>
  dialog {
    width: min(840px, calc(100vw - 40px));
    height: min(620px, calc(100vh - 80px));
    max-height: none;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 14px;
    background: var(--surface);
    color: var(--text);
    overflow: hidden;
    box-shadow: 0 24px 60px rgb(0 0 0 / 0.18), 0 2px 8px rgb(0 0 0 / 0.08);
  }
  dialog.wide { width: min(980px, calc(100vw - 40px)); height: min(700px, calc(100vh - 80px)); }
  dialog[open] { display: flex; flex-direction: column; }
  dialog::backdrop { background: rgb(0 0 0 / 0.45); }

  .win { flex: 1; min-height: 0; display: grid; grid-template-columns: 208px minmax(0, 1fr); }
  .nav { background: var(--surface-2); border-right: 1px solid var(--border); display: flex; flex-direction: column; padding: 18px 10px 14px; min-height: 0; }
  .nav h2 { margin: 0 8px 14px; font-size: 17px; font-weight: 650; letter-spacing: -0.01em; }
  .tabs { display: flex; flex-direction: column; gap: 2px; outline: none; }
  .tab {
    width: 100%; display: flex; align-items: center; gap: 10px; border: 0; background: transparent; text-align: left;
    padding: 8px 10px; border-radius: 8px; color: var(--text); font: inherit; font-size: 13.5px; cursor: pointer;
  }
  .tab.gap { margin-top: 12px; }
  .tab:hover { background: color-mix(in srgb, var(--surface) 60%, transparent); }
  .tab[aria-selected='true'] { background: var(--surface); box-shadow: 0 1px 2px rgb(0 0 0 / 0.08), inset 0 0 0 1px var(--border); font-weight: 600; }
  .tab svg { color: var(--muted); flex: none; }
  .tab[aria-selected='true'] svg { color: var(--text); }
  .tab.danger, .tab.danger svg { color: var(--danger); }
  .lbl { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .count { font-size: 12px; color: var(--muted); font-variant-numeric: tabular-nums; }
  .att { width: 7px; height: 7px; border-radius: 50%; background: var(--status-warning); flex: none; }
  .att.critical { background: var(--status-critical); }
  .foot { margin: auto 0 0; display: flex; gap: 8px; align-items: flex-start; color: var(--muted); font-size: 11.5px; line-height: 1.45; padding: 10px 8px 0; }
  .foot svg { flex: none; margin-top: 1px; }

  .content { display: flex; flex-direction: column; min-height: 0; min-width: 0; }
  .head { display: flex; align-items: flex-start; gap: 10px; padding: 18px 18px 14px 24px; }
  .titles { flex: 1; min-width: 0; }
  h3 { margin: 0; font-size: 17px; font-weight: 650; letter-spacing: -0.01em; display: flex; align-items: center; gap: 6px; }
  .titles > p { margin: 3px 0 0; color: var(--muted); font-size: 12.5px; }
  .right { display: flex; align-items: center; gap: 8px; }
  .scroll { flex: 1; min-height: 0; overflow-y: auto; padding: 0 24px 22px; }

  .info { position: relative; display: inline-flex; }
  .pop {
    position: absolute; top: calc(100% + 6px); left: -8px; z-index: 20; width: 340px; padding: 12px 14px;
    background: var(--surface); border: 1px solid var(--border); border-radius: 10px;
    box-shadow: 0 12px 32px rgb(0 0 0 / 0.16); font-size: 12.5px; font-weight: 400; line-height: 1.55; letter-spacing: 0;
  }
  .pop p { margin: 0; }
  .pop p + p { margin-top: 8px; }
  .pop :global(ul) { margin: 0; padding-left: 16px; display: grid; gap: 6px; }

  .sheethead { display: flex; align-items: center; gap: 8px; padding: 14px 14px 10px 12px; border-bottom: 1px solid var(--border); }
  .sheethead h2 { flex: 1; min-width: 0; margin: 0; font-size: 15px; font-weight: 650; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sheet { flex: 1; min-height: 0; overflow-y: auto; padding: 16px 20px 20px; }

  @media (max-width: 700px) {
    .win { grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr); }
    .nav { border-right: 0; border-bottom: 1px solid var(--border); padding: 14px 12px 10px; }
    .nav h2 { margin: 0 4px 10px; }
    .tabs { flex-direction: row; overflow-x: auto; gap: 4px; }
    .tab { width: auto; flex: none; padding: 6px 10px; }
    .tab.gap { margin-top: 0; }
    .foot { display: none; }
    .head { flex-wrap: wrap; padding: 14px 14px 12px 16px; }
    .scroll { padding: 0 16px 16px; }
  }
</style>
