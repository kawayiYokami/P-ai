// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick, reactive } from "vue";
import { i18n } from "../../../../i18n";
import type {
  ExternalAgentModelDiscovery,
  ExternalAgentScanItem,
  ExternalAgentThinkingLevel,
} from "../../../../types/app";

vi.mock("../../../../services/tauri-api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../../services/tauri-api")>();
  return {
    ...actual,
    invokeTauri: vi.fn(async () => null),
    setExternalAgentEnabled: vi.fn(async () => ({ agentId: "agent-1" })),
    // 模型与档位走「改默认值」那条，不走启用：启用会顺手改写程序路径，续接会断。
    setExternalAgentModel: vi.fn(async () => undefined),
  };
});

import { setExternalAgentEnabled, setExternalAgentModel } from "../../../../services/tauri-api";
import ExternalAgentCard from "./ExternalAgentCard.vue";
import { externalAgentCacheKey } from "./external-agent-key";
import {
  loadModelEntry,
  peekModelSelection,
  peekThinkingSelection,
  resetExternalAgentModelCache,
} from "./external-agent-model-cache";

/**
 * 卡片开关与模型行的守卫：
 * - 开关先能改动：模型发现没回来、或这个外部智能体已跑不起来但仍处于启用态，都要能操作；
 * - 开关与模型保存共用一道门闩，不许两个请求同时在途；
 * - 发现状态与已保存选择都在模块级缓存里：卡片只读缓存、emit 带 key，
 *   卡片自己不发起请求（删掉缓存读写或把请求搬回卡片必须红）；
 * - 取消覆盖档位、保存失败回滚这两条，删掉对应逻辑必须红。
 */

const setMock = vi.mocked(setExternalAgentEnabled);
// 模型与档位只写默认值，走另一条命令：这里单独盯它，开关与模型不混在一起断言。
const setModelMock = vi.mocked(setExternalAgentModel);

async function waitFor(predicate: () => boolean, timeoutMs = 1000): Promise<void> {
  const startedAt = Date.now();
  while (!predicate() && Date.now() - startedAt < timeoutMs) {
    await new Promise((resolve) => setTimeout(resolve, 5));
  }
}

function claudeItem(overrides: Partial<ExternalAgentScanItem> = {}): ExternalAgentScanItem {
  return {
    backend: "claude",
    displayName: "Claude Code",
    program: "claude",
    path: "/usr/local/bin/claude",
    version: "2.1.3",
    detected: true,
    available: true,
    enabledAgentId: null,
    ...overrides,
  };
}

const THINKING_DISCOVERY: ExternalAgentModelDiscovery = {
  supported: true,
  models: [
    {
      id: "opus",
      label: "Opus",
      isDefault: true,
      thinkingLevels: [
        { value: "high", label: "高" },
        { value: "low", label: "低" },
      ],
    },
    { id: "sonnet", label: "Sonnet", thinkingLevels: [{ value: "low", label: "低" }] },
  ],
};

/** opus 的档位清单：档位条按这份清单推出滑块上的档位顺序 */
const opusLevels = () =>
  THINKING_DISCOVERY.models.find((option) => option.id === "opus")?.thinkingLevels ?? [];

/**
 * 档位强度顺序由用例自己维护，不引用生产的 `sortReasoningEffortValues`：
 * 引用它会让「实现改了排序 → 测试跟着一起改 → 两边一起变绿」，等于没锁住。
 */
const EFFORT_ORDER = ["default", "none", "low", "medium", "high", "xhigh", "max"];

/** 往模块级缓存里塞一条发现结果，走的是面板同一条入口 */
async function seedDiscovery(item: ExternalAgentScanItem, discovery: ExternalAgentModelDiscovery): Promise<void> {
  await loadModelEntry(
    externalAgentCacheKey(item),
    { backend: item.backend, program: item.program },
    async () => discovery,
  );
}

async function seedLoading(item: ExternalAgentScanItem): Promise<void> {
  void loadModelEntry(
    externalAgentCacheKey(item),
    { backend: item.backend, program: item.program },
    () => new Promise<ExternalAgentModelDiscovery>(() => {}),
  );
  await nextTick();
}

