// @vitest-environment happy-dom
import { expect, it, vi } from "vitest";
import { createApp, nextTick, reactive, ref } from "vue";
import { i18n } from "../../../../i18n";
import { useConfigRuntime } from "../../composables/use-config-runtime";
import ApiTab from "./ApiTab.vue";

vi.mock("../../../../services/tauri-api", async (load) => ({
  ...await load<typeof import("../../../../services/tauri-api")>(),
  listClientUserAgents: async () => [],
  canUseTransportGenaiChatAdapters: () => false,
  invokeTauri: async (command: string, args: { input?: { model: string } }) =>
    command === "refresh_models" ? [" google/models/vision ", "unknown", "unknown"] :
    command === "fetch_model_metadata" && args.input?.model === "google/models/vision"
      ? { found: true, enableImage: true, enableAudio: true, enableVideo: true, enableTools: false, contextWindowTokens: 128000 }
      : { found: false },
}));

it("供应商详情刷新补齐默认卡片，批量建卡后立即保存也能写入能力", async () => {
  const model = "google/models/vision";
  const provider = reactive({ id: "p", name: "Provider", requestFormat: "openai", baseUrl: "https://example.org", apiKeys: ["test-key"], cachedModelOptions: [], models: [{ model, contextWindowTokens: 256000, enableImage: false, enableTools: true }] });
  const { refreshModels } = useConfigRuntime({
    selectedApiProvider: ref(provider), modelRefreshError: ref(""), refreshingModels: ref(false),
    setStatus: vi.fn(), t: (key: string) => key,
  } as unknown as Parameters<typeof useConfigRuntime>[0]);
  let refreshed: Promise<void> | undefined;
  const app = createApp(ApiTab, {
    config: { apiProviders: [provider], apiConfigs: [], expertApiConfigId: `p::${model}` },
    baseUrlReference: "", refreshingModels: false, modelOptions: [], modelRefreshOk: false, modelRefreshError: "", configDirty: false, savingConfig: false,
    saveApiConfigAction: () => true, restoreApiConfigAction: () => true, normalizeApiBindingsAction: vi.fn(), lastSavedConfigJson: "", setStatusAction: vi.fn(),
    onRefreshModels: (...args: Parameters<typeof refreshModels>) => {
      refreshed = refreshModels(...args);
    },
  });
  app.use(i18n);
  const root = document.createElement("div");
  const vm = app.mount(root).$ as unknown as { setupState: { enterProvider(id: string): void; handleSaveApiConfig(): Promise<boolean> } };
  try {
    vm.setupState.enterProvider("p");
    await nextTick();
    await vi.waitFor(() => expect(root.textContent).toContain(i18n.global.t("config.api.modelCards")));
    for (const key of ["refreshModels", "fetchAndSetAllModels"]) {
      const label = i18n.global.t(`config.api.${key}`);
      const button = Array.from(root.querySelectorAll("button")).find((b) => b.title === label || b.textContent.trim() === label);
      expect(button, label).toBeDefined();
      refreshed = undefined;
      button!.click();
      expect(refreshed).toBeDefined();
      await refreshed;
      await vm.setupState.handleSaveApiConfig();
      await nextTick();
      expect(root.textContent).toContain("128K");
      for (const badge of ["capImage", "capAudio", "capVideo"]) {
        expect(root.textContent).toContain(i18n.global.t(`config.api.${badge}`));
      }
      expect(provider.models).toHaveLength(key === "refreshModels" ? 1 : 2);
      expect(provider.models[0]).toMatchObject({ model, enableImage: true, enableAudio: true, enableVideo: true, enableTools: false, contextWindowTokens: 128000 });
    }
  } finally { app.unmount(); }
});
