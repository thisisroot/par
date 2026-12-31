import { Show } from "solid-js";
import { KeyRound } from "lucide-solid";
import type { AiProviderKind } from "../../../protocol";
import { PROVIDER_LOOK } from "../lib/providers";

export function ProviderGlyph(props: { id: AiProviderKind; large?: boolean }) {
  const look = () => PROVIDER_LOOK[props.id];
  return (
    <span class="glyph" classList={{ lg: props.large }} style={{ "--h": look().hue, "--s": look().sat }} aria-hidden="true">
      <Show when={props.id === "api"} fallback={look().letter}>
        <KeyRound size={props.large ? 17 : 12} />
      </Show>
    </span>
  );
}
