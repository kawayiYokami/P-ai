// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick, reactive, type VNode } from "vue";
import { i18n } from "../../../../i18n";
import type { ExternalAgentModelDiscovery, ExternalAgentScanItem } from "../../../../types/app";

vi.mock("../../../../services/tauri-api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../../services/tauri-api")>();
  return {
    ...actual,
    invokeTauri: vi.fn(async () => null),
    // 面板走的是「发现并写回配置」这一条：只发现不落盘的那个命令它不再调用
    refreshExternalAgentModels: vi.fn(async () => ({ supported: false, models: [] })),
    setExternalAgentEnabled: vi.fn(async () => ({ agentId: "agent-new" })),
    updateExternalAgentCli: vi.fn(async () => ({
      upgraded: false,
      message: "",
      info: {
        program: "",
        installedVersion: "",
        latestVersion: "",
        updateCommand: "",
        canUpdate: false,
        unsupportedReason: "",
        admin: false,
      },
    })),
  };
});

import ExternalAgentPanel from "./ExternalAgentPanel.vue";
import { refreshExternalAgentModels, setExternalAgentEnabled, updateExternalAgentCli } from "../../../../services/tauri-api";
import { externalAgentCacheKey } from "./external-agent-key";
import { resetExternalAgentModelCache } from "./external-agent-model-cache";

/**
 * 外部智能体面板的守卫：这里防的是四件会悄悄退化的事——
 * 1. 多个候选共用同一个 backend 时撞 key；
 * 2. 分组口径退回「`path` 为空也留在不可用里」：后端不返回未安装的候选，
 *    `available: false` 只表示「装了但跑不起来」，前端永远看不到空的 `path`；
 * 3. 重扫失败把已有结果顶掉，界面变成「什么都没扫到」；
 * 4. 模型发现跟着组件走：跑不起来的条目也去发请求、失败的结论没法定点重查、
 *    外部智能体升级后（key 里的版本变了）还在用旧结论。
 */

afterEach(() => {
  document.body.innerHTML = "";
});

beforeEach(() => {
  resetExternalAgentModelCache();
  refreshMock.mockReset();
  refreshMock.mockResolvedValue({ supported: false, models: [] });
  updateMock.mockReset();
  updateMock.mockResolvedValue({
    upgraded: false,
    message: "",
    info: {
      program: "",
      installedVersion: "",
      latestVersion: "",
      updateCommand: "",
      canUpdate: false,
      unsupportedReason: "",
      admin: false,
    },
  });
});

const refreshMock = vi.mocked(refreshExternalAgentModels);
const updateMock = vi.mocked(updateExternalAgentCli);

/** 一次「检查」返回的发现结果：版本六项默认空 = 未检查，用例按需覆盖。 */
function discovery(overrides: Partial<ExternalAgentModelDiscovery> = {}): ExternalAgentModelDiscovery {
  return {
    supported: true,
    models: [],
    installedVersion: "",
    latestVersion: "",
    updateCommand: "",
    canUpdate: false,
    unsupportedReason: "",
    admin: false,
    ...overrides,
  };
}

/** 等可观测条件成立，不数微任务 */
async function waitFor(predicate: () => boolean, timeoutMs = 1000): Promise<void> {
  const startedAt = Date.now();
  while (!predicate() && Date.now() - startedAt < timeoutMs) {
    await new Promise((resolve) => setTimeout(resolve, 5));
  }
}

function item(overrides: Partial<ExternalAgentScanItem> & { program: string }): ExternalAgentScanItem {
  return {
    backend: "acp",
    displayName: overrides.program,
    path: `/usr/local/bin/${overrides.program}`,
    version: "1.0.0",
    detected: true,
    available: true,
    ...overrides,
  };
}

type AnyVNode = {
  type?: unknown;
  key?: unknown;
  children?: unknown;
  component?: { subTree?: AnyVNode } | null;
};

/**
 * 从根实例的渲染树里收集 ExternalAgentCard 的真实 vnode key。
 *
 * 为什么不用 DOM：重复 key 在 Vue 里是静默的，按索引 patch 完 DOM 内容照样对，
 * 断言 DOM 文本或 data 属性都咬不住「把 :key 改回 item.backend」这种退化。
 * vnode key 是模板 `:key` 的直接产物，改了就变。`_instance` 是 vue 内部字段，
 * 只在测试里读，升级 Vue 后若失效会当场红。
 */
function collectCardKeys(vnode: AnyVNode | null | undefined, acc: string[] = []): string[] {
  if (!vnode) return acc;
  const type = vnode.type;
  if (type && typeof type === "object" && (type as { __name?: string }).__name === "ExternalAgentCard") {
    acc.push(String(vnode.key));
  }
  if (Array.isArray(vnode.children)) {
    for (const child of vnode.children) {
      if (child && typeof child === "object") collectCardKeys(child as AnyVNode, acc);
    }
  }
  collectCardKeys(vnode.component?.subTree, acc);
  return acc;
}

