// The strategies window's tree (pure logic): folders inside the root, strategies in folders, their order,
// numbers (#1, #2 …) and moves. Saved as the app's strategy-layout.json.
export const ROOT = "root";

export interface Folder { id: string; name: string; parent: string; order: number; open: boolean }
export interface ItemPos { folder: string; order: number; num: number }
export interface Layout { folders: Folder[]; items: Record<string, ItemPos> }
/** A node key: "f:<folder id>" or "s:<strategy id>". */
export type Key = string;
export interface Row { key: Key; kind: "folder" | "strategy"; id: string; depth: number }

const isObj = (x: unknown): x is Record<string, unknown> => !!x && typeof x === "object" && !Array.isArray(x);

/** Clean a saved layout for the strategies that exist now: unknown folders → root, new strategies at the end. */
export function normLayout(raw: unknown, ids: string[]): Layout {
  const r = isObj(raw) ? raw : {};
  const folders: Folder[] = (Array.isArray(r.folders) ? r.folders : []).filter(isObj).map((f, i) => ({
    id: String(f.id ?? `f${i}`), name: String(f.name ?? "").slice(0, 60), parent: String(f.parent ?? ROOT), order: Number(f.order ?? i) || 0, open: f.open !== false,
  })).filter((f) => f.id && f.id !== ROOT);
  const fids = new Set(folders.map((f) => f.id));
  for (const f of folders) if (f.parent !== ROOT && (!fids.has(f.parent) || f.parent === f.id)) f.parent = ROOT;
  // no cycles: a folder whose ancestors loop goes to the root
  for (const f of folders) { const seen = new Set<string>(); let p = f.parent; while (p !== ROOT) { if (seen.has(p)) { f.parent = ROOT; break; } seen.add(p); p = folders.find((x) => x.id === p)?.parent ?? ROOT; } }
  const src = isObj(r.items) ? r.items : {};
  const items: Record<string, ItemPos> = {};
  let maxOrder = 0, maxNum = 0;
  for (const id of ids) {
    const x = src[id];
    if (isObj(x)) {
      const folder = fids.has(String(x.folder)) ? String(x.folder) : ROOT;
      items[id] = { folder, order: Number(x.order) || 0, num: Math.max(0, Math.round(Number(x.num) || 0)) };
      maxOrder = Math.max(maxOrder, items[id].order); maxNum = Math.max(maxNum, items[id].num);
    }
  }
  for (const id of ids) if (!items[id]) items[id] = { folder: ROOT, order: ++maxOrder, num: ++maxNum };
  return { folders, items };
}

/** Children of a folder, folders first, each in its order. */
export function children(l: Layout, folder: string): Key[] {
  const fs = l.folders.filter((f) => f.parent === folder).sort((a, b) => a.order - b.order || a.name.localeCompare(b.name)).map((f) => `f:${f.id}`);
  const ss = Object.entries(l.items).filter(([, p]) => p.folder === folder).sort((a, b) => a[1].order - b[1].order || a[0].localeCompare(b[0])).map(([id]) => `s:${id}`);
  return [...fs, ...ss];
}

/** All strategies under a folder (any depth). */
export function strategiesIn(l: Layout, folder: string): string[] {
  const out: string[] = [];
  const walk = (f: string) => { for (const k of children(l, f)) { if (k.startsWith("s:")) out.push(k.slice(2)); else walk(k.slice(2)); } };
  walk(folder);
  return out;
}

/** Rows to draw (open folders expanded). `show`: strategies that pass the filter (folders without any are hidden). */
export function flatten(l: Layout, show?: (id: string) => boolean): Row[] {
  const rows: Row[] = [];
  const walk = (f: string, depth: number) => {
    for (const k of children(l, f)) {
      const id = k.slice(2);
      if (k.startsWith("s:")) { if (!show || show(id)) rows.push({ key: k, kind: "strategy", id, depth }); continue; }
      if (show && !strategiesIn(l, id).some(show)) continue;
      rows.push({ key: k, kind: "folder", id, depth });
      const fo = l.folders.find((x) => x.id === id);
      if (fo?.open || show) walk(id, depth + 1);
    }
  };
  walk(ROOT, 0);
  return rows;
}

