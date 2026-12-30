import { describe, expect, it, vi } from "vitest";
import { reactive, ref } from "vue";
import { defaultSimpleSetupDraft } from "./quick-setup-provider";

const invokeMock = vi.hoisted(() => vi.fn());

vi.mock("../../../services/tauri-api", () => ({
  invokeTauri: invokeMock,
}));

vi.mock("vue-i18n", () => ({
  useI18n: () => ({
    t: (key: string, params?: Record<string, unknown>) =>
      params ? `${key}:${JSON.stringify(params)}` : key,
  }),
}));

import { useQuickModelSetup } from "./use-quick-model-setup";

function setup() {
  const draft = reactive(defaultSimpleSetupDraft());
  draft.customBaseUrl = "https://api.example.com/v1";
  draft.apiKey = "sk-test";
  const errorText = ref("");
  const statusText = ref("");
  const hook = useQuickModelSetup({ draft, errorText, statusText });
  return { draft, errorText, statusText, hook };
}

describe("快速模型表单：获取并设置全部模型", () => {
  it("拉取后全部模型进候选，空槽位直接用列表首个模型设置好", async () => {
    invokeMock.mockResolvedValue(["auto/a", "auto/b", "auto/c"]);
    const { draft, errorText, statusText, hook } = setup();

    await hook.refreshCustomModels();

    expect(invokeMock).toHaveBeenCalledWith("refresh_models", expect.any(Object));
    expect(draft.customModelOptions).toEqual(["auto/a", "auto/b", "auto/c"]);
    expect(draft.models.quick.model).toBe("auto/a");
    expect(draft.models.expert.model).toBe("auto/a");
    expect(statusText.value).toContain("simpleSetup.refreshModelsDone");
    expect(errorText.value).toBe("");
  });

  it("已在列表里的选择保留，不在列表里的槽位改用列表首个模型", async () => {
    invokeMock.mockResolvedValue(["auto/a", "auto/b"]);
    const { draft, hook } = setup();
    draft.models.quick.model = "auto/b";
    draft.models.expert.model = "auto/legacy";

    await hook.refreshCustomModels();

    expect(draft.models.quick.model).toBe("auto/b");
    expect(draft.models.expert.model).toBe("auto/a");
  });

  it("拉取模型后自动识别模型能力并缓存进草稿", async () => {
    invokeMock.mockImplementation((command: string, args?: { input?: { model?: string } }) => {
      if (command === "refresh_models") return Promise.resolve(["auto/vision", "auto/text"]);
      if (command === "fetch_model_metadata") {
        const model = args?.input?.model;
        return Promise.resolve({
          found: true,
          enableImage: model === "auto/vision",
          enableAudio: false,
          enableVideo: false,
          enableTools: true,
          contextWindowTokens: model === "auto/vision" ? 128000 : 32000,
        });
      }
      return Promise.reject(new Error(`unexpected command: ${command}`));
    });
    const { draft, hook } = setup();

    await hook.refreshCustomModels();

    expect(draft.customModelCapabilities["auto/vision"]).toMatchObject({
      enableImage: true,
      enableTools: true,
      contextWindowTokens: 128000,
    });
    expect(draft.customModelCapabilities["auto/text"]).toMatchObject({
      enableImage: false,
      contextWindowTokens: 32000,
    });
  });

  it("拉取失败只报错，不清空原有选择", async () => {
    invokeMock.mockRejectedValue(new Error("请求失败"));
    const { draft, errorText, hook } = setup();
    draft.models.quick.model = "auto/keep";
    draft.models.expert.model = "auto/keep";

    await hook.refreshCustomModels();

    expect(errorText.value).toContain("simpleSetup.refreshModelsFailed");
    expect(draft.models.quick.model).toBe("auto/keep");
    expect(draft.models.expert.model).toBe("auto/keep");
  });

  it("未填 base_url 或 Key 时不发请求", async () => {
    const { draft, errorText, hook } = setup();
    draft.apiKey = "";

    await hook.refreshCustomModels();

    expect(invokeMock).not.toHaveBeenCalled();
    expect(errorText.value).toBe("simpleSetup.refreshModelsNeedKey");
  });
});
