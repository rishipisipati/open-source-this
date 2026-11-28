<script lang="ts">
  import { onMount } from 'svelte';
  import { api, unwrap, ApiError, reason } from '../lib/api/client';
  import type { Bank, BankList, ImportValidation } from '../lib/api/types';
  import { Resource } from '../lib/stores/resource.svelte';
  import { router } from '../lib/router.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import Table from '../lib/components/Table.svelte';
  import Button from '../lib/components/Button.svelte';
  import Drawer from '../lib/components/Drawer.svelte';
  import Input from '../lib/components/Input.svelte';
  import Badge from '../lib/components/Badge.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import type { Column, Sort } from '../lib/components/table';
  import BankDropzone from '../lib/game/BankDropzone.svelte';
  import ImportPreview from '../lib/game/ImportPreview.svelte';
  import { readFile, validate, commit, bankNameFrom, type PickedFile } from '../lib/game/upload';
  import { int, relative } from '../lib/format';

  const res = new Resource<BankList>(() => unwrap(api.GET('/api/banks')));
  onMount(() => void res.load());
  const banks = $derived(res.data?.items ?? []);

  let sort = $state<Sort>({ key: 'name', dir: 'ascending' });
  const columns: Column<Bank>[] = [
    { key: 'name', label: 'Name', sortable: true },
    { key: 'item_count', label: 'Items', sortable: true, align: 'right' },
    { key: 'topics', label: 'Topics', value: (b) => b.topics.length, sortable: true },
    { key: 'calibrated_pct', label: 'Calibrated', sortable: true, align: 'right' },
    { key: 'last_ride_at', label: 'Last ride', sortable: true },
  ];

  // upload drawer state
  let uploading = $state(false);
  let file = $state<PickedFile | null>(null);
  let checking = $state(false);
  let result = $state<ImportValidation | null>(null);
  let fileError = $state<string | null>(null);
  let name = $state('');
  let nameError = $state<string | null>(null);
  let importing = $state(false);
  let live = $state('');

  function openUpload() {
    uploading = true;
    reset();
  }
  function reset() {
    file = null;
    result = null;
    fileError = null;
    name = '';
    nameError = null;
  }
  async function onfile(f: File) {
    fileError = null;
    result = null;
    checking = true;
    try {
      file = await readFile(f);
      name = name || bankNameFrom(f.name);
      result = await validate(file);
      live = result.ok ? `${result.valid_rows} questions ready to import.` : `${result.error_rows} rows need fixes.`;
    } catch (e) {
      fileError = e instanceof ApiError && e.status === 413 ? 'That file is over 1 MB. Split it and try again.' : reason(e);
      live = fileError;
    } finally {
      checking = false;
    }
  }
  async function doImport() {
    if (!file || !result?.ok) return;
    const n = name.trim();
    if (!n) {
      nameError = 'Give the bank a name.';
      return;
    }
    importing = true;
    nameError = null;
    try {
      const b = await commit(file, n);
      toasts.success(`Imported ${int(b.item_count)} questions.`);
      uploading = false;
      reset();
      await res.load();
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) nameError = 'You already have a bank with that name.';
      else fileError = reason(e);
    } finally {
      importing = false;
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || isTyping(e) || document.querySelector('[aria-modal="true"]')) return;
    if (e.key === 'u' || e.key === 'U') {
      e.preventDefault();
      openUpload();
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="mx-auto flex w-full max-w-6xl flex-col gap-5 px-6 py-6">
  <div class="flex flex-wrap items-end justify-between gap-3">
    <div>
      <h1 class="font-display text-2xl font-semibold">Banks</h1>
      <p class="mt-1 text-ink-2">Your question banks. Each one is a track you can ride.</p>
    </div>
    <Button variant="primary" onclick={openUpload}>Upload bank <Kbd>U</Kbd></Button>
  </div>

  {#if res.error && !res.data}
    <ErrorState message="Couldn't load banks. {res.error}" onretry={() => res.load()} />
  {:else if res.data && banks.length === 0}
    <div class="u-card">
      <EmptyState message="No banks yet. Drop in a CSV or JSON file and it becomes a track.">
        {#snippet action()}<Button variant="primary" onclick={openUpload}>Upload bank</Button>{/snippet}
      </EmptyState>
    </div>
  {:else}
    <div class="u-card overflow-x-auto">
      <Table caption="Question banks" {columns} rows={banks} key={(b) => b.id} bind:sort loading={res.loading && !res.data} onrowclick={(b) => router.go(`/banks/${b.id}`)}>
        {#snippet row(b)}
          <td class="font-medium">{b.name}</td>
          <td class="r num">{int(b.item_count)}</td>
          <td><span class="flex flex-wrap gap-1">{#each b.topics.slice(0, 3) as t (t.topic)}<Badge>{t.topic}</Badge>{/each}{#if b.topics.length > 3}<Badge>+{b.topics.length - 3}</Badge>{/if}</span></td>
          <td class="r num">{b.calibrated_pct}%</td>
          <td>{b.last_ride_at ? relative(b.last_ride_at) : 'Never'}</td>
        {/snippet}
      </Table>
    </div>
  {/if}
</div>

<div class="sr-only" aria-live="polite">{live}</div>

<Drawer open={uploading} title="Upload bank" width={640} onclose={() => (uploading = false)}>
  <div class="flex flex-col gap-4">
    {#if !result}
      <BankDropzone {onfile} busy={checking} busyText={file && file.rows ? `Checking ${int(file.rows)} rows...` : 'Checking your file...'} />
    {/if}
    {#if fileError}<ErrorState message={fileError} />{/if}
    {#if result}
      <div class="flex items-center justify-between gap-2 text-sm"><span class="truncate font-medium">{file?.name}</span></div>
      <ImportPreview v={result} />
      <Input label="Bank name" bind:value={name} error={nameError} maxlength={80} required />
      {#if !result.ok}
        <p class="text-sm text-danger-ink">Fix the {result.error_rows} {result.error_rows === 1 ? 'error' : 'errors'} and upload again. Imports are all or nothing.</p>
      {/if}
    {/if}
  </div>
  {#snippet footer()}
    {#if result}
      <Button onclick={reset}>Choose a different file</Button>
      <Button variant="primary" disabled={!result.ok} loading={importing} onclick={doImport}>Import {int(result.valid_rows)} questions</Button>
    {:else}
      <Button onclick={() => (uploading = false)}>Cancel</Button>
    {/if}
  {/snippet}
</Drawer>
