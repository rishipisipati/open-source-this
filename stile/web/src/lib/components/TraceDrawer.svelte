<script lang="ts">
  import { api, unwrap, reason } from '../api/client';
  import type { SkillTrace } from '../api/types';
  import { decimal, int, pct } from '../format';
  import Drawer from './Drawer.svelte';
  import Button from './Button.svelte';
  import ErrorState from './ErrorState.svelte';
  import Skeleton from './Skeleton.svelte';

  // Glass-box explain trace: BKT parameters, then every observation with the server's arithmetic.
  // Students omit studentId (their own trace); teachers pass the student.
  let {
    skill,
    studentId,
    studentName,
    onclose,
  }: {
    /** null = closed. `p` names the title until the trace loads. */
    skill: { id: number; name: string; p: number | null } | null;
    studentId?: number;
    studentName?: string;
    onclose: () => void;
  } = $props();

  let trace = $state<SkillTrace | null>(null);
  let error = $state<string | null>(null);
  let seq = 0;

  async function load(id: number, sid: number | undefined) {
    const my = ++seq;
    trace = null;
    error = null;
    try {
      const t = await unwrap(
        api.GET('/api/skills/{skillId}/trace', { params: { path: { skillId: id }, query: sid ? { student_id: sid } : {} } }),
      );
      if (my === seq) trace = t;
    } catch (e) {
      if (my === seq) error = reason(e);
    }
  }

  $effect(() => {
    if (skill) void load(skill.id, studentId);
  });

  const p = $derived(trace?.p_l ?? skill?.p ?? null);
  const title = $derived(
    skill ? `${studentName ? `${studentName}: why` : 'Why'} ${skill.name} is at ${p == null ? 'no data' : `${pct(p)}%`}` : '',
  );
  const PARAMS = [
    ['P(L0)', 'p_l0', 'Known at the start'],
    ['P(T)', 'p_t', 'Learned per step'],
    ['P(G)', 'p_g', 'Guessed right'],
    ['P(S)', 'p_s', 'Slipped'],
  ] as const;
</script>

<Drawer open={skill != null} {title} width={520} {onclose}>
  <div aria-busy={trace == null && error == null ? 'true' : undefined}>
    {#if error}
      <ErrorState title="Trace did not load" message="The server did not answer. Try again." onretry={() => skill && load(skill.id, studentId)} />
    {:else if trace == null}
      <div class="flex flex-col gap-3" aria-hidden="true">
        <Skeleton width="80%" height={36} /><Skeleton width="100%" /><Skeleton width="90%" /><Skeleton width="70%" />
      </div>
    {:else}
      <dl class="grid grid-cols-4 gap-2">
        {#each PARAMS as [label, key, help] (key)}
          <div class="rounded-md bg-surface-2 px-3 py-2">
            <dt class="text-xs text-ink-2" title={help}>{label}</dt>
            <dd class="num text-base text-ink">{decimal(trace.params[key])}</dd>
          </div>
        {/each}
      </dl>
      <p class="mt-3 text-sm text-ink-2">
        Now <span class="num text-ink">{decimal(trace.p_l)}</span>. Mastered at <span class="num text-ink">{decimal(trace.threshold)}</span>.
        {#if trace.total > trace.observations.length}Showing the newest {int(trace.observations.length)} of {int(trace.total)} observations.{/if}
      </p>
      {#if trace.observations.length === 0}
        <p class="mt-4 text-sm text-ink-2">No observations yet. The value is the starting estimate P(L0).</p>
      {:else}
        <table class="u-table mt-4">
          <caption class="sr-only">Observations for {trace.skill.name}, newest first</caption>
          <thead>
            <tr><th scope="col">Step</th><th scope="col">Result</th><th scope="col" class="text-right">Prior</th><th scope="col" class="text-right">Posterior</th></tr>
          </thead>
          <tbody>
            {#each trace.observations as o (o.n)}
              <tr>
                <td class="border-b-0 pt-2 align-top"><span class="num text-ink-3">{o.n}</span> <span class="num">{o.line}</span></td>
                <td class="border-b-0 pt-2 align-top">{o.source === 'hint' ? 'Hint' : o.correct ? 'Correct' : 'Incorrect'}</td>
                <td class="r border-b-0 pt-2 align-top">{decimal(o.prior)}</td>
                <td class="r border-b-0 pt-2 align-top">{decimal(o.posterior)}</td>
              </tr>
              <tr><td colspan="4" class="num h-auto pb-2 text-xs text-ink-2">{o.arithmetic}</td></tr>
            {/each}
          </tbody>
        </table>
      {/if}
    {/if}
  </div>
  {#snippet footer()}<Button onclick={onclose}>Close</Button>{/snippet}
</Drawer>
