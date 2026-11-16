<script lang="ts" generics="T extends string">
  import Icon from './Icon.svelte';

  interface Option {
    value: T;
    label: string;
    hint?: string;
  }
  type Props = {
    label: string;
    options: Option[];
    /** single-select value */
    value?: T | null;
    /** multi-select values */
    values?: T[];
    multi?: boolean;
    variant?: 'field' | 'chip';
    /** text shown when nothing selected (chip variant) */
    allLabel?: string;
    id?: string;
    disabled?: boolean;
    onchange?: (v: T | null) => void;
    onchangemulti?: (v: T[]) => void;
    class?: string;
  };
  let {
    label,
    options,
    value = $bindable(null),
    values = $bindable([]),
    multi = false,
    variant = 'field',
    allLabel = 'All',
    id = `sel-${Math.random().toString(36).slice(2, 8)}`,
    disabled = false,
    onchange,
    onchangemulti,
    class: cls = ''
  }: Props = $props();

  let open = $state(false);
  let active = $state(0);
  let trigger: HTMLButtonElement | null = $state(null);
  let list: HTMLUListElement | null = $state(null);
  let root: HTMLDivElement | null = $state(null);
  let typed = '';
  let typedTimer: ReturnType<typeof setTimeout> | undefined;

  const display = $derived.by(() => {
    if (multi) {
      if (!values.length) return allLabel;
      if (values.length === 1) return options.find((o) => o.value === values[0])?.label ?? allLabel;
      return String(values.length);
    }
    return options.find((o) => o.value === value)?.label ?? allLabel;
  });

  function isSelected(o: Option) {
    return multi ? values.includes(o.value) : value === o.value;
  }

  function openList() {
    if (disabled) return;
    open = true;
    const i = options.findIndex(isSelected);
    active = i >= 0 ? i : 0;
    queueMicrotask(() => {
      list?.focus();
      scrollActive();
    });
  }
  function close(refocus = true) {
    open = false;
    if (refocus) trigger?.focus();
  }
  function choose(i: number) {
    const o = options[i];
    if (!o) return;
    if (multi) {
      values = values.includes(o.value) ? values.filter((v) => v !== o.value) : [...values, o.value];
      onchangemulti?.(values);
    } else {
      value = o.value;
      onchange?.(o.value);
      close();
    }
  }
  function scrollActive() {
    list?.querySelector(`#${id}-opt-${active}`)?.scrollIntoView({ block: 'nearest' });
  }
  function onListKey(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') active = Math.min(options.length - 1, active + 1);
    else if (e.key === 'ArrowUp') active = Math.max(0, active - 1);
    else if (e.key === 'Home') active = 0;
    else if (e.key === 'End') active = options.length - 1;
    else if (e.key === 'Enter' || e.key === ' ') choose(active);
    else if (e.key === 'Escape' || e.key === 'Tab') {
      e.stopPropagation();
      close(e.key === 'Escape');
      if (e.key === 'Escape') e.preventDefault();
      return;
    } else if (e.key.length === 1 && !e.metaKey && !e.ctrlKey) {
      typed += e.key.toLowerCase();
      clearTimeout(typedTimer);
      typedTimer = setTimeout(() => (typed = ''), 600);
      const i = options.findIndex((o) => o.label.toLowerCase().startsWith(typed));
      if (i >= 0) active = i;
    } else return;
    e.preventDefault();
    e.stopPropagation();
    scrollActive();
  }
  function clear() {
    if (multi) {
      values = [];
      onchangemulti?.([]);
    } else {
      value = null;
      onchange?.(null);
    }
  }
</script>

<svelte:window
  onpointerdown={(e) => {
    if (open && root && !root.contains(e.target as Node)) close(false);
  }}
/>

