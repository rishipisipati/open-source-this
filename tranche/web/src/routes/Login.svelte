<script lang="ts">
  import { onMount, tick } from 'svelte';
  import Eye from '@lucide/svelte/icons/eye';
  import EyeOff from '@lucide/svelte/icons/eye-off';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import Logo from '../lib/components/Logo.svelte';
  import Button from '../lib/components/Button.svelte';
  import TextInput from '../lib/components/TextInput.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import { api, unwrap, ApiError, type Schemas } from '../lib/api/client';
  import { router } from '../lib/router.svelte';
  import { session } from '../lib/stores/session.svelte';
  import { page } from '../lib/stores/page.svelte';

  page.set({ crumbs: [], title: 'Sign in' });

  let status = $state<Schemas['AuthStatus'] | null>(null);
  let statusFailed = $state(false);
  let username = $state('');
  let password = $state('');
  let show = $state(false);
  let submitting = $state(false);
  let touched = $state({ u: false, p: false, submit: false });
  let formError = $state<string | null>(null);
  let retryLeft = $state(0);
  let userEl: HTMLInputElement | null = $state(null);
  let passEl: HTMLInputElement | null = $state(null);

  const uErr = $derived((touched.u || touched.submit) && !username.trim() ? 'Enter your username.' : null);
  const pErr = $derived((touched.p || touched.submit) && !password ? 'Enter your password.' : null);

  onMount(() => {
    void unwrap(api.GET('/auth/status')).then(
      (s) => {
        status = s;
        void tick().then(() => userEl?.focus());
      },
      () => {
        statusFailed = true;
        void tick().then(() => userEl?.focus());
      },
    );
  });

  let timer: ReturnType<typeof setInterval> | null = null;
  function countdown(n: number) {
    retryLeft = n;
    if (timer) clearInterval(timer);
    timer = setInterval(() => {
      retryLeft = Math.max(0, retryLeft - 1);
      formError = retryLeft > 0 ? `Too many attempts. Wait ${retryLeft} seconds and try again.` : null;
      if (retryLeft === 0 && timer) clearInterval(timer);
    }, 1000);
  }

  function safeNext(): string {
    const n = router.query.get('next');
    return n && n.startsWith('/') && !n.startsWith('//') && !n.startsWith('/login') ? n : '/';
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    touched.submit = true;
    if (uErr || pErr) {
      (uErr ? userEl : passEl)?.focus();
      return;
    }
    if (retryLeft > 0) return;
    submitting = true;
    formError = null;
    try {
      session.user = await unwrap(api.POST('/auth/login', { body: { username: username.trim(), password } }));
      await router.navigate(safeNext(), { replace: true, force: true });
    } catch (err) {
      if (!(err instanceof ApiError)) throw err;
      if (err.status === 401) {
        formError = 'That username and password don’t match. Check both and try again.';
        password = '';
        touched.p = false;
        touched.submit = false;
        void tick().then(() => passEl?.focus());
      } else if (err.status === 429) {
        const n = err.retryAfter ?? 60;
        formError = `Too many attempts. Wait ${n} seconds and try again.`;
        countdown(n);
      } else if (err.status === 503) {
        status = { setupRequired: true, instanceHost: status?.instanceHost ?? location.host, version: status?.version ?? '' };
      } else {
        formError = 'Can’t reach the Tranche server. Check that the API container is running, then try again.';
      }
    } finally {
      submitting = false;
    }
  }
</script>

<div class="login grid min-h-screen place-items-center px-4 py-10">
  <main id="main" tabindex="-1" class="w-full max-w-[400px] outline-none">
    <div class="mb-6 flex justify-center"><Logo size="lg" /></div>
    <div class="panel bg-surface-raised p-6 shadow-sm">
      {#if !status && !statusFailed}
        <div class="space-y-3" aria-busy="true"><Skeleton w="60%" h="22px" /><Skeleton h="36px" /><Skeleton h="36px" /></div>
      {:else if status?.setupRequired}
        <h1 tabindex="-1" class="display-lg text-xl">No admin account is configured</h1>
        <p class="mt-2 text-sm text-text-muted">
          Set <code class="num rounded-xs bg-surface-sunken px-1 text-text">TRANCHE_ADMIN_USERNAME</code> and
          <code class="num rounded-xs bg-surface-sunken px-1 text-text">TRANCHE_ADMIN_PASSWORD_HASH</code> (see README → Configuration) and restart.
        </p>
      {:else}
        <h1 tabindex="-1" class="page-title text-2xl outline-none">Sign in to Tranche</h1>
        <p class="mt-1 text-sm text-text-muted">Self-hosted · <span class="num">{status?.instanceHost ?? location.host}</span></p>
        <form class="mt-5 grid gap-4" novalidate onsubmit={submit}>
          {#if formError}
            <div class="banner banner-danger text-sm" role="alert">
              <TriangleAlert size={16} strokeWidth={1.6} class="mt-0.5 shrink-0 text-danger" aria-hidden="true" />
              <p>{formError}</p>
            </div>
          {/if}
          <TextInput id="username" label="Username" autocomplete="username" bind:value={username} bind:inputEl={userEl} error={uErr} onblur={() => (touched.u = true)} />
          <div class="relative">
            <TextInput
              id="password"
              label="Password"
              type={show ? 'text' : 'password'}
              autocomplete="current-password"
              bind:value={password}
              bind:inputEl={passEl}
              error={pErr}
              class="[&_input]:pr-10"
              onblur={() => (touched.p = true)}
            />
            <button
              type="button"
              class="absolute top-[26px] right-1 grid size-7 place-items-center rounded-sm text-text-muted hover:text-text"
              aria-label="Show password"
              aria-pressed={show}
              onclick={() => (show = !show)}
            >
              {#if show}<EyeOff size={16} strokeWidth={1.6} />{:else}<Eye size={16} strokeWidth={1.6} />{/if}
            </button>
          </div>
          <Button type="submit" variant="primary" size="lg" loading={submitting} loadingLabel="Signing in…" disabledReason={retryLeft > 0 ? `Wait ${retryLeft} seconds` : null} class="w-full">Sign in</Button>
        </form>
      {/if}
    </div>
    <p class="mt-6 text-center text-2xs text-text-muted">Modeling tool — not legal, tax or investment advice.</p>
  </main>
</div>

<style>
  .login {
    background:
      radial-gradient(1200px 500px at 10% -10%, color-mix(in oklab, var(--color-accent-soft) 70%, transparent), transparent 60%),
      repeating-linear-gradient(0deg, transparent 0 35px, color-mix(in oklab, var(--color-border) 55%, transparent) 35px 36px),
      var(--color-bg);
  }
</style>
