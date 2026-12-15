import { describe, expect, it } from "vitest";
import type { ApiModelConfigItem, ApiProviderConfigItem, ApiRequestFormat } from "../../../types/app";
import { buildApiConfigSelectionTree, buildSelectionApiConfigs } from "./api-config-selection-tree";
import { reasoningEffortsForRequestFormat } from "./api-config-display";

function model(overrides: Partial<ApiModelConfigItem>): ApiModelConfigItem {
  return {
    model: "gpt-5.6-terra",
    displayName: "gpt-5.6-terra",
    enableImage: false,
    enableAudio: false,
    enableVideo: false,
    enableTools: true,
    reasoningEfforts: ["medium"],
    temperature: 1,
    customTemperatureEnabled: false,
    contextWindowTokens: 128_000,
    customMaxOutputTokensEnabled: false,
    maxOutputTokens: 4_096,
    ...overrides,
  };
}

function provider(overrides: Partial<ApiProviderConfigItem> = {}): ApiProviderConfigItem {
  return {
    id: "provider-a",
    name: "Provider A",
    requestFormat: "openai",
    enableText: true,
    enableImage: false,
    enableAudio: false,
    enableVideo: false,
    enableTools: true,
    baseUrl: "https://example.com/v1",
    apiKeys: [""],
    cachedModelOptions: [],
    models: [model({})],
    ...overrides,
  };
}

function leafIds(tree: ReturnType<typeof buildApiConfigSelectionTree>): string[] {
  return tree.flatMap((item) => item.models.flatMap((group) => group.leaves.map((leaf) => leaf.id)));
}

/** 一个模型按协议派生出的全部叶子 id，顺序与派生一致。 */
function leafIdsForModel(modelName: string, format = "openai", providerId = "provider-a"): string[] {
  return reasoningEffortsForRequestFormat(format).map((effort) => `${providerId}::${modelName}::${effort}`);
}

