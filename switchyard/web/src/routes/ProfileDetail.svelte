<script lang="ts">
  // Profile detail: attributes, recent events, journey memberships (with explain-trace), outbox.
  import { onMount } from 'svelte';
  import { ApiError, api, reason, unwrap } from '../lib/api/client';
  import type { Membership, ProfileDetail, Trace } from '../lib/api/types';
  import Badge from '../lib/components/Badge.svelte';
  import Drawer from '../lib/components/Drawer.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import SkeletonRows from '../lib/components/SkeletonRows.svelte';
  import { dateTime } from '../lib/format';
  import TraceTimeline from '../lib/journey/TraceTimeline.svelte';
  import { link, router } from '../lib/router.svelte';
  import { Resource } from '../lib/stores/resource.svelte';
  import { routeParam } from '.';

  const id = $derived(Number(routeParam(router.path, 'id')));
  const res = new Resource<ProfileDetail>(() => unwrap(api.GET('/api/profiles/{id}', { params: { path: { id } } })));
  onMount(() => void res.load());
  const p = $derived(res.data?.profile);

  let member = $state<Membership | null>(null);
  let trace = $state<Trace | null>(null);
  let traceErr = $state<string | null>(null);
  let traceEmpty = $state(false);
  let traceLoading = $state(false);
  let highlight = $state<number | null>(null);

  async function openTrace(m: Membership) {
    member = m;
    trace = null;
    traceErr = null;
    traceEmpty = false;
    traceLoading = true;
    try {
      trace = await unwrap(api.GET('/api/profiles/{id}/trace', { params: { path: { id }, query: { journey_id: m.journey_id } } }));
    } catch (e) {
      if (e instanceof ApiError && e.status === 404) traceEmpty = true;
      else traceErr = reason(e);
    } finally {
      traceLoading = false;
    }
  }
  function showOutbox(oid: number) {
    member = null;
    highlight = oid;
    document.getElementById(`outbox-${oid}`)?.scrollIntoView({ block: 'center' });
  }
  const attrs = $derived(p ? Object.entries(p.attributes as Record<string, unknown>) : []);
  const STATUS_TONE = { queued: 'neutral', sent: 'ok', suppressed: 'warn' } as const;
</script>

