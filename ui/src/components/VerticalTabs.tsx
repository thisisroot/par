import { For, Show, createEffect, createMemo, createSignal, onCleanup } from "solid-js";
import {
  ChevronDown,
  ChevronRight,
  Code2,
  Download,
  FolderPlus,
  Home,
  Moon,
  Pin,
  Plus,
  Settings,
  Volume2,
  Wrench,
  X
} from "lucide-solid";
import type { TabGroup, TabInfo, Workspace } from "../../../protocol";
import { groupColorHex, WorkspaceIcon } from "../lib/workspaceIcons";
import { DownloadButtonIcon, type DownloadButtonStatus } from "./DownloadsPopover";
import { ParMark } from "./ParMark";
import { SiteTile } from "./SiteTile";

interface VerticalTabsProps {
  tabs: TabInfo[];
  allTabs: TabInfo[];
  workspaces: Workspace[];
  activeWorkspace: Workspace;
  groups: TabGroup[];
  favicons: Record<string, string>;
  theme: "dark" | "light";
  compact: boolean;
  laidCompact: boolean;
  exitMs: number;
  middleClickCloses: boolean;
  closeButtonAlways: boolean;
  activeKind?: string;
  slideDir?: "left" | "right" | null;
  devOverrideTabIds?: Set<string>;
  actingTabId?: string | null;
  downloadStatus?: DownloadButtonStatus;
  downloadsOpen?: boolean;
  onSelect: (id: string) => void;
  onClose: (id: string) => void;
  onSleep: (id: string) => void;
  onNewTab: () => void;
  onOpenDownloads: (rect: DOMRect) => void;
  onOpenSettings: () => void;
  onPeek: (title: string | null) => void;
  onSwitchWorkspace: (id: string) => void;
  onOpenCreateWorkspace: () => void;
  onWorkspaceMenu: (e: MouseEvent) => void;
  onWorkspaceDotContextMenu: (e: MouseEvent, ws: Workspace) => void;
  onReorderWorkspaces: (orderedIds: string[]) => void;
  onTogglePin: (id: string) => void;
  onReorderTabs: (orderedIds: string[]) => void;
  onGroupTabs: (tabIds: string[]) => void;
  onSetTabGroup: (tabId: string, groupId: string | null) => void;
  onToggleGroupFold: (group: TabGroup) => void;
  onTabContextMenu?: (e: MouseEvent, tab: TabInfo) => void;
  onGroupContextMenu?: (e: MouseEvent, group: TabGroup) => void;
  onRailContextMenu?: (e: MouseEvent) => void;
  onDownloadsContextMenu?: (e: MouseEvent) => void;
}

function titleHasUnreadCount(title: string): boolean {
  return /^\(\d+\)\s|\[\d+\]\s/.test(title.trim());
}

function arrayEqual(a: string[], b: string[]): boolean {
  return a.length === b.length && a.every((v, i) => v === b[i]);
}

