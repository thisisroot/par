import { createEffect, createSignal, on, onCleanup, type Accessor } from "solid-js";
import type { MotionPreset } from "../../../protocol";

/** Exit time per preset, in ms. Must match --dur-exit in tokens.css. */
export const EXIT_MS: Record<MotionPreset, number> = { full: 220, balanced: 150, minimal: 0 };

const MOTION_KEY = "par.motion.v1";

/** Saved choice first, then the Windows "Animation effects" setting. */
export function initialMotion(): MotionPreset {
  const saved = localStorage.getItem(MOTION_KEY);
  if (saved === "full" || saved === "balanced" || saved === "minimal") return saved;
  return matchMedia("(prefers-reduced-motion: reduce)").matches ? "minimal" : "full";
}

export function applyMotion(preset: MotionPreset) {
  document.documentElement.dataset.motion = preset;
  localStorage.setItem(MOTION_KEY, preset);
}

/**
 * Keeps a surface in the layout until its exit animation has ended.
 * Opening: laid out at once, then animated. Closing: animated, then removed.
 * So the native page is resized exactly once per change, never per frame.
 */
export function createPresence(open: Accessor<boolean>, exitMs: Accessor<number>) {
  const [laid, setLaid] = createSignal(open());
  const [phase, setPhase] = createSignal<"open" | "closing">("open");
  let timer: ReturnType<typeof setTimeout> | undefined;
  createEffect(
    on(open, (isOpen) => {
      clearTimeout(timer);
      if (isOpen) {
        setPhase("open");
        setLaid(true);
      } else if (laid()) {
        setPhase("closing");
        timer = setTimeout(() => setLaid(false), exitMs());
      }
    })
  );
  onCleanup(() => clearTimeout(timer));
  return { laid, phase };
}
