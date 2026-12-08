<script lang="ts">
  import { onMount } from 'svelte';
  import { api, unwrap, ApiError, type S } from '../lib/api/client';
  import { ageMs, clock, int } from '../lib/format';
  import { connection } from '../lib/stores/connection.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { plainKey } from '../lib/stores/shortcuts.svelte';
  import Button from '../lib/components/Button.svelte';
  import ConnectionChip from '../lib/components/ConnectionChip.svelte';
  import Input from '../lib/components/Input.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import StateBlock from '../lib/components/StateBlock.svelte';
  import Icon from '../lib/components/Icon.svelte';

  type Thresholds = S['Thresholds'];
  type Key = keyof Thresholds;
  type Speed = S['Speed'];

  // Ranges from the OpenAPI spec, used when the server's `limits` leaves a field out.
  const FALLBACK: Record<Key, { min: number; max: number }> = {
    unspent_gold_amount: { min: 500, max: 6000 },
    unspent_gold_seconds: { min: 10, max: 600 },
    farm_stall_pct: { min: 10, max: 90 },
    farm_stall_window_s: { min: 60, max: 600 },
    late_game_from_s: { min: 600, max: 3600 },
    tp_missing_seconds: { min: 30, max: 600 },
    death_streak_count: { min: 2, max: 10 },
    death_streak_window_s: { min: 60, max: 900 },
    item_timing_delta_s: { min: 30, max: 600 },
    lh10_delta: { min: 1, max: 50 },
  };
  const FIELDS: { key: Key; label: string; unit: string; hint: string }[] = [
    { key: 'unspent_gold_amount', label: 'Unspent gold amount', unit: 'gold', hint: 'Gold held while alive above this counts as unspent.' },
    { key: 'unspent_gold_seconds', label: 'Unspent gold time', unit: 's', hint: 'How long the gold has to sit before the moment fires.' },
    { key: 'farm_stall_pct', label: 'Farm stall percent', unit: '%', hint: 'LH/min below this share of your rolling rate is a stall.' },
    { key: 'farm_stall_window_s', label: 'Farm stall window', unit: 's', hint: 'The stretch of game time each LH/min check looks at.' },
    { key: 'late_game_from_s', label: 'Late game starts at', unit: 's', hint: 'Deaths without buyback count from here. 1800 is 30:00.' },
    { key: 'tp_missing_seconds', label: 'TP missing', unit: 's', hint: 'Time without a TP scroll after 10:00.' },
    { key: 'death_streak_count', label: 'Death streak count', unit: 'deaths', hint: 'Deaths in a row, with no kill of yours between them.' },
    { key: 'death_streak_window_s', label: 'Death streak window', unit: 's', hint: 'Most time allowed between two deaths in a streak.' },
    { key: 'item_timing_delta_s', label: 'Item timing difference', unit: 's', hint: 'How far from your median an item has to be to fire.' },
    { key: 'lh10_delta', label: 'LH@10 difference', unit: 'LH', hint: 'Last hits at 10:00 above or below your median by this much.' },
  ];

  let cfg = $state<S['GsiConfig'] | null>(null);
  let view = $state<S['ThresholdsView'] | null>(null);
  let sim = $state<S['SimulatorStatus'] | null>(null);
  let status = $state<'loading' | 'ready' | 'error'>('loading');

  let reveal = $state(false);
  let rotateOpen = $state(false);
  let rotating = $state(false);

  let form = $state<Record<Key, string>>({} as Record<Key, string>);
  let saved = $state<Record<Key, string>>({} as Record<Key, string>);
  let errors = $state<Partial<Record<Key, string>>>({});
  let saveError = $state<string | null>(null);
  let saving = $state(false);
  let resetting = $state(false);

  let speed = $state<Speed>(10);
  let simBusy = $state(false);

  function toForm(t: Thresholds): Record<Key, string> {
    const out = {} as Record<Key, string>;
    for (const f of FIELDS) out[f.key] = String(t[f.key]);
    return out;
  }

  async function load() {
    status = 'loading';
    try {
      const [c, v] = await Promise.all([unwrap(api.GET('/api/setup/gsi-config')), unwrap(api.GET('/api/setup/thresholds'))]);
      cfg = c;
      view = v;
      form = toForm(v.values);
      saved = toForm(v.values);
      status = 'ready';
      void loadSim();
    } catch {
      status = 'error';
    }
  }
  async function loadSim() {
    try {
      sim = await unwrap(api.GET('/api/simulator'));
      if (sim.running) speed = sim.speed;
    } catch {
      /* the simulator card shows the last known status */
    }
  }

  onMount(() => {
    void load();
    const t = setInterval(() => void loadSim(), 2000);
    return () => clearInterval(t);
  });

  const masked = $derived(cfg ? (reveal ? cfg.cfg_text : cfg.cfg_text.split(cfg.token).join('•'.repeat(Math.min(cfg.token.length, 24)))) : '');

  async function copy(text: string, ok: string) {
    try {
      if (navigator.clipboard?.writeText) await navigator.clipboard.writeText(text);
      else throw new Error('no clipboard');
      toasts.show('success', ok);
    } catch {
      const ta = document.createElement('textarea');
      ta.value = text;
      ta.setAttribute('readonly', '');
      ta.style.position = 'fixed';
      ta.style.opacity = '0';
      document.body.appendChild(ta);
      ta.select();
      let done: boolean;
      try {
        done = document.execCommand('copy');
      } catch {
        done = false;
      }
      ta.remove();
      if (done) toasts.show('success', ok);
      else toasts.show('error', "Couldn't copy. Select the text and copy it yourself.");
    }
  }

  function download() {
    if (!cfg) return;
    const url = URL.createObjectURL(new Blob([cfg.cfg_text], { type: 'text/plain' }));
    const a = document.createElement('a');
    a.href = url;
    a.download = cfg.filename;
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }

  function codeKey(e: KeyboardEvent) {
    if (e.key === 'c' && plainKey(e) && cfg) {
      e.preventDefault();
      void copy(cfg.cfg_text, 'Config copied');
    }
  }

  async function rotate() {
    rotating = true;
    try {
      cfg = await unwrap(api.POST('/api/setup/gsi-token/rotate'));
      rotateOpen = false;
      reveal = false;
      toasts.show('success', 'Token rotated');
    } catch {
      rotateOpen = false;
      toasts.show('error', "Couldn't rotate the token. Try again.");
    } finally {
      rotating = false;
    }
  }

  function limit(k: Key) {
    return view?.limits?.[k] ?? FALLBACK[k];
  }
  function validate(k: Key): string | undefined {
    const { min, max } = limit(k);
    const raw = String(form[k] ?? '').trim();
    const v = Number(raw);
    if (raw === '' || !Number.isInteger(v) || v < min || v > max) return `Enter a number from ${int(min)} to ${int(max)}.`;
    return undefined;
  }
  const dirty = $derived(FIELDS.some((f) => String(form[f.key]).trim() !== saved[f.key]));

  async function put(body: Thresholds, msg: string) {
    saveError = null;
    try {
      const out = await unwrap(api.PUT('/api/setup/thresholds', { body }));
      form = toForm(out);
      saved = toForm(out);
      errors = {};
      toasts.show('success', msg);
    } catch (e) {
      if (e instanceof ApiError && e.status === 422) {
        const fe = e.fieldErrors();
        errors = Object.fromEntries(FIELDS.filter((f) => fe[f.key]).map((f) => [f.key, fe[f.key]]));
      }
      saveError = "Couldn't save thresholds. Check the values and try again.";
    }
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (!dirty || saving) return;
    const errs: Partial<Record<Key, string>> = {};
    for (const f of FIELDS) {
      const m = validate(f.key);
      if (m) errs[f.key] = m;
    }
    errors = errs;
    if (Object.keys(errs).length) {
      saveError = null;
      document.getElementById(`th-${Object.keys(errs)[0]}`)?.focus();
      return;
    }
    saving = true;
    const body = Object.fromEntries(FIELDS.map((f) => [f.key, Number(form[f.key])])) as unknown as Thresholds;
    await put(body, 'Thresholds saved');
    saving = false;
  }
  async function reset() {
    if (!view) return;
    resetting = true;
    await put(view.defaults, 'Thresholds reset to defaults');
    resetting = false;
  }

  async function startStop() {
    simBusy = true;
    try {
      if (sim?.running) {
        sim = await unwrap(api.POST('/api/simulator/stop'));
        toasts.show('success', 'Simulator stopped');
      } else {
        sim = await unwrap(api.POST('/api/simulator/start', { body: { speed } }));
        toasts.show('success', `Simulated match started at ${speed}x`);
      }
    } catch (e) {
      const p = e instanceof ApiError ? e.problem : null;
      toasts.show('error', p?.status === 409 ? (p.detail ?? p.title) : "Couldn't reach the simulator. Try again.");
    } finally {
      simBusy = false;
    }
  }
  async function changeSpeed(s: Speed) {
    if (!sim?.running) return;
    try {
      sim = await unwrap(api.PATCH('/api/simulator', { body: { speed: s } }));
    } catch {
      toasts.show('error', "Couldn't change the speed. Try again.");
    }
  }

  const conn = $derived(connection.value);
  const osName = { windows: 'Windows', macos: 'macOS', linux: 'Linux' } as const;
  const simLine = $derived.by(() => {
    if (!sim) return 'Checking the simulator…';
    if (!sim.running) return 'Not running.';
    if (sim.t === null || sim.t < 0) return `Running at ${sim.speed}x, waiting for the horn.`;
    return `Running at ${sim.speed}x, ${clock(sim.t)} of game time.`;
  });