async function mountPanel(props: {
  items: ExternalAgentScanItem[];
  scanning?: boolean;
  error?: string;
  locked?: boolean;
}) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  // 传 reactive 而不是静态对象：重扫会换掉整个 items 数组（含版本号）
  const state = reactive({
    items: props.items,
    scanning: props.scanning ?? false,
    error: props.error ?? "",
    locked: props.locked ?? false,
  });
  const rescans: number[] = [];
  const app = createApp({
    render: () =>
      h(ExternalAgentPanel, {
        items: state.items,
        scanning: state.scanning,
        error: state.error,
        locked: state.locked,
        onRescan: () => {
          rescans.push(1);
        },
      }),
  });
  app.use(i18n);
  app.mount(container);
  await nextTick();
  return {
    container,
    text: () => container.textContent || "",
    cards: () => Array.from(container.querySelectorAll<HTMLElement>("[data-external-agent-card]")),
    cardByProgram: (program: string) =>
      container.querySelector<HTMLElement>(`[data-external-agent-card][data-program="${program}"]`),
    cardKeys: () => collectCardKeys((app as unknown as { _instance?: { subTree?: AnyVNode } })._instance?.subTree),
    async setItems(next: ExternalAgentScanItem[]) {
      state.items = next;
      await nextTick();
    },
    rescanButton: () =>
      Array.from(container.querySelectorAll("button")).find(
        (button) => String(button.textContent || "").trim() === i18n.global.t("config.persona.external.rescan"),
      ) as HTMLButtonElement | undefined,
    retryButton: () =>
      Array.from(container.querySelectorAll("button")).find(
        (button) => String(button.textContent || "").trim() === i18n.global.t("config.persona.external.retry"),
      ) as HTMLButtonElement | undefined,
    cardRetryButton: () =>
      Array.from(container.querySelectorAll<HTMLElement>("[data-external-model-row] button")).find(
        (button) => String(button.textContent || "").trim() === i18n.global.t("config.persona.external.retry"),
      ) as HTMLButtonElement | undefined,
    rescanCount: () => rescans.length,
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
}

