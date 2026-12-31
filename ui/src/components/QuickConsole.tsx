import { For, Show, createEffect, createSignal, onCleanup, onMount } from "solid-js";
import { ExternalLink, Globe, Play, RotateCw, Smartphone, Terminal, Trash2, WifiOff, X } from "lucide-solid";
import type { TabInfo } from "../../../protocol";
import { cdpCall, listenCdpConsole, openDevtools } from "../lib/bridge";

export interface DevOverrides {
  device: "desktop" | "phone" | "tablet";
  rotated: boolean;
  network: "normal" | "slow3g" | "offline";
  jsDisabled: boolean;
  userAgent: "default" | "desktop-std" | "iphone" | "desktop-alt";
}

export const DEFAULT_DEV_OVERRIDES: DevOverrides = {
  device: "desktop",
  rotated: false,
  network: "normal",
  jsDisabled: false,
  userAgent: "default"
};

export function hasActiveDevOverrides(o: DevOverrides): boolean {
  return o.device !== "desktop" || o.network !== "normal" || o.jsDisabled || o.userAgent !== "default";
}

interface ConsoleRow {
  id: number;
  kind: "input" | "result" | "error";
  text: string;
  time: string;
}

interface QuickConsoleProps {
  tab: TabInfo;
  overrides: DevOverrides;
  onOverridesChange: (next: DevOverrides) => void;
  onOpenFullTools?: () => void;
  onClose: () => void;
}

const UA_MAP: Record<DevOverrides["userAgent"], string> = {
  default: "",
  "desktop-std": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/135.0.0.0 Safari/537.36",
  iphone: "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1",
  "desktop-alt": "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:136.0) Gecko/20100101 Firefox/136.0"
};

