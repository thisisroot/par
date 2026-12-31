export type ThemeMode = "dark" | "light";

export interface AppColorPreset {
  name: string;
  hex: string;
}

export const ICE_HEX = "#a5d4ff";

export const APP_COLOR_PRESETS: ReadonlyArray<AppColorPreset> = [
  { name: "Ice", hex: "#a5d4ff" },
  { name: "Sky", hex: "#5aa9ff" },
  { name: "Mint", hex: "#7de8b8" },
  { name: "Amber", hex: "#ffd07a" },
  { name: "Coral", hex: "#ff9fa8" },
  { name: "Lavender", hex: "#b9a7ff" },
  { name: "Rose", hex: "#f48fb1" },
  { name: "Silver", hex: "#cbd5e1" }
];

export const PALETTE_CACHE_KEY = "par.paletteCache.v1";

export function hexToRgb(hex: string): [number, number, number] {
  const clean = hex.replace("#", "").trim();
  const full =
    clean.length === 3
      ? clean
          .split("")
          .map((c) => c + c)
          .join("")
      : clean;
  const n = parseInt(full, 16);
  if (Number.isNaN(n)) return [165, 212, 255];
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function srgbToLinear(c: number): number {
  const s = c / 255;
  return s <= 0.04045 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
}

function linearToSrgb(x: number): number {
  if (x <= 0.0031308) return 12.92 * x;
  return 1.055 * Math.pow(x, 1 / 2.4) - 0.055;
}

export interface Oklch {
  l: number;
  c: number;
  h: number;
}

export function rgbToOklch(r: number, g: number, b: number): Oklch {
  const rl = srgbToLinear(r);
  const gl = srgbToLinear(g);
  const bl = srgbToLinear(b);

  const l_ = Math.cbrt(0.4122214708 * rl + 0.5363325363 * gl + 0.0514459929 * bl);
  const m_ = Math.cbrt(0.2119034982 * rl + 0.6806995451 * gl + 0.1073969566 * bl);
  const s_ = Math.cbrt(0.0883024619 * rl + 0.2817188376 * gl + 0.6299787005 * bl);

  const L = 0.2104542553 * l_ + 0.793617785 * m_ - 0.0040720468 * s_;
  const a = 1.9779984951 * l_ - 2.428592205 * m_ + 0.4505937099 * s_;
  const b2 = 0.0259040371 * l_ + 0.7827717662 * m_ - 0.808675766 * s_;

  const C = Math.sqrt(a * a + b2 * b2);
  let H = (Math.atan2(b2, a) * 180) / Math.PI;
  if (H < 0) H += 360;
  return { l: L, c: C, h: H };
}

function oklchToLinearRgb(L: number, C: number, H: number): [number, number, number] {
  const rad = (H * Math.PI) / 180;
  const a = C * Math.cos(rad);
  const b = C * Math.sin(rad);

  const l_ = L + 0.3963377774 * a + 0.2158037573 * b;
  const m_ = L - 0.1055613458 * a - 0.0638541728 * b;
  const s_ = L - 0.0894841775 * a - 1.291485548 * b;

  const l = l_ * l_ * l_;
  const m = m_ * m_ * m_;
  const s = s_ * s_ * s_;

  return [
    +4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s
  ];
}

function inGamut(rgb: [number, number, number]): boolean {
  const eps = 1e-4;
  return (
    rgb[0] >= -eps && rgb[0] <= 1 + eps &&
    rgb[1] >= -eps && rgb[1] <= 1 + eps &&
    rgb[2] >= -eps && rgb[2] <= 1 + eps
  );
}

/** Converts OKLCH to sRGB [0..255], clamping to sRGB gamut by lowering chroma, never clipping channels. */
export function oklchToRgb(L: number, C: number, H: number): [number, number, number] {
  const lc = Math.max(0, Math.min(1, L));
  const h = ((H % 360) + 360) % 360;
  let c = Math.max(0, C);
  let lin = oklchToLinearRgb(lc, c, h);
  if (!inGamut(lin)) {
    let lo = 0;
    let hi = c;
    for (let i = 0; i < 18; i++) {
      const mid = (lo + hi) * 0.5;
      const test = oklchToLinearRgb(lc, mid, h);
      if (inGamut(test)) lo = mid;
      else hi = mid;
    }
    lin = oklchToLinearRgb(lc, lo, h);
  }
  const toByte = (x: number) => Math.max(0, Math.min(255, Math.round(linearToSrgb(Math.max(0, Math.min(1, x))) * 255)));
  return [toByte(lin[0]), toByte(lin[1]), toByte(lin[2])];
}

export function rgbToHex([r, g, b]: [number, number, number]): string {
  const h = (n: number) => Math.max(0, Math.min(255, Math.round(n))).toString(16).padStart(2, "0");
  return `#${h(r)}${h(g)}${h(b)}`;
}

export function rgbCss([r, g, b]: [number, number, number], alpha?: number): string {
  if (alpha === undefined || alpha >= 1) return `rgb(${r} ${g} ${b})`;
  return `rgb(${r} ${g} ${b} / ${Number(alpha.toFixed(3))})`;
}

export function luminance(rgb: [number, number, number]): number {
  return 0.2126 * srgbToLinear(rgb[0]) + 0.7152 * srgbToLinear(rgb[1]) + 0.0722 * srgbToLinear(rgb[2]);
}

export function contrastRatioRgb(a: [number, number, number], b: [number, number, number]): number {
  const l1 = luminance(a);
  const l2 = luminance(b);
  return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
}

export function hexContrastRatio(hex1: string, hex2: string): number {
  return contrastRatioRgb(hexToRgb(hex1), hexToRgb(hex2));
}

function blendOver(fg: [number, number, number], alpha: number, bg: [number, number, number]): [number, number, number] {
  return [
    Math.round(fg[0] * alpha + bg[0] * (1 - alpha)),
    Math.round(fg[1] * alpha + bg[1] * (1 - alpha)),
    Math.round(fg[2] * alpha + bg[2] * (1 - alpha))
  ];
}

function enforceContrast(
  L: number,
  C: number,
  H: number,
  bgRgb: [number, number, number],
  minRatio: number,
  direction: "lighter" | "darker",
  alpha = 1
): [number, number, number] {
  let curL = Math.max(0, Math.min(1, L));
  let rgb = oklchToRgb(curL, C, H);
  const check = (c: [number, number, number]) =>
    contrastRatioRgb(alpha < 1 ? blendOver(c, alpha, bgRgb) : c, bgRgb);
  let step = 0;
  while (check(rgb) < minRatio && step < 120) {
    curL = direction === "lighter" ? Math.min(1, curL + 0.01) : Math.max(0, curL - 0.01);
    rgb = oklchToRgb(curL, C, H);
    step++;
    if (curL === 0 || curL === 1) break;
  }
  return rgb;
}

function bestOnAccent(accentRgb: [number, number, number]): string {
  const darkInk: [number, number, number] = [10, 14, 22];
  const whiteInk: [number, number, number] = [255, 255, 255];
  const cDark = contrastRatioRgb(accentRgb, darkInk);
  const cWhite = contrastRatioRgb(accentRgb, whiteInk);
  return cDark >= cWhite ? "#0a0e16" : "#ffffff";
}

const ICE_OKLCH = rgbToOklch(...hexToRgb(ICE_HEX));

function iceReferencePalette(theme: ThemeMode): Record<string, string> {
  if (theme === "light") {
    return {
      "--par-ink-0": "#e8eef7",
      "--par-ink-1": "#f3f6fb",
      "--par-ink-2": "#ffffff",
      "--par-ink-3": "#e3ebf5",
      "--par-text": "rgb(15 23 42 / 0.94)",
      "--par-text-2": "rgb(30 41 59 / 0.78)",
      "--par-text-3": "rgb(51 65 85 / 0.72)",
      "--par-text-ink": "#ffffff",
      "--par-ice": "#1560bd",
      "--par-ice-deep": "#0f4c9a",
      "--par-accent": "#1560bd",
      "--par-on-accent": "#ffffff",
      "--par-input-bg": "#ffffff",
      "--par-surface-1": "#ffffff",
      "--par-surface-2": "#edf2f8",
      "--par-border": "rgb(15 23 42 / 0.16)",
      "--par-dawn-1": "#d96b43",
      "--par-dawn-2": "#d6516a",
      "--par-dawn-3": "#6c5ce7",
      "--par-glass-1": "rgb(15 23 42 / 0.04)",
      "--par-glass-2": "rgb(255 255 255 / 0.72)",
      "--par-glass-3": "rgb(255 255 255 / 0.92)",
      "--par-glass-4": "rgb(248 250 252 / 0.86)",
      "--par-glass-solid": "#f6f9fe",
      "--par-rim-ice": "linear-gradient(155deg, rgb(21 96 189 / 0.7), rgb(21 96 189 / 0.28) 50%, rgb(21 96 189 / 0.5))",
      "--par-rim-dawn": "linear-gradient(120deg, rgb(217 107 67 / 0.65), rgb(214 81 106 / 0.35) 45%, rgb(108 92 231 / 0.58))",
      "--par-glow-ice": "0 0 0 4px rgb(21 96 189 / 0.16), 0 8px 34px -6px rgb(21 96 189 / 0.28)",
      "--par-glow-dawn": "0 8px 34px -8px rgb(214 81 106 / 0.28)",
      "--par-selection": "rgb(21 96 189 / 0.24)",
      "--par-app-glow-1": "rgb(147 197 253 / 0.42)",
      "--par-app-glow-2": "rgb(253 186 174 / 0.28)",
      "--par-app-glow-3": "rgb(196 181 253 / 0.3)",
      "--par-app-glow-4": "rgb(165 218 242 / 0.3)",
      "--par-btn-primary-bg": "linear-gradient(180deg, #1560bd, #0f4c9a)",
      "--par-btn-primary-shadow": "inset 0 1px 0 rgb(255 255 255 / 0.32), 0 6px 18px -6px rgb(15 23 42 / 0.32)",
      "--par-url-glow-bg": "rgb(255 255 255 / 0.94)",
      "--par-url-go-ray": "linear-gradient(90deg, transparent, rgb(21 96 189 / 0.35), transparent)",
      "--par-ai-pill-bg": "linear-gradient(115deg, rgb(255 201 163 / 0.36), rgb(255 159 168 / 0.28) 50%, rgb(185 167 255 / 0.38))",
      "--par-sky":
        "radial-gradient(70% 60% at 22% 104%, rgb(255 196 168 / 0.36), transparent 68%), radial-gradient(80% 80% at 80% 0, rgb(147 197 253 / 0.44), transparent 70%), linear-gradient(180deg, #dceafe, #eef4fc 54%, #fafcff)",
      "--par-start-hero": "rgb(255 255 255 / 0.86)",
      "--par-start-card": "rgb(255 255 255 / 0.78)",
      "--par-start-ai": "linear-gradient(115deg, rgb(255 244 238 / 0.88), rgb(255 241 245 / 0.86) 50%, rgb(243 240 255 / 0.88))",
      "--par-quill-fill-a": "#60a5fa",
      "--par-quill-fill-b": "#93c5fd",
      "--par-quill-fill-end": "#bfdbfe",
      "--par-quill-fill-op-mid": "0.15",
      "--par-quill-fill-op-end": "0.24",
      "--par-quill-rim-a": "#60a5fa",
      "--par-quill-rim-b": "#93c5fd",
      "--par-quill-rim-end": "#ffffff",
      "--par-quill-rim-op-mid": "0.34",
      "--par-quill-rim-op-end": "0.7",
      "--par-feather-a": "linear-gradient(120deg, rgb(255 201 163 / 0.34), rgb(255 159 168 / 0.12))",
      "--par-feather-b": "linear-gradient(120deg, rgb(185 167 255 / 0.34), rgb(165 212 255 / 0.12))",
      "--par-panel-glow": "radial-gradient(70% 100% at 84% 0, rgb(255 159 168 / 0.2), transparent), radial-gradient(60% 90% at 20% 0, rgb(185 167 255 / 0.16), transparent)",
      "--par-user-bubble-bg": "linear-gradient(160deg, rgb(21 96 189 / 0.16), rgb(21 96 189 / 0.09))",
      "--par-user-bubble-rim": "linear-gradient(155deg, rgb(21 96 189 / 0.42), rgb(21 96 189 / 0.14) 45%, rgb(21 96 189 / 0.28))",
      "--par-think-ray": "linear-gradient(100deg, transparent 30%, rgb(217 107 67 / 0.22) 50%, transparent 70%)",
      "--par-chip-on-bg": "rgb(21 96 189 / 0.13)",
      "--par-chip-on-rim": "linear-gradient(155deg, rgb(21 96 189 / 0.48), rgb(21 96 189 / 0.18))",
      "--par-send-bg": "linear-gradient(180deg, #1560bd, #0f4c9a)",
      "--par-send-shadow": "inset 0 1px 0 rgb(255 255 255 / 0.3), 0 6px 18px -6px rgb(15 23 42 / 0.28)",
      "--par-wiz-bg": "linear-gradient(180deg, rgb(255 255 255 / 0.88), rgb(238 244 252 / 0.92) 45%)",
      "--par-wiz-sel-bg": "rgb(21 96 189 / 0.12)",
      "--par-wiz-scan": "linear-gradient(180deg, transparent, rgb(21 96 189 / 0.16) 85%, rgb(21 96 189 / 0.45) 99%, transparent)",
      "--par-drawer-bg": "linear-gradient(180deg, #eef4fc, #e4ecf8 45%)",
      "--par-ctrl-track": "#c2cde0",
      "--par-mark-ice-0": "#2574db",
      "--par-mark-ice-1": "#1560bd",
      "--par-mark-ice-2": "#0c3d82",
      "--par-mark-dawn-0": "#ffd9bd",
      "--par-mark-dawn-1": "#ff9fa8",
      "--par-mark-dawn-2": "#b9a7ff"
    };
  }

  return {
    "--par-ink-0": "#07090e",
    "--par-ink-1": "#0b0f17",
    "--par-ink-2": "#121824",
    "--par-ink-3": "#1a2232",
    "--par-text": "rgb(255 255 255 / 0.94)",
    "--par-text-2": "rgb(226 234 248 / 0.72)",
    "--par-text-3": "rgb(214 225 244 / 0.54)",
    "--par-text-ink": "#0a0e16",
    "--par-ice": "#a5d4ff",
    "--par-ice-deep": "#4e9df0",
    "--par-accent": "#a5d4ff",
    "--par-on-accent": "#0a0e16",
    "--par-input-bg": "rgb(0 0 0 / 0.24)",
    "--par-surface-1": "#141a27",
    "--par-surface-2": "#1a2232",
    "--par-border": "rgb(255 255 255 / 0.14)",
    "--par-glass-solid": "#141a27",
    "--par-dawn-1": "#ffc9a3",
    "--par-dawn-2": "#ff9fa8",
    "--par-dawn-3": "#b9a7ff",
    "--par-glass-1": "rgb(255 255 255 / 0.035)",
    "--par-glass-2": "rgb(255 255 255 / 0.065)",
    "--par-glass-3": "rgb(255 255 255 / 0.115)",
    "--par-glass-4": "rgb(24 31 46 / 0.62)",
    "--par-rim-ice": "linear-gradient(155deg, rgb(214 236 255 / 0.9), rgb(140 200 255 / 0.34) 40%, rgb(140 200 255 / 0.22) 66%, rgb(196 228 255 / 0.62))",
    "--par-rim-dawn": "linear-gradient(120deg, rgb(255 201 163 / 0.75), rgb(255 159 168 / 0.32) 45%, rgb(185 167 255 / 0.62))",
    "--par-glow-ice": "0 0 0 4px rgb(120 190 255 / 0.13), 0 8px 34px -6px rgb(88 166 255 / 0.38)",
    "--par-glow-dawn": "0 8px 34px -8px rgb(255 159 168 / 0.42)",
    "--par-selection": "rgb(120 190 255 / 0.32)",
    "--par-app-glow-1": "rgb(74 134 214 / 0.34)",
    "--par-app-glow-2": "rgb(214 128 142 / 0.2)",
    "--par-app-glow-3": "rgb(112 98 214 / 0.2)",
    "--par-app-glow-4": "rgb(44 122 148 / 0.22)",
    "--par-btn-primary-bg": "linear-gradient(180deg, #fff, #d9e6f6)",
    "--par-btn-primary-shadow": "inset 0 1px 0 #fff, inset 0 -6px 12px -6px rgb(96 150 214 / 0.42), 0 8px 26px -8px rgb(150 200 255 / 0.5)",
    "--par-url-glow-bg": "rgb(14 20 32 / 0.5)",
    "--par-url-go-ray": "linear-gradient(90deg, transparent, rgb(165 212 255 / 0.42), transparent)",
    "--par-ai-pill-bg": "linear-gradient(115deg, rgb(255 201 163 / 0.24), rgb(255 159 168 / 0.2) 50%, rgb(185 167 255 / 0.28))",
    "--par-sky":
      "radial-gradient(70% 60% at 22% 104%, rgb(255 168 140 / 0.2), transparent 70%), radial-gradient(80% 80% at 80% 0, rgb(66 132 222 / 0.3), transparent 70%), linear-gradient(180deg, #0a111e, #0a0d16 60%, #100f18)",
    "--par-start-hero": "rgb(28 38 58 / 0.42)",
    "--par-start-card": "rgb(30 40 60 / 0.4)",
    "--par-start-ai": "rgb(44 38 56 / 0.44)",
    "--par-quill-fill-a": "#7fb6ff",
    "--par-quill-fill-b": "#ffae9f",
    "--par-quill-fill-end": "#e2f1ff",
    "--par-quill-fill-op-mid": "0.13",
    "--par-quill-fill-op-end": "0.3",
    "--par-quill-rim-a": "#d6ebff",
    "--par-quill-rim-b": "#ffd9c6",
    "--par-quill-rim-end": "#ffffff",
    "--par-quill-rim-op-mid": "0.5",
    "--par-quill-rim-op-end": "0.75",
    "--par-feather-a": "linear-gradient(120deg, rgb(255 201 163 / 0.3), rgb(255 159 168 / 0.08))",
    "--par-feather-b": "linear-gradient(120deg, rgb(185 167 255 / 0.32), rgb(165 212 255 / 0.08))",
    "--par-panel-glow": "radial-gradient(70% 100% at 84% 0, rgb(255 159 168 / 0.17), transparent), radial-gradient(60% 90% at 20% 0, rgb(185 167 255 / 0.13), transparent)",
    "--par-user-bubble-bg": "linear-gradient(160deg, rgb(150 206 255 / 0.27), rgb(78 157 240 / 0.2))",
    "--par-user-bubble-rim": "linear-gradient(155deg, rgb(214 236 255 / 0.55), rgb(140 200 255 / 0.14) 45%, rgb(196 228 255 / 0.3))",
    "--par-think-ray": "linear-gradient(100deg, transparent 30%, rgb(255 214 190 / 0.2) 50%, transparent 70%)",
    "--par-chip-on-bg": "rgb(150 206 255 / 0.15)",
    "--par-chip-on-rim": "linear-gradient(155deg, rgb(214 236 255 / 0.5), rgb(140 200 255 / 0.16))",
    "--par-send-bg": "linear-gradient(180deg, #fff, #ffd9c6 60%, #e6d2ff)",
    "--par-send-shadow": "inset 0 1px 0 #fff, 0 6px 18px -6px rgb(255 159 168 / 0.6)",
    "--par-wiz-bg": "linear-gradient(180deg, rgb(52 66 96 / 0.5), rgb(24 31 47 / 0.6) 45%)",
    "--par-wiz-sel-bg": "rgb(150 206 255 / 0.13)",
    "--par-wiz-scan": "linear-gradient(180deg, transparent, rgb(165 212 255 / 0.2) 85%, rgb(214 236 255 / 0.62) 99%, transparent)",
    "--par-drawer-bg": "linear-gradient(180deg, #26304a, #182033 45%)",
    "--par-ctrl-track": "rgb(255 255 255 / 0.18)",
    "--par-mark-ice-0": "#ffffff",
    "--par-mark-ice-1": "#bfe0ff",
    "--par-mark-ice-2": "#62aef8",
    "--par-mark-dawn-0": "#ffd9bd",
    "--par-mark-dawn-1": "#ff9fa8",
    "--par-mark-dawn-2": "#b9a7ff"
  };
}

/**
 * Generates every colored CSS token for the whole Par app from one chosen hex color and theme.
 * Ice (#a5d4ff) returns the exact reference tokens. All other colors are computed in OKLCH
 * with sRGB chroma clamping and guaranteed WCAG contrast on the final tinted surfaces.
 */
export function buildPalette(hex: string, theme: ThemeMode): Record<string, string> {
  if (hex.trim().toLowerCase() === ICE_HEX) {
    return iceReferencePalette(theme);
  }

  const chosen = rgbToOklch(...hexToRgb(hex));
  const H = chosen.h;
  const k = Math.max(0, Math.min(1.4, ICE_OKLCH.c > 0 ? chosen.c / ICE_OKLCH.c : 0));
  const inkBoost = k > 0.3 ? 1.65 : 1.0;

  const hWarm = H - 28;
  const hCool = H + 32;
  const hTeal = H + 14;
  const hDawn1 = H - 30;
  const hDawn2 = H;
  const hDawn3 = H + 34;

  if (theme === "light") {
    const ink0Rgb = oklchToRgb(0.932, 0.022 * k * inkBoost, H);
    const ink1Rgb = oklchToRgb(0.958, 0.016 * k * inkBoost, H);
    const ink2Rgb = oklchToRgb(0.988, 0.008 * k * inkBoost, H);
    const ink3Rgb = oklchToRgb(0.916, 0.024 * k * inkBoost, H);
    const glass4Rgb = oklchToRgb(0.972, 0.014 * k * inkBoost, H);
    const glassSolidRgb = oklchToRgb(0.962, 0.018 * k * inkBoost, H);

    const textRgb = enforceContrast(0.22, Math.min(0.02, 0.018 * k), H, ink1Rgb, 7.2, "darker", 0.94);
    const text2Rgb = enforceContrast(0.32, Math.min(0.02, 0.016 * k), H, ink1Rgb, 4.8, "darker", 0.8);
    const text3Rgb = enforceContrast(0.38, Math.min(0.018, 0.014 * k), H, ink1Rgb, 4.6, "darker", 0.78);

    const iceC = Math.max(0.02, 0.145 * k);
    const iceRgb = enforceContrast(0.49, iceC, H, ink2Rgb, 4.7, "darker");
    const iceDeepRgb = enforceContrast(0.41, Math.min(0.18, iceC * 1.08), H, ink2Rgb, 5.8, "darker");

    const dawn1 = oklchToRgb(0.64, 0.12 * k, hDawn1);
    const dawn2 = oklchToRgb(0.6, 0.13 * k, hDawn2);
    const dawn3 = oklchToRgb(0.58, 0.13 * k, hDawn3);
    const dawnLight1 = oklchToRgb(0.95, 0.03 * k, hDawn1);
    const dawnLight2 = oklchToRgb(0.94, 0.032 * k, hDawn2);
    const dawnLight3 = oklchToRgb(0.95, 0.03 * k, hDawn3);

    const glow1 = oklchToRgb(0.81, 0.095 * k, H);
    const glow2 = oklchToRgb(0.84, 0.08 * k, hWarm);
    const glow3 = oklchToRgb(0.82, 0.085 * k, hCool);
    const glow4 = oklchToRgb(0.84, 0.075 * k, hTeal);

    const skyTop = oklchToRgb(0.91, 0.048 * k * inkBoost, H);
    const skyMid = oklchToRgb(0.955, 0.024 * k * inkBoost, H);
    const skyBot = oklchToRgb(0.985, 0.01 * k * inkBoost, H);

    const quillA = oklchToRgb(0.7, 0.11 * k, H);
    const quillB = oklchToRgb(0.78, 0.09 * k, hWarm);
    const quillEnd = oklchToRgb(0.87, 0.06 * k, hCool);

    const ctrlTrackRgb = enforceContrast(0.8, 0.022 * k, H, ink2Rgb, 1.55, "darker");
    const markLight0 = enforceContrast(0.55, Math.max(0.04, 0.13 * k), H, ink2Rgb, 3.6, "darker");
    const markLight2 = enforceContrast(0.35, Math.max(0.04, 0.15 * k), H, ink2Rgb, 7.5, "darker");
    const drawerTop = oklchToRgb(0.95, 0.022 * k * inkBoost, H);
    const drawerBot = oklchToRgb(0.92, 0.028 * k * inkBoost, H);
    const onAccentLight = bestOnAccent(iceRgb);

    return {
      "--par-ink-0": rgbToHex(ink0Rgb),
      "--par-ink-1": rgbToHex(ink1Rgb),
      "--par-ink-2": rgbToHex(ink2Rgb),
      "--par-ink-3": rgbToHex(ink3Rgb),
      "--par-text": rgbCss(textRgb, 0.94),
      "--par-text-2": rgbCss(text2Rgb, 0.8),
      "--par-text-3": rgbCss(text3Rgb, 0.78),
      "--par-text-ink": "#ffffff",
      "--par-ice": rgbToHex(iceRgb),
      "--par-ice-deep": rgbToHex(iceDeepRgb),
      "--par-accent": rgbToHex(iceRgb),
      "--par-on-accent": onAccentLight,
      "--par-input-bg": "#ffffff",
      "--par-surface-1": "#ffffff",
      "--par-surface-2": rgbToHex(ink3Rgb),
      "--par-border": "rgb(15 23 42 / 0.16)",
      "--par-dawn-1": rgbToHex(dawn1),
      "--par-dawn-2": rgbToHex(dawn2),
      "--par-dawn-3": rgbToHex(dawn3),
      "--par-glass-1": rgbCss(textRgb, 0.045),
      "--par-glass-2": rgbCss(ink2Rgb, 0.74),
      "--par-glass-3": rgbCss(ink2Rgb, 0.92),
      "--par-glass-4": rgbCss(glass4Rgb, 0.88),
      "--par-glass-solid": rgbToHex(glassSolidRgb),
      "--par-rim-ice": `linear-gradient(155deg, ${rgbCss(iceRgb, 0.72)}, ${rgbCss(iceRgb, 0.28)} 50%, ${rgbCss(iceRgb, 0.52)})`,
      "--par-rim-dawn": `linear-gradient(120deg, ${rgbCss(dawn1, 0.65)}, ${rgbCss(dawn2, 0.35)} 45%, ${rgbCss(dawn3, 0.58)})`,
      "--par-glow-ice": `0 0 0 4px ${rgbCss(iceRgb, 0.16)}, 0 8px 34px -6px ${rgbCss(iceRgb, 0.28)}`,
      "--par-glow-dawn": `0 8px 34px -8px ${rgbCss(dawn2, 0.28)}`,
      "--par-selection": rgbCss(iceRgb, 0.24),
      "--par-app-glow-1": rgbCss(glow1, 0.44),
      "--par-app-glow-2": rgbCss(glow2, 0.3),
      "--par-app-glow-3": rgbCss(glow3, 0.32),
      "--par-app-glow-4": rgbCss(glow4, 0.32),
      "--par-btn-primary-bg": `linear-gradient(180deg, ${rgbToHex(iceRgb)}, ${rgbToHex(iceDeepRgb)})`,
      "--par-btn-primary-shadow": `inset 0 1px 0 rgb(255 255 255 / 0.32), 0 6px 18px -6px ${rgbCss(iceDeepRgb, 0.42)}`,
      "--par-url-glow-bg": rgbCss(ink2Rgb, 0.95),
      "--par-url-go-ray": `linear-gradient(90deg, transparent, ${rgbCss(iceRgb, 0.36)}, transparent)`,
      "--par-ai-pill-bg": `linear-gradient(115deg, ${rgbCss(dawn1, 0.22)}, ${rgbCss(dawn2, 0.18)} 50%, ${rgbCss(dawn3, 0.24)})`,
      "--par-sky": `radial-gradient(70% 60% at 22% 104%, ${rgbCss(glow2, 0.38)}, transparent 68%), radial-gradient(80% 80% at 80% 0, ${rgbCss(glow1, 0.46)}, transparent 70%), linear-gradient(180deg, ${rgbToHex(skyTop)}, ${rgbToHex(skyMid)} 54%, ${rgbToHex(skyBot)})`,
      "--par-start-hero": rgbCss(ink2Rgb, 0.86),
      "--par-start-card": rgbCss(ink2Rgb, 0.78),
      "--par-start-ai": `linear-gradient(115deg, ${rgbCss(dawnLight1, 0.9)}, ${rgbCss(dawnLight2, 0.88)} 50%, ${rgbCss(dawnLight3, 0.9)})`,
      "--par-quill-fill-a": rgbToHex(quillA),
      "--par-quill-fill-b": rgbToHex(quillB),
      "--par-quill-fill-end": rgbToHex(quillEnd),
      "--par-quill-fill-op-mid": "0.16",
      "--par-quill-fill-op-end": "0.26",
      "--par-quill-rim-a": rgbToHex(quillA),
      "--par-quill-rim-b": rgbToHex(quillB),
      "--par-quill-rim-end": "#ffffff",
      "--par-quill-rim-op-mid": "0.34",
      "--par-quill-rim-op-end": "0.7",
      "--par-feather-a": `linear-gradient(120deg, ${rgbCss(dawn1, 0.28)}, ${rgbCss(dawn2, 0.1)})`,
      "--par-feather-b": `linear-gradient(120deg, ${rgbCss(dawn3, 0.28)}, ${rgbCss(iceRgb, 0.1)})`,
      "--par-panel-glow": `radial-gradient(70% 100% at 84% 0, ${rgbCss(dawn2, 0.18)}, transparent), radial-gradient(60% 90% at 20% 0, ${rgbCss(dawn3, 0.14)}, transparent)`,
      "--par-user-bubble-bg": `linear-gradient(160deg, ${rgbCss(iceRgb, 0.16)}, ${rgbCss(iceDeepRgb, 0.09)})`,
      "--par-user-bubble-rim": `linear-gradient(155deg, ${rgbCss(iceRgb, 0.44)}, ${rgbCss(iceRgb, 0.14)} 45%, ${rgbCss(iceRgb, 0.28)})`,
      "--par-think-ray": `linear-gradient(100deg, transparent 30%, ${rgbCss(dawn1, 0.24)} 50%, transparent 70%)`,
      "--par-chip-on-bg": rgbCss(iceRgb, 0.14),
      "--par-chip-on-rim": `linear-gradient(155deg, ${rgbCss(iceRgb, 0.5)}, ${rgbCss(iceRgb, 0.18)})`,
      "--par-send-bg": `linear-gradient(180deg, ${rgbToHex(iceRgb)}, ${rgbToHex(iceDeepRgb)})`,
      "--par-send-shadow": `inset 0 1px 0 rgb(255 255 255 / 0.3), 0 6px 18px -6px ${rgbCss(iceDeepRgb, 0.34)}`,
      "--par-wiz-bg": `linear-gradient(180deg, ${rgbCss(ink2Rgb, 0.9)}, ${rgbCss(ink1Rgb, 0.94)} 45%)`,
      "--par-wiz-sel-bg": rgbCss(iceRgb, 0.12),
      "--par-wiz-scan": `linear-gradient(180deg, transparent, ${rgbCss(iceRgb, 0.16)} 85%, ${rgbCss(iceRgb, 0.45)} 99%, transparent)`,
      "--par-drawer-bg": `linear-gradient(180deg, ${rgbToHex(drawerTop)}, ${rgbToHex(drawerBot)} 45%)`,
      "--par-ctrl-track": rgbToHex(ctrlTrackRgb),
      "--par-mark-ice-0": rgbToHex(markLight0),
      "--par-mark-ice-1": rgbToHex(iceRgb),
      "--par-mark-ice-2": rgbToHex(markLight2),
      "--par-mark-dawn-0": rgbToHex(oklchToRgb(0.86, 0.08 * k, hDawn1)),
      "--par-mark-dawn-1": rgbToHex(oklchToRgb(0.76, 0.11 * k, hDawn2)),
      "--par-mark-dawn-2": rgbToHex(oklchToRgb(0.74, 0.11 * k, hDawn3))
    };
  }

  // Dark theme
  const ink0Rgb = oklchToRgb(0.14, 0.015 * k * inkBoost, H);
  const ink1Rgb = oklchToRgb(0.17, 0.02 * k * inkBoost, H);
  const ink2Rgb = oklchToRgb(0.215, 0.026 * k * inkBoost, H);
  const ink3Rgb = oklchToRgb(0.265, 0.032 * k * inkBoost, H);
  const glass4Rgb = oklchToRgb(0.25, 0.036 * k * inkBoost, H);
  const glassSolidRgb = oklchToRgb(0.215, 0.032 * k * inkBoost, H);

  const textRgb = enforceContrast(0.985, Math.min(0.018, 0.014 * k), H, ink1Rgb, 7.5, "lighter", 0.94);
  const text2Rgb = enforceContrast(0.92, Math.min(0.02, 0.018 * k), H, ink1Rgb, 5.2, "lighter", 0.76);
  const text3Rgb = enforceContrast(0.88, Math.min(0.02, 0.016 * k), H, ink1Rgb, 4.6, "lighter", 0.64);
  const textInkRgb = enforceContrast(0.15, 0.018 * k, H, [245, 248, 255], 7.0, "darker");

  const iceRgb = enforceContrast(0.85, 0.095 * k, H, ink1Rgb, 5.5, "lighter");
  const iceDeepRgb = enforceContrast(0.67, 0.135 * k, H, ink1Rgb, 3.4, "lighter");
  const iceBright = oklchToRgb(0.92, 0.06 * k, H);

  const dawn1 = oklchToRgb(0.86, 0.088 * k, hDawn1);
  const dawn2 = oklchToRgb(0.79, 0.115 * k, hDawn2);
  const dawn3 = oklchToRgb(0.78, 0.115 * k, hDawn3);

  const glow1 = oklchToRgb(0.6, 0.125 * k, H);
  const glow2 = oklchToRgb(0.65, 0.105 * k, hWarm);
  const glow3 = oklchToRgb(0.54, 0.125 * k, hCool);
  const glow4 = oklchToRgb(0.53, 0.09 * k, hTeal);

  const skyTop = oklchToRgb(0.18, 0.032 * k * inkBoost, H);
  const skyMid = oklchToRgb(0.155, 0.022 * k * inkBoost, H);
  const skyBot = oklchToRgb(0.17, 0.022 * k * inkBoost, hWarm);

  const startHero = oklchToRgb(0.28, 0.042 * k * inkBoost, H);
  const startCard = oklchToRgb(0.295, 0.042 * k * inkBoost, H);
  const startAi = oklchToRgb(0.295, 0.045 * k * inkBoost, hDawn3);

  const quillA = oklchToRgb(0.76, 0.12 * k, H);
  const quillB = oklchToRgb(0.78, 0.1 * k, hWarm);
  const quillEnd = oklchToRgb(0.94, 0.035 * k, H);
  const quillRimA = oklchToRgb(0.91, 0.055 * k, H);
  const quillRimB = oklchToRgb(0.9, 0.06 * k, hWarm);

  const btnBot = oklchToRgb(0.915, 0.038 * k, H);
  const btnShade = oklchToRgb(0.65, 0.1 * k, H);
  const urlGlowBg = oklchToRgb(0.19, 0.032 * k * inkBoost, H);
  const wizTop = oklchToRgb(0.37, 0.05 * k * inkBoost, H);
  const wizBot = oklchToRgb(0.24, 0.036 * k * inkBoost, H);
  const drawerTop = oklchToRgb(0.31, 0.045 * k * inkBoost, H);
  const drawerBot = oklchToRgb(0.23, 0.036 * k * inkBoost, H);
  const sendMid = oklchToRgb(0.89, 0.055 * k, hDawn1);
  const sendEnd = oklchToRgb(0.87, 0.065 * k, hDawn3);

  const onAccentDark = bestOnAccent(iceRgb);

  return {
    "--par-ink-0": rgbToHex(ink0Rgb),
    "--par-ink-1": rgbToHex(ink1Rgb),
    "--par-ink-2": rgbToHex(ink2Rgb),
    "--par-ink-3": rgbToHex(ink3Rgb),
    "--par-text": rgbCss(textRgb, 0.94),
    "--par-text-2": rgbCss(text2Rgb, 0.76),
    "--par-text-3": rgbCss(text3Rgb, 0.64),
    "--par-text-ink": rgbToHex(textInkRgb),
    "--par-ice": rgbToHex(iceRgb),
    "--par-ice-deep": rgbToHex(iceDeepRgb),
    "--par-accent": rgbToHex(iceRgb),
    "--par-on-accent": onAccentDark,
    "--par-input-bg": "rgb(0 0 0 / 0.24)",
    "--par-surface-1": rgbToHex(glassSolidRgb),
    "--par-surface-2": rgbToHex(ink3Rgb),
    "--par-border": "rgb(255 255 255 / 0.14)",
    "--par-dawn-1": rgbToHex(dawn1),
    "--par-dawn-2": rgbToHex(dawn2),
    "--par-dawn-3": rgbToHex(dawn3),
    "--par-glass-1": "rgb(255 255 255 / 0.035)",
    "--par-glass-2": "rgb(255 255 255 / 0.065)",
    "--par-glass-3": "rgb(255 255 255 / 0.115)",
    "--par-glass-4": rgbCss(glass4Rgb, 0.64),
    "--par-glass-solid": rgbToHex(glassSolidRgb),
    "--par-rim-ice": `linear-gradient(155deg, ${rgbCss(iceBright, 0.9)}, ${rgbCss(iceRgb, 0.34)} 40%, ${rgbCss(iceRgb, 0.22)} 66%, ${rgbCss(iceBright, 0.62)})`,
    "--par-rim-dawn": `linear-gradient(120deg, ${rgbCss(dawn1, 0.75)}, ${rgbCss(dawn2, 0.32)} 45%, ${rgbCss(dawn3, 0.62)})`,
    "--par-glow-ice": `0 0 0 4px ${rgbCss(iceRgb, 0.14)}, 0 8px 34px -6px ${rgbCss(iceDeepRgb, 0.4)}`,
    "--par-glow-dawn": `0 8px 34px -8px ${rgbCss(dawn2, 0.42)}`,
    "--par-selection": rgbCss(iceRgb, 0.32),
    "--par-app-glow-1": rgbCss(glow1, 0.36),
    "--par-app-glow-2": rgbCss(glow2, 0.22),
    "--par-app-glow-3": rgbCss(glow3, 0.22),
    "--par-app-glow-4": rgbCss(glow4, 0.24),
    "--par-btn-primary-bg": `linear-gradient(180deg, #fff, ${rgbToHex(btnBot)})`,
    "--par-btn-primary-shadow": `inset 0 1px 0 #fff, inset 0 -6px 12px -6px ${rgbCss(btnShade, 0.42)}, 0 8px 26px -8px ${rgbCss(iceRgb, 0.5)}`,
    "--par-url-glow-bg": rgbCss(urlGlowBg, 0.54),
    "--par-url-go-ray": `linear-gradient(90deg, transparent, ${rgbCss(iceRgb, 0.42)}, transparent)`,
    "--par-ai-pill-bg": `linear-gradient(115deg, ${rgbCss(dawn1, 0.24)}, ${rgbCss(dawn2, 0.2)} 50%, ${rgbCss(dawn3, 0.28)})`,
    "--par-sky": `radial-gradient(70% 60% at 22% 104%, ${rgbCss(glow2, 0.22)}, transparent 70%), radial-gradient(80% 80% at 80% 0, ${rgbCss(glow1, 0.32)}, transparent 70%), linear-gradient(180deg, ${rgbToHex(skyTop)}, ${rgbToHex(skyMid)} 60%, ${rgbToHex(skyBot)})`,
    "--par-start-hero": rgbCss(startHero, 0.44),
    "--par-start-card": rgbCss(startCard, 0.42),
    "--par-start-ai": rgbCss(startAi, 0.46),
    "--par-quill-fill-a": rgbToHex(quillA),
    "--par-quill-fill-b": rgbToHex(quillB),
    "--par-quill-fill-end": rgbToHex(quillEnd),
    "--par-quill-fill-op-mid": "0.14",
    "--par-quill-fill-op-end": "0.3",
    "--par-quill-rim-a": rgbToHex(quillRimA),
    "--par-quill-rim-b": rgbToHex(quillRimB),
    "--par-quill-rim-end": "#ffffff",
    "--par-quill-rim-op-mid": "0.5",
    "--par-quill-rim-op-end": "0.75",
    "--par-feather-a": `linear-gradient(120deg, ${rgbCss(dawn1, 0.3)}, ${rgbCss(dawn2, 0.08)})`,
    "--par-feather-b": `linear-gradient(120deg, ${rgbCss(dawn3, 0.32)}, ${rgbCss(iceRgb, 0.08)})`,
    "--par-panel-glow": `radial-gradient(70% 100% at 84% 0, ${rgbCss(dawn2, 0.18)}, transparent), radial-gradient(60% 90% at 20% 0, ${rgbCss(dawn3, 0.14)}, transparent)`,
    "--par-user-bubble-bg": `linear-gradient(160deg, ${rgbCss(iceRgb, 0.27)}, ${rgbCss(iceDeepRgb, 0.2)})`,
    "--par-user-bubble-rim": `linear-gradient(155deg, ${rgbCss(iceBright, 0.55)}, ${rgbCss(iceRgb, 0.14)} 45%, ${rgbCss(iceBright, 0.3)})`,
    "--par-think-ray": `linear-gradient(100deg, transparent 30%, ${rgbCss(dawn1, 0.22)} 50%, transparent 70%)`,
    "--par-chip-on-bg": rgbCss(iceRgb, 0.15),
    "--par-chip-on-rim": `linear-gradient(155deg, ${rgbCss(iceBright, 0.5)}, ${rgbCss(iceRgb, 0.16)})`,
    "--par-send-bg": `linear-gradient(180deg, #fff, ${rgbToHex(sendMid)} 60%, ${rgbToHex(sendEnd)})`,
    "--par-send-shadow": `inset 0 1px 0 #fff, 0 6px 18px -6px ${rgbCss(dawn2, 0.6)}`,
    "--par-wiz-bg": `linear-gradient(180deg, ${rgbCss(wizTop, 0.52)}, ${rgbCss(wizBot, 0.62)} 45%)`,
    "--par-wiz-sel-bg": rgbCss(iceRgb, 0.14),
    "--par-wiz-scan": `linear-gradient(180deg, transparent, ${rgbCss(iceRgb, 0.2)} 85%, ${rgbCss(iceBright, 0.62)} 99%, transparent)`,
    "--par-drawer-bg": `linear-gradient(180deg, ${rgbToHex(drawerTop)}, ${rgbToHex(drawerBot)} 45%)`,
    "--par-ctrl-track": "rgb(255 255 255 / 0.18)",
    "--par-mark-ice-0": "#ffffff",
    "--par-mark-ice-1": rgbToHex(iceRgb),
    "--par-mark-ice-2": rgbToHex(iceDeepRgb),
    "--par-mark-dawn-0": rgbToHex(dawn1),
    "--par-mark-dawn-1": rgbToHex(dawn2),
    "--par-mark-dawn-2": rgbToHex(dawn3)
  };
}

/** Applies the palette + glass strength tokens to documentElement. */
export function applyPaletteToRoot(
  root: HTMLElement,
  hex: string,
  theme: ThemeMode,
  glassStrength: number,
  reduceTransparency: boolean
): void {
  const palette = buildPalette(hex, theme);
  for (const [k, v] of Object.entries(palette)) {
    root.style.setProperty(k, v);
  }

  // Glass strength (0..100, default 75 = exact reference blur & glass opacity)
  const g = Math.max(0, Math.min(100, glassStrength)) / 75;
  if (reduceTransparency || glassStrength <= 0) {
    root.dataset.glass = "solid";
    root.style.setProperty("--par-blur-float", "none");
    root.style.setProperty("--par-blur-sheet", "none");
    root.style.setProperty("--par-glass-4", palette["--par-glass-solid"]);
    root.style.setProperty("--glass-blur", "0px");
    root.style.setProperty("--glass-sat", "100%");
    root.style.setProperty("--glass-tint-pct", "100%");
    root.style.setProperty("--glass-sheen-a", "0");
    root.style.setProperty("--glass-sheen-b", "0");
    root.style.setProperty("--glass-edge-op", "0");
    root.style.setProperty("--glass-live-lift", "1");
    if (theme === "dark") {
      root.style.setProperty("--par-glass-2", palette["--par-ink-2"]);
      root.style.setProperty("--par-glass-3", palette["--par-ink-3"]);
    } else {
      root.style.setProperty("--par-glass-2", palette["--par-ink-2"]);
      root.style.setProperty("--par-glass-3", palette["--par-ink-0"]);
    }
  } else {
    root.dataset.glass = "on";
    const floatPx = Math.round(22 * g);
    const sheetPx = Math.round(38 * g);
    const sat = Math.round(100 + 70 * g);
    root.style.setProperty("--par-blur-float", `blur(${floatPx}px) saturate(${sat}%) brightness(${theme === "dark" ? 1.08 : 1.02})`);
    root.style.setProperty("--par-blur-sheet", `blur(${sheetPx}px) saturate(${Math.round(100 + 80 * g)}%) brightness(${theme === "dark" ? 1.04 : 1.01})`);
    root.style.setProperty("--glass-blur", `${(26 * g).toFixed(1)}px`);
    root.style.setProperty("--glass-sat", `${Math.round(100 + 65 * g)}%`);
    root.style.setProperty("--glass-tint-pct", `${Math.round(Math.max(30, Math.min(92, 46 + (1 - g) * 44)))}%`);
    root.style.setProperty("--glass-sheen-a", (0.16 * g).toFixed(3));
    root.style.setProperty("--glass-sheen-b", (0.04 * g).toFixed(3));
    root.style.setProperty("--glass-edge-op", Math.min(0.85, 0.6 * g).toFixed(3));
    root.style.setProperty("--glass-live-lift", Math.min(0.95, Math.max(0.38, 0.55 + (1 - g) * 0.35)).toFixed(3));
    // Scale glass-2 / glass-3 opacity slightly around the 75 default so moving the slider has a clear live effect
    const factor = Math.max(0.35, Math.min(1.35, 0.55 + 0.45 * g));
    if (theme === "dark") {
      root.style.setProperty("--par-glass-2", `rgb(255 255 255 / ${(0.065 * factor).toFixed(3)})`);
      root.style.setProperty("--par-glass-3", `rgb(255 255 255 / ${(0.115 * factor).toFixed(3)})`);
    } else {
      const ink2 = hexToRgb(palette["--par-ink-2"]);
      const a2 = Math.max(0.42, Math.min(0.96, 0.96 - 0.24 * g));
      const a3 = Math.max(0.65, Math.min(0.98, 0.98 - 0.06 * g));
      root.style.setProperty("--par-glass-2", rgbCss(ink2, a2));
      root.style.setProperty("--par-glass-3", rgbCss(ink2, a3));
    }
  }

  // Pointer light follows the chosen App color palette
  const lightRgb = hexToRgb(palette["--par-ice"] || ICE_HEX);
  root.style.setProperty("--par-light-rgb", `${lightRgb[0]} ${lightRgb[1]} ${lightRgb[2]}`);
}

export function applyCachedPaletteBeforePaint(): void {
  try {
    const raw = localStorage.getItem(PALETTE_CACHE_KEY);
    if (!raw) return;
    const parsed = JSON.parse(raw) as {
      theme?: string;
      accent?: string;
      glassStrength?: number;
      reduceTransparency?: boolean;
    };
    const theme: ThemeMode =
      parsed.theme === "light"
        ? "light"
        : parsed.theme === "dark"
          ? "dark"
          : window.matchMedia("(prefers-color-scheme: light)").matches
            ? "light"
            : "dark";
    const root = document.documentElement;
    root.dataset.theme = theme;
    root.dataset.reduceTransparency = String(Boolean(parsed.reduceTransparency));
    applyPaletteToRoot(
      root,
      parsed.accent || ICE_HEX,
      theme,
      typeof parsed.glassStrength === "number" ? parsed.glassStrength : 75,
      Boolean(parsed.reduceTransparency)
    );
  } catch {
    // ignore corrupt cache
  }
}
