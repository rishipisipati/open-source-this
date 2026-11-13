/** Command registry for ⌘K: global commands are built by the palette; pages add "This page" ones. */
import type { Component } from 'svelte';

export interface Command {
  id: string;
  label: string;
  group: string;
  keywords?: string;
  hint?: string;
  meta?: string;
  icon?: Component<{ size?: number; strokeWidth?: number }>;
  /** Ask for a value inline before running. */
  prompt?: { placeholder: string; run: (value: string) => string | null };
  run?: () => void;
}

class Commands {
  page = $state<Command[]>([]);
  recent = $state<string[]>([]);

  constructor() {
    try {
      this.recent = JSON.parse(localStorage.getItem('tranche.recentCommands') ?? '[]') as string[];
    } catch {
      this.recent = [];
    }
  }

  registerPage(cmds: Command[]): () => void {
    this.page = cmds;
    return () => {
      if (this.page === cmds) this.page = [];
    };
  }

  noteRecent(id: string): void {
    this.recent = [id, ...this.recent.filter((x) => x !== id)].slice(0, 5);
    try {
      localStorage.setItem('tranche.recentCommands', JSON.stringify(this.recent));
    } catch {
      /* ignore */
    }
  }
}
export const commands = new Commands();

/** Subsequence fuzzy match. Returns matched indices or null. Score favours contiguous / word starts. */
export function fuzzy(query: string, text: string): { score: number; idx: number[] } | null {
  const q = query.toLowerCase().replace(/\s+/g, '');
  if (!q) return { score: 0, idx: [] };
  const t = text.toLowerCase();
  const idx: number[] = [];
  let ti = 0;
  let score = 0;
  let last = -2;
  for (const ch of q) {
    const found = t.indexOf(ch, ti);
    if (found < 0) return null;
    idx.push(found);
    if (found === last + 1) score += 3;
    if (found === 0 || t[found - 1] === ' ') score += 2;
    score -= (found - ti) * 0.05;
    last = found;
    ti = found + 1;
  }
  return { score, idx };
}
