// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createApp, nextTick } from "vue";
import { i18n } from "../../../../i18n";
import type { ExternalAgentScanItem } from "../../../../types/app";

vi.mock("../../../../services/tauri-api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../../services/tauri-api")>();
  return {
    ...actual,
    invokeTauri: vi.fn(async () => null),
    scanExternalAgents: vi.fn(async () => []),
  };
});

import { scanExternalAgents } from "../../../../services/tauri-api";
import PersonaTab from "./PersonaTab.vue";

/**
 * 切 tab 的扫描时机守卫：只扫一次、失败后能重试、预览锁定态不发 IPC。
 * 这三条都不是类型能钉住的——watch 少了守卫就每次切回都打一次 IPC，
 * catch 里少了「不置位」就永远卡在失败态，锁定判断晚一步就白打一次后端。
 */

const scanMock = vi.mocked(scanExternalAgents);

type AnyVNode = {
  type?: unknown;
  children?: unknown;
  component?: { subTree?: AnyVNode; emit?: (event: string) => void } | null;
};

function findComponentVNode(vnode: AnyVNode | null | undefined, name: string): AnyVNode | null {
  if (!vnode) return null;
  const type = vnode.type;
  if (type && typeof type === "object" && (type as { __name?: string }).__name === name) return vnode;
  if (Array.isArray(vnode.children)) {
    for (const child of vnode.children) {
      if (!child || typeof child !== "object") continue;
      const found = findComponentVNode(child as AnyVNode, name);
      if (found) return found;
    }
  }
  return findComponentVNode(vnode.component?.subTree, name);
}

function tabButton(container: HTMLElement, label: string): HTMLButtonElement | undefined {
  return Array.from(container.querySelectorAll<HTMLButtonElement>('[role="tab"]')).find(
    (button) => String(button.textContent || "").trim() === label,
  );
}

/** 等可观测条件成立，不数微任务：实现里多一层 await 也不会让断言无辜变红。 */
async function waitFor(predicate: () => boolean, timeoutMs = 1000): Promise<void> {
  const startedAt = Date.now();
  while (!predicate() && Date.now() - startedAt < timeoutMs) {
    await new Promise((resolve) => setTimeout(resolve, 5));
  }
}

async function mountTab() {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const app = createApp(PersonaTab, {
    personas: [],
    assistantPersonas: [],
    personaEditorId: "",
    selectedPersona: null,
    selectedPersonaAvatarUrl: "",
    avatarSaving: false,
    avatarError: "",
    personaSaving: false,
    personaDirty: false,
    configSaving: false,
  });
  app.use(i18n);
  app.mount(container);
  await nextTick();

  const rootInstance = (app as unknown as { _instance?: { subTree?: AnyVNode; exposed?: Record<string, unknown> } })
    ._instance;
  const text = () => container.textContent || "";

  return {
    container,
    text,
    externalLabel: i18n.global.t("config.persona.tabExternal"),
    customLabel: i18n.global.t("config.persona.customPersonas"),
    async switchTo(label: string) {
      tabButton(container, label)?.click();
      await nextTick();
    },
    async waitForCalls(count: number) {
      await waitFor(() => scanMock.mock.calls.length >= count);
    },
    async waitForText(needle: string) {
      await waitFor(() => text().includes(needle));
    },
    /** 预览口：注入扫描结果并切到外部页（demo / 截图走的路径） */
    previewSetExternalAgents(items: ExternalAgentScanItem[]) {
      const injected = rootInstance?.exposed?.previewSetExternalAgents as
        | ((value: ExternalAgentScanItem[]) => void)
        | undefined;
      injected?.(items);
    },
    /** 绕过按钮 disabled 直接发 rescan，验证守卫本身而不是按钮属性 */
    emitPanelRescan() {
      const panel = findComponentVNode(rootInstance?.subTree, "ExternalAgentPanel");
      panel?.component?.emit?.("rescan");
    },
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
}

beforeEach(() => {
  scanMock.mockReset();
  scanMock.mockResolvedValue([]);
});

afterEach(() => {
  document.body.innerHTML = "";
});

describe("智能体页「外部」tab 的扫描时机", () => {
  it("切到外部只扫一次，切走再切回不重扫", async () => {
    const view = await mountTab();

    await view.switchTo(view.externalLabel);
    await view.waitForCalls(1);
    expect(scanMock).toHaveBeenCalledTimes(1);

    await view.switchTo(view.customLabel);
    await view.switchTo(view.externalLabel);
    // 没有新调用可等，等一个稳定的负向条件：新面板已经渲染出来
    await view.waitForText(i18n.global.t("config.persona.external.scanDone"));
    expect(scanMock).toHaveBeenCalledTimes(1);

    view.unmount();
  });

  it("首次扫描失败后，切走再切回会重试", async () => {
    scanMock.mockRejectedValueOnce(new Error("spawn claude ENOENT"));
    const view = await mountTab();

    await view.switchTo(view.externalLabel);
    await view.waitForText("spawn claude ENOENT");
    expect(scanMock).toHaveBeenCalledTimes(1);

    await view.switchTo(view.customLabel);
    await view.switchTo(view.externalLabel);
    await view.waitForCalls(2);
    expect(scanMock).toHaveBeenCalledTimes(2);

    view.unmount();
  });

  it("重扫失败不清空已有结果", async () => {
    scanMock.mockResolvedValueOnce([
      { backend: "claude", displayName: "Claude Code", program: "claude", path: "/usr/local/bin/claude", version: "2.1.3", detected: true, available: true },
    ]);
    scanMock.mockRejectedValueOnce(new Error("rescan boom"));
    const view = await mountTab();

    await view.switchTo(view.externalLabel);
    await view.waitForText("Claude Code");

    const rescan = Array.from(view.container.querySelectorAll<HTMLButtonElement>("button")).find(
      (button) => String(button.textContent || "").trim() === i18n.global.t("config.persona.external.rescan"),
    );
    rescan?.click();
    await view.waitForCalls(2);
    await view.waitForText("rescan boom");

    expect(view.text()).toContain("Claude Code");
    expect(view.text()).toContain("rescan boom");

    view.unmount();
  });

  it("预览锁定态下触发重扫不会调 scanExternalAgents", async () => {
    const view = await mountTab();

    view.previewSetExternalAgents([
      { backend: "claude", displayName: "Claude Code", program: "claude", path: "/usr/local/bin/claude", version: "2.1.3", detected: true, available: true },
    ]);
    await nextTick();
    expect(view.text()).toContain("Claude Code");

    // 绕过 disabled 直接发 rescan：守卫必须在发 IPC 之前拦住
    view.emitPanelRescan();
    await nextTick();
    await new Promise((resolve) => setTimeout(resolve, 20));

    expect(scanMock).not.toHaveBeenCalled();

    view.unmount();
  });
});
