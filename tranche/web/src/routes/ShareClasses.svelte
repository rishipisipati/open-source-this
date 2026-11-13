<script lang="ts">
  import Plus from '@lucide/svelte/icons/plus';
  import Layers from '@lucide/svelte/icons/layers';
  import Button from '../lib/components/Button.svelte';
  import PageHeader from '../lib/components/PageHeader.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorCard from '../lib/components/ErrorCard.svelte';
  import ClassDrawer from '../lib/ledger/ClassDrawer.svelte';
  import { resource } from '../lib/stores/resource.svelte';
  import { getClasses, keys } from '../lib/data';
  import { session } from '../lib/stores/session.svelte';
  import { page } from '../lib/stores/page.svelte';
  import { shortcuts } from '../lib/stores/shortcuts.svelte';
  import { router, cpath } from '../lib/router.svelte';
  import { grid } from '../lib/grid';
  import { classSummary } from '../lib/ledger/classSummary';
  import { fmtMoney, fmtMoneyCompact, fmtMultiple, fmtPrice, fmtShares } from '../lib/format';
  import { Rational } from '../lib/engine/rational';

  const cid = $derived(router.route.params.cid as string);
  $effect(() => page.set({ crumbs: [{ label: session.company?.name ?? '' }, { label: 'Share classes' }], title: 'Share classes' }));
  $effect(() => shortcuts.register({ n: () => router.navigate(cpath(cid, '/classes/new')) }));
  const list = resource(() => keys.classes(cid), () => getClasses(cid));
  const sorted = $derived(
    [...(list.data ?? [])].sort((a, b) => {
      const rank = (k: string) => (k === 'preferred' ? 0 : k === 'common' ? 1 : 2);
      return rank(a.kind) - rank(b.kind) || (a.seniority ?? 99) - (b.seniority ?? 99) || a.name.localeCompare(b.name);
    }),
  );
  // Preference stack: tiers by seniority (pari passu side by side) with total LP.
  const tiers = $derived.by(() => {
    const prefs = sorted.filter((c) => c.kind === 'preferred');
    const ranks = [...new Set(prefs.map((c) => c.seniority ?? 1))].sort((a, b) => a - b);
    return ranks.map((r) => ({ rank: r, classes: prefs.filter((c) => (c.seniority ?? 1) === r) }));
  });
  const maxLp = $derived(Math.max(1, ...sorted.map((c) => Rational.from(c.stats.liquidationPreference).toNumber())));

  const r = $derived(router.route);
  const drawerOpen = $derived(r.name === 'classes-new' || r.name === 'class');
  const editing = $derived(r.name === 'class' ? (list.data?.find((c) => c.id === r.params.clsid) ?? null) : null);
  const kindLabel = (k: string) => (k === 'option_pool' ? 'Option pool' : k === 'preferred' ? 'Preferred' : 'Common');
  const partLabel = (p: string | null) => (p === 'full' ? 'Participating' : p === 'capped' ? 'Capped' : p === 'none' ? 'Non-participating' : '—');
</script>

