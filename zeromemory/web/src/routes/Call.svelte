<script lang="ts">
  // Call (signature screen, spec 5.2): pick a vessel, talk, hang up, be forgotten.
  import { onDestroy, onMount, tick } from 'svelte';
  import { api, unwrap } from '../lib/api/client';
  import type { Persona } from '../lib/api/types';
  import { Resource } from '../lib/stores/resource.svelte';
  import { router, link } from '../lib/router.svelte';
  import { shortcutOk, onControl } from '../lib/keys';
  import { CallSession, type CallError } from '../lib/call/session.svelte';
  import { spokenLength } from '../lib/call/protocol';
  import Absolution from '../lib/call/Absolution.svelte';
  import Vessel, { vesselText } from '../lib/components/Vessel.svelte';
  import Button from '../lib/components/Button.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import { bytes, clock, int, secs } from '../lib/format';

  const personas = new Resource(async () => (await unwrap(api.GET('/api/personas'))).items as Persona[]);
  const call = new CallSession();

  let selectedId = $state<number | null>(null);
  let now = $state(Date.now());
  let sayText = $state('');
  let sayNote = $state('');
  let absolution: { skip: () => void } | null = $state(null);
  let captionsEl: HTMLDivElement | null = $state(null);
  let hangupEl: HTMLButtonElement | null = $state(null);
  let cancelEl: HTMLButtonElement | null = $state(null);
  let callEl: HTMLButtonElement | null = $state(null);
  let radios: HTMLButtonElement[] = $state([]);
  let hasCalled = $state(false);

  const list = $derived(personas.data ?? []);
  const selected = $derived(list.find((p) => p.id === selectedId) ?? list[0] ?? null);
  const inCall = $derived(call.phase === 'connecting' || call.phase === 'active' || call.phase === 'ending');
  // During a call (and its Absolution moment) the heading names the vessel being called; otherwise
  // it follows the selection, so picking another vessel after a call takes effect at once.
  const name = $derived(
    (inCall ? call.persona?.name : call.phase === 'absolution' ? call.ending?.personaName : selected?.name) ??
      selected?.name ??
      'The vessel',
  );
  const statusText = $derived(call.talking ? 'Talking.' : vesselText(call.vessel, name));
  const elapsed = $derived(call.startedAt ? now - call.startedAt : 0);
  const heldBytes = $derived(call.resident ? call.resident.audio_bytes + call.resident.context_bytes : null);
  const ctxPct = $derived(
    call.resident && call.resident.context_cap_tokens > 0 ? Math.min(100, (100 * call.resident.context_tokens) / call.resident.context_cap_tokens) : 0,
  );

  onMount(() => {
    void personas.load().then(() => {
      const q = router.query;
      const want = Number(q.get('persona'));
      if (want && list.some((p) => p.id === want)) selectedId = want;
      else if (list[0]) selectedId = list[0].id;
      if (q.get('call') === '1' && selected) {
        router.setQuery({ call: null });
        void startCall();
      }
    });
    const t = setInterval(() => (now = Date.now()), 1000);
    const bye = () => call.destroy();
    window.addEventListener('pagehide', bye);
    return () => {
      clearInterval(t);
      window.removeEventListener('pagehide', bye);
    };
  });
  // Route change: hang up and release the mic, audio context and socket.
  onDestroy(() => call.destroy());

  // Focus follows the call: Cancel while connecting, Hang up once open, Call again after the receipt.
  $effect(() => {
    const p = call.phase;
    void tick().then(() => {
      if (p === 'connecting') cancelEl?.focus();
      else if (p === 'active') hangupEl?.focus();
    });
  });

  // Keep the newest caption in view.
  $effect(() => {
    void call.captions.length;
    void call.captions.at(-1)?.text;
    void tick().then(() => captionsEl?.scrollTo({ top: captionsEl.scrollHeight }));
  });

  function pick(id: number) {
    if (inCall) return;
    selectedId = id;
    router.setQuery({ persona: String(id) });
  }

  async function startCall() {
    if (!selected || inCall) return;
    if (call.phase === 'absolution') call.dismissEnding();
    hasCalled = true;
    sayText = '';
    sayNote = '';
    await call.start(selected);
  }

  function afterReceipt() {
    call.dismissEnding();
    void tick().then(() => callEl?.focus());
  }

  function submitSay(e: SubmitEvent) {
    e.preventDefault();
    if (!sayText.trim()) return;
    if (call.say(sayText)) {
      sayText = '';
      sayNote = '';
    } else {
      sayNote = 'One message a second. Wait a moment and send again.';
    }
  }

  function onRadioKey(e: KeyboardEvent, i: number) {
    const n = list.length;
    let j = -1;
    if (e.key === 'ArrowDown' || e.key === 'ArrowRight') j = (i + 1) % n;
    else if (e.key === 'ArrowUp' || e.key === 'ArrowLeft') j = (i - 1 + n) % n;
    else if (e.key === 'Home') j = 0;
    else if (e.key === 'End') j = n - 1;
    if (j < 0) return;
    e.preventDefault();
    const p = list[j];
    if (p) pick(p.id);
    radios[j]?.focus();
  }

  function onkeydown(e: KeyboardEvent) {
    if (call.phase === 'absolution' && call.ending && !['Shift', 'Control', 'Alt', 'Meta', 'Tab'].includes(e.key)) {
      if (e.key === 'Escape' || !onControl(e)) absolution?.skip();
      if (e.key === 'Escape') return;
    }
    if (e.key === 'Escape') {
      if (document.querySelector('[aria-modal="true"]')) return;
      if (inCall) {
        e.preventDefault();
        call.hangup();
      }
      return;
    }
    if (e.key === ' ' || e.code === 'Space') {
      if (call.phase !== 'active' || e.repeat || onControl(e) || !shortcutOk(e)) return;
      e.preventDefault();
      call.pttBegin();
      return;
    }
    if (!shortcutOk(e)) return;
    if (e.key === 'Enter' && !inCall && !onControl(e)) {
      e.preventDefault();
      void startCall();
    } else if (e.key === 'm' || e.key === 'M') {
      if (call.phase === 'active') {
        e.preventDefault();
        call.toggleMute();
      }
    } else if (e.key === 'c' || e.key === 'C') {
      e.preventDefault();
      captionsEl?.focus();
    } else if (/^[1-9]$/.test(e.key) && !inCall) {
      const p = list[Number(e.key) - 1];
      if (p) {
        e.preventDefault();
        pick(p.id);
      }
    }
  }
  function onkeyup(e: KeyboardEvent) {
    if ((e.key === ' ' || e.code === 'Space') && call.talking) {
      e.preventDefault();
      call.pttEnd();
    }
  }

  const ERRORS: Record<CallError['kind'], { title: string; message: string }> = {
    'mic-denied': { title: 'Microphone blocked.', message: 'Allow the microphone for this site in your browser settings, then call again.' },
    'mic-missing': { title: 'No microphone found.', message: 'Connect a microphone, then call again.' },
    unreachable: { title: 'Could not reach the server.', message: 'Check that the Church is running, then call again.' },
    engine: { title: 'The voice engine is not answering.', message: 'Open Engines to see what is down.' },
    'call-active': { title: 'A call is already open in another tab.', message: 'Close it, or hang up there, then call again.' },
    'at-capacity': { title: 'The Church is full.', message: 'The server is at its call limit. Try again in a minute.' },
    gone: { title: 'That vessel is gone.', message: 'It was deleted. Pick another vessel, then call again.' },
  };
