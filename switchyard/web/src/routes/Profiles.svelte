<script lang="ts">
  // Profiles: server-side search + paging; row opens the profile detail.
  import { api, unwrap } from '../lib/api/client';
  import type { ProfilePage, ProfileSummary } from '../lib/api/types';
  import Badge from '../lib/components/Badge.svelte';
  import Button from '../lib/components/Button.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import Input from '../lib/components/Input.svelte';
  import Table from '../lib/components/Table.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import type { Column } from '../lib/components/table';
  import { date, int } from '../lib/format';
  import { router } from '../lib/router.svelte';
  import { Resource } from '../lib/stores/resource.svelte';

  const PAGE = 50;
  let q = $state(router.query.get('q') ?? '');
  let page = $state(Math.max(1, Number(router.query.get('page')) || 1));
  let applied = $state(router.query.get('q') ?? '');
  let search: HTMLInputElement | null = $state(null);
  const res = new Resource<ProfilePage>(() =>
    unwrap(api.GET('/api/profiles', { params: { query: { q: applied || undefined, page, page_size: PAGE } } })),
  );
  $effect(() => {
    void applied;
    void page;
    router.setQuery({ q: applied || null, page: page > 1 ? String(page) : null });
    void res.load();
  });
  let timer: ReturnType<typeof setTimeout> | undefined;
  function onSearch() {
    clearTimeout(timer);
    timer = setTimeout(() => {
      page = 1;
      applied = q.trim();
    }, 250);
  }

  const columns: Column<ProfileSummary>[] = [
    { key: 'name', label: 'Name' },
    { key: 'email', label: 'Email' },
    { key: 'plan', label: 'Plan' },
    { key: 'country', label: 'Country' },
    { key: 'signed_up_at', label: 'Signup' },
    { key: 'sessions_7d', label: 'Sessions 7d', align: 'right' },
  ];
  const total = $derived(res.data?.total ?? 0);
  const pages = $derived(Math.max(1, Math.ceil(total / PAGE)));

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || isTyping(e) || document.querySelector('[aria-modal="true"]')) return;
    if (e.key === '/') { e.preventDefault(); search?.focus(); }
  }
</script>

<svelte:window {onkeydown} />

<div class="mx-auto flex w-full max-w-6xl flex-col gap-4 px-6 py-6">
  <div class="flex items-end gap-3">
    <div class="flex-1">
      <h1 class="text-xl font-[650]">Profiles</h1>
      <p class="mt-1 text-ink-2">Everyone who has sent an event. Open one to see why journeys treated them the way they did.</p>
    </div>
    <Input label="Search profiles" hideLabel type="search" placeholder="Name, email or id  /" bind:value={q} bind:el={search} oninput={onSearch} class="w-72" />
  </div>

  {#if res.error}
    <ErrorState message={res.error && res.error.length ? `Could not load profiles. ${res.error}` : 'Could not load profiles.'} onretry={() => res.load()} />
  {:else}
    <div class="u-card overflow-hidden">
      <Table
        caption="Profiles"
        {columns}
        rows={res.data?.items ?? []}
        key={(r) => r.id}
        manualSort
        loading={res.loading && !res.data}
        empty={applied ? `No profiles match '${applied}'.` : 'No profiles yet. Send events to POST /api/events to create them.'}
        onrowclick={(r) => router.go(`/profiles/${r.id}`)}
      >
        {#snippet row(r)}
          <td class="font-medium">{r.name}</td>
          <td class="text-ink-2">{r.email ?? '–'}</td>
          <td>{#if r.plan}<Badge tone={r.plan === 'pro' ? 'accent' : 'neutral'}>{r.plan}</Badge>{:else}–{/if}</td>
          <td>{r.country ?? '–'}</td>
          <td class="num text-ink-2">{date(r.signed_up_at)}</td>
          <td class="r num">{int(r.sessions_7d)}</td>
        {/snippet}
      </Table>
    </div>
    {#if res.data && total > 0}
      <div class="flex items-center justify-end gap-3 text-sm text-ink-2">
        <span><span class="num">{int(total)}</span> profiles · page <span class="num">{page}</span> of <span class="num">{pages}</span></span>
        <Button size="sm" disabled={page <= 1} onclick={() => (page -= 1)}>Previous</Button>
        <Button size="sm" disabled={page >= pages} onclick={() => (page += 1)}>Next</Button>
      </div>
    {/if}
  {/if}
</div>
