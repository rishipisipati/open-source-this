<script lang="ts">
  import RuleMatrix from './RuleMatrix.svelte';
  import Sources from './Sources.svelte';
</script>

<div class="h-full overflow-y-auto">
  <div class="grid grid-cols-1 gap-5 p-5 pb-36 xl:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
    <RuleMatrix />
    <Sources />
  </div>
</div>
