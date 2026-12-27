import { CHANNEL_META, ChannelId } from "./types/mixer";

export type ThemeId =
  | "midnight"
  | "oled"
  | "cyberpunk"
  | "amber"
  | "emerald"
  | "crimson"
  | "nord"
  | "dracula"
  | "sakura"
  | "ocean"
  | "graphite"
  | "matrix"
  | "tokyo"
  | "sunset"
  | "cobalt"
  | "forest"
  | "catppuccin"
  | "obsidian_gold"
  | "stealth_carbon"
  | "hyper_violet"
  | "rose_quartz"
  | "arctic_mint"
  | "bronze_espresso"
  | "phantom_silver"
  | "jade_noir"
  | "scarlet_carbon"
  | "sapphire_velvet"
  | "champagne_slate"
  | "aurora_glass"
  | "daylight";

export interface ThemeOption {
  id: ThemeId;
  name: string;
  description: string;
  swatches: [string, string, string];
}

export interface CustomColorConfig {
  accent: string | null;
  channels: Partial<Record<ChannelId, string>>;
}

export const EMPTY_CUSTOM_COLORS: CustomColorConfig = {
  accent: null,
  channels: {},
};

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
    id: "crimson",
    name: "Crimson Tactical",
    description: "Stealth obsidian & esports crimson",
    swatches: ["#0c080a", "#1c1015", "#f43f5e"],
  },
  {
    id: "nord",
    name: "Arctic Nord",
    description: "Polar night slate & glacial frost blue",
    swatches: ["#1b2029", "#283040", "#88c0d0"],
  },
  {
    id: "dracula",
    name: "Velvet Dracula",
    description: "Twilight charcoal with lavender & pink",
    swatches: ["#171822", "#26283a", "#bd93f9"],
  },
  {
    id: "sakura",
    name: "Sakura Dusk",
    description: "Lo-fi plum desk & cherry blossom rose",
    swatches: ["#140d14", "#241624", "#f9a8d4"],
  },
  {
    id: "ocean",
    name: "Abyssal Deep",
    description: "Deep-sea navy & bioluminescent teal",
    swatches: ["#040c18", "#0b1f38", "#06b6d4"],
  },
  {
    id: "graphite",
    name: "Matte Titanium",
    description: "Neutral monochrome mastering console",
    swatches: ["#111214", "#1f2126", "#e2e8f0"],
  },
  {
    id: "matrix",
    name: "Phosphor Matrix",
    description: "Retro CRT obsidian & neon phosphor green",
    swatches: ["#040a05", "#0b1c0e", "#22c55e"],
  },
  {
    id: "tokyo",
    name: "Tokyo Night",
    description: "Storm-indigo deck with electric sapphire & violet",
    swatches: ["#131624", "#1f243b", "#7aa2f7"],
  },
  {
    id: "sunset",
    name: "Solar Flare",
    description: "Volcanic espresso chassis & sunset coral-gold",
    swatches: ["#140b0e", "#261318", "#fb7185"],
  },
  {
    id: "cobalt",
    name: "Cobalt Pro",
    description: "Mastering navy with electric cobalt highlights",
    swatches: ["#070d1a", "#111e38", "#3b82f6"],
  },
  {
    id: "forest",
    name: "Moss & Copper",
    description: "Deep botanical cedar & brushed warm copper",
    swatches: ["#0d120e", "#1a241c", "#d97706"],
  },
  {
    id: "catppuccin",
    name: "Mocha Pastel",
    description: "Cozy Catppuccin Mocha slate with mauve & peach",
    swatches: ["#181825", "#262638", "#cba6f7"],
  },
  {
    id: "obsidian_gold",
    name: "Obsidian & Gold",
    description: "Matte jet-black chassis with brushed champagne gold",
    swatches: ["#08080a", "#17161c", "#eab308"],
  },
  {
    id: "stealth_carbon",
    name: "Stealth Carbon",
    description: "Minimalist smoked gunmetal with crisp ice-teal & silver",
    swatches: ["#0b0d10", "#171b21", "#2dd4bf"],
  },
  {
    id: "hyper_violet",
    name: "Hyper Violet",
    description: "Nocturnal obsidian with electric violet & cyan glow",
    swatches: ["#090712", "#161229", "#8b5cf6"],
  },
  {
    id: "rose_quartz",
    name: "Rose Gold Noir",
    description: "Sleek dark velvet charcoal & satin rose-gold trim",
    swatches: ["#110d10", "#211920", "#f472b6"],
  },
  {
    id: "arctic_mint",
    name: "Arctic Mint",
    description: "Deep carbon-teal console with cool glacial mint",
    swatches: ["#091013", "#122126", "#34d399"],
  },
  {
    id: "bronze_espresso",
    name: "Espresso Bronze",
    description: "Dark roasted studio chassis with satin copper-bronze",
    swatches: ["#0e0b0a", "#1f1815", "#f97316"],
  },
  {
    id: "phantom_silver",
    name: "Phantom Silver",
    description: "CNC-black obsidian chassis with brushed platinum silver",
    swatches: ["#07080a", "#15171c", "#cbd5e1"],
  },
  {
    id: "jade_noir",
    name: "Jade Noir",
    description: "Matte jet-ink console with imperial jade & gold trim",
    swatches: ["#060a09", "#101a17", "#14b8a6"],
  },
  {
    id: "scarlet_carbon",
    name: "Scarlet Carbon",
    description: "Motorsport carbon-black deck with razor scarlet telemetry",
    swatches: ["#08080a", "#15151a", "#ef4444"],
  },
  {
    id: "sapphire_velvet",
    name: "Sapphire Velvet",
    description: "Midnight onyx console with deep royal sapphire & ice glow",
    swatches: ["#060812", "#10162b", "#6366f1"],
  },
  {
    id: "champagne_slate",
    name: "Champagne Slate",
    description: "Warm charcoal-taupe audiophile desk & satin champagne",
    swatches: ["#0f0e0d", "#1d1b18", "#d6b98c"],
  },
  {
    id: "aurora_glass",
    name: "Aurora Glass",
    description: "Deep polar-obsidian deck with northern-lights cyan & violet",
    swatches: ["#060b10", "#0e1a24", "#22d3ee"],
  },
  {
    id: "daylight",
    name: "Studio Light",
    description: "Brushed silver aluminum daylight console",
    swatches: ["#e2e8f0", "#ffffff", "#0284c7"],
  },
];

