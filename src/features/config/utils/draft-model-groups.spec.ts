import { describe, expect, it } from "vitest";
import type { ApiModelConfigItem, ApiProviderConfigItem } from "../../../types/app";
import {
  buildDraftGroups,
  createDraftGroupUid,
  draftModelsFromGroups,
  isModelDeprecated,
  modelNameOf,
  normalizedReasoningEfforts,
} from "./draft-model-groups";

function createModel(overrides: Partial<ApiModelConfigItem> & { model: string }): ApiModelConfigItem {
  return {
    displayName: "",
    deprecated: false,
    enableImage: false,
    enableAudio: false,
    enableVideo: false,
    enableTools: true,
    reasoningEfforts: ["default"],
    temperature: 1,
    customTemperatureEnabled: false,
    contextWindowTokens: 128_000,
    customMaxOutputTokensEnabled: false,
    maxOutputTokens: 4096,
    ...overrides,
  };
}

function createProvider(models: ApiModelConfigItem[]): ApiProviderConfigItem {
  return {
    id: "provider-1",
    name: "测试供应商",
    requestFormat: "openai",
    enableText: true,
    enableImage: false,
    enableAudio: false,
    enableTools: true,
    baseUrl: "https://api.example.com",
    apiKeys: [],
    cachedModelOptions: [],
    models,
  };
}

describe("draft-model-groups 聚合", () => {
  it("一条模型一条草稿组，思考等级是这条配置自己的列表字段", () => {
    const provider = createProvider([
      createModel({ model: "gpt-4o", reasoningEfforts: ["default", "low", "high"] }),
      createModel({ model: "claude-5-sonnet", reasoningEfforts: ["default"] }),
    ]);

    const groups = buildDraftGroups(provider);

    expect(groups).toHaveLength(2);
    expect(groups.map((group) => group.primary.model)).toEqual(["gpt-4o", "claude-5-sonnet"]);
    expect(groups[0].primary.reasoningEfforts).toEqual(["default", "low", "high"]);
    expect(groups[1].primary.reasoningEfforts).toEqual(["default"]);
  });

  it("草稿组不与 provider 共享对象：编辑草稿不污染 config", () => {
    const provider = createProvider([createModel({ model: "gpt-4o", contextWindowTokens: 128_000 })]);
    const groups = buildDraftGroups(provider);

    groups[0].primary.contextWindowTokens = 256_000;

    expect(provider.models[0].contextWindowTokens).toBe(128_000);
  });

  it("组 uid 两两不同：模型名会随输入变化，不能拿名字做渲染键", () => {
    const provider = createProvider([
      createModel({ model: "gpt-4o" }),
      createModel({ model: "gpt-4o", contextWindowTokens: 256_000 }),
    ]);

    const groups = buildDraftGroups(provider);

    expect(groups).toHaveLength(2);
    expect(groups[0].uid).not.toBe(groups[1].uid);
    expect(new Set(Array.from({ length: 20 }, () => createDraftGroupUid())).size).toBe(20);
  });

  it("deprecated 的模型不进草稿组（弃用 = 隐藏）", () => {
    const provider = createProvider([
      createModel({ model: "gpt-4o" }),
      createModel({ model: "gpt-gone", deprecated: true }),
    ]);

    const groups = buildDraftGroups(provider);

    expect(groups.map((group) => group.primary.model)).toEqual(["gpt-4o"]);
  });

  it("没有供应商或没有模型时返回空列表", () => {
    expect(buildDraftGroups(null)).toEqual([]);
    expect(buildDraftGroups(undefined)).toEqual([]);
    expect(buildDraftGroups(createProvider([]))).toEqual([]);
  });
});

