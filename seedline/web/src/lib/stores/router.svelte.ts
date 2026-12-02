// Tiny hash router: #/overview, #/requests, #/rules, #/creators, #/outreach, #/sign-in. Query after "?".
export type RouteName = 'sign-in' | 'overview' | 'requests' | 'rules' | 'creators' | 'outreach';
const ROUTES: RouteName[] = ['sign-in', 'overview', 'requests', 'rules', 'creators', 'outreach'];

function parse(): { name: RouteName; query: URLSearchParams } {
  const raw = window.location.hash.replace(/^#\/?/, '');
  const [path = '', qs = ''] = raw.split('?');
  const name = (ROUTES as string[]).includes(path) ? (path as RouteName) : 'overview';
  return { name, query: new URLSearchParams(qs) };
}

export const route = $state(parse());

window.addEventListener('hashchange', () => {
  const next = parse();
  route.name = next.name;
  route.query = next.query;
});

export function navigate(name: RouteName, query?: Record<string, string>): void {
  const qs = query ? `?${new URLSearchParams(query).toString()}` : '';
  const target = `#/${name}${qs}`;
  if (window.location.hash !== target) window.location.hash = target;
}

export function href(name: RouteName): string {
  return `#/${name}`;
}
