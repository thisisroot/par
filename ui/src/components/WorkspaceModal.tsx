import { For, Show, createEffect, createSignal } from "solid-js";
import type { Workspace } from "../../../protocol";
import { APP_COLOR_PRESETS } from "../lib/color";
import { WORKSPACE_ICON_IDS, WorkspaceIcon } from "../lib/workspaceIcons";
import { Segmented, Select } from "./ui/Controls";

interface WorkspaceModalProps {
  open: boolean;
  mode: "create" | "edit";
  workspace?: Workspace | null;
  workspaces: Workspace[];
  defaultTheme: "dark" | "light" | "system";
  onClose: () => void;
  onSaveCreate: (data: {
    name: string;
    icon: string;
    accent: string;
    theme: "dark" | "light" | "system";
    shareWithWorkspaceId: string | null;
  }) => void;
  onSaveEdit: (data: {
    id: string;
    name: string;
    icon: string;
    accent: string;
    theme: "dark" | "light" | "system";
  }) => void;
}

export function WorkspaceModal(props: WorkspaceModalProps) {
  const [name, setName] = createSignal("");
  const [icon, setIcon] = createSignal("briefcase");
  const [accent, setAccent] = createSignal("#7ce8c8");
  const [theme, setTheme] = createSignal<"dark" | "light" | "system">("dark");
  const [accountMode, setAccountMode] = createSignal<"separate" | "share">("separate");
  const [shareTarget, setShareTarget] = createSignal("personal");

  createEffect(() => {
    if (!props.open) return;
    if (props.mode === "edit" && props.workspace) {
      setName(props.workspace.name);
      setIcon(props.workspace.icon);
      setAccent(props.workspace.appearance.accent);
      setTheme(props.workspace.appearance.theme);
    } else {
      setName("");
      setIcon("briefcase");
      setAccent(APP_COLOR_PRESETS[2]?.hex ?? "#7de8b8");
      setTheme(props.defaultTheme);
      setAccountMode("separate");
      setShareTarget(props.workspaces[0]?.id ?? "personal");
    }
  });

  const submit = (e: Event) => {
    e.preventDefault();
    const trimmed = name().trim();
    if (!trimmed) return;
    if (props.mode === "edit" && props.workspace) {
      props.onSaveEdit({
        id: props.workspace.id,
        name: trimmed,
        icon: icon(),
        accent: accent(),
        theme: theme()
      });
    } else {
      props.onSaveCreate({
        name: trimmed,
        icon: icon(),
        accent: accent(),
        theme: theme(),
        shareWithWorkspaceId: accountMode() === "share" ? shareTarget() : null
      });
    }
    props.onClose();
  };

  return (
    <Show when={props.open}>
      <div
        class="ws-modal-backdrop"
        onClick={(e) => {
          if (e.target === e.currentTarget) props.onClose();
        }}
        onKeyDown={(e) => {
          if (e.key === "Escape") props.onClose();
        }}
      >
        <form class="ws-modal par-scroll" role="dialog" aria-modal="true" aria-label={props.mode === "create" ? "New workspace" : "Edit workspace"} onSubmit={submit}>
          <div class="flex items-center justify-between gap-2">
            <h2 class="font-display text-[17px] font-semibold">
              {props.mode === "create" ? "New workspace" : `Edit ${props.workspace?.name ?? "workspace"}`}
            </h2>
            <button type="button" class="btn-quiet hov press" onClick={props.onClose}>
              Cancel
            </button>
          </div>

          <label class="grid gap-1.5">
            <span class="text-[12px] font-medium text-par-text-2">Name</span>
            <input
              type="text"
              class="par-input"
              placeholder="Work, Research, Shopping…"
              value={name()}
              autofocus
              maxLength={40}
              onInput={(e) => setName(e.currentTarget.value)}
            />
          </label>

          <div class="grid gap-1.5">
            <span class="text-[12px] font-medium text-par-text-2">Icon</span>
            <div class="ws-icon-grid" role="radiogroup" aria-label="Workspace icon">
              <For each={WORKSPACE_ICON_IDS}>
                {(id) => (
                  <button
                    type="button"
                    role="radio"
                    aria-checked={icon() === id}
                    aria-label={id}
                    class="ws-icon-btn hov press"
                    data-active={icon() === id ? "" : undefined}
                    onClick={() => setIcon(id)}
                  >
                    <WorkspaceIcon name={id} size={15} />
                  </button>
                )}
              </For>
            </div>
          </div>

          <div class="grid gap-1.5">
            <span class="text-[12px] font-medium text-par-text-2">App color</span>
            <div class="ws-color-row">
              <For each={APP_COLOR_PRESETS}>
                {(preset) => (
                  <button
                    type="button"
                    class="ws-color-dot press"
                    style={{ background: preset.hex }}
                    title={preset.name}
                    aria-label={preset.name}
                    data-active={accent().toLowerCase() === preset.hex.toLowerCase() ? "" : undefined}
                    onClick={() => setAccent(preset.hex)}
                  />
                )}
              </For>
            </div>
          </div>

          <div class="flex items-center justify-between gap-2">
            <span class="text-[12px] font-medium text-par-text-2">Theme</span>
            <Segmented
              label="Workspace theme"
              value={theme()}
              options={[
                { value: "dark", label: "Dark" },
                { value: "light", label: "Light" },
                { value: "system", label: "Follow Windows" }
              ]}
              onChange={(v) => setTheme(v)}
            />
          </div>

          <Show when={props.mode === "create"}>
            <div class="grid gap-2">
              <span class="text-[12px] font-medium text-par-text-2">Accounts</span>
              <Segmented
                label="Workspace accounts"
                value={accountMode()}
                options={[
                  { value: "separate", label: "Separate accounts" },
                  { value: "share", label: "Share accounts with…" }
                ]}
                onChange={(v) => setAccountMode(v)}
              />
              <Show
                when={accountMode() === "share"}
                fallback={
                  <div class="text-[12px] text-par-text-2">
                    Sign in to different accounts here. This choice is fixed after creation.
                  </div>
                }
              >
                <div class="flex items-center justify-between gap-2">
                  <span class="text-[12px] text-par-text-2">Share with</span>
                  <Select
                    label="Share accounts with workspace"
                    value={shareTarget()}
                    options={props.workspaces.map((w) => ({ value: w.id, label: w.name }))}
                    onChange={(v) => setShareTarget(v)}
                  />
                </div>
                <div class="text-[11.5px] text-par-text-3">
                  This choice is fixed after creation.
                </div>
              </Show>
              <div class="ws-note">
                Separate accounts keep cookies and sign-ins apart, but this is not a locked or secret area. Anyone using this Windows account can open every workspace, and websites still see the same internet address.
              </div>
            </div>
          </Show>

          <div class="flex justify-end gap-2 pt-1">
            <button type="button" class="btn-quiet hov press" onClick={props.onClose}>
              Cancel
            </button>
            <button type="submit" class="btn-primary hov press" disabled={!name().trim()}>
              {props.mode === "create" ? "Create workspace" : "Save changes"}
            </button>
          </div>
        </form>
      </div>
    </Show>
  );
}