<div class="mx-auto max-w-[1440px] space-y-3 px-6 py-5">
  <PageHeader title="Share classes" overline="Terms">
    {#snippet sub()}Preferred terms drive the exit waterfall and round modeling. Edits never change the ledger.{/snippet}
    {#snippet actions()}<Button variant="primary" icon={Plus} href={cpath(cid, '/classes/new')} kbd="N">New share class</Button>{/snippet}
  </PageHeader>

  {#if list.error}
    <ErrorCard what="share classes" error={list.error} onretry={list.reload} overviewHref={cpath(cid)} />
  {:else if list.data && list.data.length === 0}
    <div class="panel">
      <EmptyState icon={Layers} title="No share classes yet" body="Start with Common and an option pool; add preferred series when you raise.">
        {#snippet actions()}<Button variant="primary" href={cpath(cid, '/classes/new?kind=common')}>Create Common</Button><Button href={cpath(cid, '/classes/new?kind=option_pool')}>Create option pool</Button>{/snippet}
      </EmptyState>
    </div>
  {:else}
    <div class="grid gap-3 xl:grid-cols-[minmax(0,1fr)_300px]">
      <section class="panel self-start overflow-auto" aria-busy={list.loading}>
        <table class="tbl" role="grid" aria-label="Share classes" use:grid={{ onopen: (row) => router.navigate(cpath(cid, `/classes/${row.dataset.id}`)) }}>
          <thead>
            <tr>
              <th scope="col">Name</th><th scope="col">Kind</th><th scope="col" class="r">Authorized</th><th scope="col" class="r">Issued</th><th scope="col" class="r">Issue price</th><th scope="col" class="r">Pref.</th><th scope="col">Participation</th><th scope="col" class="r">Rank</th><th scope="col" class="r">Conv.</th>
            </tr>
          </thead>
          <tbody>
            {#if list.loading}
              {#each [0, 1, 2] as i (i)}<tr><td colspan="9"><Skeleton /></td></tr>{/each}
            {:else}
              {#each sorted as c (c.id)}
                <tr data-row data-id={c.id} tabindex="-1" class="clickable" onclick={() => router.navigate(cpath(cid, `/classes/${c.id}`))} aria-selected={editing?.id === c.id}>
                  <td>
                    <span class="font-semibold">{c.name}</span>
                    <span class="desc block max-w-[40ch] text-xs leading-snug text-text-muted">{classSummary(c)}</span>
                  </td>
                  <td class="muted">{kindLabel(c.kind)}</td>
                  <td class="r">{c.kind === 'option_pool' ? fmtShares(c.stats.reserved) : fmtShares(c.authorized)}</td>
                  <td class="r">{c.kind === 'option_pool' ? '—' : fmtShares(c.stats.issued)}</td>
                  <td class="r">{c.originalIssuePrice ? fmtPrice(c.originalIssuePrice) : '—'}</td>
                  <td class="r">{c.liquidationMultiple ? fmtMultiple(c.liquidationMultiple) : '—'}</td>
                  <td class="muted">{partLabel(c.participation)}{c.participation === 'capped' && c.participationCapMultiple ? ` (${fmtMultiple(c.participationCapMultiple)})` : ''}</td>
                  <td class="r">{c.seniority ?? '—'}</td>
                  <td class="r">{c.conversionRatio ? `${Rational.from(c.conversionRatio).toFixed(2)}` : '—'}</td>
                </tr>
              {/each}
            {/if}
          </tbody>
        </table>
      </section>

      <section class="panel self-start p-4" aria-labelledby="stack-h">
        <h2 id="stack-h" class="text-sm font-semibold">Preference stack</h2>
        <p class="text-xs text-text-muted">Paid top to bottom on an exit. Pari passu classes share a tier.</p>
        {#if tiers.length === 0}
          <p class="mt-4 text-sm text-text-muted">No preferred classes. Proceeds split pro rata across common.</p>
        {:else}
          <ol class="mt-3 grid gap-2" aria-label="Seniority tiers">
            {#each tiers as t (t.rank)}
              <li>
                <p class="caps-label">Seniority {t.rank}{t.classes.length > 1 ? ' · pari passu' : ''}</p>
                <div class="mt-1 flex gap-1">
                  {#each t.classes as c (c.id)}
                    {@const lp = Rational.from(c.stats.liquidationPreference).toNumber()}
                    <div class="flex-1 rounded-xs border border-border bg-surface-raised p-2">
                      <p class="truncate text-xs font-semibold">{c.name}</p>
                      <div class="mt-1.5 h-2 rounded-xs bg-surface-sunken"><div class="h-full rounded-xs bg-viz-1" style="width:{(lp / maxLp) * 100}%"></div></div>
                      <p class="num mt-1 text-xs" title={fmtMoney(c.stats.liquidationPreference)}>{fmtMoneyCompact(c.stats.liquidationPreference)} · {fmtMultiple(c.liquidationMultiple)}</p>
                    </div>
                  {/each}
                </div>
              </li>
            {/each}
            <li>
              <p class="caps-label">Then</p>
              <div class="mt-1 rounded-xs border border-dashed border-border-strong p-2 text-xs text-text-muted">Common and converted shares share the rest</div>
            </li>
          </ol>
        {/if}
      </section>
    </div>
  {/if}
</div>

{#if drawerOpen && (r.name === 'classes-new' || editing)}
  {#key editing?.id ?? 'new'}
    <ClassDrawer {cid} edit={editing} classes={list.data ?? []} initialKind={router.query.get('kind')} onclose={() => router.navigate(cpath(cid, '/classes'), { force: true })} />
  {/key}
{/if}

<style>
  .desc {
    white-space: normal;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  td:has(> .desc) {
    padding-top: 8px;
    padding-bottom: 8px;
  }
</style>
