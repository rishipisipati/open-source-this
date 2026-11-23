<script lang="ts">
  import Combobox from '../ui/Combobox.svelte';
  import PrincipalGlyph from '../ui/PrincipalGlyph.svelte';
  import Button from '../ui/Button.svelte';
  import { session } from '../../session.svelte';
  import { api, unwrap, isAbort } from '../../api/client';
  import type { Principal } from '../../api/types';
  import { principalKind } from '../../format';
  import { Debounced } from '../../debounce';
  import { pushLayer } from '../../layers';

  let picking = $state(false);
  let options = $state<Principal[]>([]);
  let loading = $state(false);
  let input: HTMLInputElement | null = $state(null);
  let pop: (() => void) | null = null;

  const fetcher = new Debounced(async (signal: AbortSignal, q: string) => {
    loading = true;
    try {
      const r = await unwrap(api.GET('/principals', { params: { query: q ? { q } : {} }, signal }));
      options = r.principals;
    } catch (e) {
      if (!isAbort(e)) options = [];
    } finally {
      if (!signal.aborted) loading = false;
    }
  });

  function startPick() {
    picking = true;
    pop = pushLayer(stopPick);
    queueMicrotask(() => input?.focus());
  }
  function stopPick() {
    picking = false;
    pop?.();
    pop = null;
  }

  const viewing = $derived(session.viewAsId !== null);
  const vp = $derived(session.viewingAs);
  const kindText = $derived.by(() => {
    if (!vp) return '';
    if (vp.kind === 'group') return `group · ${vp.member_count ?? 0} members`;
    if (vp.kind === 'agent') return vp.owner ? `agent · owner ${vp.owner.name}` : 'agent';
    const g = vp.group_names?.length ? ` · group ${vp.group_names.join(', ')}` : '';
    return `${vp.external ? 'guest' : 'person'}${g}`;
  });
</script>

{#if viewing}
  <div role="status" class="flex h-8 items-center gap-2 rounded-pill bg-warn-soft pr-1 pl-3 text-sm text-warn">
    <span>Viewing as <strong class="font-semibold">{vp?.name ?? 'another principal'}</strong>{#if kindText}<span> · {kindText}</span>{/if}</span>
    <Button size="sm" variant="ghost" class="text-warn" onclick={() => session.exitViewAs()} kbd="Esc">Exit</Button>
  </div>
{:else if picking}
  <Combobox
    label="View as"
    hideLabel
    placeholder="View as person, group or agent"
    class="w-72"
    bind:input
    items={options}
    getKey={(p) => p.id}
    getText={(p) => p.name}
    groupOf={(p) => ({ person: 'People', guest: 'Guests', group: 'Groups', agent: 'Agents' })[principalKind(p)]}
    groupOrder={['People', 'Guests', 'Groups', 'Agents']}
    {loading}
    onquery={(q) => fetcher.run(q)}
    onpick={(p) => {
      stopPick();
      session.viewAs(p.id);
    }}
    onkeydownExtra={(e) => {
      if (e.key === 'Escape') stopPick();
    }}
  >
    {#snippet option(p)}
      <PrincipalGlyph kind={principalKind(p)} name={p.name} />
      <span class="flex-1 truncate">{p.name}</span>
      <span class="truncate text-xs text-muted">{p.email ?? (p.member_count !== undefined ? `${p.member_count} members` : '')}</span>
    {/snippet}
  </Combobox>
{:else}
  <div role="status">
    <button
      class="flex h-8 items-center gap-2 rounded-pill bg-sunken pr-3 pl-1.5 text-sm text-muted {session.isAdmin ? 'hover:text-ink' : 'cursor-default'}"
      title={session.isAdmin ? 'View as someone else (read-only)' : undefined}
      onclick={() => session.isAdmin && startPick()}
>
      <PrincipalGlyph kind="person" name={session.user?.name ?? 'You'} size={20} />
      Viewing as <strong class="font-semibold text-ink">you{session.isAdmin ? ' (Admin)' : ''}</strong>
      {#if session.isAdmin}<span class="sr-only">. Choose someone to view as</span>{/if}
    </button>
  </div>
{/if}
