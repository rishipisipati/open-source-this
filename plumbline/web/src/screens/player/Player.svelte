<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import { api, toApiError, unwrap, type Attempt, type DeliveryOverview, type OptionLabel, type Schemas } from '../../lib/api/client';
  import { dateTime } from '../../lib/format';
  import { theme } from '../../lib/theme.svelte';
  import { announce, ui } from '../../lib/ui.svelte';
  import Button from '../../lib/components/Button.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import Logo from '../../lib/components/Logo.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import { clearCache, loadCache, loadOverview, saveCache, saveOverview, type Cached } from './cache';

  type Phase = 'boot' | 'code' | 'instructions' | 'item' | 'review' | 'submitted';
  type Submit = Schemas['SubmitResult'];
  const LABELS: OptionLabel[] = ['A', 'B', 'C', 'D'];

  let phase = $state<Phase>('boot');
  let code = $state('');
  let codeError = $state<string | null>(null);
  let busy = $state(false);
  let overview = $state<DeliveryOverview | null>(null);
  let attempt = $state<Attempt | null>(null);
  let answers = $state<Record<number, Cached>>({});
  let idx = $state(0);
  let skew = 0;
  let now = $state(Date.now());
  let hideTimer = $state(false);
  let unsaved = $state(false);
  let onlyUnanswered = $state(false);
  let confirmOpen = $state(false);
  let submitResult = $state<Submit | null>(null);
  let timerStatus = $state('');
  let stemEl = $state<HTMLElement | null>(null);
  let codeEl = $state<HTMLInputElement | null>(null);
  let forcedLight = $state(theme.mode === 'light');

  const items = $derived(attempt ? [...attempt.items].sort((a, b) => a.position - b.position) : []);
  const item = $derived(items[idx]);
  const cacheKey = $derived(attempt ? `${attempt.exam_name}|${attempt.started_at}` : '');
  const remainingMs = $derived(attempt ? Date.parse(attempt.deadline_at) - (now + skew) : 0);
  const answeredCount = $derived(items.filter((i) => answers[i.position]?.choice).length);
  const flaggedCount = $derived(items.filter((i) => answers[i.position]?.flagged).length);
  const unansweredCount = $derived(items.length - answeredCount);

  // ---------- boot / resume ----------
  onMount(async () => {
    document.title = 'Exam · Plumbline';
    try {
      const r = await api.GET('/api/delivery/attempt');
      if (r.data) return enter(r.data);
      const err = toApiError(r.error, r.response);
      const saved = loadOverview<DeliveryOverview>();
      if (err.code === 'attempt-not-started' && saved) {
        overview = saved;
        phase = 'instructions';
      } else if (err.code === 'attempt-submitted') {
        phase = 'submitted';
      } else phase = 'code';
    } catch {
      phase = 'code';
    }
  });

  let clock: ReturnType<typeof setInterval> | undefined;
  onDestroy(() => {
    clearInterval(clock);
    clearTimeout(retryTimer);
  });

  function enter(a: Attempt) {
    if (a.status === 'submitted') {
      phase = 'submitted';
      clearCache();
      return;
    }
    attempt = a;
    skew = Date.parse(a.server_now) - Date.now();
    const server: Record<number, Cached> = {};
    for (const r of a.responses) server[r.position] = { choice: r.choice, flagged: r.flagged, pending: false };
    const local = loadCache(`${a.exam_name}|${a.started_at}`);
    // Local answers that never reached the server win; everything else comes from the server.
    for (const [p, c] of Object.entries(local)) if (c.pending) server[Number(p)] = c;
    answers = server;
    const firstOpen = [...a.items].sort((x, y) => x.position - y.position).findIndex((i) => !server[i.position]?.choice);
    idx = Math.max(0, firstOpen);
    phase = 'item';
    clearInterval(clock);
    clock = setInterval(() => (now = Date.now()), 250);
    if (Object.values(server).some((c) => c.pending)) void flush();
    void focusStem();
  }

  // ---------- access code ----------
  function formatCode(v: string) {
    const raw = v.toUpperCase().replace(/[^A-Z0-9]/g, '');
    const parts = [raw.slice(0, 3), raw.slice(3, 7), raw.slice(7, 11)].filter(Boolean);
    return parts.join('-');
  }
  async function redeem(e: SubmitEvent) {
    e.preventDefault();
    if (busy) return;
    const c = code.trim().toUpperCase();
    if (!c) {
      codeError = 'Enter the access code from your invitation.';
      return;
    }
    busy = true;
    codeError = null;
    try {
      const r = await api.POST('/api/delivery/session', { body: { access_code: c } });
      if (r.data) {
        overview = r.data;
        saveOverview(r.data);
        if (r.data.attempt_status === 'submitted') phase = 'submitted';
        else if (r.data.attempt_status === 'in_progress') enter(await unwrap(api.GET('/api/delivery/attempt')));
        else phase = 'instructions';
        return;
      }
      const err = toApiError(r.error, r.response);
      codeError =
        err.code === 'sitting-not-open'
          ? 'This sitting is not open. Contact your exam administrator.'
          : err.code === 'attempt-submitted'
            ? 'This exam has already been submitted. Contact your exam administrator if this is wrong.'
            : err.status === 429
              ? 'Too many attempts. Wait 60 seconds and try again.'
              : err.status === 404 || err.status === 400 || err.status === 422
                ? 'That code was not recognised. Check it and try again.'
                : 'The exam server did not respond. Check your connection and try again.';
    } catch {
      codeError = 'The exam server did not respond. Check your connection and try again.';
    } finally {
      busy = false;
    }
    codeEl?.focus();
  }

  async function start() {
    busy = true;
    try {
      enter(await unwrap(api.POST('/api/delivery/attempt/start')));
    } catch (e) {
      const err = toApiError(e);
      announce(err.code === 'sitting-not-open' ? 'This sitting is not open. Contact your exam administrator.' : 'Could not start the exam. Try again.', true);
      codeError = err.code === 'sitting-not-open' ? 'This sitting is not open. Contact your exam administrator.' : 'Could not start the exam. Try again.';
    } finally {
      busy = false;
    }
  }

  // ---------- answers ----------
  let retryTimer: ReturnType<typeof setTimeout> | undefined;
  let backoff = 1000;
  let flushing = false;

  function setAnswer(position: number, patch: Partial<Cached>) {
    const cur = answers[position] ?? { choice: null, flagged: false, pending: false };
    answers[position] = { ...cur, ...patch, pending: true };
    saveCache(cacheKey, answers);
    void flush();
  }
  async function flush() {
    if (flushing) return;
    flushing = true;
    try {
      for (const [p, c] of Object.entries(answers)) {
        if (!c.pending) continue;
        const position = Number(p);
        const sent = { choice: c.choice, flagged: c.flagged };
        try {
          await unwrap(api.PUT('/api/delivery/attempt/responses/{position}', { params: { path: { position } }, body: sent }));
          const now2 = answers[position];
          if (now2 && now2.choice === sent.choice && now2.flagged === sent.flagged) answers[position] = { ...now2, pending: false };
        } catch (e) {
          const err = toApiError(e);
          if (err.code === 'attempt-closed' || err.code === 'attempt-submitted') {
            await finish('timeout');
            return;
          }
          unsaved = true;
          clearTimeout(retryTimer);
          retryTimer = setTimeout(() => void flush(), backoff);
          backoff = Math.min(15000, backoff * 2);
          return;
        }
      }
      unsaved = false;
      backoff = 1000;
      saveCache(cacheKey, answers);
    } finally {
      flushing = false;
    }
  }

  // ---------- navigation ----------
  async function focusStem() {
    await tick();
    stemEl?.focus();
  }
  function go(i: number) {
    if (i < 0 || i >= items.length) return;
    idx = i;
    phase = 'item';
    void focusStem();
  }
  function next() {
    if (idx < items.length - 1) go(idx + 1);
    else openReview();
  }
  function openReview() {
    phase = 'review';
    void tick().then(() => document.getElementById('review-title')?.focus());
  }

  // ---------- timer ----------
  const MARKS = [30, 15, 10, 5, 1];
  let lastMark = Infinity;
  let finishing = false;
  $effect(() => {
    if (!attempt || phase === 'submitted' || phase === 'boot') return;
    const min = remainingMs / 60000;
    for (const m of MARKS) {
      if (min <= m && lastMark > m && min > m - 0.5) {
        timerStatus = m === 1 ? '1 minute remaining' : `${m} minutes remaining`;
        lastMark = m;
        break;
      }
      if (min <= m && lastMark > m) lastMark = m;
    }
    if (remainingMs <= 0 && !finishing) untrack(() => void finish('timeout'));
  });
  const timerText = $derived.by(() => {
    const s = Math.max(0, Math.ceil(remainingMs / 1000));
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const ss = s % 60;
    const p = (n: number) => String(n).padStart(2, '0');
    return h ? `${h}:${p(m)}:${p(ss)}` : `${p(m)}:${p(ss)}`;
  });
  const lowTime = $derived(remainingMs < 5 * 60000);

  async function finish(reason: 'candidate' | 'timeout') {
    if (finishing) return;
    finishing = true;
    busy = true;
    if (reason === 'candidate') await flush();
    try {
      submitResult = await unwrap(api.POST('/api/delivery/attempt/submit'));
    } catch {
      submitResult = null;
      if (reason === 'candidate') {
        finishing = false;
        busy = false;
        announce('Could not submit. Check your connection and try again.', true);
        return;
      }
    }
    clearInterval(clock);
    clearCache();
    confirmOpen = false;
    busy = false;
    phase = 'submitted';
    await tick();
    document.getElementById('submitted-title')?.focus();
  }

  // ---------- keys ----------
  function onKey(e: KeyboardEvent) {
    if (ui.overlays > 0 || e.metaKey || e.ctrlKey || e.altKey) return;
    if (phase !== 'item' && phase !== 'review') return;
    const t = e.target as HTMLElement;
    const inRadio = t instanceof HTMLInputElement && t.type === 'radio';
    const typing = (t instanceof HTMLInputElement && !inRadio && t.type !== 'checkbox') || t instanceof HTMLTextAreaElement;
    if (typing) return;
    const k = e.key.toLowerCase();
    if (phase === 'item' && item) {
      const num = ['1', '2', '3', '4'].indexOf(e.key);
      const letter = inRadio ? -1 : ['a', 'b', 'c', 'd'].indexOf(k);
      const sel = num >= 0 ? num : letter;
      if (sel >= 0 && item.options[sel]) {
        e.preventDefault();
        setAnswer(item.position, { choice: item.options[sel].label });
        document.getElementById(`opt-${item.position}-${item.options[sel].label}`)?.focus();
        return;
      }
      if (inRadio) return; // native arrow behaviour inside the radio group
      if (k === 'n' || e.key === 'ArrowRight') {
        e.preventDefault();
        next();
      } else if (k === 'p' || e.key === 'ArrowLeft') {
        e.preventDefault();
        go(idx - 1);
      } else if (k === 'f') {
        e.preventDefault();
        toggleFlag();
      } else if (k === 'r') {
        e.preventDefault();
        openReview();
      }
    } else if (phase === 'review' && k === 'r') {
      e.preventDefault();
      go(idx);
    }
  }
  function toggleFlag() {
    if (!item) return;
    const f = !(answers[item.position]?.flagged ?? false);
    setAnswer(item.position, { flagged: f });
    announce(f ? 'Flagged for review' : 'Flag removed');
  }

  function useLight(v: boolean) {
    forcedLight = v;
    theme.set(v ? 'light' : 'system');
  }
  const reviewSentence = $derived(
    `You have answered ${answeredCount} of ${items.length}. ${flaggedCount} ${flaggedCount === 1 ? 'is' : 'are'} flagged. ${unansweredCount} ${unansweredCount === 1 ? 'is' : 'are'} unanswered.`,
  );
