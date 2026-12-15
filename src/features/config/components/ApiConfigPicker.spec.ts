// @vitest-environment happy-dom
import { describe, expect, it } from "vitest";
import { createApp, nextTick, ref } from "vue";
import ApiConfigPicker from "./ApiConfigPicker.vue";
import { i18n } from "../../../i18n";
import type { ApiProviderConfigItem } from "../../../types/app";

const PROVIDERS: ApiProviderConfigItem[] = [
  {
    id: "p1",
    name: "OpenAI",
    requestFormat: "openai",
    enableText: true,
    enableImage: false,
    enableAudio: false,
    enableTools: true,
    baseUrl: "",
    apiKeys: [],
    cachedModelOptions: [],
    models: [
      { model: "gpt-4o", enableImage: false, enableTools: true, temperature: 0.7, contextWindowTokens: 128000 },
    ],
  },
  {
    id: "p2",
    name: "Anthropic",
    requestFormat: "anthropic",
    enableText: true,
    enableImage: false,
    enableAudio: false,
    enableTools: true,
    baseUrl: "",
    apiKeys: [],
    cachedModelOptions: [],
    models: [
      { model: "claude-sonnet-4", enableImage: false, enableTools: true, temperature: 0.7, contextWindowTokens: 200000 },
    ],
  },
  {
    id: "p3",
    name: "Gemini",
    requestFormat: "gemini",
    enableText: true,
    enableImage: false,
    enableAudio: false,
    enableTools: true,
    baseUrl: "",
    apiKeys: [],
    cachedModelOptions: [],
    models: [
      { model: "gemini-2.5-pro", enableImage: false, enableTools: true, temperature: 0.7, contextWindowTokens: 1000000 },
    ],
  },
];

