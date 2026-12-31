import { For, Show, createMemo, createSignal, onCleanup, onMount } from "solid-js";
import { ArrowRight, Check, Download, FolderOpen, Pause, Play, Plus, RotateCcw, Search, Trash2, X } from "lucide-solid";
import type { DownloadItem, HomeTile, NoteItem, TabInfo, TodoItem, TodoList } from "../../../../protocol";
import {
  cancelDownload,
  listDownloads,
  listenDownloadsUpdated,
  openDownloadFile,
  pauseDownload,
  resumeDownload,
  revealDownloadFile
} from "../../lib/bridge";
import { ParMark } from "../ParMark";
import { SiteTile } from "../SiteTile";
import { DatePicker } from "../ui/DatePicker";
import { localDateKey, parseLocalDateKey } from "./dateUtils";

export interface CommonWidgetProps {
  tile: HomeTile;
  isVisible: boolean;
  tabs: TabInfo[];
  todos: TodoItem[];
  todoLists: TodoList[];
  notes: NoteItem[];
  onOpenUrl: (input: string) => void;
  onSwitchTab: (tabId: string) => void;
  onOpenAi: (prefill?: string) => void;
  onOpenDownloads: () => void;
  onNotify?: (message: string) => void;
  onUpdateTodos: (next: TodoItem[]) => void;
  onUpdateTodoLists?: (next: TodoList[]) => void;
  onUpdateNotes: (next: NoteItem[]) => void;
  onUpdateTileConfig: (patch: Record<string, unknown>) => void;
}

export function GreetingWidget(props: CommonWidgetProps) {
  const text = createMemo(() => {
    const custom = String(props.tile.config.customText ?? "").trim();
    if (custom) return custom;
    const h = new Date().getHours();
    const base = h < 5 ? "Still up?" : h < 12 ? "Good morning" : h < 18 ? "Good afternoon" : "Good evening";
    const name = String(props.tile.config.name ?? "").trim();
    return name ? `${base}, ${name}` : base;
  });
  return (
    <div class="flex h-full flex-col items-center justify-center gap-2 text-center">
      <ParMark size={props.tile.h >= 2 ? 48 : 30} unfold />
      <h1 class="text-2xl font-semibold tracking-tight text-par-text-1" dir="auto">
        {text()}
      </h1>
    </div>
  );
}

import { getGlobalAddressSuggestContext, useAddressSuggest } from "../../lib/useAddressSuggest";

export function SearchWidget(props: CommonWidgetProps) {
  const [query, setQuery] = createSignal("");
  let formRef: HTMLFormElement | undefined;
  let inputRef: HTMLInputElement | undefined;
  const globalCtx = getGlobalAddressSuggestContext();
  const suggest = globalCtx
    ? useAddressSuggest({
        context: globalCtx,
        getAnchorEl: () => formRef,
        getInputEl: () => inputRef,
        getDisplayValue: () => query(),
        setDisplayValue: (v) => setQuery(v),
        getPageUrl: () => "par://home",
        isHomeBox: true,
      })
    : null;

  return (
    <div class="flex h-full flex-col justify-center gap-1.5">
      <form
        ref={formRef}
        class="hero rim relative flex items-center gap-2.5 px-3.5 py-2"
        onSubmit={(e) => {
          e.preventDefault();
          if (suggest) suggest.submitCurrent();
          else if (query().trim()) props.onOpenUrl(query().trim());
        }}
      >
        <Search size={17} stroke-width={1.7} class="shrink-0 text-par-text-2" />
        <input
          ref={inputRef}
          class="min-w-0 flex-1 bg-transparent text-sm text-par-text-1 outline-none placeholder:text-par-text-3"
          role="combobox"
          aria-autocomplete="both"
          aria-expanded={suggest ? suggest.open() : false}
          aria-controls="par-address-suggest-listbox"
          value={query()}
          onInput={(e) => {
            if (suggest) suggest.onInput(e);
            else setQuery(e.currentTarget.value);
          }}
          onMouseDown={(e) => suggest?.onMouseDown(e)}
          onContextMenu={() => suggest?.onContextMenu()}
          onFocus={() => suggest?.onFocus()}
          onBlur={() => suggest?.onBlur()}
          onKeyDown={(e) => suggest?.onKeyDown(e)}
          onPaste={() => suggest?.onPaste()}
          onCompositionStart={() => suggest?.onCompositionStart()}
          onCompositionEnd={(e) => suggest?.onCompositionEnd(e)}
          placeholder={String(props.tile.config.placeholder ?? "Search or enter address")}
          aria-label="Search or enter address"
          spellcheck={false}
          autocomplete="off"
          dir="auto"
        />
        <button type="submit" class="go btn-primary h-7 w-7 rounded-lg flex items-center justify-center" aria-label="Go">
          <ArrowRight size={15} />
        </button>
      </form>
    </div>
  );
}

