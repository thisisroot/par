import { For, Show, createEffect } from "solid-js";
import { Search, X } from "lucide-solid";
import type { SuggestRow } from "../lib/addressSuggest";
import { ParMark } from "./ParMark";

export interface AddressSuggestPopoverProps {
  rows: SuggestRow[];
  selectedIndex: number;
  popoverWidth?: number;
  onSelect: (actionId: string) => void;
  onMeasureHeight?: (height: number) => void;
}

/** Highlights only the matched start of each typed word in semi-bold text (safe text nodes only, no innerHTML). */
function HighlightText(props: { text: string; query: string }) {
  const parts = () => {
    const text = props.text;
    const q = props.query.trim().toLowerCase();
    if (!q || !text) return [{ t: text, bold: false }];
    const words = Array.from(new Set(q.split(/\s+/).filter((w) => w.length > 0))).sort(
      (a, b) => b.length - a.length
    );
    if (words.length === 0) return [{ t: text, bold: false }];

    const lower = text.toLowerCase();
    const ranges: [number, number][] = [];

    for (const w of words) {
      // Prefer a word-start match (index 0 or preceded by separator)
      let matchIdx = -1;
      let pos = lower.indexOf(w);
      while (pos !== -1) {
        if (pos === 0 || /[\s\-_./:]/.test(lower[pos - 1])) {
          matchIdx = pos;
          break;
        }
        pos = lower.indexOf(w, pos + 1);
      }
      // Fall back to first substring match only for 3+ letter words
      if (matchIdx === -1 && w.length >= 3) {
        matchIdx = lower.indexOf(w);
      }
      if (matchIdx !== -1) {
        ranges.push([matchIdx, matchIdx + w.length]);
      }
    }

    if (ranges.length === 0) return [{ t: text, bold: false }];
    ranges.sort((a, b) => a[0] - b[0]);
    const merged: [number, number][] = [];
    for (const [s, e] of ranges) {
      if (merged.length === 0 || s > merged[merged.length - 1][1]) {
        merged.push([s, e]);
      } else {
        merged[merged.length - 1][1] = Math.max(merged[merged.length - 1][1], e);
      }
    }

    const out: { t: string; bold: boolean }[] = [];
    let cursor = 0;
    for (const [s, e] of merged) {
      if (s > cursor) out.push({ t: text.slice(cursor, s), bold: false });
      out.push({ t: text.slice(s, e), bold: true });
      cursor = e;
    }
    if (cursor < text.length) out.push({ t: text.slice(cursor), bold: false });
    return out;
  };

  return (
    <>
      <For each={parts()}>
        {(p) => (p.bold ? <b class="font-semibold text-[var(--par-text)]">{p.t}</b> : <>{p.t}</>)}
      </For>
    </>
  );
}