async function seedError(item: ExternalAgentScanItem, message: string): Promise<void> {
  await loadModelEntry(
    externalAgentCacheKey(item),
    { backend: item.backend, program: item.program },
    async () => {
      throw new Error(message);
    },
  );
}

async function mountCard(
  item: ExternalAgentScanItem,
  options: {
    listeners?: Record<string, (...args: unknown[]) => void>;
    /** 允许用例改动 key（模拟重扫后外部智能体升级换了版本号） */
    handle?: { modelKey: string };
  } = {},
) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const state = reactive({ item, modelKey: externalAgentCacheKey(item) });
  const app = createApp({
    render: () => h(ExternalAgentCard, { item: state.item, modelKey: state.modelKey, ...(options.listeners ?? {}) }),
  });
  app.use(i18n);
  app.mount(container);
  await nextTick();
  if (options.handle) options.handle.modelKey = state.modelKey;

  const toggle = () => container.querySelector<HTMLInputElement>("[data-enable-toggle]");
  const text = () => container.textContent || "";

  return {
    container,
    text,
    toggle,
    async toggleTo(checked: boolean) {
      const input = toggle();
      if (!input) throw new Error("toggle not found");
      input.checked = checked;
      input.dispatchEvent(new Event("change"));
      await nextTick();
    },
    async changeModelKey(next: string) {
      state.modelKey = next;
      await nextTick();
    },
    modelSelect: () => container.querySelector<HTMLElement>("[data-model-select]"),    /** 选择器触发器上的文案：用来断言「当前显示的是哪个模型」。 */
    modelPickerText: () =>
      String(container.querySelector("[data-model-select] button")?.textContent || "").trim(),
    /** 点开模型选择器，返回面板里可点的选项按钮（面板 teleport 到 body，只能从 document 找）。 */
    async openModelPicker() {
      const trigger = container.querySelector<HTMLElement>("[data-model-select] button");
      if (!trigger) throw new Error("model picker trigger not found");
      // 面板已经开着时不要再点触发器：那一下是切换，会把它关掉
      if (!document.querySelector("ul.menu")) {
        trigger.click();
        // reka PopoverContent 内部是异步组件，多等一轮宏任务让面板挂载
        await new Promise((resolve) => setTimeout(resolve, 0));
        await nextTick();
        await nextTick();
      }
      return Array.from(document.querySelectorAll<HTMLButtonElement>("button"));
    },
    async chooseModel(value: string) {
      const options = await this.openModelPicker();
      const target = options.find((node) => String(node.textContent || "").trim() === value);
      if (!target) throw new Error(`model option ${value} not found`);
      target.click();
      await nextTick();
    },
    /**
     * 在已经打开的下拉里把底部档位条推到某一档。
     * 档位条是滑块（AppRangeSlider），不是按钮行：按档位值在「不覆盖 + 各档」里定位索引再推过去；
     * 推完按 `aria-valuetext` 核对确实落在目标档位，而不是只信自己算出来的索引。
     */
    async chooseEffort(levels: ExternalAgentThinkingLevel[], value: string) {
      const slider = document.querySelector<HTMLInputElement>("input[type='range']");
      if (!slider) throw new Error("effort slider not found");
      const ordered = Array.from(
        new Set(["default", ...levels.map((level) => String(level.value || ""))]),
      ).sort((left, right) => EFFORT_ORDER.indexOf(left) - EFFORT_ORDER.indexOf(right));
      const index = ordered.indexOf(value);
      if (index < 0) throw new Error(`effort option ${value} not found`);
      // 档位数必须与清单一致：少一档就会把目标推到相邻档位上
      expect(slider.max).toBe(String(ordered.length - 1));
      slider.value = String(index);
      slider.dispatchEvent(new Event("input"));
      await nextTick();
      await nextTick();
    },
    buttonByText: (label: string) =>
      Array.from(container.querySelectorAll("button")).find(
        (node) => String(node.textContent || "").trim() === label,
      ) as HTMLButtonElement | undefined,
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
}

beforeEach(() => {
  resetExternalAgentModelCache();
  setMock.mockReset();
  setMock.mockResolvedValue({ agentId: "agent-1" });
  setModelMock.mockReset();
  setModelMock.mockResolvedValue(undefined);
});

afterEach(() => {
  document.body.innerHTML = "";
});

