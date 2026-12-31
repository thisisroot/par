import type { ParPageAction } from "../../protocol";

export interface PageSnapshot {
  url: string;
  title: string;
  textExcerpt: string;
  formsCount: number;
  linksCount: number;
}

/**
 * Generates a self-contained read-only DOM snapshot script for injection into a tab webview.
 * Always runs without mutating the page.
 */
export function buildReadDomScript(maxChars = 16000): string {
  return `(() => {
    const text = (document.body?.innerText || "").replace(/\\s+/g, " ").trim().slice(0, ${maxChars});
    return {
      url: location.href,
      title: document.title,
      textExcerpt: text,
      formsCount: document.forms.length,
      linksCount: document.links.length
    };
  })();`;
}

/**
 * Generates a temporary GPU-friendly highlight glow over a target selector.
 */
export function buildHighlightScript(selector: string): string {
  const escaped = JSON.stringify(selector);
  return `(() => {
    const el = document.querySelector(${escaped});
    if (!el) return false;
    el.scrollIntoView({ behavior: "smooth", block: "center" });
    const prev = el.style.outline;
    el.style.outline = "2px solid #7dd3fc";
    el.style.outlineOffset = "3px";
    setTimeout(() => { el.style.outline = prev; }, 2200);
    return true;
  })();`;
}

/**
 * Guard: every mutating page action must be explicitly confirmed by the user in the UI bar.
 */
export function validateConfirmedAction(action: ParPageAction, userConfirmed: boolean): void {
  if (action.requiresConfirmation && !userConfirmed) {
    throw new Error(`Blocked unconfirmed page action: ${action.summary}`);
  }
}