<script lang="ts">
  // Thumbnail for a sim clip: the pitch drawn small (no players).
  import { drawPitch } from '../pitch';
  let cv: HTMLCanvasElement | null = $state(null);
  $effect(() => {
    if (cv) drawPitch(cv, null);
  });
</script>

<canvas bind:this={cv} class="h-[40px] w-[72px] rounded-xs" aria-hidden="true"></canvas>
