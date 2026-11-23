// Theme (dark / light / as in Windows) and the colour palette shared by CSS and canvas charts.
export type ThemeSetting = "dark" | "light" | "system";
export type ThemeName = "dark" | "light";

export function resolveTheme(setting: ThemeSetting, prefersDark: boolean): ThemeName {
  return setting === "system" ? (prefersDark ? "dark" : "light") : setting;
}

export interface Palette {
  bg: string; panel: string; grid: string; axis: string; text: string; muted: string;
  up: string; down: string; upSoft: string; downSoft: string; neutral: string; accent: string; cross: string;
}

export const PALETTES: Record<ThemeName, Palette> = {
  dark: {
    bg: "#0b1118", panel: "#0f1620", grid: "#1b2533", axis: "#263244", text: "#9fb0c3", muted: "#5f6f82",
    up: "#2ebd85", down: "#e85454", upSoft: "rgba(46,189,133,0.28)", downSoft: "rgba(232,84,84,0.28)",
    neutral: "#8796a8", accent: "#4c8dff", cross: "rgba(221,230,240,0.55)",
  },
  light: {
    bg: "#f3f5f8", panel: "#ffffff", grid: "#e6eaf0", axis: "#cfd6df", text: "#4a5767", muted: "#8a96a5",
    up: "#13a26b", down: "#d63a3a", upSoft: "rgba(19,162,107,0.22)", downSoft: "rgba(214,58,58,0.22)",
    neutral: "#7a8696", accent: "#2f6fe0", cross: "rgba(30,40,55,0.5)",
  },
};
