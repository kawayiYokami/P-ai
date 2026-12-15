// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from "vitest";
import { createApp, h, nextTick, reactive } from "vue";
import { i18n } from "../../../i18n";
import ApiModelCard from "./ApiModelCard.vue";
import { createDraftModelCard } from "../quick-setup/use-simple-setup";

afterEach(() => {
  document.body.innerHTML = "";
});

describe("ApiModelCard 折叠开关", () => {
  it("collapsible=false 时固定展开，头部不提供折叠按钮", async () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    const app = createApp({
      render: () =>
        h(ApiModelCard, {
          card: createDraftModelCard(""),
          title: "快速",
          showDelete: false,
          collapsible: false,
          embedded: true,
        }),
    });
    app.use(i18n);
    app.mount(container);
    await nextTick();

    expect(container.querySelector("[role='button']")).toBeNull();
    const buttons = Array.from(container.querySelectorAll<HTMLButtonElement>("button"));
    expect(buttons.some((button) => {
      const title = button.getAttribute("title") || "";
      return title === i18n.global.t("config.api.collapseModelCard")
        || title === i18n.global.t("config.api.expandModelCard");
    })).toBe(false);
    expect(container.querySelector("input[placeholder='model']")).not.toBeNull();

    app.unmount();
  });
});

describe("ApiModelCard 标题编辑", () => {
  it("editableTitle=false 时不渲染改名入口", async () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    const app = createApp({
      render: () =>
        h(ApiModelCard, {
          card: createDraftModelCard(""),
          title: "快速",
          showDelete: false,
          editableTitle: false,
          embedded: true,
        }),
    });
    app.use(i18n);
    app.mount(container);
    await nextTick();

    expect(
      container.querySelector(`button[title='${i18n.global.t("config.api.editDisplayName")}']`),
    ).toBeNull();

    app.unmount();
  });
});

describe("ApiModelCard 模型选择与单模型测试", () => {
  it("模型选择器使用 reka Combobox 并在弹层内提供搜索框", async () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    const app = createApp({
      render: () =>
        h(ApiModelCard, {
          card: createDraftModelCard("gpt-4o"),
          modelOptions: ["gpt-4o", "gpt-4o-mini"],
          embedded: true,
        }),
    });
    app.use(i18n);
    app.mount(container);
    await nextTick();

    expect(container.querySelector("button[aria-haspopup='listbox']")).not.toBeNull();
    container.querySelector<HTMLButtonElement>("button[aria-haspopup='listbox']")!.click();
    await nextTick();
    expect(document.body.querySelector("[role='combobox']")).not.toBeNull();

    app.unmount();
  });

  it("每个模型卡的测试按钮只触发本卡测试，模型为空时禁用", async () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    let tested = 0;
    const card = reactive(createDraftModelCard("gpt-4o"));
    const app = createApp({
      render: () =>
        h(ApiModelCard, {
          card,
          title: "快速",
          modelOptions: ["gpt-4o", "gpt-4o-mini"],
          showDelete: false,
          showConnectionTest: true,
          embedded: true,
          onTest: () => {
            tested += 1;
          },
        }),
    });
    app.use(i18n);
    app.mount(container);
    await nextTick();

    const testButton = Array.from(container.querySelectorAll<HTMLButtonElement>("button")).find(
      (button) => button.textContent?.includes(i18n.global.t("config.api.testModelConnection")),
    );
    expect(testButton).toBeTruthy();
    expect(testButton!.disabled).toBe(false);
    testButton!.click();
    expect(tested).toBe(1);

    card.model = "";
    await nextTick();
    expect(testButton!.disabled).toBe(true);

    app.unmount();
  });

  it("打开 reka 下拉并点击模型条目会选中该模型", async () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    const card = reactive(createDraftModelCard("gpt-4o"));
    const picked: string[] = [];
    const app = createApp({
      render: () =>
        h(ApiModelCard, {
          card,
          modelOptions: ["gpt-4o", "gpt-4o-mini"],
          onSelectOption: (option: string) => picked.push(option),
        }),
    });
    app.use(i18n);
    app.mount(container);
    await nextTick();

    const trigger = container.querySelector<HTMLButtonElement>("button[aria-haspopup='listbox']");
    expect(trigger).not.toBeNull();
    trigger!.click();
    await nextTick();

    const option = Array.from(document.body.querySelectorAll<HTMLElement>("[role='option']")).find(
      (item) => item.textContent?.includes("gpt-4o-mini"),
    );
    expect(option).toBeTruthy();
    option!.click();
    await nextTick();

    expect(card.model).toBe("gpt-4o-mini");
    expect(picked).toEqual(["gpt-4o-mini"]);

    app.unmount();
  });

  it("打开下拉后输入关键词会过滤出匹配模型", async () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    const card = reactive(createDraftModelCard("gpt-4o"));
    const app = createApp({
      render: () =>
        h(ApiModelCard, {
          card,
          modelOptions: ["gpt-4o", "gpt-4o-mini", "claude-3"],
        }),
    });
    app.use(i18n);
    app.mount(container);
    await nextTick();

    container.querySelector<HTMLButtonElement>("button[aria-haspopup='listbox']")!.click();
    await nextTick();
    const input = document.body.querySelector<HTMLInputElement>("[role='combobox']")!;
    input.value = "claude";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    await nextTick();

    const options = Array.from(document.body.querySelectorAll<HTMLElement>("[role='option']"))
      .map((item) => item.textContent?.trim() || "");
    expect(options).toEqual(["claude-3"]);
    expect(card.model).toBe("gpt-4o");

    app.unmount();
  });
});