</script>

<svelte:window onkeydown={onKey} />

<div class="min-h-screen bg-surface text-fg">
  {#if phase === 'item' || phase === 'review'}
    <header class="sticky top-0 z-20 border-b border-border bg-surface">
      <div class="mx-auto flex h-14 max-w-[960px] items-center gap-3 px-4">
        <span class="hidden min-w-0 flex-1 truncate text-sm font-semibold text-fg sm:block">{attempt?.exam_name}</span>
        {#if phase === 'item' && item}
          <span class="num text-sm text-fg" aria-label="Question {item.position} of {attempt?.item_count}">Question {item.position} of {attempt?.item_count}</span>
          <button
            type="button"
            aria-pressed={answers[item.position]?.flagged ?? false}
            class="inline-flex h-10 items-center gap-1.5 rounded-md border-2 px-3 text-sm font-semibold {answers[item.position]?.flagged ? 'border-warning bg-warning-soft text-warning-fg' : 'border-border text-fg hover:border-border-strong'}"
            onclick={toggleFlag}><Icon name="flag" />{answers[item.position]?.flagged ? 'Flagged' : 'Flag'}</button
          >
        {:else}
          <span class="flex-1 sm:hidden"></span>
        {/if}
        <div class="flex items-center gap-1.5">
          {#if !hideTimer}
            <span class="num inline-flex h-10 items-center gap-1.5 rounded-md px-2 text-lg font-semibold {lowTime ? 'text-danger-fg' : 'text-fg'}" aria-hidden="true" data-testid="timer">
              {#if lowTime}<Icon name="clock" />{/if}{timerText}
            </span>
          {/if}
          <button type="button" class="inline-flex h-10 items-center gap-1 rounded-md px-2 text-xs text-fg-muted hover:bg-surface-2 hover:text-fg" aria-pressed={hideTimer} onclick={() => (hideTimer = !hideTimer)}>
            <Icon name={hideTimer ? 'eye' : 'eyeOff'} />{hideTimer ? 'Show timer' : 'Hide timer'}
          </button>
        </div>
        {#if phase === 'item'}
          <Button size="lg" icon="grid" onclick={openReview}>Review</Button>
        {/if}
      </div>
      <div class="sr-only" role="status" aria-live="polite" aria-label="Time remaining">{timerStatus}</div>
    </header>
    {#if unsaved}
      <div class="border-b border-warning bg-warning-soft" role="status">
        <p class="mx-auto flex max-w-[720px] items-center gap-2 px-4 py-2 text-sm font-semibold text-warning-fg"><Icon name="warn" />Your last answer has not been saved. Reconnecting...</p>
      </div>
    {/if}
  {/if}

  <main class="mx-auto w-full max-w-[720px] px-4">
    {#if phase === 'boot'}
      <p class="py-24 text-center text-base text-fg-muted" role="status">Loading...</p>
    {:else if phase === 'code'}
      <div class="flex min-h-screen flex-col justify-center py-12">
        <div class="mb-10"><Logo /></div>
        <h1 class="font-display text-3xl font-semibold">Enter your access code</h1>
        <p class="mt-2 text-lg text-fg-muted">You will find it in the invitation from your exam administrator.</p>
        <form class="mt-8 flex flex-col gap-3" onsubmit={redeem} aria-label="Enter access code" novalidate>
          <label for="code" class="text-sm font-semibold">Access code</label>
          <input
            bind:this={codeEl}
            id="code"
            name="access_code"
            autocomplete="one-time-code"
            spellcheck="false"
            autocapitalize="characters"
            placeholder="PLX-XXXX-XXXX"
            aria-describedby={codeError ? 'code-err code-hint' : 'code-hint'}
            aria-invalid={codeError ? 'true' : undefined}
            class="h-14 rounded-md border-2 bg-surface px-4 font-mono text-2xl tracking-wider text-fg uppercase placeholder:text-fg-subtle focus:border-fg focus:outline-none {codeError
              ? 'border-danger'
              : 'border-border-strong'}"
            value={code}
            oninput={(e) => (code = formatCode((e.currentTarget as HTMLInputElement).value))}
          />
          <p id="code-hint" class="text-sm text-fg-muted">Format: <span class="font-mono">PLX-XXXX-XXXX</span></p>
          {#if codeError}<p id="code-err" role="alert" class="flex items-center gap-2 text-base font-semibold text-danger-fg"><Icon name="alert" />{codeError}</p>{/if}
          <Button type="submit" variant="primary" size="lg" loading={busy} class="mt-2 h-12 w-full text-base">Continue</Button>
        </form>
        <label class="mt-6 flex items-center gap-2 text-sm text-fg-muted">
          <input type="checkbox" checked={forcedLight} onchange={(e) => useLight((e.currentTarget as HTMLInputElement).checked)} class="size-4" />
          Always use the light theme
        </label>
      </div>
    {:else if phase === 'instructions' && overview}
      <div class="flex min-h-screen flex-col justify-center py-12">
        <p class="text-sm font-semibold text-fg-muted">Welcome, {overview.candidate_name}</p>
        <h1 class="mt-1 font-display text-3xl font-semibold">{overview.exam_name}</h1>
        <dl class="mt-8 grid grid-cols-2 gap-4 border-y border-border py-5 text-lg">
          <div><dt class="text-sm text-fg-muted">Questions</dt><dd class="num font-semibold">{overview.item_count}</dd></div>
          <div>
            <dt class="text-sm text-fg-muted">Time allowed</dt>
            <dd class="font-semibold"><span class="num">{overview.allowed_minutes}</span> minutes{overview.accommodation > 1 ? ' (extended)' : ''}</dd>
          </div>
        </dl>
        <h2 class="mt-8 text-lg font-semibold">Before you start</h2>
        <ul class="mt-3 flex list-disc flex-col gap-2 pl-6 text-[18px] leading-[1.7]">
          <li>Each question has one best answer. Choose it with the mouse, or press 1 to 4.</li>
          <li>The timer starts when you select Start exam and keeps running if you close the window.</li>
          <li>Flag questions to come back to them. The review screen shows what is unanswered.</li>
          <li>Your answers save as you go. When time is up, your answers are submitted automatically.</li>
          <li>Start before the sitting closes: {dateTime(overview.closes_at)}.</li>
        </ul>
        {#if codeError}<p role="alert" class="mt-4 text-base font-semibold text-danger-fg">{codeError}</p>{/if}
        <Button variant="primary" size="lg" class="mt-8 h-12 w-full text-base" loading={busy} onclick={start}>Start exam</Button>
      </div>
    {:else if phase === 'item'}
      {#if !item}
        <p class="py-24 text-center text-base text-fg-muted" role="status">Loading question...</p>
      {:else}
        {#key item.position}
          <fieldset class="py-10" data-testid="question">
            <legend class="contents">
              <h1 bind:this={stemEl} tabindex="-1" class="mb-8 text-[18px] leading-[1.7] font-medium text-fg outline-none" style="outline: none">
                <span class="sr-only">Question {item.position}. </span>{item.stem}
              </h1>
            </legend>
            <div class="flex flex-col gap-3">
              {#each item.options as o, i (o.label)}
                {@const chosen = answers[item.position]?.choice === o.label}
                <label
                  for="opt-{item.position}-{o.label}"
                  class="flex min-h-14 cursor-pointer items-center gap-4 rounded-md border-2 px-4 py-3 text-[18px] leading-[1.5] transition-colors duration-[90ms] {chosen
                    ? 'border-fg bg-surface-2'
                    : 'border-border hover:border-border-strong'}"
                >
                  <input
                    type="radio"
                    id="opt-{item.position}-{o.label}"
                    name="q-{item.position}"
                    value={o.label}
                    checked={chosen}
                    onchange={() => setAnswer(item.position, { choice: o.label })}
                    class="size-5 shrink-0 accent-[var(--fg)]"
                  />
                  <span class="num flex size-7 shrink-0 items-center justify-center rounded-sm border border-border-strong text-sm font-semibold" aria-hidden="true">{LABELS[i] ?? o.label}</span>
                  <span>{o.text}</span>
                </label>
              {/each}
            </div>
          </fieldset>
        {/key}
        <footer class="flex items-center justify-between border-t border-border py-5">
          <Button size="lg" icon="chevronLeft" disabled={idx === 0} onclick={() => go(idx - 1)} aria-keyshortcuts="p ArrowLeft">Previous</Button>
          <span class="text-sm text-fg-muted">Keys: 1–4 choose · f flag · r review</span>
          <Button size="lg" variant="primary" onclick={next} aria-keyshortcuts="n ArrowRight">{idx === items.length - 1 ? 'Review answers' : 'Next'}</Button>
        </footer>
      {/if}
    {:else if phase === 'review'}
      <section class="py-10" aria-labelledby="review-title">
        <h1 id="review-title" tabindex="-1" class="font-display text-2xl font-semibold outline-none" style="outline: none">Review your answers</h1>
        <p class="mt-2 text-lg" data-testid="review-summary">{reviewSentence}</p>
        <label class="mt-5 flex items-center gap-2 text-base"><input type="checkbox" bind:checked={onlyUnanswered} class="size-4" />Show unanswered</label>
        <ul class="mt-5 grid grid-cols-[repeat(auto-fill,minmax(52px,1fr))] gap-2" aria-label="Questions">
          {#each items as it, i (it.position)}
            {@const a = answers[it.position]}
            {#if !onlyUnanswered || !a?.choice}
              <li>
                <button
                  type="button"
                  class="relative flex h-12 w-full items-center justify-center rounded-md border-2 font-mono text-base font-semibold {a?.choice ? 'border-fg bg-fg text-surface' : 'border-border-strong text-fg hover:border-fg'}"
                  aria-label="Question {it.position}, {a?.choice ? 'answered' : 'unanswered'}{a?.flagged ? ', flagged' : ''}"
                  onclick={() => go(i)}
                >
                  {it.position}
                  {#if a?.flagged}<span class="absolute top-0 right-0 size-0 border-t-[14px] border-l-[14px] border-t-warning border-l-transparent" aria-hidden="true"></span>{/if}
                </button>
              </li>
            {/if}
          {/each}
        </ul>
        <div class="mt-8 flex items-center justify-between gap-3 border-t border-border pt-5">
          <Button size="lg" icon="chevronLeft" onclick={() => go(idx)}>Back to question</Button>
          <Button size="lg" variant="primary" onclick={() => (confirmOpen = true)}>Submit exam</Button>
        </div>
      </section>
    {:else if phase === 'submitted'}
      <div class="flex min-h-screen flex-col justify-center py-12" data-testid="submitted">
        <span class="mb-6 flex flex-col items-start text-fg" aria-hidden="true"><span class="ml-[5px] h-10 w-px bg-current"></span><span class="size-3 rounded-full bg-current"></span></span>
        <h1 id="submitted-title" tabindex="-1" class="font-display text-3xl font-semibold outline-none" style="outline: none">Your exam is submitted</h1>
        {#if submitResult?.reason === 'timeout'}<p class="mt-3 text-lg font-semibold">Time is up. Your answers have been submitted.</p>{/if}
        <p class="mt-3 text-[18px] leading-[1.7] text-fg-muted">Your answers have been recorded. You can close this window. Your results will come from your exam administrator.</p>
        {#if submitResult}<p class="num mt-4 text-sm text-fg-muted">Answered {submitResult.answered} of {submitResult.item_count} · {dateTime(submitResult.submitted_at)}</p>{/if}
      </div>
    {/if}
  </main>
</div>

<Modal
  open={confirmOpen}
  title="Submit your exam?"
  onclose={() => (confirmOpen = false)}
  onkeydown={(e) => {
    if ((e.metaKey || e.ctrlKey) && e.key === 'Enter') {
      e.preventDefault();
      void finish('candidate');
    }
  }}
>
  You will not be able to change your answers. {unansweredCount} question{unansweredCount === 1 ? ' is' : 's are'} unanswered.
  {#snippet actions()}
    <Button size="lg" data-autofocus onclick={() => (confirmOpen = false)}>Keep reviewing</Button>
    <Button size="lg" variant="primary" loading={busy} onclick={() => finish('candidate')}>Submit exam</Button>
  {/snippet}
</Modal>
