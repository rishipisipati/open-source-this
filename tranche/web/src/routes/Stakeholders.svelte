<script lang="ts">
  import Plus from '@lucide/svelte/icons/plus';
  import Search from '@lucide/svelte/icons/search';
  import Upload from '@lucide/svelte/icons/upload';
  import Users from '@lucide/svelte/icons/users';
  import ArrowUpDown from '@lucide/svelte/icons/arrow-up-down';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import Button from '../lib/components/Button.svelte';
  import PageHeader from '../lib/components/PageHeader.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorCard from '../lib/components/ErrorCard.svelte';
  import Swatch from '../lib/components/Swatch.svelte';
  import Num from '../lib/components/Num.svelte';
  import StakeholderDrawer from '../lib/ledger/StakeholderDrawer.svelte';
  import { resource } from '../lib/stores/resource.svelte';
  import { getCap, getStakeholders, getSafes, keys } from '../lib/data';
  import { session, seriesKey } from '../lib/stores/session.svelte';
  import { page } from '../lib/stores/page.svelte';
  import { density } from '../lib/stores/ui.svelte';
  import { shortcuts } from '../lib/stores/shortcuts.svelte';
  import { router, cpath } from '../lib/router.svelte';
  import { grid } from '../lib/grid';
  import { KIND_LABEL, paletteIndex } from '../lib/model';
  import { fmtDate, fmtMoney, fmtPct, fmtShares, todayISO } from '../lib/format';
  import { Rational } from '../lib/engine/rational';

  const cid = $derived(router.route.params.cid as string);
  const today = todayISO();
  $effect(() => page.set({ crumbs: [{ label: session.company?.name ?? '' }, { label: 'Stakeholders' }], title: 'Stakeholders' }));
  $effect(() => shortcuts.register({ n: () => router.navigate(cpath(cid, '/stakeholders/new')) }));

  const people = resource(() => keys.stakeholders(cid), () => getStakeholders(cid));
  const cap = resource(() => keys.cap(cid, today), () => getCap(cid));
  const safes = resource(() => keys.safes(cid, 'outstanding'), () => getSafes(cid, 'outstanding'));

  const kind = $derived(router.query.get('type') ?? 'all');
  let q = $state(router.query.get('q') ?? '');
  type SortKey = 'name' | 'fd' | 'pct' | 'activity';
  let sort = $state<{ key: SortKey; dir: 'asc' | 'desc' }>({ key: 'pct', dir: 'desc' });

  const rows = $derived.by(() => {
    const ps = people.data ?? [];
    const needle = q.trim().toLowerCase();
    const out = ps
      .filter((p) => kind === 'all' || p.kind === kind)
      .filter((p) => !needle || p.name.toLowerCase().includes(needle) || (p.email ?? '').toLowerCase().includes(needle))
      .map((p) => {
        const r = cap.data?.stakeholders.find((x) => x.stakeholderId === p.id);
        const common = r?.holdings.filter((h) => cap.data?.classes.find((c) => c.shareClassId === h.shareClassId)?.kind === 'common').reduce((a, h) => a + h.shares, 0) ?? 0;
        const pref = r?.holdings.filter((h) => cap.data?.classes.find((c) => c.shareClassId === h.shareClassId)?.kind === 'preferred').reduce((a, h) => a + h.asConvertedShares, 0) ?? 0;
        const safeP = Rational.sum((safes.data ?? []).filter((s) => s.stakeholder.id === p.id).map((s) => s.principal));
        return { p, r, common, pref, options: r?.options.outstanding ?? 0, safe: safeP, fd: r?.fdShares ?? 0, pct: r?.fdPct ?? '0' };
      });
    const dir = sort.dir === 'asc' ? 1 : -1;
    out.sort((a, b) => {
      switch (sort.key) {
        case 'name':
          return a.p.name.localeCompare(b.p.name) * dir;
        case 'activity':
          return (a.p.lastActivityDate ?? '').localeCompare(b.p.lastActivityDate ?? '') * dir;
        default:
          return (a.fd - b.fd) * dir || a.p.name.localeCompare(b.p.name);
      }
    });
    return out;
  });
  const maxPct = $derived(Math.max(0.0001, ...rows.map((r) => Rational.from(r.pct).toNumber())));
  function setSort(key: SortKey) {
    sort = sort.key === key ? { key, dir: sort.dir === 'asc' ? 'desc' : 'asc' } : { key, dir: key === 'name' ? 'asc' : 'desc' };
  }
  const ariaSort = (k: SortKey) => (sort.key === k ? (sort.dir === 'asc' ? 'ascending' : 'descending') : 'none');
  const drawer = $derived(router.route.name === 'stakeholders-new');
</script>

