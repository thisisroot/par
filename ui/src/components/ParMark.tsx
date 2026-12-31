import { For, createUniqueId } from "solid-js";

/** One feather, pointing right from the pivot at 0,0. The mark is three of these around one shoulder. */
const FEATHER = "M0 0C4.6-5.4 14.6-7 25-1.6C18.4 2.2 8 2.8 0 0Z";
const BLADES = [
  { a: -55, s: 1.16 },
  { a: -27, s: 1.02 },
  { a: 1, s: 0.8 }
];

interface ParMarkProps {
  size?: number;
  tone?: "ice" | "dawn" | "mono";
  unfold?: boolean;
}

export function ParMark(props: ParMarkProps) {
  const id = createUniqueId();
  const isDawn = () => props.tone === "dawn";
  return (
    <svg
      class="mark"
      width={props.size ?? 20}
      height={props.size ?? 20}
      viewBox="0 0 32 32"
      aria-hidden="true"
      data-unfold={props.unfold ? "" : undefined}
    >
      <defs>
        <linearGradient id={id} x1="1" y1="0" x2="0" y2="0">
          <stop offset="0" style={{ "stop-color": isDawn() ? "var(--par-mark-dawn-0)" : "var(--par-mark-ice-0)" }} />
          <stop offset="0.5" style={{ "stop-color": isDawn() ? "var(--par-mark-dawn-1)" : "var(--par-mark-ice-1)" }} />
          <stop offset="1" style={{ "stop-color": isDawn() ? "var(--par-mark-dawn-2)" : "var(--par-mark-ice-2)" }} />
        </linearGradient>
      </defs>
      <g transform="translate(3 27.4)">
        <For each={BLADES}>
          {(b, i) => (
            <g class="blade" style={{ "--a": `${b.a}deg`, "--i": i() }}>
              <path
                d={FEATHER}
                transform={`scale(${b.s})`}
                fill={props.tone === "mono" ? "currentColor" : `url(#${id})`}
                opacity={1 - i() * 0.1}
              />
            </g>
          )}
        </For>
      </g>
    </svg>
  );
}
