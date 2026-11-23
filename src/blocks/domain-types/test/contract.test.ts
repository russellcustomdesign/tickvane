import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import {
  Decimal, DecimalError, type Rounding, price, size,
  parseInstrumentKey, formatInstrumentKey, makeInstrumentKey, ERROR_CODES, venueErrorKey, isTypedId, latencyMs,
} from "../index.ts";

const vecPath = fileURLToPath(new URL("../../../../fixtures/domain-types/decimal_vectors.tsv", import.meta.url));
const rows = readFileSync(vecPath, "utf8").split("\n").filter((l) => l.trim() && !l.startsWith("#")).map((l) => l.split("\t"));

const show = (f: () => Decimal): string => {
  try { return f().toString(); } catch (e) { if (e instanceof DecimalError) return `ERR:${e.code}`; throw e; }
};
const sm = (arg: string): [number, Rounding] => { const [s, m] = arg.split(":"); return [Number(s), m as Rounding]; };
const d = Decimal.parse;

test("shared decimal vectors (same file as Rust)", () => {
  assert.ok(rows.length >= 50);
  const fails: string[] = [];
  for (const [op, a, b, arg, want] of rows) {
    let got: string;
    switch (op) {
      case "parse": got = show(() => d(a)); break;
      case "add": got = show(() => d(a).add(d(b))); break;
      case "sub": got = show(() => d(a).sub(d(b))); break;
      case "mul": got = show(() => d(a).mul(d(b))); break;
      case "cmp": got = String(d(a).cmp(d(b))); break;
      case "round": got = show(() => d(a).round(...sm(arg))); break;
      case "quantize": got = show(() => d(a).quantize(d(b), arg as Rounding)); break;
      case "div": got = show(() => d(a).div(d(b), ...sm(arg))); break;
      case "normalize": got = d(a).normalize().toString(); break;
      default: throw new Error(`unknown op ${op}`);
    }
    if (got !== want) fails.push(`${op} ${a} ${b} ${arg}: want ${want}, got ${got}`);
  }
  assert.deepEqual(fails, []);
});

test("JSON wire format is a string, never a number", () => {
  assert.equal(JSON.stringify({ p: d("0.10") }), '{"p":"0.10"}');
});

test("price × size keeps exact precision", () => {
  assert.equal(price("65000.01").mul(size("0.002")).toString(), "130.00002");
});

test("instrument keys roundtrip and validate", () => {
  for (const s of ["coinbase:spot:BTC-USD", "coinbase:futures:perp-style:BIP-20DEC30-CDE", "uniswap:dex-swap:1:0xabc"]) {
    assert.equal(formatInstrumentKey(parseInstrumentKey(s)), s);
  }
  assert.equal(parseInstrumentKey("uniswap:dex-swap:1:0xABC").nativeId, "0xabc");
  assert.throws(() => makeInstrumentKey({ venue: "coinbase", market: "futures", nativeId: "X" }), /missing_contract_type/);
  assert.throws(() => parseInstrumentKey("coinbase:spot"), /malformed/);
});

test("error codes match the Rust enum list and map to keys", () => {
  assert.equal(new Set(ERROR_CODES).size, 14);
  assert.equal(venueErrorKey({ code: "rate_limited" }), "error.venue.rate_limited");
});

test("typed ids and latency", () => {
  assert.ok(isTypedId("int_01JD3V7Q8M9N0P1Q2R3S4T5V6W", "int"));
  assert.ok(!isTypedId("cli_01JD3V7Q8M9N0P1Q2R3S4T5V6W", "int"));
  assert.ok(!isTypedId("int_8ZZZZZZZZZZZZZZZZZZZZZZZZZ", "int"));
  assert.equal(latencyMs({ source: { kind: "fixture", id: "t" }, tsExchange: 1_000_000_000n, tsReceived: 1_150_000_000n, payload: 0 }), 150);
});
