<script lang="ts">
  let { tabs, active = $bindable(), label, idPrefix }: { tabs: { id: string; label: string }[]; active: string; label: string; idPrefix: string } = $props();
  let els: HTMLButtonElement[] = $state([]);
  function key(e: KeyboardEvent, i: number) {
    let n = -1;
    if (e.key === 'ArrowRight') n = (i + 1) % tabs.length;
    else if (e.key === 'ArrowLeft') n = (i - 1 + tabs.length) % tabs.length;
    else if (e.key === 'Home') n = 0;
    else if (e.key === 'End') n = tabs.length - 1;
    if (n < 0) return;
    e.preventDefault();
    active = tabs[n]!.id;
    els[n]?.focus();
  }
</script>

<div role="tablist" aria-label={label} class="flex gap-1 border-b border-border px-5">
  {#each tabs as t, i (t.id)}
    <button
      bind:this={els[i]}
      role="tab"
      type="button"
      id="{idPrefix}-tab-{t.id}"
      aria-selected={active === t.id}
      aria-controls="{idPrefix}-panel-{t.id}"
      tabindex={active === t.id ? 0 : -1}
      onclick={() => (active = t.id)}
      onkeydown={(e) => key(e, i)}
      class="-mb-px border-b-2 px-2.5 py-2 text-sm font-medium {active === t.id ? 'border-accent text-fg' : 'border-transparent text-muted hover:text-fg'}"
    >{t.label}</button>
  {/each}
</div>
