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
    if (!email.trim() || !password) return;
    busy = true;
    error = null;
    try {
      const user = await unwrap(api.POST('/api/auth/login', { body: { email: email.trim(), password } }));
      session.signedIn(user);
      router.go(safeNext(router.query.get('next')), { replace: true });
    } catch (err) {
      if (err instanceof ApiError && err.status === 401) error = 'That email and password do not match. Try again.';
      else if (err instanceof ApiError && err.status === 429) error = 'Too many attempts. Wait a minute and try again.';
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
    <div class="w-[380px] max-w-full">
      <div class="mb-6 flex justify-center"><Logo size={28} /></div>
      <form class="u-card flex flex-col gap-4 p-6 shadow-[var(--shadow-1)]" aria-labelledby="signin-h" onsubmit={submit} novalidate>
        <div>
          <h1 id="signin-h" class="font-display text-2xl">Enter, and be forgotten.</h1>
          <p class="mt-1 text-sm text-ink-2">Calls here leave nothing behind.</p>
        </div>
        <Input
          label="Email"
          type="email"
          name="email"
          autocomplete="username"
          bind:value={email}
          bind:el={emailEl}
          readonly={busy}
          aria-describedby={error ? 'signin-err' : undefined}
        />
        <Input
          label="Password"
          type="password"
          name="password"
          autocomplete="current-password"
          bind:value={password}
          readonly={busy}
          aria-describedby={error ? 'signin-err' : undefined}
        />
        {#if error}
          <p id="signin-err" role="alert" class="rounded-sm bg-danger-soft px-3 py-2 text-xs text-danger-ink">{error}</p>
        {/if}
        <Button type="submit" variant="primary" loading={busy} disabled={!email.trim() || !password} class="w-full">Sign in</Button>
      </form>
      <p class="mt-4 text-center text-xs text-ink-3">Demo: admin@zeromemory.dev / password in .env.example</p>
    </div>
  </div>
</div>
