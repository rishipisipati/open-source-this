<script lang="ts">
  import Self from './TreeView.svelte';
  import type { CriteriaNode, Matcher } from '../../lib/api/types';
  import { groupRuleLabel } from '../../lib/labels';

  // Read-only criteria tree (published version, or nurses' view).
  let { node, depth = 0 }: { node: CriteriaNode; depth?: number } = $props();

  const CMP = { gte: 'at least', gt: 'above', lte: 'at most', lt: 'below' } as const;
  function describe(m: Matcher): string {
    switch (m.kind) {
      case 'phrase':
        return `Phrase ${m.expect === 'present' ? 'present' : 'absent'}: ${m.phrases.join(', ')}`;
      case 'number':
        return `Number: ${m.labels.join(', ')} ${CMP[m.comparator]} ${m.value}${m.unit ? ` ${m.unit}` : ''}`;
      case 'duration':
        return `Duration: ${m.phrases.join(', ')} for ${m.min} ${m.unit} or more`;
      case 'recency':
        return `Recency: ${m.phrases.join(', ')} within ${m.within_months} months`;
      case 'code':
        return `Code: ${m.system === 'icd10' ? 'ICD-10' : 'CPT'} starting with ${m.prefixes.join(', ')}`;
    }
  }
</script>

{#if node.type === 'group'}
  <li role="treeitem" aria-level={depth + 1} aria-expanded="true" aria-selected="false" class="list-none">
    <div class="border-b border-line-strong py-1.5 font-semibold" style="padding-left: {depth * 16}px">{groupRuleLabel(node.rule, node.n)}</div>
    <ul role="group">
      {#each node.children as c (c.key)}<Self node={c} depth={depth + 1} />{/each}
    </ul>
  </li>
{:else}
  <li role="treeitem" aria-level={depth + 1} aria-selected="false" class="list-none border-b border-line py-2" style="padding-left: {(depth - 1) * 16}px">
    <p class="font-medium">{node.text}</p>
    <p class="text-xs text-ink-2">{describe(node.matcher)}</p>
  </li>
{/if}
