<script lang="ts">
  // Sessions library: list, search, source filter, New session (upload / match sim / drill), delete.
  import { onMount } from 'svelte';
  import { api, unwrap, reason, ApiError } from '../lib/api/client';
  import type { CodeWindowSummary, Match, MatchList } from '../lib/api/types';
  import { Resource } from '../lib/stores/resource.svelte';
  import { router } from '../lib/router.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import { int, date as fmtDate } from '../lib/format';
  import { mmss, matchTitle } from '../lib/time';
  import Table from '../lib/components/Table.svelte';
  import type { Column, Sort } from '../lib/components/table';
  import Button from '../lib/components/Button.svelte';
  import Input from '../lib/components/Input.svelte';
  import Select from '../lib/components/Select.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Badge from '../lib/components/Badge.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import ConfirmDialog from '../lib/components/ConfirmDialog.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import RowMenu from '../lib/hm/RowMenu.svelte';

  let q = $state('');
  let kind = $state<'all' | 'video' | 'sim'>('all');
  let sort = $state<Sort>(null);
  const list = new Resource<MatchList>(() =>
    unwrap(api.GET('/api/matches', { params: { query: { ...(q.trim() ? { q: q.trim() } : {}), ...(kind !== 'all' ? { kind } : {}) } } })),
  );
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    void q;
    void kind;
    clearTimeout(timer);
    timer = setTimeout(() => void list.load(), 200);
  });
  const rows = $derived(list.data?.items ?? []);
  const filtered = $derived(q.trim() !== '' || kind !== 'all');
  const columns: Column<Match>[] = [
    { key: 'name', label: 'Name', sortable: true },
    { key: 'kind', label: 'Source' },
    { key: 'played_on', label: 'Date', sortable: true },
    { key: 'instance_count', label: 'Instances', sortable: true, align: 'right' },
    { key: 'duration_ms', label: 'Duration', sortable: true, align: 'right' },
    { key: 'actions', label: 'Actions', align: 'right' },
  ];
  let searchEl: HTMLInputElement | null = $state(null);
  const open = (m: Match) => router.go(`/sessions/${m.id}/code`);

  // ---- delete
  let toDelete = $state<Match | null>(null);
  let deleting = $state(false);
  async function doDelete() {
    if (!toDelete) return;
    deleting = true;
    try {
      await unwrap(api.DELETE('/api/matches/{matchId}', { params: { path: { matchId: toDelete.id } } }));
      toasts.success('Session deleted.');
      toDelete = null;
      void list.load();
    } catch (e) {
      toasts.error(`Couldn't delete that session. ${reason(e)}`);
    } finally {
      deleting = false;
    }
  }

  // ---- new session
  let creating = $state(false);
  let source = $state<'video' | 'sim' | 'drill'>('sim');
  let name = $state('');
  let opponent = $state('');
  let playedOn = $state(new Date().toISOString().slice(0, 10));
  let windowId = $state('');
  let seed = $state(String(Math.floor(Math.random() * 4294967295)));
  let file = $state<File | null>(null);
  let progress = $state<number | null>(null);
  let busy = $state(false);
  let errors = $state<Record<string, string>>({});
  let windows = $state<CodeWindowSummary[]>([]);
  async function openNew() {
    creating = true;
    errors = {};
    try {
      windows = await unwrap(api.GET('/api/code-windows'));
      if (!windowId && windows[0]) windowId = String(windows[0].id);
    } catch {
      windows = [];
    }
  }
  function upload(matchId: number, f: File): Promise<void> {
    // XHR for upload progress (fetch has no upload progress); same cookie + Origin as the client.
    return new Promise((resolve, reject) => {
      const x = new XMLHttpRequest();
      const base = (import.meta.env.VITE_API_BASE ?? '').replace(/\/$/, '');
      x.open('PUT', `${base}/api/matches/${matchId}/video`);
      x.withCredentials = true;
      x.upload.onprogress = (e) => e.lengthComputable && (progress = e.loaded / e.total);
      x.onload = () => (x.status >= 200 && x.status < 300 ? resolve() : reject(new Error(String(x.status))));
      x.onerror = () => reject(new Error('network'));
      const fd = new FormData();
      fd.append('file', f);
      x.send(fd);
    });
  }
  async function create() {
    errors = {};
    if (!name.trim()) errors.name = 'Give the session a name.';
    if (source === 'video' && !file) errors.file = 'Choose a video file.';
    if (source !== 'video' && !/^\d+$/.test(seed.trim())) errors.seed = 'Seed is a whole number.';
    if (Object.keys(errors).length) return;
    busy = true;
    try {
      const m = await unwrap(
        api.POST('/api/matches', {
          body: {
            name: name.trim(),
            opponent: opponent.trim(),
            played_on: playedOn,
            kind: source === 'video' ? 'video' : 'sim',
            ...(source !== 'video' ? { sim_variant: source === 'drill' ? 'drill' : 'match', seed: Number(seed) } : {}),
            ...(windowId ? { code_window_id: Number(windowId) } : {}),
          },
        }),
      );
      if (source === 'video' && file) {
        progress = 0;
        try {
          await upload(m.id, file);
        } catch {
          toasts.error('Upload failed. The file may be too large (limit shown in settings) or not a video.');
          progress = null;
          busy = false;
          void list.load();
          return;
        }
      }
      creating = false;
      progress = null;
      router.go(`/sessions/${m.id}/code`);
    } catch (e) {
      if (e instanceof ApiError && e.status === 422) {
        errors = { name: e.fieldErrors('name')[0] ?? '', seed: e.fieldErrors('seed')[0] ?? '', form: e.message };
      } else toasts.error(`Couldn't create the session. ${reason(e)}`);
    } finally {
      busy = false;
    }
  }
  const maxMb = $derived(list.data ? Math.round(list.data.limits.max_upload_bytes / 1048576) : null);
  let dragOver = $state(false);

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || isTyping(e) || e.ctrlKey || e.metaKey || e.altKey || document.querySelector('[aria-modal="true"]')) return;
    if (e.key === 'n' || e.key === 'N') {
      e.preventDefault();
      void openNew();
    } else if (e.key === '/') {
      e.preventDefault();
      searchEl?.focus();
    }
  }
  onMount(() => {
    if (router.query.get('new') === '1') void openNew();
  });
