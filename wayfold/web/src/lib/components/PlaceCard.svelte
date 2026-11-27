<script lang="ts">
  import type { MemberBrief, RankedPlace } from '../api/types';
  import { clock, mins, decimal, km } from '../format';
  import { kindGlyph, kindLabel, kindText, memberBg, memberShape } from '../visual';
  import ScoreBreakdown from './ScoreBreakdown.svelte';
  import Badge from './Badge.svelte';
  import Button from './Button.svelte';

  let {
    ranked,
    members,
    days,
    plannedDay = null,
    onadd,
    selectEl = $bindable(null),
  }: {
    ranked: RankedPlace;
    members: MemberBrief[];
    days: number;
    plannedDay?: number | null;
    onadd: (day: number) => void;
    selectEl?: HTMLSelectElement | null;
  } = $props();

  const p = $derived(ranked.place);
  let day = $derived(String(plannedDay != null ? Math.min(days - 1, plannedDay + 1) % days : 0));
  const weekday = (new Date().getUTCDay() + 6) % 7; // Monday first, as WeeklyHours
  const today = $derived(p.hours[weekday] ?? []);
  const uid = $props.id();
</script>

<article class="u-card flex flex-col gap-2 p-4 hover:border-line-strong" aria-labelledby="{uid}-n">
  <div class="flex items-center gap-2 text-xs text-ink-2">
    <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.4" class={kindText[p.kind]} aria-hidden="true"><path d={kindGlyph[p.kind]} /></svg>
    {kindLabel[p.kind]}
    <span class="flex-1"></span>
    {#if plannedDay != null}<Badge tone="accent">Day {plannedDay + 1}</Badge>{/if}
    <ScoreBreakdown {ranked} {members} />
  </div>
  <h2 id="{uid}-n" class="text-lg leading-tight">{p.name}</h2>
  <p class="text-ink-2">{p.district_name} · <span class="num" aria-label="price level {p.price_level} of 4">{p.price_level === 0 ? 'Free' : '$'.repeat(p.price_level)}</span>{#if ranked.distance_m != null} · <span class="num">{km(ranked.distance_m)}</span> from stay{/if}</p>
  <ul class="flex flex-wrap gap-1" aria-label="Tags">
    {#each p.tags as t (t)}<li class="rounded-pill border border-line px-2 text-xs text-ink-2">{t}</li>{/each}
  </ul>
  <p class="num text-xs text-ink-2">
    {today.length ? `Open ${today.map((r) => `${clock(r.open_min)}-${clock(r.close_min)}`).join(', ')}` : 'Closed today'} · {mins(p.duration_min)} · ★ {decimal(p.rating_tenths / 10, 1)}
  </p>
  <ul class="flex gap-1.5" aria-label="Match per traveler">
    {#each ranked.breakdown.members as bm (bm.member_id)}
      {@const m = members.find((x) => x.id === bm.member_id)}
      {#if m}
        <li class="flex items-center gap-1 text-xs" aria-label="{m.name}: interest {bm.weight} of 3">
          <span class="grid h-4 w-4 place-items-center text-2xs font-bold text-ink-inverse {memberBg(m.color_index)} {memberShape(m.color_index)} {bm.weight === 0 ? 'opacity-40' : ''}" aria-hidden="true">{m.name.slice(0, 1)}</span>
          <span class="num" aria-hidden="true">{bm.weight}</span>
        </li>
      {/if}
    {/each}
  </ul>
  <div class="mt-auto flex items-end gap-1.5 pt-1">
    <label class="sr-only" for="{uid}-d">Day for {p.name}</label>
    <select id="{uid}-d" bind:this={selectEl} bind:value={day} class="u-input u-select h-8 w-24" data-day-select>
      {#each Array.from({ length: days }, (_, i) => i) as i (i)}<option value={String(i)}>Day {i + 1}</option>{/each}
    </select>
    <Button size="sm" variant={plannedDay != null ? 'secondary' : 'primary'} onclick={() => onadd(Number(day))}>
      {plannedDay != null ? `Move to day ${Number(day) + 1}` : `Add to day ${Number(day) + 1}`}
    </Button>
  </div>
</article>
