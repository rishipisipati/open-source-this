<script lang="ts">
  interface Props {
    id: string;
    label: string;
    checked: boolean;
    hint?: string | null;
    disabled?: boolean;
    onchange?: (v: boolean) => void;
  }
  let { id, label, checked = $bindable(false), hint = null, disabled = false, onchange }: Props = $props();
</script>

<div class="flex items-start gap-2.5">
  <input
    {id}
    type="checkbox"
    class="mt-[3px] size-3.5 shrink-0 accent-[var(--color-accent)]"
    bind:checked
    {disabled}
    aria-describedby={hint ? `${id}-hint` : undefined}
    onchange={() => onchange?.(checked)}
  />
  <div>
    <label for={id} class="text-sm text-text">{label}</label>
    {#if hint}<p id="{id}-hint" class="field-hint mt-0.5">{hint}</p>{/if}
  </div>
</div>
