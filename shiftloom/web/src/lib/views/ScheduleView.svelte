<script lang="ts">
  import WeekStrip from '../components/WeekStrip.svelte';
  import Board from '../components/Board.svelte';
  import Inspector from '../components/Inspector.svelte';
</script>

<WeekStrip />
<div class="grid items-start gap-4 xl:grid-cols-[minmax(0,1fr)_340px]">
  <div class="min-w-0"><Board /></div>
  <div class="xl:sticky xl:top-[72px]"><Inspector /></div>
</div>
