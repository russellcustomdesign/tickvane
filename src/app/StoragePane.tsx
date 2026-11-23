// Settings → Storage: what Tickvane keeps on disk, how big it is, and cleaning it (best effort, files in use are skipped).
import { useEffect, useState } from "react";
import { useI18n } from "./i18n.tsx";
import { storageApi, type StorageArea } from "./demo.ts";

const ACTIONS: Record<string, { label: string; days?: number; confirm?: boolean }[]> = {
  recordings: [{ label: "storage.older", days: 7 }, { label: "storage.all", confirm: true }],
  journal: [{ label: "storage.older", days: 90 }, { label: "storage.all", confirm: true }],
  webview: [{ label: "storage.clear" }],
  other: [],
};

export function StoragePane() {
  const { t, locale } = useI18n();
  const [areas, setAreas] = useState<StorageArea[] | null>(null);
  const [armed, setArmed] = useState<string | null>(null);
  const [result, setResult] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const load = () => { storageApi.info().then(setAreas).catch(() => setAreas([])); };
  useEffect(load, []);
  const size = (b: number) => b >= 1_073_741_824
    ? `${(b / 1_073_741_824).toLocaleString(locale, { maximumFractionDigits: 2 })} ${t("storage.gb")}`
    : b >= 1_048_576 ? `${(b / 1_048_576).toLocaleString(locale, { maximumFractionDigits: 1 })} ${t("replay.mb")}`
    : `${Math.ceil(b / 1024).toLocaleString(locale)} ${t("storage.kb")}`;
  const run = (id: string, key: string, days?: number, confirm?: boolean) => {
    if (confirm && armed !== key) { setArmed(key); return; }
    setArmed(null); setBusy(true);
    storageApi.clean(id, days).then((r) => {
      setResult(r.skipped > 0 ? t("storage.done_skipped", { size: size(r.freed), count: r.removed, skipped: r.skipped }) : t("storage.done", { size: size(r.freed), count: r.removed }));
      load();
    }).catch(() => setResult(t("storage.failed"))).finally(() => setBusy(false));
  };
  const total = (areas ?? []).reduce((s, a) => s + a.bytes, 0);
  return (
    <div className="form storage">
      <p className="muted small">{t("storage.help")}</p>
      {areas && <p className="small"><b>{t("storage.total", { size: size(total) })}</b></p>}
      {(areas ?? []).map((a) => (
        <div key={a.id} className="storage-area" data-area={a.id}>
          <div className="storage-head"><b>{t(`storage.${a.id}.title`)}</b><span className="mono">{size(a.bytes)}</span></div>
          <p className="muted small">{t(`storage.${a.id}.help`)}</p>
          {a.path && <p className="muted mono small storage-path">{a.path}</p>}
          <div className="row">
            {ACTIONS[a.id].map((x) => {
              const key = `${a.id}:${x.label}`;
              return (
                <button key={key} type="button" className={armed === key ? "danger small" : "ghost small"} disabled={busy || a.bytes === 0}
                  onClick={() => run(a.id, key, x.days, x.confirm)}>
                  {armed === key ? t("storage.confirm") : t(x.label, { days: x.days ?? 0 })}
                </button>
              );
            })}
          </div>
        </div>
      ))}
      {result && <p className="small storage-result" role="status">{result}</p>}
    </div>
  );
}
