<script lang="ts" generics="T extends string">
  /** Radiogroup segmented control; arrow keys move selection (roving tabindex). */
  interface Option {
    value: T;
    label: string;
    hint?: string;
  }
  interface Props {
    label: string;
    value: T;
    options: Option[];
    compact?: boolean;
    onchange?: (v: T) => void;
    class?: string;
    id?: string;
  }
  let { label, value = $bindable(), options, compact = false, onchange, class: klass = '', id }: Props = $props();
  let group: HTMLDivElement | undefined = $state();

  function select(v: T) {
    if (v === value) return;
    value = v;
    onchange?.(v);
  }
  function onkey(e: KeyboardEvent) {
    const i = options.findIndex((o) => o.value === value);
    let n = i;
    if (e.key === 'ArrowRight' || e.key === 'ArrowDown') n = (i + 1) % options.length;
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') n = (i - 1 + options.length) % options.length;
    else if (e.key === 'Home') n = 0;
    else if (e.key === 'End') n = options.length - 1;
    else return;
    e.preventDefault();
    const o = options[n];
    if (!o) return;
    select(o.value);
    (group?.querySelectorAll('button')[n] as HTMLButtonElement | undefined)?.focus();
  }
</script>

<div bind:this={group} {id} class="seg {compact ? 'compact' : ''} {klass}" role="radiogroup" aria-label={label} tabindex="-1" onkeydown={onkey}>
  {#each options as o (o.value)}
    <button type="button" role="radio" aria-checked={o.value === value} tabindex={o.value === value ? 0 : -1} title={o.hint} onclick={() => select(o.value)}>{o.label}</button>
  {/each}
</div>
