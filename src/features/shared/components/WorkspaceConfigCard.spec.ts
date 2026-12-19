// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick } from "vue";
import WorkspaceConfigCard from "./WorkspaceConfigCard.vue";
import { i18n } from "../../../i18n";

vi.mock("../../../services/tauri-api", () => ({
  getTransportCapabilities: () => ({ localFileSystem: false, localPathPicker: false }),
  gitPanelBranchList: vi.fn().mockResolvedValue([]),
  gitPanelCheckout: vi.fn(),
  gitPanelCheckoutCheck: vi.fn().mockResolvedValue({ ok: true }),
  gitPanelHeadState: vi.fn().mockResolvedValue({ rebaseInProgress: false }),
  gitPanelWorktrees: vi.fn().mockResolvedValue({ worktrees: [] }),
  gitPanelWorktreeAdd: vi.fn(),
}));

const settle = async () => {
  await new Promise((resolve) => setTimeout(resolve, 0));
  await nextTick();
  await new Promise((resolve) => setTimeout(resolve, 0));
  await nextTick();
};

afterEach(() => {
  document.body.innerHTML = "";
});

function mountCard(mainPath: string, availableWorkspaces: Array<{ id: string; name: string; path: string; access: "approval" | "full_access" }>) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const app = createApp({
    render: () =>
      h(WorkspaceConfigCard, {
        mainPath,
        access: "approval",
        availableWorkspaces,
        gitRootCheck: async () => false,
      }),
  });
  app.use(i18n);
  app.mount(host);
  return app;
}

describe("WorkspaceConfigCard", () => {
  it("有主目录时项目名可见，且首个目录下拉可以展开", async () => {
    const app = mountCard("E:/github/easy_call_ai", [
      { id: "ws-main", name: "easy_call_ai", path: "E:/github/easy_call_ai", access: "approval" },
    ]);
    await settle();

    const mainButton = Array.from(document.body.querySelectorAll("button")).find((button) =>
      String(button.textContent || "").includes("easy_call_ai"),
    ) as HTMLButtonElement | undefined;
    expect(mainButton).toBeTruthy();
    expect(mainButton!.disabled).toBe(false);

    mainButton!.click();
    await settle();

    expect(document.body.querySelector('input[placeholder="搜索项目"]')).not.toBeNull();
    expect(document.body.textContent).toContain("不关联项目");
    app.unmount();
  });

  it("主目录为空但存在项目候选时，下拉显示「不关联项目」并可展开", async () => {
    const app = mountCard("", [
      { id: "ws-main", name: "easy_call_ai", path: "E:/github/easy_call_ai", access: "approval" },
    ]);
    await settle();

    const mainButton = Array.from(document.body.querySelectorAll("button")).find((button) =>
      String(button.textContent || "").includes("不关联项目"),
    ) as HTMLButtonElement | undefined;
    expect(mainButton).toBeTruthy();
    expect(mainButton!.disabled).toBe(false);

    mainButton!.click();
    await settle();

    expect(document.body.querySelector('input[placeholder="搜索项目"]')).not.toBeNull();
    app.unmount();
  });
});
