import type { Process } from './types';

const t = () => new Date().toISOString();

export function expenseTemplate(id = 'proc_expense'): Process {
  return {
    id,
    name: 'Expense approval',
    description: 'Employees submit an expense; large ones need a manager, small ones are auto-approved.',
    version: 1,
    updatedAt: t(),
    nodes: [
      { id: 'start', kind: 'start', x: 0, y: 216, label: 'Filed' },
      {
        id: 'submit',
        kind: 'task',
        x: 168,
        y: 196,
        label: 'Submit expense',
        assignee: 'Employee',
        fields: [
          { key: 'amount', label: 'Amount (USD)', type: 'number', required: true },
          { key: 'category', label: 'Category', type: 'select', required: true, options: ['Travel', 'Meals', 'Software', 'Hardware'] },
          { key: 'description', label: 'What was it for?', type: 'textarea' }
        ]
      },
      { id: 'size', kind: 'decision', x: 392, y: 202, label: 'Over limit?' },
      {
        id: 'review',
        kind: 'task',
        x: 576,
        y: 56,
        label: 'Manager review',
        assignee: 'Manager',
        fields: [
          { key: 'approved', label: 'Approve this expense', type: 'boolean' },
          { key: 'review_note', label: 'Note to employee', type: 'text' }
        ]
      },
      {
        id: 'auto',
        kind: 'automation',
        x: 576,
        y: 340,
        label: 'Auto-approve',
        assignments: [
          { key: 'approved', expr: 'true' },
          { key: 'review_note', expr: '"Under the $1,000 limit"' }
        ]
      },
      { id: 'ok', kind: 'decision', x: 800, y: 62, label: 'Approved?' },
      {
        id: 'pay',
        kind: 'automation',
        x: 984,
        y: 200,
        label: 'Schedule payout',
        assignments: [
          { key: 'status', expr: '"reimbursed"' },
          { key: 'payout', expr: 'amount' }
        ]
      },
      { id: 'done', kind: 'end', x: 1208, y: 216, label: 'Reimbursed' },
      { id: 'rejected', kind: 'end', x: 1004, y: 76, label: 'Rejected' }
    ],
    edges: [
      { id: 'e1', from: 'start', to: 'submit' },
      { id: 'e2', from: 'submit', to: 'size' },
      { id: 'e3', from: 'size', to: 'review', condition: 'amount > 1000', label: 'over limit' },
      { id: 'e4', from: 'size', to: 'auto', isDefault: true, label: 'within limit' },
      { id: 'e5', from: 'review', to: 'ok' },
      { id: 'e6', from: 'ok', to: 'pay', condition: 'approved', label: 'yes' },
      { id: 'e7', from: 'ok', to: 'rejected', isDefault: true, label: 'no' },
      { id: 'e8', from: 'auto', to: 'pay' },
      { id: 'e9', from: 'pay', to: 'done' }
    ]
  };
}

export function onboardingTemplate(id = 'proc_onboarding'): Process {
  return {
    id,
    name: 'Customer onboarding',
    description: 'Qualify a new customer, route enterprise deals to a solutions engineer.',
    version: 1,
    updatedAt: t(),
    nodes: [
      { id: 'start', kind: 'start', x: 0, y: 176, label: 'Signed up' },
      {
        id: 'intake',
        kind: 'task',
        x: 168,
        y: 156,
        label: 'Intake call',
        assignee: 'Sales',
        fields: [
          { key: 'company', label: 'Company', type: 'text', required: true },
          { key: 'seats', label: 'Seats', type: 'number', required: true },
          { key: 'needs_sso', label: 'Needs SSO', type: 'boolean' }
        ]
      },
      {
        id: 'score',
        kind: 'automation',
        x: 392,
        y: 160,
        label: 'Score account',
        assignments: [{ key: 'tier', expr: 'seats >= 100 || needs_sso' }]
      },
      { id: 'route', kind: 'decision', x: 616, y: 162, label: 'Enterprise?' },
      {
        id: 'se',
        kind: 'task',
        x: 800,
        y: 36,
        label: 'Solutions kickoff',
        assignee: 'Solutions',
        fields: [{ key: 'plan', label: 'Rollout plan', type: 'textarea', required: true }]
      },
      { id: 'self', kind: 'automation', x: 800, y: 280, label: 'Self-serve guide', assignments: [{ key: 'plan', expr: '"self-serve"' }] },
      { id: 'end', kind: 'end', x: 1024, y: 176, label: 'Live' }
    ],
    edges: [
      { id: 'o1', from: 'start', to: 'intake' },
      { id: 'o2', from: 'intake', to: 'score' },
      { id: 'o3', from: 'score', to: 'route' },
      { id: 'o4', from: 'route', to: 'se', condition: 'tier', label: 'enterprise' },
      { id: 'o5', from: 'route', to: 'self', isDefault: true, label: 'self-serve' },
      { id: 'o6', from: 'se', to: 'end' },
      { id: 'o7', from: 'self', to: 'end' }
    ]
  };
}

export function blankProcess(id: string): Process {
  return {
    id,
    name: 'Untitled process',
    description: '',
    version: 1,
    updatedAt: t(),
    nodes: [
      { id: 'start', kind: 'start', x: 120, y: 200, label: 'Start' },
      { id: 'end', kind: 'end', x: 520, y: 200, label: 'Done' }
    ],
    edges: [{ id: 'e1', from: 'start', to: 'end' }]
  };
}
