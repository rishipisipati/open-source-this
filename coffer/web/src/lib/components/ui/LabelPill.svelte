<script lang="ts">
  import type { Label } from '../../api/types';
  import { labelName } from '../../format';

  let { label, inherited = false, from = null }: { label: Label; inherited?: boolean; from?: string | null } = $props();
  // Label token foregrounds are tuned in tokens.css to meet 4.5:1 on their pill backgrounds at 11px.
  const tone: Record<Label, string> = {
    public: 'bg-label-public-bg text-label-public',
    internal: 'bg-label-internal-bg text-label-internal',
    confidential: 'bg-label-confidential-bg text-label-confidential',
    restricted: 'bg-label-restricted-bg text-label-restricted',
  };
  const dot: Record<Label, string> = {
    public: 'bg-label-public ring-label-public',
    internal: 'bg-label-internal ring-label-internal',
    confidential: 'bg-label-confidential ring-label-confidential',
    restricted: 'bg-label-restricted ring-label-restricted',
  };
</script>

<span
  class="inline-flex h-5 shrink-0 items-center gap-1.5 rounded-pill px-2 text-2xs font-semibold whitespace-nowrap {tone[label]}"
  title={inherited ? `Inherited${from ? ` from ${from}` : ''}` : undefined}
>
  <span
    class="size-1.5 rounded-pill {dot[label]} {inherited ? 'bg-transparent! ring-1 opacity-60' : ''}"
    aria-hidden="true"
  ></span>
  {labelName(label)}{#if inherited}<span class="sr-only"> (inherited)</span>{/if}
</span>
