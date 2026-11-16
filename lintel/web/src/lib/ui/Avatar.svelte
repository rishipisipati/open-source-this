<script lang="ts">
  import { initials } from '../util';
  let { name, size = 28 }: { name: string; size?: number } = $props();
</script>

<span
  class="inline-flex shrink-0 items-center justify-center rounded-full bg-accent-soft font-semibold text-accent"
  style="width:{size}px;height:{size}px;font-size:{Math.round(size * 0.4)}px"
  aria-hidden="true">{initials(name)}</span>
