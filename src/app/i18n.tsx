// React binding for block `localization`. Switching language re-renders text only; app state is untouched.
import { createContext, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { createI18n, type I18n, type Locale, type Params } from "../blocks/localization/index.ts";

interface Ctx { i18n: I18n; locale: Locale; setLocale: (l: Locale) => void }
const I18nCtx = createContext<Ctx | null>(null);

export function I18nProvider({ initial, onLocaleChange, children }: { initial: Locale; onLocaleChange: (l: Locale) => void; children: ReactNode }) {
  const i18n = useMemo(() => createI18n(initial), [initial]);
  const [locale, setLocaleState] = useState<Locale>(initial);
  useEffect(() => {
    const off = i18n.onLocaleChanged((l) => { setLocaleState(l); onLocaleChange(l); });
    return () => { off(); };
  }, [i18n, onLocaleChange]);
  const value = useMemo<Ctx>(() => ({ i18n, locale, setLocale: (l) => i18n.setLocale(l) }), [i18n, locale]);
  return <I18nCtx.Provider value={value}>{children}</I18nCtx.Provider>;
}

export function useI18n() {
  const c = useContext(I18nCtx);
  if (!c) throw new Error("I18nProvider missing");
  const t = (key: string, params?: Params) => c.i18n.t(key, params);
  return { t, locale: c.locale, setLocale: c.setLocale };
}
