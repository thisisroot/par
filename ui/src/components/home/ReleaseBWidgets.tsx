import { For, Show, createMemo, createSignal, onCleanup, onMount } from "solid-js";
import { Check, Plus, Trash2 } from "lucide-solid";
import type { CommonWidgetProps } from "./ReleaseAWidgets";
import { evaluateArithmetic } from "./calcParser";
import { todayLocalDateKey } from "./dateUtils";

export function CalculatorWidget() {
  const [expr, setExpr] = createSignal("");
  const result = createMemo(() => evaluateArithmetic(expr()));
  return (
    <div class="flex h-full flex-col justify-between gap-2">
      <div class="widget-head-title text-xs font-medium text-par-text-2">Calculator</div>
      <input
        class="w-full rounded-lg border border-[var(--par-border)] bg-[var(--par-input-bg)] px-2.5 py-1.5 font-mono text-sm text-par-text-1 outline-none"
        placeholder="e.g. (42 * 1.15) + 8"
        value={expr()}
        onInput={(e) => setExpr(e.currentTarget.value)}
      />
      <div class="text-right font-mono text-xl font-semibold text-[var(--par-accent)]">
        {result() || "0"}
      </div>
    </div>
  );
}

export function DayProgressWidget(props: CommonWidgetProps) {
  const [now, setNow] = createSignal(new Date());
  onMount(() => {
    const id = window.setInterval(() => {
      if (props.isVisible && !document.hidden) setNow(new Date());
    }, 60000);
    onCleanup(() => window.clearInterval(id));
  });

  const stats = createMemo(() => {
    const d = now();
    const dayPct = Math.round(((d.getHours() * 60 + d.getMinutes()) / 1440) * 100);
    const startYear = new Date(d.getFullYear(), 0, 1).getTime();
    const endYear = new Date(d.getFullYear() + 1, 0, 1).getTime();
    const yearPct = Math.round(((d.getTime() - startYear) / (endYear - startYear)) * 100);
    return { dayPct, yearPct };
  });

  return (
    <div class="flex h-full flex-col justify-center gap-2.5">
      <div class="widget-head-title text-xs font-medium text-par-text-2">Day progress</div>
      <div class="space-y-1">
        <div class="flex justify-between text-xs text-par-text-3">
          <span>Today</span>
          <span>{stats().dayPct}%</span>
        </div>
        <div class="h-2 w-full overflow-hidden rounded-full bg-white/10">
          <div class="h-full rounded-full bg-[var(--par-accent)]" style={{ width: `${stats().dayPct}%` }} />
        </div>
      </div>
      <div class="space-y-1">
        <div class="flex justify-between text-xs text-par-text-3">
          <span>Year</span>
          <span>{stats().yearPct}%</span>
        </div>
        <div class="h-2 w-full overflow-hidden rounded-full bg-white/10">
          <div class="h-full rounded-full bg-white/40" style={{ width: `${stats().yearPct}%` }} />
        </div>
      </div>
    </div>
  );
}

export function QuoteWidget(props: CommonWidgetProps) {
  const quote = createMemo(() => {
    const raw = String(props.tile.config.quotes ?? "").trim();
    const list = raw
      ? raw.split("\n").map((s) => s.trim()).filter(Boolean)
      : ["Small steps every day build quiet momentum.", "Keep your browser light and your mind clear."];
    const dayIndex = Math.floor(Date.now() / 86400000) % list.length;
    return list[dayIndex];
  });
  return (
    <div class="flex h-full flex-col items-center justify-center p-2 text-center">
      <p class="text-sm italic text-par-text-1 leading-relaxed" dir="auto">"{quote()}"</p>
    </div>
  );
}

