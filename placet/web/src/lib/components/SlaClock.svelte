<script lang="ts">
  import type { Sla } from '../api/types';
  import { clock, minutesLeft, span } from '../stores/clock.svelte';
  import { LOCALE, TIME_ZONE } from '../format';

  // SLA clock: state and due time from the API; the UI only counts down the minutes.
  let {
    sla,
    asOf,
    loadedAt,
    size = 'sm',
  }: { sla: Sla; asOf: string; loadedAt: number; size?: 'sm' | 'lg' } = $props();

  const left = $derived(minutesLeft(sla.due_at, asOf, loadedAt, clock.now));
  const text = $derived.by(() => {
    switch (sla.state) {
      case 'on_track':
        return `${span(left)} left`;
      case 'due_soon':
        return `Due in ${span(left)}`;
      case 'overdue':
        return `Overdue ${span(-left)}`;
      case 'met':
        return 'Met deadline';
      case 'missed':
        return 'Missed deadline';
    }
    return '';
  });
  const tone = $derived(
    sla.state === 'overdue' || sla.state === 'missed' ? 'text-sla-over' : sla.state === 'due_soon' ? 'text-sla-soon' : 'text-sla-ok',
  );
  const dueFmt = new Intl.DateTimeFormat(LOCALE, { weekday: 'short', hour: '2-digit', minute: '2-digit', hourCycle: 'h23', timeZone: TIME_ZONE });
  const due = $derived(`Due ${dueFmt.format(new Date(sla.due_at)).replace(',', '')}`);
</script>

{#if size === 'lg'}
  <div role="timer" aria-live="off" class="text-right">
    <div class="num text-lg font-semibold {tone}">{text}</div>
    <div class="text-xs text-ink-2">{due}</div>
  </div>
{:else}
  <span class="num whitespace-nowrap {tone}" title={due}>{text}</span>
{/if}
