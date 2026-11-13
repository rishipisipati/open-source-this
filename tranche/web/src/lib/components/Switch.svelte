<script lang="ts">
  interface Props {
    id: string;
    label: string;
    checked: boolean;
    hint?: string | null;
    disabled?: boolean;
    labelHidden?: boolean;
    onchange?: (v: boolean) => void;
  }
  let { id, label, checked = $bindable(false), hint = null, disabled = false, labelHidden = false, onchange }: Props = $props();
  function toggle() {
    if (disabled) return;
    checked = !checked;
    onchange?.(checked);
  }
</script>

<div class="flex items-start gap-2.5">
  <button
    {id}
    type="button"
    role="switch"
    aria-checked={checked}
    aria-labelledby="{id}-label"
    aria-describedby={hint ? `${id}-hint` : undefined}
    aria-disabled={disabled ? 'true' : undefined}
    class="relative mt-0.5 h-4 w-7 shrink-0 rounded-pill transition-colors duration-[var(--duration-fast)] {checked ? 'bg-accent' : 'bg-border-strong'} {disabled ? 'opacity-45' : ''}"
    onclick={toggle}
  >
    <span
      class="absolute top-0.5 size-3 rounded-full bg-surface-raised shadow-sm transition-[left] duration-[var(--duration-fast)] {checked ? 'left-[14px] !bg-accent-contrast' : 'left-0.5'}"
    ></span>
  </button>
  <div class={labelHidden ? 'vh' : ''}>
    <span id="{id}-label" class="text-sm text-text">{label}</span>
    {#if hint}<p id="{id}-hint" class="field-hint mt-0.5">{hint}</p>{/if}
  </div>
</div>
