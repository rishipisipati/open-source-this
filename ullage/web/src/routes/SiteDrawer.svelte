<script lang="ts">
  import { api, reason, unwrap } from '../lib/api/client';
  import type { SiteInventory } from '../lib/api/types';
  import { Resource } from '../lib/stores/resource.svelte';
  import { router } from '../lib/router.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { dur, gal, hm, int, NA } from '../lib/format';
  import Drawer from '../lib/components/Drawer.svelte';
  import Button from '../lib/components/Button.svelte';
  import ErrorPanel from '../lib/components/ErrorPanel.svelte';
  import TankChart from '../lib/components/TankChart.svelte';
  import TankGauge from '../lib/components/TankGauge.svelte';
  import RunoutBadge from '../lib/components/RunoutBadge.svelte';
  import ProductChip from '../lib/components/ProductChip.svelte';
  import Equation from '../lib/components/Equation.svelte';

  let { siteId, tankId, onclose }: { siteId: number | null; tankId: number | null; onclose: () => void } = $props();

  const res = new Resource<SiteInventory>(() => unwrap(api.GET('/api/sites/{siteId}/inventory', { params: { path: { siteId: siteId ?? 0 } } })));
  let creating = $state<number | null>(null);

  $effect(() => {
    if (siteId != null) void res.load();
  });

  async function createLoad(productId: number, tank: number) {
    if (siteId == null) return;
    creating = tank;
    try {
      const l = await unwrap(api.POST('/api/loads', { body: { product_id: productId, drops: [{ site_id: siteId }] } }));
      toasts.success(`${l.code} created. Place it on the Dispatch Board.`, { label: 'Open Dispatch', run: () => router.go('/dispatch') });
    } catch (e) {
      toasts.error(`Couldn't create the load. ${reason(e)}`);
    } finally {
      creating = null;
    }
  }
</script>

<Drawer open={siteId != null} title={res.data?.site.name ?? 'Site'} {onclose}>
  {#snippet subtitle()}
    {#if res.data}<span class="text-xs text-ink-3">{res.data.site.city} · {res.data.site.code} · as of <span class="num">{hm(res.data.as_of)}</span></span>{/if}
  {/snippet}
  {#if res.loading && !res.data}
    <div aria-busy="true" class="flex flex-col gap-3">
      {#each [0, 1] as i (i)}<div class="u-skel h-40! w-full"></div>{/each}
    </div>
  {:else if res.error}
    <ErrorPanel message="Couldn't load this site. {res.error}" onretry={() => res.load()} />
  {:else if res.data}
    {@const data = res.data}
    <div class="flex flex-col gap-6">
      {#each [...data.tanks].sort((a, b) => (a.tank_id === tankId ? -1 : b.tank_id === tankId ? 1 : 0)) as t (t.tank_id)}
        <section aria-labelledby="tank-{t.tank_id}" class="flex flex-col gap-3 {t.tank_id === tankId ? '' : 'border-t border-line pt-5'}">
          <div class="flex items-center justify-between">
            <h3 id="tank-{t.tank_id}" class="flex items-center gap-2 font-semibold"><ProductChip code={t.product.code} name={t.product.name} /><span class="num text-xs font-normal text-ink-3">tank {t.tank_id}</span></h3>
            <RunoutBadge severity={t.severity} minutes={t.why?.minutes_to_runout ?? null} at={t.runout_at} />
          </div>
          <TankGauge size="lg" gallons={t.gallons} capacity={t.capacity_gal} safety={t.safety_gal} reorderAt={t.capacity_gal - t.target_drop_gal} product={t.product.code} openNow={t.reorder_window.open_now} />
          <TankChart tank={t} now={data.as_of} />
          <div>
            <h4 class="u-section-h">Why this runout time</h4>
            {#if t.why}
              {@const w = t.why}
              <Equation
                label="Runout arithmetic"
                rows={[
                  [`Reading ${hm(w.reading_at)}`, gal(w.reading_gallons)],
                  ['Forecast draw', `- ${int(w.avg_rate_gal_per_hour)} gal/h`],
                  ['Safety level', gal(w.safety_gal)],
                  ['Hours to safety', w.minutes_to_safety == null ? NA : dur(w.minutes_to_safety)],
                  ['Hours to runout', w.minutes_to_runout == null ? 'beyond 24 h' : dur(w.minutes_to_runout)],
                  [
                    'Projected runout',
                    w.minutes_to_runout == null ? NA : `${int(w.reading_gallons)} - ${int(w.avg_rate_gal_per_hour)} x ${dur(w.minutes_to_runout)} = 0 gal at ${hm(t.runout_at)}`,
                  ],
                ]}
              />
            {:else}
              <p class="text-xs text-ink-3">No reading yet for this tank, so no projection.</p>
            {/if}
            <p class="mt-2 text-xs text-ink-2">
              Reorder window:
              <span class="num">{t.reorder_window.open_now ? 'Open now' : t.reorder_window.opens_at ? `${hm(t.reorder_window.opens_at)} to ${hm(t.reorder_window.closes_at)}` : 'not within 24 h'}</span>
              · target drop <span class="num">{gal(t.target_drop_gal)}</span>
            </p>
          </div>
          <div class="flex gap-2">
            <Button size="sm" onclick={() => router.go(`/best-buy?product=${t.product.id}&site=${data.site.id}&gallons=${t.target_drop_gal}`)}>Find best buy</Button>
            <Button size="sm" variant="primary" loading={creating === t.tank_id} onclick={() => createLoad(t.product.id, t.tank_id)}>Create load</Button>
          </div>
        </section>
      {/each}
    </div>
  {/if}
</Drawer>