export function VerticalTabs(props: VerticalTabsProps) {
  const [closing, setClosing] = createSignal<ReadonlySet<string>>(new Set());
  const [selectedIds, setSelectedIds] = createSignal<ReadonlySet<string>>(new Set());
  const [lastClickedId, setLastClickedId] = createSignal<string | null>(null);

  // Drag-and-drop state
  const [dragTabId, setDragTabId] = createSignal<string | null>(null);
  const [dragGroupId, setDragGroupId] = createSignal<string | null>(null);
  const [dragWsId, setDragWsId] = createSignal<string | null>(null);
  const [dropPinZone, setDropPinZone] = createSignal(false);
  const [dropBeforeTabId, setDropBeforeTabId] = createSignal<string | null>(null);
  const [groupHoldTabId, setGroupHoldTabId] = createSignal<string | null>(null);
  const [dropGroupHeaderId, setDropGroupHeaderId] = createSignal<string | null>(null);

  let holdTimer: number | undefined;
  let holdCandidateId: string | null = null;

  const clearDrag = () => {
    setDragTabId(null);
    setDragGroupId(null);
    setDragWsId(null);
    setDropPinZone(false);
    setDropBeforeTabId(null);
    setGroupHoldTabId(null);
    setDropGroupHeaderId(null);
    holdCandidateId = null;
    if (holdTimer) {
      window.clearTimeout(holdTimer);
      holdTimer = undefined;
    }
  };

  createEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        clearDrag();
        if (selectedIds().size > 0) setSelectedIds(new Set<string>());
      }
    };
    window.addEventListener("keydown", onKey);
    onCleanup(() => {
      window.removeEventListener("keydown", onKey);
      if (holdTimer) window.clearTimeout(holdTimer);
    });
  });

  // Clear selection when workspace changes
  createEffect(() => {
    props.activeWorkspace.id;
    setSelectedIds(new Set<string>());
  });

  const tabMap = createMemo(() => {
    const m = new Map<string, TabInfo>();
    for (const t of props.tabs) m.set(t.id, t);
    return m;
  });

  const groupMap = createMemo(() => {
    const m = new Map<string, TabGroup>();
    for (const g of props.groups) {
      if (g.workspaceId === props.activeWorkspace.id) m.set(g.id, g);
    }
    return m;
  });

  const workspaceMap = createMemo(() => {
    const m = new Map<string, Workspace>();
    for (const w of props.workspaces) m.set(w.id, w);
    return m;
  });

  const pinnedTabIds = createMemo(
    () => props.tabs.filter((t) => t.pinned).map((t) => t.id),
    undefined,
    { equals: arrayEqual }
  );

  const unpinnedTabs = createMemo(() => props.tabs.filter((t) => !t.pinned));

  // Stable string keys ("tab:<id>" | "group:<id>") so <For> never destroys untouched tiles
  const flowKeys = createMemo(
    () => {
      const out: string[] = [];
      const seenGroups = new Set<string>();
      const map = groupMap();
      for (const tab of props.tabs) {
        if (tab.pinned) continue;
        if (tab.groupId && map.has(tab.groupId)) {
          if (!seenGroups.has(tab.groupId)) {
            seenGroups.add(tab.groupId);
            out.push(`group:${tab.groupId}`);
          }
        } else {
          out.push(`tab:${tab.id}`);
        }
      }
      return out;
    },
    undefined,
    { equals: arrayEqual }
  );

  const workspaceIds = createMemo(
    () => props.workspaces.map((w) => w.id),
    undefined,
    { equals: arrayEqual }
  );

  const wsPlayingAudio = createMemo(() => {
    const set = new Set<string>();
    for (const t of props.allTabs) {
      if (t.playingAudio) set.add(t.workspaceId);
    }
    return set;
  });

  const faviconFor = (tab: TabInfo | undefined): string | null => {
    if (!tab?.iconKey) return null;
    return props.favicons[`${tab.workspaceId}:${tab.iconKey}`] ?? props.favicons[tab.iconKey] ?? null;
  };

  const renderTabIcon = (getTab: () => TabInfo | undefined, size: "sm" | "md" = "sm") => {
    const iconSize = size === "md" ? 18 : 15;
    return (
      <>
        <Show when={getTab()?.kind === "home"}>
          <Home size={iconSize} class="text-par-ice" />
        </Show>
        <Show when={getTab()?.kind === "settings"}>
          <Settings size={iconSize} class="text-par-ice" />
        </Show>
        <Show when={getTab()?.kind === "downloads"}>
          <Download size={iconSize} class="text-par-ice" />
        </Show>
        <Show when={getTab()?.kind === "source"}>
          <Code2 size={iconSize} class="text-par-ice" />
        </Show>
        <Show when={getTab()?.kind === "web"}>
          <SiteTile url={getTab()?.url ?? ""} faviconUrl={faviconFor(getTab())} size={size} />
        </Show>
      </>
    );
  };

  const close = (id: string) => {
    if (closing().has(id)) return;
    setClosing((s) => new Set(s).add(id));
    props.onPeek(null);
    setTimeout(() => {
      props.onClose(id);
      setClosing((s) => {
        const next = new Set(s);
        next.delete(id);
        return next;
      });
    }, props.exitMs);
  };

  const handleTabClick = (e: MouseEvent, tab: TabInfo) => {
    props.onPeek(null);
    if (!tab.pinned && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      setSelectedIds((prev) => {
        const next = new Set(prev);
        if (next.has(tab.id)) next.delete(tab.id);
        else next.add(tab.id);
        return next;
      });
      setLastClickedId(tab.id);
      return;
    }
    if (!tab.pinned && e.shiftKey && lastClickedId()) {
      e.preventDefault();
      const list = unpinnedTabs();
      const a = list.findIndex((t) => t.id === lastClickedId());
      const b = list.findIndex((t) => t.id === tab.id);
      if (a >= 0 && b >= 0) {
        const [lo, hi] = a < b ? [a, b] : [b, a];
        const next = new Set(selectedIds());
        for (let i = lo; i <= hi; i++) next.add(list[i].id);
        setSelectedIds(next);
        return;
      }
    }
    if (selectedIds().size > 0) setSelectedIds(new Set<string>());
    setLastClickedId(tab.id);
    props.onSelect(tab.id);
  };

  const reorderMove = (dragId: string, targetId: string, targetGroupId: string | null) => {
    const ids = props.tabs.map((t) => t.id);
    const from = ids.indexOf(dragId);
    const to = ids.indexOf(targetId);
    if (from < 0 || to < 0 || from === to) return;
    ids.splice(from, 1);
    const insertAt = ids.indexOf(targetId);
    ids.splice(insertAt < 0 ? ids.length : insertAt, 0, dragId);
    const dragged = props.tabs.find((t) => t.id === dragId);
    if (dragged?.pinned && !props.tabs.find((t) => t.id === targetId)?.pinned) {
      props.onTogglePin(dragId);
    }
    if (dragged && (dragged.groupId ?? null) !== targetGroupId) {
      props.onSetTabGroup(dragId, targetGroupId);
    }
    props.onReorderTabs(ids);
  };

  const renderTabItem = (tabId: string) => {
    const tab = () => tabMap().get(tabId);
    const isSelected = () => selectedIds().has(tabId);
    const isGroupTarget = () => groupHoldTabId() === tabId;
    const isDropBefore = () => dropBeforeTabId() === tabId && groupHoldTabId() !== tabId;

    return (
      <div class="tab-flow-item" data-tab-id={tabId}>
        <div
          class="tab hov"
          draggable={true}
          data-tab-id={tabId}
          data-active={tab()?.active ? "" : undefined}
          data-sleeping={tab()?.sleeping ? "" : undefined}
          data-compact={props.compact ? "" : undefined}
          data-closing={closing().has(tabId) ? "" : undefined}
          data-selected={isSelected() ? "true" : undefined}
          data-group-target={isGroupTarget() ? "true" : undefined}
          data-drop-before={isDropBefore() ? "true" : undefined}
          onDragStart={(e) => {
            setDragTabId(tabId);
            e.dataTransfer?.setData("text/plain", tabId);
            if (e.dataTransfer) e.dataTransfer.effectAllowed = "move";
          }}
          onDragEnd={() => clearDrag()}
          onDragOver={(e) => {
            const dId = dragTabId();
            const dGrp = dragGroupId();
            if ((!dId && !dGrp) || dId === tabId) return;
            e.preventDefault();
            setDropBeforeTabId(tabId);
            if (dId && !props.tabs.find((t) => t.id === dId)?.pinned) {
              if (holdCandidateId !== tabId) {
                holdCandidateId = tabId;
                setGroupHoldTabId(null);
                if (holdTimer) window.clearTimeout(holdTimer);
                holdTimer = window.setTimeout(() => {
                  if (holdCandidateId === tabId && dragTabId()) {
                    setGroupHoldTabId(tabId);
                  }
                }, 400);
              }
            }
          }}
          onDragLeave={() => {
            if (dropBeforeTabId() === tabId) setDropBeforeTabId(null);
            if (holdCandidateId === tabId) {
              holdCandidateId = null;
              if (holdTimer) window.clearTimeout(holdTimer);
              setGroupHoldTabId(null);
            }
          }}
          onDrop={(e) => {
            e.preventDefault();
            const current = tab();
            const dId = dragTabId();
            const dGrp = dragGroupId();
            if (dId && dId !== tabId) {
              if (groupHoldTabId() === tabId) {
                if (current?.groupId) {
                  props.onSetTabGroup(dId, current.groupId);
                } else {
                  props.onGroupTabs([tabId, dId]);
                }
              } else {
                reorderMove(dId, tabId, current?.groupId ?? null);
              }
            } else if (dGrp) {
              const groupTabs = props.tabs.filter((t) => t.groupId === dGrp).map((t) => t.id);
              const rest = props.tabs.filter((t) => t.groupId !== dGrp).map((t) => t.id);
              const idx = rest.indexOf(tabId);
              rest.splice(idx < 0 ? rest.length : idx, 0, ...groupTabs);
              props.onReorderTabs(rest);
            }
            clearDrag();
          }}
          onMouseEnter={() => {
            const current = tab();
            props.onPeek(props.compact && current && !current.active ? current.title : null);
          }}
          onAuxClick={(e) => {
            if (e.button === 1 && props.middleClickCloses) close(tabId);
          }}
          onContextMenu={(e) => {
            e.preventDefault();
            e.stopPropagation();
            const current = tab();
            if (current) props.onTabContextMenu?.(e, current);
          }}
        >
          <button
            type="button"
            class="tab-hit press"
            aria-current={tab()?.active ? "page" : undefined}
            aria-label={tab()?.sleeping ? `${tab()?.title ?? ""}, sleeping` : (tab()?.title ?? "")}
            onClick={(e) => {
              const current = tab();
              if (current) handleTabClick(e, current);
            }}
          >
            <span class="ico">{renderTabIcon(tab, "sm")}</span>
            <span class="title"><span class="lbl inline-block">{tab()?.title ?? ""}</span></span>
            <Show when={tab()?.playingAudio}>
              <span class="tab-audio-dot" title="Playing audio"><Volume2 size={11} /></span>
            </Show>
            <Show when={props.actingTabId === tabId}>
              <span class="shrink-0 animate-pulse mr-7 ml-1.5" title="Par is working on this page"><ParMark size={12} tone="dawn" /></span>
            </Show>
            <Show when={props.devOverrideTabIds?.has(tabId)}>
              <span class="text-amber-300 shrink-0" title="Developer overrides active"><Wrench size={11} /></span>
            </Show>
            <Show when={tab()?.sleeping}>
              <span class="moon"><Moon size={8} stroke-width={2.6} /></span>
            </Show>
          </button>
          <div
            class="tab-acts"
            inert={props.compact}
            style={props.closeButtonAlways ? { opacity: 1, transform: "none" } : undefined}
          >
            <Show when={tab()?.kind === "web" && !tab()?.active && !tab()?.sleeping}>
              <button type="button" class="icon-btn sm hov press" onClick={() => props.onSleep(tabId)} title="Put to sleep" aria-label={`Put ${tab()?.title ?? ""} to sleep`}>
                <Moon size={13} stroke-width={1.8} />
              </button>
            </Show>
            <button type="button" class="icon-btn sm hov press" onClick={() => close(tabId)} title="Close (Ctrl+W)" aria-label={`Close ${tab()?.title ?? ""}`}>
              <X size={14} stroke-width={1.8} />
            </button>
          </div>
        </div>
      </div>
    );
  };

  return (
    <aside
      class="rail"
      aria-label="Tabs"
      data-compact={props.compact ? "" : undefined}
      data-laid={props.laidCompact ? "compact" : "wide"}
      onContextMenu={(e) => {
        if ((e.target as HTMLElement).closest(".tab, .pin-tile, .tab-group-head, .ws-dot, .ws-head, .rail-foot-btn")) return;
        e.preventDefault();
        e.stopPropagation();
        props.onRailContextMenu?.(e);
      }}
    >
      <div class="rail-in">
        {/* Top workspace switcher button */}
        <button
          type="button"
          class="ws-head rim hov press"
          onClick={(e) => props.onWorkspaceMenu(e)}
          onContextMenu={(e) => {
            e.preventDefault();
            e.stopPropagation();
            props.onWorkspaceDotContextMenu(e, props.activeWorkspace);
          }}
          title={`${props.activeWorkspace.name} workspace`}
          aria-label={`Workspace: ${props.activeWorkspace.name}`}
          aria-haspopup="menu"
        >
          <span class="ws-head-ico">
            <WorkspaceIcon name={props.activeWorkspace.icon} size={13} />
          </span>
          <span class="ws-head-name">{props.activeWorkspace.name}</span>
          <ChevronDown size={13} class="ws-head-chev" />
        </button>

        {/* New tab button */}
        <button type="button" class="newtab glass rim hov press" onClick={props.onNewTab} title="New tab (Ctrl+T)" aria-label="New tab">
          <span class="ico"><Plus size={17} stroke-width={1.8} /></span>
          <span class="lbl">New tab</span>
          <kbd class="lbl">Ctrl T</kbd>
        </button>

        {/* Multi-select action bar */}
        <Show when={selectedIds().size >= 2}>
          <div class="multi-bar rim">
            <span>{selectedIds().size} selected</span>
            <div class="flex items-center gap-1">
              <button
                type="button"
                class="btn-quiet hov press"
                style={{ height: "24px", padding: "0 8px", "font-size": "11px" }}
                onClick={() => {
                  props.onGroupTabs(Array.from(selectedIds()));
                  setSelectedIds(new Set<string>());
                }}
              >
                <FolderPlus size={12} />
                <span>Group</span>
              </button>
              <button
                type="button"
                class="icon-btn sm hov press"
                onClick={() => setSelectedIds(new Set<string>())}
                aria-label="Clear selection"
              >
                <X size={12} />
              </button>
            </div>
          </div>
        </Show>

        {/* Workspace content area (slides gently on switch) */}
        <div class="rail-ws-body" data-slide={props.slideDir ?? undefined}>
          {/* Pinned tabs grid (icon only, up to 24) */}
          <Show when={pinnedTabIds().length > 0}>
            <div
              class="pin-grid"
              aria-label="Pinned tabs"
              onDragOver={(e) => {
                if (!dragTabId()) return;
                e.preventDefault();
                setDropPinZone(true);
              }}
              onDragLeave={() => setDropPinZone(false)}
              onDrop={(e) => {
                e.preventDefault();
                const dId = dragTabId();
                if (dId) {
                  const t = props.tabs.find((x) => x.id === dId);
                  if (t && !t.pinned) props.onTogglePin(dId);
                }
                clearDrag();
              }}
            >
              <For each={pinnedTabIds()}>
                {(pinId) => {
                  const pin = () => tabMap().get(pinId);
                  return (
                    <button
                      type="button"
                      class="pin-tile hov press"
                      draggable={true}
                      data-tab-id={pinId}
                      data-active={pin()?.active ? "" : undefined}
                      data-sleeping={pin()?.sleeping ? "" : undefined}
                      data-drop-over={dropBeforeTabId() === pinId ? "" : undefined}
                      title={pin()?.sleeping ? `${pin()?.title ?? ""} (sleeping)` : (pin()?.title ?? "")}
                      aria-label={pin()?.sleeping ? `${pin()?.title ?? ""}, pinned, sleeping` : `${pin()?.title ?? ""}, pinned`}
                      aria-current={pin()?.active ? "page" : undefined}
                      onClick={() => props.onSelect(pinId)}
                      onDragStart={(e) => {
                        setDragTabId(pinId);
                        e.dataTransfer?.setData("text/plain", pinId);
                      }}
                      onDragEnd={() => clearDrag()}
                      onDragOver={(e) => {
                        const dId = dragTabId();
                        if (!dId || dId === pinId) return;
                        e.preventDefault();
                        setDropBeforeTabId(pinId);
                      }}
                      onDragLeave={() => {
                        if (dropBeforeTabId() === pinId) setDropBeforeTabId(null);
                      }}
                      onDrop={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        const dId = dragTabId();
                        if (dId && dId !== pinId) {
                          const dTab = props.tabs.find((x) => x.id === dId);
                          if (dTab && !dTab.pinned) props.onTogglePin(dId);
                          reorderMove(dId, pinId, null);
                        }
                        clearDrag();
                      }}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        const current = pin();
                        if (current) props.onTabContextMenu?.(e, current);
                      }}
                    >
                      <span class="pin-ico">{renderTabIcon(pin, "md")}</span>
                      <Show when={titleHasUnreadCount(pin()?.title ?? "")}>
                        <span class="pin-unread" aria-hidden="true" />
                      </Show>
                      <Show when={pin()?.playingAudio}>
                        <span class="pin-sound" title="Playing audio"><Volume2 size={9} /></span>
                      </Show>
                    </button>
                  );
                }}
              </For>
            </div>
          </Show>

          {/* Drop zone when dragging a loose tab and there are no pins yet */}
          <Show when={pinnedTabIds().length === 0 && dragTabId() !== null}>
            <div
              class="pin-drop-hint"
              data-drop-over={dropPinZone() ? "" : undefined}
              onDragOver={(e) => {
                e.preventDefault();
                setDropPinZone(true);
              }}
              onDragLeave={() => setDropPinZone(false)}
              onDrop={(e) => {
                e.preventDefault();
                const dId = dragTabId();
                if (dId) props.onTogglePin(dId);
                clearDrag();
              }}
            >
              <Pin size={12} />
              <span>Drop here to pin</span>
            </div>
          </Show>

          {/* Groups and loose tabs */}
          <div
            class="tabs-flow par-scroll"
            onMouseLeave={() => props.onPeek(null)}
            onDragOver={(e) => {
              const dId = dragTabId();
              if (!dId) return;
              const dTab = props.tabs.find((t) => t.id === dId);
              if (dTab?.pinned) e.preventDefault();
            }}
            onDrop={(e) => {
              const dId = dragTabId();
              if (!dId) return;
              const dTab = props.tabs.find((t) => t.id === dId);
              if (dTab?.pinned) {
                e.preventDefault();
                props.onTogglePin(dId);
                clearDrag();
              }
            }}
          >
            <For each={flowKeys()}>
              {(entryKey) => {
                if (entryKey.startsWith("tab:")) {
                  return renderTabItem(entryKey.slice(4));
                }
                const groupId = entryKey.slice(6);
                const group = () => groupMap().get(groupId);
                const color = () => groupColorHex(group()?.color ?? "sky", props.theme);
                const memberIds = createMemo(
                  () => props.tabs.filter((t) => !t.pinned && t.groupId === groupId).map((t) => t.id),
                  undefined,
                  { equals: arrayEqual }
                );
                const visibleMemberIds = createMemo(
                  () => {
                    const g = group();
                    const ids = memberIds();
                    if (!g) return [];
                    return g.folded ? ids.filter((id) => tabMap().get(id)?.active) : ids;
                  },
                  undefined,
                  { equals: arrayEqual }
                );
                return (
                  <div class="tab-group" data-group-id={groupId} style={{ "--grp-color": color() }}>
                    <button
                      type="button"
                      class="tab-group-head hov press"
                      draggable={true}
                      data-drop-over={dropGroupHeaderId() === groupId ? "" : undefined}
                      title={`${group()?.name ?? ""} (${memberIds().length})`}
                      aria-expanded={!group()?.folded}
                      onClick={() => {
                        const g = group();
                        if (g) props.onToggleGroupFold(g);
                      }}
                      onDragStart={(e) => {
                        setDragGroupId(groupId);
                        e.dataTransfer?.setData("text/plain", groupId);
                      }}
                      onDragEnd={() => clearDrag()}
                      onDragOver={(e) => {
                        if (!dragTabId() && !dragGroupId()) return;
                        e.preventDefault();
                        setDropGroupHeaderId(groupId);
                      }}
                      onDragLeave={() => {
                        if (dropGroupHeaderId() === groupId) setDropGroupHeaderId(null);
                      }}
                      onDrop={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        const dId = dragTabId();
                        if (dId) {
                          const dTab = props.tabs.find((x) => x.id === dId);
                          if (dTab?.pinned) props.onTogglePin(dId);
                          props.onSetTabGroup(dId, groupId);
                        }
                        clearDrag();
                      }}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        const g = group();
                        if (g) props.onGroupContextMenu?.(e, g);
                      }}
                    >
                      <span class="tab-group-chev">
                        <Show when={group()?.folded} fallback={<ChevronDown size={13} />}>
                          <ChevronRight size={13} />
                        </Show>
                      </span>
                      <span class="tab-group-dot" />
                      <span class="tab-group-name">{group()?.name ?? ""}</span>
                      <span class="tab-group-count">{memberIds().length}</span>
                    </button>
                    <Show when={visibleMemberIds().length > 0}>
                      <div class="tab-group-body">
                        <For each={visibleMemberIds()}>{(tabId) => renderTabItem(tabId)}</For>
                      </div>
                    </Show>
                  </div>
                );
              }}
            </For>
          </div>
        </div>

        {/* Workspace dots bar */}
        <div class="ws-dots-bar" aria-label="Workspaces">
          <For each={workspaceIds()}>
            {(wsId) => {
              const ws = () => workspaceMap().get(wsId);
              return (
                <button
                  type="button"
                  class="ws-dot hov press"
                  draggable={true}
                  data-ws-id={wsId}
                  data-active={wsId === props.activeWorkspace.id ? "" : undefined}
                  style={{ "--ws-accent": ws()?.appearance.accent ?? "#a5d4ff" }}
                  title={ws()?.name ?? ""}
                  aria-label={`Switch to ${ws()?.name ?? ""} workspace`}
                  aria-pressed={wsId === props.activeWorkspace.id}
                  onClick={() => props.onSwitchWorkspace(wsId)}
                  onDragStart={(e) => {
                    setDragWsId(wsId);
                    e.dataTransfer?.setData("text/plain", wsId);
                  }}
                  onDragEnd={() => clearDrag()}
                  onDragOver={(e) => {
                    if (dragWsId() && dragWsId() !== wsId) e.preventDefault();
                  }}
                  onDrop={(e) => {
                    e.preventDefault();
                    const fromId = dragWsId();
                    if (fromId && fromId !== wsId) {
                      const ids = props.workspaces.map((w) => w.id);
                      const fromIdx = ids.indexOf(fromId);
                      ids.splice(fromIdx, 1);
                      const toIdx = ids.indexOf(wsId);
                      ids.splice(toIdx < 0 ? ids.length : toIdx, 0, fromId);
                      props.onReorderWorkspaces(ids);
                    }
                    clearDrag();
                  }}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    const current = ws();
                    if (current) props.onWorkspaceDotContextMenu(e, current);
                  }}
                >
                  <WorkspaceIcon name={ws()?.icon ?? "home"} size={13} />
                  <span class="ws-dot-swatch" aria-hidden="true" />
                  <Show when={wsPlayingAudio().has(wsId)}>
                    <span class="ws-dot-sound" title="Playing audio" />
                  </Show>
                </button>
              );
            }}
          </For>
          <button
            type="button"
            class="ws-dot hov press"
            title="New workspace"
            aria-label="New workspace"
            onClick={props.onOpenCreateWorkspace}
          >
            <Plus size={13} />
          </button>
        </div>

        {/* Footer */}
        <div class="rail-foot">
          <button
            type="button"
            data-downloads-btn="sidebar"
            class="rail-foot-btn rail-foot-icon hov press rim"
            data-active={props.downloadsOpen || props.activeKind === "downloads" ? "" : undefined}
            onClick={(e) => props.onOpenDownloads(e.currentTarget.getBoundingClientRect())}
            onContextMenu={(e) => {
              e.preventDefault();
              e.stopPropagation();
              props.onDownloadsContextMenu?.(e);
            }}
            title="Downloads (Ctrl+J)"
            aria-label="Downloads"
            aria-haspopup="dialog"
            aria-expanded={Boolean(props.downloadsOpen)}
          >
            <Show
              when={props.downloadStatus}
              fallback={<Download size={15} stroke-width={1.7} />}
            >
              {(st) => <DownloadButtonIcon status={st()} size={15} />}
            </Show>
          </button>
          <button
            type="button"
            class="rail-foot-btn hov press rim"
            data-active={props.activeKind === "settings" ? "" : undefined}
            onClick={props.onOpenSettings}
            title="Settings (Ctrl+,)"
            aria-label="Settings"
          >
            <Settings size={15} stroke-width={1.7} />
            <Show when={!props.laidCompact}><span class="lbl">Settings</span></Show>
          </button>
        </div>
      </div>
    </aside>
  );
}
