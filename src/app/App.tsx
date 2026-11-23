// App root: settings-backed language, last venue/instrument restored on start.
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { PALETTES, resolveTheme, type ThemeSetting } from "./theme.ts";
import type { Layout } from "./layout.ts";
import type { Locale } from "../blocks/localization/index.ts";
import type { SettingsStore } from "../blocks/settings/index.ts";
import { I18nProvider, useI18n } from "./i18n.tsx";
import { ErrorBoundary } from "./ErrorBoundary.tsx";
import { Welcome } from "./Welcome.tsx";
import { Workspace } from "./Workspace.tsx";
import { toggleFavorite } from "./search.ts";

export function App({ settings }: { settings: SettingsStore }) {
  const [venue, setVenue] = useState<string | null>(() => settings.get<string>("ui.lastVenue") || null);
  const [product, setProduct] = useState<string>(() => settings.get<string>("ui.lastProduct") || "BTC-USD");
  const [favorites, setFavorites] = useState<string[]>(() => settings.get<string[]>("ui.favorites"));
  const toggleFav = (id: string) => setFavorites((f) => { const next = toggleFavorite(f, id); void settings.set("ui.favorites", next); return next; });
  const timeZone = settings.get<string>("app.timeZone");
  const onLocale = useCallback((l: Locale) => { void settings.set("app.locale", l); }, [settings]);

  const [themeSetting, setThemeSetting] = useState<ThemeSetting>(() => settings.get<ThemeSetting>("app.theme"));
  const [prefersDark, setPrefersDark] = useState(() => !window.matchMedia || window.matchMedia("(prefers-color-scheme: dark)").matches);
  useEffect(() => {
    const mq = window.matchMedia?.("(prefers-color-scheme: dark)");
    if (!mq) return;
    const on = () => setPrefersDark(mq.matches);
    mq.addEventListener?.("change", on);
    return () => mq.removeEventListener?.("change", on);
  }, []);
  const theme = resolveTheme(themeSetting, prefersDark);
  useEffect(() => { document.documentElement.dataset.theme = theme; }, [theme]);
  const [layout, setLayout] = useState<Layout>(() => settings.get<Layout>("ui.layout"));
  const saveLayout = (l: Layout) => { setLayout(l); void settings.set("ui.layout", l); };
  const chooseTheme = (t: ThemeSetting) => { setThemeSetting(t); void settings.set("app.theme", t); };

  const open = (v: string) => { setVenue(v); void settings.set("ui.lastVenue", v); };
  const back = () => { setVenue(null); void settings.set("ui.lastVenue", ""); };
  const pick = (p: string) => { setProduct(p); void settings.set("ui.lastProduct", p); };

  return (
    <I18nProvider initial={settings.get<Locale>("app.locale")} onLocaleChange={onLocale}>
      <Guard onBack={back}>
        {venue
          ? <Workspace venue={venue} product={product} onProduct={pick} onBack={back} timeZone={timeZone} favorites={favorites} onToggleFavorite={toggleFav}
              themeSetting={themeSetting} onTheme={chooseTheme} palette={PALETTES[theme]}
              layout={layout} onLayout={saveLayout} />
          : <Welcome onOpen={open} />}
      </Guard>
    </I18nProvider>
  );
}

function Guard({ onBack, children }: { onBack: () => void; children: ReactNode }) {
  const { t } = useI18n();
  return <ErrorBoundary title={t("app.crash.title")} back={t("workspace.back")} onBack={onBack}>{children}</ErrorBoundary>;
}
