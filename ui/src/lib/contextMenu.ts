import type { ParSettings, TabGroup, TabInfo, Workspace } from "../../../protocol";
import type { ThemeMode } from "./color";
import { GROUP_COLORS } from "./workspaceIcons";
import { computePopoverRect, estimateMenuHeight, estimateMenuWidth, type MenuEntry, type PopoverMenuPayload, type WebContextMenuEvent } from "./menu";

export function stripMarkdown(md: string): string {
  return md
    .replace(/```[\s\S]*?```/g, (block) => block.replace(/^```[^\n]*\n?|\n?```$/g, ""))
    .replace(/`([^`]+)`/g, "$1")
    .replace(/!\[([^\]]*)\]\([^)]+\)/g, "$1")
    .replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
    .replace(/^\s{0,3}#{1,6}\s+/gm, "")
    .replace(/^\s*>\s?/gm, "")
    .replace(/(\*\*|__)(.*?)\1/g, "$2")
    .replace(/(\*|_)(.*?)\1/g, "$2")
    .replace(/~~(.*?)~~/g, "$1")
    .trim();
}

export function buildTabContextMenu(
  tab: TabInfo,
  allTabs: TabInfo[],
  groups: TabGroup[] = [],
  workspaces: Workspace[] = []
): MenuEntry[] {
  const otherWorkspaces = workspaces.filter((w) => w.id !== tab.workspaceId);

  if (tab.pinned) {
    const items: MenuEntry[] = [];
    if (tab.pinnedUrl && tab.pinnedUrl !== tab.url) {
      items.push({ kind: "item", id: "tab:go-pinned", label: "Go back to pinned page", icon: "back" });
    }
    if (tab.kind === "web" && tab.url) {
      items.push({ kind: "item", id: "tab:use-current-pin", label: "Use current page as pin", icon: "pin" });
    }
    items.push({ kind: "item", id: "tab:rename", label: "Rename", icon: "edit" });
    if (tab.kind === "web") {
      items.push({ kind: "item", id: "tab:reload", label: "Reload", icon: "reload", shortcut: "Ctrl+R" });
    }
    items.push({ kind: "item", id: "tab:pin", label: "Unpin", icon: "unpin" });
    if (otherWorkspaces.length > 0) {
      items.push({ kind: "divider" });
      items.push({ kind: "heading", label: "Move to workspace" });
      for (const ws of otherWorkspaces) {
        items.push({ kind: "item", id: `tab:move-ws:${ws.id}`, label: ws.name, icon: "external" });
      }
    }
    return items;
  }

  const wsTabs = allTabs.filter((t) => t.workspaceId === tab.workspaceId);
  const idx = wsTabs.findIndex((t) => t.id === tab.id);
  const hasOthers = wsTabs.some((t) => t.id !== tab.id && !t.pinned);
  const hasBelow = idx >= 0 && wsTabs.slice(idx + 1).some((t) => !t.pinned);
  const wsGroups = groups.filter((g) => g.workspaceId === tab.workspaceId);
  const items: MenuEntry[] = [];

  if (tab.kind === "web") {
    items.push({ kind: "item", id: "tab:reload", label: "Reload", icon: "reload", shortcut: "Ctrl+R" });
    items.push({ kind: "item", id: "tab:duplicate", label: "Duplicate", icon: "copy" });
  }
  items.push({
    kind: "item",
    id: "tab:pin",
    label: "Pin tab",
    icon: "pin"
  });
  if (tab.kind === "web" && !tab.active && !tab.sleeping) {
    items.push({ kind: "item", id: "tab:sleep", label: "Put to sleep", icon: "sleep" });
  }
  if (tab.url) {
    items.push({ kind: "item", id: "tab:copy-link", label: "Copy link", icon: "link" });
  }
  if (tab.kind === "web") {
    items.push({ kind: "item", id: "tab:ask-ai", label: "Ask Par AI about this tab", icon: "ai" });
  }

  // Group actions
  items.push({ kind: "divider" });
  items.push({ kind: "item", id: "tab:new-group", label: "Add to new group", icon: "plus" });
  for (const g of wsGroups) {
    if (g.id !== tab.groupId) {
      items.push({ kind: "item", id: `tab:add-group:${g.id}`, label: `Add to "${g.name}"`, icon: "folder" });
    }
  }
  if (tab.groupId) {
    items.push({ kind: "item", id: "tab:remove-group", label: "Remove from group", icon: "close" });
  }

  if (otherWorkspaces.length > 0) {
    items.push({ kind: "divider" });
    items.push({ kind: "heading", label: "Move to workspace" });
    for (const ws of otherWorkspaces) {
      items.push({ kind: "item", id: `tab:move-ws:${ws.id}`, label: ws.name, icon: "external" });
    }
  }

  items.push({ kind: "divider" });
  items.push({ kind: "item", id: "tab:close", label: "Close", icon: "close", shortcut: "Ctrl+W", danger: true });
  if (hasOthers) {
    items.push({ kind: "item", id: "tab:close-others", label: "Close others", icon: "close-others" });
  }
  if (hasBelow) {
    items.push({ kind: "item", id: "tab:close-below", label: "Close tabs below", icon: "close-others" });
  }
  items.push({ kind: "item", id: "tab:reopen", label: "Reopen closed tab", icon: "reopen", shortcut: "Ctrl+Shift+T" });
  return items;
}

export function buildGroupContextMenu(group: TabGroup, workspaces: Workspace[]): MenuEntry[] {
  const otherWorkspaces = workspaces.filter((w) => w.id !== group.workspaceId);
  const items: MenuEntry[] = [
    { kind: "item", id: `grp:rename:${group.id}`, label: "Rename group", icon: "edit" },
    { kind: "item", id: `grp:new-tab:${group.id}`, label: "New tab in group", icon: "plus" },
    { kind: "item", id: `grp:sleep:${group.id}`, label: "Put group to sleep", icon: "sleep" },
    { kind: "divider" },
    { kind: "heading", label: "Group color" },
    ...GROUP_COLORS.map((c) => ({
      kind: "item" as const,
      id: `grp:color:${group.id}:${c.id}`,
      label: c.label,
      selected: group.color === c.id
    }))
  ];
  if (otherWorkspaces.length > 0) {
    items.push({ kind: "divider" });
    items.push({ kind: "heading", label: "Move to workspace" });
    for (const ws of otherWorkspaces) {
      items.push({ kind: "item", id: `grp:move-ws:${group.id}:${ws.id}`, label: ws.name, icon: "external" });
    }
  }
  items.push({ kind: "divider" });
  items.push({ kind: "item", id: `grp:ungroup:${group.id}`, label: "Ungroup", icon: "close-others" });
  items.push({ kind: "item", id: `grp:close:${group.id}`, label: "Close group", icon: "trash", danger: true });
  return items;
}

export function buildWorkspaceSwitcherMenu(workspaces: Workspace[], activeId: string): MenuEntry[] {
  const items: MenuEntry[] = [
    { kind: "heading", label: "Workspaces" },
    ...workspaces.map((ws, i) => ({
      kind: "item" as const,
      id: `ws:switch:${ws.id}`,
      label: ws.name,
      shortcut: i < 9 ? `Ctrl+Alt+${i + 1}` : undefined,
      selected: ws.id === activeId
    })),
    { kind: "divider" },
    { kind: "item", id: "ws:new", label: "New workspace…", icon: "plus" },
    { kind: "item", id: "ws:manage", label: "Manage workspaces", icon: "settings" }
  ];
  return items;
}

export function buildWorkspaceDotMenu(ws: Workspace, totalCount: number): MenuEntry[] {
  return [
    { kind: "item", id: `ws:edit:${ws.id}`, label: "Rename, icon & color…", icon: "edit" },
    { kind: "item", id: `ws:duplicate:${ws.id}`, label: "Duplicate layout (no accounts)", icon: "copy" },
    { kind: "item", id: `ws:clear-data:${ws.id}`, label: "Clear website data", icon: "trash" },
    { kind: "divider" },
    {
      kind: "item",
      id: `ws:delete:${ws.id}`,
      label: `Delete ${ws.name}`,
      icon: "trash",
      danger: true,
      disabled: totalCount <= 1,
      disabledReason: totalCount <= 1 ? "Last workspace" : undefined
    }
  ];
}

export function buildEmptyRailMenu(compact: boolean, railSide: "left" | "right"): MenuEntry[] {
  return [
    { kind: "item", id: "rail:new-tab", label: "New tab", icon: "plus", shortcut: "Ctrl+T" },
    { kind: "item", id: "rail:reopen", label: "Reopen closed tab", icon: "reopen", shortcut: "Ctrl+Shift+T" },
    { kind: "divider" },
    { kind: "item", id: "rail:toggle-compact", label: compact ? "Show tab names" : "Compact tabs", icon: "panel", shortcut: "Ctrl+B" },
    { kind: "item", id: "rail:flip-side", label: railSide === "left" ? "Move rail to right" : "Move rail to left", icon: "panel" },
    { kind: "divider" },
    { kind: "item", id: "rail:layout-settings", label: "Layout settings", icon: "settings" }
  ];
}

export function buildReloadMenu(): MenuEntry[] {
  return [
    { kind: "item", id: "nav:reload", label: "Reload", icon: "reload", shortcut: "Ctrl+R" },
    { kind: "item", id: "nav:reload-no-cache", label: "Reload without cache", icon: "reload", shortcut: "Ctrl+Shift+R" },
    { kind: "item", id: "nav:stop", label: "Stop loading", icon: "stop" }
  ];
}

export function buildAddressBarMenu(hasSelection: boolean, activeUrl: string): MenuEntry[] {
  const items: MenuEntry[] = [
    { kind: "item", id: "addr:cut", label: "Cut", icon: "cut", shortcut: "Ctrl+X", disabled: !hasSelection },
    { kind: "item", id: "addr:copy", label: "Copy", icon: "copy", shortcut: "Ctrl+C", disabled: !hasSelection },
    { kind: "item", id: "addr:paste", label: "Paste", icon: "paste", shortcut: "Ctrl+V" },
    { kind: "item", id: "addr:paste-go", label: "Paste and go", icon: "external" },
    { kind: "divider" },
    { kind: "item", id: "addr:select-all", label: "Select all", icon: "select-all", shortcut: "Ctrl+A" }
  ];
  if (activeUrl && !activeUrl.startsWith("par://")) {
    items.push({ kind: "item", id: "addr:copy-page-link", label: "Copy page link", icon: "link" });
  }
  return items;
}

export function buildToolbarButtonMenu(buttonId: string, label: string): MenuEntry[] {
  return [
    { kind: "item", id: `tb:hide:${buttonId}`, label: `Hide ${label}`, icon: "eye-off" },
    { kind: "item", id: "tb:customize", label: "Customize toolbar", icon: "sliders" }
  ];
}

export function buildDownloadsButtonMenu(hasFolder: boolean): MenuEntry[] {
  return [
    { kind: "item", id: "dl:open-folder", label: "Open downloads folder", icon: "folder", disabled: !hasFolder, disabledReason: hasFolder ? undefined : "No folder set" },
    { kind: "item", id: "dl:see-all", label: "See all downloads", icon: "download", shortcut: "Ctrl+J" },
    { kind: "divider" },
    { kind: "item", id: "dl:settings", label: "Download settings", icon: "settings" }
  ];
}

export function buildTextFieldMenu(hasSelection: boolean, editable: boolean): MenuEntry[] {
  if (!editable) {
    return [
      { kind: "item", id: "text:copy", label: "Copy", icon: "copy", shortcut: "Ctrl+C", disabled: !hasSelection },
      { kind: "item", id: "text:search", label: "Search the web", icon: "search", disabled: !hasSelection },
      { kind: "item", id: "text:ask-ai", label: "Ask Par AI", icon: "ai", disabled: !hasSelection }
    ];
  }
  return [
    { kind: "item", id: "text:undo", label: "Undo", icon: "undo", shortcut: "Ctrl+Z" },
    { kind: "divider" },
    { kind: "item", id: "text:cut", label: "Cut", icon: "cut", shortcut: "Ctrl+X", disabled: !hasSelection },
    { kind: "item", id: "text:copy", label: "Copy", icon: "copy", shortcut: "Ctrl+C", disabled: !hasSelection },
    { kind: "item", id: "text:paste", label: "Paste", icon: "paste", shortcut: "Ctrl+V" },
    { kind: "divider" },
    { kind: "item", id: "text:select-all", label: "Select all", icon: "select-all", shortcut: "Ctrl+A" }
  ];
}

export function buildWebContextMenu(
  ev: WebContextMenuEvent,
  workspaces: Workspace[] = [],
  activeWorkspaceId = "personal",
  showDeveloperTools = true
): MenuEntry[] {
  const items: MenuEntry[] = [];

  if (ev.hasLink && ev.linkUri) {
    items.push({ kind: "item", id: "web:open-link-tab", label: "Open link in new tab", icon: "external" });
    for (const ws of workspaces) {
      if (ws.id !== activeWorkspaceId) {
        items.push({
          kind: "item",
          id: `web:open-link-ws:${ws.id}`,
          label: `Open link in ${ws.name}`,
          icon: "external"
        });
      }
    }
    items.push({ kind: "item", id: "web:copy-link", label: "Copy link address", icon: "link" });
    items.push({ kind: "divider" });
  }

  if (ev.kind === "image" && ev.hasSource && ev.sourceUri) {
    items.push({ kind: "item", id: "web:open-image-tab", label: "Open image in new tab", icon: "image" });
    items.push({ kind: "item", id: "web:copy-image-url", label: "Copy image address", icon: "copy" });
    items.push({ kind: "divider" });
  }

  if (ev.hasSelection && ev.selectionText.trim()) {
    const preview = ev.selectionText.trim().slice(0, 28);
    items.push({ kind: "item", id: "web:copy-selection", label: "Copy", icon: "copy", shortcut: "Ctrl+C" });
    items.push({ kind: "item", id: "web:search-selection", label: `Search "${preview}${ev.selectionText.trim().length > 28 ? "…" : ""}"`, icon: "search" });
    items.push({ kind: "item", id: "web:ask-ai-selection", label: "Ask Par AI", icon: "ai" });
    items.push({ kind: "divider" });
  }

  if (ev.isEditable) {
    items.push({ kind: "item", id: "web:undo", label: "Undo", icon: "undo", shortcut: "Ctrl+Z" });
    items.push({ kind: "item", id: "web:cut", label: "Cut", icon: "cut", shortcut: "Ctrl+X" });
    items.push({ kind: "item", id: "web:copy", label: "Copy", icon: "copy", shortcut: "Ctrl+C" });
    items.push({ kind: "item", id: "web:paste", label: "Paste", icon: "paste", shortcut: "Ctrl+V" });
    items.push({ kind: "item", id: "web:select-all", label: "Select all", icon: "select-all", shortcut: "Ctrl+A" });
    items.push({ kind: "divider" });
  }

  items.push({ kind: "item", id: "web:back", label: "Back", icon: "back", shortcut: "Alt+Left", disabled: ev.canGoBack === false });
  items.push({ kind: "item", id: "web:forward", label: "Forward", icon: "forward", shortcut: "Alt+Right", disabled: ev.canGoForward === false });
  items.push({ kind: "item", id: "web:reload", label: "Reload", icon: "reload", shortcut: "Ctrl+R" });
  items.push({ kind: "divider" });
  items.push({ kind: "item", id: "web:copy-page-url", label: "Copy page link", icon: "link" });
  items.push({ kind: "item", id: "web:print", label: "Print…", icon: "print", shortcut: "Ctrl+P" });
  if (showDeveloperTools) {
    items.push({ kind: "divider" });
    items.push({ kind: "item", id: "web:quick-console", label: "Quick console", icon: "sliders", shortcut: "Ctrl+Shift+J" });
    items.push({ kind: "item", id: "web:view-source", label: "View page source", icon: "edit", shortcut: "Ctrl+U" });
    items.push({ kind: "item", id: "web:devtools", label: "Open developer tools", icon: "sliders", shortcut: "F12" });
    items.push({ kind: "item", id: "web:task-list", label: "Tab task list", icon: "sliders", shortcut: "Shift+Esc" });
  }
  return items;
}

export function buildPopoverPayload(
  id: string,
  items: MenuEntry[],
  x: number,
  y: number,
  settings: ParSettings,
  theme: ThemeMode,
  width?: number
): { payload: PopoverMenuPayload; rect: { x: number; y: number; width: number; height: number } } {
  const menuW = width ?? estimateMenuWidth(items, 236, 320);
  const availH = Math.max(200, (typeof window !== "undefined" ? window.innerHeight : 860) - 24);
  const estH = estimateMenuHeight(items, false, availH);
  const rect = computePopoverRect({ x, y }, menuW, estH, "left");
  return {
    rect,
    payload: {
      id,
      role: "menu",
      items,
      theme,
      accent: settings.appearance.accent,
      glassStrength: settings.appearance.glassStrength,
      reduceTransparency: settings.appearance.reduceTransparency,
      cornerRadius: settings.appearance.cornerRadius,
      motion: settings.appearance.motion,
      width: rect.width,
      anchorX: rect.x,
      anchorY: rect.y
    }
  };
}
