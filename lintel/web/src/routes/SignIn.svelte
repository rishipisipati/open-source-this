<script lang="ts">
  import { onMount } from 'svelte';
  import Logo from '../lib/ui/Logo.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Input from '../lib/ui/Input.svelte';
  import Icon from '../lib/ui/Icon.svelte';
  import { api, unwrap, ApiError } from '../lib/api/client';
  import { session } from '../lib/stores/session.svelte';
  import { router } from '../lib/router.svelte';

  const returnTo = router.query.get('return_to') ?? undefined;
  const next = router.query.get('next');
  let email = $state('');
  let password = $state('');
  let busy = $state(false);
  let error = $state<string | null>(router.query.get('reason') === 'not-admin' ? "This account can't use the admin console. Ask an admin to grant access." : null);
  let pwEl: HTMLInputElement | undefined = $state();
  let emailEl: HTMLInputElement | undefined = $state();

  onMount(() => {
    emailEl?.focus();
    // Already signed in as admin: skip the form (console mode only).
    if (!returnTo && session.user?.is_admin && !error) router.go(next ?? '/overview', { replace: true });
  });

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (busy) return;
    busy = true;
    error = null;
    try {
      const r = await unwrap(api.POST('/api/v1/auth/login', { body: { email, password, return_to: returnTo } }));
      if (returnTo) {
        // Hosted OIDC sign-in: hand control back to the server-side authorize flow.
        window.location.assign(r.redirect_to);
        return;
      }
      session.user = r.user;
      session.checked = true;
      const safeNext = next && next.startsWith('/') && !next.startsWith('//') ? next : null;
      router.go(safeNext ?? (r.redirect_to?.startsWith('/') ? r.redirect_to : '/overview'), { replace: true });
    } catch (err) {
      const ae = err instanceof ApiError ? err : null;
      if (!ae || ae.status === 0 || ae.status >= 500) error = "Can't reach the Lintel server. Check your connection and try again.";
      else if (ae.status === 403) error = "This account can't use the admin console. Ask an admin to grant access.";
      else if (ae.status === 429) error = 'Too many sign-in attempts. Wait a minute and try again.';
      else error = "That email and password don't match. Check them and try again.";
      password = '';
      pwEl?.focus();
    } finally {
      busy = false;
    }
  }
</script>

<main class="flex min-h-screen items-center justify-center bg-bg px-4 py-12 text-fg">
  <div class="w-[360px] max-w-full">
    <div class="mb-6 flex justify-center"><Logo /></div>
    <div class="card p-6 shadow-sm">
      <h1 class="mb-1 font-display text-2xl font-[560]">Sign in to Lintel</h1>
      {#if returnTo}<p class="mb-4 text-sm text-muted">An app is asking you to sign in.</p>{:else}<p class="mb-4 text-sm text-muted">Admin console</p>{/if}
      {#if error}
        <div role="alert" class="mb-4 flex gap-2 rounded-sm border border-danger/40 bg-danger-bg p-3 text-sm text-danger"><Icon name="alert" class="mt-0.5" />{error}</div>
      {/if}
      <form class="space-y-4" onsubmit={submit} novalidate>
        <Input id="email" label="Email" type="email" autocomplete="username" required bind:value={email} bind:el={emailEl} />
        <Input id="password" label="Password" type="password" autocomplete="current-password" required bind:value={password} bind:el={pwEl} />
        <Button variant="primary" type="submit" class="w-full" disabled={busy}>{busy ? 'Signing in…' : 'Sign in'}</Button>
      </form>
    </div>
    <p class="mt-6 text-center text-xs text-muted">Self-hosted. Your directory, your data.</p>
  </div>
</main>
