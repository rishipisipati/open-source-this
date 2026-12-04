<script lang="ts">
  import { explain } from '../explain.svelte';
  import { statText } from '../format';
  import { toast } from '../toast.svelte';
  import Button from './Button.svelte';
  import Drawer from './Drawer.svelte';
  import Skeleton from './Skeleton.svelte';
  import StatusChip from './StatusChip.svelte';

  const t = $derived(explain.trace);

  function asText(): string {
    if (!t) return '';
    const lines = [
      `${t.label}: ${t.result === null ? 'undefined' : statText(t.key, t.result)}`,
      t.sentence,
      '',
      `Formula: ${t.formula}`,
      'Inputs:',
      ...t.inputs.map((i) => `  ${i.name} = ${i.value} (${i.source})`),
      'Steps:',
      ...t.steps.map((s, n) => `  ${n + 1}. ${s}`),
    ];
    if (t.caveats?.length) lines.push('Caveats:', ...t.caveats.map((c) => `  - ${c}`));
    return lines.join('\n');
  }
  async function copy() {
    try {
      await navigator.clipboard.writeText(asText());
      toast.success('Explanation copied.');
    } catch {
      toast.error('Could not copy. Select the text and copy it manually.');
    }
  }
</script>

<Drawer open={explain.open} title={t ? `Explain ${t.label}` : 'Explain'} width={420} onclose={() => explain.close()} testid="explain-panel">
  {#if explain.loading}
    <div class="flex flex-col gap-3" aria-busy="true" aria-label="Loading explanation">
      <Skeleton w="40%" h={36} /><Skeleton w="90%" /><Skeleton w="70%" /><Skeleton h={60} /><Skeleton w="80%" />
    </div>
  {:else if explain.error}
    <div role="alert" class="flex items-center gap-3 rounded-md border border-danger bg-danger-soft p-3 text-sm text-danger-fg">
      <span class="flex-1">Could not load the explanation.</span>
      <Button size="sm" onclick={() => explain.retry()}>Retry</Button>
    </div>
  {:else if t}
    <section aria-labelledby="ex-result" class="pb-4">
      <h3 id="ex-result" class="caps">Result</h3>
      <div class="mt-1 flex items-baseline gap-2">
        <span class="num text-4xl font-semibold text-fg">{t.result === null ? '—' : statText(t.key, t.result)}</span>
        {#if explain.estimated}<StatusChip tone="estimated">estimated</StatusChip>{/if}
      </div>
      <p class="mt-2 text-base text-fg">{t.sentence}</p>
    </section>
    <section class="border-t border-border py-4" aria-labelledby="ex-formula">
      <h3 id="ex-formula" class="caps">Formula</h3>
      <p class="mt-2 rounded-md bg-surface-2 px-3 py-2 font-mono text-sm break-words text-fg">{t.formula}</p>
    </section>
    <section class="border-t border-border py-4" aria-labelledby="ex-inputs">
      <h3 id="ex-inputs" class="caps">Inputs</h3>
      <table class="mt-2 w-full text-sm">
        <thead>
          <tr class="text-left text-2xs text-fg-muted uppercase"
            ><th scope="col" class="py-1 font-semibold">Name</th><th scope="col" class="py-1 text-right font-semibold">Value</th><th
              scope="col"
              class="py-1 pl-3 font-semibold">Source</th
            ></tr
          >
        </thead>
        <tbody>
          {#each t.inputs as i, n (n)}
            <tr class="border-t border-border align-top">
              <td class="py-1.5 text-fg">{i.name}</td>
              <td class="num py-1.5 text-right text-fg">{i.value}</td>
              <td class="py-1.5 pl-3 text-fg-muted">{i.source}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </section>
    <section class="border-t border-border py-4" aria-labelledby="ex-steps">
      <h3 id="ex-steps" class="caps">Steps</h3>
      <ol class="mt-2 flex list-decimal flex-col gap-1 pl-5 font-mono text-sm text-fg">
        {#each t.steps as s, n (n)}<li class="break-words">{s}</li>{/each}
      </ol>
    </section>
    {#if t.caveats?.length}
      <section class="border-t border-border py-4" aria-labelledby="ex-cav">
        <h3 id="ex-cav" class="caps">Caveats</h3>
        <ul class="mt-2 flex flex-col gap-1 text-sm text-warning-fg">
          {#each t.caveats as c, n (n)}<li>{c}</li>{/each}
        </ul>
      </section>
    {/if}
  {/if}
  {#snippet footer()}
    <Button icon="copy" onclick={copy} disabled={!t}>Copy as text</Button>
  {/snippet}
</Drawer>
