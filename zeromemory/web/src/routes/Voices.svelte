<script lang="ts">
  // Voices (spec 5.4): built-in presets + cloned voices, drag-and-drop upload, preview, rename, delete.
  import { onDestroy, onMount, tick } from 'svelte';
  import { api, ApiError, reason, unwrap } from '../lib/api/client';
  import type { Problem, Voice } from '../lib/api/types';
  import { Resource } from '../lib/stores/resource.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { shortcutOk } from '../lib/keys';
  import { preview } from '../lib/preview.svelte';
  import { decimal } from '../lib/format';
  import Table from '../lib/components/Table.svelte';
  import type { Column, Sort } from '../lib/components/table';
  import Button from '../lib/components/Button.svelte';
  import Badge from '../lib/components/Badge.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import ConfirmDialog from '../lib/components/ConfirmDialog.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';

  const API_BASE = (import.meta.env.VITE_API_BASE ?? '').replace(/\/$/, '');
  const MAX_BYTES = 10 * 1024 * 1024;
  const EXT = ['wav', 'mp3', 'm4a', 'ogg', 'webm'];
  const ACCEPT = '.wav,.mp3,.m4a,.ogg,.webm,audio/wav,audio/mpeg,audio/mp4,audio/ogg,audio/webm';
  const NOT_AUDIO = 'That file is not audio we can read. Use wav, mp3, m4a, ogg or webm.';

  const voices = new Resource(async () => (await unwrap(api.GET('/api/voices'))).items);
  const columns: Column<Voice>[] = [
    { key: 'name', label: 'Name' },
    { key: 'kind', label: 'Kind' },
    { key: 'settings', label: 'Settings' },
    { key: 'actions', label: 'Actions', align: 'right' },
  ];
  let sort = $state<Sort>(null);

  type Zone = 'idle' | 'dragover' | 'uploading' | 'rejected' | 'success';
  let zone = $state<Zone>('idle');
  let rejection = $state('');
  let progress = $state(0);
  let fileInput: HTMLInputElement | null = $state(null);
  let xhr: XMLHttpRequest | null = null;
  let successTimer: ReturnType<typeof setTimeout> | undefined;
  let dragDepth = 0;

  let renaming = $state<number | null>(null);
  let renameValue = $state('');
  let renameError = $state<string | null>(null);
  let renameInput: HTMLInputElement | null = $state(null);
  let confirmDelete = $state<Voice | null>(null);
  let deleting = $state(false);
  let focusedId = $state<number | null>(null);

  // Presets first (as the API orders them), then clones.
  const list = $derived((voices.data ?? []) as Voice[]);
  const fallbackName = $derived(list.find((v) => v.is_fallback)?.name ?? 'Warm');
  const playingName = $derived(list.find((v) => v.id === preview.playing)?.name);

  onMount(() => void voices.load());
  onDestroy(() => {
    xhr?.abort();
    clearTimeout(successTimer);
    preview.dispose();
  });

  /** Voice cloning is turned off in this version (the default voice engine, Pocket TTS, runs its
   *  catalog voices only). Flip to true together with ZEROMEMORY_VOICE_CLONING=true on the API. */
  const CLONING_ENABLED = false;

  function pickFile() {
    if (!CLONING_ENABLED || zone === 'uploading') return;
    fileInput?.click();
  }

  function reject(msg: string) {
    zone = 'rejected';
    rejection = msg;
  }

  async function clipSeconds(f: File): Promise<number | null> {
    const ctx = new OfflineAudioContext(1, 1, 16000);
    try {
      const audio = await ctx.decodeAudioData(await f.arrayBuffer());
      return audio.duration;
    } catch {
      return null; // undecodable here: the server sniffs and decides
    }
  }

  async function accept(f: File | undefined) {
    if (!f) return;
    const ext = f.name.split('.').pop()?.toLowerCase() ?? '';
    if (!EXT.includes(ext) && !f.type.startsWith('audio/')) return reject(NOT_AUDIO);
    if (f.size > MAX_BYTES) return reject(`That file is ${Math.max(11, Math.round(f.size / (1024 * 1024)))} MB. The limit is 10 MB.`);
    zone = 'uploading';
    progress = 0;
    const secs = await clipSeconds(f);
    if (zone !== 'uploading') return;
    if (secs != null && (secs < 5 || secs > 60)) return reject(`That clip is ${Math.round(secs)} s. Use 5 to 60 seconds.`);
    upload(f);
  }

  function upload(f: File) {
    const body = new FormData();
    body.append('file', f);
    const req = new XMLHttpRequest();
    xhr = req;
    req.open('POST', `${API_BASE}/api/voices`);
    req.withCredentials = true;
    req.responseType = 'json';
    req.upload.onprogress = (e) => {
      if (e.lengthComputable) progress = e.loaded / e.total;
    };
    req.onload = () => {
      xhr = null;
      if (req.status === 201) {
        const v = req.response as Voice;
        voices.set([...list.filter((x) => x.id !== v.id), v]);
        zone = 'success';
        clearTimeout(successTimer);
        successTimer = setTimeout(() => {
          if (zone === 'success') zone = 'idle';
        }, 2000);
        toasts.success('Voice added. Name it below.');
        void startRename(v);
        return;
      }
      const p = (req.response ?? null) as Problem | null;
      if (req.status === 415) reject(p?.detail || NOT_AUDIO);
      else if (req.status === 413) reject(p?.detail || 'That file is over 10 MB. The limit is 10 MB.');
      else if (req.status === 422) reject(p?.errors?.file?.[0] || p?.detail || 'That clip is outside 5 to 60 seconds.');
      else if (req.status === 503) reject('The voice engine is not answering. Start it, then try again.');
      else if (req.status === 401) reject('Your session ended. Sign in again, then upload.');
      else reject(p?.detail || `The upload failed (${req.status}). Try again.`);
    };
    req.onerror = () => {
      xhr = null;
      reject("Can't reach the server. Check your connection and retry.");
    };
    req.onabort = () => {
      xhr = null;
    };
    req.send(body);
  }

  function cancelUpload() {
    xhr?.abort();
    xhr = null;
    zone = 'idle';
  }

  function ondragenter(e: DragEvent) {
    e.preventDefault();
    if (zone === 'uploading') return;
    dragDepth++;
    zone = 'dragover';
  }
  function ondragleave(e: DragEvent) {
    e.preventDefault();
    if (zone !== 'dragover') return;
    dragDepth = Math.max(0, dragDepth - 1);
    if (dragDepth === 0) zone = 'idle';
  }
  function ondrop(e: DragEvent) {
    e.preventDefault();
    dragDepth = 0;
    if (zone === 'uploading') return;
    zone = 'idle';
    void accept(e.dataTransfer?.files?.[0]);
  }

  async function startRename(v: Voice) {
    if (v.kind !== 'cloned') return;
    renaming = v.id;
    renameValue = v.name;
    renameError = null;
    await tick();
    renameInput?.focus();
    renameInput?.select();
  }
  async function saveRename(v: Voice) {
    const name = renameValue.trim();
    if (!name) {
      renameError = 'Give this voice a name.';
      return;
    }
    if (name === v.name) {
      renaming = null;
      return;
    }
    try {
      const nv = await unwrap(api.PATCH('/api/voices/{id}', { params: { path: { id: v.id } }, body: { name } }));
      voices.set(list.map((x) => (x.id === v.id ? nv : x)));
      renaming = null;
      toasts.success('Voice renamed.');
    } catch (e) {
      renameError = e instanceof ApiError ? (e.fieldErrors('name')[0] ?? e.message) : reason(e);
    }
  }

  async function remove() {
    const v = confirmDelete;
    if (!v) return;
    deleting = true;
    try {
      await unwrap(api.DELETE('/api/voices/{id}', { params: { path: { id: v.id } } }));
      voices.set(list.filter((x) => x.id !== v.id));
      if (preview.playing === v.id) preview.stop();
      toasts.success('Voice removed.');
    } catch (e) {
      toasts.error(`Could not remove the voice. ${reason(e)}`);
    } finally {
      deleting = false;
      confirmDelete = null;
    }
  }

  function play(v: Voice) {
    preview.toggle(v.id).catch((e) => toasts.error(e instanceof ApiError && e.status === 503 ? 'The voice engine is not answering. Start it, then try again.' : reason(e)));
  }

  function settings(v: Voice): string {
    const base = `exaggeration ${decimal(v.params.exaggeration, 2)} · cfg ${decimal(v.params.cfg_weight, 2)}`;
    return v.clip_duration_ms ? `${base} · from a ${Math.round(v.clip_duration_ms / 1000)} s clip` : base;
  }

  function focused(): Voice | undefined {
    const tr = (document.activeElement as HTMLElement | null)?.closest('tr[data-row]');
    const id = Number(tr?.querySelector<HTMLElement>('[data-id]')?.dataset.id);
    return list.find((v) => v.id === id);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'F2' || e.key === 'Delete') {
      const v = focused();
      if (!v || v.kind !== 'cloned' || renaming != null) return;
      e.preventDefault();
      if (e.key === 'F2') void startRename(v);
      else confirmDelete = v;
      return;
    }
    if (!shortcutOk(e)) return;
    if (e.key === 'u') {
      e.preventDefault();
      pickFile();
    }
  }

  const zoneClass = $derived(
    {
      idle: 'border-dashed border-line-strong bg-surface',
      dragover: 'border-solid border-accent bg-accent-soft',
      uploading: 'border-solid border-line-strong bg-surface',
      rejected: 'border-solid border-danger bg-danger-soft',
      success: 'border-solid border-ok bg-ok-soft',
    }[zone],
  );
