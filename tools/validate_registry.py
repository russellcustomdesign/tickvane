#!/usr/bin/env python3
"""Validate docs/blocks/registry.json and the block prompt files.

Usage: python tools/validate_registry.py [repo_root] [--json out.json]
Exit code 0 = all checks pass. Ships in the repo; run before every commit.
"""
import json, os, re, sys, datetime

STAGES = ["S0", "S1", "S2", "S3", "S4", "S5", "S6", "S7"]
MS_ORDER = {"M1": 1, "M2": 2, "M3": 3, "M4": 4, "M5": 5}
REQUIRED_FIELDS = ["id", "name_ru", "name_en", "domain", "milestone", "depends_on",
                   "master_sections", "stage", "flags", "responsibility", "contract",
                   "owns", "definition_of_done", "tests", "extension_points", "must_not"]
PROMPT_SECTIONS = ["## Parent", "## Responsibility", "## Public contract", "## Depends on",
                   "## Owns", "## Definition of done", "## Required tests",
                   "## Extension points", "## Must not", "## Upgrade protocol", "## Status reporting"]
AI_FORBIDDEN = {"credentials", "adapter-coinbase-private", "wallet-signing", "emergency-controls"}


def run(root):
    reg_path = os.path.join(root, "docs/blocks/registry.json")
    reg = json.load(open(reg_path, encoding="utf-8"))
    blocks = reg["blocks"]
    by_id = {b["id"]: b for b in blocks}
    checks = []

    def add(cid, title, ok, details):
        checks.append({"id": cid, "title": title, "ok": bool(ok), "details": details})

    # 1 fields
    missing = [f"{b.get('id','?')}: {f}" for b in blocks for f in REQUIRED_FIELDS if f not in b]
    add("fields", "Every block has all required fields", not missing, missing or f"{len(blocks)} blocks OK")

    # 2 unique ids
    ids = [b["id"] for b in blocks]
    dups = sorted({i for i in ids if ids.count(i) > 1})
    add("unique", "Block IDs are unique", not dups, dups or "no duplicates")

    # 3 deps exist
    bad = [f"{b['id']} → {d}" for b in blocks for d in b["depends_on"] if d not in by_id]
    add("deps-exist", "All dependencies point to existing blocks", not bad, bad or "all resolved")

    # 4 acyclic
    order, temp, perm, cycle = [], set(), set(), []
    def visit(n, path):
        if n in perm: return
        if n in temp:
            cycle.append(" → ".join(path + [n])); return
        temp.add(n)
        for d in by_id.get(n, {}).get("depends_on", []):
            if d in by_id: visit(d, path + [n])
        temp.discard(n); perm.add(n); order.append(n)
    for i in ids: visit(i, [])
    add("acyclic", "Dependency graph is acyclic", not cycle, cycle or f"topological order of {len(order)} blocks found")

    # 5 milestone order
    late = [f"{b['id']} ({b['milestone']}) needs {d} ({by_id[d]['milestone']})"
            for b in blocks for d in b["depends_on"]
            if d in by_id and MS_ORDER[by_id[d]["milestone"]] > MS_ORDER[b["milestone"]]]
    add("milestone-order", "No block depends on a block from a later milestone", not late, late or "OK")

    # 6 valid stages
    badst = [f"{b['id']}: {b['stage']}" for b in blocks if b["stage"] not in STAGES]
    add("stages", "Every block has a valid stage S0–S7", not badst, badst or "OK")

    # 7 evidence for stage >= S2
    noev = [b["id"] for b in blocks if STAGES.index(b["stage"]) >= 2 and not b.get("evidence")]
    add("evidence", "Blocks at S2+ record evidence", not noev, noev or "no block above S1 yet, or all have evidence")

    # 8 prompt files
    pf = []
    for b in blocks:
        d = os.path.join(root, "docs/blocks", b["id"])
        for f in ["PROMPT.md", "STATUS.md", "CHANGELOG.md"]:
            if not os.path.isfile(os.path.join(d, f)): pf.append(f"{b['id']}/{f} missing")
        p = os.path.join(d, "PROMPT.md")
        if os.path.isfile(p):
            txt = open(p, encoding="utf-8").read()
            for s in PROMPT_SECTIONS:
                if s not in txt: pf.append(f"{b['id']}/PROMPT.md lacks '{s}'")
            if "MASTER_PROMPT.md" not in txt: pf.append(f"{b['id']}/PROMPT.md not linked to master")
    add("prompt-files", "Each block has PROMPT/STATUS/CHANGELOG with all sections and a master link", not pf, pf or "all complete")

    # 9 master sections referenced exist
    mp = open(os.path.join(root, "docs/MASTER_PROMPT.md"), encoding="utf-8").read()
    heads = set(re.findall(r"^#{2,3} (\d+(?:\.\d+)?)[. ]", mp, re.M))
    def sec_ok(s):
        return s in heads or s.split(".")[0] in heads
    badsec = [f"{b['id']}: §{s}" for b in blocks for s in b["master_sections"] if not sec_ok(s)]
    add("master-sections", "Referenced master-prompt sections exist", not badsec, badsec or "all found")

    # 10 required capabilities
    req = reg.get("required_capabilities", {})
    miss = []
    for cap, tgt in req.items():
        for t in (tgt if isinstance(tgt, list) else [tgt]):
            if t not in by_id: miss.append(f"{cap} → {t}")
    add("capabilities", "Every capability required by the master prompt has its own block", not miss, miss or f"{len(req)} capabilities mapped")

    # 11 acceptance criteria
    acc = reg.get("acceptance", {})
    badac = [f"{a} → {x}" for a, xs in acc.items() for x in xs if x != "*" and x not in by_id]
    add("acceptance", "Acceptance criteria reference existing blocks", not badac, badac or f"{len(acc)} criteria mapped")

    # 12 risk gateway in path
    ok_risk = "risk-gateway" in by_id.get("execution-engine", {}).get("depends_on", [])
    direct_exec = [b["id"] for b in blocks if b["id"] != "execution-engine" and b["id"].startswith("adapter-")
                   and "execution-engine" in b["depends_on"]]
    add("risk-path", "Execution depends on the risk gateway (mandatory control in path)", ok_risk and not direct_exec,
        "execution-engine → risk-gateway" if ok_risk else "execution-engine does not depend on risk-gateway")

    # 13 AI isolation
    def closure(n, seen=None):
        seen = seen if seen is not None else set()
        for d in by_id.get(n, {}).get("depends_on", []):
            if d not in seen: seen.add(d); closure(d, seen)
        return seen
    leaks = []
    if "ai-tools" in by_id:
        leaks = sorted(closure("ai-tools") & AI_FORBIDDEN)
    add("ai-isolation", "AI tools cannot reach credentials, private trading or wallet blocks", not leaks,
        leaks or "ai-tools closure contains none of: " + ", ".join(sorted(AI_FORBIDDEN)))

    # 14 each milestone non-empty
    empty = [m for m in MS_ORDER if not any(b["milestone"] == m for b in blocks)]
    add("milestones", "Every milestone has blocks", not empty, empty or "M1–M5 populated")

    passed = sum(c["ok"] for c in checks)
    return {"generated_at": datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="seconds"),
            "validator": "tools/validate_registry.py", "passed": passed, "total": len(checks),
            "ok": passed == len(checks), "checks": checks, "build_order": order}


if __name__ == "__main__":
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    root = args[0] if args else "."
    res = run(root)
    if "--json" in sys.argv:
        out = sys.argv[sys.argv.index("--json") + 1]
        json.dump(res, open(out, "w", encoding="utf-8"), ensure_ascii=False, indent=2)
    for c in res["checks"]:
        print(("PASS " if c["ok"] else "FAIL ") + c["title"])
        if not c["ok"]:
            for d in (c["details"] if isinstance(c["details"], list) else [c["details"]]):
                print("     -", d)
    print(f"{res['passed']}/{res['total']} checks passed")
    sys.exit(0 if res["ok"] else 1)
