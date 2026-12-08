<script lang="ts">
  import { onMount } from 'svelte';
  import { api, unwrap, ApiError } from '../lib/api/client';
  import { navigate } from '../lib/router.svelte';
  import { session } from '../lib/stores/session.svelte';
  import Button from '../lib/components/Button.svelte';
  import Input from '../lib/components/Input.svelte';
  import Logo from '../lib/components/Logo.svelte';
  import Icon from '../lib/components/Icon.svelte';

  const DEMO_EMAIL = 'demo@fogline.local';
  const DEMO_PASSWORD = 'fogline-demo';

  let email = $state('');
  let password = $state('');
  let busy = $state(false);
  let error = $state<string | null>(null);
  let demo = $state(false);
  let emailEl: HTMLInputElement | null = $state(null);

  onMount(() => {
    emailEl?.focus();
    api
      .GET('/api/health')
      .then((r) => (demo = !!(r.data ?? r.error)?.demo))
      .catch(() => (demo = false));
  });

  function fill() {
    email = DEMO_EMAIL;
    password = DEMO_PASSWORD;
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (busy) return;
    error = null;
    busy = true;
    try {
      const me = await unwrap(api.POST('/api/auth/login', { body: { email: email.trim(), password } }));
      session.signedIn(me);
      navigate(me.live_match_id ? '/live' : '/matches', { replace: true });
    } catch (err) {
      const e2 = err instanceof ApiError ? err : new ApiError(0, null, true);
      if (e2.network || e2.status >= 500) error = "Can't reach the Fogline server at 127.0.0.1. Is it running?";
      else if (e2.status === 429) {
        const s = e2.problem?.retry_after_s ?? 30;
        error = `Too many attempts. Try again in ${s} seconds.`;
      } else if (e2.status === 422) error = 'Enter your email and a password.';
      else error = "That email and password don't match.";
    } finally {
      busy = false;
    }
  }
</script>

<main class="flex min-h-dvh flex-col items-center justify-center bg-bg px-4 py-10">
  <div class="w-full max-w-[380px]">
    <div class="mb-6 flex justify-center"><Logo size={28} /></div>
    <form class="flex flex-col gap-4 rounded-xl border border-line bg-surface p-6 shadow-1" aria-labelledby="signin-title" onsubmit={submit} novalidate>
      <h1 id="signin-title" class="text-xl font-semibold">Sign in</h1>
      <Input id="email" label="Email" type="email" autocomplete="username" bind:value={email} bind:el={emailEl} disabled={busy} required />
      <Input id="password" label="Password" type="password" autocomplete="current-password" bind:value={password} disabled={busy} required />
      {#if error}
        <p role="alert" class="flex items-start gap-2 rounded-md bg-bad-bg px-3 py-2 text-sm text-bad">
          <Icon name="alert" size={16} class="mt-0.5" />{error}
        </p>
      {/if}
      <Button type="submit" variant="primary" loading={busy} class="w-full">{busy ? 'Signing in…' : 'Sign in'}</Button>
    </form>
    {#if demo}
      <div class="mt-4 flex items-center justify-between gap-3 rounded-lg border border-line px-4 py-2.5 text-sm text-muted">
        <span>Demo install: <span class="num-mono text-fg">{DEMO_EMAIL}</span> / <span class="num-mono text-fg">{DEMO_PASSWORD}</span></span>
        <Button variant="ghost" size="sm" onclick={fill}>Fill in</Button>
      </div>
    {/if}
    <p class="mt-6 text-center text-sm text-muted">Runs on your machine. Nothing leaves it.</p>
  </div>
</main>
