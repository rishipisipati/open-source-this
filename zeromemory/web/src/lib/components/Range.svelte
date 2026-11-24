<script lang="ts">
  // Labelled range input with its value shown in .num on the right (spec 2: Input/Select).
  let {
    label,
    value = $bindable(0),
    min = 0,
    max = 1,
    step = 0.05,
    digits = 2,
    helper,
    valuetext,
  }: {
    label: string;
    value?: number;
    min?: number;
    max?: number;
    step?: number;
    digits?: number;
    helper?: string;
    valuetext?: (v: number) => string;
  } = $props();
  const uid = $props.id();
  const shown = $derived(value.toFixed(digits));
</script>

<div class="flex flex-col gap-1">
  <div class="flex items-center justify-between">
    <label for="r-{uid}" class="text-xs text-ink-2">{label}</label>
    <output for="r-{uid}" class="num text-xs text-ink">{shown}</output>
  </div>
  <input
    id="r-{uid}"
    type="range"
    class="u-range"
    {min}
    {max}
    {step}
    bind:value
    aria-valuetext={valuetext ? valuetext(value) : shown}
    aria-describedby={helper ? `r-${uid}-help` : undefined}
  />
  {#if helper}<p id="r-{uid}-help" class="text-xs text-ink-3">{helper}</p>{/if}
</div>
