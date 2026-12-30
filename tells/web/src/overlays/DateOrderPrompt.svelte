<script lang="ts">
  import Modal from '../components/Modal.svelte';
  import { engine } from '../lib/engine.svelte';
  import type { DateOrder, Prompts } from '../lib/protocol';
  let { prompt }: { prompt: Prompts['dateOrder'][number] } = $props();
  let order = $state<DateOrder>('dmy');
  const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
  const ex = $derived(prompt.examples[0] ?? '');
  function read(o: DateOrder): string {
    const parts = ex.split(/[./-]/).map(Number);
    const [a, b, c] = [parts[0] ?? 0, parts[1] ?? 0, parts[2] ?? 0];
    const [d, m] = o === 'dmy' ? [a, b] : [b, a];
    const y = c < 100 ? 2000 + c : c;
    return MONTHS[m - 1] ? `${d} ${MONTHS[m - 1]} ${y}` : ex;
  }
</script>

<Modal title="Is the day or the month first?" onclose={() => engine.setDateOrder(prompt.fileId, order)}>
  <form id="order-form" onsubmit={(e) => { e.preventDefault(); engine.setDateOrder(prompt.fileId, order); }}>
    <p class="text-sm"><span class="tnum">{ex}</span> in <bdi>{prompt.label}</bdi> could be either.</p>
    <fieldset class="mt-4 grid gap-2">
      <legend class="sr-only">Date order</legend>
      <label class="flex items-center gap-3"><input type="radio" autocomplete="off" name="order" value="dmy" bind:group={order} />{read('dmy')} (day first)</label>
      <label class="flex items-center gap-3"><input type="radio" autocomplete="off" name="order" value="mdy" bind:group={order} />{read('mdy')} (month first)</label>
    </fieldset>
  </form>
  {#snippet actions()}
    <button type="submit" form="order-form" class="btn btn-primary">Use this order</button>
  {/snippet}
</Modal>
