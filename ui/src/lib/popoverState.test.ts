import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { createRoot, createSignal, Show } from "solid-js";
import { describe, expect, it } from "vitest";
import type { PopoverMenuPayload } from "./menu";

const __dirname = path.dirname(fileURLToPath(import.meta.url));

function makePayload(overrides: Partial<PopoverMenuPayload>): PopoverMenuPayload {
  return {
    id: "menu-a",
    kind: "menu",
    role: "menu",
    items: [],
    theme: "dark",
    accent: "#38bdf8",
    glassStrength: 70,
    reduceTransparency: false,
    cornerRadius: "rounded",
    motion: "full",
    width: 240,
    anchorX: 100,
    anchorY: 100,
    ...overrides,
  };
}

describe("PopoverApp state switching", () => {
  it("open A, close, open B, close, open downloads shows only each menu's own contents", () => {
    createRoot((dispose) => {
      const [payload, setPayload] = createSignal<PopoverMenuPayload | null>(null);
      const [shown, setShown] = createSignal(false);
      const currentPayload = () => payload()!;

      const view = Show({
        get when() {
          return shown();
        },
        get children() {
          const cur = currentPayload();
          if (cur.kind === "downloads") return { view: "downloads", id: cur.id, labels: [] as string[] };
          return {
            view: "menu",
            id: cur.id,
            labels: cur.items.filter((i) => i.kind === "item").map((i) => i.label),
          };
        },
      }) as unknown as () => { view: string; id: string; labels: string[] } | undefined;

      // Initially closed
      expect(view()).toBeUndefined();

      // Open A
      setPayload(
        makePayload({
          id: "ctx-1",
          items: [
            { kind: "item", id: "reload", label: "Reload" },
            { kind: "item", id: "inspect", label: "Inspect" },
          ],
        })
      );
      setShown(true);
      expect(view()).toEqual({ view: "menu", id: "ctx-1", labels: ["Reload", "Inspect"] });

      // Close A
      setShown(false);
      expect(view()).toBeUndefined();

      // Open B
      setPayload(
        makePayload({
          id: "workspace-menu",
          items: [
            { kind: "item", id: "ws-personal", label: "Personal" },
            { kind: "item", id: "ws-work", label: "Work" },
          ],
        })
      );
      setShown(true);
      expect(view()).toEqual({ view: "menu", id: "workspace-menu", labels: ["Personal", "Work"] });

      // Close B
      setShown(false);
      expect(view()).toBeUndefined();

      // Open Downloads
      setPayload(makePayload({ id: "downloads-popover", kind: "downloads", items: [] }));
      setShown(true);
      expect(view()).toEqual({ view: "downloads", id: "downloads-popover", labels: [] });

      // Close Downloads
      setShown(false);
      expect(view()).toBeUndefined();

      dispose();
    });
  });

  it("PopoverApp uses the shown signal with non-callback Show to avoid stale menu mounts", () => {
    const src = fs.readFileSync(path.resolve(__dirname, "../PopoverApp.tsx"), "utf8");
    expect(src).toContain("<Show when={shown()}>");
    expect(src).not.toMatch(/<Show\s+when=\{payload\(\)\}>/);
    expect(src).toContain("setShown(false)");
  });
});
