<script lang="ts">
  import type { ImportValidation } from '../api/types';
  import Badge from '../components/Badge.svelte';
  import { int, decimal } from '../format';
  // Server-validated preview: valid sample rows + per-row errors (at most 50 shown).
  let { v }: { v: ImportValidation } = $props();
  const label = (f: string) => (f === 'row' ? 'row' : f);
</script>

<div class="flex flex-col gap-3">
  <div class="flex flex-wrap items-center gap-2">
    <Badge tone="ok">{int(v.valid_rows)} valid</Badge>
    {#if v.error_rows > 0}<Badge tone="danger">{int(v.error_rows)} with errors</Badge>{/if}
    <Badge>{v.topics.length} {v.topics.length === 1 ? 'topic' : 'topics'}</Badge>
    <span class="text-xs text-ink-2">{v.format.toUpperCase()} · {int(v.total_rows)} rows</span>
  </div>
  {#if v.preview.length}
    <div class="overflow-x-auto rounded-md border border-line">
      <table class="u-table">
        <caption class="sr-only">First valid rows</caption>
        <thead><tr><th scope="col">Stem</th><th scope="col">Correct</th><th scope="col">Topic</th><th scope="col" class="r">Difficulty</th></tr></thead>
        <tbody>
          {#each v.preview as row (row.row)}
            <tr><td class="max-w-[260px] truncate">{row.stem}</td><td>{row.correct}: {row.options['ABCD'.indexOf(row.correct)]}</td><td>{row.topic ?? '-'}</td><td class="r num">{decimal(row.difficulty, 1)}</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
  {#if v.errors.length}
    <div class="overflow-x-auto rounded-md border border-danger/40">
      <table class="u-table">
        <caption class="sr-only">Rows that need fixes</caption>
        <thead><tr><th scope="col" class="r">Row</th><th scope="col">Field</th><th scope="col">Problem</th></tr></thead>
        <tbody>
          {#each v.errors as err, i (i)}
            <tr><td class="r num">{err.row}</td><td>{label(err.field)}</td><td>Row {err.row}, {label(err.field)}: {err.message}</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
    {#if v.errors_more > 0}<p class="text-xs text-ink-2">and {v.errors_more} more</p>{/if}
  {/if}
</div>
