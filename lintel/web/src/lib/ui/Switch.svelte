<script lang="ts">
  let { checked, onchange, label, disabled = false, size = 'md' }: { checked: boolean; onchange: (v: boolean) => void; label: string; disabled?: boolean; size?: 'sm' | 'md' } = $props();
</script>

<button
  type="button"
  role="switch"
  aria-checked={checked}
  aria-label={label}
  {disabled}
  onclick={() => onchange(!checked)}
  class="relative inline-flex shrink-0 items-center rounded-full border transition-colors
    {size === 'sm' ? 'h-4 w-7' : 'h-5 w-9'}
    {checked ? 'border-accent bg-accent' : 'border-border-strong bg-sunken'} disabled:opacity-50"
>
  <span
    class="absolute rounded-full transition-transform {size === 'sm' ? 'size-3' : 'size-3.5'}
      {checked ? 'bg-on-accent ' + (size === 'sm' ? 'translate-x-3.5' : 'translate-x-[18px]') : 'bg-border-strong translate-x-0.5'}"
  ></span>
</button>