describe("外部智能体面板", () => {
  it("同一 backend 的多条候选各渲染一张卡，:key 取 backend + program 的组合", async () => {
    // 候选表当前没有两家共用 backend，但这个形状必须立住：将来再往同一份适配器上
    // 挂一家时，只按 backend 取 key 会让两张卡撞成一个。
    const view = await mountPanel({
      items: [
        item({ program: "opencode", displayName: "opencode" }),
        item({ program: "grok", displayName: "Grok CLI" }),
        item({ program: "copilot", displayName: "Copilot CLI" }),
      ],
    });
    expect(view.cards().map((card) => card.dataset.program)).toEqual(["opencode", "grok", "copilot"]);
    // 标签要写清身份，同时渲染树里的 key 必须是三个不同的组合值：改回 item.backend 立刻红
    expect(view.cards().map((card) => card.dataset.key)).toEqual([
      "acp:opencode",
      "acp:grok",
      "acp:copilot",
    ]);
    expect(view.cardKeys()).toEqual(["acp:opencode", "acp:grok", "acp:copilot"]);
    view.unmount();
  });

  it("装了但跑不起来的条目归到「检测到但不可用」", async () => {
    const view = await mountPanel({
      items: [
        item({ program: "claude", backend: "claude" }),
        item({ program: "codex", backend: "codex", available: false, version: null }),
      ],
    });
    expect(view.cards()).toHaveLength(2);
    expect(view.text()).toContain(i18n.global.t("config.persona.external.groupUnavailable"));
    view.unmount();
  });

  it("本机没装的候选单独成一组，卡片开关禁用", async () => {
    const view = await mountPanel({
      items: [
        item({ program: "claude", backend: "claude" }),
        item({ program: "grok", detected: false, available: false, path: "", version: null }),
      ],
    });
    expect(view.cards()).toHaveLength(2);
    expect(view.text()).toContain(i18n.global.t("config.persona.external.groupUndetected"));
    const undetected = view.cards().find((card) => card.dataset.program === "grok");
    const toggle = undetected?.querySelector<HTMLInputElement>("[data-enable-toggle]");
    expect(toggle?.disabled, "未检测到的外部智能体不能被启用").toBe(true);
    view.unmount();
  });

  it("卡片启用成功后请求面板重新扫描，条目快照随后端同步", async () => {
    const setMock = vi.mocked(setExternalAgentEnabled);
    setMock.mockResolvedValueOnce({ agentId: "agent-new" });
    const view = await mountPanel({
      items: [item({ program: "opencode", displayName: "opencode" })],
    });
    const toggle = view.cardByProgram("opencode")?.querySelector<HTMLInputElement>("[data-enable-toggle]");
    expect(toggle).not.toBeNull();
    toggle!.checked = true;
    toggle!.dispatchEvent(new Event("change"));
    await waitFor(() => view.rescanCount() >= 1);
    expect(view.rescanCount()).toBe(1);
    view.unmount();
  });

  it("已启用条目只在首次挂载取一次模型，卸载重挂不再打后端", async () => {
    const items = [item({ program: "claude", backend: "claude", enabledAgentId: "agent-1" })];

    const first = await mountPanel({ items });
    await waitFor(() => refreshMock.mock.calls.length >= 1);
    expect(refreshMock).toHaveBeenCalledTimes(1);
    first.unmount();

    // 面板随分类切换会整块卸载；缓存必须让第二次挂载直接命中
    const second = await mountPanel({ items });
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(refreshMock).toHaveBeenCalledTimes(1);
    second.unmount();
  });

  it("已启用但跑不起来的条目不为它发起模型发现", async () => {
    const view = await mountPanel({
      items: [item({ program: "claude", backend: "claude", enabledAgentId: "agent-1", available: false })],
    });
    // 最长 20 秒的发现命令不该花在一个跑不起来的外部智能体上
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(refreshMock).not.toHaveBeenCalled();
    view.unmount();
  });

  it("模型发现失败后点「重试」会强制重新请求，不再被旧错误挡住", async () => {
    refreshMock.mockRejectedValueOnce(new Error("spawn claude ETIMEDOUT"));
    const items = [item({ program: "claude", backend: "claude", enabledAgentId: "agent-1" })];
    const view = await mountPanel({ items });
    await waitFor(() => view.text().includes("spawn claude ETIMEDOUT"));
    expect(refreshMock).toHaveBeenCalledTimes(1);

    // 面板把卡片的重试接到 force 上：不加 force 的话缓存里的 error 会让它直接返回
    view.cardRetryButton()?.click();
    await waitFor(() => refreshMock.mock.calls.length >= 2);
    expect(refreshMock).toHaveBeenCalledTimes(2);

    view.unmount();
  });

  it("重扫后外部智能体版本变了（缓存 key 变）会为新版本重新取模型", async () => {
    const view = await mountPanel({
      items: [item({ program: "claude", backend: "claude", enabledAgentId: "agent-1", version: "1.0.0" })],
    });
    await waitFor(() => refreshMock.mock.calls.length >= 1);
    expect(refreshMock).toHaveBeenCalledTimes(1);

    await view.setItems([
      item({ program: "claude", backend: "claude", enabledAgentId: "agent-1", version: "2.0.0" }),
    ]);
    await waitFor(() => refreshMock.mock.calls.length >= 2);
    expect(refreshMock).toHaveBeenCalledTimes(2);
    // key 里带版本号就是为这一步：否则升级外部智能体后旧结论会一直卡到重启应用
    const oldKey = externalAgentCacheKey(item({ program: "claude", backend: "claude", version: "1.0.0" }));
    const newKey = externalAgentCacheKey(item({ program: "claude", backend: "claude", version: "2.0.0" }));
    expect(oldKey).not.toBe(newKey);

    view.unmount();
  });

  it("重扫失败但已有结果：提示条出现，列表照旧保留", async () => {
    const view = await mountPanel({
      items: [item({ program: "claude", backend: "claude" })],
      error: "spawn claude ENOENT",
    });
    expect(view.cards()).toHaveLength(1);
    expect(view.text()).toContain(i18n.global.t("config.persona.external.scanFailed", { message: "spawn claude ENOENT" }));
    view.unmount();
  });

  it("一条结果都没有且失败：整块错误卡，摘要不再宣称扫描成功", async () => {
    const view = await mountPanel({ items: [], error: "boom" });
    expect(view.cards()).toHaveLength(0);
    expect(view.text()).toContain(i18n.global.t("config.persona.external.retry"));
    expect(view.text()).toContain(i18n.global.t("config.persona.external.summaryFailed"));
    expect(view.text()).not.toContain(i18n.global.t("config.persona.external.scanDone"));
    view.unmount();
  });

  it("预览锁定态下「重新扫描」与错误卡「重试」都禁用", async () => {
    const withResults = await mountPanel({
      items: [item({ program: "claude", backend: "claude" })],
      locked: true,
    });
    expect(withResults.rescanButton()?.disabled).toBe(true);
    withResults.unmount();

    const withError = await mountPanel({ items: [], error: "boom", locked: true });
    expect(withError.retryButton()?.disabled).toBe(true);
    withError.unmount();
  });

  // ── 版本与一键更新 ──────────────────────────────────────────────
  // 这四条防的是：版本信息只挂在「检查」返回上，一旦有人把它从发现结果里漏掉或
  // 改成拿 list 的结果渲染，按钮与原因就会整块消失；以及升级失败退化成英文原文。

  it("检查出可升级的行出「更新」按钮，并显示当前版本与最新版本", async () => {
    refreshMock.mockResolvedValue(
      discovery({
        installedVersion: "1.0.0",
        latestVersion: "2.0.0",
        updateCommand: "npm i -g @anthropic-ai/claude-code@latest",
        canUpdate: true,
      }),
    );
    const view = await mountPanel({
      items: [item({ program: "claude", backend: "claude", enabledAgentId: "agent-1" })],
    });
    await waitFor(() => !!view.cardByProgram("claude")?.querySelector("[data-update-button]"));
    const card = view.cardByProgram("claude");
    expect(card?.querySelector("[data-update-button]")).toBeTruthy();
    expect(card?.querySelector("[data-update-button]")?.textContent).toContain(
      i18n.global.t("config.persona.external.updateAction"),
    );
    expect(card?.querySelector("[data-update-command]")?.textContent).toContain(
      "npm i -g @anthropic-ai/claude-code@latest",
    );
    expect(card?.textContent).toContain(
      i18n.global.t("config.persona.external.version", { version: "1.0.0" }),
    );
    expect(card?.textContent).toContain(
      i18n.global.t("config.persona.external.versionLatest", { version: "2.0.0" }),
    );
    view.unmount();
  });

  it("不支持升级的行不出按钮，原因以一行小字给出", async () => {
    refreshMock.mockResolvedValue(
      discovery({ installedVersion: "0.9.0", canUpdate: false, unsupportedReason: "没有已确认的发布源" }),
    );
    const view = await mountPanel({
      items: [item({ program: "agy", backend: "acp", enabledAgentId: "agent-1" })],
    });
    await waitFor(() => !!view.cardByProgram("agy")?.querySelector("[data-update-unsupported]"));
    const card = view.cardByProgram("agy");
    expect(card?.querySelector("[data-update-button]")).toBeNull();
    expect(card?.querySelector("[data-update-unsupported]")?.textContent).toContain("没有已确认的发布源");
    view.unmount();
  });

  it("点「更新」按 program 调升级命令，成功后重跑一次发现", async () => {
    refreshMock.mockResolvedValue(
      discovery({ installedVersion: "1.0.0", latestVersion: "2.0.0", canUpdate: true }),
    );
    updateMock.mockResolvedValue({
      upgraded: true,
      message: "已升级到 2.0.0",
      info: {
        program: "claude",
        installedVersion: "2.0.0",
        latestVersion: "2.0.0",
        updateCommand: "",
        canUpdate: false,
        unsupportedReason: "",
        admin: false,
      },
    });
    const view = await mountPanel({
      items: [item({ program: "claude", backend: "claude", enabledAgentId: "agent-1" })],
    });
    await waitFor(() => !!view.cardByProgram("claude")?.querySelector("[data-update-button]"));
    const callsBefore = refreshMock.mock.calls.length;
    view.cardByProgram("claude")?.querySelector<HTMLButtonElement>("[data-update-button]")?.click();
    await waitFor(() => updateMock.mock.calls.length >= 1);
    expect(updateMock).toHaveBeenCalledWith({ program: "claude" });
    // 升完必须重探一次，否则页面还挂着旧版本号与早已过期的「更新」按钮
    await waitFor(() => refreshMock.mock.calls.length > callsBefore);
    view.unmount();
  });

  it("升级失败按错误类型给中文提示，并把可手动运行的命令带出来", async () => {
    const command = "npm i -g @anthropic-ai/claude-code@latest";
    refreshMock.mockResolvedValue(
      discovery({ installedVersion: "1.0.0", canUpdate: true, updateCommand: command, admin: false }),
    );
    updateMock.mockRejectedValue({ kind: "cliUpdateBusy", program: "claude" });
    const view = await mountPanel({
      items: [item({ program: "claude", backend: "claude", enabledAgentId: "agent-1" })],
    });
    await waitFor(() => !!view.cardByProgram("claude")?.querySelector("[data-update-button]"));
    view.cardByProgram("claude")?.querySelector<HTMLButtonElement>("[data-update-button]")?.click();
    await waitFor(() => !!view.cardByProgram("claude")?.querySelector("[data-update-error]"));
    const text = view.cardByProgram("claude")?.querySelector("[data-update-error]")?.textContent || "";
    expect(text).toContain(i18n.global.t("config.persona.external.updateFailedBusy"));
    expect(text).toContain(
      i18n.global.t("config.persona.external.updateManualHintNoAdmin", { command }),
    );
    view.unmount();
  });
});
