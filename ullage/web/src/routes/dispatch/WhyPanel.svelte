<script lang="ts">
  import { api, unwrap } from '../../lib/api/client';
  import type { Evaluation, LoadDetail, TankDetail } from '../../lib/api/types';
  import { Resource } from '../../lib/stores/resource.svelte';
  import { cents, dur, gal, hm, int, km, micros4, perGal, signedMicros, NA } from '../../lib/format';
  import Drawer from '../../lib/components/Drawer.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import Equation from '../../lib/components/Equation.svelte';
  import ProductChip from '../../lib/components/ProductChip.svelte';
  import StatusPill from '../../lib/components/StatusPill.svelte';

  let {
    loadId,
    liveEval = null,
    version = 0,
    onclose,
  }: { loadId: number | null; liveEval?: Evaluation | null; version?: number; onclose: () => void } = $props();

  const res = new Resource<{ detail: LoadDetail; tanks: Map<number, TankDetail> }>(async () => {
    const detail = await unwrap(api.GET('/api/loads/{loadId}', { params: { path: { loadId: loadId ?? 0 } } }));
    const tanks = new Map<number, TankDetail>();
    // Runout inputs (reading, forecast rate) come from the site inventory endpoint.
    const sites = await Promise.allSettled(
      detail.load.drops.map((d) => unwrap(api.GET('/api/sites/{siteId}/inventory', { params: { path: { siteId: d.site.id } } }))),
    );
    for (const s of sites) if (s.status === 'fulfilled') for (const t of s.value.tanks) tanks.set(t.tank_id, t);
    return { detail, tanks };
  });

  $effect(() => {
    void version;
    if (loadId != null) void res.load();
  });

  const ev = $derived(liveEval ?? res.data?.detail.evaluation ?? null);
  const load = $derived(res.data?.detail.load ?? null);
  const legKm = (m?: number) => (m == null ? "" : `${km(m)} road`);
</script>

