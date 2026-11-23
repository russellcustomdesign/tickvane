// Public contract of block `localization` (v1). Other blocks import only from here.
import type { VenueError } from "../domain-types/index.ts";
import { venueErrorKey } from "../domain-types/index.ts";
import type { Params } from "./src/i18n.ts";

export * from "./src/i18n.ts";
export * from "./src/number.ts";
export * from "./src/datetime.ts";

/** Exchange error → localized message key + params. Raw provider code stays available for diagnostics. */
export function mapVenueError(e: VenueError): { key: string; params: Params; detailsKey?: string; detailsParams?: Params } {
  const out: { key: string; params: Params; detailsKey?: string; detailsParams?: Params } = { key: venueErrorKey(e), params: { venue: e.venue } };
  if (e.providerCode) { out.detailsKey = "error.details"; out.detailsParams = { code: e.providerCode }; }
  return out;
}
