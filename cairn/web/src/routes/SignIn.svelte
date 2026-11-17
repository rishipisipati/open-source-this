<script lang="ts">
  import { api, ApiError, unwrap } from '../lib/api/client';
  import Button from '../lib/components/Button.svelte';
  import Input from '../lib/components/Input.svelte';
  import Stones from '../lib/components/Stones.svelte';
  import { navigate, query } from '../lib/router.svelte';
  import { session } from '../lib/session.svelte';

  const DEMO_TEACHER = 'teacher@cairn.test';
  const DEMO_ADMIN = 'admin@cairn.test';
  const DEMO_PASSWORD = 'cairn-demo-2026';

  let email = $state('');
  let password = $state('');
  let busy = $state(false);
  let error = $state<string | null>(null);
  let emailErr = $state<string | null>(null);
  let pwErr = $state<string | null>(null);

  $effect(() => {
    document.title = 'Sign in · Cairn';
  });

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (busy) return;
    emailErr = email.trim() ? null : 'Enter your email.';
    pwErr = password ? null : 'Enter your password.';
    if (emailErr || pwErr) return;
    busy = true;
    error = null;
    try {
      const user = await unwrap(api.POST('/api/v1/auth/login', { body: { email: email.trim(), password } }));
      session.user = user;
      session.status = 'signed-in';
      const next = query().get('next');
      navigate(next && next.startsWith('/') && !next.startsWith('//') ? next : '/classes', { replace: true });
    } catch (err) {
      if (err instanceof ApiError && (err.status === 401 || err.status === 422 || err.status === 400)) {
        error = 'Email or password is not right. Check them and try again.';
      } else if (err instanceof ApiError && err.status === 429) {
        error = 'Too many sign-in attempts. Wait a few minutes, then try again.';
      } else {
        error = 'Cannot reach the Cairn server. Check that it is running, then try again.';
      }
    } finally {
      busy = false;
    }
  }
  function useDemo() {
    email = DEMO_TEACHER;
    password = DEMO_PASSWORD;
    emailErr = pwErr = error = null;
  }
</script>

<main id="main" tabindex="-1" class="flex min-h-dvh items-center justify-center bg-bg p-4">
  <div class="w-full max-w-sm">
    <div class="mb-6 flex flex-col items-center gap-3">
      <Stones size={48} />
      <h1 class="font-display text-3xl font-extrabold">Cairn</h1>
      <p class="text-sm text-muted">Math screening and progress monitoring</p>
    </div>
    <form class="card flex flex-col gap-4 p-6 shadow-md" onsubmit={submit} novalidate aria-labelledby="signin-title">
      <h2 id="signin-title" class="font-display text-xl font-extrabold">Sign in</h2>
      <Input label="Email" type="email" name="email" autocomplete="username" bind:value={email} error={emailErr} disabled={busy} required />
      <Input label="Password" type="password" name="password" autocomplete="current-password" bind:value={password} error={pwErr} disabled={busy} required />
      {#if error}<p class="rounded-md bg-danger-soft px-3 py-2 text-sm text-danger" role="alert">{error}</p>{/if}
      <Button type="submit" variant="primary" loading={busy} class="w-full">{busy ? 'Signing in…' : 'Sign in'}</Button>
    </form>
    <div class="mt-4 flex flex-col items-center gap-2 text-center text-sm text-muted">
      <p>Demo: {DEMO_TEACHER} / {DEMO_ADMIN}</p>
      <Button variant="ghost" size="sm" onclick={useDemo}>Use demo teacher</Button>
    </div>
  </div>
</main>
