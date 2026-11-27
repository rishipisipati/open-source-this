<script lang="ts" module>
  import type { NodeType } from '../api/types';
  /** Literal class names so Tailwind picks them up. */
  export const NODE_FG: Record<NodeType, string> = {
    entry: 'text-node-entry', message: 'text-node-message', delay: 'text-node-delay', split: 'text-node-split',
    wait: 'text-node-wait', holdout: 'text-node-holdout', exit: 'text-node-exit',
  };
  export const NODE_BG: Record<NodeType, string> = {
    entry: 'bg-node-entry-soft', message: 'bg-node-message-soft', delay: 'bg-node-delay-soft', split: 'bg-node-split-soft',
    wait: 'bg-node-wait-soft', holdout: 'bg-node-holdout-soft', exit: 'bg-node-exit-soft',
  };
</script>

<script lang="ts">
  // Icon chip per node type (distinct glyph, so colour is never the only cue).
  let { type, size = 18 }: { type: NodeType; size?: number } = $props();
</script>

<span class="grid shrink-0 place-items-center rounded-sm {NODE_BG[type]} {NODE_FG[type]}" style="width:{size}px;height:{size}px" aria-hidden="true">
  <svg width={size - 6} height={size - 6} viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
    {#if type === 'entry'}<path d="M2 8h10M8 4l4 4-4 4" />
    {:else if type === 'message'}<rect x="2" y="3.5" width="12" height="9" rx="1.5" /><path d="M2.5 4.5 8 9l5.5-4.5" />
    {:else if type === 'delay'}<circle cx="8" cy="8" r="6" /><path d="M8 4.5V8l2.5 1.5" />
    {:else if type === 'split'}<path d="M2 8h5M7 8c2 0 3-4 7-4M7 8c2 0 3 4 7 4" />
    {:else if type === 'wait'}<path d="M12 3H4l4.5 5L4 13h8" />
    {:else if type === 'holdout'}<circle cx="8" cy="8" r="6" /><path d="M8 2v12M8 8h6" />
    {:else}<path d="M6 3H3v10h3M9 5l3 3-3 3M12 8H6" />{/if}
  </svg>
</span>
