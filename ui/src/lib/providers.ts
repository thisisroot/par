import type { AiProviderKind, AiProviderStatus } from "../../../protocol";

export const PROVIDER_LOOK: Record<AiProviderKind, { letter: string; hue: number; sat?: string }> = {
  claude: { letter: "C", hue: 16 },
  codex: { letter: "X", hue: 162, sat: "36%" },
  gemini: { letter: "G", hue: 218 },
  ollama: { letter: "O", hue: 220, sat: "10%" },
  api: { letter: "", hue: 262 }
};

export function providerState(p: AiProviderStatus): { label: string; color: string } {
  if (p.signedIn) return { label: "Ready", color: "var(--par-ok)" };
  if (p.id === "api") return { label: "Add key", color: "var(--par-ice)" };
  if (p.installed) return { label: "Sign in", color: "var(--par-warn)" };
  return { label: "Not found", color: "var(--par-text-3)" };
}
