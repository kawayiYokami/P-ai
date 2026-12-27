// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from "vitest";
import { createApp, defineComponent, h, nextTick, ref } from "vue";
import { i18n } from "../../../i18n";
import ApiKeyListCard from "./ApiKeyListCard.vue";

afterEach(() => {
  document.body.innerHTML = "";
});

function mountKeyList(initial: string[]) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const keys = ref<string[]>(initial);
  const app = createApp(defineComponent({
    setup() {
      return () => h(ApiKeyListCard, {
        title: "API Keys",
        modelValue: keys.value,
        "onUpdate:modelValue": (value: string[]) => {
          keys.value = value;
        },
      });
    },
  }));
  app.use(i18n);
  app.mount(container);
  return { app, container, keys };
}

describe("ApiKeyListCard 分组与新增", () => {
  it("按行展示已有 Key，不在标题写数量徽章", async () => {
    const { app, container } = mountKeyList(["sk-one", "sk-two"]);
    await nextTick();

    expect(container.textContent).toContain("API Keys");
    expect(container.textContent).not.toContain("2 个密钥");
    expect(container.querySelectorAll("input")).toHaveLength(2);

    app.unmount();
  });

  it("新增时支持多行粘贴，自动去重并过滤已有 Key", async () => {
    const { app, container, keys } = mountKeyList(["sk-one"]);
    await nextTick();

    const addButton = Array.from(container.querySelectorAll<HTMLButtonElement>("button"))
      .find((button) => button.textContent?.includes(i18n.global.t("config.api.addApiKey")));
    expect(addButton).toBeTruthy();
    addButton!.click();
    await nextTick();

    const textarea = container.querySelector<HTMLTextAreaElement>("textarea")!;
    textarea.value = "sk-one\nsk-two\nsk-three\nsk-two";
    textarea.dispatchEvent(new Event("input", { bubbles: true }));
    await nextTick();

    const confirmButton = Array.from(container.querySelectorAll<HTMLButtonElement>("button"))
      .find((button) => button.textContent?.trim() === i18n.global.t("common.confirm"));
    expect(confirmButton).toBeTruthy();
    confirmButton!.click();
    await nextTick();

    expect(keys.value).toEqual(["sk-one", "sk-two", "sk-three"]);
    expect(container.querySelector("textarea")).toBeNull();
    expect(container.querySelectorAll("input")).toHaveLength(3);

    app.unmount();
  });
});
