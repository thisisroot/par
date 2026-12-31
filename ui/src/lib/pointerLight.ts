// Interactive pointer light: one passive listener + one rAF loop that stops when settled.
// Lights only the single interactive control under the pointer (never background, neighbours, panels, or cards).

const FOLLOW_60HZ = 0.32;
const INTERACTIVE_SELECTOR = ".hov, .composer.rim, .hero.rim, .field.rim, .url, input.rim, textarea.rim";

export function initPointerLight(): () => void {
  if (typeof window === "undefined" || typeof document === "undefined") {
    return () => {};
  }

  // Register --gx / --gy with inherits: false so children never recalculate style
  try {
    const css = (window as unknown as { CSS?: { registerProperty?: (def: Record<string, unknown>) => void } }).CSS;
    if (css?.registerProperty) {
      for (const name of ["--gx", "--gy"]) {
        try {
          css.registerProperty({
            name,
            syntax: "<length>",
            inherits: false,
            initialValue: "-999px"
          });
        } catch {
          // already registered
        }
      }
    }
  } catch {
    // ignore
  }

  const reducedMq = window.matchMedia("(prefers-reduced-motion: reduce)");

  let target: { x: number; y: number } | null = null;
  let pos: { x: number; y: number } | null = null;
  let over: HTMLElement | null = null;
  let overBox: { left: number; top: number } | null = null;
  let boxDirty = true;
  let frame = 0;
  let lastTs = 0;
  const fadingTimers = new Map<HTMLElement, number>();

  // Performance metrics exposed for automated checks
  const stats = { frames: 0, totalMs: 0, maxMs: 0, lastMs: 0 };
  (window as unknown as Record<string, unknown>).__parPointerLightStats = stats;

  const isEnabled = () => {
    const ds = document.documentElement.dataset;
    if (ds.pointerLight === "false") return false;
    if (ds.motion === "minimal" || reducedMq.matches) return false;
    return true;
  };

  const isTrailing = () => document.documentElement.dataset.motion === "full" && !reducedMq.matches;

  const clearEl = (el: HTMLElement) => {
    el.style.removeProperty("--gx");
    el.style.removeProperty("--gy");
  };

  const cancelFadeTimer = (el: HTMLElement) => {
    const tid = fadingTimers.get(el);
    if (tid !== undefined) {
      window.clearTimeout(tid);
      fadingTimers.delete(el);
    }
  };

  const scheduleFadeCleanup = (el: HTMLElement) => {
    cancelFadeTimer(el);
    const tid = window.setTimeout(() => {
      fadingTimers.delete(el);
      if (over !== el) clearEl(el);
    }, 270);
    fadingTimers.set(el, tid);
  };

  const clearAll = (immediate = false) => {
    if (over) {
      const prev = over;
      prev.removeAttribute("data-lit");
      over = null;
      overBox = null;
      if (immediate) {
        cancelFadeTimer(prev);
        clearEl(prev);
      } else {
        scheduleFadeCleanup(prev);
      }
    }
    target = null;
    pos = null;
    lastTs = 0;
    if (frame) {
      cancelAnimationFrame(frame);
      frame = 0;
    }
    if (immediate) {
      for (const [el, tid] of fadingTimers.entries()) {
        window.clearTimeout(tid);
        clearEl(el);
      }
      fadingTimers.clear();
    }
  };

  const resolveInteractive = (node: EventTarget | null): HTMLElement | null => {
    const el = (node as HTMLElement | null)?.closest?.<HTMLElement>(INTERACTIVE_SELECTOR) ?? null;
    if (!el) return null;
    if (el.matches(":disabled, [aria-disabled='true']")) return null;
    if (el.classList.contains("url")) {
      return el.querySelector<HTMLElement>(".url-plate.rim") ?? el;
    }
    return el;
  };

  const setHovered = (el: HTMLElement | null) => {
    if (el === over) return;
    if (over) {
      const prev = over;
      prev.removeAttribute("data-lit");
      scheduleFadeCleanup(prev);
    }
    over = el;
    overBox = null;
    boxDirty = true;
    if (over && isEnabled()) {
      cancelFadeTimer(over);
      over.setAttribute("data-lit", "");
    }
  };

  const tick = (ts: number) => {
    frame = 0;
    if (!target || !pos || !isEnabled()) {
      clearAll();
      return;
    }

    const t0 = performance.now();
    const dt = lastTs > 0 ? Math.min(48, Math.max(4, ts - lastTs)) : 16.6667;
    lastTs = ts;

    // Time-based follow so 60Hz, 120Hz, 144Hz feel identical
    const k = isTrailing() ? 1 - Math.pow(1 - FOLLOW_60HZ, dt / 16.6667) : 1;
    pos.x += (target.x - pos.x) * k;
    pos.y += (target.y - pos.y) * k;

    const done = Math.hypot(target.x - pos.x, target.y - pos.y) < 0.3;
    if (done) {
      pos.x = target.x;
      pos.y = target.y;
    }

    if (over) {
      if (!over.isConnected) {
        over = null;
        overBox = null;
      } else {
        if (boxDirty || !overBox) {
          const r = over.getBoundingClientRect();
          overBox = { left: r.left, top: r.top };
          boxDirty = false;
        }
        over.style.setProperty("--gx", `${(pos.x - overBox.left).toFixed(1)}px`);
        over.style.setProperty("--gy", `${(pos.y - overBox.top).toFixed(1)}px`);
      }
    }

    const elapsed = performance.now() - t0;
    stats.frames += 1;
    stats.totalMs += elapsed;
    stats.lastMs = elapsed;
    if (elapsed > stats.maxMs) stats.maxMs = elapsed;

    if (!done && over) {
      frame = requestAnimationFrame(tick);
    } else {
      lastTs = 0;
    }
  };

  const schedule = () => {
    if (!frame && target && over) {
      frame = requestAnimationFrame(tick);
    }
  };

  const updateStartParallax = (x: number, y: number) => {
    if (document.documentElement.dataset.motion !== "full") return;
    const start = document.querySelector<HTMLElement>(".start");
    if (!start) return;
    const r = start.getBoundingClientRect();
    if (r.width === 0 || r.height === 0) return;
    start.style.setProperty("--px", String(((x - r.left) / r.width) * 2 - 1));
    start.style.setProperty("--py", String(((y - r.top) / r.height) * 2 - 1));
  };

  const onPointerMove = (e: PointerEvent) => {
    if (e.pointerType === "touch") return;
    updateStartParallax(e.clientX, e.clientY);
    if (!isEnabled()) {
      clearAll(true);
      return;
    }
    const hit = resolveInteractive(e.target);
    setHovered(hit);
    if (!hit) {
      target = null;
      pos = null;
      lastTs = 0;
      return;
    }
    target = { x: e.clientX, y: e.clientY };
    if (!pos) pos = { x: e.clientX, y: e.clientY };
    schedule();
  };

  const onPointerDown = (e: PointerEvent) => {
    if (!isEnabled()) return;
    const hit = resolveInteractive(e.target);
    setHovered(hit);
    if (!hit) return;
    target = { x: e.clientX, y: e.clientY };
    pos = { x: e.clientX, y: e.clientY };
    schedule();
  };

  const onPointerUp = (e: PointerEvent) => {
    if (e.pointerType === "touch") clearAll();
  };

  const onLeaveOrBlur = () => clearAll(false);

  const markDirty = () => {
    boxDirty = true;
    overBox = null;
    if (over && !over.isConnected) {
      over = null;
    }
    if (target && over) schedule();
  };

  const observer = new MutationObserver(() => {
    boxDirty = true;
    if (over && !over.isConnected) {
      over = null;
      overBox = null;
    }
  });
  observer.observe(document.body, { childList: true, subtree: true });

  window.addEventListener("pointermove", onPointerMove, { passive: true });
  window.addEventListener("pointerdown", onPointerDown, { passive: true });
  window.addEventListener("pointerup", onPointerUp, { passive: true });
  document.documentElement.addEventListener("pointerleave", onLeaveOrBlur);
  window.addEventListener("blur", onLeaveOrBlur);
  window.addEventListener("scroll", markDirty, { capture: true, passive: true });
  window.addEventListener("resize", markDirty, { passive: true });
  window.addEventListener("transitionend", markDirty, { passive: true });
  window.addEventListener("animationend", markDirty, { passive: true });

  return () => {
    clearAll(true);
    observer.disconnect();
    window.removeEventListener("pointermove", onPointerMove);
    window.removeEventListener("pointerdown", onPointerDown);
    window.removeEventListener("pointerup", onPointerUp);
    document.documentElement.removeEventListener("pointerleave", onLeaveOrBlur);
    window.removeEventListener("blur", onLeaveOrBlur);
    window.removeEventListener("scroll", markDirty, true);
    window.removeEventListener("resize", markDirty);
    window.removeEventListener("transitionend", markDirty);
    window.removeEventListener("animationend", markDirty);
  };
}
