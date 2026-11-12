export type NodeKind = 'start' | 'task' | 'decision' | 'automation' | 'end';

export type FieldType = 'text' | 'number' | 'boolean' | 'select' | 'textarea';

export interface FormField {
  key: string;
  label: string;
  type: FieldType;
  required?: boolean;
  options?: string[];
}

export interface Assignment {
  key: string;
  expr: string;
}

export interface FlowNode {
  id: string;
  kind: NodeKind;
  x: number;
  y: number;
  label: string;
  /** Role / lane responsible for a human task. */
  assignee?: string;
  fields?: FormField[];
  assignments?: Assignment[];
  note?: string;
}

export interface FlowEdge {
  id: string;
  from: string;
  to: string;
  /** Expression evaluated when leaving a decision. */
  condition?: string;
  isDefault?: boolean;
  label?: string;
}

export interface Process {
  id: string;
  name: string;
  description: string;
  version: number;
  nodes: FlowNode[];
  edges: FlowEdge[];
  updatedAt: string;
}

export type Value = string | number | boolean | null;
export type Vars = Record<string, Value>;

export type InstanceStatus = 'running' | 'waiting' | 'completed' | 'failed';

export interface HistoryEntry {
  nodeId: string;
  label: string;
  kind: NodeKind;
  at: string;
  /** Edge taken out of this node, if any. */
  via?: string;
  note?: string;
}

export interface Instance {
  id: string;
  processId: string;
  processName: string;
  processVersion: number;
  status: InstanceStatus;
  current: string | null;
  vars: Vars;
  history: HistoryEntry[];
  error?: string;
  createdAt: string;
  updatedAt: string;
}

export interface Task {
  instanceId: string;
  processName: string;
  nodeId: string;
  label: string;
  assignee?: string;
  fields: FormField[];
  vars: Vars;
  since: string;
}
