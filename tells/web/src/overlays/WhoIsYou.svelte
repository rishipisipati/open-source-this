<script lang="ts">
  import Modal from '../components/Modal.svelte';
  import { engine } from '../lib/engine.svelte';
  import { num } from '../lib/format';
  import type { Prompts } from '../lib/protocol';
  import { ui } from '../lib/ui.svelte';
  let { prompts, hideNames }: { prompts: Prompts['whoIsYou']; hideNames: boolean } = $props();
  const p = $derived(prompts[0]!);
  let picked = $state<string | null>(null);
  let error = $state(false);
  $effect(() => {
    picked = p.suggested;
    error = false;
  });
  function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!picked) {
      error = true;
      return;
    }
    engine.setMe(p.threadKey, picked);
  }
</script>

<Modal title="Which one is you?" onclose={() => (ui.whoIsYouOpen = false)}>
  <form id="who-form" onsubmit={submit}>
    <p class="text-sm">
      WhatsApp files do not say who exported them. Pick your name in <bdi class="font-semibold">{p.label}</bdi>.
    </p>
    {#if prompts.length > 1}<p class="mt-1 text-xs text-muted">{prompts.length} chats to go.</p>{/if}
    {#if hideNames}<p class="mt-3 text-sm">Names are hidden. Turn off Hide names to see real names.</p>{/if}
    <fieldset class="mt-4" aria-describedby={error ? 'who-error' : undefined}>
      <legend class="sr-only">People in this chat</legend>
      <div class="grid gap-1">
        {#each p.participants as person (person.personKey)}
          <label class="choice">
            <input type="radio" autocomplete="off" name="who" value={person.personKey} bind:group={picked} />
            <bdi>{person.name}</bdi>
            <span class="ml-auto text-xs text-muted tnum">{num(person.messages)} messages</span>
          </label>
        {/each}
      </div>
    </fieldset>
    {#if error}<p id="who-error" class="mt-2 text-sm text-danger">Pick a name or skip this chat.</p>{/if}
  </form>
  {#snippet actions()}
    <button type="button" class="btn btn-secondary" onclick={() => engine.setMe(p.threadKey, null)}>Skip this chat</button>
    <button type="submit" form="who-form" class="btn btn-primary">That's me</button>
  {/snippet}
</Modal>

<style>
  .choice {
    display: flex; align-items: center; gap: 0.75rem; min-height: 2.5rem; padding: 0.25rem 0.5rem;
    border-radius: var(--radius-md);
  }
  .choice:hover { background: var(--color-paper); }
  .choice input { accent-color: var(--color-ink); width: 1.1rem; height: 1.1rem; }
</style>
