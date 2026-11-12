<script lang="ts">
  type Name =
    | 'calendar'
    | 'inbox'
    | 'sync'
    | 'plus'
    | 'left'
    | 'right'
    | 'search'
    | 'x'
    | 'trash'
    | 'chat'
    | 'broom'
    | 'users'
    | 'moon'
    | 'copy'
    | 'check'
    | 'alert'
    | 'keyboard'
    | 'send'
    | 'note'
    | 'download'
    | 'spark';
  let { name, size = 16, class: cls = '' }: { name: Name; size?: number; class?: string } = $props();

  const paths: Record<Name, string> = {
    calendar: 'M4 7h16M8 3v4M16 3v4M5 5h14a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1Zm3 7h3v3H8z',
    inbox: 'M4 13h4l1.5 3h5L16 13h4M5.5 5h13L21 13v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-5z',
    sync: 'M20 11a8 8 0 0 0-14.5-4.5M4 4v3h3M4 13a8 8 0 0 0 14.5 4.5M20 20v-3h-3',
    plus: 'M12 5v14M5 12h14',
    left: 'm15 6-6 6 6 6',
    right: 'm9 6 6 6-6 6',
    search: 'm20 20-4.2-4.2M11 18a7 7 0 1 1 0-14 7 7 0 0 1 0 14Z',
    x: 'M6 6l12 12M18 6 6 18',
    trash: 'M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3',
    chat: 'M5 5h14a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1h-7l-5 4v-4H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1Z',
    broom: 'M14 4 9.5 12.5M7 13h6l2 7H5zM9 16v4M12 16v4',
    users: 'M9 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7Zm-6 9c0-3.3 2.7-6 6-6s6 2.7 6 6M16 4.2a3.5 3.5 0 0 1 0 6.6M18 14c2 .8 3 2.8 3 6',
    moon: 'M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5Z',
    copy: 'M9 9h10v11H9zM5 15V4h10',
    check: 'm5 12.5 4.5 4.5L19 7',
    alert: 'M12 8v5M12 16.5v.5M10.3 4.2 2.6 17.5A2 2 0 0 0 4.3 20.5h15.4a2 2 0 0 0 1.7-3L13.7 4.2a2 2 0 0 0-3.4 0Z',
    keyboard: 'M3 7h18v10H3zM7 10h.01M11 10h.01M15 10h.01M8 14h8',
    send: 'm4 12 16-8-6 16-2.5-6.5z',
    note: 'M6 4h9l4 4v12H6zM14 4v5h5M9 13h7M9 16h5',
    download: 'M12 4v11m0 0-4-4m4 4 4-4M5 20h14',
    spark: 'M12 3v4M12 17v4M3 12h4M17 12h4M6 6l2.5 2.5M15.5 15.5 18 18M6 18l2.5-2.5M15.5 8.5 18 6',
  };
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="1.8"
  stroke-linecap="round"
  stroke-linejoin="round"
  class={cls}
  aria-hidden="true"><path d={paths[name]} /></svg
>
