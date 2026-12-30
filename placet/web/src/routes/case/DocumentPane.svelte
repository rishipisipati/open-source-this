<script lang="ts">
  import { tick } from 'svelte';
  import type { CaseState } from './state.svelte';
  import Tabs from '../../lib/components/Tabs.svelte';
  import Kbd from '../../lib/components/Kbd.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import { LOCALE, TIME_ZONE } from '../../lib/format';

  // Document pane: tabs per document, the note on "paper" with evidence spans as <mark>s.
  // Offsets are UTF-16 code units (JS string indices). Criterion numbers are drawn with CSS
  // (::after), so the page's text content is exactly the document text and DOM ranges map 1:1.
  let { s }: { s: CaseState } = $props();

  let pageEl: HTMLElement | null = $state(null);
  let selMode = $state(false);
  let anchor = 0;
  let focusIdx = 0;

  const dateFmt = new Intl.DateTimeFormat(LOCALE, { month: 'short', day: 'numeric', timeZone: TIME_ZONE });
  const tabs = $derived(
    (s.detail?.documents ?? []).map((d, i) => ({ value: String(i), label: d.title, meta: dateFmt.format(new Date(d.document_date)) })),
  );

  interface Mark {
    start: number;
    end: number;
    key: string;
    n: number;
    cls: string;
  }
  interface Seg {
    start: number;
    end: number;
    mark: Mark | null;
    last: boolean;
    active: boolean;
  }

  const marks = $derived.by(() => {
    const d = s.doc;
    if (!d || !s.shown) return [] as Mark[];
    const out: Mark[] = [];
    for (const c of s.shown.criteria) {
      for (const f of c.findings) {
        if (f.document_id !== d.id || f.end <= f.start) continue;
        const cls =
          f.kind === 'reviewer' ? 'hl-att' : f.kind === 'negated' || c.engine_status === 'not_met' ? 'hl-not' : 'hl-met';
        out.push({ start: f.start, end: f.end, key: c.key, n: c.number, cls });
      }
    }
    return out;
  });

  const segments = $derived.by(() => {
    const d = s.doc;
    if (!d) return [] as Seg[];
    const len = d.text.length;
    const a = s.active && s.active.docId === d.id ? s.active : null;
    const cuts = new Set<number>([0, len]);
    for (const m of marks) {
      cuts.add(Math.min(m.start, len));
      cuts.add(Math.min(m.end, len));
    }
    const pts = [...cuts].sort((x, y) => x - y);
    const out: Seg[] = [];
    for (let i = 0; i < pts.length - 1; i++) {
      const st = pts[i] as number;
      const en = pts[i + 1] as number;
      if (en <= st) continue;
      // innermost covering span wins; the focused span wins over all
      let best: Mark | null = null;
      for (const m of marks) {
        if (m.start <= st && m.end >= en) {
          const isActive = a && m.start === a.start && m.end === a.end;
          if (isActive) {
            best = m;
            break;
          }
          if (!best || m.end - m.start < best.end - best.start) best = m;
        }
      }
      const isActive = Boolean(best && a && best.start === a.start && best.end === a.end);
      out.push({ start: st, end: en, mark: best, last: best ? best.end === en : false, active: isActive });
    }
    return out;
  });

  // Scroll the focused span into view.
  $effect(() => {
    const a = s.active;
    if (!a || !pageEl) return;
    void tick().then(() => {
      const el = pageEl?.querySelector<HTMLElement>('mark.hl-active');
      const reduce = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
      el?.scrollIntoView({ block: 'center', behavior: reduce ? 'auto' : 'smooth' });
    });
  });

  function offsetOf(node: Node, offset: number): number | null {
    if (!pageEl || !pageEl.contains(node)) return null;
    const r = document.createRange();
    r.setStart(pageEl, 0);
    r.setEnd(node, offset);
    return r.toString().length;
  }

  /** DOM range for [start, end) of the page text. */
  function rangeFor(start: number, end: number): Range | null {
    if (!pageEl) return null;
    const w = document.createTreeWalker(pageEl, NodeFilter.SHOW_TEXT);
    const r = document.createRange();
    let pos = 0;
    let started = false;
    for (let n = w.nextNode(); n; n = w.nextNode()) {
      const l = (n as Text).length;
      if (!started && start <= pos + l) {
        r.setStart(n, start - pos);
        started = true;
      }
      if (started && end <= pos + l) {
        r.setEnd(n, end - pos);
        return r;
      }
      pos += l;
    }
    return null;
  }

  function readSelection() {
    const d = s.doc;
    const sel = window.getSelection();
    if (!d || !s.editable || !sel || sel.rangeCount === 0 || sel.isCollapsed) {
      if (!selMode) s.setPending(null);
      return;
    }
    const r = sel.getRangeAt(0);
    let a = offsetOf(r.startContainer, r.startOffset);
    let b = offsetOf(r.endContainer, r.endOffset);
    if (a == null || b == null) {
      s.setPending(null);
      return;
    }
    // trim surrounding whitespace
    while (a < b && /\s/.test(d.text[a] ?? '')) a++;
    while (b > a && /\s/.test(d.text[b - 1] ?? '')) b--;
    if (b <= a) {
      s.setPending(null);
      return;
    }
    const rect = r.getBoundingClientRect();
    s.setPending({ docId: d.id, start: a, end: b, x: rect.left, y: rect.bottom });
  }

  // Sentence boundaries for keyboard select mode (UI navigation only).
  const sentences = $derived.by(() => {
    const t = s.doc?.text ?? '';
    const out: { start: number; end: number }[] = [];
    const re = /[^.!?\n]+[.!?]*/g;
    for (let m = re.exec(t); m; m = re.exec(t)) {
      let st = m.index;
      let en = m.index + m[0].length;
      while (st < en && /\s/.test(t[st] ?? '')) st++;
      while (en > st && /\s/.test(t[en - 1] ?? '')) en--;
      if (en > st) out.push({ start: st, end: en });
    }
    return out;
  });

  function applySentences() {
    const d = s.doc;
    const lo = sentences[Math.min(anchor, focusIdx)];
    const hi = sentences[Math.max(anchor, focusIdx)];
    if (!d || !lo || !hi) return;
    const r = rangeFor(lo.start, hi.end);
    if (!r) return;
    const sel = window.getSelection();
    sel?.removeAllRanges();
    sel?.addRange(r);
    const rect = r.getBoundingClientRect();
    s.setPending({ docId: d.id, start: lo.start, end: hi.end, x: rect.left, y: rect.bottom });
    const node = r.startContainer.parentElement;
    node?.scrollIntoView({ block: 'nearest' });
  }

  export function enterSelectMode() {
    if (!s.editable || !sentences.length) return;
    selMode = true;
    anchor = focusIdx = 0;
    applySentences();
  }
  export function exitSelectMode(): boolean {
    if (!selMode) return false;
    selMode = false;
    return true;
  }
  /** Arrow keys in select mode. Returns true when handled. */
  export function selectKey(e: KeyboardEvent): boolean {
    if (!selMode) return false;
    const step = e.key === 'ArrowDown' || e.key === 'ArrowRight' ? 1 : e.key === 'ArrowUp' || e.key === 'ArrowLeft' ? -1 : 0;
    if (!step) return false;
    const n = sentences.length;
    focusIdx = Math.max(0, Math.min(n - 1, focusIdx + step));
    if (!e.shiftKey) anchor = focusIdx;
    applySentences();
    return true;
  }

  function onPageClick(e: MouseEvent) {
    const sel = window.getSelection();
    if (sel && !sel.isCollapsed) return;
    const m = (e.target as HTMLElement).closest('mark');
    if (!m) return;
    const key = m.dataset.k;
    if (key) {
      s.focusedKey = key;
      s.active = { docId: s.doc?.id ?? 0, start: Number(m.dataset.s), end: Number(m.dataset.e) };
    }
  }

  function onDragStart(e: DragEvent) {
    if (!s.pending || !e.dataTransfer) return;
    e.dataTransfer.effectAllowed = 'copy';
    e.dataTransfer.setData('text/plain', s.doc?.text.slice(s.pending.start, s.pending.end) ?? '');
    s.dragging = true;
  }

  // Close the assign menu when its anchor scrolls away.
  function onScroll() {
    if (s.pending && !selMode && !s.dragging) {
      const sel = window.getSelection();
      if (sel && sel.rangeCount) {
        const rect = sel.getRangeAt(0).getBoundingClientRect();
        s.pending = { ...s.pending, x: rect.left, y: rect.bottom };
      }
    }
  }

  const menuPos = $derived.by(() => {
    const p = s.pending;
    if (!p) return '';
    const w = 340;
    const left = Math.max(8, Math.min(p.x, window.innerWidth - w - 8));
    const top = Math.min(p.y + 8, window.innerHeight - 64 - 40 - Math.min(9, s.leaves.length) * 28);
    return `left:${left}px;top:${Math.max(56, top)}px;width:${w}px`;
  });
