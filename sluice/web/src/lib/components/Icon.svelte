<script lang="ts">
  const PATHS: Record<string, string> = {
    play: 'M7 5.5v13l11-6.5z',
    step: 'M6 6v12l8.5-6zM17 6v12',
    reset: 'M4 12a8 8 0 1 0 2.3-5.6M4 4v4.5h4.5',
    plus: 'M12 5v14M5 12h14',
    trash: 'M5 7h14M10 7V5h4v2M7 7l1 12h8l1-12',
    user: 'M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4.5 20a7.5 7.5 0 0 1 15 0',
    diamond: 'M12 3.5 20.5 12 12 20.5 3.5 12z',
    bolt: 'M13 3 5 13.5h6L10 21l8-10.5h-6z',
    flag: 'M6 21V4M6 4h10l-2 4 2 4H6',
    start: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM10 8.5v7l5.5-3.5z',
    download: 'M12 4v11M7 10.5l5 5 5-5M5 20h14',
    upload: 'M12 20V9M7 13.5l5-5 5 5M5 4h14',
    undo: 'M9 14 4 9l5-5M4 9h10a6 6 0 0 1 0 12h-3',
    redo: 'm15 14 5-5-5-5M20 9H10a6 6 0 0 0 0 12h3',
    fit: 'M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5',
    zoomIn: 'M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM20 20l-4-4M11 8v6M8 11h6',
    zoomOut: 'M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM20 20l-4-4M8 11h6',
    check: 'm5 12.5 4.5 4.5L19 7.5',
    x: 'M6 6l12 12M18 6 6 18',
    alert: 'M12 4 2.5 20h19zM12 10v4.5M12 17.5v.5',
    server: 'M4 5h16v6H4zM4 13h16v6H4zM7.5 8h.01M7.5 16h.01',
    laptop: 'M5 6h14v9H5zM3 18h18',
    copy: 'M9 9h10v10H9zM5 15V5h10',
    inbox: 'M4 13l2.5-8h11L20 13v6H4zM4 13h5l1 2.5h4L15 13h5',
    layers: 'm12 4 9 5-9 5-9-5zM3 14l9 5 9-5',
    pencil: 'M4 20h4L19 9l-4-4L4 16zM13.5 6.5l4 4',
    sim: 'M5 12h3l2-6 4 12 2-6h3',
    run: 'M4 6h16M4 12h10M4 18h7M17 15l4 3-4 3z',
    chevron: 'm9 6 6 6-6 6',
    grip: 'M9 6h.01M15 6h.01M9 12h.01M15 12h.01M9 18h.01M15 18h.01',
    keyboard: 'M3 7h18v10H3zM7 10.5h.01M11 10.5h.01M15 10.5h.01M8 14h8',
    clock: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 7v5l3 2',
    sparkle: 'M12 3v4M12 17v4M3 12h4M17 12h4M6 6l2.5 2.5M15.5 15.5 18 18M6 18l2.5-2.5M15.5 8.5 18 6'
  };
  let { name, size = 16, class: cls = '', stroke = 1.8 }: { name: string; size?: number; class?: string; stroke?: number } = $props();
  const fillable = new Set(['play']);
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill={fillable.has(name) ? 'currentColor' : 'none'}
  stroke="currentColor"
  stroke-width={stroke}
  stroke-linecap="round"
  stroke-linejoin="round"
  class={cls}
  aria-hidden="true"
>
  <path d={PATHS[name] ?? ''} />
</svg>
