<script lang="ts" generics="T extends string">
  let {
    tabs,
    value,
    onchange,
    label
  }: { tabs: { value: T; label: string; count?: number }[]; value: T; onchange: (v: T) => void; label: string } = $props();
  let list: HTMLDivElement | null = $state(null);

  function key(e: KeyboardEvent) {
    const i = tabs.findIndex((t) => t.value === value);
    let n = i;
    if (e.key === 'ArrowRight') n = (i + 1) % tabs.length;
    else if (e.key === 'ArrowLeft') n = (i - 1 + tabs.length) % tabs.length;
    else if (e.key === 'Home') n = 0;
    else if (e.key === 'End') n = tabs.length - 1;
    else return;
    e.preventDefault();
    onchange(tabs[n].value);
    queueMicrotask(() => list?.querySelectorAll<HTMLElement>('[role=tab]')[n]?.focus());
  }
</script>

<div class="tabs" role="tablist" aria-label={label} bind:this={list} tabindex="-1" onkeydown={key}>
  {#each tabs as t (t.value)}
    <button
      type="button"
      role="tab"
      id="tab-{t.value}"
      aria-controls="panel-{t.value}"
      aria-selected={t.value === value}
      tabindex={t.value === value ? 0 : -1}
      onclick={() => onchange(t.value)}
    >
      {t.label}{#if t.count !== undefined}<span class="c">{t.count}</span>{/if}
    </button>
  {/each}
</div>

<style>
  .tabs { display: flex; gap: 4px; border-bottom: 1px solid var(--line); }
  .tabs:focus { outline: none; }
  button { all: unset; cursor: pointer; height: 36px; padding: 0 10px; color: var(--fg-muted); font-weight: 500; position: relative; display: inline-flex; align-items: center; gap: 6px; }
  button:hover { color: var(--fg); }
  button[aria-selected='true'] { color: var(--fg); }
  button[aria-selected='true']::after { content: ''; position: absolute; left: 6px; right: 6px; bottom: -1px; height: 2px; background: var(--accent); border-radius: 2px; }
  button:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -4px; border-radius: var(--radius-sm); }
  .c { font-size: var(--text-2xs); color: var(--fg-subtle-text); background: var(--surface-3); padding: 0 6px; border-radius: var(--radius-pill); }
</style>
