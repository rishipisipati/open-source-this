<script lang="ts">
  import { api, unwrap, type S } from '../api/client';
  import { session } from '../state/session.svelte';
  import { toasts } from '../state/toasts.svelte';
  import { sha7, num, relative } from '../format';
  import Button from '../ui/Button.svelte';
  import Icon from '../ui/Icon.svelte';

  let { project, onfirst }: { project: S['Project'] | null; onfirst: () => void } = $props();
  let token = $state<S['CreatedIngestToken'] | null>(null);
  let creating = $state(false);
  let tab = $state<'curl' | 'gha'>('curl');
  let tokenError = $state<string | null>(null);
  const slug = $derived(session.slug);

  const curl = $derived(`curl -X POST "$HEISEN_URL/api/v1/projects/${slug}/runs" \\
  -H "Authorization: Bearer $HEISEN_TOKEN" \\
  -H "X-Heisen-Sha: $GITHUB_SHA" -H "X-Heisen-Branch: $GITHUB_REF_NAME" \\
  -H "X-Heisen-Run-Id: $GITHUB_RUN_ID" -H "X-Heisen-Attempt: $GITHUB_RUN_ATTEMPT" \\
  -H "Content-Type: application/xml" --data-binary @junit.xml`);
  const gha = $derived(`- name: Upload test results to Heisen
  if: always()
  run: >
    curl -fsS -X POST "\${{ vars.HEISEN_URL }}/api/v1/projects/${slug}/runs"
    -H "Authorization: Bearer \${{ secrets.HEISEN_TOKEN }}"
    -H "X-Heisen-Sha: \${{ github.sha }}" -H "X-Heisen-Branch: \${{ github.head_ref || github.ref_name }}"
    -H "X-Heisen-Run-Id: \${{ github.run_id }}" -H "X-Heisen-Attempt: \${{ github.run_attempt }}"
    -H "Content-Type: application/xml" --data-binary @junit.xml`);

  async function create() {
    creating = true;
    tokenError = null;
    try {
      token = await unwrap(api.POST('/api/v1/projects/{p}/ingest-tokens', { params: { path: { p: slug } } }));
    } catch {
      tokenError = "Couldn't create a token. Retry.";
    } finally {
      creating = false;
    }
  }
  async function copy(text: string, what: string) {
    try {
      await navigator.clipboard.writeText(text);
      toasts.push(`Copied ${what}.`);
    } catch {
      toasts.error("Couldn't copy to the clipboard. Select the text instead.");
    }
  }

  // Step 3: poll every 5 s until the first run arrives.
  $effect(() => {
    const timer = setInterval(async () => {
      try {
        const r = await unwrap(
          api.GET('/api/v1/projects/{p}/runs', { params: { path: { p: slug }, query: { limit: 1 } } }),
        );
        const first = r.items[0];
        if (first) {
          clearInterval(timer);
          toasts.push(`First run received: ${sha7(first.sha)}, ${num(first.tests)} tests.`);
          onfirst();
        }
      } catch {
        /* keep waiting */
      }
    }, 5000);
    return () => clearInterval(timer);
  });
  const existing = $derived(project?.ingest_tokens ?? []);
</script>

<div class="mx-auto max-w-[760px] px-5 py-8 max-sm:px-4">
  <h2 class="text-lg font-semibold">No runs yet. Send your first JUnit report.</h2>
  <p class="mt-1 text-sm text-muted">
    Three steps. Your CI posts JUnit XML after each run; Heisen does the rest.
  </p>

  <ol class="mt-6 space-y-6">
    <li class="step">
      <span class="num mono" aria-hidden="true">1</span>
      <div class="min-w-0 flex-1">
        <h3 class="text-sm font-semibold">Create a token</h3>
        {#if token}
          <div class="mt-2 flex items-center gap-2">
            <code class="codeblock min-w-0 flex-1 py-2" aria-label="Ingest token">{token.token}</code>
            <Button onclick={() => copy(token!.token, 'the token')}>
              <Icon name="copy" size={14} />Copy
            </Button>
          </div>
          <p class="help mt-1">
            Shown once. Store it as a CI secret named <span class="mono">HEISEN_TOKEN</span>.
          </p>
        {:else}
          <p class="mt-1 text-sm text-muted">
            A per-project ingest token lets CI upload results.
            {#if existing.length}Existing:
              {#each existing as t, i (t.id)}<span class="mono">{t.prefix}…</span> (used {relative(
                  t.last_used_at,
                )}){i < existing.length - 1 ? ', ' : ''}{/each}.
            {/if}
          </p>
          <Button variant="primary" class="mt-2" loading={creating} onclick={create}>
            Create ingest token
          </Button>
          {#if tokenError}<p class="err mt-1" role="alert">{tokenError}</p>{/if}
        {/if}
      </div>
    </li>
    <li class="step">
      <span class="num mono" aria-hidden="true">2</span>
      <div class="min-w-0 flex-1">
        <h3 class="text-sm font-semibold">Upload after every test run</h3>
        <div class="mt-2 flex items-center justify-between gap-2">
          <div class="seg" role="tablist" aria-label="Snippet">
            <button
              role="tab"
              id="tab-curl"
              aria-selected={tab === 'curl'}
              aria-controls="snip"
              tabindex={tab === 'curl' ? 0 : -1}
              onclick={() => (tab = 'curl')}
              onkeydown={(e) =>
                (e.key === 'ArrowRight' || e.key === 'ArrowLeft') &&
                ((tab = 'gha'), document.getElementById('tab-gha')?.focus())}
            >
              curl
            </button>
            <button
              role="tab"
              id="tab-gha"
              aria-selected={tab === 'gha'}
              aria-controls="snip"
              tabindex={tab === 'gha' ? 0 : -1}
              onclick={() => (tab = 'gha')}
              onkeydown={(e) =>
                (e.key === 'ArrowRight' || e.key === 'ArrowLeft') &&
                ((tab = 'curl'), document.getElementById('tab-curl')?.focus())}
            >
              GitHub Actions
            </button>
          </div>
          <Button size="sm" onclick={() => copy(tab === 'curl' ? curl : gha, 'the snippet')}>
            <Icon name="copy" size={14} />Copy
          </Button>
        </div>
        <div id="snip" role="tabpanel" aria-labelledby="tab-{tab}" tabindex="0" class="mt-2">
          <pre class="codeblock">{tab === 'curl' ? curl : gha}</pre>
        </div>
        <p class="help mt-1.5">
          Max body 10 MB. JUnit, Jest, pytest, Playwright, cargo2junit. Retries: same run id, next attempt.
        </p>
      </div>
    </li>
    <li class="step">
      <span class="num mono" aria-hidden="true">3</span>
      <div class="min-w-0 flex-1">
        <h3 class="text-sm font-semibold">Run your pipeline</h3>
        <p class="mt-1 flex items-center gap-2 text-sm text-muted" role="status">
          <span class="pulse-dot" aria-hidden="true"></span> Waiting for the first run…
        </p>
      </div>
    </li>
  </ol>
</div>

<style>
  .step {
    display: flex;
    gap: 14px;
  }
  .num {
    flex-shrink: 0;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 999px;
    background: var(--h-accent-soft);
    color: var(--h-accent);
    font-size: 12px;
    font-weight: 600;
  }
</style>
