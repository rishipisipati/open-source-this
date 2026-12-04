<script lang="ts">
  let { w = '100%', h = 12, class: cls = '' }: { w?: string; h?: number; class?: string } = $props();
</script>

<span class="pl-skeleton block {cls}" style="width: {w}; height: {h}px" aria-hidden="true"></span>
