<script lang="ts">
  import { onMount } from 'svelte';
  import { store, type View } from './lib/store.svelte';
  import { ui, typing } from './lib/ui.svelte';
  import Icon from './lib/Icon.svelte';
  import Timeline from './views/Timeline.svelte';
  import Inbox from './views/Inbox.svelte';
  import Sync from './views/Sync.svelte';
  import ReservationDrawer from './components/ReservationDrawer.svelte';

  const NAV: { id: View; label: string; icon: 'calendar' | 'inbox' | 'sync'; key: string }[] = [
    { id: 'calendar', label: 'Calendar', icon: 'calendar', key: 'C' },
    { id: 'inbox', label: 'Inbox', icon: 'inbox', key: 'I' },
    { id: 'sync', label: 'Sync', icon: 'sync', key: 'S' },
  ];

  let pendingG = false;
  function onKey(e: KeyboardEvent) {
    if (typing(e) || e.metaKey || e.ctrlKey || e.altKey) return;
    if (e.key === '?') {
      ui.help = !ui.help;
      return;
    }
    if (ui.help && e.key === 'Escape') {
      ui.help = false;
      return;
    }
    if (pendingG) {
      pendingG = false;
      const v = { c: 'calendar', i: 'inbox', s: 'sync' }[e.key] as View | undefined;
      if (v) store.view = v;
      return;
    }
    if (e.key === 'g') {
      pendingG = true;
      setTimeout(() => (pendingG = false), 900);
    }
  }

  onMount(() => {
    store.load();
  });

  const SHORTCUTS: [string, [string, string][]][] = [
    ['Anywhere', [['G then C / I / S', 'Calendar, inbox, sync'], ['?', 'Toggle this sheet']]],
    [
      'Calendar',
      [
        ['N', 'New stay'],
        ['← → / [ ]', 'Previous / next week'],
        ['T', 'Jump to today'],
        ['1 2 3', 'Zoom: 2, 4, 6 weeks'],
        ['/', 'Find a guest'],
        ['Selected: ← →', 'Move stay one night'],
        ['Selected: ⇧ ← →', 'Shorten / extend checkout'],
        ['Selected: ↑ ↓', 'Move to the listing above / below'],
        ['Selected: Enter · M · ⌫', 'Edit · message · delete'],
      ],
    ],
    ['Inbox', [['J K', 'Next / previous conversation'], ['R', 'Reply'], ['⌘J', 'Insert template'], ['⌘↵', 'Send']]],
  ];
</script>

<svelte:window onkeydown={onKey} />

