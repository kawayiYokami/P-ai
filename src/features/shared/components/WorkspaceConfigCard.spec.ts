// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick } from "vue";
import WorkspaceConfigCard from "./WorkspaceConfigCard.vue";
import { i18n } from "../../../i18n";
import { WorkspaceProjectCreationError } from "../../../services/tauri-api";

const createProjectMock = vi.hoisted(() => vi.fn());

vi.mock("../../../services/tauri-api", () => ({
  getTransportCapabilities: () => ({ localFileSystem: false, localPathPicker: false }),
  createWorkspaceProject: createProjectMock,
  WorkspaceProjectCreationError: class extends Error {
    constructor(readonly kind: string) { super(kind); }
  },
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
  createProjectMock.mockReset();
  vi.restoreAllMocks();
  document.body.innerHTML = "";
});

function mountCard(mainPath: string, availableWorkspaces: Array<{ id: string; name: string; path: string; access: "approval" | "full_access" }>, onMainPath = vi.fn()) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const app = createApp({
    render: () =>
      h(WorkspaceConfigCard, {
        mainPath,
        access: "approval",
        availableWorkspaces,
        "onUpdate:mainPath": onMainPath,
        gitRootCheck: async () => false,
      }),
  });
  app.use(i18n);
  app.mount(host);
  return app;
}

/** 新建工作树子弹窗的 `<dialog>` 常驻 DOM（关闭态也在），按钮查找要把它排除掉。 */
function cardButton(text: string): HTMLButtonElement | undefined {
  return Array.from(document.body.querySelectorAll<HTMLButtonElement>("button")).find(
    (item) => !item.closest("dialog") && item.textContent?.trim() === text,
  );
}

function clickButton(text: string) {
  const button = cardButton(text);
  expect(button).toBeTruthy();
  button!.click();
}

async function openProjectForm(name = "demo") {
  clickButton("不关联项目");
  await settle();
  clickButton("新建项目");
  await settle();
  const input = document.body.querySelector('input[placeholder="输入项目名称"]') as HTMLInputElement;
  expect(input).toBeTruthy();
  input.value = name;
  input.dispatchEvent(new Event("input"));
  await settle();
}

function submitProject() {
  document.body.querySelector('input[placeholder="输入项目名称"]')!.closest("form")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
}

describe("WorkspaceConfigCard", () => {
  it("没有项目候选也能新建，并沿用主目录选择事件", async () => {
    const onMainPath = vi.fn();
    createProjectMock.mockResolvedValue({ path: "/assistant/projects/demo", name: "demo" });
    const app = mountCard("", [], onMainPath);
    await settle();
    await openProjectForm(" demo ");
    expect(document.activeElement).toBe(document.body.querySelector('input[placeholder="输入项目名称"]'));
    expect(document.body.textContent).toContain("助理空间的 projects");
    clickButton("创建");
    await settle();
    expect(createProjectMock).toHaveBeenCalledExactlyOnceWith("demo");
    expect(onMainPath).toHaveBeenCalledExactlyOnceWith("/assistant/projects/demo");
    expect(document.body.querySelector('input[placeholder="输入项目名称"]')).toBeNull();
    app.unmount();
  });

  it.each([
    ["alreadyExists", "同名项目或文件已存在"],
    ["invalidName", "请输入有效的文件夹名称"],
    ["unavailable", "检查目录和写入权限"],
    ["internal", "创建项目失败"],
  ] as const)("创建失败 %s 保留输入且不选择项目", async (kind, message) => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
    const onMainPath = vi.fn();
    createProjectMock.mockRejectedValue(new WorkspaceProjectCreationError(kind));
    const app = mountCard("", [], onMainPath);
    await settle();
    await openProjectForm();
    clickButton("创建");
    await settle();
    expect(document.body.querySelector('[role="alert"]')?.textContent).toContain(message);
    expect(onMainPath).not.toHaveBeenCalled();
    expect((document.body.querySelector('input[placeholder="输入项目名称"]') as HTMLInputElement).value).toBe("demo");
    app.unmount();
  });

  it("取消或空名称不会请求创建，取消后恢复项目列表", async () => {
    const app = mountCard("", []);
    await settle();
    await openProjectForm(" ");
    submitProject();
    await settle();
    expect(createProjectMock).not.toHaveBeenCalled();
    clickButton("取消");
    await settle();
    expect(document.body.querySelector('input[placeholder="搜索项目"]')).toBeTruthy();
    expect(createProjectMock).not.toHaveBeenCalled();
    app.unmount();
  });

  it("创建期间禁止重复提交", async () => {
    let resolve!: (project: { path: string; name: string }) => void;
    createProjectMock.mockReturnValue(new Promise((done) => { resolve = done; }));
    const app = mountCard("", []);
    await settle();
    await openProjectForm();
    submitProject();
    submitProject();
    await settle();
    expect(createProjectMock).toHaveBeenCalledTimes(1);
    expect(cardButton("取消")?.disabled).toBe(true);
    resolve({ path: "/assistant/projects/demo", name: "demo" });
    await settle();
    app.unmount();
  });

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
