<script lang="ts" generics="T extends string">
  let {
    label,
    tabs,
    value = $bindable(),
    idPrefix,
  }: { label: string; tabs: { value: T; label: string; count?: number; meta?: string }[]; value: T; idPrefix: string } = $props();
  let refs: HTMLButtonElement[] = $state([]);

  function onkey(e: KeyboardEvent, i: number) {
    const n = tabs.length;
    let j = -1;
    if (e.key === 'ArrowRight') j = (i + 1) % n;
    else if (e.key === 'ArrowLeft') j = (i - 1 + n) % n;
    else if (e.key === 'Home') j = 0;
    else if (e.key === 'End') j = n - 1;
    if (j < 0) return;
    e.preventDefault();
    const t = tabs[j];
    if (t) value = t.value;
    refs[j]?.focus();
  }
</script>

<div role="tablist" aria-label={label} class="flex gap-1 border-b border-line">
  {#each tabs as t, i (t.value)}
    <button
      bind:this={refs[i]}
      type="button"
      role="tab"
      id="{idPrefix}-tab-{t.value}"
      aria-controls="{idPrefix}-panel-{t.value}"
      aria-selected={value === t.value}
      tabindex={value === t.value ? 0 : -1}
      class="u-tab"
      onclick={() => (value = t.value)}
      onkeydown={(e) => onkey(e, i)}
    >
      {t.label}{#if t.count != null}<span class="num ml-1.5 text-ink-3">{t.count}</span>{/if}{#if t.meta}<span class="ml-2 font-normal text-ink-3">{t.meta}</span>{/if}
    </button>
  {/each}
</div>
