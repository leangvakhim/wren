<script lang="ts">
  /** An on/off switch (role="switch"); `onchange` gets the new value. */
  let {
    checked = $bindable(false),
    label,
    disabled = false,
    onchange,
  }: { checked?: boolean; label: string; disabled?: boolean; onchange?: (v: boolean) => void } = $props();
</script>

<button
  class="switch"
  type="button"
  role="switch"
  aria-checked={checked}
  aria-label={label}
  {disabled}
  onclick={() => {
    checked = !checked;
    onchange?.(checked);
  }}
></button>

<style>
  .switch {
    position: relative; width: 36px; height: 22px; padding: 0; flex: none; cursor: pointer;
    border: 0; border-radius: 999px; background: color-mix(in srgb, var(--muted) 45%, var(--surface-2));
    transition: background 0.15s;
  }
  .switch::after {
    content: ''; position: absolute; top: 3px; left: 3px; width: 16px; height: 16px; border-radius: 50%;
    background: #fff; box-shadow: 0 1px 2px rgb(0 0 0 / 0.25); transition: transform 0.15s;
  }
  .switch[aria-checked='true'] { background: var(--ok); }
  .switch[aria-checked='true']::after { transform: translateX(14px); }
  .switch:disabled { opacity: 0.45; cursor: default; }
  @media (prefers-reduced-motion: reduce) {
    .switch, .switch::after { transition: none; }
  }
</style>