describe("draft-model-groups 回写", () => {
  it("草稿组 → 模型列表：每条组一条模型，等级只 trim 不改写大小写", () => {
    const provider = createProvider([]);
    const groups = [
      { uid: "draft-model-1", primary: createModel({ model: "gpt-4o", reasoningEfforts: ["HIGH", " low ", "high"] }) },
      { uid: "draft-model-2", primary: createModel({ model: "claude-5-sonnet", reasoningEfforts: [] }) },
    ];

    const models = draftModelsFromGroups(provider, groups);

    expect(models).toHaveLength(2);
    expect(models.map((model) => model.model)).toEqual(["gpt-4o", "claude-5-sonnet"]);
    expect(models[0].reasoningEfforts).toEqual(["HIGH", "low", "high"]);
    expect(models[1].reasoningEfforts).toEqual(["default"]);
    expect(models.every((model) => model.deprecated === false)).toBe(true);
  });

  it("provider 里弃用的模型原样保留在结果末尾，不被草稿覆盖掉", () => {
    const provider = createProvider([
      createModel({ model: "gpt-live" }),
      createModel({ model: "gpt-gone", reasoningEfforts: ["high"], deprecated: true }),
    ]);
    const groups = buildDraftGroups(provider);

    const models = draftModelsFromGroups(provider, groups);

    expect(models.map((model) => model.model)).toEqual(["gpt-live", "gpt-gone"]);
    expect(models[1]).toEqual(provider.models[1]);
  });

  it("草稿为空时只剩弃用项；没有 provider 时返回空", () => {
    const provider = createProvider([createModel({ model: "gpt-gone", deprecated: true })]);

    expect(draftModelsFromGroups(provider, [])).toHaveLength(1);
    expect(draftModelsFromGroups(null, [])).toEqual([]);
  });

  it("草稿里同名启用项只留第一条：磁盘按模型名做键，重名会互相覆盖", () => {
    const provider = createProvider([]);
    const groups = [
      { uid: "draft-model-1", primary: createModel({ model: "gpt-4o", contextWindowTokens: 128_000 }) },
      { uid: "draft-model-2", primary: createModel({ model: "gpt-4o", contextWindowTokens: 256_000 }) },
    ];

    const models = draftModelsFromGroups(provider, groups);

    expect(models).toHaveLength(1);
    expect(models[0].contextWindowTokens).toBe(128_000);
  });

  it("草稿模型名与弃用项同名时等于复活：不再追加弃用副本", () => {
    const provider = createProvider([
      createModel({ model: "gpt-live" }),
      createModel({ model: "gpt-gone", reasoningEfforts: ["high"], deprecated: true }),
    ]);
    const groups = [
      { uid: "draft-model-1", primary: createModel({ model: "gpt-live" }) },
      { uid: "draft-model-2", primary: createModel({ model: "gpt-gone", reasoningEfforts: ["high"] }) },
    ];

    const models = draftModelsFromGroups(provider, groups);

    expect(models.map((model) => model.model)).toEqual(["gpt-live", "gpt-gone"]);
    expect(models.every((model) => model.deprecated === false)).toBe(true);
  });

  it("空模型名的草稿不参与同名收敛：两张空白卡都留着", () => {
    const provider = createProvider([]);
    const groups = [
      { uid: "draft-model-1", primary: createModel({ model: "" }) },
      { uid: "draft-model-2", primary: createModel({ model: "  " }) },
    ];

    expect(draftModelsFromGroups(provider, groups)).toHaveLength(2);
  });

  it("聚合 → 编辑 → 回写 → 再聚合，等级与参数不丢", () => {
    const provider = createProvider([
      createModel({ model: "gpt-4o", reasoningEfforts: ["default", "low", "high"], contextWindowTokens: 128_000 }),
    ]);
    const groups = buildDraftGroups(provider);
    groups[0].primary.contextWindowTokens = 256_000;
    groups[0].primary.reasoningEfforts = ["default", "low"];

    const saved = draftModelsFromGroups(provider, groups);
    const reAggregated = buildDraftGroups(createProvider(saved));

    expect(reAggregated).toHaveLength(1);
    expect(reAggregated[0].primary.model).toBe("gpt-4o");
    expect(reAggregated[0].primary.contextWindowTokens).toBe(256_000);
    expect(reAggregated[0].primary.reasoningEfforts).toEqual(["default", "low"]);
  });
});

describe("draft-model-groups 助手", () => {
  it("normalizedReasoningEfforts 只 trim 去重，不改写大小写；空列表回退 default", () => {
    expect(normalizedReasoningEfforts({ reasoningEfforts: ["High", "high", " LOW ", "", "LOW"] } as ApiModelConfigItem)).toEqual([
      "High",
      "high",
      "LOW",
    ]);
    expect(normalizedReasoningEfforts({ reasoningEfforts: [] as string[] } as ApiModelConfigItem)).toEqual(["default"]);
    expect(normalizedReasoningEfforts({} as ApiModelConfigItem)).toEqual(["default"]);
    expect(normalizedReasoningEfforts(undefined)).toEqual(["default"]);
  });

  it("normalizedReasoningEfforts 保留未知等级：等级是抽象值，不是固定枚举", () => {
    expect(normalizedReasoningEfforts({ reasoningEfforts: ["xhigh", "minimal", "none"] } as ApiModelConfigItem)).toEqual([
      "xhigh",
      "minimal",
      "none",
    ]);
  });

  it("modelNameOf 取模型名并去空白，空值回空串", () => {
    expect(modelNameOf(createModel({ model: "  gpt-4o  " }))).toBe("gpt-4o");
    expect(modelNameOf(createModel({ model: "" }))).toBe("");
    expect(modelNameOf(null)).toBe("");
  });

  it("isModelDeprecated 只看 deprecated 标记", () => {
    expect(isModelDeprecated({ deprecated: true } as ApiModelConfigItem)).toBe(true);
    expect(isModelDeprecated(createModel({ model: "gpt-4o" }))).toBe(false);
    expect(isModelDeprecated(null)).toBe(false);
  });
});
