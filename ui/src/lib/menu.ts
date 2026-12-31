import type { ThemeMode } from "./color";

export type MenuIconName =
  | "reload"
  | "copy"
  | "cut"
  | "paste"
  | "undo"
  | "select-all"
  | "pin"
  | "unpin"
  | "sleep"
  | "link"
  | "ai"
  | "close"
  | "close-others"
  | "reopen"
  | "plus"
  | "panel"
  | "settings"
  | "folder"
  | "download"
  | "search"
  | "external"
  | "edit"
  | "trash"
  | "reset"
  | "back"
  | "forward"
  | "stop"
  | "print"
  | "image"
  | "eye-off"
  | "sliders"
  | "code";

export type MenuEntry =
  | {
      kind: "item";
      id: string;
      label: string;
      description?: string;
      shortcut?: string;
      icon?: MenuIconName;
      selected?: boolean;
      disabled?: boolean;
      disabledReason?: string;
      danger?: boolean;
    }
  | { kind: "divider" }
  | { kind: "heading"; label: string };

export interface PopoverMenuPayload {
  id: string;
  seq?: number;
  seqEpoch?: string;
  kind?: "menu" | "downloads" | "address-suggest";
  role: "menu" | "listbox";
  items: MenuEntry[];
  suggestRows?: import("./addressSuggest").SuggestRow[];
  suggestSelectedIndex?: number;
  searchable?: boolean;
  searchPlaceholder?: string;
  theme: ThemeMode;
  accent: string;
  glassStrength: number;
  reduceTransparency: boolean;
  cornerRadius: string;
  motion: string;
  width: number;
  height?: number;
  maxHeight?: number;
  anchorX: number;
  anchorY: number;
  openGen?: number;
  glass?: { src: string; w: number; h: number; x: number; y: number };
}

export interface WebContextMenuEvent {
  tabId: string;
  x: number;
  y: number;
  kind: "page" | "image" | "selection" | "audio" | "video" | string;
  hasLink: boolean;
  linkUri: string;
  linkText: string;
  hasSource: boolean;
  sourceUri: string;
  hasSelection: boolean;
  selectionText: string;
  isEditable: boolean;
  pageUri: string;
  canGoBack?: boolean;
  canGoForward?: boolean;
}

export function estimateMenuWidth(items: MenuEntry[], minWidth = 236, maxWidth = 320): number {
  let needed = minWidth;
  for (const item of items) {
    if (item.kind !== "item") continue;
    const iconW = item.icon ? 26 : 0;
    const labelW = Math.ceil(item.label.length * 7.4);
    const shortcutW = item.shortcut ? Math.ceil(item.shortcut.length * 6.8) + 22 : 0;
    const checkW = item.selected ? 22 : 0;
    const rowW = 36 + iconW + labelW + shortcutW + checkW;
    if (rowW > needed) needed = rowW;
  }
  return Math.max(minWidth, Math.min(maxWidth, needed));
}

export function estimateMenuHeight(items: MenuEntry[], searchable: boolean, maxHeight?: number): number {
  let h = 20; // 16px padding + 2px border + 2px breathing room
  if (searchable) h += 40;
  for (const item of items) {
    if (item.kind === "divider") h += 11;
    else if (item.kind === "heading") h += 24;
    else h += item.description || item.disabledReason ? 52 : 38;
  }
  return maxHeight ? Math.min(h, maxHeight + (searchable ? 56 : 18)) : h;
}

export function computePopoverRect(
  anchor: { x: number; y: number; width?: number; height?: number },
  menuWidth: number,
  menuHeight: number,
  align: "left" | "right" = "left"
): { x: number; y: number; width: number; height: number } {
  const margin = 8;
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  const width = Math.max(menuWidth, anchor.width ?? 0);
  const height = Math.min(menuHeight, vh - margin * 2);

  let x = align === "right" ? anchor.x + (anchor.width ?? 0) - width : anchor.x;
  x = Math.max(margin, Math.min(x, vw - width - margin));

  const belowY = anchor.y + (anchor.height ?? 0) + (anchor.height ? 6 : 0);
  const aboveY = anchor.y - height - (anchor.height ? 6 : 0);
  let y = belowY;
  if (belowY + height > vh - margin && aboveY >= margin) {
    y = aboveY;
  } else {
    y = Math.max(margin, Math.min(belowY, vh - height - margin));
  }

  return { x: Math.round(x), y: Math.round(y), width: Math.round(width), height: Math.round(height) };
}