<div class="mx-auto flex w-full max-w-5xl flex-col gap-4 px-6 py-6">
  <a href="/profiles" onclick={link} class="text-sm text-ink-2 hover:underline">← Profiles</a>
  {#if res.error}
    <h1 class="text-xl font-[650]">Profile</h1>
    <ErrorState message="Could not load this profile. {res.error}" onretry={() => res.load()} />
  {:else if !res.data || !p}
    <div class="flex flex-col gap-4" aria-busy="true" aria-label="Loading profile">
      <h1 class="text-xl font-[650]">Profile</h1>
      {#each [0, 1, 2] as i (i)}<div class="u-card flex flex-col gap-3 p-4"><Skeleton width="30%" height={12} /><Skeleton /><Skeleton width="70%" /></div>{/each}
    </div>
  {:else}
    <div class="flex items-center gap-3">
      <h1 class="text-xl font-[650]">{p.name}</h1>
      {#if p.plan}<Badge tone={p.plan === 'pro' ? 'accent' : 'neutral'}>{p.plan}</Badge>{/if}
      <span class="num text-xs text-ink-3">{p.external_id}</span>
    </div>

    <section class="u-card p-4" aria-labelledby="attr-h">
      <h2 id="attr-h" class="u-section-h mt-0">Attributes</h2>
      <dl class="grid grid-cols-[160px_1fr] gap-x-4 gap-y-1.5">
        <dt class="text-ink-2">Email</dt><dd>{p.email ?? '–'}</dd>
        <dt class="text-ink-2">Phone</dt><dd class="num">{p.phone ?? '–'}</dd>
        <dt class="text-ink-2">Country</dt><dd>{p.country ?? '–'}</dd>
        <dt class="text-ink-2">Time zone</dt><dd>{p.timezone}</dd>
        <dt class="text-ink-2">Signed up</dt><dd class="num">{dateTime(p.signed_up_at)}</dd>
        <dt class="text-ink-2">Last event</dt><dd class="num">{dateTime(p.last_event_at)}</dd>
        {#each attrs as [k, v] (k)}<dt class="text-ink-2">{k}</dt><dd class="num">{typeof v === 'object' ? JSON.stringify(v) : String(v)}</dd>{/each}
      </dl>
    </section>

    <section class="u-card p-4" aria-labelledby="mem-h">
      <h2 id="mem-h" class="u-section-h mt-0">Journey memberships</h2>
      {#if res.data.memberships.length === 0}
        <p class="text-ink-2">Not in any journey yet.</p>
      {:else}
        <table class="u-table">
          <caption class="sr-only">Journey memberships. Choose one to see its trace.</caption>
          <thead><tr><th scope="col">Journey</th><th scope="col">State</th><th scope="col">Current step</th><th scope="col">Entered</th><th scope="col"><span class="sr-only">Trace</span></th></tr></thead>
          <tbody>
            {#each res.data.memberships as m (m.enrollment_id)}
              <tr>
                <td class="font-medium"><a href="/journeys/{m.journey_id}" onclick={link} class="hover:underline">{m.journey_name}</a> <span class="num text-xs text-ink-3">v{m.version}</span></td>
                <td>
                  <Badge tone={m.status === 'active' ? 'accent' : 'neutral'}>{m.status}</Badge>
                  {#if m.converted_at}<Badge tone="ok">converted</Badge>{/if}
                  {#if m.holdout_arm}<span class="text-xs text-ink-3">{m.holdout_arm === 'held' ? 'held out' : 'treated'}</span>{/if}
                </td>
                <td>{m.current_node_title}</td>
                <td class="num text-ink-2">{dateTime(m.entered_at)}</td>
                <td class="r"><button type="button" class="u-btn u-btn-secondary h-7 px-2.5" onclick={() => openTrace(m)}>Why? <span class="sr-only">Trace for {m.journey_name}</span></button></td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}
    </section>

    <section class="u-card p-4" aria-labelledby="ev-h">
      <h2 id="ev-h" class="u-section-h mt-0">Recent events</h2>
      {#if res.data.recent_events.length === 0}
        <p class="text-ink-2">No events yet.</p>
      {:else}
        <ol class="flex flex-col">
          {#each res.data.recent_events as ev (ev.id)}
            <li class="flex gap-4 border-b border-line py-1.5 last:border-0"><time class="num w-44 text-ink-2" datetime={ev.ts}>{dateTime(ev.ts)}</time><span class="font-medium">{ev.name}</span>
              {#if Object.keys(ev.props).length}<span class="num truncate text-xs text-ink-3">{JSON.stringify(ev.props)}</span>{/if}</li>
          {/each}
        </ol>
      {/if}
    </section>

    <section class="u-card p-4" aria-labelledby="out-h">
      <h2 id="out-h" class="u-section-h mt-0">Outbox</h2>
      {#if res.data.outbox.length === 0}
        <p class="text-ink-2">No messages for this profile.</p>
      {:else}
        <table class="u-table">
          <caption class="sr-only">Outbox messages</caption>
          <thead><tr><th scope="col">Created</th><th scope="col">Channel</th><th scope="col">Template</th><th scope="col">Journey</th><th scope="col">Status</th></tr></thead>
          <tbody>
            {#each res.data.outbox as o (o.id)}
              <tr id="outbox-{o.id}" class={highlight === o.id ? 'bg-accent-soft' : ''}>
                <td class="num text-ink-2">{dateTime(o.created_at)}</td>
                <td>{o.channel}</td>
                <td>{o.template_name}</td>
                <td>{o.journey_name}</td>
                <td>
                  <Badge tone={STATUS_TONE[o.status]}>{o.status}</Badge>
                  {#if o.reason_text}<span class="text-xs text-ink-2">{o.reason_text}</span>{/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}
    </section>
  {/if}
</div>

<Drawer open={member != null} title="Why did {p?.name ?? 'this profile'} go this way?" width={420} onclose={() => (member = null)}>
  {#snippet subtitle()}{#if member}<span class="text-xs text-ink-2">{member.journey_name}</span>{/if}{/snippet}
  {#if traceLoading}
    <div aria-busy="true" aria-label="Loading trace"><table class="w-full"><tbody><SkeletonRows rows={5} cols={2} /></tbody></table></div>
  {:else if traceErr}
    <ErrorState compact message="Could not build the trace. {traceErr}" onretry={() => member && openTrace(member)} />
  {:else if traceEmpty}
    <p class="text-ink-2">This profile has not entered this journey.</p>
  {:else if trace}
    <TraceTimeline {trace} onoutbox={showOutbox} />
  {/if}
</Drawer>
