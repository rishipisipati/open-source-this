<script lang="ts">
  import type { HTMLAttributes } from 'svelte/elements';
  import PrincipalGlyph from './PrincipalGlyph.svelte';
  import type { PrincipalKindUI } from '../../format';

  type Props = HTMLAttributes<HTMLElement> & {
    kind: PrincipalKindUI;
    name: string;
    count?: number | null;
    selected?: boolean;
    picked?: boolean;
    dimmed?: boolean;
    ghost?: boolean;
    el?: HTMLElement | null | undefined;
  };
  let {
    kind,
    name,
    count = null,
    selected = false,
    picked = false,
    dimmed = false,
    ghost = false,
    el = $bindable(),
    class: klass = '',
    ...rest
  }: Props = $props();
</script>

<span
  bind:this={el}
  class="inline-flex h-7 max-w-full items-center gap-2 rounded-pill border pr-2.5 pl-1 text-sm font-medium whitespace-nowrap select-none
    {selected || picked ? 'border-accent bg-accent-soft' : 'border-line-strong bg-raised'}
    {picked ? 'outline-2 outline-offset-1 outline-preview outline-dashed' : ''}
    {ghost ? 'border-accent! bg-raised! shadow-drag' : 'cursor-grab'}
    {dimmed ? 'opacity-40' : ''} {klass}"
  {...rest}
>
  <PrincipalGlyph {kind} {name} />
  <span class="truncate {selected ? 'font-semibold text-accent-ink' : 'text-ink'}">{name}</span>
  {#if kind === 'guest'}
    <span class="rounded-xs border border-label-confidential px-1 font-mono text-2xs leading-4 text-label-confidential">ext</span>
  {/if}
  {#if count !== null}<span class="font-mono text-xs text-muted tabular">{count}</span>{/if}
</span>