const STORAGE_KEY = "audiomix_theme";
const COLORS_STORAGE_KEY = "audiomix_custom_colors";

function hexToRgba(hex: string, alpha: number): string {
  const clean = hex.replace("#", "").trim();
  if (clean.length !== 6) return `rgba(56, 189, 248, ${alpha})`;
  const r = parseInt(clean.slice(0, 2), 16);
  const g = parseInt(clean.slice(2, 4), 16);
  const b = parseInt(clean.slice(4, 6), 16);
  if (Number.isNaN(r) || Number.isNaN(g) || Number.isNaN(b)) {
    return `rgba(56, 189, 248, ${alpha})`;
  }
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}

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

export function loadCustomColors(): CustomColorConfig {
  try {
    const raw = window.localStorage.getItem(COLORS_STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<CustomColorConfig>;
      return {
        accent: typeof parsed.accent === "string" ? parsed.accent : null,
        channels: parsed.channels && typeof parsed.channels === "object" ? parsed.channels : {},
      };
    }
  } catch {
    // Ignore storage errors
  }
  return { accent: null, channels: {} };
}

export function applyCustomColors(colors: CustomColorConfig): void {
  const root = document.documentElement.style;
  if (colors.accent) {
    root.setProperty("--accent-personal", colors.accent);
    root.setProperty("--accent-personal-soft", hexToRgba(colors.accent, 0.17));
    root.setProperty("--accent-personal-border", hexToRgba(colors.accent, 0.62));
    root.setProperty("--accent-personal-text", colors.accent);
    root.setProperty("--border-master", hexToRgba(colors.accent, 0.36));
    root.setProperty(
      "--brand-grad",
      `linear-gradient(135deg, ${colors.accent} 0%, var(--accent-stream) 100%)`
    );
    root.setProperty("--brand-glow", hexToRgba(colors.accent, 0.38));
  } else {
    root.removeProperty("--accent-personal");
    root.removeProperty("--accent-personal-soft");
    root.removeProperty("--accent-personal-border");
    root.removeProperty("--accent-personal-text");
    root.removeProperty("--border-master");
    root.removeProperty("--brand-grad");
    root.removeProperty("--brand-glow");
  }

  try {
    window.localStorage.setItem(COLORS_STORAGE_KEY, JSON.stringify(colors));
  } catch {
    // Ignore storage errors
  }
}

export function resolveChannelColor(
  id: ChannelId,
  customColors: CustomColorConfig
): { color: string; glow: string } {
  const override = customColors.channels[id];
  if (override && /^#[0-9a-fA-F]{6}$/.test(override)) {
    return {
      color: override,
      glow: hexToRgba(override, 0.4),
    };
  }
  return {
    color: CHANNEL_META[id].color,
    glow: CHANNEL_META[id].glow,
  };
}
