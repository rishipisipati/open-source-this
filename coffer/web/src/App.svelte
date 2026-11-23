<script lang="ts">
  import { onMount } from 'svelte';
  import NavRail from './lib/components/shell/NavRail.svelte';
  import TopBar from './lib/components/shell/TopBar.svelte';
  import ShortcutSheet from './lib/components/shell/ShortcutSheet.svelte';
  import ToastHost from './lib/components/ui/ToastHost.svelte';
  import ErrorState from './lib/components/ui/ErrorState.svelte';
  import SignIn from './lib/screens/SignIn.svelte';
  import Files from './lib/screens/files/Files.svelte';
  import Reach from './lib/screens/reach/Reach.svelte';
  import Agents from './lib/screens/agents/Agents.svelte';
  import Audit from './lib/screens/audit/Audit.svelte';
  import Policy from './lib/screens/policy/Policy.svelte';
  import { router, type RouteName } from './lib/router.svelte';
  import { session } from './lib/session.svelte';
  import { closeTopLayer } from './lib/layers';
  import { dispatchKeys, inTextField } from './lib/keys';
  import { ApiError } from './lib/api/client';

  let searchInput: HTMLInputElement | null = $state(null);
  let sheet = $state(false);
  let bootError = $state<ApiError | null>(null);
  let chordUntil = 0;

  const titles: Record<RouteName, string> = { signin: 'Sign in', files: 'Files', reach: 'Reach', agents: 'Agents', audit: 'Audit', policy: 'Policy' };
  const chord: Record<string, string> = { f: '/files', r: '/reach', a: '/agents', l: '/audit', p: '/policy' };

  async function boot() {
    bootError = null;
    try {
      await Promise.all([session.loadMeta(), session.refresh()]);
    } catch (e) {
      bootError = e instanceof ApiError ? e : new ApiError(0, null, 'Request failed');
    }
  }
  onMount(() => {
    void boot();
  });

  // Route guard: anon -> sign-in, authed on sign-in -> Files (or `next`).
  $effect(() => {
    if (session.status === 'anon' && router.name !== 'signin') {
      const next = location.hash.replace(/^#/, '');
      router.go('/signin', next && next !== '/' ? { next } : {}, { keepAs: false, replace: true });
    } else if (session.status === 'authed' && router.name === 'signin') {
      const next = router.get('next');
      if (next && next.startsWith('/')) location.hash = `#${next}`;
      else router.go('/files', {}, { replace: true });
    }
  });

  // Resolve the view-as principal (name, groups) whenever the URL's `as` changes.
  let lastAs: string | null | undefined = undefined;
  $effect(() => {
    const as = router.get('as');
    if (session.status !== 'authed' || as === lastAs) return;
    lastAs = as;
    void session.refresh().catch(() => {});
  });

  $effect(() => {
    document.title = session.status === 'authed' ? `${titles[router.name]} · Coffer` : 'Coffer';
  });

  function onkeydown(e: KeyboardEvent) {
    if (session.status !== 'authed' || router.name === 'signin') return;
    if (e.key === 'Escape') {
      if (closeTopLayer()) {
        e.preventDefault();
        return;
      }
      if (dispatchKeys(e)) {
        e.preventDefault();
        return;
      }
      if (session.readOnly && !inTextField(e)) {
        e.preventDefault();
        session.exitViewAs();
      }
      return;
    }
    if (inTextField(e)) {
      // Only modifier combos (Cmd/Ctrl+Enter, Cmd/Ctrl+S) reach screen handlers from text fields.
      if ((e.metaKey || e.ctrlKey) && dispatchKeys(e)) e.preventDefault();
      return;
    }
    if (sheet) return;
    const now = Date.now();
    if (now < chordUntil && !e.metaKey && !e.ctrlKey && !e.altKey) {
      chordUntil = 0;
      const to = chord[e.key];
      if (to) {
        e.preventDefault();
        router.go(to);
        return;
      }
    }
    if (dispatchKeys(e)) {
      e.preventDefault();
      return;
    }
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    if (e.key === '/') {
      e.preventDefault();
      searchInput?.focus();
    } else if (e.key === '?') {
      e.preventDefault();
      sheet = true;
    } else if (e.key === 'g') {
      chordUntil = now + 1000;
    }
  }
</script>

<svelte:window {onkeydown} />

<div id="live-announcer" class="sr-only" aria-live="polite" aria-atomic="true"></div>

{#if bootError}
  <main class="flex min-h-full items-start justify-center bg-canvas pt-[20vh]">
    <ErrorState title="Can't reach the Coffer server" error={bootError} onretry={boot} />
  </main>
{:else if session.status === 'unknown'}
  <main class="min-h-full bg-canvas" aria-busy="true"><span class="sr-only" role="status">Loading</span></main>
{:else if router.name === 'signin' || session.status === 'anon'}
  <SignIn />
{:else}
  <div class="grid h-full grid-cols-[var(--size-nav-rail)_1fr] overflow-hidden">
    <NavRail onshortcuts={() => (sheet = true)} />
    <div class="flex min-w-0 flex-col overflow-hidden">
      <TopBar title={titles[router.name]} bind:searchInput />
      <main class="relative min-h-0 flex-1 overflow-hidden" aria-label={titles[router.name]}>
        {#key `${router.name}|${session.viewAsId ?? ''}`}
          {#if router.name === 'files'}<Files />
          {:else if router.name === 'reach'}<Reach />
          {:else if router.name === 'agents'}<Agents />
          {:else if router.name === 'audit'}<Audit />
          {:else if router.name === 'policy'}<Policy />
          {/if}
        {/key}
      </main>
    </div>
  </div>
{/if}

{#if sheet}<ShortcutSheet onclose={() => (sheet = false)} />{/if}
<ToastHost />
