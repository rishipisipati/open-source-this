<script lang="ts">
  // A feature the data does not support: say what is missing and which export adds it.
  import type { Missing } from '../lib/protocol';
  import { needsPhrase } from '../lib/format';
  import { ui } from '../lib/ui.svelte';
  let { missing, text = null }: { missing: Missing | null; text?: string | null } = $props();
  const REASON: Record<string, string> = {
    no_messages: 'No message times yet.',
    no_one_to_one: 'No one-to-one chats found.',
    who_is_you_pending: 'Pick your name in the WhatsApp chats first.',
    need_two_channels: 'Only one app is loaded, so there is nothing to compare.',
    no_meta_inferences: "These files do not include Meta's guesses.",
    no_likes_or_follows: "Meta's list is here, but no likes or follows to compare it with.",
    no_view_data: 'No view data.',
    no_own_messages: 'None of your own messages are here.',
  };
</script>

<div class="mt-8 max-w-[40rem]">
  <p class="serif text-xl">{text ?? (missing ? REASON[missing.reason] : 'Not enough data yet.')}</p>
  {#if missing && missing.reason === 'who_is_you_pending'}
    <button type="button" class="btn btn-secondary mt-4" onclick={() => (ui.whoIsYouOpen = true)}>Which one is you?</button>
  {:else if missing && missing.needs.length > 0}
    <p class="mt-2">{needsPhrase(missing.needs).replace(/^./, (c) => c.toUpperCase())} would add it.</p>
    <button type="button" class="btn btn-secondary mt-4" onclick={() => ui.go('coverage')}>Add files</button>
  {/if}
</div>
