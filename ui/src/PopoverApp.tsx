import { Show, createSignal, onCleanup, onMount } from "solid-js";
import { listen } from "@tauri-apps/api/event";
import { AddressSuggestPopover } from "./components/AddressSuggestPopover";
import { DownloadsMenu } from "./components/DownloadsPopover";
import { Menu } from "./components/ui/Menu";
import {
  closePopover,
  listenPopoverClear,
  listenPopoverShow,
  popoverPainted,
  popoverReady,
  popoverSelect,
  resizePopover
} from "./lib/bridge";
import { applyPaletteToRoot } from "./lib/color";
import { applyGlass, clearGlass, moveGlass } from "./lib/glass";
import type { PopoverMenuPayload } from "./lib/menu";
import { applyMotion } from "./lib/motion";
import { initPointerLight } from "./lib/pointerLight";
import type { MotionPreset } from "../../protocol";

export function PopoverApp() {
  const [payload, setPayload] = createSignal<PopoverMenuPayload | null>(null);
  const [shown, setShown] = createSignal(false);
  const currentPayload = () => payload()!;
  let lastAppliedEpoch: string | null = null;
  let lastAppliedSeq = 0;
  let applyToken = 0;

  const applyPayload = async (p: PopoverMenuPayload) => {
    if (typeof p.seq === "number") {
      const epoch = p.seqEpoch ?? null;
      if (epoch !== null && epoch !== lastAppliedEpoch) {
        lastAppliedEpoch = epoch;
        lastAppliedSeq = p.seq;
      } else {
        if (p.seq < lastAppliedSeq) return;
        lastAppliedSeq = p.seq;
      }
    }
    const token = ++applyToken;
    const root = document.documentElement;
    root.dataset.theme = p.theme;
    root.dataset.radius = p.cornerRadius;
    root.dataset.reduceTransparency = String(p.reduceTransparency);
    applyPaletteToRoot(root, p.accent, p.theme, p.glassStrength, p.reduceTransparency);
    applyMotion((p.motion === "system" ? "full" : p.motion) as MotionPreset);
    await applyGlass(p);
    if (token !== applyToken) return;
    setPayload(p);
    setShown(true);
    void document.body.offsetHeight;
    if (typeof p.openGen === "number") {
      const gen = p.openGen;
      let sent = false;
      const notify = () => {
        if (sent || token !== applyToken) return;
        sent = true;
        void popoverPainted(gen);
      };
      requestAnimationFrame(notify);
      window.setTimeout(notify, 24);
    }
  };

  onMount(() => {
    let unlistenShow: (() => void) | undefined;
    let unlistenClear: (() => void) | undefined;
    let unlistenRect: (() => void) | undefined;

    void listen<{ x: number; y: number }>("par:popover-rect", (e) => {
      moveGlass(e.payload.x, e.payload.y);
    }).then((fn) => {
      unlistenRect = fn;
    });

    void listenPopoverClear(() => {
      applyToken += 1;
      clearGlass();
      setShown(false);
    }).then((fn) => {
      unlistenClear = fn;
    });

    void listenPopoverShow((p) => {
      void applyPayload(p);
    }).then((fn) => {
      unlistenShow = fn;
    });

    void popoverReady().then((initial) => {
      if (initial) void applyPayload(initial);
    });

    const onCtx = (e: MouseEvent) => e.preventDefault();
    window.addEventListener("contextmenu", onCtx);
    const stopPointerLight = initPointerLight();
    onCleanup(() => {
      unlistenShow?.();
      unlistenClear?.();
      unlistenRect?.();
      stopPointerLight();
      window.removeEventListener("contextmenu", onCtx);
    });
  });

  return (
    <div
      class="par-popover-stage"
      onPointerDown={(e) => {
        if (e.target === e.currentTarget) {
          void closePopover("outside", { fromPopover: true });
        }
      }}
    >
      <Show when={shown()}>
        <Show
          when={currentPayload().kind === "address-suggest"}
          fallback={
            <Show
              when={currentPayload().kind === "downloads"}
              fallback={
                <Menu
                  items={currentPayload().items}
                  role={currentPayload().role}
                  searchable={currentPayload().searchable}
                  searchPlaceholder={currentPayload().searchPlaceholder}
                  maxHeight={
                    currentPayload().role === "listbox"
                      ? (currentPayload().maxHeight ?? 320)
                      : currentPayload().maxHeight
                  }
                  autoFocus
                  onSelect={(actionId) => void popoverSelect(currentPayload().id, actionId)}
                  onClose={(reason) => void closePopover(reason, { fromPopover: true })}
                  onMeasureHeight={(measured) => {
                    const cur = currentPayload();
                    const limit = cur.maxHeight ? cur.maxHeight + 64 : 2000;
                    const h = Math.max(44, Math.min(measured + 2, limit));
                    void resizePopover(cur.anchorX, cur.anchorY, cur.width, h);
                  }}
                />
              }
            >
              <div class="par-glass h-full w-full">
                <span class="glass-edge" aria-hidden="true" />
                <DownloadsMenu
                  onClose={(reason) => void closePopover(reason, { fromPopover: true })}
                  onSeeAll={() => void popoverSelect(currentPayload().id, "dl:see-all")}
                />
              </div>
            </Show>
          }
        >
          <AddressSuggestPopover
            rows={currentPayload().suggestRows ?? []}
            selectedIndex={currentPayload().suggestSelectedIndex ?? 0}
            popoverWidth={currentPayload().width}
            onSelect={(actionId) => void popoverSelect(currentPayload().id, actionId)}
            onMeasureHeight={(measured) => {
              const cur = currentPayload();
              const h = Math.max(44, Math.min(measured, 420));
              void resizePopover(cur.anchorX, cur.anchorY, cur.width, h);
            }}
          />
        </Show>
      </Show>
    </div>
  );
}