export function QuickConsole(props: QuickConsoleProps) {
  const [section, setSection] = createSignal<"console" | "dev" | "page">("console");
  const [rows, setRows] = createSignal<ConsoleRow[]>([]);
  const [expr, setExpr] = createSignal("");
  const [history, setHistory] = createSignal<string[]>([]);
  const [histIdx, setHistIdx] = createSignal(-1);
  const [filter, setFilter] = createSignal("");
  const [pasteConfirmed, setPasteConfirmed] = createSignal(
    (() => {
      try {
        return localStorage.getItem("par.consolePasteOk") === "1";
      } catch {
        return false;
      }
    })()
  );
  const [pasteWarning, setPasteWarning] = createSignal(false);
  const [pageInfo, setPageInfo] = createSignal<{ cookies: number; storageBytes: number; title: string; url: string } | null>(null);

  let rowSeq = 1;

  const pushRow = (kind: ConsoleRow["kind"], text: string) => {
    const time = new Date().toLocaleTimeString(undefined, { hour12: false });
    setRows((prev) => [...prev.slice(-999), { id: rowSeq++, kind, text, time }]);
  };

  // Enable Runtime events on the active tab so the page's own console messages & errors appear live
  createEffect(() => {
    const tid = props.tab.id;
    void cdpCall(tid, "Runtime.enable", {}).catch(() => {});
  });

  onMount(() => {
    let unlisten: (() => void) | undefined;
    void listenCdpConsole((ev) => {
      if (ev.tabId !== props.tab.id) return;
      try {
        const parsed = JSON.parse(ev.payload || "{}");
        if (ev.event === "exception") {
          const d = parsed.exceptionDetails;
          const msg = d?.exception?.description ?? d?.text ?? "Uncaught exception";
          pushRow("error", String(msg));
        } else {
          const level = String(parsed.type ?? "log");
          const args = Array.isArray(parsed.args) ? parsed.args : [];
          const text = args
            .map((a: { value?: unknown; description?: string; type?: string }) =>
              a.value !== undefined
                ? typeof a.value === "string"
                  ? a.value
                  : JSON.stringify(a.value)
                : a.description ?? String(a.type ?? "")
            )
            .join(" ");
          pushRow(level === "error" || level === "assert" ? "error" : "result", `[${level}] ${text}`);
        }
      } catch {
        // ignore malformed CDP event
      }
    }).then((fn) => {
      unlisten = fn;
    });
    onCleanup(() => unlisten?.());
  });

  const runExpression = async () => {
    const code = expr().trim();
    if (!code) return;
    setExpr("");
    setHistory((h) => [code, ...h.slice(0, 49)]);
    setHistIdx(-1);
    pushRow("input", `> ${code}`);
    try {
      const raw = await cdpCall(props.tab.id, "Runtime.evaluate", {
        expression: code,
        returnByValue: true,
        awaitPromise: true
      });
      const parsed = JSON.parse(raw || "{}");
      if (parsed.exceptionDetails) {
        const msg =
          parsed.exceptionDetails.exception?.description ??
          parsed.exceptionDetails.text ??
          "Uncaught error";
        pushRow("error", String(msg));
      } else {
        const res = parsed.result;
        const val =
          res?.value !== undefined
            ? typeof res.value === "string"
              ? res.value
              : JSON.stringify(res.value, null, 2)
            : res?.description ?? String(res?.type ?? "undefined");
        pushRow("result", val);
      }
    } catch (e) {
      pushRow("error", String(e));
    }
  };

  const applyOverrides = async (patch: Partial<DevOverrides>, resetAll = false) => {
    const next: DevOverrides = resetAll
      ? { ...DEFAULT_DEV_OVERRIDES }
      : { ...props.overrides, ...patch };
    props.onOverridesChange(next);
    const tid = props.tab.id;
    try {
      if (resetAll || "device" in patch || "rotated" in patch) {
        if (next.device === "desktop") {
          await cdpCall(tid, "Emulation.clearDeviceMetricsOverride", {});
        } else {
          const baseW = next.device === "phone" ? 390 : 820;
          const baseH = next.device === "phone" ? 844 : 1180;
          const width = next.rotated ? baseH : baseW;
          const height = next.rotated ? baseW : baseH;
          await cdpCall(tid, "Emulation.setDeviceMetricsOverride", {
            width,
            height,
            deviceScaleFactor: 2,
            mobile: next.device === "phone"
          });
        }
      }
      if (resetAll || "jsDisabled" in patch) {
        await cdpCall(tid, "Emulation.setScriptExecutionDisabled", { value: next.jsDisabled });
      }
      if (resetAll || "network" in patch) {
        await cdpCall(tid, "Network.enable", {});
        if (next.network === "offline") {
          await cdpCall(tid, "Network.emulateNetworkConditions", {
            offline: true,
            latency: 0,
            downloadThroughput: 0,
            uploadThroughput: 0
          });
        } else if (next.network === "slow3g") {
          await cdpCall(tid, "Network.emulateNetworkConditions", {
            offline: false,
            latency: 400,
            downloadThroughput: 50 * 1024,
            uploadThroughput: 25 * 1024
          });
        } else {
          await cdpCall(tid, "Network.emulateNetworkConditions", {
            offline: false,
            latency: 0,
            downloadThroughput: -1,
            uploadThroughput: -1
          });
        }
      }
      if (resetAll || "userAgent" in patch) {
        await cdpCall(tid, "Network.setUserAgentOverride", {
          userAgent: UA_MAP[next.userAgent]
        });
      }
    } catch (e) {
      pushRow("error", `Dev override error: ${String(e)}`);
    }
  };

  const inspectPageInfo = async () => {
    try {
      let cookieCount = 0;
      try {
        const cookieRaw = await cdpCall(props.tab.id, "Network.getCookies", {
          urls: [props.tab.url]
        });
        const cookieParsed = JSON.parse(cookieRaw || "{}");
        if (Array.isArray(cookieParsed.cookies)) {
          cookieCount = cookieParsed.cookies.length;
        }
      } catch {
        // Fallback below if Network.getCookies unavailable
      }
      const raw = await cdpCall(props.tab.id, "Runtime.evaluate", {
        expression: `JSON.stringify({
          cookies: document.cookie ? document.cookie.split(';').filter(Boolean).length : 0,
          storageBytes: Object.entries(localStorage || {}).reduce((a, [k, v]) => a + k.length + String(v).length, 0),
          title: document.title,
          url: location.href
        })`,
        returnByValue: true
      });
      const parsed = JSON.parse(raw || "{}");
      if (parsed.result?.value) {
        const info = JSON.parse(parsed.result.value);
        setPageInfo({
          ...info,
          cookies: Math.max(cookieCount, Number(info.cookies || 0))
        });
        return;
      }
      setPageInfo({ cookies: cookieCount, storageBytes: 0, title: props.tab.title, url: props.tab.url });
    } catch {
      setPageInfo({ cookies: 0, storageBytes: 0, title: props.tab.title, url: props.tab.url });
    }
  };

  const filteredRows = () => {
    const q = filter().trim().toLowerCase();
    if (!q) return rows();
    return rows().filter((r) => r.text.toLowerCase().includes(q));
  };

  return (
    <div class="flex h-[260px] shrink-0 flex-col border-t border-[var(--par-border)] bg-[var(--par-surface-1)] text-xs">
      <div class="flex items-center justify-between border-b border-white/10 px-3 py-1.5">
        <div class="flex items-center gap-1">
          <button
            type="button"
            class={`flex items-center gap-1 rounded-md px-2.5 py-1 ${
              section() === "console" ? "bg-[var(--par-accent)] text-[var(--par-on-accent)] font-medium" : "text-par-text-2 hover:bg-white/10"
            }`}
            onClick={() => setSection("console")}
          >
            <Terminal size={12} /> Console
          </button>
          <button
            type="button"
            class={`flex items-center gap-1 rounded-md px-2.5 py-1 ${
              section() === "dev" ? "bg-[var(--par-accent)] text-[var(--par-on-accent)] font-medium" : "text-par-text-2 hover:bg-white/10"
            }`}
            onClick={() => setSection("dev")}
          >
            <Smartphone size={12} /> Device &amp; Network
          </button>
          <button
            type="button"
            class={`flex items-center gap-1 rounded-md px-2.5 py-1 ${
              section() === "page" ? "bg-[var(--par-accent)] text-[var(--par-on-accent)] font-medium" : "text-par-text-2 hover:bg-white/10"
            }`}
            onClick={() => {
              setSection("page");
              void inspectPageInfo();
            }}
          >
            <Globe size={12} /> Page
          </button>
        </div>

        <div class="flex items-center gap-1.5">
          <button
            type="button"
            class="flex items-center gap-1 rounded-md border border-white/10 bg-white/5 px-2 py-1 text-xs text-par-text-2 hover:bg-white/10"
            onClick={() => {
              if (props.onOpenFullTools) props.onOpenFullTools();
              else void openDevtools(props.tab.id);
            }}
          >
            <ExternalLink size={11} /> Open full tools
          </button>
          <button
            type="button"
            class="rounded-md p-1 text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
            onClick={props.onClose}
            aria-label="Close quick console"
          >
            <X size={14} />
          </button>
        </div>
      </div>

      <Show when={section() === "console"}>
        <div class="flex items-center gap-2 border-b border-white/5 px-3 py-1">
          <input
            class="flex-1 bg-transparent text-xs text-par-text-1 outline-none placeholder:text-par-text-3"
            placeholder="Filter output..."
            value={filter()}
            onInput={(e) => setFilter(e.currentTarget.value)}
          />
          <button
            type="button"
            class="flex items-center gap-1 text-xs text-par-text-3 hover:text-par-text-1"
            onClick={() => setRows([])}
          >
            <Trash2 size={11} /> Clear
          </button>
        </div>

        <Show when={pasteWarning()}>
          <div class="flex items-center justify-between gap-2 bg-amber-500/15 px-3 py-1.5 text-xs text-amber-200">
            <span>Only paste code you understand. It can take over your account on this site.</span>
            <button
              type="button"
              class="rounded bg-amber-400 px-2 py-0.5 font-medium text-[#0a0e16]"
              onClick={() => {
                setPasteConfirmed(true);
                setPasteWarning(false);
                try {
                  localStorage.setItem("par.consolePasteOk", "1");
                } catch {}
              }}
            >
              I understand
            </button>
          </div>
        </Show>

        <div class="flex-1 overflow-y-auto px-3 py-1.5 font-mono text-xs space-y-1">
          <For each={filteredRows()}>
            {(row) => (
              <div
                class={`whitespace-pre-wrap break-all ${
                  row.kind === "error"
                    ? "text-[var(--par-bad)]"
                    : row.kind === "input"
                      ? "text-par-text-3"
                      : "text-par-text-1"
                }`}
              >
                <span class="mr-2 text-[10px] text-par-text-3">{row.time}</span>
                {row.text}
              </div>
            )}
          </For>
        </div>

        <div class="flex items-center gap-2 border-t border-white/10 px-3 py-1.5">
          <span class="font-mono text-par-text-3">&gt;</span>
          <input
            class="flex-1 bg-transparent font-mono text-xs text-par-text-1 outline-none"
            placeholder="Run JavaScript on this tab..."
            value={expr()}
            onPaste={(e) => {
              if (!pasteConfirmed()) {
                e.preventDefault();
                setPasteWarning(true);
              }
            }}
            onInput={(e) => setExpr(e.currentTarget.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                void runExpression();
              } else if (e.key === "ArrowUp") {
                const h = history();
                const nextIdx = Math.min(h.length - 1, histIdx() + 1);
                if (h[nextIdx]) {
                  setHistIdx(nextIdx);
                  setExpr(h[nextIdx]);
                }
              } else if (e.key === "ArrowDown") {
                const nextIdx = histIdx() - 1;
                if (nextIdx < 0) {
                  setHistIdx(-1);
                  setExpr("");
                } else {
                  setHistIdx(nextIdx);
                  setExpr(history()[nextIdx] ?? "");
                }
              }
            }}
          />
          <button
            type="button"
            class="flex items-center gap-1 rounded-md bg-[var(--par-accent)] px-2.5 py-1 text-xs font-medium text-[var(--par-on-accent)]"
            onClick={() => void runExpression()}
          >
            <Play size={11} /> Run
          </button>
        </div>
      </Show>

      <Show when={section() === "dev"}>
        <div class="flex-1 overflow-y-auto p-3 grid grid-cols-2 gap-3">
          <div class="space-y-1.5">
            <div class="text-xs font-medium text-par-text-3">Device size</div>
            <div class="flex flex-wrap gap-1">
              <For each={["desktop", "phone", "tablet"] as const}>
                {(d) => (
                  <button
                    type="button"
                    class={`rounded-md px-2.5 py-1 capitalize ${
                      props.overrides.device === d ? "bg-[var(--par-accent)] text-[var(--par-on-accent)] font-medium" : "bg-white/5 text-par-text-2"
                    }`}
                    onClick={() => void applyOverrides({ device: d })}
                  >
                    {d}
                  </button>
                )}
              </For>
              <Show when={props.overrides.device !== "desktop"}>
                <button
                  type="button"
                  class="flex items-center gap-1 rounded-md bg-white/10 px-2 py-1 text-par-text-1"
                  onClick={() => void applyOverrides({ rotated: !props.overrides.rotated })}
                >
                  <RotateCw size={11} /> Rotate
                </button>
              </Show>
            </div>
          </div>

          <div class="space-y-1.5">
            <div class="text-xs font-medium text-par-text-3">Network</div>
            <div class="flex flex-wrap gap-1">
              <For each={[
                { id: "normal", label: "Normal" },
                { id: "slow3g", label: "Slow 3G" },
                { id: "offline", label: "Offline" }
              ] as const}>
                {(n) => (
                  <button
                    type="button"
                    class={`flex items-center gap-1 rounded-md px-2.5 py-1 ${
                      props.overrides.network === n.id ? "bg-[var(--par-accent)] text-[var(--par-on-accent)] font-medium" : "bg-white/5 text-par-text-2"
                    }`}
                    onClick={() => void applyOverrides({ network: n.id })}
                  >
                    <Show when={n.id === "offline"}><WifiOff size={11} /></Show>
                    {n.label}
                  </button>
                )}
              </For>
            </div>
          </div>

          <div class="space-y-1.5">
            <div class="text-xs font-medium text-par-text-3">Browser identity (User-Agent)</div>
            <div class="flex flex-wrap gap-1">
              <For each={[
                { id: "default", label: "Default" },
                { id: "desktop-std", label: "Desktop" },
                { id: "iphone", label: "iPhone" },
                { id: "desktop-alt", label: "Desktop (alt)" }
              ] as const}>
                {(u) => (
                  <button
                    type="button"
                    class={`rounded-md px-2.5 py-1 ${
                      props.overrides.userAgent === u.id ? "bg-[var(--par-accent)] text-[var(--par-on-accent)] font-medium" : "bg-white/5 text-par-text-2"
                    }`}
                    onClick={() => void applyOverrides({ userAgent: u.id })}
                  >
                    {u.label}
                  </button>
                )}
              </For>
            </div>
          </div>

          <div class="flex flex-col justify-between gap-2">
            <label class="flex items-center gap-2 text-par-text-2">
              <input
                type="checkbox"
                checked={props.overrides.jsDisabled}
                onChange={(e) => void applyOverrides({ jsDisabled: e.currentTarget.checked })}
              />
              <span>Turn off JavaScript for this tab</span>
            </label>
            <button
              type="button"
              class="self-start rounded-md border border-white/15 px-3 py-1 text-par-text-2 hover:bg-white/10"
              onClick={() => void applyOverrides({}, true)}
            >
              Reset all tab overrides
            </button>
          </div>
        </div>
      </Show>

      <Show when={section() === "page"}>
        <div class="flex-1 overflow-y-auto p-3 space-y-1.5 text-par-text-2">
          <div><span class="text-par-text-3">Title:</span> {pageInfo()?.title ?? props.tab.title}</div>
          <div class="truncate"><span class="text-par-text-3">Address:</span> {pageInfo()?.url ?? props.tab.url}</div>
          <div><span class="text-par-text-3">Cookies:</span> {pageInfo()?.cookies ?? 0}</div>
          <div><span class="text-par-text-3">Local storage size:</span> {pageInfo()?.storageBytes ?? 0} bytes</div>
        </div>
      </Show>
    </div>
  );
}
