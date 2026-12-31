import { For, Show, createEffect, createSignal, onCleanup, type JSX } from "solid-js";
import { Portal } from "solid-js/web";
import { ChevronDown, FolderOpen, Plus, X } from "lucide-solid";
import { pickFolder } from "../../lib/bridge";
import { APP_COLOR_PRESETS, buildPalette } from "../../lib/color";
import { computePopoverRect, estimateMenuHeight, estimateMenuWidth, type MenuEntry } from "../../lib/menu";
import { Menu } from "./Menu";

export function SettingRow(props: {
  id?: string;
  title: string;
  description?: string;
  modified?: boolean;
  onReset?: () => void;
  stack?: boolean;
  flash?: boolean;
  children: JSX.Element;
}) {
  return (
    <div
      id={props.id}
      class="setting-row"
      data-setting-id={props.id}
      data-setting-modified={props.modified ? "true" : undefined}
      data-stack={props.stack ? "" : undefined}
      data-flash={props.flash ? "" : undefined}
      onContextMenu={(e) => {
        if ((e.target as HTMLElement).closest("input, textarea")) return;
        e.preventDefault();
        e.stopPropagation();
        window.dispatchEvent(
          new CustomEvent("par:setting-row-context", {
            detail: {
              x: e.clientX,
              y: e.clientY,
              id: props.id,
              title: props.title,
              modified: Boolean(props.modified),
              onReset: props.onReset
            }
          })
        );
      }}
    >
      <div class="setting-meta">
        <div class="setting-title">
          <Show when={props.modified}>
            <span class="mod-dot" title="Changed from default" />
          </Show>
          <span>{props.title}</span>
          <Show when={props.modified && props.onReset}>
            <button type="button" class="reset-link" onClick={props.onReset}>
              Reset to default
            </button>
          </Show>
        </div>
        <Show when={props.description}>
          <div class="setting-desc">{props.description}</div>
        </Show>
      </div>
      <div class="flex items-center gap-2">{props.children}</div>
    </div>
  );
}

export function Toggle(props: {
  checked: boolean;
  label: string;
  onChange: (next: boolean) => void;
}) {
  return (
    <button
      type="button"
      role="switch"
      class="par-toggle press"
      aria-checked={props.checked}
      aria-label={props.label}
      onClick={() => props.onChange(!props.checked)}
    >
      <span class="knob" />
    </button>
  );
}

export function Select<T extends string>(props: {
  value: T;
  label: string;
  options: ReadonlyArray<{ value: T; label: string; description?: string; disabled?: boolean; disabledReason?: string }>;
  searchable?: boolean;
  onChange: (next: T) => void;
}) {
  const [open, setOpen] = createSignal(false);
  const [rect, setRect] = createSignal({ x: 0, y: 0, width: 180, height: 180 });
  let triggerRef: HTMLButtonElement | undefined;
  let portalRef: HTMLDivElement | undefined;

  const selectedLabel = () =>
    props.options.find((o) => o.value === props.value)?.label ?? String(props.value);

  const menuItems = (): MenuEntry[] =>
    props.options.map((o) => ({
      kind: "item",
      id: o.value,
      label: o.label,
      description: o.description,
      selected: o.value === props.value,
      disabled: o.disabled,
      disabledReason: o.disabledReason
    }));

  const openMenu = () => {
    if (!triggerRef) return;
    const r = triggerRef.getBoundingClientRect();
    const items = menuItems();
    const searchable = Boolean(props.searchable || items.length > 10);
    const estW = Math.max(r.width, estimateMenuWidth(items, 180, 320));
    const estH = estimateMenuHeight(items, searchable, 320);
    setRect(
      computePopoverRect(
        { x: r.left, y: r.top, width: r.width, height: r.height },
        estW,
        estH,
        "left"
      )
    );
    setOpen(true);
  };

  const closeMenu = (restoreFocus: boolean) => {
    setOpen(false);
    if (restoreFocus) triggerRef?.focus();
  };

  createEffect(() => {
    if (!open()) return;
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node;
      if (triggerRef?.contains(target) || portalRef?.contains(target)) return;
      closeMenu(false);
    };
    const onResize = () => closeMenu(false);
    document.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("resize", onResize);
    window.addEventListener("scroll", onResize, true);
    onCleanup(() => {
      document.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("resize", onResize);
      window.removeEventListener("scroll", onResize, true);
    });
  });

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        class="par-select-btn hov press"
        aria-label={props.label}
        aria-haspopup="listbox"
        aria-expanded={open()}
        onClick={() => (open() ? closeMenu(true) : openMenu())}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown" || e.key === "ArrowUp" || e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            openMenu();
          }
        }}
      >
        <span class="truncate">{selectedLabel()}</span>
        <ChevronDown size={14} class="chev" />
      </button>

      <Show when={open()}>
        <Portal>
          <div
            ref={portalRef}
            class="par-menu-portal"
            style={{
              left: `${rect().x}px`,
              top: `${rect().y}px`,
              width: `${rect().width}px`
            }}
          >
            <Menu
              items={menuItems()}
              role="listbox"
              searchable={props.searchable}
              width={rect().width}
              maxHeight={320}
              onSelect={(val) => {
                props.onChange(val as T);
                closeMenu(true);
              }}
              onClose={() => closeMenu(true)}
            />
          </div>
        </Portal>
      </Show>
    </>
  );
}

