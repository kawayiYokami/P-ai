// @vitest-environment happy-dom
import { describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick } from "vue";
import { i18n } from "../../../../i18n";

vi.mock("../../../../services/tauri-api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../../services/tauri-api")>();
  return {
    ...actual,
    invokeTauri: vi.fn((command: string) => {
      if (command === "list_memories") {
        return Promise.resolve([
          { id: "m1", memoryType: "knowledge", judgment: "第一条记忆", reasoning: "", tags: [], createdAt: "2026-12-29T10:00:00+08:00" },
          { id: "m2", memoryType: "event", judgment: "第二条记忆", reasoning: "", tags: [], createdAt: "2026-12-29T11:00:00+08:00" },
          { id: "m3", memoryType: "skill", judgment: "第三条记忆", reasoning: "", tags: [], createdAt: "2026-12-29T12:00:00+08:00" },
        ]);
      }
      if (command === "load_config") return Promise.resolve({ apiConfigs: [] });
      if (command === "load_agents") return Promise.resolve([]);
      if (command === "get_memory_provider_bindings") return Promise.resolve({});
      return Promise.resolve(null);
    }),
    onTransportNotification: vi.fn(() => () => {}),
    getTransportCapabilities: () => ({ localFileSystem: true }),
  };
});

import MemoryTab from "./MemoryTab.vue";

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

describe("MemoryTab 记忆列表", () => {
  it("同一块列表里用分割线分隔各条记忆，不再一条一张卡片", async () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    const app = createApp({ render: () => h(MemoryTab) });
    app.use(i18n);
    app.mount(container);

    await waitFor(() => (container.textContent || "").includes("第一条记忆"));

    expect(container.textContent).toContain("第二条记忆");
    expect(container.textContent).toContain("第三条记忆");

    // 列表容器靠 divide-y 出分割线：从正文节点往上找带 divide-y 的列表容器
    const judgment = Array.from(container.querySelectorAll<HTMLElement>("div"))
      .find((element) => (element.textContent || "").trim() === "第一条记忆");
    expect(judgment, "应渲染第一条记忆的正文").toBeTruthy();
    let listHost: HTMLElement | null = judgment!.parentElement;
    while (listHost && !listHost.className.includes("divide-y")) {
      listHost = listHost.parentElement;
    }
    expect(listHost, "应有 divide-y 的记忆列表容器").toBeTruthy();

    // 记忆条目本身不再是 card
    expect(container.querySelectorAll(".card")).toHaveLength(0);

    // 列表所在行不吃内边距，分割线才能贯通卡片左右两边
    let rowHost: HTMLElement | null = listHost!.parentElement;
    while (rowHost && !rowHost.className.includes("grid-cols-1")) {
      rowHost = rowHost.parentElement;
    }
    expect(rowHost, "应能找到承载记忆列表的模板行").toBeTruthy();
    expect(rowHost!.className).not.toContain("px-3.5");

    app.unmount();
    container.remove();
  });
});