</script>

<header class="mb-5">
  <h1 class="text-2xl font-semibold">Setup</h1>
  <p class="text-muted">Connect the game, tune when moments fire, and run the simulator.</p>
</header>

{#if status === 'error'}
  <StateBlock tone="error" title="Couldn't load your setup.">
    {#snippet actions()}<Button variant="primary" icon="refresh" onclick={load}>Try again</Button>{/snippet}
  </StateBlock>
{:else if status === 'loading' || !cfg || !view}
  <Skeleton label="Loading setup">
    <div class="flex max-w-[760px] flex-col gap-5">
      <div class="skeleton h-96"></div>
      <div class="skeleton h-24"></div>
      <div class="skeleton h-32"></div>
      <div class="skeleton h-80"></div>
    </div>
  </Skeleton>
{:else}
  <div class="flex max-w-[760px] flex-col gap-5">
    <!-- 1. Connect -->
    <section aria-labelledby="connect-title" class="rounded-lg border border-line bg-surface p-5 sm:p-6">
      <h2 id="connect-title" class="text-lg font-semibold">Connect Dota 2</h2>
      <p class="mt-1 text-sm text-muted">Dota sends game state to Fogline at <span class="num-mono">{cfg.uri}</span>. Three steps, once.</p>
      <ol class="mt-5 flex flex-col gap-6">
        <li>
          <h3 class="font-medium"><span class="num mr-2 text-muted">1</span>Copy or download the config</h3>
          <div class="relative mt-3">
            <!-- Focusable so it scrolls by keyboard and takes the `c` shortcut. -->
            <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
            <pre
              tabindex="0"
              aria-label="{cfg.filename}. Press c to copy."
              class="max-h-80 overflow-auto rounded-md border border-line bg-bg p-4 text-xs leading-5 text-fg"
              onkeydown={codeKey}>{masked}</pre>
          </div>
          <div class="mt-3 flex flex-wrap gap-2">
            <Button variant="primary" icon="copy" onclick={() => copy(cfg!.cfg_text, 'Config copied')}>Copy config</Button>
            <Button icon="download" onclick={download}>Download {cfg.filename}</Button>
            <Button variant="ghost" icon={reveal ? 'eye-off' : 'eye'} onclick={() => (reveal = !reveal)} aria-pressed={reveal}>
              {reveal ? 'Hide token' : 'Reveal'}
            </Button>
          </div>
        </li>
        <li>
          <h3 class="font-medium"><span class="num mr-2 text-muted">2</span>Put it in the game's config folder</h3>
          <div class="mt-3 overflow-x-auto rounded-md border border-line">
            <table class="w-full text-sm" aria-label="Config folder per system">
              <tbody>
                {#each cfg.paths as p (p.os)}
                  <tr class="border-b border-line last:border-0">
                    <th scope="row" class="w-24 px-3 py-2 text-left font-medium whitespace-nowrap text-muted">{osName[p.os]}</th>
                    <td class="px-3 py-2"><code class="text-xs break-all">{p.path}</code></td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        </li>
        <li>
          <h3 class="font-medium"><span class="num mr-2 text-muted">3</span>Add the launch option and restart Dota</h3>
          <p class="mt-1 text-sm text-muted">In Steam: right-click Dota 2, Properties, Launch options.</p>
          <div class="mt-3 flex flex-wrap items-center gap-2">
            <code class="rounded-md border border-line bg-bg px-3 py-1.5 text-sm">{cfg.launch_option}</code>
            <Button size="sm" icon="copy" onclick={() => copy(cfg!.launch_option, 'Launch option copied')}>Copy</Button>
          </div>
        </li>
      </ol>
      <div class="mt-6 border-t border-line pt-4">
        <Button variant="ghost" icon="refresh" onclick={() => (rotateOpen = true)}>Rotate token</Button>
      </div>
    </section>

    <!-- 2. Connection -->
    <section aria-labelledby="conn-title" class="rounded-lg border border-line bg-surface p-5 sm:p-6">
      <div class="flex flex-wrap items-center justify-between gap-3">
        <h2 id="conn-title" class="text-lg font-semibold">Connection</h2>
        <ConnectionChip {conn} />
      </div>
      {#if !conn || conn.last_packet_age_ms === null}
        <p class="mt-2 text-sm text-muted">No packet yet. Start Dota with the launch option to see it here.</p>
      {:else}
        <p class="num mt-2 text-sm text-muted">
          Last packet {ageMs(conn.last_packet_age_ms)} ago{conn.source ? `, from ${conn.source === 'simulator' ? 'the simulator' : 'Dota'}` : ''}.
          {int(conn.packets_total)} received{conn.packets_dropped ? `, ${int(conn.packets_dropped)} dropped` : ''}.
        </p>
      {/if}
    </section>

    <!-- 3. Simulator -->
    <section aria-labelledby="sim-title" class="rounded-lg border border-line bg-surface p-5 sm:p-6">
      <h2 id="sim-title" class="text-lg font-semibold">Simulator</h2>
      <p class="mt-1 text-sm text-muted">Plays a seeded match through the same path as the game, so you can try Live without Dota.</p>
      <div class="mt-4 flex flex-wrap items-center gap-3">
        <Button variant={sim?.running ? 'danger' : 'primary'} icon={sim?.running ? 'stop' : 'play'} loading={simBusy} onclick={startStop}>
          {sim?.running ? 'Stop' : 'Start'}
        </Button>
        <Segmented
          label="Speed"
          bind:value={speed}
          onchange={changeSpeed}
          options={[1, 2, 5, 10, 20].map((s) => ({ value: s as Speed, label: `${s}x` }))}
        />
      </div>
      <p class="num mt-3 text-sm text-muted" aria-live="polite">{simLine}</p>
    </section>

    <!-- 4. Thresholds -->
    <section aria-labelledby="th-title" class="rounded-lg border border-line bg-surface p-5 sm:p-6">
      <h2 id="th-title" class="text-lg font-semibold">Moment thresholds</h2>
      <p class="mt-1 text-sm text-muted">Apply to the live match right away and to matches that end after you save. Past matches keep their moments.</p>
      <form class="mt-5" onsubmit={save} novalidate aria-labelledby="th-title">
        <div class="grid gap-x-5 gap-y-4 sm:grid-cols-2">
          {#each FIELDS as f (f.key)}
            <Input
              id="th-{f.key}"
              label={f.label}
              unit={f.unit}
              hint={f.hint}
              numeric
              inputmode="numeric"
              bind:value={form[f.key]}
              error={errors[f.key] ?? null}
              oninput={() => {
                if (errors[f.key]) errors = { ...errors, [f.key]: undefined };
              }}
            />
          {/each}
        </div>
        {#if saveError}
          <p role="alert" class="mt-4 flex items-center gap-2 text-sm text-bad"><Icon name="alert" size={16} />{saveError}</p>
        {/if}
        <div class="mt-5 flex flex-wrap gap-2">
          <Button type="submit" variant="primary" disabled={!dirty} loading={saving}>Save thresholds</Button>
          <Button variant="ghost" loading={resetting} onclick={reset}>Reset to defaults</Button>
        </div>
      </form>
    </section>
  </div>
{/if}

<Modal bind:open={rotateOpen} title="Rotate the token?" initialFocus="[data-cancel]">
  <p class="text-sm text-muted">You'll need to download the config again and restart Dota.</p>
  {#snippet footer()}
    <Button data-cancel onclick={() => (rotateOpen = false)}>Cancel</Button>
    <Button variant="danger" loading={rotating} onclick={rotate}>Rotate token</Button>
  {/snippet}
</Modal>
