import { For, Show, createSignal, onMount } from "solid-js";
import { ArrowLeft, RefreshCw, Trash2 } from "lucide-solid";
import type { AiProviderKind, AiProviderStatus } from "../../../protocol";
import { deleteProviderApiKey, listSavedApiKeyVendors, saveProviderApiKey } from "../lib/bridge";
import { providerState } from "../lib/providers";
import { ParMark } from "./ParMark";
import { Plume } from "./Plume";
import { ProviderGlyph } from "./ProviderGlyph";

interface OnboardingWizardProps {
  phase: "open" | "closing";
  providers: AiProviderStatus[];
  loading: boolean;
  defaultProvider: AiProviderKind;
  apiVendor: string;
  onRefresh: () => void;
  onSelectDefault: (id: AiProviderKind) => void;
  onSelectApiVendor: (vendor: string) => void;
  onFinish: () => void;
}

const KEYS = [
  { id: "anthropic", name: "Anthropic" },
  { id: "openai", name: "OpenAI" },
  { id: "gemini", name: "Gemini" }
] as const;

export function OnboardingWizard(props: OnboardingWizardProps) {
  const [drawer, setDrawer] = createSignal(false);
  const [target, setTarget] = createSignal(
    Math.max(0, KEYS.findIndex((k) => k.id === props.apiVendor))
  );
  const [savedVendors, setSavedVendors] = createSignal<string[]>([]);
  const [apiKey, setApiKey] = createSignal("");
  const [note, setNote] = createSignal<{ ok: boolean; text: string } | null>(null);
  let sheet!: HTMLDivElement;
  let keyRef!: HTMLInputElement;

  const refreshSavedVendors = async () => {
    try {
      setSavedVendors(await listSavedApiKeyVendors());
    } catch {
      setSavedVendors([]);
    }
  };

  onMount(() => {
    sheet.focus();
    void refreshSavedVendors();
  });

  const openDrawer = () => {
    setNote(null);
    setDrawer(true);
    void refreshSavedVendors();
    setTimeout(() => keyRef.focus({ preventScroll: true }), 60);
  };

  const currentVendor = () => KEYS[target()];
  const hasCurrentKey = () => savedVendors().includes(currentVendor().id);

  const saveKey = async (e: Event) => {
    e.preventDefault();
    const value = apiKey().trim();
    if (!value) return;
    const who = currentVendor();
    try {
      await saveProviderApiKey(who.id, value);
      setApiKey("");
      setNote({ ok: true, text: `${who.name} key saved in Windows Credential Manager.` });
      props.onSelectApiVendor(who.id);
      props.onSelectDefault("api");
      await refreshSavedVendors();
      props.onRefresh();
    } catch (err) {
      setNote({ ok: false, text: `The key was not saved. ${String(err)}` });
    }
  };

  const removeKey = async () => {
    const who = currentVendor();
    try {
      await deleteProviderApiKey(who.id);
      setNote({ ok: true, text: `${who.name} key removed from Windows Credential Manager.` });
      await refreshSavedVendors();
      props.onRefresh();
    } catch (err) {
      setNote({ ok: false, text: `Could not remove key. ${String(err)}` });
    }
  };

  return (
    <div class="veil" data-phase={props.phase} inert={props.phase === "closing"}>
      <div class="veil-bg"><Plume /></div>
      <div class="wizard rim" role="dialog" aria-modal="true" aria-labelledby="wiz-title" tabindex="-1" ref={sheet} style={{ outline: "none" }}
        onKeyDown={(e) => {
          if (e.key === "Escape" && drawer()) setDrawer(false);
        }}
      >
        <div class="contents" inert={drawer()}>
          <div class="wiz-head">
            <ParMark size={48} unfold />
            <div>
              <h1 id="wiz-title">Bring your own AI</h1>
              <p>Par uses the tools already on this computer.</p>
            </div>
            <button type="button" class="btn-quiet glass rim hov press" onClick={props.onRefresh} disabled={props.loading}>
              <RefreshCw size={14} classList={{ spin: props.loading }} />
              <span>{props.loading ? "Looking" : "Look again"}</span>
            </button>
          </div>

          <div class="wiz-list par-scroll" role="radiogroup" aria-label="Default AI" aria-busy={props.loading}>
            <Show when={props.loading}>
              <div class="scan"><i /></div>
            </Show>
            <Show
              when={props.providers.length > 0}
              fallback={
                <For each={[0, 1, 2, 3, 4]}>
                  {() => (
                    <div class="prov">
                      <span class="skel w-[38px] h-[38px]" />
                      <span class="grid gap-2"><span class="skel w-28 h-3" /><span class="skel w-44 h-2.5" /></span>
                    </div>
                  )}
                </For>
              }
            >
              <For each={props.providers}>
                {(p, i) => (
                  <div class="rise flex-none" style={{ "--i": i() + 2 }}>
                    <button
                      type="button"
                      class="prov hov press"
                      role="radio"
                      aria-checked={props.defaultProvider === p.id}
                      onClick={() => (p.id === "api" ? openDrawer() : props.onSelectDefault(p.id))}
                    >
                      <span class="sel rim" style={{ position: "absolute", "z-index": 0 }} />
                      <ProviderGlyph id={p.id} large />
                      <span class="flex-1 min-w-0">
                        <span class="flex items-baseline gap-2">
                          <span class="font-semibold text-[14px]">{p.name}</span>
                          <Show when={p.version}><span class="ver">{p.version}</span></Show>
                        </span>
                        <span class="sub block">{p.authHint}</span>
                      </span>
                      <span class="pill" style={{ "--c": providerState(p).color, "--i": i() }}>
                        <span class="dot" />
                        {providerState(p).label}
                      </span>
                    </button>
                  </div>
                )}
              </For>
            </Show>
          </div>

          <div class="wiz-foot">
            <p>No tracking. When you ask Par AI, attached page text, open tab titles, and your conversation are sent to the AI you chose.</p>
            <button type="button" class="btn-primary hov press" onClick={props.onFinish}>
              <span class="relative">Start browsing</span>
            </button>
          </div>
        </div>

        <form class="drawer" data-open={drawer() ? "" : undefined} onSubmit={saveKey}>
          <div class="flex items-center gap-3">
            <button type="button" class="icon-btn glass rim hov press" onClick={() => setDrawer(false)} aria-label="Back">
              <ArrowLeft size={16} />
            </button>
            <h2 class="font-display text-[20px] font-medium">API keys</h2>
          </div>
          <div class="seg" role="radiogroup" aria-label="Key provider" style={{ "--at": target() }}>
            <span class="thumb rim" />
            <For each={KEYS}>
              {(k, i) => (
                <button
                  type="button"
                  class="press"
                  role="radio"
                  aria-checked={target() === i()}
                  onClick={() => {
                    setTarget(i());
                    if (savedVendors().includes(k.id)) {
                      props.onSelectApiVendor(k.id);
                    }
                  }}
                >
                  {k.name}{savedVendors().includes(k.id) ? " ✓" : ""}
                </button>
              )}
            </For>
          </div>
          <div class="field rim">
            <input
              ref={keyRef}
              type="password"
              value={apiKey()}
              onInput={(e) => setApiKey(e.currentTarget.value)}
              placeholder={hasCurrentKey() ? `Replace your ${currentVendor().name} key` : `Paste your ${currentVendor().name} key`}
              aria-label={`${currentVendor().name} API key`}
              autocomplete="off"
            />
          </div>
          <Show
            when={note()}
            fallback={<p class="text-par-text-2">The key stays in Windows Credential Manager, not in Par's files.</p>}
          >
            {(n) => <p class="rise" role="status" style={{ color: n().ok ? "var(--par-ok)" : "var(--par-bad)" }}>{n().text}</p>}
          </Show>
          <div class="mt-auto flex items-center justify-between gap-2">
            <Show when={hasCurrentKey()} fallback={<span />}>
              <button
                type="button"
                class="btn-quiet glass rim hov press"
                onClick={() => void removeKey()}
              >
                <Trash2 size={14} />
                <span>Remove {currentVendor().name}</span>
              </button>
            </Show>
            <div class="flex items-center gap-2">
              <Show when={hasCurrentKey()}>
                <button
                  type="button"
                  class="btn-quiet glass rim hov press"
                  onClick={() => {
                    props.onSelectApiVendor(currentVendor().id);
                    props.onSelectDefault("api");
                    setDrawer(false);
                  }}
                >
                  Use {currentVendor().name}
                </button>
              </Show>
              <button type="submit" class="btn-primary press" style={{ opacity: apiKey().trim() ? 1 : 0.4 }} disabled={!apiKey().trim()}>
                {hasCurrentKey() ? "Replace key" : "Save key"}
              </button>
            </div>
          </div>
        </form>
      </div>
    </div>
  );
}
