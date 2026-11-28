<script lang="ts">
  import { LANE_BG, letter } from './lanes';
  let { lane, text }: { lane: number; text: string } = $props();
</script>

<span class="inline-flex max-w-full min-w-0 items-center gap-1.5">
  <span class="grid size-5 shrink-0 place-items-center rounded-full text-2xs font-bold {LANE_BG[lane]}" aria-hidden="true">{letter(lane)}</span>
  <span class="truncate"><span class="sr-only">{letter(lane)}: </span>{text}</span>
</span>
