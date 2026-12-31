import { For, createSignal, onCleanup, onMount } from "solid-js";
import { ArrowRight, Search } from "lucide-solid";
import { ParMark } from "./ParMark";
import { Plume } from "./Plume";
import { SiteTile } from "./SiteTile";

interface StartCanvasProps {
  onOpen: (input: string) => void;
  onOpenAi: () => void;
  onShortcutContextMenu?: (e: MouseEvent, site: { name: string; url: string }) => void;
  onBackgroundContextMenu?: (e: MouseEvent) => void;
}

const LAUNCH = [
  { name: "GitHub", url: "https://github.com" },
  { name: "YouTube", url: "https://youtube.com" },
  { name: "Gmail", url: "https://mail.google.com" },
  { name: "DuckDuckGo", url: "https://duckduckgo.com" }
];

function greeting() {
  const h = new Date().getHours();
  return h < 5 ? "Still up?" : h < 12 ? "Good morning" : h < 18 ? "Good afternoon" : "Good evening";
}

export function StartCanvas(props: StartCanvasProps) {
  const [query, setQuery] = createSignal("");
  let root!: HTMLDivElement;
  let content!: HTMLDivElement;

  onMount(() => {
    // The stage resizes in one step when a dock opens. Slide the content to its new centre instead of jumping.
    let last = root.getBoundingClientRect();
    const observer = new ResizeObserver(() => {
      const now = root.getBoundingClientRect();
      const dx = last.left + last.width / 2 - (now.left + now.width / 2);
      last = now;
      const css = getComputedStyle(document.documentElement);
      if (Math.abs(dx) < 40 || document.documentElement.dataset.motion === "minimal") return;
      content.animate([{ transform: `translateX(${dx}px)` }, { transform: "none" }], {
        duration: parseFloat(css.getPropertyValue("--dur-glide")),
        easing: css.getPropertyValue("--ease-glide").trim()
      });
    });
    observer.observe(root);
    onCleanup(() => observer.disconnect());
  });

  return (
    <div
      class="start"
      ref={root}
      onContextMenu={(e) => {
        if ((e.target as HTMLElement).closest("input, button, a")) return;
        e.preventDefault();
        e.stopPropagation();
        props.onBackgroundContextMenu?.(e);
      }}
    >
      <Plume />

      <div class="start-in" ref={content}>
        <ParMark size={64} unfold />
        <h1 class="rise" style={{ "--i": 2 }}>{greeting()}</h1>
        <form
          class="hero rim rise relative"
          style={{ "--i": 3 }}
          data-empty={query().trim() ? undefined : ""}
          onSubmit={(e) => {
            e.preventDefault();
            if (query().trim()) props.onOpen(query().trim());
          }}
        >
          <span class="lit rim" />
          <Search size={19} stroke-width={1.7} class="shrink-0 text-par-text-2" />
          <input
            value={query()}
            onInput={(e) => setQuery(e.currentTarget.value)}
            placeholder="Search or enter address"
            aria-label="Search or enter address"
            spellcheck={false}
            autocomplete="off"
          />
          <button type="submit" class="go btn-primary" aria-label="Go">
            <ArrowRight size={18} />
          </button>
        </form>

        <div class="cards">
          <For each={LAUNCH}>
            {(site, i) => (
              <div class="rise" style={{ "--i": 4 + i() }}>
                <button
                  type="button"
                  class="card rim hov w-full"
                  onClick={() => props.onOpen(site.url)}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    props.onShortcutContextMenu?.(e, site);
                  }}
                >
                  <SiteTile url={site.url} />
                  <span>{site.name}</span>
                </button>
              </div>
            )}
          </For>
        </div>
        <div class="rise w-full" style={{ "--i": 8 }}>
          <button type="button" class="ai-row rim hov press" onClick={props.onOpenAi}>
            <ParMark size={22} tone="dawn" />
            <span class="font-medium">Ask Par AI</span>
            <span class="key">Ctrl I</span>
          </button>
        </div>
      </div>
    </div>
  );
}
