<script lang="ts" module>
  export type StepLineKind = 'given' | 'accepted' | 'rejected' | 'history' | 'pending';
</script>

<script lang="ts">
  import Spinner from './Spinner.svelte';

  // One row of a solution transcript (solver step list). The check / cross glyph is part of the text.
  let {
    display,
    kind,
    label = '',
    message = '',
    explain = '',
  }: {
    /** Server-rendered equation text. */
    display: string;
    kind: StepLineKind;
    /** Step name for accepted rows ("Distribute"). */
    label?: string;
    /** Just-in-time message for the current rejected row. */
    message?: string;
    /** "Line above is true only at x = 3; yours is true only at x = 5." */
    explain?: string;
  } = $props();
</script>

<li class="border-b border-line last:border-b-0 {kind === 'rejected' ? 'bg-danger-soft' : ''}" data-kind={kind}>
  <div class="flex min-h-12 items-center justify-between gap-4 px-6 py-2">
    <span class="u-eq min-w-0 break-words {kind === 'given' ? 'text-ink-2' : kind === 'history' || kind === 'pending' ? 'text-ink-3' : 'text-ink'}">{display}</span>
    <span class="flex shrink-0 items-center gap-1.5 text-sm">
      {#if kind === 'given'}
        <span class="text-ink-3">Given</span>
      {:else if kind === 'accepted'}
        <span class="font-medium text-ok-ink">✓ {label}</span>
      {:else if kind === 'rejected'}
        <span class="font-medium text-danger-ink">✗ Not accepted</span>
      {:else if kind === 'history'}
        <span class="text-ink-3">✗ Not accepted</span>
      {:else}
        <Spinner /><span class="text-ink-3">Checking</span>
      {/if}
    </span>
  </div>
  {#if kind === 'rejected' && (message || explain)}
    <div class="flex flex-col gap-1 border-t border-line px-6 pb-3 pt-2 pl-10">
      {#if message}<p class="text-sm text-ink">{message}</p>{/if}
      {#if explain}<p class="num text-sm text-ink-2">{explain}</p>{/if}
    </div>
  {/if}
</li>