describe("buildApiConfigSelectionTree", () => {
  it("供应商身份来自供应商本身：删掉一个模型不影响供应商出现，其余模型照常可选", () => {
    const before = buildApiConfigSelectionTree([
      provider({
        models: [
          model({ model: "gpt-5.6-terra" }),
          model({ model: "claude-5-sonnet" }),
        ],
      }),
    ]);
    const after = buildApiConfigSelectionTree([
      provider({ models: [model({ model: "claude-5-sonnet" })] }),
    ]);

    expect(before).toHaveLength(1);
    expect(after).toHaveLength(1);
    // 改模型前后供应商的 id 与名字都不变——这正是旧实现从模型行反推不出来的东西
    expect(after[0].id).toBe(before[0].id);
    expect(after[0].name).toBe(before[0].name);
    expect(leafIds(after)).toEqual(leafIdsForModel("claude-5-sonnet"));
  });

  it("模型名就是身份：两条不同模型名都保留，不按相同 displayName 去重", () => {
    const tree = buildApiConfigSelectionTree([
      provider({
        models: [
          model({ model: "workbuddy/deepseek-v4.1-flash", displayName: "auto/deepseek-v4.1-flash" }),
          model({ model: "auto/deepseek-v4.1-flash", displayName: "auto/deepseek-v4.1-flash" }),
        ],
      }),
    ]);

    expect(leafIds(tree)).toEqual([
      ...leafIdsForModel("workbuddy/deepseek-v4.1-flash"),
      ...leafIdsForModel("auto/deepseek-v4.1-flash"),
    ]);
    expect(tree[0].models.map((group) => group.name)).toEqual([
      "auto/deepseek-v4.1-flash",
      "auto/deepseek-v4.1-flash",
    ]);
  });

  it("思考等级只由协议决定：一条模型派生协议全量档位，忽略模型上残留的旧档位", () => {
    const tree = buildApiConfigSelectionTree([
      provider({ models: [model({ model: "gpt-5.6-terra", reasoningEfforts: ["default", "medium"] })] }),
    ]);

    expect(tree[0].models).toHaveLength(1);
    expect(tree[0].models[0].leaves.map((leaf) => leaf.id)).toEqual(leafIdsForModel("gpt-5.6-terra"));
    // 每个叶子都是完整端点：带自己的等级
    expect(tree[0].models[0].leaves.map((leaf) => leaf.item.reasoningEffort)).toEqual(
      reasoningEffortsForRequestFormat("openai"),
    );
  });

  it("弃用就是隐藏：弃用的模型不出现，全模型弃用的供应商整家不出现", () => {
    const tree = buildApiConfigSelectionTree([
      provider({
        models: [
          model({ model: "old", deprecated: true }),
          model({ model: "claude-5-sonnet" }),
        ],
      }),
      provider({
        id: "provider-all-deprecated",
        name: "Provider B",
        models: [model({ model: "gone", deprecated: true })],
      }),
      provider({ id: "provider-deprecated", name: "Provider C", deprecated: true }),
    ]);

    // 只剩没弃用的那家、那一个模型
    expect(tree.map((item) => item.id)).toEqual(["provider-a"]);
    expect(leafIds(tree)).toEqual(leafIdsForModel("claude-5-sonnet"));
  });

  it("同名但公共配置不同的两条仍各成一组，并在组上标出差异字段", () => {
    const tree = buildApiConfigSelectionTree([
      provider({
        models: [
          model({ model: "gpt-5.6-terra", contextWindowTokens: 128_000 }),
          model({ model: "gpt-5.6-terra", contextWindowTokens: 256_000 }),
        ],
      }),
    ]);

    expect(tree).toHaveLength(1);
    expect(tree[0].name).toBe("Provider A");
    expect(tree[0].models).toHaveLength(2);
    expect(tree[0].models[0].summaryFields).toContain("contextWindowTokens");
    expect(tree[0].models[1].summaryFields).toContain("contextWindowTokens");
  });

  it("模型组显示名优先取 displayName，缺失时回退模型名", () => {
    const tree = buildApiConfigSelectionTree([
      provider({
        models: [
          model({ model: "deepseek-v4-flash", displayName: "鲸鱼妹", reasoningEfforts: ["medium"] }),
          model({ model: "gpt-5.6-terra", displayName: undefined, reasoningEfforts: ["high"] }),
        ],
      }),
    ]);

    expect(tree[0].models).toHaveLength(2);
    expect(tree[0].models[0].name).toBe("鲸鱼妹");
    expect(tree[0].models[1].name).toBe("gpt-5.6-terra");
  });

  it("模型上残留的未知思考等级不再成为叶子", () => {
    const tree = buildApiConfigSelectionTree([
      provider({ models: [model({ model: "legacy-model", reasoningEfforts: ["legacy"] })] }),
    ]);

    expect(tree[0].models[0].leaves.map((leaf) => leaf.id)).toEqual(leafIdsForModel("legacy-model"));
    expect(leafIds(tree)).not.toContain("provider-a::legacy-model::legacy");
  });

  it("思考等级叶子按固定档位序排列，与录入顺序无关", () => {
    const tree = buildApiConfigSelectionTree([
      provider({ models: [model({ model: "gpt-5.6-terra", reasoningEfforts: ["high", "default", "low", "max"] })] }),
    ]);

    expect(tree[0].models[0].leaves.map((leaf) => leaf.item.reasoningEffort)).toEqual([
      "none",
      "low",
      "medium",
      "high",
      "xhigh",
      "max",
    ]);
  });

  it("文本口径：不启用文本或不是文本协议的供应商整家不出现", () => {
    const tree = buildApiConfigSelectionTree([
      provider({ id: "text-ok" }),
      provider({ id: "text-off", enableText: false }),
      provider({ id: "embedding", requestFormat: "openai_embedding" }),
    ], "text");

    expect(tree.map((item) => item.id)).toEqual(["text-ok"]);
  });

  it("图片口径：只留带图片输入能力的模型，只有音/视频能力的不算", () => {
    const providers = [
      provider({
        models: [
          model({ model: "vision", enableImage: true }),
          model({ model: "asr", enableAudio: true }),
          model({ model: "video-gen", enableVideo: true }),
          model({ model: "text-only" }),
        ],
      }),
    ];

    const imageTree = buildApiConfigSelectionTree(providers, "image");
    expect(leafIds(imageTree)).toEqual(leafIdsForModel("vision"));

    // 过滤只属于 image 口径：all 口径下这四条都在，说明上面的收窄不是把东西删掉了
    const allIds = buildSelectionApiConfigs(providers, "all").map((item) => item.id);
    expect(allIds).toEqual([
      ...leafIdsForModel("vision"),
      ...leafIdsForModel("asr"),
      ...leafIdsForModel("video-gen"),
      ...leafIdsForModel("text-only"),
    ]);
  });

  it("已配好的视觉模型选择不因收窄而消失", () => {
    // 合成场景：一个供应商下既有图片模型也有纯音/视频模型，已配好的视觉选择指向图片模型
    const providers = [
      provider({
        models: [
          model({ model: "vision", enableImage: true }),
          model({ model: "asr", enableAudio: true }),
          model({ model: "video-gen", enableVideo: true }),
        ],
      }),
    ];

    const imageItems = buildSelectionApiConfigs(providers, "image");
    expect(imageItems.map((item) => item.id)).toContain("provider-a::vision::medium");
    expect(imageItems.map((item) => item.id)).not.toContain("provider-a::asr::medium");
    expect(imageItems.filter((item) => item.enableImage)).toHaveLength(imageItems.length);
  });

  it("摊平后的可选项用 providerId::模型名::思考等级 作为 id，名称与后端派生视图一致", () => {
    const items = buildSelectionApiConfigs([provider({ models: [model({ model: "gpt-5.6-terra" })] })], "text");

    expect(items).toHaveLength(reasoningEffortsForRequestFormat("openai").length);
    expect(items[0].id).toBe("provider-a::gpt-5.6-terra::none");
    expect(items[0].name).toBe("Provider A/gpt-5.6-terra");
    expect(items[0].enableText).toBe(true);
    expect(items[0].apiKey).toBe("");
  });

  it("思考等级随协议派生：codex 只有五档，非文本协议只有 medium", () => {
    const codex = buildSelectionApiConfigs([
      provider({ requestFormat: "codex", models: [model({ model: "gpt-5.6-terra", reasoningEfforts: ["none"] })] }),
    ], "all");
    expect(codex.map((item) => item.reasoningEffort)).toEqual(["low", "medium", "high", "xhigh", "max"]);

    const embedding = buildSelectionApiConfigs([
      provider({ requestFormat: "openai_embedding", models: [model({ model: "text-embedding-3", reasoningEfforts: ["high"] })] }),
    ], "all");
    expect(embedding.map((item) => item.id)).toEqual(["provider-a::text-embedding-3::medium"]);
  });

  it("没有模型名的模型不进选择器（空名做不了端点）", () => {
    const tree = buildApiConfigSelectionTree([
      provider({ models: [model({ model: "  " }), model({ model: "ok" })] }),
    ]);

    expect(leafIds(tree)).toEqual(leafIdsForModel("ok"));
  });

  it("协议派生档位的字面期望表：openai 六档、codex 五档、非文本一档", () => {
    const openai = buildSelectionApiConfigs(
      [provider({ models: [model({ model: "m" })] })],
      "all",
    );
    expect(openai.map((item) => item.id)).toEqual([
      "provider-a::m::none",
      "provider-a::m::low",
      "provider-a::m::medium",
      "provider-a::m::high",
      "provider-a::m::xhigh",
      "provider-a::m::max",
    ]);

    const codex = buildSelectionApiConfigs(
      [provider({ requestFormat: "codex", models: [model({ model: "m-codex" })] })],
      "all",
    );
    expect(codex.map((item) => item.id)).toEqual([
      "provider-a::m-codex::low",
      "provider-a::m-codex::medium",
      "provider-a::m-codex::high",
      "provider-a::m-codex::xhigh",
      "provider-a::m-codex::max",
    ]);

    for (const format of [
      "openai_tts",
      "openai_stt",
      "mimo_asr",
      "openai_embedding",
      "openai_rerank",
      "gemini_embedding",
    ] as ApiRequestFormat[]) {
      const nonText = buildSelectionApiConfigs(
        [provider({ requestFormat: format, models: [model({ model: "m-nontext" })] })],
        "all",
      );
      expect(nonText.map((item) => item.id)).toEqual(["provider-a::m-nontext::medium"]);
    }
  });

  it("raw 模式（外部智能体）：叶子按模型自带档位原样排序，default 哨兵最前并显示为「默认」", () => {
    const tree = buildApiConfigSelectionTree(
      [provider({ models: [model({ model: "ext", displayName: "Ext", reasoningEfforts: ["high", "default", "low"] })] })],
      "text",
      undefined,
      { modelReasoningEfforts: true },
    );

    expect(tree[0].models).toHaveLength(1);
    expect(tree[0].models[0].leaves.map((leaf) => leaf.id)).toEqual([
      "provider-a::ext::default",
      "provider-a::ext::low",
      "provider-a::ext::high",
    ]);
    expect(tree[0].models[0].leaves.map((leaf) => leaf.label)).toEqual(["默认", "低", "高"]);
  });

  it("raw 模式不看请求协议：模型档位为空时整条不出现，不会按协议造出六档", () => {
    const providers = [
      provider({
        requestFormat: "openai",
        models: [
          model({ model: "with-efforts", displayName: "with-efforts", reasoningEfforts: ["default"] }),
          model({ model: "no-efforts", displayName: "no-efforts", reasoningEfforts: [] }),
        ],
      }),
    ];
    const tree = buildApiConfigSelectionTree(providers, "text", undefined, { modelReasoningEfforts: true });

    expect(tree[0].models.map((group) => group.name)).toEqual(["with-efforts"]);
    expect(leafIds(tree)).toEqual(["provider-a::with-efforts::default"]);
  });
});