</script>

<svelte:document onselectionchange={() => {
  if (!selMode && !s.dragging) {
    const sel = window.getSelection();
    if (s.pending && (!sel || sel.isCollapsed)) s.setPending(null);
  }
}} />

<section aria-label="Documents" class="flex min-h-0 min-w-0 flex-1 flex-col">
  {#if !s.detail || s.detail.documents.length === 0}
    <div class="p-6"><EmptyState message="This request has no documents. Request information from the provider." /></div>
  {:else}
    <div class="shrink-0 px-6 pt-3">
      <Tabs
        label="Documents"
        idPrefix="doc"
        {tabs}
        bind:value={() => String(s.docIndex), (v) => {
          s.docIndex = Number(v);
          s.clearSelection();
        }}
      />
    </div>
    <div class="flex min-h-0 flex-1 flex-col overflow-y-auto px-6 pt-4" onscroll={onScroll}>
      {#if s.doc}
        {#if selMode}
          <p class="mb-2 text-xs text-ink-2" role="status">
            Select mode: <Kbd>↑</Kbd> <Kbd>↓</Kbd> move by sentence, <Kbd>Shift</Kbd> extends, a number assigns, <Kbd>Esc</Kbd> exits.
          </p>
        {/if}
        <div
          bind:this={pageEl}
          id="doc-panel-{s.docIndex}"
          role="tabpanel"
          tabindex="0"
          aria-labelledby="doc-tab-{s.docIndex}"
          class="u-page flex-1"
          data-testid="document"
          onmouseup={() => setTimeout(readSelection, 0)}
          onkeyup={(e) => {
            if (e.shiftKey) readSelection();
          }}
          onclick={onPageClick}
          ondragstart={onDragStart}
          ondragend={() => {
            s.dragging = false;
            s.dropKey = null;
          }}
        >{#each segments as g (g.start)}{#if g.mark}<mark class="{g.mark.cls} {g.active ? 'hl-active' : ''}" data-k={g.mark.key} data-s={g.mark.start} data-e={g.mark.end} data-n={g.mark.n} data-cont={g.last ? undefined : ''} aria-label="Evidence for criterion {g.mark.n}">{s.doc.text.slice(g.start, g.end)}</mark>{:else}{s.doc.text.slice(g.start, g.end)}{/if}{/each}</div>
      {/if}
    </div>
  {/if}
</section>

{#if s.pending && s.editable && !s.dragging}
  <div class="u-menu fixed z-40" style={menuPos} role="menu" aria-label="Assign to criterion" tabindex="-1" onmouseleave={() => s.requestPreview(null)}>
    <p class="px-2 py-1 text-xs font-semibold text-ink-2">Assign to criterion</p>
    {#each s.leaves as c (c.key)}
      <button
        type="button"
        role="menuitem"
        tabindex="-1"
        onmousedown={(e) => e.preventDefault()}
        onclick={() => s.attach(c.key)}
        onmouseenter={() => s.pending && s.requestPreview({ attach: { key: c.key, span: s.pending } })}
      >
        {#if c.number <= 9}<Kbd>{c.number}</Kbd>{:else}<span class="num w-[18px] text-center text-xs text-ink-3">{c.number}</span>{/if}
        <span class="truncate">{s.leafText.get(c.key) ?? c.key}</span>
      </button>
    {/each}
  </div>
{/if}
