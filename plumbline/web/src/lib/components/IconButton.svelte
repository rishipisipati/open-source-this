<script lang="ts">
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import Icon from './Icon.svelte';

  interface Props extends HTMLButtonAttributes {
    icon: string;
    label: string;
    size?: 'xs' | 'sm' | 'md';
    tone?: 'muted' | 'accent' | 'danger';
    bordered?: boolean;
  }
  let { icon, label, size = 'sm', tone = 'muted', bordered = false, class: cls = '', type = 'button', ...rest }: Props = $props();
  const sizes = { xs: 'size-6', sm: 'size-7', md: 'size-8' };
  const tones = {
    muted: 'text-fg-muted hover:text-fg hover:bg-surface-2',
    accent: 'text-accent-fg hover:bg-accent-soft',
    danger: 'text-fg-muted hover:text-danger-fg hover:bg-danger-soft',
  };
</script>

<button
  {type}
  aria-label={label}
  title={label}
  class="inline-flex shrink-0 items-center justify-center rounded-md transition-colors disabled:cursor-not-allowed disabled:opacity-40 {sizes[size]} {tones[
    tone
  ]} {bordered ? 'border border-border bg-surface' : ''} {cls}"
  {...rest}
>
  <Icon name={icon} size={size === 'xs' ? 14 : 16} />
</button>
