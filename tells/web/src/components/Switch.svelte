<script lang="ts">
  let { label, checked, onchange }: { label: string; checked: boolean; onchange: (on: boolean) => void } = $props();
  const id = $props.id();
</script>

<div class="flex items-center justify-between gap-3">
  <span id={id} class="text-sm">{label}</span>
  <button
    type="button"
    role="switch"
    aria-checked={checked}
    aria-labelledby={id}
    class={['switch', (checked) && 'on']}
    onclick={() => onchange(!checked)}
  >
    <span class="knob"></span>
  </button>
</div>

<style>
  .switch {
    position: relative; width: 40px; height: 24px; flex: none;
    border-radius: var(--radius-full); border: 1px solid var(--color-control);
    background: var(--color-sheet);
    transition: background-color var(--duration-fast) var(--ease-standard);
  }
  .knob {
    position: absolute; top: 3px; left: 3px; width: 16px; height: 16px;
    border-radius: var(--radius-full); background: var(--color-control);
    transition: transform var(--duration-fast) var(--ease-standard);
  }
  .on { background: var(--color-ink); border-color: var(--color-ink); }
  .on .knob { transform: translateX(16px); background: var(--color-paper); }
</style>
