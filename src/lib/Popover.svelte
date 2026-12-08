<script lang="ts">
  import { tick, type Snippet } from 'svelte';

  /**
   * A small menu anchored to a button (pane header, message box, top bar).
   * Fixed position so a pane's rounded, clipped box never cuts it off; it opens
   * below the button, or above when there's no room. `data-overlay` makes the
   * native browser panel step aside while it's open.
   */
  let {
    open = $bindable(false),
    anchor,
    width = 300,
    label,
    role = 'menu',
    bare = false,
    children,
  }: {
    open?: boolean;
    anchor: HTMLElement | undefined;
    width?: number;
    label: string;
    role?: 'menu' | 'dialog' | 'listbox';
    /** No padding or scrolling of its own: the content lays itself out (a list that scrolls + a fixed footer). */
    bare?: boolean;
    children: Snippet;
  } = $props();

  let el = $state<HTMLDivElement>();
  let top = $state(0);
  let left = $state(0);

  function place() {
    if (!anchor || !el) return;
    const r = anchor.getBoundingClientRect();
    const pw = el.offsetWidth;
    const ph = el.offsetHeight;
    let t = r.bottom + 6;
    if (t + ph > innerHeight - 8 && r.top - ph - 6 >= 8) t = r.top - ph - 6;
    if (t + ph > innerHeight - 8) t = Math.max(8, innerHeight - 8 - ph);
    let l = r.left;
    if (l + pw > innerWidth - 8) l = r.right - pw;
    top = t;
    left = Math.max(8, Math.min(l, innerWidth - 8 - pw));
  }

  const ITEMS = 'input:not(:disabled), [role^="menuitem"]:not(:disabled), [role="option"]:not(:disabled), [role="switch"]:not(:disabled), .pm-btn:not(:disabled), .seg button';

  $effect(() => {
    if (!open) return;
    tick().then(() => {
      place();
      el?.querySelector<HTMLElement>(ITEMS)?.focus({ preventScroll: true });
    });
    const down = (e: PointerEvent) => {
      const t = e.target as Node;
      if (el?.contains(t) || anchor?.contains(t)) return;
      open = false;
    };
    const again = () => place();
    window.addEventListener('pointerdown', down, true);
    window.addEventListener('resize', again);
    const ro = new ResizeObserver(again);
    if (el) ro.observe(el);
    return () => {
      window.removeEventListener('pointerdown', down, true);
      window.removeEventListener('resize', again);
      ro.disconnect();
    };
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      open = false;
      anchor?.focus();
      return;
    }
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    const items = [...(el?.querySelectorAll<HTMLElement>(ITEMS) ?? [])];
    if (!items.length) return;
    e.preventDefault();
    const at = items.indexOf(document.activeElement as HTMLElement);
    const next = at < 0 ? 0 : (at + (e.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length;
    items[next].focus();
  }
</script>

{#if open}
  <div class="pop" class:bare bind:this={el} data-overlay {role} aria-label={label} tabindex="-1" style:top="{top}px" style:left="{left}px" style:width="{width}px" {onkeydown}>
    {@render children()}
  </div>
{/if}

<style>
  .pop {
    position: fixed;
    z-index: 60;
    max-width: calc(100vw - 16px);
    max-height: min(560px, calc(100vh - 24px));
    overflow-y: auto;
    padding: 6px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 12px;
    box-shadow: 0 18px 44px rgb(0 0 0 / 0.18), 0 2px 6px rgb(0 0 0 / 0.08);
    animation: popin 0.14s ease-out;
    outline: none;
  }
  .pop.bare { padding: 0; overflow: hidden; display: flex; flex-direction: column; background: var(--bg); }
  :global([data-theme='dark']) .pop { box-shadow: 0 18px 44px rgb(0 0 0 / 0.55), 0 2px 6px rgb(0 0 0 / 0.3); }
  @keyframes popin { from { opacity: 0; transform: translateY(-3px); } }
  @media (prefers-reduced-motion: reduce) { .pop { animation: none; } }
</style>
