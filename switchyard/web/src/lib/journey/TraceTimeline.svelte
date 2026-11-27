<script lang="ts">
  // Explain-trace: one profile through one journey, step by step, as built by the API engine.
  import type { Trace } from '../api/types';
  import Badge from '../components/Badge.svelte';
  import { dateTime, time } from '../format';
  import NodeIcon from './NodeIcon.svelte';

  let { trace, onoutbox }: { trace: Trace; onoutbox?: (id: number) => void } = $props();

  const REASON: Record<string, string> = {
    frequency_cap: 'Frequency cap', no_contact: 'No contact address', unsubscribed: 'Unsubscribed', render_error: 'Template failed to render',
  };
</script>

<div class="flex flex-col gap-3">
  <div class="flex items-center gap-2 text-sm">
    <span class="font-semibold">{trace.profile_name}</span>
    <Badge tone={trace.source === 'live' ? 'accent' : 'neutral'}>{trace.source === 'live' ? 'Live' : 'Simulated'}</Badge>
    {#if trace.version != null}<span class="num text-xs text-ink-3">v{trace.version}</span>{/if}
  </div>
  {#if trace.steps.length === 0}
    <p class="text-ink-2">No steps recorded yet.</p>
  {:else}
    <ol class="relative flex flex-col gap-2" aria-label="Trace steps">
      {#each trace.steps as s, i (i)}
        <li class="rounded-md border px-3 py-2 {s.outcome === 'suppressed' ? 'border-suppressed/40 bg-suppressed-soft' : 'border-line bg-surface'}">
          <div class="flex items-start gap-2">
            <NodeIcon type={s.node_type} />
            <div class="min-w-0 flex-1">
              <div class="flex items-baseline gap-2">
                <span class="truncate font-semibold">{s.node_title}</span>
                <span class="flex-1"></span>
                <time class="num shrink-0 text-2xs text-ink-3" datetime={s.at}>{dateTime(s.at)}</time>
              </div>
              <p class="text-ink-2">
                {#if s.outcome === 'suppressed'}<span class="font-semibold text-ink">Suppressed{s.reason ? ` (${REASON[s.reason] ?? s.reason})` : ''}:</span>{/if}
                {s.text}{#if s.port}<span class="text-ink-3"> · port {s.port}</span>{/if}
              </p>
              {#if s.deferred_until}
                <p class="text-ink-2">Deferred until <span class="num">{time(s.deferred_until)}</span></p>
              {/if}
              {#if s.caused_by_outbox_id != null}
                {#if onoutbox}
                  <button type="button" class="text-xs text-accent-ink underline" onclick={() => onoutbox(s.caused_by_outbox_id as number)}>Open outbox item <span class="num">#{s.caused_by_outbox_id}</span></button>
                {:else}
                  <p class="text-xs text-ink-3">Outbox item <span class="num">#{s.caused_by_outbox_id}</span></p>
                {/if}
              {/if}
              {#if s.predicates.length}
                <ul class="mt-1 flex flex-col gap-0.5" aria-label="Evaluated rules">
                  {#each s.predicates as p, j (j)}
                    <li class="flex items-center gap-1.5 text-xs {p.passed ? 'text-ok-ink' : 'text-danger-ink'}">
                      <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true">
                        {#if p.passed}<path d="M2.5 6.5 5 9l4.5-6" />{:else}<path d="M3 3l6 6M9 3 3 9" />{/if}
                      </svg>
                      <span class="text-ink">{p.text}</span>
                      <span class="sr-only">{p.passed ? '(passed)' : '(failed)'}</span>
                    </li>
                  {/each}
                </ul>
              {/if}
            </div>
          </div>
        </li>
      {/each}
    </ol>
  {/if}
</div>
