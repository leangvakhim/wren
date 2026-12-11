<script lang="ts">
  import type { Mode } from './types';
  let { mode, size = 15 }: { mode: Mode; size?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  {#if mode === 'study'}
    <path d="M2 4h6a4 4 0 0 1 4 4v13a3 3 0 0 0-3-3H2z" /><path d="M22 4h-6a4 4 0 0 0-4 4v13a3 3 0 0 1 3-3h7z" />
  {:else if mode === 'design'}
    <path d="M12 21a9 9 0 1 1 9-9c0 2.2-1.8 3.5-3.6 3.5h-2.1a1.8 1.8 0 0 0-1.3 3.1c.4.4.6.9.6 1.4 0 .6-.5 1-1.1 1z" /><circle cx="7.5" cy="11" r="1.2" fill="currentColor" stroke="none" /><circle cx="10.5" cy="7" r="1.2" fill="currentColor" stroke="none" /><circle cx="15" cy="7.5" r="1.2" fill="currentColor" stroke="none" />
  {:else if mode === 'illustrate'}
    <rect x="3" y="3" width="18" height="18" rx="2" /><circle cx="9" cy="9" r="2" /><path d="m21 15-3.1-3.1a2 2 0 0 0-2.8 0L6 21" />
  {:else if mode === 'visualize'}
    <path d="M3 3v18h18" /><path d="M7 15c3-8 6 4 9-4 1-2.5 2.5-3.5 4-3" />
  {:else}
    <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h5" /><path d="M14 2v6h6v3" /><circle cx="16" cy="16" r="3" /><path d="m21 21-2.8-2.8" />
  {/if}
</svg>