<div class="sel {variant} {cls}" bind:this={root}>
  {#if variant === 'field'}<span class="flabel" id="{id}-label">{label}</span>{/if}
  <button
    bind:this={trigger}
    type="button"
    class="trigger"
    {id}
    aria-haspopup="listbox"
    aria-expanded={open}
    aria-labelledby={variant === 'field' ? `${id}-label ${id}` : undefined}
    aria-label={undefined}
    aria-disabled={disabled ? 'true' : undefined}
    onclick={() => (open ? close() : openList())}
    onkeydown={(e) => {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        openList();
      }
    }}
  >
    {#if variant === 'chip'}
      <span class="clabel">{label}</span>
      {#if multi && values.length > 1}<span class="count">· {display}</span>{:else}<b>{display}</b>{/if}
    {:else}
      <span class="truncate">{display}</span>
    {/if}
    <Icon name="chevron" size={variant === 'chip' ? 12 : 14} class="chev" />
  </button>
  {#if open}
    <ul
      bind:this={list}
      class="pop"
      role="listbox"
      tabindex="-1"
      aria-label={label}
      aria-multiselectable={multi ? 'true' : undefined}
      aria-activedescendant="{id}-opt-{active}"
      onkeydown={onListKey}
    >
      {#if variant === 'chip'}
        <li class="opt all" role="presentation">
          <button type="button" tabindex="-1" onclick={clear}>{multi ? 'Clear' : allLabel}</button>
        </li>
      {/if}
      {#each options as o, i (o.value)}
        <li
          id="{id}-opt-{i}"
          class="opt"
          class:active={i === active}
          role="option"
          aria-selected={isSelected(o)}
          onpointerenter={() => (active = i)}
          onclick={() => choose(i)}
          onkeydown={() => {}}
        >
          <span class="tick">{#if isSelected(o)}<Icon name="check" size={14} />{/if}</span>
          <span class="truncate">{o.label}</span>
          {#if o.hint}<span class="ohint">{o.hint}</span>{/if}
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .sel { position: relative; display: inline-flex; flex-direction: column; gap: 4px; min-width: 0; }
  .flabel { font-size: var(--text-xs); font-weight: 500; color: var(--fg-muted); }
  .trigger {
    display: inline-flex; align-items: center; gap: 6px; height: var(--spacing-control); padding: 0 10px;
    background: var(--surface); border: 1px solid var(--line-strong); border-radius: var(--radius-sm);
    color: var(--fg); text-align: left; min-width: 0;
  }
  .field .trigger { width: 100%; justify-content: space-between; }
  .trigger:hover { border-color: var(--fg-subtle-text); }
  .trigger[aria-disabled='true'] { opacity: 0.45; }
  .chip .trigger { height: 28px; font-size: 12.5px; color: var(--fg-muted); }
  .chip .trigger b { color: var(--fg); font-weight: 500; }
  .count { color: var(--fg); font-weight: 500; }
  .trigger :global(.chev) { color: var(--fg-subtle-text); flex-shrink: 0; }
  .pop {
    position: absolute; top: calc(100% + 4px); left: 0; min-width: 100%; max-height: 320px; overflow-y: auto;
    background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-md); box-shadow: var(--shadow-2);
    padding: 4px; margin: 0; list-style: none; z-index: var(--z-modal); animation: pop-in var(--duration-fast) var(--ease-out);
  }
  .field .pop { top: calc(100% + 4px); }
  .pop:focus { outline: none; }
  .opt { display: flex; align-items: center; gap: 6px; height: 28px; padding: 0 8px 0 4px; border-radius: var(--radius-sm); white-space: nowrap; cursor: default; }
  .opt.active { background: var(--surface-2); }
  .pop:focus-visible .opt.active { box-shadow: inset 0 0 0 1px var(--focus-ring); }
  .tick { width: 16px; display: inline-flex; color: var(--accent); }
  .ohint { margin-left: auto; padding-left: 12px; color: var(--fg-subtle-text); font-size: var(--text-xs); }
  .all { padding: 0; }
  .all button { all: unset; display: block; width: 100%; height: 28px; line-height: 28px; padding: 0 8px 0 26px; border-radius: var(--radius-sm); color: var(--fg-muted); cursor: pointer; box-sizing: border-box; }
  .all button:hover { background: var(--surface-2); }
</style>
