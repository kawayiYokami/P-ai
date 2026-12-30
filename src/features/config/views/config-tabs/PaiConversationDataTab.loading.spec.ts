// @vitest-environment happy-dom
import { describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick } from "vue";
import { i18n } from "../../../../i18n";

const invokeState = vi.hoisted(() => ({
  pending: [] as Array<() => void>,
}));

vi.mock("../../../../services/tauri-api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../../services/tauri-api")>();
  return {
    ...actual,
    invokeTauri: vi.fn((command: string) => {
      if (String(command).includes("conversations.list") || String(command).includes("overview.list") || String(command) === "archives.list") {
        return new Promise((resolve) => {
          invokeState.pending.push(() => resolve([]));
        });
      }
      return Promise.resolve(null);
    }),
    onTransportNotification: vi.fn(() => () => {}),
    getTransportCapabilities: () => ({ localFileSystem: true, remoteIm: false }),
  };
});

import PaiConversationDataTab from "./PaiConversationDataTab.vue";

async function settle() {
  await nextTick();
  await new Promise((resolve) => setTimeout(resolve, 0));
  await nextTick();
}

async function waitFor(read: () => boolean, attempts = 60): Promise<void> {
  for (let i = 0; i < attempts; i += 1) {
    if (read()) return;
    await settle();
  }
}

describe("PaiConversationDataTab 加载态", () => {
  it("列表还没回来时显示加载动画而不是「暂无会话」", async () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    const app = createApp({
      render: () =>
        h(PaiConversationDataTab, {
          userAlias: "红豆",
          personaNameMap: {},
          currentTheme: "dark",
          setStatusAction: () => {},
        }),
    });
    app.use(i18n);
    app.mount(container);

    await waitFor(() => container.querySelectorAll(".loading-spinner").length > 0);

    expect(container.querySelectorAll(".loading-spinner").length).toBeGreaterThan(0);
    expect(container.textContent).not.toContain(i18n.global.t("archives.emptyList"));
    expect(container.textContent).not.toContain(i18n.global.t("archives.emptyMessages"));

    // 数据回来且确实为空，才轮到空态文案
    invokeState.pending.splice(0).forEach((release) => release());
    await waitFor(() => (container.textContent || "").includes(i18n.global.t("archives.emptyList")));
    expect(container.textContent).toContain(i18n.global.t("archives.emptyList"));
    expect(container.querySelectorAll(".loading-spinner")).toHaveLength(0);

    app.unmount();
    container.remove();
  });
});
