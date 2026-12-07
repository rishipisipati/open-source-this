// Cross-screen UI state: run drawer, shortcut sheet, quarantine drawer, Tests list order.
import type { S } from '../api/client';

export interface QuarantineTarget {
  ids: number[];
  label: string;
  owner: string | null;
  onDone?: () => void;
}

class Ui {
  runId = $state<number | null>(null);
  runTrigger: HTMLElement | null = null;
  shortcuts = $state(false);
  quarantine = $state<QuarantineTarget | null>(null);
  /** Test ids in the order the Tests screen last showed them, for [ ] on Test detail. */
  testOrder = $state<number[]>([]);
  /** Facets cache for owner suggestions. */
  facets = $state<S['TestFacets'] | null>(null);

  openRun(id: number): void {
    this.runTrigger = document.activeElement as HTMLElement | null;
    this.runId = id;
  }
  closeRun(): void {
    this.runId = null;
  }
}

export const ui = new Ui();
