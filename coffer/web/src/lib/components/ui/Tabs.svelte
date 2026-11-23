<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Tab {
    id: string;
    label: string;
    count?: number | null;
  }
  let {
    tabs,
    active = $bindable(),
    label,
    idPrefix = `tabs-${Math.random().toString(36).slice(2, 8)}`,
    panel,
    class: klass = '',
  }: { tabs: Tab[]; active: string; label: string; idPrefix?: string; panel: Snippet<[string]>; class?: string } = $props();

  const btns: Record<string, HTMLButtonElement | null> = $state({});

  function move(d: number) {
    const i = tabs.findIndex((t) => t.id === active);
    const next = tabs[(i + d + tabs.length) % tabs.length];
    if (next) {
      active = next.id;
      btns[next.id]?.focus();
    }
  }
</script>

<div class="flex min-h-0 flex-1 flex-col {klass}">
  <div role="tablist" aria-label={label} class="flex shrink-0 gap-4 border-b border-line px-4">
    {#each tabs as t (t.id)}
      <button
        bind:this={btns[t.id]}
        role="tab"
        id="{idPrefix}-tab-{t.id}"
        aria-selected={active === t.id}
        aria-controls="{idPrefix}-panel"
        tabindex={active === t.id ? 0 : -1}
        class="-mb-px inline-flex h-9 items-center gap-1.5 border-b-2 text-sm font-semibold
          {active === t.id ? 'border-accent text-ink' : 'border-transparent text-muted hover:text-ink'}"
        onclick={() => (active = t.id)}
        onkeydown={(e) => {
          if (e.key === 'ArrowRight') {
            e.preventDefault();
            move(1);
          } else if (e.key === 'ArrowLeft') {
            e.preventDefault();
            move(-1);
          } else if (e.key === 'Home') {
            e.preventDefault();
            move(-tabs.findIndex((x) => x.id === active));
          }
        }}
      >
        {t.label}
        {#if t.count !== undefined && t.count !== null}
          <span class="rounded-sm bg-sunken px-1 font-mono text-2xs text-muted">{t.count}</span>
        {/if}
      </button>
    {/each}
  </div>
  <div role="tabpanel" id="{idPrefix}-panel" aria-labelledby="{idPrefix}-tab-{active}" class="min-h-0 flex-1 overflow-y-auto" tabindex="-1">
    {@render panel(active)}
  </div>
</div>
