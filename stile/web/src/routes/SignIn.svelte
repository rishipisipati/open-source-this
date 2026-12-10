<script lang="ts">
  import { onMount } from 'svelte';
  import { api, ApiError, unwrap, NETWORK_MESSAGE } from '../lib/api/client';
  import { session } from '../lib/stores/session.svelte';
  import { router } from '../lib/router.svelte';
  import Button from '../lib/components/Button.svelte';
  import Input from '../lib/components/Input.svelte';
  import { homeFor } from './index';
  import Logo from '../lib/components/Logo.svelte';
  import Spinner from '../lib/components/Spinner.svelte';

  let email = $state('');
  let password = $state('');
  let busy = $state(false);
  let error = $state<string | null>(null);
  let emailEl: HTMLInputElement | null = $state(null);

  let demo = $state(false);

  onMount(() => {
    emailEl?.focus();
    // Demo logins are shown only when the server says it runs in demo mode.
    api.GET('/api/meta').then(
      (r) => (demo = r.data?.demo === true),
      () => (demo = false),
    );
  });

  /** Only same-app paths: never redirect to another origin (open redirect). */
  function safeNext(n: string | null, fallback: string): string {
    return n && n.startsWith('/') && !n.startsWith('//') ? n : fallback;
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (busy) return;
    if (!email.trim() || !password) {
      error = 'Enter your email and password.';
      return;
    }
    busy = true;
    error = null;
    try {
      const user = await unwrap(api.POST('/api/auth/login', { body: { email: email.trim(), password } }));
      session.signedIn(user);
      router.go(safeNext(router.query.get('next'), homeFor(user.role)), { replace: true });
    } catch (err) {
      if (err instanceof ApiError && err.status === 401) error = 'Email or password is wrong.';
      else if (err instanceof ApiError && err.status === 429) error = `Too many attempts. ${err.message}`;
      else if (err instanceof ApiError && err.status === 0) error = NETWORK_MESSAGE;
      else if (err instanceof ApiError && err.status >= 500) error = NETWORK_MESSAGE;
      else error = err instanceof Error ? err.message : NETWORK_MESSAGE;
    } finally {
      busy = false;
    }
  }

</script>

<div class="grid min-h-screen place-items-center bg-bg">
  <div class="flex items-center justify-center px-4 py-12">
    <div class="w-[360px] max-w-full">
      <div class="mb-6 flex justify-center"><Logo size={28} /></div>
      <form class="u-card flex flex-col gap-4 p-6" aria-labelledby="signin-h" onsubmit={submit} novalidate>
        <h1 id="signin-h" class="text-lg font-semibold">Sign in</h1>
        <Input
          label="Email"
          type="email"
          name="email"
          autocomplete="username"
          bind:value={email}
          bind:el={emailEl}
          disabled={busy}
          aria-describedby={error ? 'signin-err' : undefined}
        />
        <Input
          label="Password"
          type="password"
          name="password"
          autocomplete="current-password"
          bind:value={password}
          disabled={busy}
          aria-describedby={error ? 'signin-err' : undefined}
        />
        {#if error}
          <p id="signin-err" role="alert" class="rounded-md bg-danger-soft px-3 py-2 text-sm text-danger-ink">{error}</p>
        {/if}
        <Button type="submit" variant="primary" size="lg" disabled={busy} class="w-full">
          {#if busy}<Spinner /> Signing in{:else}Sign in{/if}
        </Button>
      </form>
      {#if demo}<p class="mt-4 text-center text-xs text-ink-3">Demo: student@stile.dev or admin@stile.dev</p>{/if}
    </div>
  </div>
</div>
