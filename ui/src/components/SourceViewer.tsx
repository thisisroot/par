import { createMemo, createSignal } from "solid-js";
import { Check, Code2, Copy } from "lucide-solid";

interface SourceViewerProps {
  url: string;
  html: string;
  onCopy: (text: string) => void;
}

export function SourceViewer(props: SourceViewerProps) {
  const [copied, setCopied] = createSignal(false);
  const lineCount = createMemo(() => (props.html ? props.html.split("\n").length : 0));

  const handleCopy = () => {
    props.onCopy(props.html);
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1800);
  };

  return (
    <div class="par-source-viewer">
      <div class="par-source-bar glass rim">
        <div class="flex items-center gap-2 min-w-0">
          <Code2 size={15} class="text-par-ice flex-none" />
          <span class="truncate text-[13px] font-medium text-par-text">
            Page source (as shown now): {props.url}
          </span>
          <span class="text-[11.5px] text-par-text-3 flex-none">
            {lineCount().toLocaleString()} lines
          </span>
        </div>
        <button
          type="button"
          class="btn-quiet hov press"
          style={{ height: "28px", padding: "0 10px", "font-size": "12px" }}
          onClick={handleCopy}
        >
          {copied() ? <Check size={13} /> : <Copy size={13} />}
          <span>{copied() ? "Copied" : "Copy source"}</span>
        </button>
      </div>
      <pre class="par-source-pre par-scroll">{props.html}</pre>
    </div>
  );
}