export function AddressSuggestPopover(props: AddressSuggestPopoverProps) {
  let rootRef: HTMLDivElement | undefined;

  createEffect(() => {
    const count = props.rows.length;
    if (count > 0 && rootRef && props.onMeasureHeight) {
      requestAnimationFrame(() => {
        if (rootRef) {
          props.onMeasureHeight?.(Math.ceil(rootRef.scrollHeight));
        }
      });
    }
  });

  const mainRows = () => props.rows.filter((r) => r.kind !== "ai");
  const aiRow = () => props.rows.find((r) => r.kind === "ai");
  const aiIndex = () => props.rows.findIndex((r) => r.kind === "ai");
  const isNarrow = () => (props.popoverWidth ?? 520) < 420;

  const handleRowPointerDown = (e: PointerEvent, row: SuggestRow) => {
    // Prevent taking focus away unnecessarily; trigger selection immediately
    if (e.button === 1) {
      e.preventDefault();
      props.onSelect(`middle:${row.id}`);
      return;
    }
    if (e.button !== 0) return;
    e.preventDefault();
    props.onSelect(`open:${row.id}`);
  };

  return (
    <div
      ref={rootRef}
      role="listbox"
      aria-label="Address bar suggestions"
      class="par-suggest-list par-glass w-full select-none"
      style={{
        padding: "6px",
        "border-radius": "var(--par-r-lg)",
      }}
    >
      <span class="glass-edge" aria-hidden="true" />
      <For each={mainRows()}>
        {(row, idx) => {
          const isSelected = () => idx() === props.selectedIndex;
          return (
            <div
              id={`par-sug-${idx()}`}
              role="option"
              aria-selected={isSelected()}
              class="par-sug-row hov group grid items-center cursor-pointer"
              data-selected={isSelected() ? "" : undefined}
              style={{
                "grid-template-columns": "20px 1fr auto",
                gap: "12px",
                height: "40px",
                padding: "0 12px 0 10px",
                "border-radius": "9px",
                background: isSelected() ? "rgb(var(--par-light-rgb) / 0.13)" : undefined,
                "box-shadow": isSelected() ? "inset 0 0 0 1px rgb(var(--par-light-rgb) / 0.30)" : undefined,
              }}
              onPointerDown={(e) => handleRowPointerDown(e, row)}
            >
              {/* Left 20px icon */}
              <Show
                when={row.kind !== "search"}
                fallback={
                  <span class="grid place-items-center w-5 h-5 text-[var(--par-text-2)]">
                    <Search size={15} stroke-width={1.8} />
                  </span>
                }
              >
                <Show
                  when={row.favicon}
                  fallback={
                    <span
                      class="grid place-items-center w-5 h-5 rounded-[6px] text-[11px] font-bold text-white shrink-0"
                      style={{ background: row.iconColor || "#2563eb" }}
                    >
                      {row.iconLetter || "W"}
                    </span>
                  }
                >
                  <img
                    src={row.favicon}
                    alt=""
                    class="w-5 h-5 rounded-[6px] object-cover shrink-0"
                  />
                </Show>
              </Show>

              {/* Address gets priority over title so hosts are not cut off in narrow windows */}
              <div class="min-w-0 flex items-baseline gap-2.5 overflow-hidden">
                <Show
                  when={row.kind === "tab" || row.kind === "pinned" || row.kind === "visit"}
                  fallback={
                    <>
                      <span class="shrink-0 max-w-[78%] truncate text-[14px] text-[var(--par-text)]">
                        <HighlightText text={row.title} query={row.matchQuery} />
                      </span>
                      <Show when={row.subtitle}>
                        <span class="min-w-0 shrink truncate text-[13px] text-[var(--par-text-3)]">
                          <Show when={row.kind !== "search"} fallback={row.subtitle}>
                            <HighlightText text={row.subtitle} query={row.matchQuery} />
                          </Show>
                        </span>
                      </Show>
                    </>
                  }
                >
                  <span class="min-w-0 shrink truncate text-[14px] text-[var(--par-text)]">
                    <HighlightText text={row.title} query={row.matchQuery} />
                  </span>
                  <Show when={row.subtitle}>
                    <span class="shrink-0 max-w-[65%] truncate text-[13px] text-[var(--par-text-3)]">
                      <HighlightText text={row.subtitle} query={row.matchQuery} />
                    </span>
                  </Show>
                </Show>
              </div>

              {/* Right hint or remove button */}
              <div class="flex items-center gap-1.5 shrink-0">
                <Show when={row.removable}>
                  <button
                    type="button"
                    title="Remove from suggestions"
                    aria-label="Remove from suggestions"
                    class={`w-6 h-6 rounded-[7px] grid place-items-center text-[var(--par-text-3)] hover:text-[var(--par-text)] hover:bg-white/10 transition-opacity ${
                      isSelected() ? "opacity-100" : "opacity-0 group-hover:opacity-100"
                    }`}
                    onPointerDown={(e) => {
                      e.preventDefault();
                      e.stopPropagation();
                      props.onSelect(`remove:${row.visitUrl ?? row.url ?? ""}`);
                    }}
                  >
                    <X size={13} stroke-width={2} />
                  </button>
                </Show>
                <Show when={row.hint && !(isNarrow() && row.hint === "Enter")}>
                  <span
                    class="text-[12px] shrink-0"
                    style={{
                      color: isSelected() ? "var(--par-accent)" : "var(--par-text-3)",
                    }}
                  >
                    {row.hint}
                  </span>
                </Show>
              </div>
            </div>
          );
        }}
      </For>

      {/* Thin divider + Ask Par AI row */}
      <Show when={aiRow()}>
        {(ai) => {
          const isSelected = () => aiIndex() === props.selectedIndex;
          return (
            <>
              <div
                class="my-[5px] mx-[10px] h-px"
                style={{ background: "var(--par-line, rgba(255,255,255,0.08))" }}
              />
              <div
                id={`par-sug-${aiIndex()}`}
                role="option"
                aria-selected={isSelected()}
                class="par-sug-row hov grid items-center cursor-pointer"
                data-selected={isSelected() ? "" : undefined}
                style={{
                  "--par-light-rgb": "var(--par-light-dawn-rgb)",
                  "grid-template-columns": "20px 1fr auto",
                  gap: "12px",
                  height: "40px",
                  padding: "0 12px 0 10px",
                  "border-radius": "9px",
                  background: isSelected() ? "rgb(var(--par-light-rgb) / 0.13)" : undefined,
                  "box-shadow": isSelected() ? "inset 0 0 0 1px rgb(var(--par-light-rgb) / 0.30)" : undefined,
                }}
                onPointerDown={(e) => handleRowPointerDown(e, ai())}
              >
                <span class="grid place-items-center w-5 h-5">
                  <ParMark size={16} tone="dawn" />
                </span>
                <span class="min-w-0 truncate text-[14px] text-[var(--par-text)]">
                  <span>{ai().title}</span>
                  <Show when={ai().subtitle}>
                    <span class="ml-2.5 text-[13px] text-[var(--par-text-3)]">{ai().subtitle}</span>
                  </Show>
                </span>
                <span
                  class="text-[12px] shrink-0"
                  style={{
                    color: isSelected() ? "var(--par-accent)" : "var(--par-text-3)",
                  }}
                >
                  {ai().hint}
                </span>
              </div>
            </>
          );
        }}
      </Show>
    </div>
  );
}
