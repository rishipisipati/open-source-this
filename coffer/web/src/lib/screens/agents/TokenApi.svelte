<script lang="ts">
  import { onMount } from 'svelte';
  import type { Agent } from '../../api/types';
  import { session } from '../../session.svelte';
  import { toasts } from '../../toast.svelte';
  import { onKeys } from '../../keys';
  import Button from '../../components/ui/Button.svelte';

  let { agent }: { agent: Agent } = $props();
  const origin = $derived((session.meta?.public_origin ?? location.origin).replace(/\/$/, ''));
  const curl = $derived(
    `curl -X POST '${origin}/api/agent-api/search' \\\n  -H "Authorization: Bearer $COFFER_TOKEN" \\\n  -H 'Content-Type: application/json' \\\n  -d '{"query": "refund policy", "limit": 10}'`,
  );
  let copied = $state(false);

  async function copy() {
    try {
      await navigator.clipboard.writeText(curl);
      copied = true;
      toasts.show('Copied the curl snippet');
      setTimeout(() => (copied = false), 1500);
    } catch {
      toasts.error('Copy failed. Select the snippet and copy it manually.');
    }
  }
  onMount(() =>
    onKeys((e) => {
      if (e.key === 'c' && !e.metaKey && !e.ctrlKey && !e.altKey) {
        void copy();
        return true;
      }
      return false;
    }),
  );
</script>

<div class="flex max-w-3xl flex-col gap-4 p-5 text-sm">
  <p class="text-muted">
    LLM and MCP clients query Coffer as <strong class="text-ink">{agent.name}</strong> with its token
    (prefix <code class="font-mono text-ink">{agent.token_prefix}</code>). Results pass through the same Reach engine as the console:
    the owner's reach, inside the agent's scope, minus labels whose rule blocks agents. Every call writes a receipt.
  </p>
  <div class="relative rounded-md border border-line bg-sunken">
    <pre class="overflow-x-auto p-4 pr-24 font-mono text-xs leading-5 text-ink" data-testid="curl-snippet">{curl}</pre>
    <Button size="sm" class="absolute top-2 right-2" icon={copied ? 'check' : 'copy'} onclick={copy} kbd="c">{copied ? 'Copied' : 'Copy'}</Button>
  </div>
  <ul class="flex list-disc flex-col gap-1 pl-5 text-muted">
    <li>Set <code class="font-mono text-ink">COFFER_TOKEN</code> to the token shown when the agent was created. Coffer stores only its hash.</li>
    <li>The response lists <code class="font-mono text-ink">results</code> with snippets and a <code class="font-mono text-ink">withheld</code> count by reason; withheld files are never identified.</li>
    <li>Limit: 60 requests per minute per token. Over the limit the API answers 429 with <code class="font-mono text-ink">Retry-After</code>.</li>
    <li>For an MCP client, expose this call as a search tool whose input is the query and whose output is the JSON response.</li>
  </ul>
</div>
