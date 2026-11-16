<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import Icon, { type IconName } from '../ui/Icon.svelte';
  import { layers } from '../stores/layers.svelte';
  import { refs } from '../stores/refs.svelte';
  import { ui } from '../stores/palette.svelte';
  import { theme } from '../stores/theme.svelte';
  import { router } from '../router.svelte';
  import { api, type S } from '../api/client';
  import { trap } from '../focus';
  import { debounce } from '../util';

  let { onclose }: { onclose: () => void } = $props();
  const layer = layers.open();
  onDestroy(() => layers.close(layer));

  type Item = { key: string; group: string; label: string; secondary?: string; tag: string; icon: IconName; run: () => void; hl?: number[] };
  let q = $state('');
  let users = $state<S['UserSummary'][]>([]);
  let active = $state(0);

  onMount(() => {
    refs.loadApps().catch(() => {});
    refs.loadGroups().catch(() => {});
    refs.loadPolicies().catch(() => {});
    searchUsers('');
  });
  let uReq = 0;
  async function searchUsers(s: string) {
    const my = ++uReq;
    const { data } = await api.GET('/api/v1/users', { params: { query: { q: s || undefined, limit: 6 } } }).catch(() => ({ data: undefined }));
    if (my === uReq && data) users = data.items;
  }
  const searchSoon = debounce(searchUsers, 120);

  /** Subsequence fuzzy match; returns matched char indexes or null. */
  function fuzzy(text: string, query: string): number[] | null {
    if (!query) return [];
    const t = text.toLowerCase();
    const s = query.toLowerCase();
    const sub = t.indexOf(s);
    if (sub >= 0) return [...Array(s.length).keys()].map((i) => i + sub);
    const out: number[] = [];
    let j = 0;
    for (let i = 0; i < t.length && j < s.length; i++) {
      if (t[i] === s[j]) {
        out.push(i);
        j++;
      }
    }
    return j === s.length ? out : null;
  }

  function close() {
    ui.palette = false;
    onclose();
  }
  function go(href: string) {
    return () => {
      close();
      router.go(href);
    };
  }
  const actions = $derived<Item[]>([
    { key: 'a-ov', group: 'Actions', label: 'Go to Overview', tag: 'Action', icon: 'overview', run: go('/overview') },
    { key: 'a-nu', group: 'Actions', label: 'New user', tag: 'Action', icon: 'plus', run: () => { ui.intent = 'new-person'; go('/people')(); } },
    { key: 'a-na', group: 'Actions', label: 'New app', tag: 'Action', icon: 'plus', run: () => { ui.intent = 'new-app'; go('/apps')(); } },
    {
      key: 'a-pub', group: 'Actions', label: 'Publish draft', tag: 'Action', icon: 'policies',
      run: () => {
        ui.intent = 'publish';
        if (router.route.name === 'studio') close();
        else go(`/policies/${refs.policies.find((p) => p.draft_change_count > 0)?.id ?? refs.policies[0]?.id ?? ''}`)();
      },
    },
    { key: 'a-th', group: 'Actions', label: 'Toggle theme', secondary: `now ${theme.pref}`, tag: 'Action', icon: 'sun', run: () => { theme.cycle(); close(); } },
  ]);

  const items = $derived.by(() => {
    const all: Item[] = [
      ...users.map((u) => ({ key: 'u' + u.id, group: 'People', label: u.display_name, secondary: u.email, tag: 'Person', icon: 'people' as IconName, run: go(`/people?user=${u.id}`) })),
      ...refs.apps.map((a) => ({ key: 'a' + a.id, group: 'Apps', label: a.display_name, secondary: a.client_id, tag: 'App', icon: 'apps' as IconName, run: go(`/apps?app=${a.id}`) })),
      ...refs.policies.map((p) => ({ key: 'p' + p.id, group: 'Policies', label: p.name, secondary: `v${p.published_version}`, tag: 'Policy', icon: 'policies' as IconName, run: go(`/policies/${p.id}`) })),
      ...refs.groups.map((g) => ({ key: 'g' + g.id, group: 'Groups', label: g.name, secondary: `${g.member_count} members`, tag: 'Group', icon: 'groups' as IconName, run: go(`/groups/${g.id}`) })),
      ...actions,
    ];
    const out: Item[] = [];
    for (const it of all) {
      // People are filtered server-side (name or email), so keep them even without a label match.
      const hl = fuzzy(it.label, q);
      if (hl || it.group === 'People') out.push({ ...it, hl: hl ?? [] });
    }
    const order = ['People', 'Apps', 'Policies', 'Groups', 'Actions'];
    return order.flatMap((g) => out.filter((i) => i.group === g).slice(0, 6));
  });
  $effect(() => {
    if (active >= items.length) active = Math.max(0, items.length - 1);
  });

  function scroll() {
    queueMicrotask(() => document.getElementById(`pal-opt-${active}`)?.scrollIntoView({ block: 'nearest' }));
  }
  function key(e: KeyboardEvent) {
    const n = Math.max(items.length, 1);
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      active = (active + 1) % n;
      scroll();
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      active = (active - 1 + n) % n;
      scroll();
    } else if (e.key === 'Enter') {
      e.preventDefault();
      items[active]?.run();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close();
    } else if (e.key === 'Tab') {
      e.preventDefault();
      const groups = [...new Set(items.map((i) => i.group))];
      if (!groups.length) return;
      const cur = groups.indexOf(items[active]?.group ?? '');
      const next = groups[(cur + (e.shiftKey ? groups.length - 1 : 1)) % groups.length];
      active = items.findIndex((i) => i.group === next);
      scroll();
    }
  }
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape' && layers.isTop(layer)) {
      e.preventDefault();
      close();
    }
  }}
