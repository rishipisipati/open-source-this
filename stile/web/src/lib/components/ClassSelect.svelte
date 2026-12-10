<script lang="ts">
  import { classes } from '../stores/classes.svelte';
  import Select from './Select.svelte';

  // Class picker for teacher screens; the choice is shared and remembered (stores/classes).
</script>

{#if classes.list.length > 1}
  <Select
    label="Class"
    hideLabel
    class="w-40"
    options={classes.list.map((c) => ({ value: String(c.id), label: c.name }))}
    bind:value={() => String(classes.selected ?? ''), (v) => classes.select(Number(v))}
  />
{:else if classes.current}
  <span class="text-sm text-ink-2">{classes.current.name}</span>
{/if}
