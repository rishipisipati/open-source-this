<script lang="ts">
  import type { Schemas } from '../api/client';
  import { live } from '../stores/live.svelte';
  import { prefs } from '../stores/prefs.svelte';
  import { tileLabel } from './tileLabel';

  let {
    d,
    focused,
    selected,
    describedby,
    onopen,
    ontoggle,
    onfocusin,
    onhover,
    onunhover
  }: {
    d: Schemas['DeviceTile'];
    focused: boolean;
    selected: boolean;
    describedby?: string;
    onopen: (id: string, el: HTMLElement) => void;
    ontoggle: (id: string) => void;
    onfocusin: (id: string, el: HTMLElement) => void;
    onhover: (id: string, el: HTMLElement) => void;
    onunhover: () => void;
  } = $props();

  let el: HTMLDivElement | null = $state(null);
  const changes = $derived(live.changed[d.id] ?? 0);
  const pulse = $derived(!!live.pulsing[d.id]);

  // 320 ms flash when a delta changes this tile (skipped for reduced motion)
  $effect(() => {
    if (!changes || !el || prefs.reducedMotion) return;
    el.classList.remove('tile-changed');
    void el.offsetWidth;
    el.classList.add('tile-changed');
  });
</script>

<div
  bind:this={el}
  role="gridcell"
  data-id={d.id}
  tabindex={focused ? 0 : -1}
  class="tile h-{d.health} {prefs.density}"
  class:off={d.status === 'offline'}
  class:deg={d.status === 'degraded'}
  class:srv={d.role === 'server'}
  class:sel={selected}
  class:tile-pulse={pulse}
  aria-label={tileLabel(d)}
  aria-selected={selected}
  aria-describedby={describedby}
  onclick={(e) => (e.shiftKey ? ontoggle(d.id) : el && onopen(d.id, el))}
  onkeydown={() => {}}
  onfocus={() => el && onfocusin(d.id, el)}
  onpointerenter={(e) => e.pointerType !== 'touch' && el && onhover(d.id, el)}
  onpointerleave={onunhover}
>
  <span class="fill" aria-hidden="true">
    {#if prefs.density === 'large'}
      <span class="glyph">{d.role === 'server' ? 'SV' : 'WS'}</span>
      {#if d.status !== 'offline'}<span class="cpu">{Math.round(d.cpu)}</span>{/if}
    {/if}
  </span>
  {#if d.open_alert_count > 0}<span class="adot" aria-hidden="true"></span>{/if}
</div>

<style>
  .tile { position: relative; width: 22px; height: 22px; border-radius: 3px; flex-shrink: 0; cursor: pointer; outline-offset: 2px; }
  .tile.compact { width: 14px; height: 14px; border-radius: 2px; }
  .tile.large { width: 30px; height: 30px; }
  .fill { position: absolute; inset: 0; border-radius: inherit; display: flex; flex-direction: column; align-items: center; justify-content: center; line-height: 1; transition: background-color var(--duration-slow); }
  .h-0 .fill { background: var(--health-0); }
  .h-1 .fill { background: var(--health-1); }
  .h-2 .fill { background: var(--health-2); }
  .h-3 .fill { background: var(--health-3); }
  .h-4 .fill { background: var(--health-4); }
  .off .fill {
    background-color: var(--health-off);
    background-image: repeating-linear-gradient(45deg, color-mix(in srgb, var(--fg-subtle) 40%, transparent) 0 1px, transparent 1px 4px);
  }
  .deg .fill { box-shadow: inset 0 0 0 2px var(--health-degraded-ring); }
  .srv .fill { clip-path: polygon(6px 0, 100% 0, 100% 100%, 0 100%, 0 6px); }
  .compact.srv .fill { clip-path: polygon(4px 0, 100% 0, 100% 100%, 0 100%, 0 4px); }
  .tile:hover .fill { box-shadow: inset 0 0 0 1.5px var(--tile-hover-outline); }
  .deg:hover .fill { box-shadow: inset 0 0 0 2px var(--tile-hover-outline); }
  .sel { outline: 2px solid var(--accent); outline-offset: 1px; }
  .tile:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .adot { position: absolute; top: -3px; right: -3px; width: 8px; height: 8px; border-radius: 50%; background: var(--crit); box-shadow: 0 0 0 2px var(--surface); pointer-events: none; }
  .compact .adot { width: 6px; height: 6px; top: -2px; right: -2px; box-shadow: 0 0 0 1.5px var(--surface); }
  .glyph { font: 600 8px var(--font-mono); color: rgb(0 0 0 / 0.55); letter-spacing: 0.02em; }
  .cpu { font: 600 9px var(--font-mono); color: rgb(0 0 0 / 0.7); margin-top: 1px; }
  .off .glyph, .off .cpu { color: var(--fg-muted); }
  @media (prefers-reduced-motion: reduce) { .fill { transition: none; } }
</style>
