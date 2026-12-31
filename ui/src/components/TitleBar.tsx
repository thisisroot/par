import { Show, createEffect, createSignal, on, untrack } from "solid-js";
import {
  ArrowLeft,
  ArrowRight,
  Download,
  Home,
  Lock,
  Minus,
  PanelLeft,
  RotateCw,
  Search,
  Sparkles,
  Square,
  X
} from "lucide-solid";
import {
  closeWindow,
  minimizeWindow,
  navBack,
  navForward,
  navReload,
  startDraggingWindow,
  toggleMaximizeWindow
} from "../lib/bridge";
import { hostOf } from "../lib/site";
import { useAddressSuggest, type AddressSuggestContext } from "../lib/useAddressSuggest";
import { DownloadButtonIcon, type DownloadButtonStatus } from "./DownloadsPopover";
import { ParMark } from "./ParMark";

interface TitleBarProps {
  activeTabId?: string;
  activeUrl: string;
  hasError?: boolean;
  peek: string | null;
  veiled: boolean;
  compact: boolean;
  aiOpen: boolean;
  readyAiCount: number;
  addressBarMode: "host" | "full";
  toolbarButtons: string[];
  downloadStatus?: DownloadButtonStatus;
  downloadsOpen?: boolean;
  suggestContext?: AddressSuggestContext;
  urlInputRef?: (el: HTMLInputElement) => void;
  onNavigate: (input: string) => void;
  onToggleCompact: () => void;
  onToggleAi: () => void;
  onOpenHome: () => void;
  onOpenDownloads: (rect: DOMRect) => void;
  onOpenOnboarding: () => void;
  onReloadContextMenu?: (e: MouseEvent) => void;
  onAddressContextMenu?: (e: MouseEvent, input: HTMLInputElement) => void;
  onToolbarButtonContextMenu?: (e: MouseEvent, id: string, label: string) => void;
  onDownloadsContextMenu?: (e: MouseEvent) => void;
}

