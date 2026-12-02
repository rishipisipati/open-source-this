<script lang="ts">
  import Button from '../components/Button.svelte';
  import Input from '../components/Input.svelte';
  import { api, call, ApiError } from '../api/client';
  import { session } from '../stores/session.svelte';
  import { navigate } from '../stores/router.svelte';

  let email = $state('');
  let password = $state('');
  let loading = $state(false);
  let error = $state<string | null>(null);
  let emailEl: HTMLInputElement | null = $state(null);
  const showDemo = import.meta.env.VITE_DEMO_HINT !== 'false';

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (loading) return;
    loading = true;
    error = null;
    try {
      const me = await call(api.POST('/api/v1/auth/login', { body: { email: email.trim(), password } }));
      session.me = me;
      session.status = 'ready';
      navigate('overview');
    } catch (err) {
      if (err instanceof ApiError && (err.status === 401 || err.status === 422)) {
        error = 'Email or password is incorrect. Check both and try again.';
      } else if (err instanceof ApiError && err.status === 429) {
        error = 'Too many sign-in attempts. Wait a minute and try again.';
      } else {
        error = "Can't reach the Seedline API. Check that the server is running.";
      }
      loading = false;
      queueMicrotask(() => emailEl?.focus());
    }
  }
</script>

<main class="grid min-h-screen place-items-center bg-bg px-4">
  <div class="w-full max-w-[24rem] rounded-lg border border-border bg-surface p-7">
    <div class="mb-6 flex items-center gap-2.5">
      <span class="grid size-8 place-items-center rounded-md bg-accent text-fg-on-accent" aria-hidden="true">
        <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><path d="M3 4h10M3 8h6M3 12h8" /></svg>
      </span>
      <div>
        <h1 class="text-xl leading-tight font-semibold tracking-tight">Seedline</h1>
        <p class="text-sm text-fg-muted">Affiliate ops you can explain.</p>
      </div>
    </div>
    <form aria-label="Sign in" class="flex flex-col gap-4" onsubmit={submit} novalidate>
      <Input label="Email" type="email" autocomplete="username" bind:value={email} bind:el={emailEl} disabled={loading} required
        aria-describedby={error ? 'signin-error' : undefined} />
      <Input label="Password" type="password" autocomplete="current-password" bind:value={password} disabled={loading} required
        aria-describedby={error ? 'signin-error' : undefined} />
      {#if error}
        <p id="signin-error" role="alert" class="rounded-md bg-danger-subtle px-3 py-2 text-sm text-danger-fg">{error}</p>
      {/if}
      <Button type="submit" variant="primary" class="w-full" disabled={loading}>{loading ? 'Signing in...' : 'Sign in'}</Button>
    </form>
    {#if showDemo}
      <p class="mt-5 border-t border-border pt-4 text-xs text-fg-muted">Demo build. Credentials are in .env.example.</p>
    {/if}
  </div>
</main>
