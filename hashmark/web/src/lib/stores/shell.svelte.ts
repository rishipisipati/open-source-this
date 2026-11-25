// Shell state set by screens: the session breadcrumb shown in the TopBar on Code / Analyze.
export interface Crumb {
  id: number;
  name: string;
  view: 'code' | 'analyze';
}
class Shell {
  crumb = $state<Crumb | null>(null);
  saving = $state<'saved' | 'saving' | null>(null);
}
export const shell = new Shell();
