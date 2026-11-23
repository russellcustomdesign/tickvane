#!/usr/bin/env python3
"""Fail if binary floating point appears in price/size code paths (master §8.3, domain-types DoD).

Add a path to PRICE_PATHS when a block starts handling prices or sizes.
A line may opt out with the marker `no-float-check: allow <reason>` (reviewed in code review).
"""
import os, re, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PRICE_PATHS = [
    "src-tauri/crates/domain-types/src",
    "src/blocks/domain-types/src/decimal.ts",
    "src/blocks/localization/src/number.ts",
    "src-tauri/crates/market-ingestion/src",
    "src-tauri/crates/adapter-coinbase-public/src",
    "src-tauri/crates/execution-engine/src",
]
RUST = re.compile(r"\b(f32|f64)\b")
TS = re.compile(r"\b(parseFloat|toFixed|toPrecision|Number\s*\(|Math\.round)\b")

def files(p):
    full = os.path.join(ROOT, p)
    if os.path.isfile(full):
        yield full
    elif os.path.isdir(full):
        for d, _, fs in os.walk(full):
            for f in fs:
                if f.endswith((".rs", ".ts")):
                    yield os.path.join(d, f)

bad = []
for p in PRICE_PATHS:
    for f in files(p):
        rx = RUST if f.endswith(".rs") else TS
        for i, line in enumerate(open(f, encoding="utf-8"), 1):
            code = line.split("//")[0]
            if rx.search(code) and "no-float-check: allow" not in line:
                bad.append(f"{os.path.relpath(f, ROOT)}:{i}: {line.strip()}")

if bad:
    print("FAIL binary float in price/size path:")
    print("\n".join("  " + b for b in bad))
    sys.exit(1)
print(f"PASS no binary float in {len(PRICE_PATHS)} price/size paths")
