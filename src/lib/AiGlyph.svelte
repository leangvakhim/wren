<script lang="ts">
  import type { Provider } from './types';

  /** A small mark for each AI in its chart colour (not the vendors' logos). */
  let { provider, size = 20, github = false, live = false, round = false }: {
    provider: Provider;
    size?: number;
    /** A GitHub account is set for this pane. */
    github?: boolean;
    /** The pane is working: a soft pulsing ring. */
    live?: boolean;
    round?: boolean;
  } = $props();
  const s = $derived(Math.round(size * 0.65));
</script>

<span class="glyph {provider}" class:live class:round style:width="{size}px" style:height="{size}px" aria-hidden="true">
  <svg width={s} height={s} viewBox="0 0 24 24">
    {#if provider === 'claude'}
      <path d="M12 5v14M5 12h14M7 7l10 10M17 7 7 17" stroke="#fff" stroke-width="2.6" stroke-linecap="round" />
    {:else if provider === 'codex'}
      <path d="M12 4.5 18.5 8.2v7.6L12 19.5 5.5 15.8V8.2z" stroke="#fff" stroke-width="2.4" fill="none" stroke-linejoin="round" />
    {:else}
      <path d="M12 5.5 19 18H5z" stroke="#fff" stroke-width="2.4" fill="none" stroke-linejoin="round" />
    {/if}
  </svg>
  {#if github}
    <span class="gh">
      <svg width="8" height="8" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><path d="M9 19c-4.3 1.4-4.3-2.5-6-3m12 5v-3.5c0-1 .1-1.4-.5-2 2.8-.3 5.5-1.4 5.5-6a4.6 4.6 0 0 0-1.3-3.2 4.2 4.2 0 0 0-.1-3.2s-1.1-.3-3.5 1.3a12.3 12.3 0 0 0-6.2 0C6.5 2.8 5.4 3.1 5.4 3.1a4.2 4.2 0 0 0-.1 3.2A4.6 4.6 0 0 0 4 9.5c0 4.6 2.7 5.7 5.5 6-.6.6-.6 1.2-.5 2V21" /></svg>
    </span>
  {/if}
</span>

<style>
  .glyph { position: relative; display: inline-grid; place-items: center; border-radius: 6px; flex: none; }
  .glyph.round { border-radius: 50%; }
  .claude { background: var(--series-claude); }
  .codex { background: var(--series-codex); }
  .antigravity { background: var(--series-antigravity); }
  .gh {
    position: absolute; right: -4px; bottom: -4px; width: 12px; height: 12px; border-radius: 50%;
    display: grid; place-items: center; background: var(--text); color: var(--surface); box-shadow: 0 0 0 2px var(--surface);
  }
  .live::before {
    content: ''; position: absolute; inset: -3px; border-radius: 8px; border: 2px solid var(--accent-fill);
    animation: ring 1.6s ease-in-out infinite;
  }
  @keyframes ring { 0%, 100% { opacity: 0.25; } 50% { opacity: 1; } }
  @media (prefers-reduced-motion: reduce) { .live::before { animation: none; opacity: 0.8; } }
</style>
