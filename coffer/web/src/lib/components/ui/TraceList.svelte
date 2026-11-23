<script lang="ts">
  import type { TraceStep } from '../../api/types';

  let { steps }: { steps: TraceStep[] } = $props();

  function glyph(s: TraceStep): { text: string; cls: string } {
    switch (s.kind) {
      case 'grant':
        return { text: 'G', cls: 'bg-accent text-on-accent' };
      case 'inherited':
        return { text: '↓', cls: 'bg-sunken text-ink border border-line-strong' };
      case 'label_rule':
        return { text: '⛉', cls: 'bg-blocked-bg text-blocked border border-blocked' };
      case 'agent_scope':
        return { text: '○', cls: 'bg-sunken text-ink border border-line-strong' };
      case 'membership':
        return { text: 'M', cls: 'bg-info-soft text-info' };
      case 'owner':
        return { text: 'O', cls: 'bg-info-soft text-info' };
      default:
        return s.blocked ? { text: '×', cls: 'bg-danger-soft text-danger' } : { text: '✓', cls: 'bg-success-soft text-success' };
    }
  }
</script>

<ol class="flex flex-col">
  {#each steps as s, i (i)}
    {@const g = glyph(s)}
    {@const last = i === steps.length - 1}
    <li class="relative flex gap-3 pb-3 {s.blocked && s.kind !== 'result' ? 'pl-2' : ''}">
      {#if s.blocked && s.kind !== 'result'}<span class="hatch-blocked absolute top-0 bottom-3 left-0 w-1 rounded-xs" aria-hidden="true"></span>{/if}
      {#if !last}<span class="absolute top-5 bottom-0 w-px bg-line-strong {s.blocked && s.kind !== 'result' ? 'left-4.5' : 'left-2.5'}" aria-hidden="true"></span>{/if}
      <span class="relative z-10 flex size-5 shrink-0 items-center justify-center rounded-pill text-2xs font-bold {g.cls}" aria-hidden="true">{g.text}</span>
      <div class="min-w-0 flex-1">
        <p class="text-sm font-semibold {last ? (s.blocked ? 'text-danger' : 'text-success') : s.kind === 'label_rule' ? 'text-blocked' : 'text-ink'}">
          {s.title}
        </p>
        <p class="text-xs text-muted">{s.detail}</p>
      </div>
    </li>
  {/each}
</ol>
