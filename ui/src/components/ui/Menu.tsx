import { For, Show, createEffect, createMemo, createSignal, onCleanup, onMount } from "solid-js";
import {
  ArrowLeft,
  ArrowRight,
  Check,
  Code,
  Copy,
  Download,
  ExternalLink,
  EyeOff,
  FolderOpen,
  Image,
  Link2,
  Moon,
  PanelLeft,
  Pencil,
  Pin,
  PinOff,
  Plus,
  Printer,
  RotateCcw,
  RotateCw,
  Scissors,
  Search,
  Settings,
  SlidersHorizontal,
  Sparkles,
  Square,
  TextSelect,
  Trash2,
  Undo2,
  X,
  ClipboardPaste
} from "lucide-solid";
import type { MenuEntry, MenuIconName } from "../../lib/menu";

function MenuIcon(props: { name?: MenuIconName }) {
  const s = 14;
  switch (props.name) {
    case "reload": return <RotateCw size={s} />;
    case "copy": return <Copy size={s} />;
    case "cut": return <Scissors size={s} />;
    case "paste": return <ClipboardPaste size={s} />;
    case "undo": return <Undo2 size={s} />;
    case "select-all": return <TextSelect size={s} />;
    case "pin": return <Pin size={s} />;
    case "unpin": return <PinOff size={s} />;
    case "sleep": return <Moon size={s} />;
    case "link": return <Link2 size={s} />;
    case "ai": return <Sparkles size={s} />;
    case "close": return <X size={s} />;
    case "close-others": return <X size={s} />;
    case "reopen": return <RotateCcw size={s} />;
    case "plus": return <Plus size={s} />;
    case "panel": return <PanelLeft size={s} />;
    case "settings": return <Settings size={s} />;
    case "folder": return <FolderOpen size={s} />;
    case "download": return <Download size={s} />;
    case "search": return <Search size={s} />;
    case "external": return <ExternalLink size={s} />;
    case "edit": return <Pencil size={s} />;
    case "trash": return <Trash2 size={s} />;
    case "reset": return <RotateCcw size={s} />;
    case "back": return <ArrowLeft size={s} />;
    case "forward": return <ArrowRight size={s} />;
    case "stop": return <Square size={12} />;
    case "print": return <Printer size={s} />;
    case "image": return <Image size={s} />;
    case "eye-off": return <EyeOff size={s} />;
    case "sliders": return <SlidersHorizontal size={s} />;
    case "code": return <Code size={s} />;
    default: return null;
  }
}

export interface MenuProps {
  items: MenuEntry[];
  role?: "menu" | "listbox";
  searchable?: boolean;
  searchPlaceholder?: string;
  maxHeight?: number;
  width?: number;
  autoFocus?: boolean;
  onSelect: (id: string) => void;
  onClose: (reason: "escape" | "outside") => void;
  onMeasureHeight?: (height: number) => void;
}

