// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from "vitest";
import { createApp, h, nextTick, reactive } from "vue";
import { i18n } from "../../../i18n";
import type { ApiConfigItem } from "../../../types/app";
import ChatModelEffortAdjuster from "./ChatModelEffortAdjuster.vue";

/**
 * 思考档位滑块的守卫。
 *
 * 这条滑块是配置页、聊天输入面板、外部智能体卡片三处共用的唯一档位入口，
 * 而它此前只有「被别处用例间接带过」的覆盖。这里锁两件独立于调用方的事：
 * - 滑块上的档位顺序由档位强度决定，与调用方传入的顺序无关；
 * - 索引与档位值一一对应：推到第几位，emit 出来的就是那一位的配置项 id。
 *
 * 不用键盘驱动：`AppRangeSlider` 是原生 `input[type=range]`，没有自定义
 * keydown，happy-dom 不会把 ArrowRight 翻译成 value 变更 + `input` 事件。
 */

function item(id: string, effort: string): ApiConfigItem {
  return {
    id: `prov::${id}`,
    name: "prov/model",
    model: "model-a",
    reasoningEffort: effort,
  } as ApiConfigItem;
}

async function mount(options: ApiConfigItem[], selectedId: string) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const selected: string[] = [];
  // 选中值随选择回写，模拟父组件用 v-model 接住 emit 之后的行为
  const state = reactive({ selectedId });
  const app = createApp({
    render: () =>
      h(ChatModelEffortAdjuster, {
        options,
        selectedId: state.selectedId,
        onSelect: (value: string) => {
          state.selectedId = value;
          selected.push(value);
        },
      }),
  });
  app.use(i18n);
  app.mount(container);
  await nextTick();

  const slider = () => container.querySelector<HTMLInputElement>("input[type='range']");

  return {
    selected,
    slider,
    /** 把滑块推到第 index 位，等同用户拖动一格。 */
    async pushTo(index: number) {
      const node = slider();
      if (!node) throw new Error("effort slider not found");
      node.value = String(index);
      node.dispatchEvent(new Event("input"));
      await nextTick();
      await nextTick();
    },
    unmount() {
      app.unmount();
      container.remove();
    },
  };
}

afterEach(() => {
  document.body.innerHTML = "";
});

describe("思考档位滑块", () => {
  it("档位按强度排在滑块上，与调用方传入顺序无关", async () => {
    // 故意乱序传入：high → low → medium
    const view = await mount([item("h", "high"), item("l", "low"), item("m", "medium")], "prov::l");

    expect(view.slider()?.max).toBe("2");
    // 选中的是 low：排序后它落在第 0 位，滑块读出的档位文案就是「低」
    expect(view.slider()?.getAttribute("aria-valuetext")).toBe(
      i18n.global.t("config.api.reasoningLow"),
    );

    view.unmount();
  });

  it("推到最后一位 emit 的是最强档，推到第一位是最弱档", async () => {
    const view = await mount([item("h", "high"), item("l", "low"), item("m", "medium")], "prov::h");

    await view.pushTo(0);
    expect(view.selected[view.selected.length - 1]).toBe("prov::l");
    // 滑块读出的档位文案也必须是最弱档：只看 emit 值会被「没排序、恰好落在原位」骗过
    expect(view.slider()?.getAttribute("aria-valuetext")).toBe(
      i18n.global.t("config.api.reasoningLow"),
    );

    await view.pushTo(2);
    expect(view.selected[view.selected.length - 1]).toBe("prov::h");
    expect(view.slider()?.getAttribute("aria-valuetext")).toBe(
      i18n.global.t("config.api.reasoningHigh"),
    );

    view.unmount();
  });

  it("只有一档时滑块禁用，推它不产生选择", async () => {
    const view = await mount([item("h", "high")], "prov::h");

    expect(view.slider()?.disabled).toBe(true);
    await view.pushTo(0);
    expect(view.selected).toEqual([]);

    view.unmount();
  });

  it("推回当前已选中的位置不重复 emit", async () => {
    const view = await mount([item("l", "low"), item("h", "high")], "prov::h");

    await view.pushTo(1);
    expect(view.selected).toEqual([]);

    view.unmount();
  });
});
