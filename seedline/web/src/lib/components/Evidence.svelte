<script lang="ts">
  import type { ConditionResult } from '../api/client';
  import { resultText } from '../rules/fields';
  /** Explanation chips, one per condition: actual vs threshold. */
  let { conditions, highlightChanged = false }: { conditions: ConditionResult[]; highlightChanged?: boolean } = $props();
</script>

<ul class="flex flex-wrap gap-1.5" aria-label="Conditions">
  {#each conditions as c, i (i)}
    <li
      class="chip {c.passed ? 'chip-ok' : 'chip-fail'} {highlightChanged && c.changed_by_draft ? 'chip-new' : ''}"
      title={highlightChanged && c.changed_by_draft ? 'Result differs because of this draft' : undefined}
    >
      <span class="sr-only">{c.passed ? 'Passed: ' : 'Failed: '}</span>{resultText(c)}{#if highlightChanged && c.changed_by_draft}<span class="sr-only"> (changed by draft)</span>{/if}
    </li>
  {/each}
</ul>
