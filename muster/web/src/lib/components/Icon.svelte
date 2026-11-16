<script lang="ts" module>
  const PATHS = {
    grid: 'M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z',
    alert: 'M12 3 2 20h20L12 3zM12 10v4M12 17.5v.01',
    terminal: 'M4 6l6 6-6 6M12 18h8',
    download: 'M12 3v12M7 10l5 5 5-5M4 20h16',
    search: 'M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM20 20l-4-4',
    chevron: 'M6 9l6 6 6-6',
    'chevron-right': 'M9 6l6 6-6 6',
    x: 'M6 6l12 12M18 6 6 18',
    check: 'M5 12l5 5 9-10',
    play: 'M7 5v14l11-7z',
    pause: 'M8 5v14M16 5v14',
    sun: 'M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2v2M12 20v2M4 12H2M22 12h-2M5 5l1.5 1.5M17.5 17.5 19 19M5 19l1.5-1.5M17.5 6.5 19 5',
    moon: 'M20 14.5A8 8 0 0 1 9.5 4 8 8 0 1 0 20 14.5z',
    monitor: 'M3 4h18v12H3zM8 20h8M12 16v4',
    server: 'M4 4h16v6H4zM4 14h16v6H4zM8 7h.01M8 17h.01',
    laptop: 'M5 5h14v10H5zM2 19h20',
    plus: 'M12 5v14M5 12h14',
    save: 'M5 3h11l3 3v15H5zM8 3v5h7M8 14h8v7H8z',
    external: 'M14 4h6v6M20 4l-9 9M18 14v6H4V6h6',
    undo: 'M9 14 4 9l5-5M4 9h10a6 6 0 0 1 0 12h-3',
    stop: 'M6 6h12v12H6z',
    circle: 'M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16z',
    info: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 11v5M12 8v.01',
    logout: 'M15 4h4v16h-4M10 8l-4 4 4 4M6 12h10',
    keyboard: 'M3 6h18v12H3zM7 10h.01M11 10h.01M15 10h.01M7 14h10',
    sidebar: 'M3 4h18v16H3zM9 4v16',
    edit: 'M4 20h4L19 9l-4-4L4 16v4zM14 6l4 4',
    refresh: 'M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7',
    list: 'M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01'
  } as const;
  export type IconName = keyof typeof PATHS;
</script>

<script lang="ts">
  let { name, size = 16, class: cls = '', stroke = 1.5 }: { name: IconName; size?: number; class?: string; stroke?: number } = $props();
</script>

<svg
  class={cls}
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width={stroke}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  focusable="false"><path d={PATHS[name]} /></svg>
