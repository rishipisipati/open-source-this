<script lang="ts">
  import { onMount } from 'svelte';
  import { api, call, type Schemas } from '../api/client';
  import { debounce, fuzzy } from '../format';
  import { router } from '../router.svelte';
  import { layers } from '../stores/layers.svelte';
  import { live } from '../stores/live.svelte';
  import { prefs } from '../stores/prefs.svelte';
  import { session } from '../stores/session.svelte';
  import { ui } from '../stores/ui.svelte';
  import Highlight from './Highlight.svelte';
  import Icon, { type IconName } from './Icon.svelte';

  let { onclose }: { onclose: () => void } = $props();

  interface Item {
    id: string;
    section: 'Recent devices' | 'Devices' | 'Pages' | 'Actions';
    label: string;
    sub?: string;
    status?: Schemas['DeviceStatus'];
    icon?: IconName;
    mono?: boolean;
    idx: number[] | null;
    run: (alt: boolean) => void;
  }

  let q = $state('');
  let active = $state(0);
  let devices = $state<Schemas['DeviceTile'][]>([]);
  let input: HTMLInputElement | null = $state(null);
  let listEl: HTMLDivElement | null = $state(null);

  const clientName = (id: string) => live.clients.find((c) => c.id === id)?.name ?? '';

  function openDevice(d: { id: string; hostname: string; client: string }, alt: boolean) {
    prefs.pushRecent(d);
    onclose();
    router.navigate(alt ? `/?device=${d.id}` : `/devices/${d.id}`);
  }

  const pages: { label: string; to: string; icon: IconName }[] = [
    { label: 'Fleet', to: '/', icon: 'grid' },
    { label: 'Alerts', to: '/alerts', icon: 'alert' },
    { label: 'Automation: Scripts', to: '/automation/scripts', icon: 'terminal' },
    { label: 'Automation: Runs', to: '/automation/runs', icon: 'terminal' },
    { label: 'Automation: Monitors', to: '/automation/monitors', icon: 'terminal' },
    { label: 'Patches: Catalogue', to: '/patches/catalogue', icon: 'download' },
    { label: 'Patches: Rollouts', to: '/patches/rollouts', icon: 'download' }
  ];

  const items = $derived.by<Item[]>(() => {
    const out: Item[] = [];
    if (!q.trim()) {
      for (const r of prefs.recentDevices)
        out.push({ id: `r-${r.id}`, section: 'Recent devices', label: r.hostname, sub: r.client, mono: true, idx: [], run: (alt) => openDevice(r, alt) });
    } else {
      for (const d of devices.slice(0, 8)) {
        const c = clientName(d.client_id);
        // drop results from a previous query that no longer match what is typed
        if (!fuzzy(q.trim(), d.hostname) && !d.hostname.toLowerCase().includes(q.trim().toLowerCase())) continue;
        out.push({
          id: `d-${d.id}`,
          section: 'Devices',
          label: d.hostname,
          sub: c,
          status: d.status,
          mono: true,
          idx: fuzzy(q.trim(), d.hostname),
          run: (alt) => openDevice({ id: d.id, hostname: d.hostname, client: c }, alt)
        });
      }
    }
    for (const p of pages) {
      const idx = fuzzy(q.trim(), p.label);
      if (idx) out.push({ id: `p-${p.to}`, section: 'Pages', label: p.label, icon: p.icon, idx, run: () => { onclose(); router.navigate(p.to); } });
    }
    const top = out.find((i) => i.section === 'Devices') ? devices.find((d) => out.some((i) => i.id === `d-${d.id}`)) : undefined;
    const actions: { label: string; icon: IconName; run: () => void }[] = [];
    if (top && q.trim())
      actions.push({ label: `Run script on ${top.hostname}`, icon: 'play', run: () => { onclose(); ui.openRun({ deviceIds: [top.id] }); } });
    actions.push(
      { label: 'Run script on devices...', icon: 'play', run: () => { onclose(); ui.openRun({}); } },
      { label: 'Switch theme', icon: 'moon', run: () => { prefs.cycleTheme(); onclose(); } },
      { label: 'Keyboard shortcuts', icon: 'keyboard', run: () => { onclose(); ui.shortcutsOpen = true; } },
      { label: 'Sign out', icon: 'logout', run: () => { onclose(); void session.logout(); } }
    );
    for (const a of actions) {
      const idx = top && a.label.startsWith('Run script on ' + top.hostname) ? [] : fuzzy(q.trim(), a.label);
      if (idx) out.push({ id: `a-${a.label}`, section: 'Actions', label: a.label, icon: a.icon, idx, run: a.run });
    }
    return out;
  });

  const sections = $derived(Array.from(new Set(items.map((i) => i.section))));

  const search = debounce(async (term: string) => {
    if (!term.trim()) {
      devices = [];
      return;
    }
    try {
      const r = await call(api.GET('/api/devices', { params: { query: { q: term.trim(), limit: 8 } } }));
      if (term === q) devices = r.items;
    } catch {
      devices = [];
    }
  }, 150);

  $effect(() => {
    void search(q);
    active = 0;
  });

  onMount(() => {
    const prev = document.activeElement as HTMLElement | null;
    const layer = layers.push(onclose, true);
    input?.focus();
    void live.loadClients();
    return () => {
      layers.remove(layer);
      if (prev && document.contains(prev)) prev.focus();
    };
  });

  function key(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') active = Math.min(items.length - 1, active + 1);
    else if (e.key === 'ArrowUp') active = Math.max(0, active - 1);
    else if (e.key === 'Enter') items[active]?.run(e.metaKey || e.ctrlKey);
    else if (e.key === 'Tab') {
      /* keep focus in the combobox */
    } else return;
    e.preventDefault();
    queueMicrotask(() => listEl?.querySelector(`[data-i="${active}"]`)?.scrollIntoView({ block: 'nearest' }));
  }