export function newFolder(l: Layout, parent: string, name: string): [Layout, string] {
  let n = l.folders.length;
  while (l.folders.some((f) => f.id === `f${n}`)) n++;
  const id = `f${n}`;
  const order = Math.max(0, ...l.folders.filter((f) => f.parent === parent).map((f) => f.order)) + 1;
  return [{ ...l, folders: [...l.folders, { id, name: name || `New Folder ${n}`, parent, order, open: true }] }, id];
}

export const renameFolder = (l: Layout, id: string, name: string): Layout => ({ ...l, folders: l.folders.map((f) => (f.id === id ? { ...f, name: name.slice(0, 60) } : f)) });
export const toggleFolder = (l: Layout, id: string): Layout => ({ ...l, folders: l.folders.map((f) => (f.id === id ? { ...f, open: !f.open } : f)) });

/** Delete a folder: its strategies and sub-folders move up to its parent (strategy files are never deleted here). */
export function deleteFolder(l: Layout, id: string): Layout {
  const f = l.folders.find((x) => x.id === id);
  if (!f) return l;
  const items = { ...l.items };
  for (const [k, p] of Object.entries(items)) if (p.folder === id) items[k] = { ...p, folder: f.parent };
  return { folders: l.folders.filter((x) => x.id !== id).map((x) => (x.parent === id ? { ...x, parent: f.parent } : x)), items };
}

const parentOf = (l: Layout, key: Key) => key.startsWith("f:") ? l.folders.find((f) => f.id === key.slice(2))?.parent ?? ROOT : l.items[key.slice(2)]?.folder ?? ROOT;

/** Move within its own folder: to the top, one up, one down, to the bottom (among folders or among strategies). */
export function move(l: Layout, key: Key, how: "top" | "up" | "down" | "bottom"): Layout {
  const par = parentOf(l, key);
  const same = children(l, par).filter((k) => k[0] === key[0]);
  const i = same.indexOf(key);
  if (i < 0) return l;
  const next = [...same];
  next.splice(i, 1);
  const j = how === "top" ? 0 : how === "bottom" ? next.length : how === "up" ? Math.max(0, i - 1) : Math.min(next.length, i + 1);
  next.splice(j, 0, key);
  return reorder(l, next);
}

function reorder(l: Layout, keys: Key[]): Layout {
  const items = { ...l.items };
  let folders = l.folders;
  keys.forEach((k, i) => {
    if (k.startsWith("s:")) items[k.slice(2)] = { ...items[k.slice(2)], order: i + 1 };
    else folders = folders.map((f) => (f.id === k.slice(2) ? { ...f, order: i + 1 } : f));
  });
  return { folders, items };
}

/** Is `a` the folder `b` or inside it? */
function within(l: Layout, a: string, b: string): boolean { let p: string | undefined = a; while (p && p !== ROOT) { if (p === b) return true; p = l.folders.find((f) => f.id === p)?.parent; } return b === ROOT; }

/** Move nodes into a folder (at its end); a folder never goes into itself. */
export function moveTo(l: Layout, keys: Key[], folder: string): Layout {
  let out = l;
  for (const k of keys) {
    const end = children(out, folder).filter((x) => x[0] === k[0]).length + 1;
    if (k.startsWith("s:")) { const id = k.slice(2); if (out.items[id]) out = { ...out, items: { ...out.items, [id]: { ...out.items[id], folder, order: end } } }; }
    else { const id = k.slice(2); if (id === folder || within(out, folder, id)) continue; out = { ...out, folders: out.folders.map((f) => (f.id === id ? { ...f, parent: folder, order: end } : f)) }; }
  }
  return out;
}

/** Number every strategy #1, #2 … from top to bottom of the tree. */
export function renumber(l: Layout): Layout {
  const items = { ...l.items };
  strategiesIn(l, ROOT).forEach((id, i) => { items[id] = { ...items[id], num: i + 1 }; });
  return { ...l, items };
}

/** After a delete: numbers without gaps, in their old order. */
export function compactNumbers(l: Layout): Layout {
  const items = { ...l.items };
  Object.entries(items).sort((a, b) => a[1].num - b[1].num).forEach(([id], i) => { items[id] = { ...items[id], num: i + 1 }; });
  return { ...l, items };
}

/** Add a strategy (copy / new) into a folder with the next free number. */
export function addItem(l: Layout, id: string, folder: string): Layout {
  const num = Math.max(0, ...Object.values(l.items).map((p) => p.num)) + 1;
  const order = Math.max(0, ...Object.values(l.items).filter((p) => p.folder === folder).map((p) => p.order)) + 1;
  return { ...l, items: { ...l.items, [id]: { folder, order, num } } };
}