</script>

<svelte:window {onkeydown} />

<div class="mx-auto flex w-full max-w-[1100px] flex-col gap-4 px-6 py-6">
  <div class="flex flex-wrap items-end gap-3">
    <h1 class="mr-auto text-xl font-[650]">Sessions</h1>
    <Input label="Search sessions" hideLabel placeholder="Search name or opponent  (/)" type="search" bind:value={q} bind:el={searchEl} class="w-64" />
    <Segmented label="Source" bind:value={kind} options={[{ value: 'all', label: 'All' }, { value: 'video', label: 'Video' }, { value: 'sim', label: 'Simulated' }]} />
    <Button variant="primary" onclick={openNew} title="New session (N)">New session</Button>
  </div>

  {#if list.error}
    <div class="u-card p-6" data-state="error"><ErrorState message="Couldn't load your sessions." onretry={() => list.load()} /></div>
  {:else if list.data && rows.length === 0 && !filtered}
    <div class="u-card p-8">
      <EmptyState title="No sessions yet" message="Upload a match video or start a simulated match to begin coding.">
        {#snippet action()}<Button variant="primary" onclick={openNew}>New session</Button>{/snippet}
      </EmptyState>
    </div>
  {:else}
    <div class="u-card overflow-visible">
      <Table caption="Sessions" {columns} {rows} key={(r) => r.id} bind:sort loading={!list.data} onrowclick={open} empty="No sessions match this search.">
        {#snippet row(m)}
          <td><div class="font-medium">{matchTitle(m)}</div><div class="text-xs text-ink-3">{m.sim_variant === 'drill' ? 'Practice drill' : m.opponent ? `v ${m.opponent}` : ''}</div></td>
          <td><Badge tone={m.kind === 'sim' ? 'accent' : 'neutral'}>{m.kind === 'sim' ? 'Simulator' : 'Video'}</Badge></td>
          <td class="num">{fmtDate(m.played_on)}</td>
          <td class="r num">{int(m.instance_count)}</td>
          <td class="r num">{m.duration_ms == null ? 'n/a' : mmss(m.duration_ms)}</td>
          <td class="r">
            <span class="inline-flex items-center gap-1">
              <Button size="sm" onclick={(e) => { e.stopPropagation(); open(m); }}>Open</Button>
              <RowMenu label="More actions for {matchTitle(m)}" items={[{ label: 'Analyze', run: () => router.go(`/sessions/${m.id}/analyze`) }, { label: 'Delete', danger: true, run: () => (toDelete = m) }]} />
            </span>
          </td>
        {/snippet}
      </Table>
    </div>
  {/if}
</div>

<Modal open={creating} title="New session" onclose={() => !busy && (creating = false)} width={520}>
  <div class="flex flex-col gap-3">
    <Segmented label="Source" bind:value={source} options={[{ value: 'video', label: 'Upload video' }, { value: 'sim', label: 'Match simulator' }, { value: 'drill', label: 'Practice drill' }]} />
    <Input label="Name" bind:value={name} error={errors.name || null} placeholder="Spring Cup" />
    <div class="grid grid-cols-2 gap-3">
      <Input label="Opponent" bind:value={opponent} placeholder="Harbor FC" />
      <Input label="Date" type="date" bind:value={playedOn} />
    </div>
    {#if windows.length}
      <Select label="Code window" bind:value={windowId} options={windows.map((w) => ({ value: String(w.id), label: w.name }))} />
    {/if}
    {#if source === 'video'}
      <label
        class="flex cursor-pointer flex-col items-center gap-1 rounded-md border border-dashed p-6 text-center {dragOver ? 'border-accent bg-accent-soft' : 'border-line-strong'}"
        ondragover={(e) => { e.preventDefault(); dragOver = true; }}
        ondragleave={() => (dragOver = false)}
        ondrop={(e) => { e.preventDefault(); dragOver = false; file = e.dataTransfer?.files[0] ?? null; }}
      >
        <span>{file ? file.name : 'Drop a video or choose a file. MP4 plays best.'}</span>
        {#if maxMb}<span class="text-xs text-ink-3">Up to {int(maxMb)} MB</span>{/if}
        <input type="file" accept="video/mp4,video/webm,video/quicktime" class="sr-only" onchange={(e) => (file = (e.currentTarget as HTMLInputElement).files?.[0] ?? null)} />
      </label>
      {#if errors.file}<p class="text-xs text-danger-ink">{errors.file}</p>{/if}
      {#if progress != null}
        <div role="progressbar" aria-label="Upload progress" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(progress * 100)} class="h-2 rounded-full bg-surface-3">
          <div class="h-full rounded-full bg-accent" style="width: {progress * 100}%"></div>
        </div>
      {/if}
    {:else}
      <div class="flex items-end gap-2">
        <Input label="Seed" numeric bind:value={seed} error={errors.seed || null} class="flex-1" helper="Same seed, same match." />
        <Button onclick={() => (seed = String(Math.floor(Math.random() * 4294967295)))}>Random</Button>
      </div>
    {/if}
    {#if errors.form}<p class="text-xs text-danger-ink" role="alert">{errors.form}</p>{/if}
  </div>
  {#snippet footer()}
    <Button onclick={() => (creating = false)} disabled={busy}>Cancel</Button>
    <Button variant="primary" loading={busy} onclick={create}>Create session</Button>
  {/snippet}
</Modal>

<ConfirmDialog
  open={toDelete != null}
  title="Delete session"
  message="Delete this session? Its footage and all coding are removed. This cannot be undone."
  confirmLabel="Delete"
  danger
  busy={deleting}
  onconfirm={doDelete}
  oncancel={() => (toDelete = null)}
/>
