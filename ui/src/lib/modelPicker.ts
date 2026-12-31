import type { AiModelEntry, AiProviderKind } from "../../../protocol";

export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

export interface ModelPickerState {
  selectedModel: AiModelEntry | null;
  selectedEffort: string;
  lastSyncedProvider: AiProviderKind | null;
  lastPropProvider: AiProviderKind | null;
}

export function resolveEffortForModel(m: AiModelEntry | null, storage?: StorageLike): string {
  if (!m || m.effortLevels.length === 0) return "";
  try {
    const saved = storage?.getItem(`par.effort.${m.id}`);
    if (saved && m.effortLevels.includes(saved)) return saved;
  } catch {
    // ignore storage errors
  }
  return m.defaultEffort ?? m.effortLevels[0];
}

export function clearRememberedModelForWorkspace(
  workspaceId: string,
  storage?: StorageLike
): void {
  if (!storage) return;
  try {
    storage.removeItem(`par.selectedModel.${workspaceId}`);
    storage.removeItem("par.selectedModel");
  } catch {
    // ignore storage errors
  }
}

export function formatModelDisplay(m: AiModelEntry): {
  label: string;
  sub: string;
  isDefault: boolean;
} {
  const isDefault = Boolean(
    m.isDefault ||
      m.slug.toLowerCase() === "default" ||
      m.name.trim().toLowerCase().startsWith("default")
  );
  if (!isDefault) {
    return { label: m.name, sub: m.description ?? "", isDefault: false };
  }
  if (!m.name.trim().toLowerCase().startsWith("default")) {
    return { label: m.name, sub: m.description ?? "", isDefault: true };
  }
  const desc = (m.description ?? "").trim();
  for (const sep of [" · ", " — ", " - ", " | ", "·", "—"]) {
    const idx = desc.indexOf(sep);
    if (idx > 0) {
      const head = desc.slice(0, idx).trim();
      const tail = desc.slice(idx + sep.length).trim();
      if (head && head.length <= 40) {
        return { label: head, sub: tail, isDefault: true };
      }
    }
  }
  if (desc && desc.length <= 40) {
    return { label: desc, sub: "", isDefault: true };
  }
  return { label: m.name, sub: desc, isDefault: true };
}

export function persistModelChoice(
  workspaceId: string,
  m: AiModelEntry | null,
  storage?: StorageLike
): void {
  if (!storage) return;
  try {
    const wsKey = `par.selectedModel.${workspaceId}`;
    if (m) {
      storage.setItem(wsKey, m.id);
      storage.setItem("par.selectedModel", m.id);
    } else {
      storage.removeItem(wsKey);
    }
  } catch {
    // ignore storage errors
  }
}

export function restoreModelForWorkspace(
  list: AiModelEntry[],
  workspaceId: string,
  fallbackProvider: AiProviderKind,
  storage?: StorageLike
): { model: AiModelEntry | null; effort: string } {
  if (list.length === 0) return { model: null, effort: "" };
  let savedId: string | null = null;
  try {
    savedId =
      storage?.getItem(`par.selectedModel.${workspaceId}`) ??
      storage?.getItem("par.selectedModel") ??
      null;
  } catch {
    savedId = null;
  }
  const found =
    (savedId ? list.find((m) => m.id === savedId) : undefined) ??
    list.find((m) => m.provider === fallbackProvider) ??
    list[0] ??
    null;
  return {
    model: found,
    effort: resolveEffortForModel(found, storage)
  };
}

/**
 * Pure state machine for the AI model picker.
 * The selected model is the single source of truth; the provider is derived from it.
 * Restoring a workspace's model never mutates global Settings; deliberate default provider
 * changes in Settings clear the current workspace's remembered model so Settings wins.
 */
export function createModelPickerController(storage?: StorageLike) {
  let state: ModelPickerState = {
    selectedModel: null,
    selectedEffort: "",
    lastSyncedProvider: null,
    lastPropProvider: null
  };

  return {
    getState: () => state,

    initOrRestoreWorkspace(
      list: AiModelEntry[],
      workspaceId: string,
      currentPropProvider: AiProviderKind
    ): { model: AiModelEntry | null; effort: string } {
      const { model, effort } = restoreModelForWorkspace(
        list,
        workspaceId,
        currentPropProvider,
        storage
      );
      state = {
        selectedModel: model,
        selectedEffort: effort,
        lastSyncedProvider: model ? model.provider : currentPropProvider,
        lastPropProvider: currentPropProvider
      };
      return { model, effort };
    },

    pickModel(
      model: AiModelEntry,
      workspaceId: string
    ): { model: AiModelEntry; effort: string } {
      const effort = resolveEffortForModel(model, storage);
      persistModelChoice(workspaceId, model, storage);
      state = {
        ...state,
        selectedModel: model,
        selectedEffort: effort,
        lastSyncedProvider: model.provider
      };
      return { model, effort };
    },

    onExternalProviderPropChange(
      incomingProvider: AiProviderKind,
      list: AiModelEntry[],
      workspaceId: string,
      force = false
    ): { changed: boolean; model: AiModelEntry | null; effort: string } {
      const prevProp = state.lastPropProvider;
      state = { ...state, lastPropProvider: incomingProvider };
      // Ignore initial mount or no-op prop updates unless explicitly forced by a Settings default change
      if (!force && (prevProp === null || incomingProvider === prevProp)) {
        return { changed: false, model: state.selectedModel, effort: state.selectedEffort };
      }
      const matching = list.find((m) => m.provider === incomingProvider) ?? null;
      const effort = resolveEffortForModel(matching, storage);
      persistModelChoice(workspaceId, matching, storage);
      state = {
        selectedModel: matching,
        selectedEffort: effort,
        lastSyncedProvider: incomingProvider,
        lastPropProvider: incomingProvider
      };
      return { changed: true, model: matching, effort };
    }
  };
}
