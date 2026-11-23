// Block `domain-types` (TS mirror). InstrumentKey, Envelope, error taxonomy, ULID ids. Contract v1.

export type MarketType = "spot" | "futures" | "dex-swap" | "unknown";
export type ContractType = "dated" | "perp-style" | "unknown";

export type InstrumentKeyError =
  | "bad_venue" | "bad_native_id" | "missing_chain_id" | "unexpected_chain_id"
  | "missing_contract_type" | "unexpected_contract_type" | "malformed";

export interface InstrumentKey {
  readonly venue: string;
  readonly market: MarketType;
  readonly contract?: ContractType;
  readonly chainId?: number;
  readonly nativeId: string;
}

const VENUE_RE = /^[a-z0-9-]{1,32}$/;
const okNative = (n: string) => n.length > 0 && n.length <= 128 && !n.includes(":") && !/\s/.test(n);

export function makeInstrumentKey(k: InstrumentKey): InstrumentKey {
  if (!VENUE_RE.test(k.venue)) throw new Error("bad_venue");
  if (!okNative(k.nativeId)) throw new Error("bad_native_id");
  if (k.market === "futures" && !k.contract) throw new Error("missing_contract_type");
  if ((k.market === "spot" || k.market === "dex-swap") && k.contract) throw new Error("unexpected_contract_type");
  if (k.market === "dex-swap" && k.chainId === undefined) throw new Error("missing_chain_id");
  if ((k.market === "spot" || k.market === "futures") && k.chainId !== undefined) throw new Error("unexpected_chain_id");
  return Object.freeze({ ...k, nativeId: k.market === "dex-swap" ? k.nativeId.toLowerCase() : k.nativeId });
}

export function formatInstrumentKey(k: InstrumentKey): string {
  return [k.venue, k.market, k.contract, k.chainId, k.nativeId].filter((p) => p !== undefined).join(":");
}

export function parseInstrumentKey(s: string): InstrumentKey {
  const p = s.split(":");
  const market = (["spot", "futures", "dex-swap"].includes(p[1]) ? p[1] : "unknown") as MarketType;
  if (market === "spot" && p.length === 3) return makeInstrumentKey({ venue: p[0], market, nativeId: p[2] });
  if (market === "futures" && p.length === 4) {
    const contract = (["dated", "perp-style"].includes(p[2]) ? p[2] : "unknown") as ContractType;
    return makeInstrumentKey({ venue: p[0], market, contract, nativeId: p[3] });
  }
  if (market === "dex-swap" && p.length === 4 && /^[0-9]+$/.test(p[2])) {
    return makeInstrumentKey({ venue: p[0], market, chainId: Number(p[2]), nativeId: p[3] });
  }
  throw new Error("malformed");
}

export type DataSourceKind = "live" | "replay" | "backtest" | "fixture";
export interface DataSource { kind: DataSourceKind; id: string }

/** Timestamps: nanoseconds since Unix epoch (UTC) as decimal strings on the wire, bigint in memory. */
export interface Envelope<T> {
  source: DataSource;
  tsExchange?: bigint;
  tsReceived: bigint;
  seq?: bigint;
  payload: T;
}

export const latencyMs = (e: Envelope<unknown>): number | undefined =>
  e.tsExchange === undefined ? undefined : Number((e.tsReceived - e.tsExchange) / 1_000_000n);

export const ERROR_CODES = [
  "network", "timeout", "rate_limited", "unauthorized", "permission_denied", "not_eligible",
  "invalid_request", "insufficient_funds", "order_not_found", "market_closed", "stale_data",
  "sequence_gap", "clock_skew", "unknown",
] as const;
export type ErrorCode = (typeof ERROR_CODES)[number];

export interface VenueError {
  code: ErrorCode;
  venue: string;
  providerCode?: string;
  providerMessage?: string;
  retryable: boolean;
}

export const venueErrorKey = (e: Pick<VenueError, "code">) => `error.venue.${e.code}`;

const ULID_RE = /^[0-9A-HJKMNP-TV-Z]{26}$/;
export type IdPrefix = "int" | "cli" | "stv" | "dst";
export const isTypedId = (s: string, prefix: IdPrefix): boolean =>
  s.startsWith(prefix + "_") && ULID_RE.test(s.slice(prefix.length + 1).toUpperCase()) && "01234567".includes(s[prefix.length + 1]);

export const CONTRACT_VERSION = 1;
