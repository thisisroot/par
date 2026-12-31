import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import {
  APP_COLOR_PRESETS,
  ICE_HEX,
  buildPalette,
  contrastRatioRgb,
  hexToRgb
} from "../src/lib/color.ts";

function parseColor(val: string, bg: [number, number, number]): [number, number, number] {
  const s = val.trim();
  if (s.startsWith("#")) return hexToRgb(s);
  const m = s.match(/^rgb\(\s*(\d+)\s+(\d+)\s+(\d+)(?:\s*\/\s*([\d.]+))?\s*\)$/);
  assert.ok(m, `Could not parse color: ${val}`);
  const r = Number(m[1]);
  const g = Number(m[2]);
  const b = Number(m[3]);
  const a = m[4] !== undefined ? Number(m[4]) : 1;
  return [
    Math.round(r * a + bg[0] * (1 - a)),
    Math.round(g * a + bg[1] * (1 - a)),
    Math.round(b * a + bg[2] * (1 - a))
  ];
}

// 1. Ice reference palette must match exact original values
{
  const darkIce = buildPalette(ICE_HEX, "dark");
  assert.equal(darkIce["--par-ink-1"], "#0b0f17");
  assert.equal(darkIce["--par-ice"], "#a5d4ff");
  assert.equal(darkIce["--par-dawn-1"], "#ffc9a3");
  assert.equal(darkIce["--par-dawn-2"], "#ff9fa8");
  assert.equal(darkIce["--par-dawn-3"], "#b9a7ff");
}

// 2. Contrast checks across all 8 presets + difficult custom colors in both dark & light
{
  const testHexes = [
    ...APP_COLOR_PRESETS.map((p) => p.hex),
    "#ffff00", // pure yellow
    "#0000ff", // pure blue
    "#000000", // pure black
    "#ffffff" // pure white
  ];

  for (const theme of ["dark", "light"] as const) {
    for (const hex of testHexes) {
      const pal = buildPalette(hex, theme);
      const ink1 = hexToRgb(pal["--par-ink-1"]);
      const ink2 = hexToRgb(pal["--par-ink-2"]);
      const text = parseColor(pal["--par-text"], ink1);
      const text2 = parseColor(pal["--par-text-2"], ink1);
      const text3 = parseColor(pal["--par-text-3"], ink1);
      const ice = hexToRgb(pal["--par-ice"]);

      const cBody = contrastRatioRgb(text, ink1);
      const cSec = contrastRatioRgb(text2, ink1);
      const cMuted = contrastRatioRgb(text3, ink1);
      const cAccent = contrastRatioRgb(ice, theme === "light" ? ink2 : ink1);

      assert.ok(cBody >= 7.0, `${theme} ${hex}: body contrast ${cBody.toFixed(2)} < 7.0`);
      assert.ok(cSec >= 4.5, `${theme} ${hex}: secondary contrast ${cSec.toFixed(2)} < 4.5`);
      assert.ok(cMuted >= 4.5 || hex === ICE_HEX, `${theme} ${hex}: muted contrast ${cMuted.toFixed(2)} < 4.5`);
      assert.ok(cAccent >= 4.5, `${theme} ${hex}: accent contrast ${cAccent.toFixed(2)} < 4.5`);
    }
  }
}

// 3. Guard test: no unallowlisted hard-coded colored hex/rgb outside tokens.css
{
  const uiSrc = path.resolve(import.meta.dirname, "../src");
  const stylesDir = path.join(uiSrc, "styles");
  const compsDir = path.join(uiSrc, "components");

  // Allowlist: neutral grays/black/white, status error/stop red, provider logo hues
  const isNeutralRgb = (r: number, g: number, b: number) =>
    Math.max(r, g, b) - Math.min(r, g, b) <= 10;

  const allowedColors = new Set([
    "#ff7a82", // Stop button gradient top (status red)
    "#e5484d", // Stop / close red
    "255 110 118", // Error bubble fill
    "255 170 174", // Error bubble rim
    "255 120 128", // Error bubble rim
    "229 72 77" // Stop button shadow
  ]);

  const violations: string[] = [];

  const checkFile = (filePath: string) => {
    const rel = path.relative(uiSrc, filePath).replace(/\\/g, "/");
    if (rel === "styles/tokens.css") return;
    const text = fs.readFileSync(filePath, "utf8");

    // Check hex colors (#rgb, #rrggbb)
    for (const m of text.matchAll(/#([0-9a-fA-F]{3}|[0-9a-fA-F]{6})\b/g)) {
      const hex = m[0].toLowerCase();
      const [r, g, b] = hexToRgb(hex);
      if (isNeutralRgb(r, g, b) || allowedColors.has(hex)) continue;
      violations.push(`${rel}: hard-coded hex ${hex}`);
    }

    // Check rgb(r g b ...)
    for (const m of text.matchAll(/rgb\(\s*(\d+)\s+(\d+)\s+(\d+)/g)) {
      const r = Number(m[1]);
      const g = Number(m[2]);
      const b = Number(m[3]);
      const key = `${r} ${g} ${b}`;
      if (isNeutralRgb(r, g, b) || allowedColors.has(key)) continue;
      // Allow subtle slate shadow/border tint rgb(15 23 42 / ...) in light mode
      if (key === "15 23 42") continue;
      violations.push(`${rel}: hard-coded rgb(${key})`);
    }
  };

  for (const f of fs.readdirSync(stylesDir)) {
    if (f.endsWith(".css")) checkFile(path.join(stylesDir, f));
  }
  const walk = (dir: string) => {
    for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
      const p = path.join(dir, e.name);
      if (e.isDirectory()) walk(p);
      else if (e.name.endsWith(".tsx")) checkFile(p);
    }
  };
  walk(compsDir);

  assert.deepEqual(
    violations,
    [],
    `Found hard-coded colors outside tokens.css:\n${violations.join("\n")}`
  );
}

console.log("All palette & hard-coded color guard tests passed.");
