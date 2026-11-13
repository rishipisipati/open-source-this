<script lang="ts">
  let { w = '100%', h = '12px', class: klass = '' }: { w?: string; h?: string; class?: string } = $props();
</script>

<span class="skel block {klass}" style="width:{w};height:{h}" aria-hidden="true"></span>