<div class="paper-grain flex h-dvh flex-col-reverse overflow-hidden md:flex-row">
  <!-- Rail -->
  <nav class="z-30 flex shrink-0 items-center justify-around border-t border-line bg-ink text-paper md:w-[76px] md:flex-col md:justify-start md:gap-1 md:border-t-0 md:py-4" aria-label="Main">
    <div class="mb-4 hidden flex-col items-center md:flex" title="Porchlight">
      <svg width="34" height="34" viewBox="0 0 32 32" aria-hidden="true">
        <path d="M8 15 16 8l8 7v9H8z" fill="none" stroke="#F2B544" stroke-width="2.2" stroke-linejoin="round" />
        <circle cx="16" cy="18" r="2.6" fill="#F2B544" />
        <circle cx="16" cy="18" r="6" fill="#F2B544" opacity=".18" />
      </svg>
    </div>
    {#each NAV as n (n.id)}
      <button
        class="relative flex flex-col items-center gap-1 rounded-xl px-3 py-2 text-[10.5px] font-semibold transition md:w-[60px] {store.view === n.id ? 'bg-white/12 text-glow' : 'text-paper/60 hover:bg-white/6 hover:text-paper'}"
        onclick={() => (store.view = n.id)}
        aria-current={store.view === n.id ? 'page' : undefined}
        title="{n.label} (G then {n.key})"
      >
        <Icon name={n.icon} size={20} />
        {n.label}
        {#if n.id === 'inbox' && store.unread > 0}
          <span class="absolute top-1 right-2 grid h-4 min-w-4 place-items-center rounded-full bg-ember px-1 font-mono text-[9.5px] text-white">{store.unread}</span>
        {/if}
      </button>
    {/each}
    <button class="mt-auto hidden rounded-xl p-2.5 text-paper/50 hover:bg-white/6 hover:text-paper md:block" onclick={() => (ui.help = true)} title="Keyboard shortcuts (?)" aria-label="Keyboard shortcuts">
      <Icon name="keyboard" size={20} />
    </button>
  </nav>

  <main class="min-h-0 min-w-0 flex-1">
    {#if store.loadError}
      <div class="grid h-full place-items-center p-8 text-center">
        <div class="max-w-sm">
          <div class="mx-auto grid h-14 w-14 place-items-center rounded-full bg-danger/10 text-danger"><Icon name="alert" size={26} /></div>
          <h1 class="mt-4 font-display text-[24px]">Can't reach the Porchlight API</h1>
          <p class="mt-2 text-[13.5px] text-ink-2">{store.loadError}. Start the backend (<code class="font-mono text-[12px]">cargo run</code> or <code class="font-mono text-[12px]">docker compose up</code>) and try again.</p>
          <button class="btn-primary mt-5" onclick={() => store.load()}>Retry</button>
        </div>
      </div>
    {:else if store.view === 'calendar'}
      <Timeline />
    {:else if store.view === 'inbox'}
      <Inbox />
    {:else}
      <Sync />
    {/if}
  </main>
</div>

{#if ui.drawer}
  {#key ui.drawer}
    <ReservationDrawer />
  {/key}
{/if}

{#if ui.help}
  <div class="fixed inset-0 z-50 grid place-items-center bg-ink/35 p-4 backdrop-blur-sm" role="presentation" onclick={() => (ui.help = false)}>
    <div class="w-full max-w-2xl rounded-2xl border border-line-strong bg-paper p-6 shadow-2xl" role="dialog" aria-modal="true" aria-label="Keyboard shortcuts" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={() => {}}>
      <div class="flex items-center justify-between">
        <h2 class="font-display text-[24px] font-[560]">Keyboard shortcuts</h2>
        <button class="rounded-lg p-1.5 text-muted hover:bg-sunk" onclick={() => (ui.help = false)} aria-label="Close"><Icon name="x" /></button>
      </div>
      <div class="mt-4 grid gap-6 sm:grid-cols-2">
        {#each SHORTCUTS as [group, list] (group)}
          <div class={group === 'Calendar' ? 'sm:row-span-2' : ''}>
            <p class="eyebrow mb-2">{group}</p>
            <dl class="space-y-1.5 text-[13px]">
              {#each list as [k, d] (k)}
                <div class="flex items-center justify-between gap-4"><dt class="text-ink-2">{d}</dt><dd class="shrink-0 font-mono text-[11.5px] font-semibold">{k}</dd></div>
              {/each}
            </dl>
          </div>
        {/each}
      </div>
    </div>
  </div>
{/if}

<!-- Toasts -->
<div class="pointer-events-none fixed top-3 left-1/2 z-[60] flex -translate-x-1/2 flex-col items-center gap-2 md:top-5 md:right-5 md:left-auto md:translate-x-0 md:items-end" aria-live="polite">
  {#each store.toasts as t (t.id)}
    <div class="pointer-events-auto flex items-center gap-3 rounded-xl bg-ink py-2.5 pr-2.5 pl-3.5 text-[13px] text-paper shadow-[0_12px_32px_-8px_rgba(0,0,0,0.5)]">
      <span class="grid h-5 w-5 place-items-center rounded-full {t.kind === 'error' ? 'bg-danger' : t.kind === 'ok' ? 'bg-ok' : 'bg-white/20'}">
        <Icon name={t.kind === 'error' ? 'alert' : 'check'} size={12} />
      </span>
      <span>{t.text}</span>
      {#if t.action}
        <button class="rounded-md bg-white/12 px-2 py-0.5 text-[12px] font-semibold text-glow hover:bg-white/20" onclick={() => { t.action!.run(); store.dismiss(t.id); }}>{t.action.label}</button>
      {/if}
      <button class="rounded p-0.5 text-paper/50 hover:text-paper" onclick={() => store.dismiss(t.id)} aria-label="Dismiss"><Icon name="x" size={14} /></button>
    </div>
  {/each}
</div>
