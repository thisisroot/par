import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const uiSrc = path.resolve(__dirname, "..");

function walkTsx(dir) {
  const out = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) out.push(...walkTsx(full));
    else if (entry.name.endsWith(".tsx")) out.push(full);
  }
  return out;
}

// 1. Guard: no native <select>, no native <input type="color">, no window.alert/confirm
const tsxFiles = walkTsx(uiSrc);
assert.ok(tsxFiles.length > 5, "Expected TSX files under ui/src");

for (const file of tsxFiles) {
  const src = fs.readFileSync(file, "utf8");
  const rel = path.relative(uiSrc, file);
  assert.equal(/<select[\s>]/.test(src), false, `Native <select> found in ${rel}`);
  assert.equal(/type=["']color["']/i.test(src), false, `Native color input found in ${rel}`);
  assert.equal(/\b(?:window\.)?(?:alert|confirm)\s*\(/.test(src), false, `Native alert/confirm found in ${rel}`);
}

// 2. Verify popover clamping math stays >= 8px from every edge
function clampRect(anchor, vw, vh, menuW, menuH, align = "left") {
  const margin = 8;
  const width = Math.max(menuW, anchor.width ?? 0);
  const height = Math.min(menuH, vh - margin * 2);
  let x = align === "right" ? anchor.x + (anchor.width ?? 0) - width : anchor.x;
  x = Math.max(margin, Math.min(x, vw - width - margin));
  const belowY = anchor.y + (anchor.height ?? 0) + (anchor.height ? 6 : 0);
  const aboveY = anchor.y - height - (anchor.height ? 6 : 0);
  let y = belowY;
  if (belowY + height > vh - margin && aboveY >= margin) y = aboveY;
  else y = Math.max(margin, Math.min(belowY, vh - height - margin));
  return { x, y, width, height };
}

// Bottom-right corner flips above and clamps left
const br = clampRect({ x: 1290, y: 830, width: 10, height: 10 }, 1320, 860, 240, 260);
assert.ok(br.x + br.width <= 1320 - 8, "Clamped inside right edge");
assert.ok(br.y >= 8 && br.y + br.height <= 860 - 8, "Flipped above bottom edge");

// Top-left corner stays >= 8px inside
const tl = clampRect({ x: 0, y: 0 }, 1320, 860, 240, 260);
assert.ok(tl.x >= 8 && tl.y >= 8, "Clamped inside top-left edges");

console.log(`menu.test.mjs passed (${tsxFiles.length} TSX files checked, zero native selects/color pickers/alerts).`);
