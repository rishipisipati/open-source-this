<script lang="ts">
  import { api, toApiError } from '../lib/api/client';
  import { navigate, router } from '../lib/router.svelte';
  import { session } from '../lib/session.svelte';
  import Button from '../lib/components/Button.svelte';
  import Input from '../lib/components/Input.svelte';
  import Logo from '../lib/components/Logo.svelte';
  import Icon from '../lib/components/Icon.svelte';

  let email = $state('');
  let password = $state('');
  let busy = $state(false);
  let error = $state<string | null>(null);
  let emailEl = $state<HTMLInputElement | null>(null);
  let pwEl = $state<HTMLInputElement | null>(null);

  $effect(() => {
    emailEl?.focus();
  });

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (busy) return;
    busy = true;
    error = null;
    try {
      const r = await api.POST('/api/auth/login', { body: { email, password } });
      if (r.data) {
        session.me = r.data;
        const next = router.query.get('next');
        navigate(next && next.startsWith('/') && !next.startsWith('//') ? next : '/items', { replace: true });
        return;
      }
      const err = toApiError(r.error, r.response);
      error =
        err.status === 429
          ? 'Too many attempts. Wait 60 seconds and try again.'
          : err.status === 401 || err.status === 400
            ? 'Email or password is incorrect. Check both and try again.'
            : 'Could not sign in. The server did not respond. Try again.';
    } catch {
      error = 'Could not sign in. The server did not respond. Try again.';
    } finally {
      busy = false;
    }
    pwEl?.focus();
  }
</script>

<main class="grid min-h-screen grid-cols-1 bg-bg md:grid-cols-[40%_1fr]">
  <section class="relative hidden overflow-hidden border-r border-border bg-surface md:block" aria-label="Plumbline">
    <!-- the plumb line: one true vertical hairline, one level rule -->
    <div class="absolute top-0 bottom-0 left-[80%] w-px bg-border-strong" aria-hidden="true"></div>
    <div class="absolute top-[58%] left-[80%] size-3 -translate-x-1/2 rounded-full bg-accent" aria-hidden="true"></div>
    <div class="absolute top-[calc(58%+6px)] right-0 left-0 h-px bg-border" aria-hidden="true"></div>
    <div class="relative flex h-full flex-col justify-between p-10">
      <Logo size="lg" />
      <div class="max-w-xs pb-[18vh]">
        <p class="font-display text-3xl leading-tight font-semibold text-fg">Exams you can audit.</p>
        <p class="mt-3 text-base text-fg-muted">Build forms against the blueprint, deliver them, and see the receipt behind every number.</p>
      </div>
    </div>
  </section>
  <section class="flex items-center justify-center px-6 py-12">
    <div class="w-full max-w-[360px]">
      <div class="mb-8 md:hidden"><Logo /></div>
      <h1 class="font-display text-2xl font-semibold text-fg">Sign in</h1>
      <p class="mt-1 text-sm text-fg-muted">Staff access to the item bank, forms, sittings and results.</p>
      <form class="mt-6 flex flex-col gap-4" aria-label="Sign in" onsubmit={submit} novalidate>
        <Input label="Email" type="email" name="email" autocomplete="email" required bind:value={email} bind:el={emailEl} />
        <Input
          label="Password"
          type="password"
          name="password"
          autocomplete="current-password"
          required
          bind:value={password}
          bind:el={pwEl}
          aria-describedby={error ? 'signin-error' : undefined}
          aria-invalid={error ? 'true' : undefined}
        />
        {#if error}
          <p id="signin-error" role="alert" class="flex items-start gap-2 rounded-md border border-danger bg-danger-soft px-3 py-2 text-sm text-danger-fg">
            <Icon name="alert" class="mt-0.5" />{error}
          </p>
        {/if}
        <Button type="submit" variant="primary" size="lg" loading={busy} class="w-full">{busy ? 'Signing in...' : 'Sign in'}</Button>
      </form>
      <p class="mt-8 border-t border-border pt-4 text-sm text-fg-muted">
        Taking an exam? <a href="/take" class="font-semibold text-accent-fg underline-offset-2 hover:underline">Enter your access code</a>
      </p>
    </div>
  </section>
</main>
