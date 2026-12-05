<script lang="ts">
  import katex from 'katex';
  // Typeset preview of the API's `latex` (never parsed or evaluated here). aria-hidden: the
  // plain-text input is the accessible text. Long previews scroll sideways (trackpad, Shift+wheel
  // or the thin hover scrollbar) and fade at the clipped edge instead of cutting a glyph in half.
  let { latex, class: cls = '' }: { latex: string; class?: string } = $props();
  const html = $derived.by(() => {
    try {
      return katex.renderToString(latex, { throwOnError: false, output: 'html', strict: 'ignore', trust: false });
    } catch {
      return '';
    }
  });

  let el: HTMLDivElement | null = $state(null);
  let fadeStart = $state(false);
  let fadeEnd = $state(false);
  function measure() {
    if (!el) return;
    const max = el.scrollWidth - el.clientWidth;
    fadeStart = el.scrollLeft > 1;
    fadeEnd = max > 1 && el.scrollLeft < max - 1;
  }
  $effect(() => {
    void html;
    if (!el) return;
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  });
</script>

<!-- eslint-disable svelte/no-at-html-tags -- KaTeX output with trust:false (no raw HTML or links) -->
<div
  bind:this={el}
  class="latex {cls}"
  data-fade={fadeStart && fadeEnd ? 'both' : fadeStart ? 'start' : fadeEnd ? 'end' : undefined}
  aria-hidden="true"
  onscroll={measure}
>{@html html}</div>
<!-- eslint-enable svelte/no-at-html-tags -->

<style>
  .latex {
    font-size: 15px;
    color: var(--u-ink-2);
    line-height: 22px;
    white-space: nowrap;
    overflow-x: auto;
    overflow-y: hidden;
    overscroll-behavior-x: contain;
    /* thin and invisible until hover; the height it takes is constant, so no layout shift */
    scrollbar-width: thin;
    scrollbar-color: transparent transparent;
    --fade: 24px;
  }
  .latex:hover {
    scrollbar-color: var(--u-line-strong) transparent;
  }
  .latex[data-fade='end'] {
    mask-image: linear-gradient(to right, var(--u-ink) calc(100% - var(--fade)), transparent);
  }
  .latex[data-fade='start'] {
    mask-image: linear-gradient(to left, var(--u-ink) calc(100% - var(--fade)), transparent);
  }
  .latex[data-fade='both'] {
    mask-image: linear-gradient(to right, transparent, var(--u-ink) var(--fade), var(--u-ink) calc(100% - var(--fade)), transparent);
  }
  .latex :global(.katex) {
    font-size: 1em;
  }
</style>
