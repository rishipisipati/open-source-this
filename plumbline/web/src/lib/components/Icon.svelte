<script lang="ts" module>
  // 16px stroke icons (24 viewBox). Decorative by default; pass `label` to expose to AT.
  const paths: Record<string, string> = {
    check: 'M5 12.5l4.5 4.5L19 7.5',
    x: 'M6 6l12 12M18 6L6 18',
    plus: 'M12 5v14M5 12h14',
    minus: 'M5 12h14',
    alert: 'M12 8v5M12 16.5v.5M12 3a9 9 0 100 18 9 9 0 000-18z',
    warn: 'M12 4L2.5 20h19L12 4zM12 10v4.5M12 17v.5',
    info: 'M12 11v6M12 7.5v.5M12 3a9 9 0 100 18 9 9 0 000-18z',
    flag: 'M5 21V4M5 4h11l-2 4 2 4H5',
    grip: 'M9 6h.01M15 6h.01M9 12h.01M15 12h.01M9 18h.01M15 18h.01',
    search: 'M11 4a7 7 0 100 14 7 7 0 000-14zM20 20l-4-4',
    chevronDown: 'M6 9l6 6 6-6',
    chevronLeft: 'M15 6l-6 6 6 6',
    chevronRight: 'M9 6l6 6-6 6',
    sun: 'M12 8a4 4 0 100 8 4 4 0 000-8zM12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4',
    moon: 'M20 14.5A8 8 0 019.5 4a8 8 0 1010.5 10.5z',
    monitor: 'M3 5h18v11H3zM8 20h8M12 16v4',
    help: 'M9.5 9a2.5 2.5 0 114 2c-1 .7-1.5 1.2-1.5 2.5M12 16.5v.5M12 3a9 9 0 100 18 9 9 0 000-18z',
    copy: 'M9 9h10v11H9zM5 15V4h10',
    trash: 'M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13',
    clock: 'M12 7v5l3 2M12 3a9 9 0 100 18 9 9 0 000-18z',
    undo: 'M9 14L4 9l5-5M4 9h10a6 6 0 010 12h-3',
    menu: 'M4 7h16M4 12h16M4 17h16',
    edit: 'M4 20h4L19 9l-4-4L4 16v4z',
    play: 'M7 5l12 7-12 7V5z',
    eyeOff: 'M3 3l18 18M10.6 10.6a2 2 0 002.8 2.8M9.9 5.1A9.7 9.7 0 0112 5c5 0 9 4.5 10 7a13 13 0 01-3.2 4.2M6.6 6.6C4.4 8 2.8 10.2 2 12c1 2.5 5 7 10 7a9.6 9.6 0 004.4-1',
    eye: 'M2 12c1-2.5 5-7 10-7s9 4.5 10 7c-1 2.5-5 7-10 7S3 14.5 2 12zM12 9a3 3 0 100 6 3 3 0 000-6z',
    arrowRight: 'M5 12h14M13 6l6 6-6 6',
    logout: 'M15 4h4v16h-4M10 8l-4 4 4 4M6 12h10',
    sparkle: 'M12 3v4M12 17v4M3 12h4M17 12h4M6 6l2.5 2.5M15.5 15.5L18 18M6 18l2.5-2.5M15.5 8.5L18 6',
    grid: 'M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z',
  };
  export type IconName = keyof typeof paths;
</script>

<script lang="ts">
  interface Props {
    name: IconName | string;
    size?: number;
    label?: string;
    class?: string;
    stroke?: number;
  }
  let { name, size = 16, label, class: cls = '', stroke = 1.8 }: Props = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width={stroke}
  stroke-linecap="round"
  stroke-linejoin="round"
  class="shrink-0 {cls}"
  role={label ? 'img' : undefined}
  aria-label={label}
  aria-hidden={label ? undefined : 'true'}
>
  <path d={paths[name] ?? paths.info} />
</svg>
