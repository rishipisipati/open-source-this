<script lang="ts">
  import Modal from '../components/Modal.svelte';
  import { engine } from '../lib/engine.svelte';
  import { APP_LABEL, num, range } from '../lib/format';
  import type { MatchSuggestion, PersonKey } from '../lib/protocol';
  let { match, onclose }: { match: MatchSuggestion; onclose: () => void } = $props();
  const who = (k: PersonKey) => engine.view?.people.data?.persons.find((p) => p.memberKeys.includes(k)) ?? null;
  const sides = $derived([
    { name: match.aName, app: APP_LABEL[match.aApp], p: who(match.a) },
    { name: match.bName, app: APP_LABEL[match.bApp], p: who(match.b) },
  ]);
  function decide(d: 'confirm' | 'reject') {
    engine.setMatch(match.a, match.b, d);
    onclose();
  }
</script>

<Modal title="Same person?" {onclose}>
  <ul class="grid gap-3">
    {#each sides as s, i (i)}
      <li>
        <bdi class="name serif text-lg">{s.name}</bdi> on {s.app}
        {#if s.p}<span class="block text-sm text-muted">{num(s.p.messages)} messages, {range(s.p.range)}</span>{/if}
      </li>
    {/each}
  </ul>
  <p class="mt-3 text-sm text-muted">
    {match.reason === 'same_name' ? 'Same name.' : match.reason === 'name_matches_username' ? 'The username matches the name.' : 'The names are similar.'}
    Nothing is merged until you say so.
  </p>
  {#snippet actions()}
    <button type="button" class="btn btn-secondary" onclick={() => decide('reject')}>Keep separate</button>
    <button type="button" class="btn btn-primary" onclick={() => decide('confirm')}>Same person</button>
  {/snippet}
</Modal>