export function Segmented<T extends string>(props: {
  value: T;
  label: string;
  options: ReadonlyArray<{ value: T; label: string }>;
  onChange: (next: T) => void;
}) {
  return (
    <div class="par-seg" role="radiogroup" aria-label={props.label}>
      <For each={props.options}>
        {(opt) => (
          <button
            type="button"
            role="radio"
            class="hov press"
            aria-checked={props.value === opt.value}
            onClick={() => props.onChange(opt.value)}
          >
            {opt.label}
          </button>
        )}
      </For>
    </div>
  );
}

export function Slider(props: {
  value: number;
  min: number;
  max: number;
  step?: number;
  unit?: string;
  label: string;
  onChange: (next: number) => void;
}) {
  return (
    <div class="par-slider">
      <input
        type="range"
        min={props.min}
        max={props.max}
        step={props.step ?? 1}
        value={props.value}
        aria-label={props.label}
        onInput={(e) => props.onChange(Number(e.currentTarget.value))}
      />
      <span class="val">
        {props.value}
        {props.unit ?? ""}
      </span>
    </div>
  );
}

function hexToHsv(hex: string): { h: number; s: number; v: number } {
  const clean = hex.replace(/^#/, "");
  const full = clean.length === 3 ? clean.split("").map((c) => c + c).join("") : clean;
  const n = parseInt(full.slice(0, 6), 16);
  const r = Number.isNaN(n) ? 0.65 : ((n >> 16) & 255) / 255;
  const g = Number.isNaN(n) ? 0.83 : ((n >> 8) & 255) / 255;
  const b = Number.isNaN(n) ? 1 : (n & 255) / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const d = max - min;
  let h = 0;
  if (d > 0) {
    if (max === r) h = 60 * (((g - b) / d) % 6);
    else if (max === g) h = 60 * ((b - r) / d + 2);
    else h = 60 * ((r - g) / d + 4);
  }
  if (h < 0) h += 360;
  const s = max === 0 ? 0 : d / max;
  return { h, s, v: max };
}

function hsvToHex(h: number, s: number, v: number): string {
  const c = v * s;
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = v - c;
  let r = 0, g = 0, b = 0;
  if (h < 60) [r, g, b] = [c, x, 0];
  else if (h < 120) [r, g, b] = [x, c, 0];
  else if (h < 180) [r, g, b] = [0, c, x];
  else if (h < 240) [r, g, b] = [0, x, c];
  else if (h < 300) [r, g, b] = [x, 0, c];
  else [r, g, b] = [c, 0, x];
  const toHex = (n: number) => Math.round((n + m) * 255).toString(16).padStart(2, "0");
  return `#${toHex(r)}${toHex(g)}${toHex(b)}`;
}

export function ColorField(props: {
  value: string;
  theme: "dark" | "light";
  onPreview?: (hex: string) => void;
  onChange: (hex: string) => void;
}) {
  const [pickerOpen, setPickerOpen] = createSignal(false);
  const [popPos, setPopPos] = createSignal({ x: 0, y: 0 });
  const [hsv, setHsv] = createSignal(hexToHsv(props.value));
  const [hexDraft, setHexDraft] = createSignal(props.value);
  let customBtnRef: HTMLButtonElement | undefined;
  let popRef: HTMLDivElement | undefined;
  let svRef: HTMLDivElement | undefined;

  const isCustom = () =>
    !APP_COLOR_PRESETS.some((p) => p.hex.toLowerCase() === props.value.toLowerCase());

  const openCustomPicker = () => {
    if (!customBtnRef) return;
    const r = customBtnRef.getBoundingClientRect();
    const pos = computePopoverRect({ x: r.left, y: r.top, width: r.width, height: r.height }, 248, 250, "right");
    setPopPos({ x: pos.x, y: pos.y });
    setHsv(hexToHsv(props.value));
    setHexDraft(props.value);
    setPickerOpen(true);
  };

  const applyHsv = (next: { h: number; s: number; v: number }, commit: boolean) => {
    setHsv(next);
    const hex = hsvToHex(next.h, next.s, next.v);
    setHexDraft(hex);
    props.onPreview?.(hex);
    if (commit) props.onChange(hex);
  };

  const updateSvFromEvent = (e: PointerEvent, commit: boolean) => {
    if (!svRef) return;
    const r = svRef.getBoundingClientRect();
    const s = Math.max(0, Math.min(1, (e.clientX - r.left) / r.width));
    const v = Math.max(0, Math.min(1, 1 - (e.clientY - r.top) / r.height));
    applyHsv({ ...hsv(), s, v }, commit);
  };

  createEffect(() => {
    if (!pickerOpen()) return;
    const onDown = (e: PointerEvent) => {
      const t = e.target as Node;
      if (customBtnRef?.contains(t) || popRef?.contains(t)) return;
      setPickerOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setPickerOpen(false);
        customBtnRef?.focus();
      }
    };
    document.addEventListener("pointerdown", onDown, true);
    window.addEventListener("keydown", onKey);
    onCleanup(() => {
      document.removeEventListener("pointerdown", onDown, true);
      window.removeEventListener("keydown", onKey);
    });
  });

  const renderThumb = (hex: string) => {
    const pal = buildPalette(hex, props.theme);
    return (
      <span
        class="color-thumb"
        style={{
          background: `radial-gradient(80% 80% at 10% 0%, ${pal["--par-app-glow-1"]}, transparent 70%), ${pal["--par-ink-1"]}`,
          "--t-ice": pal["--par-ice"]
        }}
      >
        <span class="color-thumb-rail">
          <span
            class="color-thumb-tab"
            data-lit=""
            style={{ background: pal["--par-glass-3"] }}
          />
          <span class="color-thumb-tab" style={{ background: pal["--par-glass-2"] }} />
          <span class="color-thumb-tab" style={{ background: pal["--par-glass-1"] }} />
        </span>
        <span
          class="color-thumb-stage"
          style={{ background: pal["--par-sky"] }}
        />
      </span>
    );
  };

  return (
    <>
      <div class="color-grid" role="radiogroup" aria-label="App color">
        <For each={APP_COLOR_PRESETS}>
          {(p) => (
            <button
              type="button"
              class="color-tile hov press"
              role="radio"
              aria-label={p.name}
              aria-checked={props.value.toLowerCase() === p.hex.toLowerCase()}
              onClick={() => props.onChange(p.hex)}
            >
              {renderThumb(p.hex)}
              <span>{p.name}</span>
            </button>
          )}
        </For>
        <button
          ref={customBtnRef}
          type="button"
          class="color-tile hov press"
          role="radio"
          aria-label="Custom app color"
          aria-checked={isCustom()}
          aria-expanded={pickerOpen()}
          onClick={() => (pickerOpen() ? setPickerOpen(false) : openCustomPicker())}
        >
          {renderThumb(props.value)}
          <span>Custom</span>
        </button>
      </div>

      <Show when={pickerOpen()}>
        <Portal>
          <div
            ref={popRef}
            class="par-color-pop par-glass-live"
            role="dialog"
            aria-label="Custom app color"
            style={{ left: `${popPos().x}px`, top: `${popPos().y}px` }}
          >
            <div
              ref={svRef}
              class="par-color-sv"
              style={{ background: `hsl(${hsv().h}, 100%, 50%)` }}
              onPointerDown={(e) => {
                e.currentTarget.setPointerCapture(e.pointerId);
                updateSvFromEvent(e, false);
              }}
              onPointerMove={(e) => {
                if (e.buttons === 1) updateSvFromEvent(e, false);
              }}
              onPointerUp={(e) => updateSvFromEvent(e, true)}
            >
              <div class="par-color-sv-white" />
              <div class="par-color-sv-black" />
              <div
                class="par-color-sv-thumb"
                style={{ left: `${hsv().s * 100}%`, top: `${(1 - hsv().v) * 100}%` }}
              />
            </div>

            <input
              type="range"
              min="0"
              max="360"
              value={Math.round(hsv().h)}
              aria-label="Color hue"
              class="par-color-hue"
              onInput={(e) => applyHsv({ ...hsv(), h: Number(e.currentTarget.value) }, false)}
              onChange={(e) => applyHsv({ ...hsv(), h: Number(e.currentTarget.value) }, true)}
            />

            <div class="flex items-center gap-2">
              <span
                class="h-7 w-7 shrink-0 rounded-md border border-white/20"
                style={{ background: hexDraft() }}
              />
              <input
                type="text"
                class="par-input flex-1 font-mono text-[12px]"
                value={hexDraft()}
                aria-label="Hex color code"
                onInput={(e) => {
                  const v = e.currentTarget.value;
                  setHexDraft(v);
                  if (/^#[0-9a-fA-F]{6}$/.test(v)) {
                    setHsv(hexToHsv(v));
                    props.onPreview?.(v);
                  }
                }}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && /^#[0-9a-fA-F]{6}$/.test(hexDraft())) {
                    props.onChange(hexDraft());
                    setPickerOpen(false);
                    customBtnRef?.focus();
                  }
                }}
              />
              <button
                type="button"
                class="btn-quiet glass rim hov press px-2.5 text-[12px]"
                onClick={() => {
                  if (/^#[0-9a-fA-F]{6}$/.test(hexDraft())) props.onChange(hexDraft());
                  setPickerOpen(false);
                  customBtnRef?.focus();
                }}
              >
                Done
              </button>
            </div>
          </div>
        </Portal>
      </Show>
    </>
  );
}

