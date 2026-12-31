import { Show } from "solid-js";
import { siteHue, siteLetter } from "../lib/site";

export function SiteTile(props: { url: string; faviconUrl?: string | null; size?: "sm" | "md" }) {
  return (
    <Show
      when={props.faviconUrl}
      fallback={
        <span
          class="fav"
          data-size={props.size ?? "sm"}
          style={{ "--h": siteHue(props.url) }}
          aria-hidden="true"
        >
          {siteLetter(props.url)}
        </span>
      }
    >
      {(src) => (
        <img
          src={src()}
          alt=""
          aria-hidden="true"
          class="fav-img"
          data-size={props.size ?? "sm"}
          draggable={false}
        />
      )}
    </Show>
  );
}