export function HabitsWidget(props: CommonWidgetProps) {
  const [name, setName] = createSignal("");
  const todayKey = () => todayLocalDateKey();
  const habits = createMemo(() => {
    const raw = props.tile.config.habits;
    return Array.isArray(raw) ? (raw as { id: string; name: string; doneDates: string[] }[]) : [];
  });

  const addHabit = () => {
    if (!name().trim()) return;
    props.onUpdateTileConfig({
      habits: [...habits(), { id: `h-${Date.now()}`, name: name().trim(), doneDates: [] }]
    });
    setName("");
  };

  const toggleToday = (id: string) => {
    const key = todayKey();
    props.onUpdateTileConfig({
      habits: habits().map((h) => {
        if (h.id !== id) return h;
        const has = h.doneDates.includes(key);
        return {
          ...h,
          doneDates: has ? h.doneDates.filter((d) => d !== key) : [...h.doneDates, key]
        };
      })
    });
  };

  const removeHabit = (id: string) => {
    props.onUpdateTileConfig({ habits: habits().filter((h) => h.id !== id) });
  };

  return (
    <div class="flex h-full flex-col gap-2 overflow-hidden">
      <div class="widget-head-title text-xs font-medium text-par-text-2">Habits</div>
      <div class="flex gap-1.5">
        <input
          class="min-w-0 flex-1 rounded-lg border border-[var(--par-border)] bg-[var(--par-input-bg)] px-2 py-1 text-xs text-par-text-1 outline-none"
          placeholder="Add habit..."
          value={name()}
          onInput={(e) => setName(e.currentTarget.value)}
          onKeyDown={(e) => e.key === "Enter" && addHabit()}
          dir="auto"
        />
        <button type="button" class="rounded-lg bg-[var(--par-accent)] px-2 text-[var(--par-on-accent)]" onClick={addHabit}>
          <Plus size={13} />
        </button>
      </div>
      <div class="par-scroll flex-1 space-y-1 overflow-y-auto">
        <For each={habits()}>
          {(h) => {
            const done = () => h.doneDates.includes(todayKey());
            return (
              <div class="group flex items-center gap-2 rounded-lg bg-[var(--par-glass-1)] px-2 py-1.5 text-xs">
                <button
                  type="button"
                  class={`flex h-4 w-4 items-center justify-center rounded border ${
                    done() ? "border-[var(--par-accent)] bg-[var(--par-accent)] text-[var(--par-on-accent)]" : "border-[var(--par-border)]"
                  }`}
                  onClick={() => toggleToday(h.id)}
                >
                  <Show when={done()}><Check size={11} /></Show>
                </button>
                <span class="flex-1 truncate text-par-text-1" dir="auto">{h.name}</span>
                <span class="text-xs text-par-text-3">{h.doneDates.length}d</span>
                <button
                  type="button"
                  class="opacity-0 group-hover:opacity-100 text-par-text-3 hover:text-rose-400"
                  onClick={() => removeHabit(h.id)}
                >
                  <Trash2 size={11} />
                </button>
              </div>
            );
          }}
        </For>
      </div>
    </div>
  );
}

export function ParStatusWidget(props: CommonWidgetProps) {
  const awake = createMemo(() => props.tabs.filter((t) => !t.sleeping).length);
  const sleeping = createMemo(() => props.tabs.filter((t) => t.sleeping).length);
  return (
    <div class="flex h-full flex-col justify-between gap-2">
      <div class="widget-head-title text-xs font-medium text-par-text-2">Par status</div>
      <div class="grid grid-cols-2 gap-2 text-center">
        <div class="rounded-xl bg-[var(--par-glass-1)] p-2">
          <div class="text-lg font-semibold text-par-text-1">{awake()}</div>
          <div class="text-xs text-par-text-3">Awake tabs</div>
        </div>
        <div class="rounded-xl bg-[var(--par-glass-1)] p-2">
          <div class="text-lg font-semibold text-par-text-1">{sleeping()}</div>
          <div class="text-xs text-par-text-3">Sleeping tabs</div>
        </div>
      </div>
    </div>
  );
}