const RESERVED_CHORDS = new Set(["Alt+F4", "Meta+L", "Meta+D", "Meta+E"]);

export function KeyRecorder(props: {
  value: string;
  label: string;
  onChange: (chord: string) => void;
}) {
  const [recording, setRecording] = createSignal(false);

  const onKeyDown = (e: KeyboardEvent) => {
    if (!recording()) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") {
      setRecording(false);
      return;
    }
    if (["Control", "Shift", "Alt", "Meta"].includes(e.key)) return;
    const parts: string[] = [];
    if (e.ctrlKey) parts.push("Ctrl");
    if (e.altKey) parts.push("Alt");
    if (e.shiftKey) parts.push("Shift");
    if (e.metaKey) parts.push("Meta");
    const keyName = e.key.length === 1 ? e.key.toUpperCase() : e.key;
    parts.push(keyName);
    const chord = parts.join("+");
    if (RESERVED_CHORDS.has(chord)) {
      setRecording(false);
      return;
    }
    props.onChange(chord);
    setRecording(false);
  };

  return (
    <button
      type="button"
      class="key-cap press"
      data-recording={recording() ? "" : undefined}
      aria-label={`Change shortcut for ${props.label}`}
      onClick={() => setRecording(true)}
      onBlur={() => setRecording(false)}
      onKeyDown={onKeyDown}
    >
      {recording() ? "Press keys…" : props.value || "Unset"}
    </button>
  );
}

