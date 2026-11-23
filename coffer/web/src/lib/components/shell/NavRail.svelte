<script lang="ts">
  import Icon from '../ui/Icon.svelte';
  import Mark from './Mark.svelte';
  import Tooltip from './Tooltip.svelte';
  import { router, type RouteName } from '../../router.svelte';
  import { theme } from '../../theme.svelte';

  let { onshortcuts }: { onshortcuts: () => void } = $props();

  const items: { name: RouteName; label: string; icon: string; kbd: string }[] = [
    { name: 'files', label: 'Files', icon: 'files', kbd: 'g f' },
    { name: 'reach', label: 'Reach', icon: 'reach', kbd: 'g r' },
    { name: 'agents', label: 'Agents', icon: 'agents', kbd: 'g a' },
    { name: 'audit', label: 'Audit', icon: 'audit', kbd: 'g l' },
    { name: 'policy', label: 'Policy', icon: 'policy', kbd: 'g p' },
  ];
  const themeIcon = $derived(theme.choice === 'dark' ? 'moon' : theme.choice === 'light' ? 'sun' : 'monitor');
  const themeLabel = $derived(`Theme: ${theme.choice}. Switch theme`);
</script>

<nav aria-label="Main" class="flex h-full w-rail flex-col items-center border-r border-line bg-sunken py-2">
  <a href={router.href('/files')} class="mb-3 flex size-10 items-center justify-center rounded-md" aria-label="Coffer home">
    <Mark size={22} />
  </a>
  <ul class="flex flex-col gap-1">
    {#each items as it (it.name)}
      {@const active = router.name === it.name}
      <li>
        <Tooltip text={it.label} kbd={it.kbd}>
          <a
            href={router.href(`/${it.name}`)}
            aria-current={active ? 'page' : undefined}
            class="relative flex h-12 w-12 flex-col items-center justify-center gap-0.5 rounded-md text-2xs
              {active ? 'bg-accent-soft font-semibold text-accent-ink' : 'text-muted hover:bg-surface hover:text-ink'}"
          >
            {#if active}<span class="absolute top-2 bottom-2 -left-1 w-0.5 rounded-pill bg-accent" aria-hidden="true"></span>{/if}
            <Icon name={it.icon} size={20} />
            <span class="leading-3">{it.label}</span>
          </a>
        </Tooltip>
      </li>
    {/each}
  </ul>
  <div class="mt-auto flex flex-col gap-1">
    <Tooltip text={`Theme: ${theme.choice}`}>
      <button class="flex size-10 items-center justify-center rounded-md text-muted hover:bg-surface hover:text-ink" aria-label={themeLabel} onclick={() => theme.cycle()}>
        <Icon name={themeIcon} size={20} />
      </button>
    </Tooltip>
    <Tooltip text="Keyboard shortcuts" kbd="?">
      <button class="flex size-10 items-center justify-center rounded-md text-muted hover:bg-surface hover:text-ink" aria-label="Keyboard shortcuts" onclick={onshortcuts}>
        <Icon name="help" size={20} />
      </button>
    </Tooltip>
  </div>
</nav>
