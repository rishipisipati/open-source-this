<script lang="ts">
  import JsonView from './JsonView.svelte';

  /** Collapsible, formatted JSON (mono). Objects and arrays are <details> so keyboards can fold them. */
  let { value, name = null, depth = 0 }: { value: unknown; name?: string | null; depth?: number } = $props();
  const isObj = $derived(value !== null && typeof value === 'object');
  const entries = $derived(isObj ? Object.entries(value as Record<string, unknown>) : []);
  const isArr = $derived(Array.isArray(value));
  function lit(v: unknown): string {
    return typeof v === 'string' ? JSON.stringify(v) : String(v);
  }
  function tone(v: unknown): string {
    if (typeof v === 'string') return 'text-accent-ink';
    if (typeof v === 'number') return 'text-info';
    if (typeof v === 'boolean' || v === null) return 'text-warn';
    return 'text-ink';
  }
</script>

{#if isObj}
  <details open={depth < 2} class="font-mono text-xs leading-5">
    <summary class="cursor-pointer text-muted select-none">
      {#if name !== null}<span class="text-ink">{name}</span>: {/if}{isArr ? `[${entries.length}]` : `{${entries.length}}`}
    </summary>
    <div class="ml-2 border-l border-line pl-3">
      {#each entries as [k, v] (k)}
        <JsonView value={v} name={k} depth={depth + 1} />
      {/each}
    </div>
  </details>
{:else}
  <div class="font-mono text-xs leading-5 break-all">
    {#if name !== null}<span class="text-ink">{name}</span>: {/if}<span class={tone(value)}>{lit(value)}</span>
  </div>
{/if}