export const removeItem = (l: Layout, id: string): Layout => { const items = { ...l.items }; delete items[id]; return compactNumbers({ ...l, items }); };

/** Range of strategy rows between two keys (Shift + click). */
export function range(rows: Row[], a: Key, b: Key): Key[] {
  const i = rows.findIndex((r) => r.key === a), j = rows.findIndex((r) => r.key === b);
  if (i < 0 || j < 0) return [b];
  return rows.slice(Math.min(i, j), Math.max(i, j) + 1).map((r) => r.key);
}

/** Folders of the AI test set (owner 2026-11-28/29): inside «ИИ тест» a folder per market (BTC) regime — the strategy
 * id says which: «ai-up-…» rising, «ai-flat-…» calm, «ai-sh-…» falling (shorts, futures only) — and inside each a folder
 * per horizon taken from the name («скальп», «интрадей», «свинг»). An «ai-…» strategy without a regime goes straight into
 * the horizon folder under «ИИ тест». Folders that already exist (by name and place) are reused; AI folders left empty
 * are removed; the owner's other folders and strategies stay where they are. */
export const AI_HORIZONS: [string, string][] = [["скальп", "ИИ — скальп 1–15м"], ["интрадей", "ИИ — интрадей 15м–1ч"], ["свинг", "ИИ — свинг 1–24ч"]];
export const AI_REGIMES: [string, string][] = [["ai-up-", "↑ Рынок растёт"], ["ai-flat-", "= Рынок спокойный"], ["ai-sh-", "↓ Рынок падает — шорты (только фьючерсы)"]];
export const AI_ROOT = "ИИ тест";
/** Kraken copies (owner 2026-12-06 «сделай папки так чтобы было понятно … чтобы не путаться»): «…-mg» margin and «…-pf»
 *  perpetual strategies get their own top folders, inside them longs and shorts by market regime, then the horizon. */
export const AI_MARKETS: [string, string][] = [["-mg", "ИИ маржа (Kraken)"], ["-pf", "ИИ перпы — фьючерсы (Kraken)"]];
export const AI_SIDES: [string, string][] = [["ai-up-", "↑ Лонги — рынок растёт"], ["ai-flat-", "= Лонги — рынок спокойный"], ["ai-sh-", "↓ Шорты — рынок падает"]];
export function aiFolders(l: Layout, names: Record<string, string>): Layout {
  const find = (name: string, parent: string): string => {
    const f = l.folders.find((x) => x.name === name && x.parent === parent);
    if (f) return f.id;
    let id: string;
    [l, id] = newFolder(l, parent, name);
    return id;
  };
  const root = find(AI_ROOT, ROOT);
  const items = { ...l.items };
  const ai = Object.keys(items).filter((id) => id.startsWith("ai-")).sort();
  const groups = new Map<string, string[]>();
  for (const id of ai) {
    const mk = AI_MARKETS.find(([suf]) => id.endsWith(suf));
    const reg = (mk ? AI_SIDES : AI_REGIMES).find(([pre]) => id.startsWith(pre));
    const hz = AI_HORIZONS.find(([word]) => (names[id] ?? "").includes(`(${word}`));
    if (!hz) continue;
    const top = mk ? find(mk[1], ROOT) : root;
    const parent = reg ? find(reg[1], top) : top;
    const fid = find(hz[1], parent);
    groups.set(fid, [...(groups.get(fid) ?? []), id]);
  }
  for (const [fid, ids] of groups) ids.forEach((id, i) => { items[id] = { ...items[id], folder: fid, order: i + 1 }; });
  l = { ...l, items };
  // AI folders left empty (an older set's) go away
  const aiNames = new Set([AI_ROOT, ...AI_HORIZONS.map((x) => x[1]), ...AI_REGIMES.map((x) => x[1]), ...AI_MARKETS.map((x) => x[1]), ...AI_SIDES.map((x) => x[1])]);
  for (;;) {
    const empty = l.folders.find((f) => aiNames.has(f.name) && f.name !== AI_ROOT && !l.folders.some((c) => c.parent === f.id) && !Object.values(l.items).some((p) => p.folder === f.id));
    if (!empty) break;
    l = deleteFolder(l, empty.id);
  }
  return l;
}