</script>

<svelte:window {onkeydown} {onkeyup} />

{#snippet facts()}
  <dl class="grid grid-cols-[1fr_auto] gap-x-3 gap-y-2.5 text-[13px]">
    <dt class="text-ink-2">Voice</dt>
    <dd class="text-right">{selected?.voice_name ?? 'n/a'}</dd>
    <dt class="text-ink-2">Model</dt>
    <dd class="num text-right">{selected?.model ?? 'n/a'}</dd>
    <dt class="text-ink-2">Turns</dt>
    <dd class="num text-right" data-testid="fact-turns">{call.resident ? int(call.resident.turns) : '0'}</dd>
    <dt class="text-ink-2">Held in server RAM</dt>
    <dd class="num text-right">{heldBytes == null ? 'nothing' : bytes(heldBytes)}</dd>
    <dt class="text-ink-2">Context</dt>
    <dd class="num text-right">{call.resident ? `${int(call.resident.context_tokens)} / ${int(call.resident.context_cap_tokens)} tok` : 'empty'}</dd>
  </dl>
  <div class="u-bar mt-3" role="img" aria-label="Context {Math.round(ctxPct)} percent used"><i style="width: {ctxPct}%"></i></div>
  <hr class="my-4 border-line" />
  <div class="flex flex-col gap-3 rounded-lg border border-line bg-surface-2 p-3.5">
    <h2 class="u-eyebrow font-sans">When you hang up</h2>
    <p class="text-[12.5px] leading-relaxed text-ink-2">
      Audio buffers and the context window are zeroed. The model's cache is unloaded. You will see a receipt, then it is gone too.
    </p>
  </div>
{/snippet}

<div class="grid min-h-0 flex-1 lg:grid-cols-[288px_minmax(0,1fr)_296px]">
  <!-- Left: vessels -->
  <aside class="hidden flex-col gap-3 border-r border-line bg-bg px-5 py-6 lg:flex" aria-label="Vessels">
    <h2 id="vessels-h" class="u-eyebrow font-sans">Vessels</h2>
    {#if personas.loading && !personas.data}
      <div class="flex flex-col gap-2.5" aria-busy="true">
        {#each [0, 1, 2, 3] as i (i)}<div class="u-card h-[62px] p-3"><Skeleton width="60%" /></div>{/each}
      </div>
    {:else if list.length}
      <div role="radiogroup" aria-labelledby="vessels-h" aria-disabled={inCall ? 'true' : undefined} class="flex flex-col gap-2.5">
        {#each list as p, i (p.id)}
          {@const on = selected?.id === p.id}
          <button
            bind:this={radios[i]}
            type="button"
            role="radio"
            aria-checked={on}
            aria-disabled={inCall && !on ? 'true' : undefined}
            tabindex={on ? 0 : -1}
            class="grid grid-cols-[36px_1fr] items-center gap-3 rounded-lg border p-3 text-left transition-colors {on
              ? 'border-accent bg-accent-soft shadow-[inset_0_0_0_1px_var(--u-accent)]'
              : 'border-line bg-surface hover:bg-surface-2'}"
            onclick={() => pick(p.id)}
            onkeydown={(e) => onRadioKey(e, i)}
          >
            <span class="u-orb h-9 w-9 {on ? '' : 'u-orb-dim'}" aria-hidden="true"></span>
            <span class="min-w-0">
              <span class="block truncate font-display text-base leading-tight text-ink">{p.name}</span>
              <span class="block truncate text-[12.5px] text-ink-2">{p.tagline || 'No tagline'}</span>
            </span>
          </button>
        {/each}
      </div>
      <p class="mt-1 text-[12.5px] text-ink-3">
        {inCall ? 'Switching vessels is locked during a call.' : 'Press 1 to 4 to pick a vessel.'}
      </p>
    {/if}
  </aside>

  <!-- Center: the stage -->
  <section
    class="relative flex min-w-0 flex-col items-center px-4 pt-6 pb-4 md:px-10"
    aria-label={inCall ? 'Call in progress' : 'Call'}
  >
    {#if personas.error && !personas.data}
      <h1 class="sr-only">Call</h1>
      <div class="w-full max-w-lg pt-16">
        <ErrorState title="Could not load vessels." message="The list did not arrive. Try again." retryLabel="Try again" onretry={() => personas.load()} />
      </div>
    {:else if personas.data && list.length === 0}
      <h1 class="font-display text-3xl">Call</h1>
      <EmptyState title="No vessels yet" message="Create a persona to have someone to talk to.">
        {#snippet action()}<Button variant="primary" onclick={() => router.go('/personas?new=1')}>Create a vessel</Button>{/snippet}
      </EmptyState>
    {:else}
      <div class="flex h-7 items-center gap-2.5">
        {#if call.phase === 'active' || call.phase === 'ending'}
          <span class="u-chip num"><i class="h-[7px] w-[7px] rounded-full bg-ok" aria-hidden="true"></i><span class="sr-only">Call time </span>{clock(elapsed)}</span>
          {#if call.latencyMs != null}
            <span
              class="u-chip num {call.latencyMs > 2000 ? 'border-warn text-warn-ink' : ''}"
              title="Time from the end of your speech to the first audio"
              data-testid="latency">Reply {secs(call.latencyMs)}</span
            >
          {/if}
          {#if call.muted}<span class="u-chip border-warn text-warn-ink">Muted</span>{/if}
        {/if}
      </div>
      {#if personas.loading && !personas.data}
        <h1 class="mt-1.5 font-display text-3xl" aria-busy="true"><span class="sr-only">Call</span><Skeleton width="220px" height={32} /></h1>
      {:else}
        <h1 class="mt-1.5 text-center font-display text-3xl">{name}</h1>
      {/if}
      <p role="status" class="mt-1.5 flex min-h-6 items-center gap-2 text-sm {call.vessel === 'idle' ? 'text-ink-2' : 'text-accent-ink'}" data-testid="call-status">
        {#if call.vessel === 'speaking' && !call.talking}
          <span class="sr-only">{statusText}</span><span aria-hidden="true">Speaking</span><span aria-hidden="true" class="text-ink-3">you can interrupt</span>
        {:else}
          {statusText}
        {/if}
      </p>

      <!-- Phone: persona picker as a Select -->
      {#if list.length}
        <div class="mt-3 w-full max-w-xs lg:hidden">
          <label for="persona-select" class="text-xs text-ink-2">Vessel</label>
          <select
            id="persona-select"
            class="u-input u-select mt-1 w-full"
            value={String(selected?.id ?? '')}
            disabled={inCall}
            onchange={(e) => pick(Number((e.currentTarget as HTMLSelectElement).value))}
          >
            {#each list as p (p.id)}<option value={String(p.id)}>{p.name}</option>{/each}
          </select>
        </div>
      {/if}

      <div class="relative mt-1 grid w-[260px] place-items-center lg:w-[380px]" style:opacity={call.muted ? 0.6 : 1}>
        <Vessel state={call.vessel} level={() => call.level()} label={name} />
      </div>

      {#if call.phase === 'absolution' && call.ending}
        <div class="absolute inset-x-0 top-[38%] z-10 flex justify-center px-4">
          <Absolution bind:this={absolution} ending={call.ending} ondone={afterReceipt} />
        </div>
      {/if}

      <!-- Captions: on this page only, cleared at wipe start. Focusable because it scrolls. -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div
        bind:this={captionsEl}
        role="log"
        aria-live="off"
        aria-label="Live captions"
        tabindex="0"
        class="mt-1 flex max-h-[7.5rem] w-full max-w-[640px] flex-col gap-2.5 overflow-y-auto text-center outline-offset-4 lg:max-h-[11rem]"
        data-testid="captions"
      >
        {#each call.captions as c (c.role + c.id)}
          {#if c.role === 'user'}
            <p class="text-sm text-ink-3"><span class="u-eyebrow mr-2">You</span>{c.text}</p>
          {:else}
            {@const p = call.progress[c.id]}
            {@const done = p === Infinity || !!c.interrupted || (c.final && call.vessel !== 'speaking' && p == null)}
            {@const n = spokenLength(c.text, c.sentenceEnds, p ?? null, done)}
            <p class="font-display text-lg leading-[1.45] text-ink lg:text-[21px]" data-testid="agent-caption">
              <span>{c.text.slice(0, n)}</span><span class="text-ink-3">{c.text.slice(n)}</span>
              {#if c.interrupted}<span class="text-ink-3" aria-hidden="true"> ...</span><span class="sr-only"> (interrupted)</span>{/if}
            </p>
          {/if}
        {/each}
      </div>
      <p class="sr-only" role="status">{call.replies > 0 && call.phase === 'active' ? `New reply ${call.replies}` : ''}</p>

      {#if call.error && !inCall && call.phase !== 'absolution'}
        {@const err = ERRORS[call.error.kind]}
        <div class="mt-4 w-full max-w-lg">
          <ErrorState title={err.title} message={err.message} retryLabel="Try again" onretry={() => { call.clearError(); void startCall(); }}>
            {#snippet extra()}
              {#if call.error?.kind === 'engine'}<a href="/engines" onclick={link} class="text-accent-ink underline underline-offset-2">Open Engines</a>{/if}
            {/snippet}
          </ErrorState>
        </div>
      {/if}

      {#if call.phase === 'active'}
        <form class="mt-4 flex w-full max-w-[480px] items-end gap-2" onsubmit={submitSay} data-testid="say-form">
          <div class="flex min-w-0 flex-1 flex-col gap-1">
            <label for="say-input" class="sr-only">Type to the vessel</label>
            <input
              id="say-input"
              class="u-input w-full"
              placeholder="Type instead of speaking"
              maxlength={call.ready?.limits.say_max_chars ?? 500}
              autocomplete="off"
              bind:value={sayText}
              aria-describedby={sayNote ? 'say-note' : undefined}
            />
          </div>
          <Button type="submit">Say</Button>
        </form>
        {#if sayNote || call.notice}<p id="say-note" class="mt-1 text-xs text-warn-ink" role="status">{sayNote || call.notice}</p>{/if}
      {/if}

      <!-- Controls -->
      <div
        class="mt-auto flex w-full flex-wrap items-center justify-center gap-3 pt-6 max-lg:sticky max-lg:bottom-0 max-lg:z-20 max-lg:-mx-4 max-lg:w-[calc(100%+2rem)] max-lg:border-t max-lg:border-line max-lg:bg-surface max-lg:py-3"
      >
        {#if call.phase === 'idle' || call.phase === 'absolution'}
          <div class="flex flex-col items-center gap-2">
            <Button bind:el={callEl} variant="primary" class="u-callbtn" disabled={!selected} onclick={() => void startCall()}>
              {hasCalled ? 'Call again' : `Call ${selected?.name ?? ''}`}<span class="max-lg:hidden"><Kbd>Enter</Kbd></span>
            </Button>
            {#if !hasCalled}<p class="text-xs text-ink-3">Your browser will ask for the microphone.</p>{/if}
          </div>
        {:else if call.phase === 'connecting'}
          <Button class="u-callbtn" disabled>Calling...</Button>
          <Button bind:el={cancelEl} variant="ghost" class="u-callbtn" onclick={() => call.cancel()}>Cancel <span class="max-lg:hidden"><Kbd>Esc</Kbd></span></Button>
        {:else}
          <Button
            class="u-callbtn u-round max-lg:flex-col max-lg:gap-0.5"
            aria-pressed={call.muted}
            disabled={call.phase !== 'active'}
            onclick={() => call.toggleMute()}
          >
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true">
              <rect x="9" y="3" width="6" height="12" rx="3" /><path d="M5 11a7 7 0 0 0 14 0M12 18v3" />
              {#if call.muted}<path d="M4 4l16 16" />{/if}
            </svg>
            Mute <span class="max-lg:hidden"><Kbd>M</Kbd></span>
          </Button>
          <button
            bind:this={hangupEl}
            type="button"
            class="u-btn u-callbtn border-danger bg-danger-soft text-ink hover:bg-danger hover:text-ink-inverse u-round max-lg:flex-col max-lg:gap-0.5"
            onclick={() => call.hangup()}
            aria-disabled={call.phase !== 'active' ? 'true' : undefined}
          >
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true" class="text-danger">
              <path d="M6 6l12 12M18 6L6 18" />
            </svg>
            Hang up and forget <span class="max-lg:hidden"><Kbd>Esc</Kbd></span>
          </button>
          <button
            type="button"
            class="u-btn u-callbtn border-dashed border-line-strong bg-surface text-ink-2 u-round max-lg:flex-col max-lg:gap-0.5 {call.talking ? 'border-solid border-accent text-ink' : ''}"
            aria-pressed={call.talking}
            aria-disabled={call.phase !== 'active' || call.muted ? 'true' : undefined}
            onpointerdown={(e) => {
              (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
              call.pttBegin();
            }}
            onpointerup={() => call.pttEnd()}
            onpointercancel={() => call.pttEnd()}
            onkeydown={(e) => {
              if ((e.key === ' ' || e.key === 'Enter') && !e.repeat) {
                e.preventDefault();
                call.pttBegin();
              }
            }}
            onkeyup={(e) => {
              if (e.key === ' ' || e.key === 'Enter') {
                e.preventDefault();
                call.pttEnd();
              }
            }}
            onblur={() => call.pttEnd()}
          >
            Hold to talk <span class="max-lg:hidden"><Kbd>Space</Kbd></span>
          </button>
        {/if}
      </div>
      <p class="mt-3 text-center text-xs text-ink-3 max-lg:hidden">Captions exist only on this page and vanish when the call ends.</p>

      <details class="mt-4 w-full max-w-lg rounded-lg border border-line bg-surface p-3 lg:hidden">
        <summary class="cursor-pointer text-sm font-medium">This call</summary>
        <div class="mt-3">{@render facts()}</div>
      </details>
    {/if}
  </section>

  <!-- Right: this call -->
  <aside class="hidden flex-col border-l border-line bg-surface px-5 py-6 lg:flex" aria-labelledby="thiscall-h">
    <h2 id="thiscall-h" class="u-eyebrow mb-3 font-sans">This call</h2>
    {@render facts()}
    <p class="mt-auto pt-6 text-[12.5px] text-ink-3">Nothing from this call is written to disk or to a log.</p>
  </aside>
</div>
