<script lang="ts">
  import type { LoadStatus } from '../api/types';
  import { statusLabel } from '../format';
  let { status }: { status: LoadStatus } = $props();
</script>

<span class="u-status u-status-{status}"><i aria-hidden="true"></i>{statusLabel(status)}</span>
