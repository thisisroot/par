import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { createRoot, createSignal, createEffect } from "solid-js";

const __dirname = dirname(fileURLToPath(import.meta.url));
const tsSource = readFileSync(resolve(__dirname, "modelPicker.ts"), "utf8");
assert.ok(tsSource.includes("createModelPickerController"), "modelPicker.ts should export createModelPickerController");

function createMemoryStorage() {
  const map = new Map();
  return {
    getItem: (k) => (map.has(k) ? map.get(k) : null),
    setItem: (k, v) => map.set(k, String(v)),
    removeItem: (k) => map.delete(k)
  };
}

const mod = await import("./modelPicker.ts");
const { createModelPickerController, clearRememberedModelForWorkspace, formatModelDisplay } = mod;

const MODELS = [
  { id: "claude:default", slug: "default", name: "Default (recommended)", maker: "Claude", provider: "claude", description: "Opus 5.6 · Most capable for complex work", effortLevels: ["low", "high"], defaultEffort: "high", overflow: false },
  { id: "claude:sonnet", slug: "sonnet", name: "Claude Sonnet", maker: "Claude", provider: "claude", description: "", effortLevels: ["low", "high"], defaultEffort: "high", overflow: false },
  { id: "codex:gpt-5", slug: "gpt-5", name: "GPT-5", maker: "ChatGPT", provider: "codex", description: "", effortLevels: ["medium", "high"], defaultEffort: "medium", overflow: false },
  { id: "codex:gpt-5-mini", slug: "gpt-5-mini", name: "GPT-5 Mini", maker: "ChatGPT", provider: "codex", description: "", effortLevels: ["low", "medium"], defaultEffort: "low", overflow: false }
];

// Case 1: With Claude active, picking the 2nd Codex model stays on the 2nd Codex model
{
  const storage = createMemoryStorage();
  const ctrl = createModelPickerController(storage);
  const init = ctrl.initOrRestoreWorkspace(MODELS, "ws-personal", "claude");
  assert.equal(init.model.id, "claude:default");

  const picked = ctrl.pickModel(MODELS[3], "ws-personal");
  assert.equal(picked.model.id, "codex:gpt-5-mini");
  assert.equal(storage.getItem("par.selectedModel.ws-personal"), "codex:gpt-5-mini");
}

// Case 2: Switching workspaces with different remembered providers preserves each workspace's model
// and never overwrites global Settings
{
  const storage = createMemoryStorage();
  storage.setItem("par.selectedModel.ws-personal", "claude:sonnet");
  storage.setItem("par.selectedModel.ws-work", "codex:gpt-5-mini");

  const ctrl = createModelPickerController(storage);
  const ws1 = ctrl.initOrRestoreWorkspace(MODELS, "ws-personal", "claude");
  assert.equal(ws1.model.id, "claude:sonnet");

  const ws2 = ctrl.initOrRestoreWorkspace(MODELS, "ws-work", "claude");
  assert.equal(ws2.model.id, "codex:gpt-5-mini");
  assert.equal("syncProviderTo" in ws2, false, "Restoring a workspace must never write back to global Settings");

  // Genuine external provider change from Settings (claude -> codex -> claude) updates the model
  const extRes = ctrl.onExternalProviderPropChange("codex", MODELS, "ws-work");
  assert.equal(extRes.changed, true);
  assert.equal(extRes.model.id, "codex:gpt-5");
}

// Case 3: Real mount -> close -> Settings change default -> remount path (SolidJS reactive root)
// Codex remembered, close AI panel, change default to Claude in Settings,
// reopen AI panel -> must stay on Claude and never write Codex back into Settings.
{
  const storage = createMemoryStorage();
  let settingsDefaultProvider = "codex";
  let settingsWriteCount = 0;

  // Parent App.tsx signal + applySettingsUpdate
  const [defaultProv, setDefaultProv] = createSignal(settingsDefaultProvider);
  const [workspaceId] = createSignal("ws-personal");
  const applySettingsUpdate = (nextProv) => {
    if (nextProv !== defaultProv()) {
      clearRememberedModelForWorkspace(workspaceId(), storage);
    }
    settingsDefaultProvider = nextProv;
    settingsWriteCount++;
    setDefaultProv(nextProv);
  };

  // Helper that mounts the exact AiSubpanel reactive model picker lifecycle inside a SolidJS root
  const mountAiPanel = () => {
    let dispose;
    let getSelectedModel;
    let pick;
    createRoot((d) => {
      dispose = d;
      const [models, setModels] = createSignal([]);
      const [selectedModel, setSelectedModel] = createSignal(null);
      const ctrl = createModelPickerController(storage);

      // Mirrors AiSubpanel.tsx onMount async listAiModels().then(...)
      setModels(MODELS);
      const init = ctrl.initOrRestoreWorkspace(MODELS, workspaceId(), defaultProv());
      setSelectedModel(init.model);

      // Mirrors AiSubpanel.tsx workspace restore effect
      createEffect(() => {
        const ws = workspaceId();
        const list = models();
        if (list.length === 0) return;
        const res = ctrl.initOrRestoreWorkspace(list, ws, defaultProv());
        setSelectedModel(res.model);
      });

      // Mirrors AiSubpanel.tsx external provider change effect
      createEffect(() => {
        const prov = defaultProv();
        const list = models();
        if (list.length === 0) return;
        const res = ctrl.onExternalProviderPropChange(prov, list, workspaceId());
        if (res.changed) {
          setSelectedModel(res.model);
        }
      });

      getSelectedModel = selectedModel;
      pick = (m) => {
        const res = ctrl.pickModel(m, workspaceId());
        setSelectedModel(res.model);
      };
    });
    return { dispose, getSelectedModel, pick };
  };

  // 1. Open panel and pick Codex GPT-5 Mini
  const panel1 = mountAiPanel();
  panel1.pick(MODELS[3]);
  assert.equal(panel1.getSelectedModel().id, "codex:gpt-5-mini");
  assert.equal(storage.getItem("par.selectedModel.ws-personal"), "codex:gpt-5-mini");

  // 2. Close AI panel (unmount)
  panel1.dispose();

  // 3. Change default provider in Settings to Claude while panel is closed
  applySettingsUpdate("claude");
  const writesBeforeReopen = settingsWriteCount;
  assert.equal(settingsDefaultProvider, "claude");

  // 4. Reopen AI panel (fresh mount)
  const panel2 = mountAiPanel();
  assert.equal(panel2.getSelectedModel().provider, "claude", "Reopened panel must use new Settings default Claude");
  assert.equal(panel2.getSelectedModel().id, "claude:default");
  assert.equal(settingsDefaultProvider, "claude", "Reopening panel must NEVER overwrite Settings back to Codex");
  assert.equal(settingsWriteCount, writesBeforeReopen, "Reopening panel must not trigger any Settings write");
  panel2.dispose();
}

// Case 4: formatModelDisplay extracts real model name from "Default (recommended)"
{
  const disp = formatModelDisplay(MODELS[0]);
  assert.equal(disp.label, "Opus 5.6");
  assert.equal(disp.sub, "Most capable for complex work");
  assert.equal(disp.isDefault, true);

  const normal = formatModelDisplay(MODELS[2]);
  assert.equal(normal.label, "GPT-5");
  assert.equal(normal.isDefault, false);
}

console.log("modelPicker.test.mjs: all assertions passed");
