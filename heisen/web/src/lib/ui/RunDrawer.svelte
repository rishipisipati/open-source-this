<script lang="ts">
  import { api, unwrap, type S } from '../api/client';
  import { session } from '../state/session.svelte';
  import { ui } from '../state/ui.svelte';
  import { toasts } from '../state/toasts.svelte';
  import { sha7, duration, dateTime, num } from '../format';
  import Drawer from './Drawer.svelte';
  import StatusBadge from './StatusBadge.svelte';
  import StateBlock from './StateBlock.svelte';
  import Icon from './Icon.svelte';

  let run = $state<S['RunDetail'] | null>(null);
  let error = $state<unknown>(null);
  let loading = $state(false);

  async function load(id: number) {
    loading = true;
    error = null;
    try {
      run = await unwrap(
        api.GET('/api/v1/projects/{p}/runs/{runId}', { params: { path: { p: session.slug, runId: id } } }),
      );
    } catch (e) {
      error = e;
    } finally {
      loading = false;
    }
  }
  $effect(() => {
    const id = ui.runId;
    if (id != null) {
      run = null;
      void load(id);
    }
  });
  async function copySha() {
    if (!run) return;
    try {
      await navigator.clipboard.writeText(run.sha);
      toasts.push(`Copied ${sha7(run.sha)}.`);
    } catch {
      toasts.error("Couldn't copy to the clipboard.");
    }
  }
</script>

<Drawer
  open={ui.runId != null}
  title={run ? `Run ${sha7(run.sha)}` : 'Run'}
  onclose={() => ui.closeRun()}
  returnTo={ui.runTrigger}
>
  {#snippet subtitle()}
    {#if run}
      <span class="mono">
        {run.branch} · CI run {run.ci_run_id} · {run.attempts} attempt{run.attempts === 1 ? '' : 's'}
      </span>
    {/if}
  {/snippet}
  {#if loading && !run}
    <div class="space-y-3" aria-busy="true">
      <div class="sk h-14"></div>
      <div class="sk h-8"></div>
      <div class="sk h-8"></div>
      <div class="sk h-8"></div>
    </div>
  {:else if error}
    <StateBlock
      compact
      title="Couldn't load this run."
      {error}
      onretry={() => ui.runId != null && load(ui.runId)}
    />
  {:else if run}
    <div class="mb-4 flex flex-wrap items-center gap-2">
      <StatusBadge status={run.status} />
      <span class="text-xs text-muted">{dateTime(run.started_at)}</span>
      <button class="btn btn-ghost btn-sm ml-auto" onclick={copySha}>
        <Icon name="copy" size={14} />Copy SHA
      </button>
    </div>
    <dl class="mb-5 grid grid-cols-4 gap-2 max-sm:grid-cols-2">
      {#each [['Tests', num(run.tests)], ['Failures', num(run.failures)], ['Retries', num(run.retries)], ['Duration', duration(run.duration_ms)]] as [k, v] (k)}
        <div class="rounded-[7px] border border-border bg-surface-2 px-3 py-2">
          <dt class="caps">{k}</dt>
          <dd class="mono text-[17px]">{v}</dd>
        </div>
      {/each}
    </dl>
    {#each run.attempt_details as a (a.attempt)}
      <section class="mb-5">
        <h3 class="caps mb-2 flex justify-between">
          <span>Attempt {a.attempt}</span>
          <span class="mono normal-case">
            {a.failures} failed · {a.skipped} skipped · {duration(a.duration_ms)}
          </span>
        </h3>
        {#if a.failed_tests.length === 0}
          <p class="text-sm text-muted">No failures in this attempt.</p>
        {:else}
          <ul class="divide-y divide-border rounded-[8px] border border-border">
            {#each a.failed_tests as f (f.test_id)}
              <li class="px-3 py-2">
                <div class="flex items-start gap-2">
                  <a
                    class="link min-w-0 flex-1 [overflow-wrap:anywhere]"
                    href="/tests/{f.test_id}"
                    onclick={() => ui.closeRun()}
                  >
                    <span class="mono text-xs text-muted">{f.suite}</span>
                    <span class="text-text">{f.name}</span>
                  </a>
                  {#if f.retry_passed}<StatusBadge status="pass_on_retry" />{/if}
                  {#if f.quarantined}<StatusBadge status="quarantined" />{/if}
                </div>
                {#if f.message}<p class="mono mt-1 truncate text-xs text-muted" title={f.message}>
                    {f.message}
                  </p>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {/each}
  {/if}
</Drawer>
