<script lang="ts">
  import Kbd from '../../components/Kbd.svelte';
</script>

<div class="hud flex flex-wrap items-center gap-x-3 gap-y-1 px-3 py-2 text-sm text-hud-ink-2">
  <span class="flex items-center gap-1"><Kbd>←</Kbd><Kbd>→</Kbd> steer</span>
  <span class="flex items-center gap-1"><Kbd>1</Kbd>–<Kbd>4</Kbd> lane</span>
  <span class="flex items-center gap-1"><Kbd>Space</Kbd> commit</span>
  <span class="flex items-center gap-1"><Kbd>Esc</Kbd> pause</span>
  <span class="flex items-center gap-1"><Kbd>M</Kbd> sound</span>
</div>
