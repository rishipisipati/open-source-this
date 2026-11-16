<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { ApiError } from '../lib/api/client';
  import Button from '../lib/components/Button.svelte';
  import Input from '../lib/components/Input.svelte';
  import Wordmark from '../lib/components/Wordmark.svelte';
  import { session } from '../lib/stores/session.svelte';

  let email = $state('');
  let password = $state('');
  let busy = $state(false);
  let error = $state<string | null>(null);
  let emailEl: HTMLInputElement | null = $state(null);
  let pwEl: HTMLInputElement | null = $state(null);

  onMount(() => emailEl?.focus());

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (busy) return;
    error = null;
    busy = true;
    try {
      await session.login(email.trim(), password);
    } catch (err) {
      if (err instanceof ApiError && err.status === 429) {
        error = `Too many attempts. Try again in ${err.retryAfter ?? 60} seconds.`;
      } else if (err instanceof ApiError && (err.status === 401 || err.status === 422)) {
        error = "That email and password don't match. Check both and try again.";
      } else {
        error = "Couldn't reach the API. Check that it is running and try again.";
      }
      busy = false;
      await tick();
      pwEl?.focus();
      pwEl?.select();
      return;
    }
    busy = false;
  }
</script>

<main class="wrap">
  <div class="brand"><Wordmark size={20} /></div>
  <form class="card" aria-labelledby="signin-h" onsubmit={submit} novalidate>
    <h1 id="signin-h">Sign in to your fleet</h1>
    <Input label="Email" type="email" name="email" autocomplete="username" required bind:value={email} bind:el={emailEl} disabled={busy} size="lg" />
    <Input
      label="Password"
      type="password"
      name="password"
      autocomplete="current-password"
      required
      bind:value={password}
      bind:el={pwEl}
      disabled={busy}
      size="lg"
      invalid={!!error}
      describedby={error ? 'signin-err' : undefined}
    />
    {#if error}<p class="err" id="signin-err" role="alert">{error}</p>{/if}
    <Button type="submit" variant="primary" size="lg" full loading={busy}>{busy ? 'Signing in...' : 'Sign in'}</Button>
  </form>
  <p class="hint">Demo instance: <span class="mono">admin@muster.local</span> / <span class="mono">muster-demo</span></p>
</main>

<style>
  .wrap { min-height: 100%; display: flex; flex-direction: column; align-items: center; justify-content: center; padding: 32px 16px; gap: 20px; background: var(--bg); }
  .card { width: min(360px, 100%); background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-lg); padding: 24px; display: flex; flex-direction: column; gap: 14px; box-shadow: var(--shadow-1); }
  h1 { font-size: var(--text-lg); font-weight: 600; margin: 0 0 4px; }
  .err { color: var(--crit-fg); font-size: var(--text-xs); margin: -6px 0 0; }
  .hint { color: var(--fg-subtle-text); font-size: var(--text-xs); margin: 0; }
</style>
