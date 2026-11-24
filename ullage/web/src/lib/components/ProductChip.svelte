<script lang="ts">
  import type { ProductCode } from '../api/types';
  let { code, name, short = false }: { code: ProductCode; name?: string; short?: boolean } = $props();
  const SHORT: Record<ProductCode, string> = { regular: 'Reg', premium: 'Prem', diesel: 'Dsl' };
  const label = $derived(short ? SHORT[code] : (name ?? code.charAt(0).toUpperCase() + code.slice(1)));
</script>

<span class="inline-flex items-center gap-1.5 whitespace-nowrap">
  <i class="u-swatch" style="background: var(--u-prod-{code})" aria-hidden="true"></i>
  <span>{label}</span>
</span>
