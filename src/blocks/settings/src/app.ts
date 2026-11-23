// Core "app" settings namespace (master §2, §8.3, §10.1, §10.6, §10.9).
import { DEFAULT_LOCALE, isLocale, isValidTimeZone, type Locale } from "../../localization/index.ts";
import type { NamespaceDef } from "./store.ts";

export type Theme = "light" | "dark" | "system";

const isTheme = (v: unknown): v is Theme => v === "light" || v === "dark" || v === "system";
const isTz = (v: unknown): v is string => typeof v === "string" && isValidTimeZone(v);
const intIn = (lo: number, hi: number, step = 1) => (v: unknown): v is number =>
  typeof v === "number" && Number.isInteger(v) && v >= lo && v <= hi && (v - lo) % step === 0;
const isHotkey = (v: unknown): v is string =>
  typeof v === "string" && /^((Ctrl|Alt|Shift|Meta)\+)*(F([1-9]|1[0-9]|2[0-4])|[A-Z0-9]|Escape|Space)$/.test(v);

export const systemTimeZone = (): string => Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";

export const APP_SETTINGS: NamespaceDef = {
  namespace: "app",
  version: 1,
  settings: [
    { name: "locale", default: DEFAULT_LOCALE as Locale, validate: isLocale, labelKey: "settings.language" },
    { name: "timeZone", default: systemTimeZone, validate: isTz, labelKey: "settings.timezone" },
    { name: "theme", default: "system" as Theme, validate: isTheme, labelKey: "settings.theme" },
    { name: "uiScale", default: 100, validate: intIn(90, 150, 10), labelKey: "settings.ui_scale" },
    { name: "historyRetentionDays", default: 30, validate: intIn(1, 365), labelKey: "settings.retention" },
    { name: "emergencyStopHotkey", default: "Ctrl+Shift+F12", validate: isHotkey },
  ],
  migrations: {
    // v0 (pre-release files) used "language" with short codes.
    0: (v) => {
      const out = { ...v };
      if ("language" in out) {
        const map: Record<string, Locale> = { en: "en-US", ru: "ru-RU", es: "es-US" };
        const l = map[String(out.language)];
        if (l) out.locale = l;
        delete out.language;
      }
      return out;
    },
  },
};
