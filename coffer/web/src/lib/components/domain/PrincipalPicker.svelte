<script lang="ts">
  import Combobox from '../ui/Combobox.svelte';
  import PrincipalGlyph from '../ui/PrincipalGlyph.svelte';
  import { api, unwrap, isAbort } from '../../api/client';
  import type { Principal } from '../../api/types';
  import { principalKind } from '../../format';
  import { Debounced } from '../../debounce';

  type Kind = 'person' | 'guest' | 'group' | 'agent';
  let {
    label,
    hideLabel = false,
    placeholder = 'Search people, guests and groups',
    kinds = ['person', 'guest', 'group'],
    onpick,
    query = $bindable(''),
    input = $bindable(null),
    clearOnPick = false,
    class: klass = '',
  }: {
    label: string;
    hideLabel?: boolean;
    placeholder?: string;
    kinds?: Kind[];
    onpick: (p: Principal) => void;
    query?: string;
    input?: HTMLInputElement | null;
    clearOnPick?: boolean;
    class?: string;
  } = $props();

  let items = $state<Principal[]>([]);
  let loading = $state(false);
  const GROUP: Record<Kind, string> = { person: 'People', guest: 'Guests', group: 'Groups', agent: 'Agents' };

  const fetcher = new Debounced(async (signal: AbortSignal, q: string) => {
    loading = true;
    try {
      const params = kinds.length === 1 ? { kind: kinds[0]!, ...(q ? { q } : {}) } : q ? { q } : {};
      const r = await unwrap(api.GET('/principals', { params: { query: params }, signal }));
      items = r.principals.filter((p) => kinds.includes(principalKind(p)));
    } catch (e) {
      if (!isAbort(e)) items = [];
    } finally {
      if (!signal.aborted) loading = false;
    }
  });

  function secondary(p: Principal): string {
    if (p.kind === 'group') return p.member_count !== undefined ? `${p.member_count} members` : '';
    if (p.kind === 'agent') return p.owner ? `owner ${p.owner.name}` : '';
    return p.email ?? p.organization ?? '';
  }
</script>

<Combobox
  {label}
  {hideLabel}
  {placeholder}
  class={klass}
  {items}
  getKey={(p) => p.id}
  getText={(p) => p.name}
  groupOf={(p) => GROUP[principalKind(p)]}
  groupOrder={['People', 'Guests', 'Groups', 'Agents']}
  bind:query
  bind:input
  {loading}
  {clearOnPick}
  emptyText="No one matches"
  onquery={(q) => fetcher.run(q.trim())}
  {onpick}
>
  {#snippet option(p)}
    <PrincipalGlyph kind={principalKind(p)} name={p.name} />
    <span class="flex-1 truncate">{p.name}</span>
    {#if p.external}<span class="rounded-xs border border-label-confidential px-1 font-mono text-2xs text-label-confidential">ext</span>{/if}
    <span class="truncate text-xs text-muted">{secondary(p)}</span>
  {/snippet}
</Combobox>
