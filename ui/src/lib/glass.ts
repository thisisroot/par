import type { PopoverMenuPayload } from "./menu";

const root = () => document.documentElement;

export function moveGlass(x: number, y: number): void {
  const s = root().style;
  s.setProperty("--glass-x", `${-x}px`);
  s.setProperty("--glass-y", `${-y}px`);
}

export function clearGlass(): void {
  const r = root();
  r.dataset.glass = "solid";
  r.style.removeProperty("--glass-src");
  r.style.removeProperty("--glass-w");
  r.style.removeProperty("--glass-h");
  r.style.removeProperty("--glass-x");
  r.style.removeProperty("--glass-y");
  r.style.removeProperty("--glass-dim");
  r.style.removeProperty("--glass-frost");
  r.style.removeProperty("--glass-lift");
}

function prefersSolidMedia(): boolean {
  try {
    return (
      window.matchMedia("(forced-colors: active)").matches ||
      window.matchMedia("(prefers-reduced-transparency: reduce)").matches
    );
  } catch {
    return false;
  }
}

/**
 * Applies the in-memory backdrop snapshot to the popover root and adapts dimming/lift
 * to the luminance behind the visible menu so all enabled text stays >= 4.5:1.
 */
export function applyGlass(p: PopoverMenuPayload): Promise<void> {
  const g = p.glass;
  if (!g || !g.src || p.reduceTransparency || p.glassStrength <= 0 || prefersSolidMedia()) {
    clearGlass();
    return Promise.resolve();
  }

  const r = root();
  const s = r.style;
  r.dataset.glass = "on";
  s.setProperty("--glass-src", `url(${g.src})`);
  s.setProperty("--glass-w", `${g.w}px`);
  s.setProperty("--glass-h", `${g.h}px`);
  moveGlass(g.x, g.y);

  return new Promise<void>((resolve) => {
    const img = new Image();
    img.onload = () => {
      try {
        const c = document.createElement("canvas");
        c.width = 16;
        c.height = 16;
        const k = c.getContext("2d");
        if (k && g.w > 0 && g.h > 0) {
          const ratio = img.width / g.w;
          const sampleH = Math.min(Math.max(p.height ?? p.maxHeight ?? 340, 80), Math.max(80, g.h - g.y));
          k.drawImage(img, g.x * ratio, g.y * ratio, p.width * ratio, sampleH * ratio, 0, 0, 16, 16);
          const d = k.getImageData(0, 0, 16, 16).data;
          const l: number[] = [];
          for (let i = 0; i < d.length; i += 4) {
            l.push((0.2126 * d[i] + 0.7152 * d[i + 1] + 0.0722 * d[i + 2]) / 255);
          }
          l.sort((a, b) => a - b);
          const hi = l[Math.floor(l.length * 0.9)] ?? 0.5;
          const lo = l[Math.floor(l.length * 0.1)] ?? 0.5;
          const dark = p.theme !== "light";
          // Keep dark dimming tight enough (0.35) so highlighted rows over pure white stay >= 4.5:1.
          s.setProperty("--glass-dim", String(dark ? Math.min(1.5, 0.35 / Math.max(hi, 0.05)) : 1));
          s.setProperty("--glass-frost", String(Math.max(0.03, 0.1 - hi * 0.2)));
          s.setProperty("--glass-lift", String(dark ? 0 : Math.max(0.44, Math.min(0.8, 0.82 - lo * 0.42))));
        }
      } catch {
        // Keep safe defaults if canvas sampling is unavailable.
      }
      resolve();
    };
    img.onerror = () => {
      clearGlass();
      resolve();
    };
    img.src = g.src;
  });
}
