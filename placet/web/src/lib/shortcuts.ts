// Shortcut list shown by "?" (global + the current screen's keys).
export type Shortcut = [keys: string[], what: string];

export const GLOBAL: Shortcut[] = [
  [['g', 'w'], 'Go to Worklist'],
  [['g', 'p'], 'Go to Policies'],
  [['g', 'i'], 'Go to Insights'],
  [['g', 'a'], 'Go to Audit log'],
  [['t'], 'Change theme'],
  [['?'], 'Show shortcuts'],
];

export const SCREEN: Record<string, Shortcut[]> = {
  '/': [
    [['j', 'k'], 'Next or previous request'],
    [['Enter'], 'Open request'],
    [['n'], 'New request'],
    [['/'], 'Search'],
    [['[', ']'], 'Previous or next filter'],
  ],
  '/cases/:id': [
    [['j', 'k'], 'Next or previous criterion'],
    [['Enter'], 'Next evidence for the criterion'],
    [['[', ']'], 'Previous or next document'],
    [['1–9'], 'Assign selected text to a criterion'],
    [['s'], 'Select by sentence (arrows move, Shift extends)'],
    [['m'], 'Mark criterion met'],
    [['x'], 'Mark criterion not met'],
    [['a'], 'Approve request'],
    [['r'], 'Route to physician'],
    [['i'], 'Request information'],
    [['d'], 'Deny request'],
    [['Esc'], 'Clear selection, then back to Worklist'],
  ],
  '/policies': [
    [['Ctrl', 'S'], 'Save draft'],
    [['Alt', '↑ ↓'], 'Move criterion up or down'],
  ],
  '/audit': [
    [['j', 'k'], 'Next or previous entry'],
    [['Enter'], 'Open entry'],
    [['/'], 'Filter by member ID'],
  ],
};
