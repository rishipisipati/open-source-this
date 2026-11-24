<script lang="ts">
  import { onMount } from 'svelte';
  import { api, ApiError, unwrap, NETWORK_MESSAGE } from '../lib/api/client';
  import { session } from '../lib/stores/session.svelte';
  import { router } from '../lib/router.svelte';
  import Button from '../lib/components/Button.svelte';
  import Field from '../lib/components/Field.svelte';
  import Logo from '../lib/components/Logo.svelte';

  let email = $state('');
  let password = $state('');
  let busy = $state(false);
  let error = $state<string | null>(null);
  let emailEl: HTMLInputElement | null = $state(null);

  onMount(() => emailEl?.focus());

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
      router.go(router.query.get('next') || '/inventory', { replace: true });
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

  // decorative gauges for the right panel
  const gauges = [
    { p: 'regular', f: 0.72, s: 0.2 },
    { p: 'premium', f: 0.38, s: 0.2 },
    { p: 'diesel', f: 0.16, s: 0.2 },
    { p: 'regular', f: 0.55, s: 0.2 },
  ];
</script>

<div class="grid min-h-screen bg-bg lg:grid-cols-[1fr_40%]">
  <div class="flex items-center justify-center px-4 py-12">
    <div class="w-[360px] max-w-full">
      <div class="mb-6 flex justify-center"><Logo size={28} /></div>
      <form class="u-card flex flex-col gap-4 p-6 shadow-[var(--shadow-1)]" aria-labelledby="signin-h" onsubmit={submit} novalidate>
        <div>
          <h1 id="signin-h" class="text-lg font-[650]">Sign in</h1>
          <p class="mt-1 text-xs text-ink-3">Plan tomorrow's deliveries before today's tanks run dry.</p>
        </div>
        <Field
          label="Email"
          type="email"
          name="email"
          autocomplete="username"
          bind:value={email}
          bind:el={emailEl}
          disabled={busy}
          aria-describedby={error ? 'signin-err' : undefined}
        />
        <Field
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
      <p class="mt-4 text-center text-xs text-ink-3">Demo: admin@ullage.test / see .env.example</p>
    </div>
  </div>
  <div class="relative hidden overflow-hidden border-l border-line bg-surface lg:block" aria-hidden="true">
    <div class="absolute inset-0 opacity-60" style="background-image: repeating-linear-gradient(90deg, var(--u-grid) 0 1px, transparent 1px 48px), repeating-linear-gradient(0deg, var(--u-grid) 0 1px, transparent 1px 48px)"></div>
    <div class="relative flex h-full flex-col justify-center gap-8 px-16">
      {#each gauges as g, i (i)}
        <div class="flex flex-col gap-2">
          <div class="flex justify-between text-xs text-ink-3">
            <span class="flex items-center gap-1.5"><i class="u-swatch" style="background: var(--u-prod-{g.p})"></i>Tank {i + 1}</span>
            <span class="num">{Math.round(g.f * 100)}%</span>
          </div>
          <div class="relative h-4 rounded-[2px]" style="background: repeating-linear-gradient(45deg, var(--u-surface-3) 0 3px, var(--u-surface-2) 3px 6px)">
            <div class="absolute inset-y-0 left-0 rounded-l-[2px]" style="width: {g.f * 100}%; background: {g.f < g.s ? 'var(--u-danger)' : `var(--u-prod-${g.p})`}"></div>
            <div class="absolute -inset-y-1 border-l-2 border-ink" style="left: {g.s * 100}%"></div>
          </div>
        </div>
      {/each}
      <p class="max-w-sm text-sm text-ink-2"><em class="not-italic font-semibold text-ink">Ullage</em>: the empty headroom in a tank. The volume you can still deliver into.</p>
    </div>
  </div>
</div>
