<script lang="ts">
  import Mark from '../components/shell/Mark.svelte';
  import Input from '../components/ui/Input.svelte';
  import Button from '../components/ui/Button.svelte';
  import { api, unwrap, ApiError, NETWORK_MESSAGE } from '../api/client';
  import { session } from '../session.svelte';

  let email = $state('');
  let password = $state('');
  let busy = $state(false);
  let error = $state<string | null>(null);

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
      const s = await unwrap(api.POST('/auth/login', { body: { email: email.trim(), password } }));
      session.user = s.user;
      session.isAdmin = s.is_admin;
      session.viewingAs = null;
      session.status = 'authed';
    } catch (err) {
      if (err instanceof ApiError) {
        if (err.status === 0) error = NETWORK_MESSAGE;
        else if (err.code === 'invalid_credentials' || err.status === 401) error = 'Email or password is incorrect. Check both and try again.';
        else error = err.detail;
      } else error = NETWORK_MESSAGE;
    } finally {
      busy = false;
    }
  }
</script>

<main class="flex min-h-full flex-col items-center bg-canvas px-4 pt-[16vh]">
  <div class="flex w-90 flex-col gap-6">
    <div class="flex items-center gap-2 self-center">
      <Mark size={22} />
      <span class="font-display text-3xl font-semibold tracking-[-0.02em] text-ink">coffer</span>
    </div>
    <form
      aria-labelledby="signin-title"
      class="flex flex-col gap-4 rounded-lg border border-line bg-surface p-6"
      onsubmit={submit}
      novalidate
    >
      <h1 id="signin-title" class="font-display text-lg font-semibold text-ink">Sign in</h1>
      <Input
        label="Email"
        type="email"
        name="email"
        autocomplete="username"
        bind:value={email}
        disabled={busy}
        autofocus
        aria-describedby={error ? 'signin-error' : undefined}
      />
      <Input
        label="Password"
        type="password"
        name="password"
        autocomplete="current-password"
        bind:value={password}
        disabled={busy}
        aria-describedby={error ? 'signin-error' : undefined}
      />
      {#if error}
        <p id="signin-error" role="alert" class="rounded-md bg-danger-soft px-3 py-2 text-sm text-danger">{error}</p>
      {/if}
      <Button type="submit" variant="primary" loading={busy} class="w-full">{busy ? 'Signing in' : 'Sign in'}</Button>
      {#if session.meta?.demo_email}
        <p class="text-xs text-muted">Demo: <span class="font-mono">{session.meta.demo_email}</span></p>
      {/if}
    </form>
    <p class="text-center text-xs text-muted">Self-hosted. Your files stay in your own storage.</p>
  </div>
</main>