describe("ApiConfigPicker 两档高度菜单", () => {
  // reka PopoverContent 内部是异步组件，点击后要等模块解析完才会挂载面板
  const settle = async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
    await nextTick();
    await new Promise((resolve) => setTimeout(resolve, 0));
    await nextTick();
  };

  it("第一档只展示当前供应商并显示上下箭头，点击箭头或滚动后展开全部供应商，重开恢复第一档", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    // 选中中间的 Anthropic：第一档应只显示 Anthropic，并在上下同时出现展开箭头
    const modelValue = ref("p2::claude-sonnet-4::default");
    const app = createApp({
      components: { ApiConfigPicker },
      setup() {
        return { modelValue, providers: PROVIDERS };
      },
      template: `<ApiConfigPicker v-model="modelValue" :api-providers="providers" />`,
    });
    app.use(i18n);
    app.mount(host);

    const trigger = host.querySelector("button")!;
    trigger.click();
    await settle();

    let bodyText = document.body.textContent || "";
    expect(bodyText).toContain("Anthropic");
    expect(bodyText).not.toContain("OpenAI");
    expect(bodyText).not.toContain("Gemini");
    // 模型总数未超 10 且处于第一档，不显示搜索框
    expect(document.body.querySelector('input[type="text"]')).toBeNull();
    const prevBtn = document.body.querySelector("[data-picker-expand-prev]") as HTMLButtonElement | null;
    const nextBtn = document.body.querySelector("[data-picker-expand-next]") as HTMLButtonElement | null;
    expect(prevBtn).not.toBeNull();
    expect(nextBtn).not.toBeNull();

    // 点击底部箭头：切到第二档，全部供应商出现，上下箭头消失
    nextBtn!.click();
    await settle();

    bodyText = document.body.textContent || "";
    expect(bodyText).toContain("OpenAI");
    expect(bodyText).toContain("Anthropic");
    expect(bodyText).toContain("Gemini");
    expect(document.body.querySelector("[data-picker-expand-prev]")).toBeNull();
    expect(document.body.querySelector("[data-picker-expand-next]")).toBeNull();

    // 关闭再打开：恢复第一档
    trigger.click();
    await nextTick();
    trigger.click();
    await settle();

    bodyText = document.body.textContent || "";
    expect(bodyText).toContain("Anthropic");
    expect(bodyText).not.toContain("OpenAI");
    expect(document.body.querySelector("[data-picker-expand-prev]")).not.toBeNull();

    app.unmount();
    host.remove();
  });

  it("仅当总模型超过 10 个且展开到第二档后才显示搜索框", async () => {
    const manyModels = Array.from({ length: 10 }, (_, idx) => ({
      model: `gpt-4o-${idx}`,
      enableImage: false,
      enableTools: true,
      temperature: 0.7,
      contextWindowTokens: 128000,
    }));
    const manyProviders: ApiProviderConfigItem[] = [
      { ...PROVIDERS[0], models: manyModels },
      PROVIDERS[1],
    ];
    const host = document.createElement("div");
    document.body.appendChild(host);
    const modelValue = ref("p2::claude-sonnet-4::default");
    const app = createApp({
      components: { ApiConfigPicker },
      setup() {
        return { modelValue, providers: manyProviders };
      },
      template: `<ApiConfigPicker v-model="modelValue" :api-providers="providers" />`,
    });
    app.use(i18n);
    app.mount(host);

    const trigger = host.querySelector("button")!;
    trigger.click();
    await settle();

    // 第一档未展开前，即使总模型 11 个也不显示搜索框
    expect(document.body.querySelector('input[type="text"]')).toBeNull();

    // 展开到第二档后，总模型 > 10，搜索框出现
    (document.body.querySelector("[data-picker-expand-prev]") as HTMLButtonElement).click();
    await settle();
    expect(document.body.querySelector('input[type="text"]')).not.toBeNull();

    app.unmount();
    host.remove();
  });

  it("搜索同时认备注名与模型键：输入内部 id 也能搜到那条模型", async () => {
    const labeledModels = [
      // 备注名（displayName）与模型键刻意不同：外部智能体自报的商品名 vs 驱动参数里的 id
      { model: "qmodel_latest", displayName: "Qwen4-Max", enableImage: false, enableTools: true, temperature: 0.7, contextWindowTokens: 32000 },
      ...Array.from({ length: 10 }, (_, idx) => ({
        model: `filler-${idx}`,
        enableImage: false,
        enableTools: true,
        temperature: 0.7,
        contextWindowTokens: 128000,
      })),
    ];
    const providers: ApiProviderConfigItem[] = [{ ...PROVIDERS[0], models: labeledModels }, PROVIDERS[1]];
    const host = document.createElement("div");
    document.body.appendChild(host);
    const modelValue = ref("p2::claude-sonnet-4::default");
    const app = createApp({
      components: { ApiConfigPicker },
      setup() {
        return { modelValue, providers };
      },
      template: `<ApiConfigPicker v-model="modelValue" :api-providers="providers" />`,
    });
    app.use(i18n);
    app.mount(host);

    const trigger = host.querySelector("button")!;
    trigger.click();
    await settle();
    (document.body.querySelector("[data-picker-expand-prev]") as HTMLButtonElement).click();
    await settle();

    const search = document.body.querySelector('input[type="text"]') as HTMLInputElement;
    expect(search).not.toBeNull();

    const typeQuery = async (query: string) => {
      search.value = query;
      search.dispatchEvent(new Event("input"));
      await nextTick();
      await nextTick();
    };

    // 按模型键搜：界面显示的是备注名，但键名一样要能命中，否则记住 id 的人只能滚动翻
    await typeQuery("qmodel_latest");
    let bodyText = document.body.textContent || "";
    expect(bodyText).toContain("Qwen4-Max");
    expect(bodyText).not.toContain("filler-0");

    // 按备注名搜照旧命中
    await typeQuery("Qwen4-Max");
    bodyText = document.body.textContent || "";
    expect(bodyText).toContain("Qwen4-Max");
    expect(bodyText).not.toContain("filler-0");

    app.unmount();
    host.remove();
  });
});
