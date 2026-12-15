// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from "vitest";
import {
  SIMPLE_MODEL_CARDS,
  SIMPLE_SETUP_DRAFT_KEY,
  defaultSimpleSetupDraft,
  loadSimpleSetupDraft,
} from "./use-simple-setup";

afterEach(() => {
  localStorage.clear();
});

describe("快速设置草稿", () => {
  it("默认就是自定义供应商：base_url 与模型都留空，只有快速和默认两个槽位", () => {
    const draft = defaultSimpleSetupDraft();
    expect(draft.customBaseUrl).toBe("");
    expect(draft.customRequestFormat).toBe("auto");
    expect(draft.models.quick.model).toBe("");
    expect(draft.models.expert.model).toBe("");
    expect(SIMPLE_MODEL_CARDS).toEqual(["quick", "expert"]);
    expect(Object.keys(draft.models)).toEqual(["quick", "expert"]);
    expect("providerId" in draft).toBe(false);
  });

  it("读取旧草稿时保留用户填过的地址，但不再带回多模态槽位", () => {
    localStorage.setItem(SIMPLE_SETUP_DRAFT_KEY, JSON.stringify({
      providerId: "deepseek",
      customBaseUrl: "https://api.example.com/v1",
      customRequestFormat: "openai",
      models: {
        quick: { model: "fast-model" },
        expert: { model: "main-model" },
        vision: { model: "vision-model" },
      },
    }));
    const draft = loadSimpleSetupDraft();
    expect(draft).not.toBeNull();
    expect(draft!.customBaseUrl).toBe("https://api.example.com/v1");
    expect(draft!.customRequestFormat).toBe("openai");
    expect(draft!.models.quick.model).toBe("fast-model");
    expect(draft!.models.expert.model).toBe("main-model");
    expect("vision" in draft!.models).toBe(false);
  });
});
