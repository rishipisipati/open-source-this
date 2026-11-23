<script lang="ts">
  import { session } from '../../session.svelte';
  import { initials } from '../../format';
  import Icon from '../ui/Icon.svelte';
  import { pushLayer } from '../../layers';

  let open = $state(false);
  let btn: HTMLButtonElement | null = $state(null);
  let first: HTMLButtonElement | null = $state(null);
  let pop: (() => void) | null = null;

  function toggle(v = !open) {
    open = v;
    if (v) {
      pop = pushLayer(() => {
        toggle(false);
        btn?.focus();
      });
      queueMicrotask(() => first?.focus());
    } else {
      pop?.();
      pop = null;
    }
  }
</script>

<div class="relative">
  <button
    bind:this={btn}
    class="flex size-8 items-center justify-center rounded-pill bg-accent font-mono text-xs font-semibold text-on-accent"
    aria-haspopup="menu"
    aria-expanded={open}
    onclick={() => toggle()}
  >
    <span aria-hidden="true">{initials(session.user?.name ?? '')}</span><span class="sr-only">Account: {session.user?.name ?? ''}</span>
  </button>
  {#if open}
    <div role="menu" aria-label="Account" class="fade-in absolute top-full right-0 z-40 mt-2 w-60 rounded-md border border-line bg-raised py-1 shadow-pop" onfocusout={(e) => { if (!e.currentTarget.contains(e.relatedTarget as Node)) toggle(false); }}>
      <div class="border-b border-line px-3 py-2" role="presentation">
        <p class="font-semibold text-ink">{session.user?.name}</p>
        <p class="truncate text-xs text-muted">{session.user?.email}{session.isAdmin ? ' · Admin' : ''}</p>
      </div>
      <button bind:this={first} role="menuitem" class="flex h-8 w-full items-center gap-2 px-3 text-left text-sm hover:bg-sunken focus:bg-sunken" onclick={() => { toggle(false); void session.signOut(); }}>
        <Icon name="log-out" /> Sign out
      </button>
    </div>
  {/if}
</div>