export function Menu(props: MenuProps) {
  const [query, setQuery] = createSignal("");
  const [activeIndex, setActiveIndex] = createSignal(-1);
  let rootRef: HTMLDivElement | undefined;
  let searchWrapRef: HTMLDivElement | undefined;
  let searchRef: HTMLInputElement | undefined;
  let listRef: HTMLDivElement | undefined;
  let typeBuffer = "";
  let typeTimer: number | undefined;

  const selectableCount = createMemo(
    () => props.items.filter((i) => i.kind === "item").length
  );
  const showSearch = createMemo(() => props.searchable || selectableCount() > 10);

  const filteredItems = createMemo<MenuEntry[]>(() => {
    const q = query().trim().toLowerCase();
    if (!q) return props.items;
    return props.items.filter((entry) => {
      if (entry.kind !== "item") return false;
      return (
        entry.label.toLowerCase().includes(q) ||
        (entry.description?.toLowerCase().includes(q) ?? false)
      );
    });
  });

  const enabledIndices = createMemo(() => {
    const out: number[] = [];
    filteredItems().forEach((entry, idx) => {
      if (entry.kind === "item" && !entry.disabled) out.push(idx);
    });
    return out;
  });

  createEffect(() => {
    const list = filteredItems();
    const selIdx = list.findIndex((e) => e.kind === "item" && e.selected && !e.disabled);
    if (selIdx >= 0) {
      setActiveIndex(selIdx);
    } else {
      setActiveIndex(enabledIndices()[0] ?? -1);
    }
    queueMicrotask(() => {
      if (listRef && props.onMeasureHeight) {
        const listH = listRef.scrollHeight;
        const searchH = searchWrapRef ? searchWrapRef.offsetHeight + 6 : 0;
        const chromeH = 18; // 8px top + 8px bottom padding + 2px border
        const total = listH + searchH + chromeH;
        const capped = props.maxHeight ? Math.min(total, props.maxHeight + searchH + chromeH) : total;
        props.onMeasureHeight(Math.ceil(capped));
      }
    });
  });

  onMount(() => {
    if (props.autoFocus !== false) {
      queueMicrotask(() => {
        if (showSearch() && searchRef) searchRef.focus();
        else rootRef?.focus();
      });
    }
    onCleanup(() => {
      if (typeTimer) clearTimeout(typeTimer);
    });
  });

  const move = (dir: 1 | -1) => {
    const enabled = enabledIndices();
    if (enabled.length === 0) return;
    const cur = enabled.indexOf(activeIndex());
    const next = cur < 0 ? 0 : (cur + dir + enabled.length) % enabled.length;
    setActiveIndex(enabled[next]);
    scrollActiveIntoView(enabled[next]);
  };

  const scrollActiveIntoView = (idx: number) => {
    const el = rootRef?.querySelector<HTMLElement>(`[data-idx="${idx}"]`);
    el?.scrollIntoView({ block: "nearest" });
  };

  const triggerActive = () => {
    const entry = filteredItems()[activeIndex()];
    if (entry && entry.kind === "item" && !entry.disabled) {
      props.onSelect(entry.id);
    }
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      props.onClose("escape");
      return;
    }
    if (e.key === "ArrowDown") {
      e.preventDefault();
      move(1);
      return;
    }
    if (e.key === "ArrowUp") {
      e.preventDefault();
      move(-1);
      return;
    }
    if (e.key === "Home") {
      e.preventDefault();
      const first = enabledIndices()[0];
      if (first !== undefined) {
        setActiveIndex(first);
        scrollActiveIntoView(first);
      }
      return;
    }
    if (e.key === "End") {
      e.preventDefault();
      const enabled = enabledIndices();
      const last = enabled[enabled.length - 1];
      if (last !== undefined) {
        setActiveIndex(last);
        scrollActiveIntoView(last);
      }
      return;
    }
    if (e.key === "Enter" || (e.key === " " && !showSearch())) {
      e.preventDefault();
      triggerActive();
      return;
    }
    // Type-to-find when search box is not shown
    if (!showSearch() && e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) {
      typeBuffer += e.key.toLowerCase();
      if (typeTimer) clearTimeout(typeTimer);
      typeTimer = window.setTimeout(() => (typeBuffer = ""), 650);
      const list = filteredItems();
      const match = enabledIndices().find((idx) => {
        const entry = list[idx];
        return entry.kind === "item" && entry.label.toLowerCase().startsWith(typeBuffer);
      });
      if (match !== undefined) {
        setActiveIndex(match);
        scrollActiveIntoView(match);
      }
    }
  };

  const itemRole = () => (props.role === "listbox" ? "option" : "menuitem");

  return (
    <div
      ref={rootRef}
      class="par-menu par-glass"
      role={props.role ?? "menu"}
      tabindex={-1}
      style={{ width: props.width ? `${props.width}px` : undefined }}
      onKeyDown={onKeyDown}
    >
      <span class="glass-edge" aria-hidden="true" />
      <Show when={showSearch()}>
        <div ref={searchWrapRef} class="par-menu-search">
          <Search size={13} class="text-par-text-3 shrink-0" />
          <input
            ref={searchRef}
            type="text"
            value={query()}
            placeholder={props.searchPlaceholder ?? "Filter options…"}
            aria-label={props.searchPlaceholder ?? "Filter options"}
            onInput={(e) => setQuery(e.currentTarget.value)}
          />
        </div>
      </Show>

      <div
        ref={listRef}
        class="par-menu-list par-scroll"
        style={{ "max-height": props.maxHeight ? `${props.maxHeight}px` : undefined }}
      >
        <Show
          when={filteredItems().length > 0}
          fallback={<div class="par-menu-empty">No matching options</div>}
        >
          <For each={filteredItems()}>
            {(entry, idx) => {
              if (entry.kind === "divider") {
                return <div class="par-menu-divider" role="separator" />;
              }
              if (entry.kind === "heading") {
                return <div class="par-menu-heading">{entry.label}</div>;
              }
              return (
                <button
                  type="button"
                  class="par-menu-item hov"
                  role={itemRole()}
                  data-idx={idx()}
                  data-active={activeIndex() === idx() ? "true" : undefined}
                  data-selected={entry.selected ? "true" : undefined}
                  data-danger={entry.danger ? "true" : undefined}
                  aria-selected={props.role === "listbox" ? Boolean(entry.selected) : undefined}
                  aria-disabled={entry.disabled ? "true" : undefined}
                  disabled={entry.disabled}
                  onMouseEnter={() => {
                    if (!entry.disabled) setActiveIndex(idx());
                  }}
                  onClick={() => {
                    if (!entry.disabled) props.onSelect(entry.id);
                  }}
                >
                  <Show when={entry.icon}>
                    <span class="par-menu-ico">
                      <MenuIcon name={entry.icon} />
                    </span>
                  </Show>
                  <span class="par-menu-body">
                    <span class="par-menu-label">{entry.label}</span>
                    <Show when={entry.disabled && entry.disabledReason}>
                      <span class="par-menu-sub">{entry.disabledReason}</span>
                    </Show>
                    <Show when={!entry.disabled && entry.description}>
                      <span class="par-menu-sub">{entry.description}</span>
                    </Show>
                  </span>
                  <Show when={entry.shortcut}>
                    <span class="par-menu-shortcut">{entry.shortcut}</span>
                  </Show>
                  <Show when={entry.selected}>
                    <Check size={14} class="par-menu-check" />
                  </Show>
                </button>
              );
            }}
          </For>
        </Show>
      </div>
    </div>
  );
}
