<script lang="ts">
  // "About the scoring": the only place the model is named.
  let { class: cls = '' }: { class?: string } = $props();
</script>

<details class="group rounded-md border border-line bg-surface-2 px-3 py-2 text-sm {cls}">
  <summary class="cursor-pointer font-medium text-ink">About the scoring</summary>
  <div class="mt-2 flex flex-col gap-2 text-ink-2">
    <p>Your <strong class="text-ink">rating</strong> estimates how hard a question you can usually answer. It starts at 1000; right answers on hard questions move it up most, misses on easy ones move it down most. The ± shows how sure the estimate is, and it shrinks as you ride.</p>
    <p>Questions are picked to match your current rating, so every ride stays challenging. Harder questions come with a lower speed limit, giving you more time to read.</p>
    <p>Under the hood this is the Rasch model from educational testing. Points and streaks are just for fun; only right and wrong answers change your rating.</p>
  </div>
</details>