describe("外部智能体卡片的开关与模型行", () => {
  it("打开开关调用 set_external_agent_enabled(enabled: true)，关掉时 enabled: false", async () => {
    const item = claudeItem();
    const requests: unknown[] = [];
    const view = await mountCard(item, { listeners: { "onRequest-models": (key: unknown) => requests.push(key) } });

    await view.toggleTo(true);
    await waitFor(() => setMock.mock.calls.length >= 1);
    expect(setMock).toHaveBeenCalledTimes(1);
    expect(setMock).toHaveBeenNthCalledWith(1, {
      backend: "claude",
      program: "claude",
      displayName: "Claude Code",
      model: null,
      thinkingLevel: null,
      enabled: true,
    });
    // 启用后请面板去取模型，并且要把自己的 key 带上（面板靠它反查条目）
    expect(requests).toEqual([externalAgentCacheKey(item)]);

    await view.toggleTo(false);
    await waitFor(() => setMock.mock.calls.length >= 2);
    expect(setMock).toHaveBeenCalledTimes(2);
    expect(setMock).toHaveBeenNthCalledWith(2, expect.objectContaining({ enabled: false }));

    view.unmount();
  });

  it("首次打开开关后就能立刻改模型：用启用回执带回的智能体 id，不等重扫", async () => {
    const item = claudeItem();
    const refreshes: number[] = [];
    await seedDiscovery(item, THINKING_DISCOVERY);
    setMock.mockResolvedValueOnce({ agentId: "agent-new" });
    const view = await mountCard(item, {
      listeners: { "onRequest-refresh": () => refreshes.push(1) },
    });

    await view.toggleTo(true);
    await waitFor(() => !!view.modelSelect());

    await view.chooseModel("Sonnet");
    await waitFor(() => setModelMock.mock.calls.length >= 1);
    expect(setModelMock).toHaveBeenLastCalledWith({
      agentId: "agent-new",
      model: "sonnet",
      thinkingLevel: null,
    });
    expect(refreshes, "启用成功后要请面板重扫，把条目快照同步回去").toEqual([1]);

    view.unmount();
  });

  it("调用失败时开关回到原位，并显示后端返回的错误文案", async () => {
    setMock.mockRejectedValueOnce(new Error("该外部智能体仍被 2 个会话引用，不能停用"));
    const view = await mountCard(claudeItem());

    await view.toggleTo(true);
    await waitFor(() => view.text().includes("不能停用"));

    expect(view.toggle()?.checked).toBe(false);
    // 状态也必须回滚：模型行是「已启用」才有的，失败后不该冒出来
    expect(view.container.querySelector("[data-external-model-row]")).toBeNull();
    expect(view.text()).toContain("该外部智能体仍被 2 个会话引用，不能停用");

    view.unmount();
  });

  it("已启用但跑不起来的外部智能体仍然能停用", async () => {
    const view = await mountCard(claudeItem({ available: false, enabledAgentId: "agent-1" }));

    expect(view.toggle()?.disabled).toBe(false);
    // 跑不起来的外部智能体不挂模型行，也就不会为它跑发现
    expect(view.container.querySelector("[data-external-model-row]")).toBeNull();
    expect(view.text()).toContain(i18n.global.t("config.persona.external.unavailableEnabledHint"));

    await view.toggleTo(false);
    await waitFor(() => setMock.mock.calls.length >= 1);
    expect(setMock).toHaveBeenNthCalledWith(1, expect.objectContaining({ enabled: false }));

    view.unmount();
  });

  it("未启用且跑不起来的外部智能体不能打开开关", async () => {
    const view = await mountCard(claudeItem({ available: false }));
    expect(view.toggle()?.disabled).toBe(true);
    view.unmount();
  });

  it("未启用卡片的模型位写明「启用后可选择模型」，不留空白", async () => {
    const view = await mountCard(claudeItem());
    expect(view.container.querySelector("[data-external-model-row]")).toBeNull();
    const placeholder = view.container.querySelector("[data-model-unavailable]");
    expect(placeholder).not.toBeNull();
    expect(String(placeholder?.textContent || "").trim()).toBe(
      i18n.global.t("config.persona.external.enableToChooseModel"),
    );
    view.unmount();
  });

  it("未安装卡片的模型位写明「当前不可用」，并提示重新扫描", async () => {
    const view = await mountCard(claudeItem({ detected: false, available: false, path: "", version: null }));
    expect(view.text()).toContain(i18n.global.t("config.persona.external.installHint"));
    expect(
      String(view.container.querySelector("[data-model-unavailable]")?.textContent || "").trim(),
    ).toBe(i18n.global.t("config.persona.external.modelUnavailable"));
    view.unmount();
  });

  it("保存请求在途时，开关不再发第二个请求", async () => {
    setMock.mockReturnValue(new Promise<never>(() => {}));
    const view = await mountCard(claudeItem());

    await view.toggleTo(true);
    await waitFor(() => setMock.mock.calls.length >= 1);
    await view.toggleTo(false);
    await new Promise((resolve) => setTimeout(resolve, 20));

    expect(setMock).toHaveBeenCalledTimes(1);
    view.unmount();
  });

  it("模型发现未返回时开关仍然可用（加载态只占模型行）", async () => {
    const item = claudeItem({ enabledAgentId: "agent-1" });
    await seedLoading(item);
    const view = await mountCard(item);

    expect(view.toggle()?.disabled).toBe(false);
    expect(view.text()).toContain(i18n.global.t("config.persona.external.modelLoading"));

    view.unmount();
  });

  it("模型读取失败时说清失败并能重试，不伪装成「不支持」", async () => {
    const item = claudeItem({ enabledAgentId: "agent-1" });
    await seedError(item, "spawn claude ETIMEDOUT");
    const retries: unknown[] = [];
    const view = await mountCard(item, { listeners: { "onRetry-models": (key: unknown) => retries.push(key) } });

    expect(view.text()).toContain(
      i18n.global.t("config.persona.external.modelLoadFailed", { message: "spawn claude ETIMEDOUT" }),
    );
    expect(view.text()).not.toContain(i18n.global.t("config.persona.external.modelUnsupportedHint"));

    view.buttonByText(i18n.global.t("config.persona.external.retry"))?.click();
    expect(retries).toEqual([externalAgentCacheKey(item)]);

    view.unmount();
  });

  it("没有版本号时不渲染那一行", async () => {
    // 扫描只做路径解析、不启动对方的进程，所以取不到版本号是常态。
    // 把它渲染成「无法读取版本号」等于把实现细节摊给用户去处理。
    const item = claudeItem({ enabledAgentId: "agent-1", version: null });
    const view = await mountCard(item);

    expect(view.text()).not.toContain(i18n.global.t("config.persona.external.versionUnknown"));
    view.unmount();
  });

  it("有版本号时原样显示", async () => {
    const item = claudeItem({ enabledAgentId: "agent-1", version: "2.1.3" });
    const view = await mountCard(item);

    expect(view.text()).toContain("2.1.3");
    view.unmount();
  });

  it("supported: false 时不给任何模型控件，只留说明", async () => {
    const item = claudeItem({ enabledAgentId: "agent-1" });
    await seedDiscovery(item, { supported: false, models: [] });
    const view = await mountCard(item);

    // 摆一个禁用的下拉是视觉噪音：用户会以为「以后能选」，而这个外部智能体根本没有模型这个概念
    expect(view.container.querySelector("select")).toBeNull();
    expect(view.container.querySelector("[data-model-input]")).toBeNull();
    expect(view.text()).toContain(i18n.global.t("config.persona.external.modelUnsupportedHint"));

    view.unmount();
  });

  it("「不支持选择模型」也留强制重查的出口，点了带 key 要求重取", async () => {
    const item = claudeItem({ enabledAgentId: "agent-1" });
    await seedDiscovery(item, { supported: false, models: [] });
    const retries: unknown[] = [];
    const view = await mountCard(item, { listeners: { "onRetry-models": (key: unknown) => retries.push(key) } });

    // 结论是本地探测出来的，外部智能体升级后可能变：没有这个按钮就只能重启应用
    const recheck = view.buttonByText(i18n.global.t("config.persona.external.recheckModels"));
    expect(recheck).toBeTruthy();
    recheck?.click();
    expect(retries).toEqual([externalAgentCacheKey(item)]);

    view.unmount();
  });

  it("supported: true 且有模型时给下拉，列出外部智能体自报的模型", async () => {
    const item = claudeItem({ enabledAgentId: "agent-1" });
    await seedDiscovery(item, {
      supported: true,
      models: [
        { id: "opus", label: "Opus", isDefault: true, thinkingLevels: [] },
        { id: "sonnet", label: "Sonnet", thinkingLevels: [] },
      ],
    });
    const view = await mountCard(item);

    const options = (await view.openModelPicker()).map((node) => String(node.textContent || "").trim());
    // 下拉里摆的是外部智能体自报的备注名（`name`），不是驱动参数里的模型键
    expect(options).toContain("Opus");
    expect(options).toContain("Sonnet");

    view.unmount();
  });

  it("备注名取外部智能体自报的 name：界面显示商品名，提交与缓存仍用模型键", async () => {
    const item = claudeItem({ enabledAgentId: "agent-1" });
    await seedDiscovery(item, {
      supported: true,
      models: [{ id: "qmodel_latest", label: "Qwen4-Max", thinkingLevels: [] }],
    });
    const view = await mountCard(item);

    const options = (await view.openModelPicker()).map((node) => String(node.textContent || "").trim());
    expect(options).toContain("Qwen4-Max");
    expect(options, "模型内部键不该露到界面上").not.toContain("qmodel_latest");

    await view.chooseModel("Qwen4-Max");
    await waitFor(() => setModelMock.mock.calls.length >= 1);
    // 备注名只用于展示：落盘的必须是外部智能体认的那个模型 id，换成名字它会认不出来
    expect(setModelMock).toHaveBeenLastCalledWith({
      agentId: "agent-1",
      model: "qmodel_latest",
      thinkingLevel: null,
    });
    expect(view.modelPickerText()).toContain("Qwen4-Max");
    expect(view.modelPickerText(), "触发器里也不许出现模型键").not.toContain("qmodel_latest");

    view.unmount();
  });

  it("外部智能体没报 name（label 回退成 id）时不写备注名，界面照旧按模型键显示", async () => {
    const item = claudeItem({ enabledAgentId: "agent-1" });
    await seedDiscovery(item, {
      supported: true,
      models: [{ id: "gemini-3-pro-preview", label: "gemini-3-pro-preview", thinkingLevels: [] }],
    });
    const view = await mountCard(item);

    const options = (await view.openModelPicker()).map((node) => String(node.textContent || "").trim());
    // 没有真名字就按 id 显示一次，不许把同一个 id 再抄成「备注名」重复一遍
    expect(options).toContain("gemini-3-pro-preview");

    view.unmount();
  });

  it("手填的模型 id 不在候选里时，下拉也把它显示出来", async () => {
    const item = claudeItem({ enabledAgentId: "agent-1", model: "my-custom-model" });
    await seedDiscovery(item, {
      supported: true,
      models: [{ id: "opus", label: "Opus", thinkingLevels: [] }],
    });
    const view = await mountCard(item);

    expect(view.modelPickerText()).toContain("my-custom-model");
    expect(view.text()).toContain("my-custom-model");

    view.unmount();
  });

  it("supported: true 但没有候选模型时只给手填输入框，带可访问名称", async () => {
    const item = claudeItem({ enabledAgentId: "agent-1" });
    await seedDiscovery(item, { supported: true, models: [] });
    const view = await mountCard(item);

    const input = view.container.querySelector<HTMLInputElement>("[data-model-input]");
    expect(view.container.querySelector("[data-model-select]")).toBeNull();
    expect(input?.placeholder).toBe(i18n.global.t("config.persona.external.modelPlaceholder"));
    expect(input?.getAttribute("aria-label")).toBe(i18n.global.t("config.persona.external.model"));

    view.unmount();
  });

  it("选完档位后提交的入参里 thinkingLevel 是选中值", async () => {
    const item = claudeItem({ enabledAgentId: "agent-1", model: "sonnet" });
    await seedDiscovery(item, THINKING_DISCOVERY);
    const view = await mountCard(item);

    // 切到多档模型时面板保持打开，档位就在同一个下拉的底部选
    await view.chooseModel("Opus");
    await waitFor(() => setModelMock.mock.calls.length >= 1);

    await view.chooseEffort(opusLevels(), "high");
    await waitFor(() => setModelMock.mock.calls.length >= 2);

    // 只写这条智能体的默认值：带 agentId、不带启用参数，也就不会碰程序路径
    expect(setModelMock).toHaveBeenLastCalledWith({
      agentId: "agent-1",
      model: "opus",
      thinkingLevel: "high",
    });
    // 触发器上的档位段跟着变：滑块推到的位置确实是最强档，而不是只信算出来的索引
    expect(view.modelPickerText()).toContain("高");

    view.unmount();
  });

  it("换到没有该档位的模型时，档位落回 null", async () => {
    const item = claudeItem({ enabledAgentId: "agent-1", model: "opus" });
    await seedDiscovery(item, THINKING_DISCOVERY);
    const view = await mountCard(item);

    await view.openModelPicker();
    await view.chooseEffort(opusLevels(), "high");
    await waitFor(() => setModelMock.mock.calls.length >= 1);

    // sonnet 只有 low 一档：opus 记下的 high 在它身上不成立，落回「不覆盖」
    await view.chooseModel("Sonnet");
    await waitFor(() => setModelMock.mock.calls.length >= 2);
    expect(setModelMock).toHaveBeenLastCalledWith({
      agentId: "agent-1",
      model: "sonnet",
      thinkingLevel: null,
    });

    view.unmount();
  });

  it("保存失败时模型与档位都回到旧值，缓存也退回旧值", async () => {
    const item = claudeItem({ enabledAgentId: "agent-1", model: "opus" });
    await seedDiscovery(item, THINKING_DISCOVERY);
    const key = externalAgentCacheKey(item);
    const view = await mountCard(item);

    await view.openModelPicker();
    await view.chooseEffort(opusLevels(), "high");
    await waitFor(() => setModelMock.mock.calls.length >= 1);

    setModelMock.mockRejectedValueOnce(new Error("save boom"));
    await view.chooseModel("Sonnet");
    await waitFor(() => view.text().includes("save boom"));

    expect(setModelMock).toHaveBeenCalledTimes(2);
    expect(view.modelPickerText()).toContain("Opus");
    // 触发器上的档位段回到 high：档位和模型是同一个端点 id 的两段，一起回滚
    expect(view.modelPickerText()).toContain("高");
    // 缓存也跟着回滚：否则面板重挂会显示一个没存进去的选择
    expect(peekModelSelection(key)).toBe("opus");
    expect(peekThinkingSelection(key)).toBe("high");

    view.unmount();
  });

  it("保存成功后写入缓存，卡片重挂时读到的是已保存的选择", async () => {
    const item = claudeItem({ enabledAgentId: "agent-1", model: "opus" });
    await seedDiscovery(item, THINKING_DISCOVERY);
    const key = externalAgentCacheKey(item);

    const first = await mountCard(item);
    await first.chooseModel("Sonnet");
    await waitFor(() => setModelMock.mock.calls.length >= 1);
    first.unmount();

    expect(peekModelSelection(key)).toBe("sonnet");

    // 面板随分类切换整块卸载后重挂：不能显示成「外部智能体默认」
    const second = await mountCard(item);
    expect(second.modelPickerText()).toContain("Sonnet");
    second.unmount();
  });

  it("重扫后版本号变了（key 变）时按新 key 重新取初值，不沿用旧版本的结论", async () => {
    const item = claudeItem({ enabledAgentId: "agent-1", model: "opus" });
    await seedDiscovery(item, THINKING_DISCOVERY);
    const key = externalAgentCacheKey(item);
    const view = await mountCard(item);

    await view.chooseModel("Sonnet");
    await waitFor(() => setModelMock.mock.calls.length >= 1);
    expect(view.modelPickerText()).toContain("Sonnet");
    expect(peekModelSelection(key)).toBe("sonnet");

    // 新版本 = 新 key = 新缓存条目：旧版本的发现结论与选择都不该被沿用
    const nextKey = `${key}-next`;
    await view.changeModelKey(nextKey);
    expect(view.modelSelect()).toBeNull();

    await loadModelEntry(nextKey, { backend: item.backend, program: item.program }, async () => THINKING_DISCOVERY);
    await nextTick();
    expect(view.modelPickerText()).toContain("Opus");

    view.unmount();
  });
});
