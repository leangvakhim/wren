<script lang="ts">
  /** A skill's icon: a Mode id, or 'c:<id>' for the user's own skill. */
  let { mode, size = 15 }: { mode: string; size?: number } = $props();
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
  {:else if mode === 'research'}
    <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h5" /><path d="M14 2v6h6v3" /><circle cx="16" cy="16" r="3" /><path d="m21 21-2.8-2.8" />
  {:else if mode === 'journal'}
    <path d="M6 3h13v18H6a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z" /><path d="M4 17.5A2 2 0 0 1 6 16h13" /><path d="M9 7.5h6M9 11h4" />
  {:else if mode === 'ask'}
    <path d="M21 12a8 8 0 0 1-11.8 7L4 20.5l1.5-5A8 8 0 1 1 21 12z" /><path d="M10.2 9.5a2 2 0 1 1 2.8 1.8c-.6.3-1 .8-1 1.5" /><circle cx="12" cy="15.6" r="0.6" fill="currentColor" />
  {:else if mode === 'plan'}
    <path d="M10 6h11M10 12h11M10 18h11" /><path d="m3 6 1.5 1.5L7 5" /><path d="m3 12 1.5 1.5L7 11" /><path d="M3.5 18h3" />
  {:else if mode === 'review'}
    <circle cx="11" cy="11" r="7" /><path d="m20 20-3.5-3.5" /><path d="m8 11 2 2 4-4" />
  {:else if mode === 'tests'}
    <path d="M9 3h6" /><path d="M10 3v6.5L4.6 18.4A1.7 1.7 0 0 0 6 21h12a1.7 1.7 0 0 0 1.4-2.6L14 9.5V3" /><path d="M7.5 15h9" />
  {:else if mode === 'explain'}
    <path d="M9 18h6" /><path d="M10 21h4" /><path d="M12 3a6 6 0 0 0-3.6 10.8c.6.5 1 1.2 1 2V16h5.2v-.2c0-.8.4-1.5 1-2A6 6 0 0 0 12 3z" />
  {:else}
    <path d="M11 3l1.9 4.9 4.9 1.9-4.9 1.9L11 16.6l-1.9-4.9-4.9-1.9 4.9-1.9z" /><path d="M19 14.5l.8 2 2 .8-2 .8-.8 2-.8-2-2-.8 2-.8z" />
  {/if}
</svg>
