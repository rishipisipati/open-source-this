<script lang="ts">
  import Logo from '../lib/ui/Logo.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Icon from '../lib/ui/Icon.svelte';
  import { api, unwrap, ApiError } from '../lib/api/client';
  import { router } from '../lib/router.svelte';

  const interaction = router.query.get('interaction');
  let busy = $state(false);
  let error = $state<string | null>(interaction ? null : 'This sign-in link is missing its request. Start the sign-in again from the app.');
  let expired = $state(false);

  async function approve() {
    if (!interaction) return;
    busy = true;
    error = null;
    try {
      const r = await unwrap(api.POST('/api/v1/auth/mfa', { body: { interaction_id: interaction } }));
      window.location.assign(r.redirect_to);
    } catch (err) {
      const ae = err instanceof ApiError ? err : null;
      if (!ae || ae.status === 0) error = "Can't reach the Lintel server. Check your connection and try again.";
      else if (ae.status === 401) {
        error = 'Your session ended. Sign in again from the app.';
        expired = true;
      } else if (ae.status === 404) error = 'This sign-in request expired or was already used. Start again from the app.';
      else error = ae.problem.detail || "You don't have the factor this app requires. Ask an admin to enroll one.";
      busy = false;
    }
  }
</script>

<main class="flex min-h-screen items-center justify-center bg-bg px-4 py-12 text-fg">
  <div class="w-[360px] max-w-full">
    <div class="mb-6 flex justify-center"><Logo /></div>
    <div class="card p-6 shadow-sm">
      <div class="mb-3 inline-flex size-10 items-center justify-center rounded-md bg-mfa-bg text-mfa"><Icon name="key" size={20} /></div>
      <h1 class="mb-1 font-display text-2xl font-[560]">Confirm it's you</h1>
      <p class="mb-4 text-sm text-muted">This app's sign-on policy asks for a second factor. In this demo, approving stands in for your authenticator.</p>
      {#if error}<div role="alert" class="mb-4 flex gap-2 rounded-sm border border-danger/40 bg-danger-bg p-3 text-sm text-danger"><Icon name="alert" class="mt-0.5" />{error}</div>{/if}
      <div class="flex flex-col gap-2">
        <Button variant="primary" onclick={approve} loading={busy} disabled={!interaction || expired}>Approve sign-in</Button>
        <a href="/signin" class="text-center text-sm text-muted underline hover:text-fg">Cancel</a>
      </div>
    </div>
    <p class="mt-6 text-center text-xs text-muted">Self-hosted. Your directory, your data.</p>
  </div>
</main>
