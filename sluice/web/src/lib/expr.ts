/**
 * A tiny, safe expression language shared (semantically) with the Rust engine.
 *
 *   literals   12  3.5  "text"  'text'  true  false  null
 *   variables  amount  customer_tier
 *   operators  + - * /   == != < <= > >=   && ||  !   ( )
 *
 * No function calls, no property access, no side effects — so a process
 * definition can never execute arbitrary code on the engine.
 */
import type { Value, Vars } from './types';

type Tok =
  | { t: 'num'; v: number }
  | { t: 'str'; v: string }
  | { t: 'id'; v: string }
  | { t: 'op'; v: string }
  | { t: 'eof' };

export class ExprError extends Error {}

const OPS = ['&&', '||', '==', '!=', '<=', '>=', '<', '>', '+', '-', '*', '/', '!', '(', ')'];

export function tokenize(src: string): Tok[] {
  const out: Tok[] = [];
  let i = 0;
  while (i < src.length) {
    const c = src[i];
    if (/\s/.test(c)) {
      i++;
      continue;
    }
    if (/[0-9]/.test(c) || (c === '.' && /[0-9]/.test(src[i + 1] ?? ''))) {
      let j = i;
      while (j < src.length && /[0-9.]/.test(src[j])) j++;
      const n = Number(src.slice(i, j));
      if (Number.isNaN(n)) throw new ExprError(`Bad number "${src.slice(i, j)}"`);
      out.push({ t: 'num', v: n });
      i = j;
      continue;
    }
    if (c === '"' || c === "'") {
      let j = i + 1;
      let s = '';
      while (j < src.length && src[j] !== c) {
        if (src[j] === '\\' && j + 1 < src.length) j++;
        s += src[j++];
      }
      if (j >= src.length) throw new ExprError('Unterminated string');
      out.push({ t: 'str', v: s });
      i = j + 1;
      continue;
    }
    if (/[A-Za-z_]/.test(c)) {
      let j = i;
      while (j < src.length && /[A-Za-z0-9_]/.test(src[j])) j++;
      out.push({ t: 'id', v: src.slice(i, j) });
      i = j;
      continue;
    }
    const op = OPS.find((o) => src.startsWith(o, i));
    if (!op) throw new ExprError(`Unexpected "${c}"`);
    out.push({ t: 'op', v: op });
    i += op.length;
  }
  out.push({ t: 'eof' });
  return out;
}

export type Ast =
  | { k: 'lit'; v: Value }
  | { k: 'var'; name: string }
  | { k: 'un'; op: string; e: Ast }
  | { k: 'bin'; op: string; l: Ast; r: Ast };

const PREC: Record<string, number> = {
  '||': 1,
  '&&': 2,
  '==': 3,
  '!=': 3,
  '<': 4,
  '<=': 4,
  '>': 4,
  '>=': 4,
  '+': 5,
  '-': 5,
  '*': 6,
  '/': 6
};

export function parse(src: string): Ast {
  const toks = tokenize(src);
  let p = 0;
  const peek = () => toks[p];
  const next = () => toks[p++];

  function primary(): Ast {
    const tk = next();
    if (tk.t === 'num') return { k: 'lit', v: tk.v };
    if (tk.t === 'str') return { k: 'lit', v: tk.v };
    if (tk.t === 'id') {
      if (tk.v === 'true') return { k: 'lit', v: true };
      if (tk.v === 'false') return { k: 'lit', v: false };
      if (tk.v === 'null') return { k: 'lit', v: null };
      return { k: 'var', name: tk.v };
    }
    if (tk.t === 'op' && tk.v === '(') {
      const e = expr(0);
      const close = next();
      if (close.t !== 'op' || close.v !== ')') throw new ExprError('Expected ")"');
      return e;
    }
    if (tk.t === 'op' && (tk.v === '!' || tk.v === '-')) {
      return { k: 'un', op: tk.v, e: primary() };
    }
    throw new ExprError(tk.t === 'eof' ? 'Unexpected end of expression' : `Unexpected "${'v' in tk ? tk.v : ''}"`);
  }

  function expr(minPrec: number): Ast {
    let left = primary();
    for (;;) {
      const tk = peek();
      if (tk.t !== 'op' || !(tk.v in PREC)) break;
      const prec = PREC[tk.v];
      if (prec <= minPrec) break;
      next();
      const right = expr(prec);
      left = { k: 'bin', op: tk.v, l: left, r: right };
    }
    return left;
  }

  if (src.trim() === '') throw new ExprError('Empty expression');
  const ast = expr(0);
  if (peek().t !== 'eof') throw new ExprError('Unexpected trailing input');
  return ast;
}

export function truthy(v: Value): boolean {
  return !(v === null || v === false || v === 0 || v === '');
}

function num(v: Value): number {
  if (typeof v === 'number') return v;
  if (typeof v === 'boolean') return v ? 1 : 0;
  if (v === null) return 0;
  const n = Number(v);
  return Number.isNaN(n) ? 0 : n;
}

function eq(a: Value, b: Value): boolean {
  if (typeof a === 'number' || typeof b === 'number') {
    if (a === null || b === null) return a === b;
    return num(a) === num(b);
  }
  return a === b;
}

export function evaluate(ast: Ast, vars: Vars): Value {
  switch (ast.k) {
    case 'lit':
      return ast.v;
    case 'var':
      return ast.name in vars ? vars[ast.name] : null;
    case 'un': {
      const v = evaluate(ast.e, vars);
      return ast.op === '!' ? !truthy(v) : -num(v);
    }
    case 'bin': {
      if (ast.op === '&&') {
        const l = evaluate(ast.l, vars);
        return truthy(l) ? evaluate(ast.r, vars) : l;
      }
      if (ast.op === '||') {
        const l = evaluate(ast.l, vars);
        return truthy(l) ? l : evaluate(ast.r, vars);
      }
      const l = evaluate(ast.l, vars);
      const r = evaluate(ast.r, vars);
      switch (ast.op) {
        case '+':
          if (typeof l === 'string' || typeof r === 'string') return `${l ?? ''}${r ?? ''}`;
          return num(l) + num(r);
        case '-':
          return num(l) - num(r);
        case '*':
          return num(l) * num(r);
        case '/':
          if (num(r) === 0) throw new ExprError('Division by zero');
          return num(l) / num(r);
        case '==':
          return eq(l, r);
        case '!=':
          return !eq(l, r);
        case '<':
          return typeof l === 'string' && typeof r === 'string' ? l < r : num(l) < num(r);
        case '<=':
          return typeof l === 'string' && typeof r === 'string' ? l <= r : num(l) <= num(r);
        case '>':
          return typeof l === 'string' && typeof r === 'string' ? l > r : num(l) > num(r);
        case '>=':
          return typeof l === 'string' && typeof r === 'string' ? l >= r : num(l) >= num(r);
      }
    }
  }
  throw new ExprError('Unknown expression');
}

export function evalExpr(src: string, vars: Vars): Value {
  return evaluate(parse(src), vars);
}

/** Returns an error message, or null if the expression parses. */
export function checkExpr(src: string): string | null {
  try {
    parse(src);
    return null;
  } catch (e) {
    return (e as Error).message;
  }
}

/** Variable names referenced by an expression (for linting / hints). */
export function referencedVars(src: string): string[] {
  try {
    const out = new Set<string>();
    const walk = (a: Ast) => {
      if (a.k === 'var') out.add(a.name);
      else if (a.k === 'un') walk(a.e);
      else if (a.k === 'bin') {
        walk(a.l);
        walk(a.r);
      }
    };
    walk(parse(src));
    return [...out];
  } catch {
    return [];
  }
}
