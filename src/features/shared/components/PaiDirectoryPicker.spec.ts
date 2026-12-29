// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, nextTick } from "vue";
import PaiDirectoryPicker from "./PaiDirectoryPicker.vue";
import { i18n } from "../../../i18n";

const invokeMock = vi.hoisted(() => vi.fn());
const capabilities = vi.hoisted(() => ({
  localFileSystem: true,
  localPathPicker: true,
}));

vi.mock("../../../services/tauri-api", () => ({
  invokeTauri: invokeMock,
  getTransportCapabilities: () => capabilities,
  isDesktopTauriHost: () => false,
  openTransportFileDialog: vi.fn(),
  createTransportWorkspaceDirectory: (parentPath: string, name: string) =>
    invokeMock("workspace.directory.create", { parentPath, name }),
}));

const settle = async () => {
  await new Promise((resolve) => setTimeout(resolve, 0));
  await nextTick();
  await new Promise((resolve) => setTimeout(resolve, 0));
  await nextTick();
};

afterEach(() => {
  invokeMock.mockReset();
  capabilities.localFileSystem = true;
  capabilities.localPathPicker = true;
  document.body.innerHTML = "";
});

describe("PaiDirectoryPicker", () => {
  it("打开面板后列出当前目录子项，进入子目录并确认选中路径", async () => {
    invokeMock.mockImplementation(async (_command: string, args: { path: string }) => {
      if (args.path === "E:/work") {
        return {
          path: "E:/work",
          directories: [{ path: "E:/work/docs", name: "docs" }],
        };
      }
      if (args.path === "E:/work/docs") {
        return { path: "E:/work/docs", directories: [] };
      }
      return { path: args.path, directories: [] };
    });

    const host = document.createElement("div");
    document.body.appendChild(host);
    let selected = "";
    const app = createApp({
      components: { PaiDirectoryPicker },
      setup() {
        return {
          value: "E:/work",
          onSelect: (path: string) => {
            selected = path;
          },
        };
      },
      template: `<PaiDirectoryPicker :model-value="value" @select="onSelect" />`,
    });
    app.use(i18n);
    app.mount(host);

    const trigger = host.querySelector("button")!;
    trigger.click();
    await settle();

    expect(invokeMock).toHaveBeenCalledWith("workspace.directory.list", { path: "E:/work" });
    const docsItem = document.body.querySelector('button[title="E:/work/docs"]') as HTMLButtonElement | null;
    expect(docsItem).not.toBeNull();
    expect(docsItem!.textContent).toContain("docs");

    docsItem!.click();
    await settle();
    expect(invokeMock).toHaveBeenCalledWith("workspace.directory.list", { path: "E:/work/docs" });

    const confirmButton = Array.from(document.body.querySelectorAll("button")).find((button) =>
      String(button.textContent || "").includes("选择此目录"),
    ) as HTMLButtonElement | undefined;
    expect(confirmButton).toBeTruthy();
    confirmButton!.click();
    await settle();
    expect(selected).toBe("E:/work/docs");

    app.unmount();
    host.remove();
  });

  it("支持自定义触发器插槽打开目录面板", async () => {
    invokeMock.mockResolvedValue({ path: "E:/work", directories: [] });

    const host = document.createElement("div");
    document.body.appendChild(host);
    const app = createApp({
      components: { PaiDirectoryPicker },
      setup() {
        return { value: "E:/work" };
      },
      template: `
        <PaiDirectoryPicker :model-value="value">
          <template #trigger>
            <button id="custom-dir-trigger" type="button">打开目录</button>
          </template>
        </PaiDirectoryPicker>
      `,
    });
    app.use(i18n);
    app.mount(host);

    (host.querySelector("#custom-dir-trigger") as HTMLButtonElement).click();
    await settle();

    expect(invokeMock).toHaveBeenCalledWith("workspace.directory.list", { path: "E:/work" });
    expect(document.body.textContent).toContain("选择此目录");

    app.unmount();
    host.remove();
  });

  it("在桌面上新建文件夹并进入新目录", async () => {
    invokeMock.mockImplementation(async (command: string, args: { path?: string; parentPath?: string; name?: string }) => {
      if (command === "workspace.directory.create") {
        expect(args).toEqual({ parentPath: "E:/work", name: "newdir" });
        return { path: "E:/work/newdir", name: "newdir" };
      }
      if (args.path === "E:/work") {
        return { path: "E:/work", directories: [] };
      }
      return { path: args.path, directories: [] };
    });

    const host = document.createElement("div");
    document.body.appendChild(host);
    const app = createApp({
      components: { PaiDirectoryPicker },
      setup() {
        return { value: "E:/work" };
      },
      template: `<PaiDirectoryPicker :model-value="value" />`,
    });
    app.use(i18n);
    app.mount(host);

    (host.querySelector("button") as HTMLButtonElement).click();
    await settle();

    const newFolderButton = Array.from(document.body.querySelectorAll("button")).find((button) =>
      String(button.textContent || "").includes("新建文件夹"),
    ) as HTMLButtonElement | undefined;
    expect(newFolderButton).toBeTruthy();
    newFolderButton!.click();
    await settle();

    const scrollArea = document.body.querySelector(".overlay-scroll-area") as HTMLElement;
    const scroller = scrollArea.querySelector(".overlay-scroll-area-scroller") as HTMLElement;
    expect(scrollArea.classList.contains("min-h-0")).toBe(true);
    expect(scrollArea.classList.contains("overflow-hidden")).toBe(true);
    expect(scroller.classList.contains("h-full")).toBe(true);
    expect(scroller.classList.contains("h-56")).toBe(false);

    const input = document.body.querySelector('input[placeholder="输入文件夹名称"]') as HTMLInputElement | null;
    expect(input).not.toBeNull();
    input!.value = "newdir";
    input!.dispatchEvent(new Event("input"));
    await settle();

    const createButton = Array.from(document.body.querySelectorAll("button")).find((button) =>
      String(button.textContent || "").trim() === "创建",
    ) as HTMLButtonElement | undefined;
    expect(createButton).toBeTruthy();
    createButton!.click();
    await settle();

    expect(invokeMock).toHaveBeenCalledWith("workspace.directory.create", {
      parentPath: "E:/work",
      name: "newdir",
    });
    expect(invokeMock).toHaveBeenCalledWith("workspace.directory.list", { path: "E:/work/newdir" });

    app.unmount();
    host.remove();
  });

  it("Web 端隐藏新建文件夹和系统目录选择器", async () => {
    capabilities.localFileSystem = false;
    capabilities.localPathPicker = false;
    invokeMock.mockResolvedValue({ path: "E:/work", directories: [] });

    const host = document.createElement("div");
    document.body.appendChild(host);
    const app = createApp({
      components: { PaiDirectoryPicker },
      setup() {
        return { value: "E:/work" };
      },
      template: `<PaiDirectoryPicker :model-value="value" />`,
    });
    app.use(i18n);
    app.mount(host);

    (host.querySelector("button") as HTMLButtonElement).click();
    await settle();

    expect(document.body.textContent).toContain("选择此目录");
    expect(document.body.textContent).not.toContain("新建文件夹");
    expect(document.body.textContent).not.toContain("使用系统目录选择器");

    app.unmount();
    host.remove();
  });
});
