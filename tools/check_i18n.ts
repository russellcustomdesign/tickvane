// CI check for block `localization` (master §2): key parity, placeholders, plural forms,
// every venue error code translated, every literal t("key") used in src/ exists.
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { CATALOGS, LOCALES, REQUIRED_PLURALS, placeholders } from "../src/blocks/localization/index.ts";
import { ERROR_CODES } from "../src/blocks/domain-types/index.ts";

const root = fileURLToPath(new URL("..", import.meta.url));
const problems: string[] = [];
const base = CATALOGS["en-US"];

for (const l of LOCALES) {
  const cat = CATALOGS[l];
  for (const k of Object.keys(base)) if (!(k in cat)) problems.push(`${l}: missing key ${k}`);
  for (const k of Object.keys(cat)) if (!(k in base)) problems.push(`${l}: extra key ${k}`);
  for (const [k, v] of Object.entries(cat)) {
    if (k in base && placeholders(v).join() !== placeholders(base[k]).join()) problems.push(`${l}: placeholders differ in ${k}`);
    if (typeof v === "object") for (const c of REQUIRED_PLURALS[l]) if (!(c in v)) problems.push(`${l}: ${k} lacks plural '${c}'`);
    if (typeof v === "string" && !v.trim()) problems.push(`${l}: empty ${k}`);
  }
  for (const c of ERROR_CODES) if (!(`error.venue.${c}` in cat)) problems.push(`${l}: no message for error code ${c}`);
}

function walk(dir: string): string[] {
  return readdirSync(dir).flatMap((f) => {
    const p = join(dir, f);
    return statSync(p).isDirectory() ? (f === "test" || f === "node_modules" ? [] : walk(p)) : p.endsWith(".ts") || p.endsWith(".tsx") ? [p] : [];
  });
}
let used = 0;
for (const f of walk(join(root, "src"))) {
  for (const m of readFileSync(f, "utf8").matchAll(/\bt\(\s*["'`]([a-z0-9_.-]+)["'`]/g)) {
    used++;
    if (!(m[1] in base)) problems.push(`${relative(root, f)}: uses unknown key ${m[1]}`);
  }
}

if (problems.length) {
  console.log("FAIL i18n:\n" + problems.map((p) => "  " + p).join("\n"));
  process.exit(1);
}
console.log(`PASS i18n: ${Object.keys(base).length} keys × ${LOCALES.length} locales, ${ERROR_CODES.length} error codes, ${used} literal uses in src/`);