<Drawer docked open={loadId != null} title="Why · {load?.code ?? ''}" width={340} {onclose}>
  {#snippet subtitle()}
    {#if load}
      <div class="flex flex-col items-start gap-1.5">
        <span class="flex items-center gap-2 text-xs"><span class="u-chip h-6"><ProductChip code={load.product.code} name={load.product.name} /></span><StatusPill status={load.status} /></span>
        <span class="num text-2xs text-ink-3">{load.terminal.name} → {load.drops.map((d) => d.site.name).join(' + ')}</span>
      </div>
    {/if}
  {/snippet}
  {#if res.loading && !res.data}
    <div class="flex flex-col gap-3" aria-busy="true">{#each [0, 1, 2, 3] as i (i)}<span class="u-skel h-20! w-full"></span>{/each}</div>
  {:else if res.error}
    <ErrorPanel message="Couldn't load the arithmetic. {res.error}" onretry={() => res.load()} />
  {:else if res.data && load}
    {@const cost = res.data.detail.cost}
    <h3 class="u-section-h mt-0">Runout</h3>
    {#if ev}
      {#each ev.drops as d (d.tank_id)}
        {@const t = res.data.tanks.get(d.tank_id)}
        {@const w = t?.why}
        <Equation
          label="Runout arithmetic"
          rows={[
            ...(w ? ([[`Reading ${hm(w.reading_at)}`, gal(w.reading_gallons)], ['Forecast', `- ${int(w.avg_rate_gal_per_hour)} gal/h`], ['Safety level', gal(w.safety_gal)], ['Hours to safety', dur(w.minutes_to_safety)]] as [string, string][]) : []),
            [`Arrival ${hm(d.arrival_at)}`, d.margin_minutes == null ? 'no runout in 24 h' : `${d.margin_minutes >= 0 ? 'margin' : 'late by'} ${dur(Math.abs(d.margin_minutes))}`],
            ['Projected runout', d.runout_at ? hm(d.runout_at) : NA],
          ]}
        />
      {/each}
    {:else}
      <p class="text-xs text-ink-2">Place the load on a truck to see arrival against runout. Earliest runout among its tanks: <span class="num">{load.earliest_runout_at ? hm(load.earliest_runout_at) : NA}</span>.</p>
    {/if}

    <h3 class="u-section-h">Ullage</h3>
    {#if ev}
      {#each ev.drops as d (d.tank_id)}
        {@const after = d.projected_gallons_at_arrival + d.delivered_gal}
        <div class="mb-1 flex flex-col gap-1.5">
          <div class="relative h-3.5 rounded-[2px]" style="background: repeating-linear-gradient(45deg, var(--u-surface-3) 0 3px, var(--u-surface-2) 3px 6px)" role="img" aria-label="Tank {gal(d.capacity_gal)}, at arrival {gal(d.projected_gallons_at_arrival)}, plus {gal(d.delivered_gal)}, {d.fits ? 'fits' : 'does not fit'}">
            <div class="absolute inset-y-0 left-0 rounded-l-[2px]" style="width: {Math.min(100, (d.projected_gallons_at_arrival / d.capacity_gal) * 100)}%; background: var(--u-prod-{load.product.code})"></div>
            <div class="absolute inset-y-0" style="left: {Math.min(100, (d.projected_gallons_at_arrival / d.capacity_gal) * 100)}%; width: {Math.max(0, Math.min(100, (after / d.capacity_gal) * 100) - Math.min(100, (d.projected_gallons_at_arrival / d.capacity_gal) * 100))}%; background: {d.fits ? 'color-mix(in srgb, var(--u-prod-' + load.product.code + ') 45%, transparent)' : 'var(--u-danger)'}"></div>
          </div>
          <p class="num text-2xs text-ink-2">Tank {int(d.capacity_gal)} · at arrival {int(d.projected_gallons_at_arrival)} · +{int(d.delivered_gal)} → {int(after)} gal · headroom {int(d.ullage_at_arrival_gal)}</p>
        </div>
      {/each}
      <table class="num mt-1 w-full text-2xs">
        <caption class="sr-only">Compartments</caption>
        <thead class="text-ink-3"><tr><th class="text-left font-normal">Comp</th><th class="text-right font-normal">Capacity</th><th class="text-right font-normal">Loaded</th><th class="text-right font-normal">Over</th></tr></thead>
        <tbody>
          {#each ev.compartments as c (c.position)}
            <tr class={c.over_by_gal > 0 ? 'font-semibold text-danger-ink' : ''}><td>{c.position}</td><td class="text-right">{int(c.capacity_gal)}</td><td class="text-right">{int(c.gallons)}</td><td class="text-right">{c.over_by_gal > 0 ? int(c.over_by_gal) : '0'}</td></tr>
          {/each}
        </tbody>
      </table>
    {:else}
      <p class="num text-xs text-ink-2">{gal(load.gallons)} in {load.compartments.length} compartments.</p>
    {/if}

    <h3 class="u-section-h">Shift</h3>
    {#if ev}
      <Equation
        label="Shift arithmetic"
        rows={[
          ...ev.trip.legs.map((l): [string, string] => [
            l.kind === 'drive' ? `Drive out ${legKm(l.road_m)}` : l.kind === 'return' ? `Return ${legKm(l.road_m)}` : l.kind === 'load' ? 'Load at terminal' : 'Unload',
            dur(l.minutes),
          ]),
          ['Trip', `${hm(ev.trip.start_at)}–${hm(ev.trip.end_at)} = ${dur(ev.trip.duration_minutes)}`],
          ['Shift total', `${dur(ev.shift.used_minutes)} of ${dur(ev.shift.limit_minutes)}`],
          ['Legal max', dur(ev.shift.legal_max_minutes)],
        ]}
      />
    {:else}
      <p class="text-xs text-ink-2">Not on a truck yet.</p>
    {/if}

    <h3 class="u-section-h">Landed cost</h3>
    <Equation
      label="Landed cost arithmetic"
      rows={[
        ['Rack', micros4(ev?.landed.rack_micros ?? cost.rack_micros)],
        ['Freight', `${micros4(ev?.landed.freight_micros ?? cost.freight_micros)}${ev ? ` (${km(ev.landed.why.road_m)})` : ''}`],
        ['Tax', micros4(ev?.landed.tax_micros ?? cost.tax_micros)],
        ['Landed', perGal(ev?.landed.landed_micros ?? cost.landed_micros)],
        ...(ev ? ([['vs best buy', ev.landed.delta_vs_best_micros === 0 ? 'is best' : signedMicros(ev.landed.delta_vs_best_micros)], ['Allocation left', gal(ev.landed.allocation_remaining_gal)]] as [string, string][]) : []),
        ['Load total', cents(ev?.landed.total_cents ?? cost.total_cents)],
      ]}
    />
    {#if ev && ev.issues.length}
      <h3 class="u-section-h">Issues</h3>
      <ul class="flex flex-col gap-1 text-xs">
        {#each ev.issues as i (i.code)}<li class={i.blocking ? 'font-semibold text-danger-ink' : 'text-ink-2'}>{i.blocking ? 'Blocking: ' : ''}{i.message}</li>{/each}
      </ul>
    {/if}
  {/if}
</Drawer>
