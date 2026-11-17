<script lang="ts">
  let { class: cls = 'h-4 w-full' }: { class?: string } = $props();
</script>

<div class="skeleton rounded-sm {cls}" aria-hidden="true"></div>
