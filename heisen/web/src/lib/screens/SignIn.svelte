<script lang="ts">
  import { api, unwrap, ApiError } from '../api/client';
  import { session } from '../state/session.svelte';
  import Brand from '../ui/Brand.svelte';
  import Button from '../ui/Button.svelte';
  import Icon from '../ui/Icon.svelte';

  let email = $state('');
  let password = $state('');
  let show = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let emailEl: HTMLInputElement;

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (busy) return;
    if (!email.trim() || !password) {
      error = 'Enter your email and password.';
      emailEl.focus();
      return;
    }
    busy = true;
    error = null;
    try {
      const me = await unwrap(api.POST('/api/v1/auth/session', { body: { email: email.trim(), password } }));
      session.signedIn(me);
    } catch (err) {
      if (err instanceof ApiError && err.status === 401) error = 'Email or password is wrong.';
      else if (err instanceof ApiError && err.status === 429)
        error = `Too many attempts. Try again in ${err.retryAfter ?? 60} seconds.`;
      else if (err instanceof ApiError && err.status === 400) error = 'Enter a valid email address.';
      else if (err instanceof ApiError && err.status === 403)
        error =
          'The server refused this request. Reload the page and retry. If it persists, open Heisen from its configured address.';
      else if (err instanceof ApiError && err.status >= 500)
        error = 'The Heisen server had a problem. Retry in a moment.';
      else error = "Can't reach the Heisen server. Check your connection and retry.";
      emailEl.focus();
    } finally {
      busy = false;
    }
  }
</script>

<main id="main" class="grid min-h-dvh place-items-center bg-bg px-4 py-10">
  <div class="w-full max-w-[360px]">
    <div class="mb-6 flex flex-col items-center gap-2 text-center">
      <Brand size={30} />
      <p class="text-sm text-muted">Flaky tests, with proof.</p>
    </div>
    {#if session.expired}
      <p
        class="mb-3 rounded-[8px] border border-border bg-flaky-soft px-3 py-2 text-sm text-text"
        role="status"
      >
        Your session expired. Sign in again.
      </p>
    {/if}
    <form
      class="card-form space-y-4"
      onsubmit={submit}
      novalidate
      aria-describedby={error ? 'signin-err' : undefined}
    >
      <h1 class="sr-only">Sign in to Heisen</h1>
      <div class="field">
        <label for="email">Email</label>
        <!-- svelte-ignore a11y_autofocus -->
        <input
          bind:this={emailEl}
          id="email"
          class="input"
          type="email"
          autocomplete="username"
          autofocus
          readonly={busy}
          bind:value={email}
          aria-invalid={error ? 'true' : undefined}
          aria-describedby={error ? 'signin-err' : undefined}
        />
      </div>
      <div class="field">
        <label for="password">Password</label>
        <div class="relative">
          <input
            id="password"
            class="input pr-10"
            type={show ? 'text' : 'password'}
            autocomplete="current-password"
            readonly={busy}
            bind:value={password}
            aria-invalid={error ? 'true' : undefined}
            aria-describedby={error ? 'signin-err' : undefined}
          />
          <button
            type="button"
            class="absolute inset-y-0 right-0 grid w-10 place-items-center text-muted hover:text-text"
            aria-label={show ? 'Hide password' : 'Show password'}
            aria-pressed={show}
            onclick={() => (show = !show)}
          >
            <Icon name={show ? 'eye-off' : 'eye'} />
          </button>
        </div>
      </div>
      <Button variant="primary" type="submit" class="w-full" disabled={busy}>
        {busy ? 'Signing in…' : 'Sign in'}
      </Button>
      {#if error}<p id="signin-err" class="err text-[13px]" role="alert">{error}</p>{/if}
    </form>
    <p class="mono mt-6 text-center text-[11px] leading-4 text-muted">
      Self-hosted. Test names and failure messages never leave your network.
    </p>
  </div>
</main>

<style>
  .card-form {
    background: var(--h-surface);
    border: 1px solid var(--h-border);
    border-radius: 10px;
    padding: 22px;
  }
  @media (max-width: 639.98px) {
    .card-form {
      border: 0;
      background: transparent;
      padding: 0;
    }
  }
</style>