{#snippet sortHead(k: SortKey, label: string, right = false)}
  <th scope="col" class={right ? 'r' : ''} aria-sort={ariaSort(k)}>
    <button type="button" class="group inline-flex items-center gap-1 uppercase" onclick={() => setSort(k)}>
      {label}
      {#if sort.key === k}{#if sort.dir === 'asc'}<ArrowUp size={12} strokeWidth={1.8} />{:else}<ArrowDown size={12} strokeWidth={1.8} />{/if}{:else}<ArrowUpDown size={12} strokeWidth={1.8} class="opacity-0 group-hover:opacity-100" />{/if}
    </button>
  </th>
{/snippet}

<div class="mx-auto max-w-[1440px] space-y-3 px-6 py-5">
  <PageHeader title="Stakeholders" overline="People and entities">
    {#snippet sub()}{#if people.data}<span class="num">{people.data.length}</span> stakeholders · positions from the cap table as of {fmtDate(today)}{:else}&nbsp;{/if}{/snippet}
    {#snippet actions()}<Button variant="primary" icon={Plus} href={cpath(cid, '/stakeholders/new')} kbd="N">New stakeholder</Button>{/snippet}
  </PageHeader>

  <div class="panel flex flex-wrap items-center gap-2 px-3 py-2.5">
    <label class="input input-sm flex w-64 items-center gap-2" for="sh-q">
      <Search size={14} strokeWidth={1.6} class="text-text-muted" aria-hidden="true" />
      <span class="vh">Search stakeholders</span>
      <input id="sh-q" data-page-search bind:value={q} placeholder="Name or email  /" class="w-full bg-transparent text-sm outline-none placeholder:text-text-muted" />
    </label>
    <Segmented
      label="Stakeholder type"
      value={kind}
      class="ml-auto"
      options={[
        { value: 'all', label: 'All' },
        { value: 'founder', label: 'Founders' },
        { value: 'employee', label: 'Employees' },
        { value: 'advisor', label: 'Advisors' },
        { value: 'investor', label: 'Investors' },
        { value: 'entity', label: 'Entities' },
      ]}
      onchange={(v) => router.setQuery({ type: v === 'all' ? null : v })}
    />
  </div>

  {#if people.error}
    <ErrorCard what="stakeholders" error={people.error} onretry={people.reload} overviewHref={cpath(cid)} />
  {:else}
    <section class="panel overflow-auto" aria-busy={people.loading}>
      <table class="tbl {density.compact ? 'dense' : ''}" role="grid" aria-label="Stakeholders" use:grid={{ onopen: (row) => router.navigate(cpath(cid, `/stakeholders/${row.dataset.id}`)) }}>
        <thead>
          <tr>
            {@render sortHead('name', 'Name')}
            <th scope="col">Type</th>
            <th scope="col" class="r">Common</th>
            <th scope="col" class="r">Preferred</th>
            <th scope="col" class="r">Options</th>
            <th scope="col" class="r">SAFEs</th>
            {@render sortHead('fd', 'FD shares', true)}
            {@render sortHead('pct', 'FD %', true)}
            {@render sortHead('activity', 'Last activity')}
          </tr>
        </thead>
        <tbody>
          {#if people.loading}
            {#each Array.from({ length: 10 }, (_, i) => i) as i (i)}<tr><td><Skeleton w="{45 + (i % 4) * 10}%" /></td><td><Skeleton w="50%" /></td>{#each [0, 1, 2, 3, 4, 5] as j (j)}<td><Skeleton w="55%" class="ml-auto" /></td>{/each}<td><Skeleton w="60%" /></td></tr>{/each}
          {:else if (people.data ?? []).length === 0}
            <tr><td colspan="9">
              <EmptyState icon={Users} title="No stakeholders yet" body="Add founders, employees and investors — or they’ll be created as you import a ledger.">
                {#snippet actions()}<Button variant="primary" icon={Plus} href={cpath(cid, '/stakeholders/new')}>New stakeholder</Button><Button icon={Upload} href={cpath(cid, '/ledger/import')}>Import CSV</Button>{/snippet}
              </EmptyState>
            </td></tr>
          {:else if rows.length === 0}
            <tr><td colspan="9" class="!h-16 text-center text-text-muted">No stakeholders match “{q}”. <button class="font-semibold text-accent hover:underline" onclick={() => (q = '')}>Clear search</button></td></tr>
          {:else}
            {#each rows as x (x.p.id)}
              <tr data-row data-id={x.p.id} tabindex="-1" class="clickable" onclick={(e) => !(e.target as HTMLElement).closest('.explainable') && router.navigate(cpath(cid, `/stakeholders/${x.p.id}`))}>
                <td>
                  <span class="flex items-center gap-2.5">
                    <Swatch index={x.r ? paletteIndex(session.palette, seriesKey(x.r.group, x.p.id)) : null} />
                    <span class="min-w-0"><a href={cpath(cid, `/stakeholders/${x.p.id}`)} tabindex="-1" class="font-semibold no-underline hover:underline">{x.p.name}</a>{#if x.p.email}<span class="ml-2 text-xs text-text-muted">{x.p.email}</span>{/if}</span>
                  </span>
                </td>
                <td class="muted">{KIND_LABEL[x.p.kind]}</td>
                <td class="r">{x.common ? fmtShares(x.common) : '—'}</td>
                <td class="r">{x.pref ? fmtShares(x.pref) : '—'}</td>
                <td class="r">{x.options ? fmtShares(x.options) : '—'}</td>
                <td class="r">{x.safe.gt(0) ? fmtMoney(x.safe) : '—'}</td>
                <td class="r" data-primary>{#if x.fd}<Num value={fmtShares(x.fd)} id="captable:{today}:holder:{x.p.id}:fdShares" context="{x.p.name} fully diluted shares" />{:else}<span class="dash">—</span>{/if}</td>
                <td class="r">
                  <span class="inline-flex items-center justify-end gap-2">
                    <span class="hidden h-1.5 w-14 overflow-hidden rounded-xs bg-surface-sunken md:inline-block" aria-hidden="true"><span class="block h-full bg-text-subtle" style="width:{(Rational.from(x.pct).toNumber() / maxPct) * 100}%"></span></span>
                    {#if x.fd}<Num value={fmtPct(x.pct)} id="captable:{today}:holder:{x.p.id}:fdPct" context="{x.p.name} ownership" />{:else}<span class="dash">—</span>{/if}
                  </span>
                </td>
                <td class="num text-xs text-text-muted">{fmtDate(x.p.lastActivityDate)}</td>
              </tr>
            {/each}
          {/if}
        </tbody>
      </table>
    </section>
  {/if}
</div>

{#if drawer}
  <StakeholderDrawer {cid} onclose={() => router.navigate(cpath(cid, '/stakeholders'), { force: true })} existing={people.data ?? []} />
{/if}
