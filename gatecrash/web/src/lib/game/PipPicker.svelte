<script lang="ts">
  import Pip from './Pip.svelte';

  // Health pips 1-10 as a radiogroup. Arrows move, Home/End = 1/10, digits 1-9 and 0 = 10.
  let { value = $bindable(5), onchange }: { value?: number; onchange?: (n: number) => void } = $props();
  const uid = $props.id();
  let refs: HTMLButtonElement[] = $state([]);

  function pick(n: number, focus = false) {
    value = Math.max(1, Math.min(10, n));
    onchange?.(value);
    if (focus) refs[value - 1]?.focus();
  }
  function onkeydown(e: KeyboardEvent) {
    let n: number | null = null;
    if (e.key === 'ArrowRight' || e.key === 'ArrowUp') n = value + 1;
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') n = value - 1;
    else if (e.key === 'Home') n = 1;
    else if (e.key === 'End') n = 10;
    else if (/^[0-9]$/.test(e.key)) n = e.key === '0' ? 10 : Number(e.key);
    if (n == null) return;
    e.preventDefault();
    e.stopPropagation();
    pick(n, true);
  }
</script>

<div class="flex flex-col gap-1.5">
  <div class="flex items-baseline justify-between">
    <span id="{uid}-label" class="text-xs font-semibold tracking-wide text-ink-2 uppercase">Health pips</span>
    <span class="hud-num text-base text-ink">{value} {value === 1 ? 'pip' : 'pips'}</span>
  </div>
  <div role="radiogroup" aria-labelledby="{uid}-label" aria-describedby="{uid}-hint" class="pips flex flex-wrap gap-1" tabindex="-1">
    {#each Array.from({ length: 10 }, (_, i) => i + 1) as n (n)}
      <button
        bind:this={refs[n - 1]}
        type="button"
        role="radio"
        aria-checked={n === value}
        aria-label="{n} {n === 1 ? 'pip' : 'pips'}"
        tabindex={n === value ? 0 : -1}
        class="grid h-9 w-7 place-items-center rounded-sm focus-visible:outline-2 focus-visible:outline-focus"
        onclick={() => pick(n)}
        {onkeydown}
      >
        <Pip state={n <= value ? 'full' : 'empty'} size={22} />
      </button>
    {/each}
  </div>
  <p id="{uid}-hint" class="text-xs text-ink-2">Fewer pips, tougher ride.</p>
</div>

<style>
  @media (max-width: 480px) { .pips { display: grid; grid-template-columns: repeat(5, 28px); } }
</style>
