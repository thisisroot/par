import { For, Show, createMemo, createSignal, onCleanup, onMount } from "solid-js";
import { Portal } from "solid-js/web";
import { Calendar, ChevronLeft, ChevronRight, X } from "lucide-solid";
import { localDateKey, parseLocalDateKey, todayLocalDateKey } from "../home/dateUtils";

interface DatePickerProps {
  value: string;
  onChange: (next: string) => void;
  placeholder?: string;
  clearable?: boolean;
  class?: string;
}

export function DatePicker(props: DatePickerProps) {
  const [open, setOpen] = createSignal(false);
  const [pos, setPos] = createSignal<{ top: number; left: number }>({ top: 0, left: 0 });
  const initialDate = () => parseLocalDateKey(props.value) ?? new Date();
  const [viewYear, setViewYear] = createSignal(initialDate().getFullYear());
  const [viewMonth, setViewMonth] = createSignal(initialDate().getMonth());

  let btnRef: HTMLButtonElement | undefined;
  let popRef: HTMLDivElement | undefined;

  const openPicker = () => {
    if (open()) {
      setOpen(false);
      return;
    }
    const base = parseLocalDateKey(props.value) ?? new Date();
    setViewYear(base.getFullYear());
    setViewMonth(base.getMonth());
    if (btnRef) {
      const r = btnRef.getBoundingClientRect();
      const popW = 244;
      const popH = 268;
      const left = Math.max(8, Math.min(r.left, window.innerWidth - popW - 8));
      const top =
        r.bottom + 6 + popH > window.innerHeight - 8
          ? Math.max(8, r.top - popH - 6)
          : r.bottom + 6;
      setPos({ top, left });
    }
    setOpen(true);
  };

  onMount(() => {
    const onPointerDown = (e: PointerEvent) => {
      if (!open()) return;
      const t = e.target as Node;
      if (popRef?.contains(t) || btnRef?.contains(t)) return;
      setOpen(false);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && open()) {
        e.stopPropagation();
        setOpen(false);
      }
    };
    window.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("keydown", onKeyDown);
    onCleanup(() => {
      window.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("keydown", onKeyDown);
    });
  });

  const monthLabel = createMemo(() =>
    new Date(viewYear(), viewMonth(), 1).toLocaleDateString(undefined, {
      month: "long",
      year: "numeric"
    })
  );

  const displayLabel = createMemo(() => {
    const d = parseLocalDateKey(props.value);
    if (!d) return props.placeholder ?? "Pick date";
    return d.toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" });
  });

  const daysGrid = createMemo(() => {
    const y = viewYear();
    const m = viewMonth();
    const first = new Date(y, m, 1);
    const startPad = first.getDay();
    const daysInMonth = new Date(y, m + 1, 0).getDate();
    const todayKey = todayLocalDateKey();
    const cells: Array<{ key: string; day: number; isToday: boolean; isSelected: boolean } | null> = [];
    for (let i = 0; i < startPad; i++) cells.push(null);
    for (let d = 1; d <= daysInMonth; d++) {
      const key = localDateKey(new Date(y, m, d, 12, 0, 0, 0));
      cells.push({
        key,
        day: d,
        isToday: key === todayKey,
        isSelected: key === props.value
      });
    }
    return cells;
  });

  const stepMonth = (delta: number) => {
    const next = new Date(viewYear(), viewMonth() + delta, 1);
    setViewYear(next.getFullYear());
    setViewMonth(next.getMonth());
  };

  return (
    <>
      <button
        ref={btnRef}
        type="button"
        class={`inline-flex items-center justify-between gap-1.5 rounded-lg border border-[var(--par-border)] bg-[var(--par-input-bg)] px-2 py-1 text-xs text-par-text-1 hover:border-[var(--par-accent)] ${props.class ?? ""}`}
        onClick={openPicker}
      >
        <span class="flex items-center gap-1.5 truncate">
          <Calendar size={12} class="shrink-0 text-par-text-3" />
          <span class={props.value ? "text-par-text-1" : "text-par-text-3"}>{displayLabel()}</span>
        </span>
        <Show when={props.clearable && props.value}>
          <span
            role="button"
            tabIndex={-1}
            class="rounded p-0.5 text-par-text-3 hover:text-par-text-1"
            onClick={(e) => {
              e.stopPropagation();
              props.onChange("");
            }}
            aria-label="Clear date"
          >
            <X size={11} />
          </span>
        </Show>
      </button>

      <Show when={open()}>
        <Portal>
          <div
            ref={popRef}
            class="fixed z-[900] w-[244px] rounded-xl border border-[var(--par-border)] bg-[var(--par-glass-solid)] p-3 shadow-2xl text-xs"
            style={{ top: `${pos().top}px`, left: `${pos().left}px` }}
          >
            <div class="mb-2 flex items-center justify-between">
              <button
                type="button"
                class="rounded-md p-1 text-par-text-2 hover:bg-white/10"
                onClick={() => stepMonth(-1)}
                aria-label="Previous month"
              >
                <ChevronLeft size={14} />
              </button>
              <span class="font-medium text-par-text-1">{monthLabel()}</span>
              <button
                type="button"
                class="rounded-md p-1 text-par-text-2 hover:bg-white/10"
                onClick={() => stepMonth(1)}
                aria-label="Next month"
              >
                <ChevronRight size={14} />
              </button>
            </div>
            <div class="mb-1 grid grid-cols-7 gap-0.5 text-center text-xs text-par-text-3">
              <For each={["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"]}>{(w) => <div>{w}</div>}</For>
            </div>
            <div class="grid grid-cols-7 gap-0.5 text-center">
              <For each={daysGrid()}>
                {(cell) =>
                  cell ? (
                    <button
                      type="button"
                      class={`h-7 rounded-md text-xs transition ${
                        cell.isSelected
                          ? "bg-[var(--par-accent)] font-semibold text-[var(--par-on-accent)]"
                          : cell.isToday
                            ? "border border-[var(--par-accent)] text-par-text-1 font-medium"
                            : "text-par-text-2 hover:bg-white/10"
                      }`}
                      onClick={() => {
                        props.onChange(cell.key);
                        setOpen(false);
                      }}
                    >
                      {cell.day}
                    </button>
                  ) : (
                    <div />
                  )
                }
              </For>
            </div>
            <div class="mt-2 flex items-center justify-between border-t border-[var(--par-border)] pt-2">
              <button
                type="button"
                class="rounded-md px-2 py-1 text-xs text-[var(--par-accent)] hover:bg-white/10"
                onClick={() => {
                  props.onChange(todayLocalDateKey());
                  setOpen(false);
                }}
              >
                Today
              </button>
              <Show when={props.clearable}>
                <button
                  type="button"
                  class="rounded-md px-2 py-1 text-xs text-par-text-3 hover:bg-white/10"
                  onClick={() => {
                    props.onChange("");
                    setOpen(false);
                  }}
                >
                  Clear
                </button>
              </Show>
            </div>
          </div>
        </Portal>
      </Show>
    </>
  );
}
