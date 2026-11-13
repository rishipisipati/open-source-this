<script lang="ts">
  /**
   * Explainable computed number (flows F0.6). Click / Enter / Space / `e` opens Explain.
   * While its derivation is open it is `traced` (brass) and pulses once.
   */
  import { explain } from '../stores/explain.svelte';
  import type { ExplainTrace } from '../engine/types';

  interface Props {
    /** Formatted value as displayed. */
    value: string;
    /** Explain id (contract grammar). */
    id: string;
    /** Local trace builder (client engine). Omit for server-computed numbers. */
    build?: () => ExplainTrace | null;
    /** Accessible context, e.g. "Maya Okafor, fully diluted %". */
    context: string;
    /** Step id inside a local derivation: highlights when it feeds the open explanation. */
    step?: string;
    class?: string;
  }
  let { value, id, build, context, step, class: klass = '' }: Props = $props();
  let el: HTMLSpanElement | undefined = $state();

  const active = $derived(explain.isActive(id));
  const feeds = $derived(!!step && explain.isOpen && !active && !!explain.trace?.steps.some((s) => s.id === step));

  function open() {
    if (build) explain.showLocal(id, build, el ?? null);
    else void explain.showServer(id, el ?? null);
  }
</script>

<span
  bind:this={el}
  role="button"
  tabindex="0"
  class="explainable num {active || feeds ? 'is-traced' : ''} {active ? 'pulse' : ''} {klass}"
  aria-label="{value} {context}. Press Enter to explain."
  aria-haspopup="dialog"
  aria-controls="explain-panel"
  aria-pressed={active}
  title="Explain this number (E)"
  data-explain-id={id}
  onclick={(e) => {
    e.stopPropagation();
    open();
  }}
  onkeydown={(e) => {
    if (e.key === 'Enter' || e.key === ' ' || e.key === 'e' || e.key === 'E') {
      e.preventDefault();
      e.stopPropagation();
      open();
    }
  }}>{value}</span
>