interface TextPromptModalProps {
  open: boolean;
  title: string;
  placeholder: string;
  initialValue: string;
  submitLabel?: string;
  onClose: () => void;
  onSubmit: (value: string) => void;
}

export function TextPromptModal(props: TextPromptModalProps) {
  const [val, setVal] = createSignal("");

  createEffect(() => {
    if (props.open) setVal(props.initialValue);
  });

  return (
    <Show when={props.open}>
      <div
        class="ws-modal-backdrop"
        onClick={(e) => {
          if (e.target === e.currentTarget) props.onClose();
        }}
        onKeyDown={(e) => {
          if (e.key === "Escape") props.onClose();
        }}
      >
        <form
          class="ws-modal"
          style={{ width: "min(360px, 100%)" }}
          role="dialog"
          aria-modal="true"
          aria-label={props.title}
          onSubmit={(e) => {
            e.preventDefault();
            const trimmed = val().trim();
            if (!trimmed) return;
            props.onSubmit(trimmed);
            props.onClose();
          }}
        >
          <h2 class="font-display text-[16px] font-semibold">{props.title}</h2>
          <input
            type="text"
            class="par-input"
            placeholder={props.placeholder}
            value={val()}
            autofocus
            maxLength={60}
            onInput={(e) => setVal(e.currentTarget.value)}
          />
          <div class="flex justify-end gap-2">
            <button type="button" class="btn-quiet hov press" onClick={props.onClose}>
              Cancel
            </button>
            <button type="submit" class="btn-primary hov press" disabled={!val().trim()}>
              {props.submitLabel ?? "Save"}
            </button>
          </div>
        </form>
      </div>
    </Show>
  );
}
