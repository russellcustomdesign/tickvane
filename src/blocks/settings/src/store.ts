// Block `settings`: typed, versioned, migratable settings store. Contract v1.
// Persistence goes through a backend interface so the shell can plug in a Tauri file backend.

export type Validator<T> = (v: unknown) => v is T;

export interface SettingDef<T = unknown> {
  /** Name inside the namespace, e.g. "locale" in "app.locale". */
  name: string;
  default: T | (() => T);
  validate: Validator<T>;
  /** Localization key for the setting label (used in error messages). */
  labelKey?: string;
}

/** Migrates the raw values of one namespace from version `from` to `from + 1`. */
export type Migration = (values: Record<string, unknown>) => Record<string, unknown>;

export interface NamespaceDef {
  namespace: string;
  version: number;
  settings: SettingDef[];
  /** migrations[k] upgrades version k → k+1 */
  migrations?: Record<number, Migration>;
}

export interface SettingsBackend {
  read(): Promise<string | null>;
  write(text: string): Promise<void>;
  /** Keep a copy of an unreadable file before it is replaced. */
  backup(text: string): Promise<void>;
}

export type SetResult = { ok: true } | { ok: false; errorKey: "settings.error.invalid" | "settings.error.unknown"; params: { setting: string } };

interface FileDoc {
  format: "ctt-settings";
  versions: Record<string, number>;
  values: Record<string, unknown>;
}

const SECRET_NAME = /(secret|password|passphrase|api[_-]?key|private[_-]?key|seed|mnemonic|token)/i;
const NAME_RE = /^[a-z][a-zA-Z0-9]*(\.[a-z][a-zA-Z0-9]*)*$/;

export class SettingsStore {
  private defs = new Map<string, SettingDef>();
  private namespaces = new Map<string, NamespaceDef>();
  private values = new Map<string, unknown>();
  /** Keys from newer versions or removed blocks: kept and written back unchanged. */
  private unknown: Record<string, unknown> = {};
  private listeners = new Map<string, Set<(v: unknown) => void>>();
  private writeChain: Promise<void> = Promise.resolve();
  recoveredFromCorruption = false;

  constructor(private backend: SettingsBackend) {}

  register(ns: NamespaceDef): void {
    if (!NAME_RE.test(ns.namespace)) throw new Error(`bad namespace ${ns.namespace}`);
    if (this.namespaces.has(ns.namespace)) throw new Error(`namespace already registered: ${ns.namespace}`);
    for (const d of ns.settings) {
      const key = `${ns.namespace}.${d.name}`;
      if (!NAME_RE.test(key)) throw new Error(`bad setting name ${key}`);
      if (SECRET_NAME.test(d.name)) throw new Error(`secrets do not belong in settings (use credentials block): ${key}`);
      this.defs.set(key, d);
    }
    this.namespaces.set(ns.namespace, ns);
  }

  private dflt(d: SettingDef): unknown {
    return typeof d.default === "function" ? (d.default as () => unknown)() : d.default;
  }

  /** Load from the backend, run migrations, drop invalid values to defaults. */
  async load(): Promise<void> {
    const text = await this.backend.read();
    let doc: FileDoc | null = null;
    if (text !== null) {
      try {
        const parsed = JSON.parse(text);
        if (parsed?.format !== "ctt-settings" || typeof parsed.values !== "object" || parsed.values === null) throw new Error("format");
        doc = parsed as FileDoc;
      } catch {
        await this.backend.backup(text);
        this.recoveredFromCorruption = true;
      }
    }
    const raw: Record<string, unknown> = { ...(doc?.values ?? {}) };
    const versions = doc?.versions ?? {};
    let migrated = false;

    for (const ns of this.namespaces.values()) {
      let v = versions[ns.namespace] ?? (doc ? 0 : ns.version);
      if (v > ns.version) continue; // file from a newer app: leave values, don't downgrade
      const prefix = ns.namespace + ".";
      let local: Record<string, unknown> = Object.fromEntries(Object.entries(raw).filter(([k]) => k.startsWith(prefix)).map(([k, val]) => [k.slice(prefix.length), val]));
      if (v < ns.version) migrated = true;
      while (v < ns.version) {
        const m = ns.migrations?.[v];
        if (m) local = m(local);
        v++;
      }
      for (const k of Object.keys(raw)) if (k.startsWith(prefix)) delete raw[k];
      for (const [k, val] of Object.entries(local)) raw[prefix + k] = val;
    }

    this.values.clear();
    this.unknown = {};
    for (const [k, val] of Object.entries(raw)) {
      const d = this.defs.get(k);
      if (!d) { this.unknown[k] = val; continue; }
      if (d.validate(val)) this.values.set(k, val);
    }
    if (doc === null || this.recoveredFromCorruption || migrated) await this.persist();
  }

  get<T>(key: string): T {
    const d = this.defs.get(key);
    if (!d) throw new Error(`unknown setting ${key}`);
    return (this.values.has(key) ? this.values.get(key) : this.dflt(d)) as T;
  }

  async set(key: string, value: unknown): Promise<SetResult> {
    const d = this.defs.get(key);
    if (!d) return { ok: false, errorKey: "settings.error.unknown", params: { setting: key } };
    if (!d.validate(value)) return { ok: false, errorKey: "settings.error.invalid", params: { setting: d.labelKey ?? key } };
    this.values.set(key, value);
    await this.persist();
    for (const fn of this.listeners.get(key) ?? []) fn(value);
    return { ok: true };
  }

  async reset(key: string): Promise<void> {
    if (!this.defs.has(key)) return;
    this.values.delete(key);
    await this.persist();
    for (const fn of this.listeners.get(key) ?? []) fn(this.get(key));
  }

  subscribe(key: string, fn: (v: unknown) => void): () => void {
    if (!this.listeners.has(key)) this.listeners.set(key, new Set());
    this.listeners.get(key)!.add(fn);
    return () => this.listeners.get(key)?.delete(fn);
  }

  /** Bundle for export (master §10.8). Only explicitly set values plus unknown keys. */
  exportText(): string {
    return JSON.stringify(this.doc(), null, 2);
  }

  private doc(): FileDoc {
    const values: Record<string, unknown> = { ...this.unknown };
    for (const [k, v] of this.values) values[k] = v;
    const versions = Object.fromEntries([...this.namespaces.values()].map((n) => [n.namespace, n.version]));
    return { format: "ctt-settings", versions, values };
  }

  private persist(): Promise<void> {
    const text = this.exportText();
    this.writeChain = this.writeChain.then(() => this.backend.write(text)); // writes stay in order
    return this.writeChain;
  }
}

/** In-memory backend for tests and for the sandbox. */
export class MemoryBackend implements SettingsBackend {
  backups: string[] = [];
  writes = 0;
  constructor(public text: string | null = null) {}
  async read() { return this.text; }
  async write(t: string) { this.text = t; this.writes++; }
  async backup(t: string) { this.backups.push(t); }
}
