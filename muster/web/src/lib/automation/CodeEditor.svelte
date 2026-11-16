<script lang="ts">
  let { value = $bindable(''), label, id = 'code' }: { value?: string; label: string; id?: string } = $props();
  let gutter: HTMLDivElement | null = $state(null);
  const lines = $derived(Math.max(1, value.split('\n').length));
</script>

<div class="ed">
  <div class="gutter mono" bind:this={gutter} aria-hidden="true">
    {#each Array(lines) as _, i (i)}<div>{i + 1}</div>{/each}
  </div>
  <textarea
    {id}
    class="mono"
    aria-label={label}
    bind:value
    spellcheck="false"
    autocapitalize="off"
    autocomplete="off"
    wrap="off"
    onscroll={(e) => gutter && (gutter.scrollTop = (e.currentTarget as HTMLTextAreaElement).scrollTop)}
    onkeydown={(e) => {
      if (e.key === 'Tab' && !e.shiftKey && !e.metaKey && !e.ctrlKey) {
        const ta = e.currentTarget as HTMLTextAreaElement;
        e.preventDefault();
        const s = ta.selectionStart;
        value = value.slice(0, s) + '  ' + value.slice(ta.selectionEnd);
        queueMicrotask(() => ta.setSelectionRange(s + 2, s + 2));
      }
    }}
  ></textarea>
</div>

<style>
  .ed { display: flex; border: 1px solid var(--line-strong); border-radius: var(--radius-sm); background: var(--surface); min-height: 260px; flex: 1; overflow: hidden; }
  .ed:focus-within { outline: 2px solid var(--focus-ring); }
  .gutter { padding: 10px 8px 10px 10px; text-align: right; color: var(--fg-subtle-text); font-size: 12px; line-height: 20px; background: var(--surface-2); user-select: none; overflow: hidden; min-width: 40px; }
  textarea { flex: 1; border: 0; resize: none; padding: 10px 12px; font-size: 13px; line-height: 20px; background: transparent; color: var(--fg); tab-size: 2; white-space: pre; overflow: auto; }
  textarea:focus { outline: none; }
</style>