export function TitleBar(props: TitleBarProps) {
  const [address, setAddress] = createSignal(props.activeUrl);
  const [turns, setTurns] = createSignal(0);
  let goRef: HTMLDivElement | undefined;
  let formRef: HTMLFormElement | undefined;
  let inputRef: HTMLInputElement | undefined;

  const suggest = props.suggestContext
    ? useAddressSuggest({
        context: props.suggestContext,
        getAnchorEl: () => formRef,
        getInputEl: () => inputRef,
        getDisplayValue: () => address(),
        setDisplayValue: (v) => setAddress(v),
        getPageUrl: () => props.activeUrl,
      })
    : null;

  let pendingUrlSync = false;
  let submittedRecently = false;
  let submittedTimer = 0;

  createEffect(
    on(
      () => [props.activeTabId, props.activeUrl] as const,
      ([nextTabId, nextUrl], prev) => {
        const sameTab = Boolean(prev && prev[0] === nextTabId);
        // If the page changes its own URL while the user is focused/typing in the bar,
        // do not overwrite typed text or close the list; sync once the bar loses focus.
        if (sameTab && inputRef && document.activeElement === inputRef) {
          pendingUrlSync = true;
          return;
        }
        pendingUrlSync = false;
        setAddress(nextUrl.startsWith("par://") ? "" : nextUrl);
        untrack(() => suggest?.closeList("navigate"));
      }
    )
  );

  const submit = (e: Event) => {
    e.preventDefault();
    submittedRecently = true;
    if (submittedTimer) window.clearTimeout(submittedTimer);
    submittedTimer = window.setTimeout(() => {
      submittedRecently = false;
      submittedTimer = 0;
    }, 350);
    if (suggest) {
      suggest.submitCurrent();
    } else {
      const value = address().trim();
      if (!value) return;
      props.onNavigate(value);
      inputRef?.blur();
    }
    if (goRef) {
      goRef.removeAttribute("data-go");
      void goRef.offsetWidth;
      goRef.setAttribute("data-go", "");
    }
  };

  const [peekText, setPeekText] = createSignal("");
  createEffect(() => {
    if (props.peek) setPeekText(props.peek);
  });

  const hasBtn = (id: string) => props.toolbarButtons.includes(id);
  const faceText = () => {
    if (!props.activeUrl || props.activeUrl === "par://home") return "";
    if (props.activeUrl.startsWith("par://")) return props.activeUrl;
    return props.addressBarMode === "full" ? props.activeUrl : hostOf(props.activeUrl);
  };

  return (
    <header
      class="titlebar"
      data-tauri-drag-region
      data-veiled={props.veiled ? "" : undefined}
      onMouseDown={(e) => {
        if (e.button !== 0) return;
        const target = e.target as HTMLElement | null;
        if (target?.closest("button, input, a, textarea, select, [role='button']")) return;
        if (e.detail === 2) {
          void toggleMaximizeWindow();
        } else {
          void startDraggingWindow();
        }
      }}
    >
      <div class="tb-left tb-veil" data-tauri-drag-region inert={props.veiled}>
        <ParMark size={26} unfold />
        <button
          type="button"
          class="icon-btn hov press"
          onClick={props.onToggleCompact}
          title={props.compact ? "Show tab names (Ctrl+B)" : "Compact tabs (Ctrl+B)"}
          aria-label="Compact tabs"
          aria-pressed={props.compact}
        >
          <PanelLeft size={17} stroke-width={1.7} />
        </button>
        <div class="capsule glass rim">
          <Show when={hasBtn("back")}>
            <button
              type="button"
              class="icon-btn hov press"
              onClick={() => void navBack()}
              onContextMenu={(e) => {
                e.preventDefault();
                e.stopPropagation();
                props.onToolbarButtonContextMenu?.(e, "back", "Back button");
              }}
              title="Back (Alt+Left)"
              aria-label="Back"
            >
              <ArrowLeft size={17} stroke-width={1.7} />
            </button>
          </Show>
          <Show when={hasBtn("forward")}>
            <button
              type="button"
              class="icon-btn hov press"
              onClick={() => void navForward()}
              onContextMenu={(e) => {
                e.preventDefault();
                e.stopPropagation();
                props.onToolbarButtonContextMenu?.(e, "forward", "Forward button");
              }}
              title="Forward (Alt+Right)"
              aria-label="Forward"
            >
              <ArrowRight size={17} stroke-width={1.7} />
            </button>
          </Show>
          <Show when={hasBtn("reload")}>
            <button
              type="button"
              class="icon-btn hov press"
              onClick={() => {
                setTurns((t) => t + 1);
                void navReload();
              }}
              onContextMenu={(e) => {
                e.preventDefault();
                e.stopPropagation();
                props.onReloadContextMenu?.(e);
              }}
              title="Reload (Ctrl+R)"
              aria-label="Reload"
            >
              <span
                style={{
                  transform: `rotate(${turns()}turn)`,
                  transition: "transform calc(var(--dur-unfold) * 1.2) var(--ease-out)"
                }}
              >
                <RotateCw size={15} stroke-width={1.8} />
              </span>
            </button>
          </Show>
          <Show when={hasBtn("home")}>
            <button
              type="button"
              class="icon-btn hov press"
              onClick={props.onOpenHome}
              onContextMenu={(e) => {
                e.preventDefault();
                e.stopPropagation();
                props.onToolbarButtonContextMenu?.(e, "home", "Home button");
              }}
              title="Home"
              aria-label="Home"
            >
              <Home size={15} stroke-width={1.7} />
            </button>
          </Show>
        </div>
      </div>

      <form
        ref={formRef}
        class="url tb-veil"
        onSubmit={submit}
        inert={props.veiled}
        data-empty={faceText() ? undefined : ""}
        data-peeking={props.peek ? "" : undefined}
      >
        <div class="url-plate rim" />
        <div class="url-glow rim" />
        <Show when={faceText()}>
          <div class="url-face">
            <Show when={props.activeUrl.startsWith("https:") && !props.hasError} fallback={<Search size={13} />}>
              <Lock size={13} />
            </Show>
            <span>{faceText()}</span>
          </div>
        </Show>
        <div class="url-face" data-peek={props.peek ? "on" : "off"} aria-hidden="true">
          <span>{peekText()}</span>
        </div>
        <div class="url-go" ref={goRef}><i /></div>
        <input
          ref={(el) => {
            inputRef = el;
            props.urlInputRef?.(el);
          }}
          type="text"
          role="combobox"
          aria-autocomplete="both"
          aria-expanded={suggest ? suggest.open() : false}
          aria-controls="par-address-suggest-listbox"
          aria-activedescendant={
            suggest && suggest.open() && suggest.rows().length > 0
              ? `par-sug-${suggest.selectedIndex()}`
              : undefined
          }
          value={address()}
          onInput={(e) => {
            if (suggest) suggest.onInput(e);
            else setAddress(e.currentTarget.value);
          }}
          onMouseDown={(e) => suggest?.onMouseDown(e)}
          onFocus={(e) => {
            submittedRecently = false;
            e.currentTarget.select();
            suggest?.onFocus();
          }}
          onBlur={() => {
            suggest?.onBlur();
            if (pendingUrlSync && !submittedRecently) {
              pendingUrlSync = false;
              const cur = props.activeUrl;
              setAddress(cur.startsWith("par://") ? "" : cur);
            }
          }}
          onKeyDown={(e) => suggest?.onKeyDown(e)}
          onPaste={() => suggest?.onPaste()}
          onCompositionStart={() => suggest?.onCompositionStart()}
          onCompositionEnd={(e) => suggest?.onCompositionEnd(e)}
          onContextMenu={(e) => {
            suggest?.onContextMenu();
            e.preventDefault();
            e.stopPropagation();
            if (inputRef) props.onAddressContextMenu?.(e, inputRef);
          }}
          placeholder="Search or enter address"
          aria-label="Address bar"
        />
        <span class="sr-only" role="status" aria-live="polite">
          {suggest?.announcement() ?? ""}
        </span>
      </form>

      <div class="tb-right" data-tauri-drag-region>
        <div class="tb-veil flex items-center gap-2" inert={props.veiled}>
          <Show when={hasBtn("downloads")}>
            <button
              type="button"
              data-downloads-btn="titlebar"
              class="icon-btn hov press"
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
                fallback={<Download size={16} stroke-width={1.7} />}
              >
                {(st) => <DownloadButtonIcon status={st()} size={16} />}
              </Show>
            </button>
          </Show>

          <Show when={hasBtn("ai")}>
            <button
              type="button"
              class="ai-pill glass rim hov press"
              data-open={props.aiOpen ? "" : undefined}
              onClick={props.onToggleAi}
              onContextMenu={(e) => {
                e.preventDefault();
                e.stopPropagation();
                props.onToolbarButtonContextMenu?.(e, "ai", "Par AI button");
              }}
              title="Par AI (Ctrl+I)"
              aria-pressed={props.aiOpen}
            >
              <span class="lit rim" />
              <ParMark size={16} tone="dawn" />
              <span class="txt relative">Par AI</span>
            </button>
          </Show>

          <button
            type="button"
            class="icon-btn hov press"
            onClick={props.onOpenOnboarding}
            title={props.readyAiCount > 0 ? `${props.readyAiCount} AI ready — Setup AI` : "Setup AI"}
            aria-label="Setup AI"
          >
            <Sparkles size={15} stroke-width={1.7} />
          </button>
        </div>

        <div class="win">
          <button type="button" onClick={() => void minimizeWindow()} aria-label="Minimize">
            <span class="hov press"><Minus size={15} stroke-width={1.6} /></span>
          </button>
          <button type="button" onClick={() => void toggleMaximizeWindow()} aria-label="Maximize">
            <span class="hov press"><Square size={12} stroke-width={1.8} /></span>
          </button>
          <button type="button" onClick={() => void closeWindow()} aria-label="Close">
            <span class="hov press close"><X size={16} stroke-width={1.6} /></span>
          </button>
        </div>
      </div>
    </header>
  );
}
