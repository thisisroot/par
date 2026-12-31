import { Download, FolderOpen, Settings } from "lucide-solid";
import { openDataFolder } from "../lib/bridge";
import { ParMark } from "./ParMark";

export function DownloadsPlaceholder(props: {
  downloadFolder: string;
  onOpenSettings: () => void;
}) {
  return (
    <div class="flex h-full flex-col items-center justify-center gap-4 p-8 text-center">
      <ParMark size={42} />
      <h1 class="font-display text-[22px] font-semibold">Downloads</h1>
      <p class="max-w-md text-[13.5px] text-par-text-2">
        Nothing downloaded yet. The live WebView2 download engine with pause, resume, progress ring, and history lands in Step 3.
      </p>
      <div class="flex items-center gap-2">
        <button
          type="button"
          class="btn-quiet glass rim hov press"
          onClick={() => void openDataFolder(props.downloadFolder)}
        >
          <FolderOpen size={14} />
          <span>Open downloads folder</span>
        </button>
        <button type="button" class="btn-quiet glass rim hov press" onClick={props.onOpenSettings}>
          <Settings size={14} />
          <span>Download settings</span>
        </button>
      </div>
      <div class="text-[11.5px] text-par-text-3 flex items-center gap-1.5">
        <Download size={12} />
        <span>Shortcut: Ctrl+J</span>
      </div>
    </div>
  );
}
