<script lang="ts">
  import { onDestroy } from 'svelte';
  import { api, unwrap, reason } from '../api/client';
  import type { Job } from '../api/types';
  import { int } from '../format';
  import ErrorState from './ErrorState.svelte';

  // Polls GET /api/jobs/{id} every 500 ms until it finishes; renders a progressbar with counts.
  let { jobId, label, unit = 'documents', ondone }: { jobId: number; label: string; unit?: string; ondone?: (j: Job) => void } = $props();
  let job = $state<Job | null>(null);
  let error = $state<string | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let stopped = false;

  async function poll(id: number) {
    try {
      const j = await unwrap(api.GET('/api/jobs/{jobId}', { params: { path: { jobId: id } } }));
      if (stopped || id !== jobId) return;
      job = j;
      error = null;
      if (j.status === 'succeeded' || j.status === 'failed') {
        ondone?.(j);
        return;
      }
    } catch (e) {
      if (stopped) return;
      error = reason(e);
    }
    timer = setTimeout(() => void poll(id), 500);
  }
  $effect(() => {
    const id = jobId;
    clearTimeout(timer);
    job = null;
    void poll(id);
  });
  onDestroy(() => {
    stopped = true;
    clearTimeout(timer);
  });
  const pct = $derived(job && job.progress_total > 0 ? Math.round((job.progress_done / job.progress_total) * 100) : 0);
</script>

<div class="flex flex-col gap-1.5">
  {#if job?.status === 'failed'}
    <ErrorState compact message={`${label} failed: ${job.error ?? 'unknown error'}`} />
  {:else}
    <div class="flex items-baseline justify-between text-xs">
      <span id="job-{jobId}-l" class="text-ink-2">{label}{job?.status === 'succeeded' ? ': done' : ''}</span>
      <span class="num font-mono text-ink-2">{job ? `${int(job.progress_done)} of ${int(job.progress_total)} ${unit}` : 'Starting'}</span>
    </div>
    <div role="progressbar" aria-labelledby="job-{jobId}-l" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct} class="h-1.5 overflow-hidden rounded-full bg-surface-3">
      <div class="h-full bg-chart-1" style="width: {pct}%"></div>
    </div>
    {#if error}<p class="text-xs text-ink-3">Progress unavailable: {error}. Retrying.</p>{/if}
  {/if}
</div>