</script>

<svelte:window {onkeydown} />

<div class="mx-auto flex w-full max-w-[1100px] flex-col gap-5 px-4 py-6 md:px-6">
  <header>
    <h1 class="font-display text-3xl">Voices</h1>
    <p class="mt-1 text-ink-2">{CLONING_ENABLED ? 'Built-in presets and voices cloned from your own clips.' : 'Built-in voices. Each persona speaks in one of them.'}</p>
  </header>

  {#if !CLONING_ENABLED}
    <p class="u-card flex items-start gap-2 p-4 text-sm text-ink-2" data-testid="cloning-off">
      <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true" class="mt-1 shrink-0 text-ink-3">
        <circle cx="8" cy="8" r="7" fill="none" stroke="currentColor" stroke-width="1.4" /><path d="M8 7v4.5M8 4.6v.4" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
      </svg>
      Voice cloning is turned off in this version. Voices cloned earlier still appear below; a persona using one speaks in the default voice.
    </p>
  {:else}
  <section aria-label="Add a voice" class="flex flex-col gap-2">
    <input bind:this={fileInput} type="file" accept={ACCEPT} class="sr-only" tabindex="-1" aria-hidden="true" onchange={(e) => {
      const el = e.currentTarget as HTMLInputElement;
      void accept(el.files?.[0]);
      el.value = '';
    }} />
    {#if zone === 'uploading'}
      <div class="flex min-h-[140px] flex-col items-center justify-center gap-3 rounded-lg border-2 px-4 {zoneClass}" data-zone="uploading" aria-busy="true">
        <p class="text-sm text-ink" role="status">Reading the clip...</p>
        <div class="u-bar w-full max-w-sm" role="progressbar" aria-label="Upload progress" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(progress * 100)}>
          <i style="width: {Math.round(progress * 100)}%"></i>
        </div>
        <Button size="sm" variant="ghost" onclick={cancelUpload}>Cancel</Button>
      </div>
    {:else}
      <div
        role="button"
        tabindex="0"
        aria-keyshortcuts="u"
        aria-describedby="zone-hint zone-note-wm zone-note-clip"
        data-zone={zone}
        class="flex min-h-[140px] cursor-pointer flex-col items-center justify-center gap-2 rounded-lg border-2 px-4 text-center transition-colors {zoneClass}"
        onclick={pickFile}
        onkeydown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault();
            pickFile();
          }
        }}
        {ondragenter}
        ondragover={(e) => e.preventDefault()}
        {ondragleave}
        {ondrop}
      >
        {#if zone === 'dragover'}
          <p class="font-display text-lg text-accent-ink">Release to add this voice</p>
        {:else if zone === 'rejected'}
          <p class="text-sm font-medium text-danger-ink" role="alert" data-testid="zone-error">{rejection}</p>
          <span class="u-btn u-btn-secondary h-8 px-3">Choose another file</span>
        {:else if zone === 'success'}
          <p class="text-sm font-medium text-ok-ink" role="status">Voice added. Name it below.</p>
        {:else}
          <p class="font-display text-lg text-ink">Drop a clip here, or choose a file</p>
          <p id="zone-hint" class="text-xs text-ink-2">wav, mp3, m4a, ogg or webm, 5 to 60 seconds, up to 10 MB.</p>
          <span class="u-btn u-btn-secondary mt-1 h-8 px-3">Choose file <Kbd>u</Kbd></span>
        {/if}
      </div>
    {/if}
    <p id="zone-note-wm" class="flex items-start gap-2 text-xs text-ink-2">
      <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true" class="mt-0.5 shrink-0 text-ink-3">
        <circle cx="8" cy="8" r="7" fill="none" stroke="currentColor" stroke-width="1.4" /><path d="M8 7v4.5M8 4.6v.4" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
      </svg>
      Cloned speech carries an inaudible watermark. It stays on and cannot be turned off.
    </p>
    <p id="zone-note-clip" class="pl-[22px] text-xs text-ink-2">The clip is not kept. Only a conditioning blob is stored, and it cannot be played back.</p>
  </section>
  {/if}

  {#if voices.error && !voices.data}
    <ErrorState title="Could not load voices." message="The list did not arrive." retryLabel="Try again" onretry={() => voices.load()} />
  {:else}
    <div class="u-card overflow-x-auto">
      <Table caption="Voices" {columns} rows={list} key={(v) => v.id} bind:sort loading={voices.loading && !voices.data} onrowclick={play} selected={focusedId}>
        {#snippet row(v)}
          <td class="py-2" data-id={v.id}>
            {#if renaming === v.id}
              <form
                class="flex items-center gap-2"
                onsubmit={(e) => {
                  e.preventDefault();
                  void saveRename(v);
                }}
              >
                <label for="rename-{v.id}" class="sr-only">New name for {v.name}</label>
                <input
                  id="rename-{v.id}"
                  bind:this={renameInput}
                  bind:value={renameValue}
                  class="u-input w-56 {renameError ? 'u-invalid' : ''}"
                  maxlength={60}
                  aria-invalid={renameError ? 'true' : undefined}
                  aria-describedby={renameError ? `rename-err-${v.id}` : undefined}
                  onclick={(e) => e.stopPropagation()}
                  onkeydown={(e) => {
                    e.stopPropagation();
                    if (e.key === 'Escape') renaming = null;
                  }}
                />
                <Button size="sm" type="submit" onclick={(e) => e.stopPropagation()}>Save</Button>
                {#if renameError}<span id="rename-err-{v.id}" class="text-xs text-danger-ink">{renameError}</span>{/if}
              </form>
            {:else}
              <span class="font-display text-base">{v.name}</span>
            {/if}
          </td>
          <td>
            {#if v.kind === 'builtin'}<Badge tone="accent">Built-in</Badge>{:else}<Badge>Cloned</Badge>{/if}
          </td>
          <td class="num text-xs text-ink-2">{settings(v)}</td>
          <td class="r whitespace-nowrap">
            <Button
              size="sm"
              variant="ghost"
              tabindex={-1}
              aria-pressed={preview.playing === v.id}
              loading={preview.loading && preview.playing === v.id}
              onclick={(e) => {
                e.stopPropagation();
                play(v);
              }}>{preview.playing === v.id ? 'Stop' : 'Preview'}</Button
            >
            {#if v.kind === 'cloned'}
              <Button
                size="sm"
                variant="ghost"
                tabindex={-1}
                onclick={(e) => {
                  e.stopPropagation();
                  void startRename(v);
                }}>Rename</Button
              >
              <Button
                size="sm"
                variant="ghost"
                tabindex={-1}
                class="text-danger-ink"
                onclick={(e) => {
                  e.stopPropagation();
                  focusedId = v.id;
                  confirmDelete = v;
                }}>Delete</Button
              >
            {/if}
          </td>
        {/snippet}
      </Table>
    </div>
    <p class="text-xs text-ink-3">
      <Kbd>Enter</Kbd> previews "I will not remember this." in the focused voice, <Kbd>F2</Kbd> renames a clone, <Kbd>Delete</Kbd> removes it.
    </p>
  {/if}
  <p class="sr-only" role="status">{playingName && !preview.loading ? `Playing preview of ${playingName}` : ''}</p>
</div>

<ConfirmDialog
  open={confirmDelete != null}
  title={`Delete ${confirmDelete?.name ?? 'this voice'}?`}
  message={`Personas using it fall back to ${fallbackName}.`}
  cancelLabel="Keep"
  confirmLabel="Delete"
  danger
  busy={deleting}
  onconfirm={remove}
  oncancel={() => (confirmDelete = null)}
/>
