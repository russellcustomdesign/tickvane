// Block `domain-types` (TS mirror of src-tauri/crates/domain-types). Contract v1.
// Fixed-precision decimal on bigint. Never converts through JS number.

export const MAX_SCALE = 18;
export const MAX_DIGITS = 38;

export type DecimalErrorCode =
  | "empty" | "invalid_char" | "too_many_digits" | "scale_too_large"
  | "overflow" | "division_by_zero" | "invalid_increment";

export class DecimalError extends Error {
  constructor(public readonly code: DecimalErrorCode) { super(code); this.name = "DecimalError"; }
}

export type Rounding = "Down" | "Up" | "Floor" | "Ceiling" | "HalfUp" | "HalfEven";

const I128_MAX = (1n << 127n) - 1n;
const I128_MIN = -(1n << 127n);
const p10 = (n: number): bigint => 10n ** BigInt(n);
const abs = (v: bigint): bigint => (v < 0n ? -v : v);

function check(v: bigint): bigint {
  if (v > I128_MAX || v < I128_MIN) throw new DecimalError("overflow");
  return v;
}

// Integer division of n by d (> 0) with rounding; mirrors Rust div_round exactly.
function divRound(n: bigint, d: bigint, mode: Rounding): bigint {
  const q = n / d; // bigint division truncates toward zero, like Rust
  const r = n % d;
  if (r === 0n) return q;
  const neg = n < 0n;
  const away = neg ? q - 1n : q + 1n;
  const twice = abs(r) * 2n;
  switch (mode) {
    case "Down": return q;
    case "Up": return away;
    case "Floor": return neg ? q - 1n : q;
    case "Ceiling": return neg ? q : q + 1n;
    case "HalfUp": return twice >= d ? away : q;
    case "HalfEven": return twice > d || (twice === d && q % 2n !== 0n) ? away : q;
  }
}

export class Decimal {
  private constructor(readonly mantissa: bigint, readonly scale: number) {}

  static readonly ZERO = new Decimal(0n, 0);

  static of(mantissa: bigint, scale: number): Decimal {
    if (!Number.isInteger(scale) || scale < 0 || scale > MAX_SCALE) throw new DecimalError("scale_too_large");
    return new Decimal(check(mantissa), scale);
  }

  /** Strict machine format: optional '-', digits, optional '.digits'. Locale input → localization block. */
  static parse(s: string): Decimal {
    if (s.length === 0) throw new DecimalError("empty");
    const neg = s.startsWith("-");
    const body = neg ? s.slice(1) : s;
    const dot = body.indexOf(".");
    const intPart = dot < 0 ? body : body.slice(0, dot);
    const frac = dot < 0 ? "" : body.slice(dot + 1);
    if (intPart.length === 0 || (dot >= 0 && frac.length === 0)) throw new DecimalError("invalid_char");
    if (!/^[0-9]+$/.test(intPart) || (frac.length > 0 && !/^[0-9]+$/.test(frac))) throw new DecimalError("invalid_char");
    if (frac.length > MAX_SCALE) throw new DecimalError("scale_too_large");
    if ((intPart + frac).replace(/^0+/, "").length > MAX_DIGITS) throw new DecimalError("too_many_digits");
    const m = check(BigInt(intPart + frac));
    return new Decimal(neg ? -m : m, frac.length);
  }

  get isZero(): boolean { return this.mantissa === 0n; }
  get isNegative(): boolean { return this.mantissa < 0n; }

  private up(scale: number): bigint { return check(this.mantissa * p10(scale - this.scale)); }

  add(o: Decimal): Decimal { const s = Math.max(this.scale, o.scale); return new Decimal(check(this.up(s) + o.up(s)), s); }
  sub(o: Decimal): Decimal { const s = Math.max(this.scale, o.scale); return new Decimal(check(this.up(s) - o.up(s)), s); }

  mul(o: Decimal): Decimal {
    const m = check(this.mantissa * o.mantissa);
    const s = this.scale + o.scale;
    if (s <= MAX_SCALE) return new Decimal(m, s);
    return new Decimal(divRound(m, p10(s - MAX_SCALE), "HalfEven"), MAX_SCALE);
  }

  div(o: Decimal, scale: number, mode: Rounding): Decimal {
    if (o.mantissa === 0n) throw new DecimalError("division_by_zero");
    if (scale > MAX_SCALE) throw new DecimalError("scale_too_large");
    const exp = scale + o.scale - this.scale;
    let n = this.mantissa, d = o.mantissa;
    if (exp >= 0) n = check(n * p10(exp)); else d = check(d * p10(-exp));
    if (d < 0n) { n = -n; d = -d; }
    return new Decimal(divRound(n, d, mode), scale);
  }

  round(scale: number, mode: Rounding): Decimal {
    if (scale > MAX_SCALE) throw new DecimalError("scale_too_large");
    if (scale >= this.scale) return new Decimal(this.up(scale), scale);
    return new Decimal(divRound(this.mantissa, p10(this.scale - scale), mode), scale);
  }

  quantize(increment: Decimal, mode: Rounding): Decimal {
    if (increment.mantissa <= 0n) throw new DecimalError("invalid_increment");
    const s = Math.max(this.scale, increment.scale);
    const inc = increment.up(s);
    return new Decimal(check(divRound(this.up(s), inc, mode) * inc), s);
  }

  normalize(): Decimal {
    let m = this.mantissa, s = this.scale;
    while (s > 0 && m % 10n === 0n) { m /= 10n; s--; }
    return new Decimal(m, s);
  }

  cmp(o: Decimal): -1 | 0 | 1 {
    const s = Math.max(this.scale, o.scale);
    const a = this.mantissa * p10(s - this.scale), b = o.mantissa * p10(s - o.scale); // bigint: no overflow
    return a < b ? -1 : a > b ? 1 : 0;
  }
  eq(o: Decimal): boolean { return this.cmp(o) === 0; }

  toString(): string {
    const neg = this.mantissa < 0n;
    const digits = abs(this.mantissa).toString();
    const s = this.scale;
    let body: string;
    if (s === 0) body = digits;
    else if (digits.length > s) body = `${digits.slice(0, digits.length - s)}.${digits.slice(digits.length - s)}`;
    else body = `0.${"0".repeat(s - digits.length)}${digits}`;
    return neg ? `-${body}` : body;
  }

  /** Wire format is always the canonical string, never a JSON number. */
  toJSON(): string { return this.toString(); }
}

declare const brand: unique symbol;
export type Price = Decimal & { readonly [brand]: "Price" };
export type Size = Decimal & { readonly [brand]: "Size" };
export const price = (s: string): Price => Decimal.parse(s) as Price;
export const size = (s: string): Size => Decimal.parse(s) as Size;

export interface Money { amount: Decimal; asset: string }
