import type { PersonKey, Screen } from './protocol';

export const SCREENS: { id: Screen; label: string }[] = [
  { id: 'tells', label: 'Your tells' },
  { id: 'rhythm', label: 'Rhythm' },
  { id: 'people', label: 'People' },
  { id: 'where', label: 'Where you talk' },
  { id: 'meta', label: 'According to Meta' },
  { id: 'watching', label: 'Watching' },
  { id: 'voice', label: 'Your voice' },
  { id: 'coverage', label: "What's in here" },
  { id: 'game', label: 'Call it' },
];

/** In-memory navigation. The URL never changes, so it never carries names or values. */
class Ui {
  screen = $state<Screen>('tells');
  menuOpen = $state(false);
  timezoneOpen = $state(false);
  whoIsYouOpen = $state(false);
  person = $state<PersonKey | null>(null);
  /** Bumped on every navigation so the screen's h1 takes focus. */
  navCount = $state(0);

  go(screen: Screen): void {
    this.screen = screen;
    this.menuOpen = false;
    this.navCount++;
  }
}
export const ui = new Ui();
