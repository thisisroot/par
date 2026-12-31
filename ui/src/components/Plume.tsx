import { For, createUniqueId } from "solid-js";

const QUILLS = [-58, -45, -32, -19, -6, 7];
const QUILL = "M0 210C190 70 520 0 1010 96C860 214 420 300 0 210Z";

/** The sky and the big glass feathers. Used by the start canvas and onboarding. */
export function Plume() {
  const id = createUniqueId();
  return (
    <>
      <div class="sky" />
      <div class="plume" aria-hidden="true">
        <For each={QUILLS}>
          {(a, i) => (
            <div class="quill" style={{ "--a": `${a}deg`, "--i": i() }}>
              <svg width="1010" height="300" viewBox="0 0 1010 300" fill="none">
                <defs>
                  <linearGradient id={`${id}q${i()}`} x1="0" y1="0.6" x2="1" y2="0.2">
                    <stop offset="0" style={{ "stop-color": "var(--par-quill-fill-b)", "stop-opacity": "0.02" }} />
                    <stop
                      offset="0.55"
                      style={{
                        "stop-color": i() > 3 ? "var(--par-quill-fill-b)" : "var(--par-quill-fill-a)",
                        "stop-opacity": "var(--par-quill-fill-op-mid)"
                      }}
                    />
                    <stop
                      offset="1"
                      style={{
                        "stop-color": "var(--par-quill-fill-end)",
                        "stop-opacity": "var(--par-quill-fill-op-end)"
                      }}
                    />
                  </linearGradient>
                  <linearGradient id={`${id}r${i()}`} x1="0" y1="0" x2="1" y2="0">
                    <stop offset="0.15" style={{ "stop-color": "var(--par-quill-rim-end)", "stop-opacity": "0" }} />
                    <stop
                      offset="0.8"
                      style={{
                        "stop-color": i() > 3 ? "var(--par-quill-rim-b)" : "var(--par-quill-rim-a)",
                        "stop-opacity": "var(--par-quill-rim-op-mid)"
                      }}
                    />
                    <stop
                      offset="1"
                      style={{
                        "stop-color": "var(--par-quill-rim-end)",
                        "stop-opacity": "var(--par-quill-rim-op-end)"
                      }}
                    />
                  </linearGradient>
                </defs>
                <path d={QUILL} fill={`url(#${id}q${i()})`} stroke={`url(#${id}r${i()})`} stroke-width="1.2" />
              </svg>
            </div>
          )}
        </For>
      </div>
    </>
  );
}
