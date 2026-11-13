/**
 * Exact rational arithmetic on bigint (domain-math §0, A1).
 * Decimal strings and integers convert exactly; nothing rounds until an explicit
 * floor / ceil / roundHalfUp at an output boundary.
 */

function gcd(a: bigint, b: bigint): bigint {
  a = a < 0n ? -a : a;
  b = b < 0n ? -b : b;
  while (b !== 0n) {
    const t = a % b;
    a = b;
    b = t;
  }
  return a;
}

/** Floor division for bigint (JS `/` truncates toward zero). */
function floorDiv(n: bigint, d: bigint): bigint {
  const q = n / d;
  return (n % d !== 0n && (n < 0n) !== (d < 0n)) ? q - 1n : q;
}

export type RationalLike = Rational | bigint | number | string;

export class Rational {
  readonly n: bigint;
  readonly d: bigint;

  private constructor(n: bigint, d: bigint) {
    if (d === 0n) throw new RangeError('Rational: division by zero');
    if (d < 0n) {
      n = -n;
      d = -d;
    }
    const g = gcd(n, d);
    this.n = g > 1n ? n / g : n;
    this.d = g > 1n ? d / g : d;
  }

  static readonly ZERO = new Rational(0n, 1n);
  static readonly ONE = new Rational(1n, 1n);

  static of(n: bigint, d: bigint = 1n): Rational {
    return new Rational(n, d);
  }

  /** Parse an exact decimal string ("1.600000", "-0.1", "24000000.00", "12") or integer. */
  static from(x: RationalLike): Rational {
    if (x instanceof Rational) return x;
    if (typeof x === 'bigint') return new Rational(x, 1n);
    if (typeof x === 'number') {
      if (!Number.isFinite(x)) throw new RangeError('Rational.from: non-finite number');
      if (Number.isInteger(x)) return new Rational(BigInt(x), 1n);
      return Rational.from(String(x));
    }
    const s = x.trim();
    const m = /^([+-])?(\d*)(?:\.(\d*))?(?:[eE]([+-]?\d+))?$/.exec(s);
    if (!m || (m[2] === '' && (m[3] ?? '') === '')) throw new SyntaxError(`Rational.from: not a decimal: "${x}"`);
    const sign = m[1] === '-' ? -1n : 1n;
    const intPart = m[2] || '0';
    const frac = m[3] ?? '';
    const exp = m[4] ? Number(m[4]) : 0;
    let n = BigInt(intPart + frac) * sign;
    let d = 10n ** BigInt(frac.length);
    if (exp > 0) n *= 10n ** BigInt(exp);
    else if (exp < 0) d *= 10n ** BigInt(-exp);
    return new Rational(n, d);
  }

  add(o: RationalLike): Rational {
    const b = Rational.from(o);
    return new Rational(this.n * b.d + b.n * this.d, this.d * b.d);
  }
  sub(o: RationalLike): Rational {
    const b = Rational.from(o);
    return new Rational(this.n * b.d - b.n * this.d, this.d * b.d);
  }
  mul(o: RationalLike): Rational {
    const b = Rational.from(o);
    return new Rational(this.n * b.n, this.d * b.d);
  }
  div(o: RationalLike): Rational {
    const b = Rational.from(o);
    if (b.n === 0n) throw new RangeError('Rational: division by zero');
    return new Rational(this.n * b.d, this.d * b.n);
  }
  neg(): Rational {
    return new Rational(-this.n, this.d);
  }
  abs(): Rational {
    return this.n < 0n ? this.neg() : this;
  }
  inv(): Rational {
    return Rational.ONE.div(this);
  }

  cmp(o: RationalLike): -1 | 0 | 1 {
    const b = Rational.from(o);
    const l = this.n * b.d;
    const r = b.n * this.d;
    return l < r ? -1 : l > r ? 1 : 0;
  }
  eq(o: RationalLike): boolean {
    return this.cmp(o) === 0;
  }
  lt(o: RationalLike): boolean {
    return this.cmp(o) < 0;
  }
  le(o: RationalLike): boolean {
    return this.cmp(o) <= 0;
  }
  gt(o: RationalLike): boolean {
    return this.cmp(o) > 0;
  }
  ge(o: RationalLike): boolean {
    return this.cmp(o) >= 0;
  }
  isZero(): boolean {
    return this.n === 0n;
  }
  sign(): -1 | 0 | 1 {
    return this.n < 0n ? -1 : this.n > 0n ? 1 : 0;
  }
  isInteger(): boolean {
    return this.d === 1n;
  }

  floor(): bigint {
    return floorDiv(this.n, this.d);
  }
  ceil(): bigint {
    return -floorDiv(-this.n, this.d);
  }

  /** Round half away from zero to `dp` decimal places (A3, A6). */
  roundHalfUp(dp: number): Rational {
    const s = 10n ** BigInt(dp);
    const y = this.mul(s).abs();
    const k = y.add(Rational.of(1n, 2n)).floor();
    return Rational.of(this.n < 0n ? -k : k, s);
  }

  /** Fixed-point decimal string with exactly `dp` places, rounded half-up. */
  toFixed(dp: number): string {
    const r = this.roundHalfUp(dp);
    const s = 10n ** BigInt(dp);
    const scaled = r.n * (s / r.d);
    const neg = scaled < 0n;
    const abs = neg ? -scaled : scaled;
    const str = abs.toString().padStart(dp + 1, '0');
    const int = dp === 0 ? str : str.slice(0, -dp);
    const frac = dp === 0 ? '' : '.' + str.slice(-dp);
    return (neg ? '-' : '') + int + frac;
  }

  /** Approximate float — for chart geometry only, never for money or share math. */
  toNumber(): number {
    // Keep precision for large values by scaling.
    const intPart = this.n / this.d;
    const rem = this.n % this.d;
    return Number(intPart) + Number(rem) / Number(this.d);
  }

  toString(): string {
    return this.d === 1n ? this.n.toString() : `${this.n}/${this.d}`;
  }

  static min(a: Rational, b: Rational): Rational {
    return a.le(b) ? a : b;
  }
  static max(a: Rational, b: Rational): Rational {
    return a.ge(b) ? a : b;
  }
  static sum(xs: Iterable<RationalLike>): Rational {
    let acc = Rational.ZERO;
    for (const x of xs) acc = acc.add(x);
    return acc;
  }
}

export const R = Rational.from;
export const ZERO = Rational.ZERO;
export const ONE = Rational.ONE;

/** Integer share count → Rational. */
export function shares(n: bigint | number): Rational {
  return Rational.from(typeof n === 'number' ? BigInt(n) : n);
}
