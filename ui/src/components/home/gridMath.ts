import type { HomeTile } from "../../../../protocol";

export type BreakpointKey = "wide" | "medium" | "narrow";

export function colsForWidth(widthPx: number): { key: BreakpointKey; cols: number } {
  if (widthPx >= 960) return { key: "wide", cols: 12 };
  if (widthPx >= 620) return { key: "medium", cols: 8 };
  return { key: "narrow", cols: 4 };
}

export function rectsOverlap(
  a: { x: number; y: number; w: number; h: number },
  b: { x: number; y: number; w: number; h: number }
): boolean {
  return a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
}

export function clampTile(tile: HomeTile, cols: number): HomeTile {
  const w = Math.max(1, Math.min(tile.w, cols));
  const h = Math.max(1, Math.min(tile.h, 8));
  const x = Math.max(0, Math.min(tile.x, cols - w));
  const y = Math.max(0, tile.y);
  return { ...tile, x, y, w, h };
}

export function findFirstFreeSlot(
  tiles: HomeTile[],
  w: number,
  h: number,
  cols: number,
  ignoreId?: string
): { x: number; y: number } {
  const clampedW = Math.min(w, cols);
  const others = tiles.filter((t) => t.id !== ignoreId);
  for (let y = 0; y < 80; y++) {
    for (let x = 0; x <= cols - clampedW; x++) {
      const cand = { x, y, w: clampedW, h };
      if (!others.some((o) => rectsOverlap(cand, o))) {
        return { x, y };
      }
    }
  }
  const maxY = others.reduce((m, t) => Math.max(m, t.y + t.h), 0);
  return { x: 0, y: maxY };
}

export function compactVertical(tiles: HomeTile[], cols: number): HomeTile[] {
  const sorted = [...tiles]
    .map((t) => clampTile(t, cols))
    .sort((a, b) => a.y - b.y || a.x - b.x);
  const placed: HomeTile[] = [];
  for (const tile of sorted) {
    let y = tile.y;
    while (y > 0) {
      const cand = { ...tile, y: y - 1 };
      if (placed.some((p) => rectsOverlap(cand, p))) break;
      y -= 1;
    }
    placed.push({ ...tile, y });
  }
  return placed;
}

export function placeTileResolvingCollisions(
  tiles: HomeTile[],
  moved: HomeTile,
  cols: number,
  leaveEmptySpaces: boolean
): HomeTile[] {
  const target = clampTile(moved, cols);
  const next = tiles.map((t) => (t.id === target.id ? target : { ...t }));

  // Push colliding tiles downward iteratively
  for (let pass = 0; pass < 24; pass++) {
    let changed = false;
    next.sort((a, b) => a.y - b.y || a.x - b.x);
    for (let i = 0; i < next.length; i++) {
      const cur = next[i];
      for (let j = 0; j < next.length; j++) {
        if (i === j) continue;
        const other = next[j];
        if (!rectsOverlap(cur, other)) continue;
        // Never move the actively placed target
        if (other.id === target.id) {
          next[i] = { ...cur, y: other.y + other.h };
          changed = true;
        } else if (cur.id === target.id || other.y >= cur.y) {
          next[j] = { ...other, y: cur.y + cur.h };
          changed = true;
        }
      }
    }
    if (!changed) break;
  }

  return leaveEmptySpaces ? next : compactVertical(next, cols);
}

/**
 * Derives a layout for medium (8 cols) or narrow (4 cols) from a wider saved layout
 * without modifying or persisting the derived arrangement.
 */
export function deriveLayoutForCols(source: HomeTile[], cols: number): HomeTile[] {
  const sorted = [...source].sort((a, b) => a.y - b.y || a.x - b.x);
  const placed: HomeTile[] = [];
  for (const t of sorted) {
    const w = Math.max(1, Math.min(t.w, cols));
    const slot = findFirstFreeSlot(placed, w, t.h, cols);
    placed.push({ ...t, x: slot.x, y: slot.y, w });
  }
  return placed;
}

export const SIZE_PRESETS: Record<string, { label: string; w: number; h: number }> = {
  small: { label: "Small", w: 3, h: 2 },
  medium: { label: "Medium", w: 4, h: 2 },
  wide: { label: "Wide", w: 8, h: 2 },
  large: { label: "Large", w: 6, h: 4 },
  tall: { label: "Tall", w: 4, h: 4 }
};