export function FolderField(props: {
  value: string;
  label: string;
  onChange: (path: string) => void;
}) {
  const browse = async () => {
    const dir = await pickFolder(props.label);
    if (dir) props.onChange(dir);
  };
  return (
    <div class="flex items-center gap-2">
      <input
        type="text"
        class="par-input w-56 truncate"
        value={props.value}
        readonly
        aria-label={props.label}
        title={props.value}
      />
      <button type="button" class="btn-quiet glass rim hov press" onClick={() => void browse()}>
        <FolderOpen size={14} />
        <span>Choose</span>
      </button>
    </div>
  );
}

export function ListEditor(props: {
  items: string[];
  placeholder: string;
  addLabel?: string;
  onChange: (next: string[]) => void;
}) {
  const [draft, setDraft] = createSignal("");
  const add = () => {
    const clean = draft().trim();
    if (!clean || props.items.includes(clean)) return;
    props.onChange([...props.items, clean]);
    setDraft("");
  };
  return (
    <div class="grid w-full gap-2">
      <div class="flex gap-2">
        <input
          type="text"
          class="par-input flex-1"
          value={draft()}
          placeholder={props.placeholder}
          onInput={(e) => setDraft(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              add();
            }
          }}
        />
        <button type="button" class="btn-quiet glass rim hov press" onClick={add}>
          <Plus size={14} />
          <span>{props.addLabel ?? "Add"}</span>
        </button>
      </div>
      <Show when={props.items.length > 0}>
        <div class="flex flex-wrap gap-1.5">
          <For each={props.items}>
            {(item) => (
              <span class="chip extra rim inline-flex items-center gap-1.5 px-2.5 py-1 text-[12px]">
                <span>{item}</span>
                <button
                  type="button"
                  aria-label={`Remove ${item}`}
                  onClick={() => props.onChange(props.items.filter((x) => x !== item))}
                >
                  <X size={12} />
                </button>
              </span>
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}

export function ConfirmDialog(props: {
  open: boolean;
  title: string;
  description: string;
  confirmLabel?: string;
  requireText?: string;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const [typed, setTyped] = createSignal("");
  const canConfirm = () => !props.requireText || typed().trim() === props.requireText;

  return (
    <Show when={props.open}>
      <div class="par-modal-backdrop" role="dialog" aria-modal="true" aria-label={props.title}>
        <div class="par-modal par-glass-live rim">
          <h3 class="font-display text-[18px] font-semibold">{props.title}</h3>
          <p class="text-[13px] text-par-text-2">{props.description}</p>
          <Show when={props.requireText}>
            <input
              type="text"
              class="par-input w-full"
              placeholder={`Type ${props.requireText} to confirm`}
              value={typed()}
              onInput={(e) => setTyped(e.currentTarget.value)}
            />
          </Show>
          <div class="flex justify-end gap-2">
            <button
              type="button"
              class="btn-quiet glass rim hov press"
              onClick={() => {
                setTyped("");
                props.onCancel();
              }}
            >
              Cancel
            </button>
            <button
              type="button"
              class="btn-primary press"
              disabled={!canConfirm()}
              style={{ opacity: canConfirm() ? 1 : 0.4 }}
              onClick={() => {
                setTyped("");
                props.onConfirm();
              }}
            >
              {props.confirmLabel ?? "Confirm"}
            </button>
          </div>
        </div>
      </div>
    </Show>
  );
}

export function Toast(props: { message: string | null; onDismiss: () => void }) {
  return (
    <Show when={props.message}>
      {(msg) => (
        <div class="par-toast rim" role="status">
          <span>{msg()}</span>
          <button type="button" class="icon-btn sm hov press" onClick={props.onDismiss} aria-label="Dismiss">
            <X size={13} />
          </button>
        </div>
      )}
    </Show>
  );
}
