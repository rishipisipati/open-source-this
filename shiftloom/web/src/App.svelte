<script lang="ts">
  import { onMount } from 'svelte';
  import { ws, type View } from './lib/workspace.svelte';
  import Logo from './lib/components/Logo.svelte';
  import Kpis from './lib/components/Kpis.svelte';
  import Toast from './lib/components/Toast.svelte';
  import Help from './lib/components/Help.svelte';
  import ScheduleView from './lib/views/ScheduleView.svelte';
  import ForecastView from './lib/views/ForecastView.svelte';
  import TeamView from './lib/views/TeamView.svelte';
  import RulesView from './lib/views/RulesView.svelte';
  import { dateLabel } from './lib/engine/time';
  import type { Day } from './lib/engine/types';

  const tabs: { id: View; label: string; key: string }[] = [
    { id: 'schedule', label: 'Schedule', key: '1' },
    { id: 'forecast', label: 'Forecast', key: '2' },
    { id: 'team', label: 'Team', key: '3' },
    { id: 'rules', label: 'Rules & publish', key: '4' }
  ];

  const syncLabel = $derived(
    { local: 'Saved on this device', saving: 'Saving…', synced: 'Synced', offline: 'Offline · saved locally', conflict: 'Conflict' }[ws.sync]
  );
  const errors = $derived(ws.violations.filter((v) => v.severity === 'error').length);
  const changed = $derived(ws.violations.filter((v) => v.rule === 'changed').length);

  function fromHash() {
    const hash = location.hash.slice(1) as View;
    if (tabs.some((t) => t.id === hash)) ws.view = hash;
  }
  fromHash();

  onMount(() => {
    ws.connect();
    window.addEventListener('hashchange', fromHash);
    return () => window.removeEventListener('hashchange', fromHash);
  });

  $effect(() => {
    if (location.hash.slice(1) !== ws.view) history.replaceState(null, '', `#${ws.view}`);
  });

  function onKey(e: KeyboardEvent) {
    const t = e.target as HTMLElement;
    if (t.closest('input, select, textarea, [contenteditable]')) return;
    const mod = e.metaKey || e.ctrlKey;
    if (mod && e.key.toLowerCase() === 'z') {
      e.preventDefault();
      if (e.shiftKey) ws.redo();
      else ws.undo();
      return;
    }
    if (mod || e.altKey) return;
    const tab = tabs.find((x) => x.key === e.key);
    if (tab) return void (ws.view = tab.id);
    if (e.key === '?') return void (ws.help = !ws.help);
    if (e.key === 'Escape') {
      if (ws.help) ws.help = false;
      else ws.selectedId = null;
      return;
    }
    if (e.key === '[') return void (ws.day = (((ws.day + 6) % 7) as Day));
    if (e.key === ']') return void (ws.day = (((ws.day + 1) % 7) as Day));
    if (e.key === 'a' || e.key === 'A') return void ws.runAuto({}, 'Auto-schedule week');
    if (e.key === 'f' || e.key === 'F') return void ws.runAuto({ days: [ws.day], keepAll: true }, 'Fill gaps');

    const s = ws.selected;
    if (!s || ws.view !== 'schedule') return;
    const { open, close } = ws.doc.location;
    if (e.key === 'Delete' || e.key === 'Backspace') {
      e.preventDefault();
      return ws.deleteShift(s.id);
    }
    if (e.key === 'p' || e.key === 'P') return ws.updateShift(s.id, { pinned: !s.pinned });
    const step = 30;
    if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
      e.preventDefault();
      const dir = e.key === 'ArrowLeft' ? -step : step;
      if (e.shiftKey) {
        const end = Math.min(close, Math.max(s.start + step, s.end + dir));
        return ws.updateShift(s.id, { end });
      }
      const start = Math.min(close - (s.end - s.start), Math.max(open, s.start + dir));
      return ws.updateShift(s.id, { start, end: start + (s.end - s.start) });
    }
    if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      e.preventDefault();
      const order = ws.doc.employees.map((x) => x.id);
      const i = order.indexOf(s.employeeId) + (e.key === 'ArrowUp' ? -1 : 1);
      if (i >= 0 && i < order.length) ws.updateShift(s.id, { employeeId: order[i] });
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="min-h-full flex flex-col">
  <header class="sticky top-0 z-30 border-b border-line bg-surface/90 backdrop-blur" style="padding-inline: max(16px, env(safe-area-inset-left, 0px))">
    <div class="flex flex-wrap items-center gap-x-5 gap-y-2 py-2.5">
      <div class="flex items-center gap-2.5">
        <Logo />
        <div class="leading-tight">
          <div class="font-display text-[17px] font-bold tracking-tight">Shiftloom</div>
          <div class="text-[11px] text-muted">{ws.doc.location.name} · Week of {dateLabel(ws.doc.weekStart, 0)}–{dateLabel(ws.doc.weekStart, 6)}</div>
        </div>
      </div>

      <nav class="order-3 flex w-full gap-1 overflow-x-auto lg:order-none lg:w-auto" aria-label="Views">
        {#each tabs as t (t.id)}
          <button
            class="relative rounded-lg px-3 py-1.5 text-[13px] font-semibold transition-colors {ws.view === t.id ? 'bg-sunk text-ink' : 'text-muted hover:text-ink'}"
            aria-current={ws.view === t.id ? 'page' : undefined}
            onclick={() => (ws.view = t.id)}
          >
            {t.label}
            {#if t.id === 'rules' && errors > 0}
              <span class="ml-1 rounded-full bg-short px-1.5 text-[10px] font-bold text-white">{errors}</span>
            {/if}
          </button>
        {/each}
      </nav>

      <div class="ml-auto flex items-center gap-2">
        <span class="hidden items-center gap-1.5 text-[12px] text-muted md:inline-flex" title={ws.online ? 'Connected to the Shiftloom server' : 'No server: everything stays in this browser'}>
          <span class="size-2 rounded-full {ws.sync === 'synced' ? 'bg-ok' : ws.sync === 'saving' ? 'bg-warn animate-pulse' : ws.sync === 'offline' ? 'bg-short' : 'bg-faint'}"></span>
          {syncLabel}
        </span>
        <button class="btn btn-ghost btn-sm" onclick={() => (ws.help = true)} aria-label="Keyboard shortcuts"><kbd>?</kbd></button>
        <button class="btn" onclick={() => ws.runAuto({}, 'Auto-schedule week')} title="Rebuild every unpinned shift (A)">
          <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true"><path d="M2 4h7M2 8h12M2 12h5" stroke-linecap="round" /><path d="M12 2l1 2 2 1-2 1-1 2-1-2-2-1 2-1z" fill="currentColor" stroke="none" /></svg>
          Auto-schedule
        </button>
        <button class="btn btn-primary" onclick={() => ws.publish()} title="Publish this week to employees">
          {ws.doc.published ? (changed ? `Republish (${changed})` : 'Published') : 'Publish week'}
        </button>
      </div>
    </div>
  </header>

  <main class="flex-1 flex flex-col gap-4 py-4" style="padding-inline: max(16px, env(safe-area-inset-left, 0px)) max(16px, env(safe-area-inset-right, 0px))">
    <Kpis />
    {#if ws.view === 'schedule'}
      <ScheduleView />
    {:else if ws.view === 'forecast'}
      <ForecastView />
    {:else if ws.view === 'team'}
      <TeamView />
    {:else}
      <RulesView />
    {/if}
  </main>
</div>

<Toast />
{#if ws.help}<Help />{/if}