export function ShortcutsWidget(props: CommonWidgetProps) {
  const [adding, setAdding] = createSignal(false);
  const [newName, setNewName] = createSignal("");
  const [newUrl, setNewUrl] = createSignal("");

  const items = createMemo(() => {
    const raw = props.tile.config.items;
    if (Array.isArray(raw)) return raw as { name: string; url: string }[];
    return [
      { name: "GitHub", url: "https://github.com" },
      { name: "YouTube", url: "https://youtube.com" },
      { name: "Gmail", url: "https://mail.google.com" },
      { name: "DuckDuckGo", url: "https://duckduckgo.com" }
    ];
  });

  const addShortcut = () => {
    if (!newUrl().trim()) return;
    const url = newUrl().includes("://") ? newUrl().trim() : `https://${newUrl().trim()}`;
    const name = newName().trim() || url.replace(/^https?:\/\//, "").split("/")[0];
    props.onUpdateTileConfig({ items: [...items(), { name, url }] });
    setNewName("");
    setNewUrl("");
    setAdding(false);
  };

  const removeShortcut = (idx: number) => {
    props.onUpdateTileConfig({ items: items().filter((_, i) => i !== idx) });
  };

  const isList = () => props.tile.config.layout === "list";

  return (
    <div class="flex h-full flex-col gap-2 overflow-hidden">
      <div class="widget-head-title flex items-center justify-between text-xs font-medium text-par-text-2">
        <span>Shortcuts</span>
        <button
          type="button"
          class="rounded p-1 text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
          onClick={() => setAdding((v) => !v)}
          title="Add shortcut"
        >
          <Plus size={13} />
        </button>
      </div>
      <Show when={adding()}>
        <div class="flex gap-1.5">
          <input
            class="w-24 rounded-md border border-[var(--par-border)] bg-[var(--par-input-bg)] px-2 py-1 text-xs text-par-text-1 outline-none"
            placeholder="Name"
            value={newName()}
            onInput={(e) => setNewName(e.currentTarget.value)}
            dir="auto"
          />
          <input
            class="flex-1 rounded-md border border-[var(--par-border)] bg-[var(--par-input-bg)] px-2 py-1 text-xs text-par-text-1 outline-none"
            placeholder="https://..."
            value={newUrl()}
            onInput={(e) => setNewUrl(e.currentTarget.value)}
            onKeyDown={(e) => e.key === "Enter" && addShortcut()}
          />
          <button
            type="button"
            class="rounded-md bg-[var(--par-accent)] px-2 py-1 text-xs font-medium text-[var(--par-on-accent)]"
            onClick={addShortcut}
          >
            Add
          </button>
        </div>
      </Show>
      <div class={isList() ? "par-scroll flex-1 overflow-y-auto space-y-1" : "par-scroll grid flex-1 grid-cols-4 gap-2 overflow-y-auto content-start"}>
        <For each={items()}>
          {(site, i) => (
            <div class="group relative">
              <button
                type="button"
                class={`w-full rounded-xl border border-white/10 bg-white/[0.04] hover:bg-white/[0.09] transition flex ${
                  isList() ? "items-center gap-2 px-2.5 py-1.5 text-left" : "flex-col items-center justify-center gap-1.5 p-2"
                }`}
                onClick={() => props.onOpenUrl(site.url)}
              >
                <SiteTile url={site.url} />
                <Show when={props.tile.config.showLabels !== false}>
                  <span class="truncate text-xs text-par-text-1 max-w-full" dir="auto">{site.name}</span>
                </Show>
              </button>
              <button
                type="button"
                class="absolute right-1 top-1 hidden group-hover:flex rounded bg-black/60 p-0.5 text-par-text-3 hover:text-rose-400"
                onClick={(e) => {
                  e.stopPropagation();
                  removeShortcut(i());
                }}
                aria-label="Remove shortcut"
              >
                <Trash2 size={10} />
              </button>
            </div>
          )}
        </For>
      </div>
    </div>
  );
}

export function ClockWidget(props: CommonWidgetProps) {
  const [now, setNow] = createSignal(new Date());

  onMount(() => {
    const id = window.setInterval(() => {
      if (props.isVisible && !document.hidden) setNow(new Date());
    }, 1000);
    onCleanup(() => window.clearInterval(id));
  });

  const hour24 = () => Boolean(props.tile.config.hour24);
  const showSeconds = () => Boolean(props.tile.config.showSeconds);
  const showDate = () => props.tile.config.showDate !== false;
  const isAnalog = () => props.tile.config.style === "analog";

  const timeStr = createMemo(() =>
    new Intl.DateTimeFormat(undefined, {
      hour: "2-digit",
      minute: "2-digit",
      second: showSeconds() ? "2-digit" : undefined,
      hour12: !hour24()
    }).format(now())
  );

  const dateStr = createMemo(() =>
    now().toLocaleDateString(undefined, { weekday: "long", month: "short", day: "numeric" })
  );

  const angles = createMemo(() => {
    const d = now();
    const s = d.getSeconds() * 6;
    const m = d.getMinutes() * 6 + d.getSeconds() * 0.1;
    const h = (d.getHours() % 12) * 30 + d.getMinutes() * 0.5;
    return { h, m, s };
  });

  return (
    <div class="flex h-full flex-col items-center justify-center gap-1 text-center">
      <Show
        when={!isAnalog()}
        fallback={
          <svg viewBox="0 0 100 100" class="h-24 w-24">
            <circle cx="50" cy="50" r="46" fill="none" stroke="currentColor" stroke-opacity="0.25" stroke-width="2" />
            <line x1="50" y1="50" x2="50" y2="24" stroke="currentColor" stroke-width="3" stroke-linecap="round" transform={`rotate(${angles().h} 50 50)`} />
            <line x1="50" y1="50" x2="50" y2="14" stroke="currentColor" stroke-width="2" stroke-linecap="round" transform={`rotate(${angles().m} 50 50)`} />
            <Show when={showSeconds()}>
              <line x1="50" y1="54" x2="50" y2="12" stroke="var(--par-accent)" stroke-width="1.2" stroke-linecap="round" transform={`rotate(${angles().s} 50 50)`} />
            </Show>
            <circle cx="50" cy="50" r="2.5" fill="var(--par-accent)" />
          </svg>
        }
      >
        <div class="text-3xl font-semibold tracking-tight tabular-nums text-par-text-1">{timeStr()}</div>
      </Show>
      <Show when={showDate()}>
        <div class="text-xs text-par-text-3">{dateStr()}</div>
      </Show>
    </div>
  );
}

const WORLD_CLOCK_PRESETS = [
  { label: "Tehran", tz: "Asia/Tehran" },
  { label: "London", tz: "Europe/London" },
  { label: "Warsaw", tz: "Europe/Warsaw" },
  { label: "New York", tz: "America/New_York" },
  { label: "San Francisco", tz: "America/Los_Angeles" },
  { label: "Dubai", tz: "Asia/Dubai" },
  { label: "Tokyo", tz: "Asia/Tokyo" },
  { label: "Sydney", tz: "Australia/Sydney" }
];

export function WorldClocksWidget(props: CommonWidgetProps) {
  const [now, setNow] = createSignal(new Date());
  const [adding, setAdding] = createSignal(false);
  const [cityLabel, setCityLabel] = createSignal("");
  const [cityTz, setCityTz] = createSignal("Asia/Tehran");

  onMount(() => {
    const id = window.setInterval(() => {
      if (props.isVisible && !document.hidden) setNow(new Date());
    }, 30000);
    onCleanup(() => window.clearInterval(id));
  });

  const cities = createMemo(() => {
    const raw = props.tile.config.cities;
    if (Array.isArray(raw) && raw.length > 0) return raw as { label: string; tz: string }[];
    return [
      { label: "London", tz: "Europe/London" },
      { label: "New York", tz: "America/New_York" },
      { label: "Tokyo", tz: "Asia/Tokyo" }
    ];
  });

  const addCity = () => {
    const tz = cityTz().trim();
    if (!tz) return;
    try {
      new Intl.DateTimeFormat(undefined, { timeZone: tz }).format(new Date());
    } catch {
      return;
    }
    const label = cityLabel().trim() || tz.split("/").pop()?.replace(/_/g, " ") || tz;
    props.onUpdateTileConfig({ cities: [...cities(), { label, tz }] });
    setCityLabel("");
    setAdding(false);
  };

  const removeCity = (idx: number) => {
    props.onUpdateTileConfig({ cities: cities().filter((_, i) => i !== idx) });
  };

  const hour24 = () => Boolean(props.tile.config.hour24);

  return (
    <div class="flex h-full flex-col gap-2 overflow-hidden">
      <div class="widget-head-title flex items-center justify-between text-xs font-medium text-par-text-2">
        <span>World clocks</span>
        <button
          type="button"
          class="rounded p-1 text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
          onClick={() => setAdding((v) => !v)}
          title="Add city"
        >
          <Plus size={13} />
        </button>
      </div>
      <Show when={adding()}>
        <div class="space-y-1.5 rounded-lg border border-white/10 bg-[var(--par-input-bg)] p-2 text-xs">
          <div class="flex flex-wrap gap-1">
            <For each={WORLD_CLOCK_PRESETS}>
              {(p) => (
                <button
                  type="button"
                  class="rounded bg-white/10 px-1.5 py-0.5 text-xs text-par-text-2 hover:bg-white/20"
                  onClick={() => {
                    props.onUpdateTileConfig({ cities: [...cities(), p] });
                    setAdding(false);
                  }}
                >
                  + {p.label}
                </button>
              )}
            </For>
          </div>
          <div class="flex gap-1">
            <input
              class="w-20 rounded border border-white/10 bg-black/30 px-1.5 py-1 text-xs text-par-text-1 outline-none"
              placeholder="City"
              value={cityLabel()}
              onInput={(e) => setCityLabel(e.currentTarget.value)}
            />
            <input
              class="flex-1 rounded border border-white/10 bg-black/30 px-1.5 py-1 text-xs text-par-text-1 outline-none"
              placeholder="IANA zone (e.g. Europe/Berlin)"
              value={cityTz()}
              onInput={(e) => setCityTz(e.currentTarget.value)}
              onKeyDown={(e) => e.key === "Enter" && addCity()}
            />
            <button type="button" class="rounded bg-[var(--par-accent)] px-2 text-xs font-medium text-[var(--par-on-accent)]" onClick={addCity}>
              Add
            </button>
          </div>
        </div>
      </Show>
      <div class="flex-1 space-y-1.5 overflow-y-auto">
        <For each={cities()}>
          {(c, idx) => {
            const info = createMemo(() => {
              const d = now();
              try {
                const time = new Intl.DateTimeFormat(undefined, {
                  timeZone: c.tz,
                  hour: "2-digit",
                  minute: "2-digit",
                  hour12: !hour24()
                }).format(d);
                const hr = Number(
                  new Intl.DateTimeFormat("en-US", { timeZone: c.tz, hour: "numeric", hour12: false }).format(d)
                );
                const working = hr >= 9 && hr < 18;
                return { time, working };
              } catch {
                return { time: "--:--", working: false };
              }
            });
            return (
              <div class="group flex items-center justify-between rounded-lg bg-white/[0.04] px-2.5 py-1.5 text-xs">
                <div class="flex items-center gap-2">
                  <span class={`h-2 w-2 rounded-full ${info().working ? "bg-emerald-400" : "bg-slate-500"}`} />
                  <span class="text-par-text-1">{c.label}</span>
                </div>
                <div class="flex items-center gap-1.5">
                  <span class="tabular-nums font-medium text-par-text-2">{info().time}</span>
                  <button
                    type="button"
                    class="opacity-0 group-hover:opacity-100 text-par-text-3 hover:text-rose-400"
                    onClick={() => removeCity(idx())}
                    aria-label="Remove city"
                  >
                    <Trash2 size={11} />
                  </button>
                </div>
              </div>
            );
          }}
        </For>
      </div>
    </div>
  );
}

function advanceRepeatDate(dueDate: string | null | undefined, repeat: "daily" | "weekly" | "monthly"): string {
  const base = (dueDate ? parseLocalDateKey(dueDate) : null) ?? new Date();
  const next = new Date(base.getFullYear(), base.getMonth(), base.getDate(), 12, 0, 0, 0);
  if (repeat === "daily") next.setDate(next.getDate() + 1);
  else if (repeat === "weekly") next.setDate(next.getDate() + 7);
  else if (repeat === "monthly") next.setMonth(next.getMonth() + 1);
  return localDateKey(next);
}

export function TodoWidget(props: CommonWidgetProps) {
  const [text, setText] = createSignal("");
  const [due, setDue] = createSignal("");
  const [repeat, setRepeat] = createSignal<"" | "daily" | "weekly" | "monthly">("");
  const [addingList, setAddingList] = createSignal(false);
  const [newListName, setNewListName] = createSignal("");

  const listId = () => String(props.tile.config.listId ?? props.todoLists[0]?.id ?? "default");
  const hideDone = () => Boolean(props.tile.config.hideDone);

  const visibleTodos = createMemo(() =>
    props.todos
      .filter((t) => t.listId === listId() && (!hideDone() || !t.done))
      .sort((a, b) => Number(a.done) - Number(b.done) || a.order - b.order)
  );

  const addList = () => {
    const name = newListName().trim();
    if (!name || !props.onUpdateTodoLists) return;
    const id = `list-${Date.now()}`;
    props.onUpdateTodoLists([...props.todoLists, { id, name }]);
    props.onUpdateTileConfig({ listId: id });
    setNewListName("");
    setAddingList(false);
  };

  const addTodo = () => {
    const val = text().trim();
    if (!val) return;
    const rep = repeat() || null;
    const item: TodoItem = {
      id: `todo-${Date.now()}`,
      listId: listId(),
      text: val,
      done: false,
      dueDate: due() || (rep ? localDateKey(new Date()) : null),
      repeat: rep,
      order: props.todos.length
    };
    props.onUpdateTodos([...props.todos, item]);
    setText("");
    setDue("");
    setRepeat("");
  };

  const toggleTodo = (id: string) => {
    props.onUpdateTodos(
      props.todos.map((t) => {
        if (t.id !== id) return t;
        if (!t.done && t.repeat) {
          return { ...t, done: false, dueDate: advanceRepeatDate(t.dueDate, t.repeat) };
        }
        return { ...t, done: !t.done };
      })
    );
  };

  const deleteTodo = (id: string) => {
    props.onUpdateTodos(props.todos.filter((t) => t.id !== id));
  };

  return (
    <div class="flex h-full flex-col gap-2 overflow-hidden">
      <div class="flex items-center justify-between gap-1 text-xs font-medium text-par-text-2">
        <div class="flex items-center gap-1 overflow-x-auto">
          <For each={props.todoLists}>
            {(lst) => (
              <button
                type="button"
                class={`rounded-md px-2 py-0.5 text-xs ${
                  listId() === lst.id ? "bg-white/15 text-par-text-1" : "text-par-text-3 hover:bg-white/10"
                }`}
                onClick={() => props.onUpdateTileConfig({ listId: lst.id })}
              >
                {lst.name}
              </button>
            )}
          </For>
          <Show when={props.onUpdateTodoLists}>
            <button
              type="button"
              class="rounded p-0.5 text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
              title="New list"
              onClick={() => setAddingList((v) => !v)}
            >
              <Plus size={12} />
            </button>
          </Show>
        </div>
        <span class="shrink-0 text-xs text-par-text-3">{visibleTodos().filter((t) => !t.done).length} open</span>
      </div>
      <Show when={addingList()}>
        <div class="flex gap-1">
          <input
            class="flex-1 rounded-lg border border-[var(--par-border)] bg-[var(--par-input-bg)] px-2 py-1 text-xs text-par-text-1 outline-none"
            placeholder="New list name..."
            value={newListName()}
            onInput={(e) => setNewListName(e.currentTarget.value)}
            onKeyDown={(e) => e.key === "Enter" && addList()}
            dir="auto"
          />
          <button type="button" class="rounded-lg bg-[var(--par-accent)] px-2 text-xs font-medium text-[var(--par-on-accent)]" onClick={addList}>
            Create
          </button>
        </div>
      </Show>
      <div class="flex flex-wrap gap-1.5">
        <input
          class="min-w-[100px] flex-1 rounded-lg border border-[var(--par-border)] bg-[var(--par-input-bg)] px-2.5 py-1 text-xs text-par-text-1 outline-none"
          placeholder="Add a task..."
          value={text()}
          onInput={(e) => setText(e.currentTarget.value)}
          onKeyDown={(e) => e.key === "Enter" && addTodo()}
          dir="auto"
        />
        <DatePicker
          class="w-28"
          value={due()}
          onChange={setDue}
          placeholder="Due date"
          clearable
        />
        <button
          type="button"
          class={`rounded-lg border border-[var(--par-border)] px-2 py-1 text-xs ${
            repeat() ? "bg-[var(--par-accent)]/20 text-[var(--par-accent)]" : "text-par-text-3 hover:bg-white/10"
          }`}
          title="Cycle repeat: None / Daily / Weekly / Monthly"
          onClick={() => {
            const order: Array<"" | "daily" | "weekly" | "monthly"> = ["", "daily", "weekly", "monthly"];
            setRepeat(order[(order.indexOf(repeat()) + 1) % order.length]);
          }}
        >
          {repeat() || "Once"}
        </button>
        <button
          type="button"
          class="rounded-lg bg-[var(--par-accent)] px-2 py-1 text-[var(--par-on-accent)]"
          onClick={addTodo}
          aria-label="Add task"
        >
          <Plus size={14} />
        </button>
      </div>
      <div class="par-scroll flex-1 space-y-1 overflow-y-auto pr-0.5">
        <For each={visibleTodos()}>
          {(item) => (
            <div class="group flex items-center gap-2 rounded-lg bg-[var(--par-glass-1)] px-2 py-1.5 text-xs">
              <button
                type="button"
                class={`flex h-4 w-4 shrink-0 items-center justify-center rounded border ${
                  item.done ? "border-[var(--par-accent)] bg-[var(--par-accent)] text-[var(--par-on-accent)]" : "border-[var(--par-border)]"
                }`}
                onClick={() => toggleTodo(item.id)}
                aria-label="Toggle task"
              >
                <Show when={item.done}><Check size={11} /></Show>
              </button>
              <span class={`min-w-0 flex-1 truncate ${item.done ? "line-through text-par-text-3" : "text-par-text-1"}`} dir="auto">
                {item.text}
              </span>
              <Show when={item.repeat}>
                <span class="rounded bg-white/10 px-1 text-xs text-par-text-3">{item.repeat}</span>
              </Show>
              <Show when={item.dueDate}>
                <span class="text-xs text-par-text-3">{item.dueDate}</span>
              </Show>
              <button
                type="button"
                class="opacity-0 group-hover:opacity-100 text-par-text-3 hover:text-rose-400"
                onClick={() => deleteTodo(item.id)}
                aria-label="Delete task"
              >
                <Trash2 size={12} />
              </button>
            </div>
          )}
        </For>
      </div>
    </div>
  );
}

export function NotesWidget(props: CommonWidgetProps) {
  const note = createMemo(() => {
    const id = String(props.tile.config.noteId ?? "");
    return props.notes.find((n) => n.id === id) ?? props.notes[0] ?? {
      id: "note-1",
      title: "Quick note",
      body: "",
      color: "",
      updatedMs: Date.now()
    };
  });

  const updateBody = (body: string) => {
    const cur = note();
    const exists = props.notes.some((n) => n.id === cur.id);
    const updated: NoteItem = { ...cur, body, updatedMs: Date.now() };
    props.onUpdateNotes(exists ? props.notes.map((n) => (n.id === cur.id ? updated : n)) : [...props.notes, updated]);
  };

  return (
    <div class="flex h-full flex-col gap-1.5 overflow-hidden">
      <div class="widget-head-title text-xs font-medium text-par-text-2">Notes</div>
      <textarea
        class="par-scroll flex-1 resize-none rounded-lg border border-[var(--par-border)] bg-[var(--par-input-bg)] p-2 text-xs text-par-text-1 outline-none placeholder:text-par-text-3"
        placeholder="Jot something down..."
        value={note().body}
        onInput={(e) => updateBody(e.currentTarget.value)}
        dir="auto"
      />
    </div>
  );
}

export function FocusTimerWidget(props: CommonWidgetProps) {
  const workSec = () => Number(props.tile.config.workMin ?? 25) * 60;
  const breakSec = () => Number(props.tile.config.breakMin ?? 5) * 60;
  const [isBreak, setIsBreak] = createSignal(false);
  const [remaining, setRemaining] = createSignal(workSec());
  const [endTimeMs, setEndTimeMs] = createSignal<number | null>(null);
  const [rounds, setRounds] = createSignal(0);

  const running = () => endTimeMs() !== null;

  const tick = () => {
    const end = endTimeMs();
    if (end === null) return;
    const left = Math.ceil((end - Date.now()) / 1000);
    if (left > 0) {
      setRemaining(left);
      return;
    }
    // Timer finished (even if Home was hidden!)
    if (!isBreak()) {
      setRounds((n) => n + 1);
      setIsBreak(true);
      const nextSec = breakSec();
      setRemaining(nextSec);
      setEndTimeMs(null);
      props.onNotify?.("Focus round complete! Time for a short break.");
    } else {
      setIsBreak(false);
      const nextSec = workSec();
      setRemaining(nextSec);
      setEndTimeMs(null);
      props.onNotify?.("Break finished! Ready for your next focus round.");
    }
  };

  onMount(() => {
    const id = window.setInterval(tick, 1000);
    onCleanup(() => window.clearInterval(id));
  });

  const toggleRunning = () => {
    if (running()) {
      tick();
      setEndTimeMs(null);
    } else {
      setEndTimeMs(Date.now() + remaining() * 1000);
    }
  };

  const formatted = createMemo(() => {
    const m = Math.floor(remaining() / 60);
    const s = remaining() % 60;
    return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  });

  return (
    <div class="flex h-full flex-col items-center justify-between py-1">
      <div class="flex w-full items-center justify-between text-xs text-par-text-2">
        <span>{isBreak() ? "Break" : "Focus"}</span>
        <span class="text-xs text-par-text-3">Rounds: {rounds()}</span>
      </div>
      <div class="text-3xl font-semibold tabular-nums text-par-text-1">{formatted()}</div>
      <div class="flex items-center gap-2">
        <button
          type="button"
          class="flex items-center gap-1 rounded-lg bg-[var(--par-accent)] px-3 py-1 text-xs font-medium text-[var(--par-on-accent)]"
          onClick={toggleRunning}
        >
          {running() ? <Pause size={12} /> : <Play size={12} />}
          <span>{running() ? "Pause" : "Start"}</span>
        </button>
        <button
          type="button"
          class="rounded-lg border border-white/15 p-1.5 text-par-text-2 hover:bg-white/10"
          onClick={() => {
            setEndTimeMs(null);
            setIsBreak(false);
            setRemaining(workSec());
          }}
          aria-label="Reset timer"
        >
          <RotateCcw size={12} />
        </button>
      </div>
    </div>
  );
}

export function CountdownWidget(props: CommonWidgetProps) {
  const eventName = () => String(props.tile.config.eventName ?? "Upcoming event");
  const defaultTarget = localDateKey(new Date(Date.now() + 30 * 86400000));
  const targetStr = () => {
    const raw = String(props.tile.config.targetDate ?? "").trim();
    return raw || defaultTarget;
  };
  const diffDays = createMemo(() => {
    const parsed = parseLocalDateKey(targetStr());
    if (!parsed) return 0;
    const today = new Date();
    const todayNoon = new Date(today.getFullYear(), today.getMonth(), today.getDate(), 12, 0, 0, 0);
    return Math.round((parsed.getTime() - todayNoon.getTime()) / 86400000);
  });
  return (
    <div class="flex h-full flex-col items-center justify-center gap-1 text-center">
      <div class="text-xs text-par-text-3" dir="auto">{eventName()}</div>
      <div class="text-3xl font-semibold tabular-nums text-par-text-1">
        {diffDays() === 0 ? "Today" : diffDays() > 0 ? `${diffDays()}d` : `${Math.abs(diffDays())}d ago`}
      </div>
      <div class="text-xs text-par-text-3">{targetStr()}</div>
    </div>
  );
}

export function AskAiWidget(props: CommonWidgetProps) {
  const prompts = createMemo(() => {
    const raw = String(props.tile.config.prompts ?? "Summarize my day, Plan my week");
    return raw.split(",").map((s) => s.trim()).filter(Boolean).slice(0, 4);
  });

  return (
    <div class="flex h-full flex-col justify-center gap-2">
      <button
        type="button"
        class="ai-row rim hov press flex w-full items-center justify-between px-3 py-2"
        onClick={() => props.onOpenAi()}
      >
        <div class="flex items-center gap-2">
          <ParMark size={20} tone="dawn" />
          <span class="text-sm font-medium text-par-text-1">Ask Par AI</span>
        </div>
        <span class="key">Ctrl I</span>
      </button>
      <Show when={props.tile.h >= 2}>
        <div class="flex flex-wrap gap-1.5">
          <For each={prompts()}>
            {(p) => (
              <button
                type="button"
                class="rounded-lg border border-white/10 bg-white/[0.04] px-2.5 py-1 text-xs text-par-text-2 hover:bg-white/10 hover:text-par-text-1"
                onClick={() => props.onOpenAi(p)}
                dir="auto"
              >
                {p}
              </button>
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}

export function ContinueWidget(props: CommonWidgetProps) {
  const count = () => Number(props.tile.config.count ?? 5);
  const webTabs = createMemo(() =>
    props.tabs
      .filter((t) => t.kind === "web")
      .sort((a, b) => b.lastActiveMs - a.lastActiveMs)
      .slice(0, count())
  );
  return (
    <div class="flex h-full flex-col gap-2 overflow-hidden">
      <div class="widget-head-title text-xs font-medium text-par-text-2">Continue</div>
      <div class="par-scroll flex-1 space-y-1 overflow-y-auto">
        <Show
          when={webTabs().length > 0}
          fallback={<div class="flex h-full items-center justify-center text-xs text-par-text-3">No web tabs open yet</div>}
        >
          <For each={webTabs()}>
            {(t) => (
              <button
                type="button"
                class="flex w-full items-center gap-2 rounded-lg bg-white/[0.03] px-2 py-1.5 text-left text-xs hover:bg-white/10"
                onClick={() => props.onSwitchTab(t.id)}
              >
                <span class="truncate flex-1 text-par-text-1" dir="auto">{t.title || t.url}</span>
                <Show when={t.sleeping}>
                  <span class="text-xs text-par-text-3">Sleeping</span>
                </Show>
              </button>
            )}
          </For>
        </Show>
      </div>
    </div>
  );
}

export function DownloadsWidget(props: CommonWidgetProps) {
  const [items, setItems] = createSignal<DownloadItem[]>([]);

  onMount(() => {
    void listDownloads().then(setItems);
    let unlisten: (() => void) | undefined;
    void listenDownloadsUpdated(setItems).then((fn) => {
      unlisten = fn;
    });
    onCleanup(() => unlisten?.());
  });

  const maxItems = () => Math.max(2, Math.min(8, Number(props.tile.config.count ?? 4)));

  return (
    <div class="flex h-full flex-col gap-2 overflow-hidden">
      <div class="widget-head-title flex items-center justify-between text-xs font-medium text-par-text-2">
        <span class="flex items-center gap-1.5"><Download size={13} /> Downloads</span>
        <button type="button" class="text-xs text-[var(--par-accent)] hover:underline" onClick={props.onOpenDownloads}>
          See all
        </button>
      </div>
      <div class="par-scroll flex-1 space-y-1.5 overflow-y-auto pr-0.5">
        <Show
          when={items().length > 0}
          fallback={
            <div class="flex h-full items-center justify-center text-xs text-par-text-3">
              Nothing downloaded yet
            </div>
          }
        >
          <For each={items().slice(0, maxItems())}>
            {(item) => (
              <div class="rounded-lg bg-white/[0.04] px-2 py-1.5 text-xs">
                <div class="flex items-center justify-between gap-1.5">
                  <button
                    type="button"
                    class="min-w-0 flex-1 truncate text-left text-par-text-1 hover:underline"
                    onClick={() => {
                      if (item.isDangerousExt) props.onOpenDownloads();
                      else void openDownloadFile(item.id, false);
                    }}
                    dir="auto"
                  >
                    {item.fileName}
                  </button>
                  <div class="flex items-center gap-0.5 shrink-0">
                    <Show when={item.state === "active"}>
                      <button type="button" class="p-0.5 text-par-text-3 hover:text-par-text-1" onClick={() => void pauseDownload(item.id)} title="Pause">
                        <Pause size={11} />
                      </button>
                    </Show>
                    <Show when={item.state === "paused"}>
                      <button type="button" class="p-0.5 text-par-text-3 hover:text-par-text-1" onClick={() => void resumeDownload(item.id)} title="Resume">
                        <Play size={11} />
                      </button>
                    </Show>
                    <Show when={item.state === "active" || item.state === "paused"}>
                      <button type="button" class="p-0.5 text-par-text-3 hover:text-rose-300" onClick={() => void cancelDownload(item.id)} title="Cancel">
                        <X size={11} />
                      </button>
                    </Show>
                    <Show when={item.state === "completed"}>
                      <button type="button" class="p-0.5 text-par-text-3 hover:text-par-text-1" onClick={() => void revealDownloadFile(item.id)} title="Show in folder">
                        <FolderOpen size={11} />
                      </button>
                    </Show>
                  </div>
                </div>
                <div class="mt-0.5 flex items-center justify-between text-xs text-par-text-3">
                  <span class="capitalize">{item.state}</span>
                  <span>
                    {item.totalBytes
                      ? `${Math.round((item.receivedBytes / Math.max(1, item.totalBytes)) * 100)}%`
                      : `${Math.round(item.receivedBytes / 1024)} KB`}
                  </span>
                </div>
              </div>
            )}
          </For>
        </Show>
      </div>
    </div>
  );
}
