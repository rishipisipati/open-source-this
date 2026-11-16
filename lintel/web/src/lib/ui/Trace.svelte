<script lang="ts">
  import type { S } from '../api/client';
  import OutcomeChip from './OutcomeChip.svelte';
  import Icon from './Icon.svelte';
  import { copyText } from '../util';
  import { toasts } from '../stores/toast.svelte';
  let { trace, decision, compact = false }: { trace: S['Trace']; decision?: S['Decision'] | null; compact?: boolean } = $props();

  const OPS: Record<string, string> = { any_of: '=', in: '=', not_in: '≠', gte: '>=' };
  function condText(c: S['Trace']['steps'][number]['conditions'][number]) {
    const multi = c.values.length > 1;
    const op = c.op === 'gte' ? '>=' : multi ? (c.op === 'not_in' ? '∉' : 'in') : OPS[c.op];
    const v = multi ? `[${c.values.join(', ')}]` : c.values[0] ?? '';
    return `${c.field} ${op} ${v}`;
  }
  const PRE: Record<string, string> = { user_active: 'Person is active', app_assigned: 'App assigned via a group', factor_enrolled: 'Factor enrolled' };

  function asText() {
    const lines: string[] = [];
    for (const p of trace.pre_checks) lines.push(`pre ${p.check}: ${p.result} (${p.detail})`);
    for (const s of trace.steps) {
      lines.push(`${s.position}. ${s.rule_name} - ${s.status}`);
      for (const c of s.conditions) lines.push(`   ${condText(c)}: ${c.result} (actual ${c.actual})`);
    }
    if (trace.remaining_not_evaluated) lines.push(`${trace.remaining_not_evaluated} remaining rules not evaluated`);
    return lines.join('\n');
  }
</script>

<div class="font-mono text-xs leading-5">
  {#if trace.pre_checks.length}
    {@const failed = trace.pre_checks.filter((p) => p.result === 'fail')}
    <ul class="mb-1" aria-label="Pre-checks">
      {#if failed.length}
        {#each failed as p (p.check)}
          <li class="text-deny"><span aria-hidden="true">✗</span><span class="sr-only">fail</span> {PRE[p.check] ?? p.check}: failed ({p.detail})</li>
        {/each}
      {:else}
        <li class="text-muted"><span aria-hidden="true">✓</span><span class="sr-only">pass</span> Pre-checks passed ({trace.pre_checks.map((p) => p.detail).join(', ')})</li>
      {/if}
    </ul>
  {/if}
  <ol aria-label="Decision trace" class="space-y-0.5">
    {#each trace.steps as s (s.position)}
      {@const fail = s.conditions.find((c) => c.result === 'fail')}
      <li class="rounded-sm px-1.5 py-0.5 {s.status === 'matched' ? 'bg-accent-soft font-bold text-fg' : s.status === 'skipped_disabled' ? 'text-faint' : 'text-muted'}">
        <span aria-hidden="true" class={s.status === 'matched' ? 'text-allow' : s.status === 'not_matched' ? 'text-deny' : ''}>{s.status === 'matched' ? '✓' : s.status === 'not_matched' ? '✗' : '–'}</span>
        <span>{s.position} {s.rule_name}</span>
        {#if s.status === 'skipped_disabled'}<span> · off, skipped</span>
        {:else if s.status === 'not_matched' && fail}
          <span>&nbsp;·&nbsp;</span><span class="text-deny">{condText(fail)}: <span class="sr-only">fail</span>failed ({fail.field} is {fail.actual})</span>
        {:else if s.status === 'not_matched'}<span> · not matched</span>
        {:else}
          <span> · matched</span>
          {#if decision}<OutcomeChip outcome={decision.outcome} factor={decision.factor} frequency={decision.frequency} hours={decision.hours} class="ml-1 align-middle" />{/if}
          {#if s.conditions.length && !compact}
            <span class="block pl-4 font-normal text-muted">
              {#each s.conditions as c, ci (ci)}<span class="mr-2 inline-block"><span aria-hidden="true">✓</span><span class="sr-only">pass</span> {condText(c)}</span>{/each}
            </span>
          {/if}
        {/if}
      </li>
    {/each}
  </ol>
  {#if trace.remaining_not_evaluated > 0}
    <p class="mt-1 text-faint">Remaining rules not evaluated ({trace.remaining_not_evaluated})</p>
  {/if}
  {#if !compact}
    <button type="button" class="mt-2 inline-flex items-center gap-1 font-sans text-xs text-muted hover:text-fg" onclick={async () => { if (await copyText(asText())) toasts.success('Trace copied.'); }}>
      <Icon name="copy" size={12} /> Copy trace
    </button>
  {/if}
</div>
