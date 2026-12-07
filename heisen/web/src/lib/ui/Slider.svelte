<script lang="ts">
  let {
    label,
    value = $bindable(),
    min,
    max,
    unit,
    suffix = '',
    id,
  }: {
    label: string;
    value: number;
    min: number;
    max: number;
    unit: string;
    suffix?: string;
    id: string;
  } = $props();
  const fill = $derived(((value - min) / (max - min)) * 100);
  function key(e: KeyboardEvent) {
    // Shift+arrows step 5 (native range steps 1).
    if (!e.shiftKey) return;
    const d =
      e.key === 'ArrowRight' || e.key === 'ArrowUp'
        ? 5
        : e.key === 'ArrowLeft' || e.key === 'ArrowDown'
          ? -5
          : 0;
    if (!d) return;
    e.preventDefault();
    value = Math.min(max, Math.max(min, value + d));
  }
</script>

<div class="field">
  <div class="flex items-center justify-between">
    <label for={id} class="text-[13px] text-muted">{label}</label>
    <output for={id} class="mono text-[13px] text-text">{value}{suffix}</output>
  </div>
  <input
    {id}
    type="range"
    {min}
    {max}
    step="1"
    bind:value
    onkeydown={key}
    aria-valuetext="{value} {unit}"
    style="--fill:{fill}%"
  />
</div>

<style>
  input[type='range'] {
    appearance: none;
    width: 100%;
    height: 24px;
    background: transparent;
    cursor: pointer;
  }
  input[type='range']::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: 4px;
    background: linear-gradient(to right, var(--h-accent) var(--fill), var(--h-surface-3) var(--fill));
  }
  input[type='range']::-moz-range-track {
    height: 4px;
    border-radius: 4px;
    background: linear-gradient(to right, var(--h-accent) var(--fill), var(--h-surface-3) var(--fill));
  }
  input[type='range']::-webkit-slider-thumb {
    appearance: none;
    width: 14px;
    height: 14px;
    margin-top: -5px;
    border-radius: 999px;
    background: var(--h-surface);
    border: 2px solid var(--h-accent);
  }
  input[type='range']::-moz-range-thumb {
    width: 12px;
    height: 12px;
    border-radius: 999px;
    background: var(--h-surface);
    border: 2px solid var(--h-accent);
  }
  input[type='range']:focus-visible {
    outline: 2px solid var(--h-focus);
    outline-offset: 2px;
  }
</style>