</script>

<div class="scrim" role="presentation" onpointerdown={(e) => e.target === e.currentTarget && onclose()}>
  <div class="pal" role="dialog" aria-modal="true" aria-label="Command palette">
    <div class="inrow">
      <Icon name="search" class="si" />
      <input
        bind:this={input}
        bind:value={q}
        role="combobox"
        aria-expanded="true"
        aria-controls="pal-list"
        aria-autocomplete="list"
        aria-activedescendant={items[active] ? `pal-${active}` : undefined}
        aria-label="Search devices, pages and actions"
        placeholder="Search devices, pages, actions"
        onkeydown={key}
        spellcheck="false"
        autocomplete="off"
      />
      <kbd>esc</kbd>
    </div>
    <div class="list" id="pal-list" role="listbox" aria-label="Results" bind:this={listEl}>
      {#if !items.length}
        <p class="empty">No device, page or action matches '{q}'.</p>
      {/if}
      {#each sections as s (s)}
        <div role="group" aria-labelledby="pal-s-{s.replace(' ', '-')}">
          <div class="sec label" id="pal-s-{s.replace(' ', '-')}" role="presentation">{s}</div>
          {#each items as it, i (it.id)}
            {#if it.section === s}
              <div
                id="pal-{i}"
                data-i={i}
                role="option"
                tabindex="-1"
                aria-selected={i === active}
                class="opt"
                onpointermove={() => (active = i)}
                onclick={(e) => it.run(e.metaKey || e.ctrlKey)}
                onkeydown={() => {}}
              >
                {#if it.status}
                  <span class="sdot s-{it.status}" aria-hidden="true"></span>
                {:else if it.icon}
                  <Icon name={it.icon} size={14} class="oi" />
                {:else}
                  <Icon name="monitor" size={14} class="oi" />
                {/if}
                <span class:mono={it.mono} class="ol"><Highlight text={it.label} idx={it.idx} /></span>
                {#if it.status}<span class="sr-only">, {it.status}</span>{/if}
                {#if it.sub}<span class="osub">{it.sub}</span>{/if}
                {#if i === active && (it.section === 'Devices' || it.section === 'Recent devices')}<span class="hint"><kbd>↵</kbd> open <kbd>⌘↵</kbd> in Fleet</span>{/if}
              </div>
            {/if}
          {/each}
        </div>
      {/each}
    </div>
  </div>
</div>

<style>
  .scrim { position: fixed; inset: 0; background: var(--scrim); z-index: var(--z-palette); display: grid; justify-items: center; align-items: start; padding-top: 16vh; animation: fade-in var(--duration-fast); }
  .pal { width: min(560px, calc(100vw - 32px)); background: var(--surface); border-radius: var(--radius-lg); box-shadow: var(--shadow-3); overflow: hidden; animation: pop-in var(--duration-base) var(--ease-out); border: 1px solid var(--line); }
  .inrow { display: flex; align-items: center; gap: 10px; padding: 0 14px; height: 48px; border-bottom: 1px solid var(--line); }
  .inrow :global(.si) { color: var(--fg-subtle-text); }
  input { flex: 1; border: 0; background: transparent; font-size: var(--text-base); color: var(--fg); min-width: 0; }
  input:focus { outline: none; }
  .list { max-height: 380px; overflow-y: auto; padding: 6px; }
  .sec { padding: 8px 8px 4px; }
  .opt { display: flex; align-items: center; gap: 10px; height: 34px; padding: 0 10px; border-radius: var(--radius-sm); cursor: pointer; }
  .opt[aria-selected='true'] { background: var(--accent-soft); }
  .opt :global(.oi) { color: var(--fg-subtle-text); }
  .ol { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .ol.mono { font-size: 12.5px; }
  .osub { color: var(--fg-subtle-text); font-size: var(--text-xs); white-space: nowrap; }
  .hint { margin-left: auto; color: var(--fg-subtle-text); font-size: var(--text-xs); display: inline-flex; gap: 4px; align-items: center; white-space: nowrap; }
  .sdot { width: 8px; height: 8px; border-radius: 50%; flex-shrink: 0; }
  .s-online { background: var(--ok); }
  .s-degraded { background: var(--warn); }
  .s-offline { background: transparent; border: 1.5px solid var(--offline); }
  .empty { padding: 20px 12px; color: var(--fg-muted); margin: 0; }
</style>
