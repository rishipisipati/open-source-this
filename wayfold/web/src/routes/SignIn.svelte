<script lang="ts">
  import { onMount } from 'svelte';
  import { api, ApiError, unwrap, NETWORK_MESSAGE } from '../lib/api/client';
  import { session } from '../lib/stores/session.svelte';
  import { router } from '../lib/router.svelte';
  import Button from '../lib/components/Button.svelte';
  import Input from '../lib/components/Input.svelte';
  import { HOME } from './index';
  import Logo from '../lib/components/Logo.svelte';

  let email = $state('');
  let password = $state('');
  let busy = $state(false);
  let error = $state<string | null>(null);
  let emailEl: HTMLInputElement | null = $state(null);

  onMount(() => emailEl?.focus());

  /** Only same-app paths: never redirect to another origin (open redirect). */
  function safeNext(n: string | null): string {
    return n && n.startsWith('/') && !n.startsWith('//') ? n : HOME;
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
      router.go(safeNext(router.query.get('next')), { replace: true });
    } catch (err) {
      if (err instanceof ApiError && err.status === 401) error = 'Email or password is incorrect. Check them and try again.';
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
      <div class="mb-6 flex flex-col items-center gap-1 text-center"><Logo size={28} /><p class="font-serif text-3xl font-semibold" aria-hidden="true">Wayfold</p><p class="text-sm text-ink-2">Fold a city into a few good days.</p></div>
      <form class="u-card flex flex-col gap-4 p-6 shadow-[var(--shadow-1)]" aria-labelledby="signin-h" onsubmit={submit} novalidate>
        <div>
          <h1 id="signin-h" class="text-lg font-[650]">Sign in</h1>
          <p class="mt-1 text-xs text-ink-3">Welcome back to Wayfold.</p>
        </div>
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
          <p id="signin-err" role="alert" class="rounded-sm bg-danger-soft px-3 py-2 text-xs text-danger-ink">{error}</p>
        {/if}
        <Button type="submit" variant="primary" loading={busy} class="w-full">{busy ? 'Signing in' : 'Sign in'}</Button>
      </form>
      <p class="mt-4 text-center text-xs text-ink-3">Demo: admin@wayfold.dev / password in .env.example</p>
    </div>
  </div>
</div>
