<script lang="ts">
  import { ws } from '../workspace.svelte';
</script>

<div class="pointer-events-none fixed inset-x-0 z-50 flex justify-center px-4" style="bottom: calc(20px + env(safe-area-inset-bottom, 0px))" aria-live="polite">
  {#if ws.toast}
    <div class="pointer-events-auto flex items-center gap-3 rounded-xl border border-line bg-ink px-4 py-2.5 text-[13px] text-paper shadow-lg">
      <span class="size-2 shrink-0 rounded-full {ws.toast.tone === 'warn' ? 'bg-warn' : 'bg-ok'}"></span>
      <span>{ws.toast.text}</span>
      {#if ws.toast.undo}
        <button class="font-semibold text-accent-soft underline-offset-2 hover:underline" onclick={() => ws.undo()}>Undo</button>
      {/if}
    </div>
  {/if}
</div>
