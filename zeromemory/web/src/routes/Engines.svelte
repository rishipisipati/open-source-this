<script lang="ts">
  // Engines (spec 5.6): mode switch, Ollama and voice-engine status, latency probe.
  import { onMount } from 'svelte';
  import { api, ApiError, reason, unwrap } from '../lib/api/client';
  import type { EngineMode, EngineStatus, LatencyProbe } from '../lib/api/types';
  import { Resource } from '../lib/stores/resource.svelte';
  import { engineChip } from '../lib/stores/engine.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { shortcutOk } from '../lib/keys';
  import { bytes, dateTime, secs } from '../lib/format';
  import Button from '../lib/components/Button.svelte';
  import Badge from '../lib/components/Badge.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Spinner from '../lib/components/Spinner.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';

  const status = new Resource<EngineStatus>(() => unwrap(api.GET('/api/engines')));
  let mode = $state<EngineMode>('sim');
  let switching = $state(false);
  let probing = $state(false);
  let probe = $state<LatencyProbe | null>(null);
  let probeError = $state<string | null>(null);
  const s = $derived(status.data);

  onMount(() => void refresh());

  async function refresh() {
    await status.load();
    if (status.data) {
      mode = status.data.mode;
      engineChip.set(status.data.mode);
    }
  }

  async function setMode(m: EngineMode) {
    if (!s || m === s.mode || switching) return;
    switching = true;
    try {
      const r = await unwrap(api.PUT('/api/engines/mode', { body: { mode: m } }));
      engineChip.set(r.mode);
      toasts.success(r.mode === 'sim' ? 'Sim mode is on for new calls.' : 'Local mode is on for new calls.');
      await refresh();
      mode = r.mode;
    } catch (e) {
      mode = s.mode;
      toasts.error(`Could not switch the mode. ${reason(e)}`);
    } finally {
      switching = false;
    }
  }

  async function runProbe() {
    if (probing) return;
    probing = true;
    probeError = null;
    try {
      probe = await unwrap(api.POST('/api/engines/probe', { body: {} }));
    } catch (e) {
      probe = null;
      if (e instanceof ApiError && e.status === 409) probeError = 'A probe is already running. Wait for it, then run another.';
      else if (e instanceof ApiError && e.status === 503) probeError = 'An engine is not answering, so the probe could not run. Start it, then refresh.';
      else probeError = reason(e);
    } finally {
      probing = false;
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (!shortcutOk(e)) return;
    if (e.key === 'r') {
      e.preventDefault();
      void refresh();
    } else if (e.key === 'p') {
      e.preventDefault();
      void runProbe();
    }
  }

  const stages = $derived(
    probe
      ? [
          { k: 'Listen', ms: probe.listen_ms },
          { k: 'Think', ms: probe.think_ms },
          { k: 'Speak', ms: probe.speak_ms },
        ]
      : [],
  );
  const stageMax = $derived(Math.max(1, ...stages.map((x) => x.ms)));
  const ready = $derived(!!s && s.ollama.reachable && s.voice_engine.reachable && s.voice_engine.stt.ready && s.voice_engine.tts.ready);
</script>

<svelte:window {onkeydown} />

<div class="mx-auto flex w-full max-w-[1100px] flex-col gap-5 px-4 py-6 md:px-6">
  <header class="flex flex-wrap items-end justify-between gap-3">
    <div>
      <h1 class="font-display text-3xl">Engines</h1>
      <p class="mt-1 text-ink-2">What runs your calls, on this machine.</p>
    </div>
    <Button onclick={refresh} loading={status.loading && !!s} aria-keyshortcuts="r">Refresh <Kbd>r</Kbd></Button>
  </header>

  {#if status.error && !s}
    <ErrorState title="Could not check the engines." message="The status did not arrive." retryLabel="Try again" onretry={refresh} />
  {:else if !s}
    <p class="flex items-center gap-2 text-ink-2" aria-busy="true"><Spinner /> Checking engines...</p>
  {:else}
    <section class="u-card flex flex-wrap items-center gap-4 p-5" aria-labelledby="eng-mode">
      <h2 id="eng-mode" class="text-xl">Mode</h2>
      <Segmented
        label="Engine mode"
        bind:value={mode}
        options={[
          { value: 'local', label: 'Local' },
          { value: 'sim', label: 'Sim' },
        ]}
        onchange={(m) => void setMode(m)}
      />
      {#if switching}<Spinner label="Switching mode" />{/if}
      <p class="min-w-[240px] flex-1 text-ink-2">
        {s.mode === 'local'
          ? 'Local: Ollama thinks, the voice engine listens and speaks. Applies to new calls; open calls keep their engines.'
          : 'Sim: scripted replies and a synthetic voice, so everything works with no models. Applies to new calls.'}
      </p>
      {#if s.mode === 'sim'}
        <p class="w-full rounded-md bg-warn-soft px-3 py-2 text-sm text-warn-ink" data-testid="sim-banner">Sim mode. Replies are scripted and no models are used.</p>
      {:else if ready}
        <Badge tone="ok" dot>Ready</Badge>
      {/if}
    </section>

    <div class="grid gap-4 md:grid-cols-3">
      <section class="u-card flex flex-col gap-3 p-5" aria-labelledby="eng-ollama">
        <div class="flex items-center justify-between gap-2">
          <h2 id="eng-ollama" class="text-xl">Ollama</h2>
          {#if s.ollama.reachable}<Badge tone="ok" dot>Reachable</Badge>{:else}<Badge tone={s.mode === 'sim' ? 'neutral' : 'danger'} dot>Not answering</Badge>{/if}
        </div>
        <p class="num text-xs text-ink-3">{s.ollama.url}{s.ollama.version ? ` · v${s.ollama.version}` : ''}</p>
        {#if !s.ollama.reachable && s.mode === 'sim'}
          <p class="text-ink-2">Ollama is not answering at {s.ollama.url}. Not needed in sim mode.</p>
        {:else if !s.ollama.reachable}
          <ErrorState compact message={`Ollama is not answering at ${s.ollama.url}. Start it, then refresh.`} />
        {:else if s.ollama.models.length === 0}
          <EmptyState compact title="No models found" message="Pull one with ollama pull llama3.1, then refresh." />
        {:else}
          <ul class="flex flex-col gap-1.5" aria-label="Models">
            {#each s.ollama.models as m (m.name)}
              <li class="flex items-center justify-between gap-3 rounded-sm bg-surface-2 px-3 py-1.5 text-xs">
                <span class="num">{m.name}</span><span class="num text-ink-2">{bytes(m.size_bytes)}</span>
              </li>
            {/each}
          </ul>
        {/if}
        <p class="mt-auto text-xs text-ink-3">
          {s.wipe_unloads_model ? 'Each wipe unloads the model so its cache is freed.' : 'The model stays loaded between calls (setting).'}
        </p>
      </section>

      <section class="u-card flex flex-col gap-3 p-5" aria-labelledby="eng-voice">
        <div class="flex items-center justify-between gap-2">
          <h2 id="eng-voice" class="text-xl">Voice engine</h2>
          {#if s.voice_engine.reachable}<Badge tone="ok" dot>Reachable</Badge>{:else}<Badge tone={s.mode === 'sim' ? 'neutral' : 'danger'} dot>Not answering</Badge>{/if}
        </div>
        <p class="num text-xs text-ink-3">{s.voice_engine.url}</p>
        {#if !s.voice_engine.reachable && s.mode === 'sim'}
          <p class="text-ink-2">The voice engine is not answering. Not needed in sim mode.</p>
        {:else if !s.voice_engine.reachable}
          <ErrorState compact message="The voice engine is not answering. Start it, then refresh." />
        {:else}
          <dl class="grid grid-cols-[auto_1fr_auto] items-center gap-x-3 gap-y-2 text-xs">
            {#each [['Listening (STT)', s.voice_engine.stt], ['Speaking (TTS)', s.voice_engine.tts]] as const as [k, c] (k)}
              <dt class="text-ink-2">{k}</dt>
              <dd class="num truncate">{c.model ?? 'n/a'}{c.device ? ` · ${c.device}` : ''}</dd>
              <dd>{#if c.ready}<Badge tone="ok">Ready</Badge>{:else}<Badge tone="warn">Loading</Badge>{/if}</dd>
            {/each}
          </dl>
        {/if}
        {#if s?.voice_engine.tts.watermark}
          <p class="mt-auto text-xs text-ink-3">Speech is watermarked. The watermark stays on and cannot be turned off.</p>
        {/if}
      </section>

      <section class="u-card flex flex-col gap-3 p-5" aria-labelledby="eng-probe">
        <h2 id="eng-probe" class="text-xl">Latency probe</h2>
        <p class="text-xs text-ink-2">One synthetic turn through every stage. Nothing is said by you, and nothing is kept.</p>
        <Button variant="primary" class="self-start" loading={probing} onclick={runProbe} aria-keyshortcuts="p">Run a test <Kbd>p</Kbd></Button>
        <div role="status" class="flex flex-col gap-2" data-testid="probe-result">
          {#if probeError}
            <p class="text-sm text-danger-ink">{probeError}</p>
          {:else if probe}
            <p class="font-display text-lg">First audio in <span class="num">{secs(probe.first_audio_ms)}</span></p>
            {#each stages as st (st.k)}
              <div class="grid grid-cols-[56px_1fr_64px] items-center gap-2 text-xs">
                <span class="text-ink-2">{st.k}</span>
                <span class="u-bar"><i style="width: {(100 * st.ms) / stageMax}%"></i></span>
                <span class="num text-right">{secs(st.ms)}</span>
              </div>
            {/each}
            <p class="text-xs text-ink-3"><span class="num">{probe.model}</span> · {dateTime(probe.measured_at)} UTC</p>
          {/if}
        </div>
      </section>
    </div>
    <p class="text-xs text-ink-3">Checked {dateTime(s.checked_at)} UTC.</p>
  {/if}
</div>
