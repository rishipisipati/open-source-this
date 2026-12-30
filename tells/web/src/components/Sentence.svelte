<script lang="ts">
  import type { Seg } from '../lib/protocol';
  let { segs }: { segs: Seg[] } = $props();
</script>

{#each segs as s, i (i)}{#if s.t === 'person'}<bdi class="name">{s.v}</bdi>{:else if s.t === 'num'}<span class="tnum">{s.v}</span>{:else}{s.v}{/if}{/each}