/>
<div class="fixed inset-0 z-[55] bg-scrim" aria-hidden="true" onclick={close}></div>
<div role="dialog" aria-modal="true" aria-label="Command palette" class="fixed left-1/2 top-[15vh] z-[56] w-[600px] max-w-[calc(100vw-32px)] -translate-x-1/2 overflow-hidden rounded-lg border border-border bg-raised shadow-lg" use:trap>
  <div class="flex items-center gap-2 border-b border-border px-4">
    <Icon name="search" class="text-muted" />
    <input
      class="h-12 flex-1 bg-transparent text-base outline-none placeholder:text-faint"
      placeholder="Search people, apps, policies, groups…"
      role="combobox"
      aria-expanded="true"
      aria-controls="pal-list"
      aria-label="Search or jump to"
      aria-activedescendant={items[active] ? `pal-opt-${active}` : undefined}
      autocomplete="off"
      bind:value={q}
      oninput={() => {
        active = 0;
        searchSoon(q);
      }}
      onkeydown={key}
    />
    <kbd class="kbd">Esc</kbd>
  </div>
  <ul id="pal-list" role="listbox" aria-label="Results" class="max-h-[50vh] overflow-y-auto py-1">
    {#each items as it, i (it.key)}
      {#if i === 0 || items[i - 1]!.group !== it.group}
        <li role="presentation" class="px-4 pb-1 pt-2 text-2xs font-semibold uppercase tracking-wide text-muted">{it.group}</li>
      {/if}
      <li
        id="pal-opt-{i}"
        role="option"
        aria-selected={i === active}
        class="flex cursor-pointer items-center gap-3 px-4 py-2 text-sm {i === active ? 'bg-accent-soft' : ''}"
        onpointermove={() => (active = i)}
        onclick={() => it.run()}
        onkeydown={() => {}}
      >
        <Icon name={it.icon} class="text-muted" />
        <span class="truncate">
          {#each it.label.split('') as ch, ci (ci)}{#if it.hl?.includes(ci)}<mark class="bg-transparent font-bold text-accent">{ch}</mark>{:else}{ch}{/if}{/each}
        </span>
        {#if it.secondary}<span class="truncate font-mono text-xs text-muted">{it.secondary}</span>{/if}
        <span class="ml-auto text-2xs {i === active ? 'text-muted' : 'text-faint'}">{it.tag}</span>
      </li>
    {:else}
      <li class="px-4 py-6 text-center text-sm text-muted">No results for “{q}”.</li>
    {/each}
  </ul>
  <p class="sr-only" role="status" aria-live="polite">{items.length} results</p>
</div>
