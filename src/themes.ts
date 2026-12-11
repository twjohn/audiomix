export type ThemeId =
  | "midnight"
  | "oled"
  | "cyberpunk"
  | "amber"
  | "emerald"
  | "daylight";

export interface ThemeOption {
  id: ThemeId;
  name: string;
  description: string;
  swatches: [string, string, string];
}

export const THEMES: ThemeOption[] = [
  {
    id: "midnight",
    name: "Midnight Studio",
    description: "Signature deep slate & cyan console",
    swatches: ["#0a0c10", "#161b26", "#38bdf8"],
  },
  {
    id: "oled",
    name: "Pitch Black OLED",
    description: "True black chassis for zero glare",
    swatches: ["#000000", "#0b0d11", "#38bdf8"],
  },
  {
    id: "cyberpunk",
    name: "Synthwave Neon",
    description: "Deep indigo deck with cyan & magenta glow",
    swatches: ["#0b0616", "#1a1033", "#f472b6"],
  },
  {
    id: "amber",
    name: "Vintage Analog",
    description: "Warm charcoal & amber outboard hardware",
    swatches: ["#110e0b", "#1e1813", "#f59e0b"],
  },
  {
    id: "emerald",
    name: "Broadcast Emerald",
    description: "Obsidian pine & mint broadcast desk",
    swatches: ["#06100c", "#0f1e17", "#10b981"],
  },
  {
    id: "daylight",
    name: "Studio Light",
    description: "Brushed silver aluminum daylight console",
    swatches: ["#e2e8f0", "#ffffff", "#0284c7"],
  },
];

const STORAGE_KEY = "audiomix_theme";

export function loadSavedTheme(): ThemeId {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY) as ThemeId | null;
    if (raw && THEMES.some((t) => t.id === raw)) {
      return raw;
    }
  } catch {
    // Ignore storage errors in restricted environments
  }
  return "midnight";
}

export function applyTheme(theme: ThemeId): void {
  document.documentElement.setAttribute("data-theme", theme);
  try {
    window.localStorage.setItem(STORAGE_KEY, theme);
  } catch {
    // Ignore storage errors
  }
}
