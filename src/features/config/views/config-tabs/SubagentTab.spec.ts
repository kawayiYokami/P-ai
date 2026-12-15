// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick, reactive } from "vue";
import { i18n } from "../../../../i18n";

vi.mock("../../../../services/tauri-api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../../services/tauri-api")>();
  return {
    ...actual,
    invokeTauri: vi.fn(async () => null),
    onTransportNotification: vi.fn(() => () => {}),
  };
});

import SubagentTab from "./SubagentTab.vue";
import type { PersonaProfile } from "../../../../types/app";

/**
 * 守卫：子智能体页只摆三件能改的东西。
 *
 * 提示词由后端用代码内置值强制覆盖，页面上任何「能编辑提示词」的控件都是假控件；
 * 哪天真给它加了一个可编辑入口，这里当场红。
 */
function persona(overrides: Partial<PersonaProfile>): PersonaProfile {
  return {
    id: "x",
    name: "x",
    systemPrompt: "",
    createdAt: "2026-12-10T00:00:00Z",
    updatedAt: "2026-12-10T00:00:00Z",
    ...overrides,
  };
}

const WORKER = "deputy-agent";
const REVIEWER = "reviewer";
const EXPLORE = "explore-agent";

function mountTab(personas: PersonaProfile[]) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const state = reactive({ personas });
  const emitted: string[] = [];
  const app = createApp({
    render: () =>
      h(SubagentTab, {
        personas: state.personas,
        personaAvatarUrlMap: {},
        apiProviders: [],
        avatarSaving: false,
        personaSaving: false,
        personaDirty: false,
        onOpenAvatarEditor: (payload: { agentId: string }) => {
          emitted.push(`avatar:${payload.agentId}`);
        },
        onSavePersonas: () => emitted.push("save"),
        onResetPersonas: () => emitted.push("reset"),
        onAddSubagent: () => emitted.push("addSubagent"),
        onRemoveSubagent: (agentId: string) => emitted.push(`remove:${agentId}`),
      }),
  });
  app.use(i18n);
  app.mount(container);
  return { container, state, emitted };
}

const textOf = (el: Element | null) => (el?.textContent || "").trim();

afterEach(() => {
  document.body.innerHTML = "";
  vi.restoreAllMocks();
});

describe("子智能体设置页", () => {
  it("只列 isSubagent 的人格，且按固定 id 顺序排", async () => {
    const { container } = mountTab([
      persona({ id: "custom-1", name: "自定义人格" }),
      persona({ id: EXPLORE, name: "explore", isSubagent: true }),
      persona({ id: WORKER, name: "worker", isSubagent: true }),
      persona({ id: REVIEWER, name: "reviewer", isSubagent: true }),
    ]);
    await nextTick();
    const text = (container.textContent || "").trim();
    expect(text).not.toContain("自定义人格");
    // 名字输入框只有三个，正好对应三个子智能体
    const nameInputs = container.querySelectorAll<HTMLInputElement>("input[type='text']");
    expect(nameInputs.length).toBe(3);
    expect(nameInputs[0].value).toBe("worker");
    expect(nameInputs[1].value).toBe("reviewer");
    expect(nameInputs[2].value).toBe("explore");
  });

  it("内置子智能体只展示职责摘要，不把系统提示词摆到卡片上，也没有编辑控件", async () => {
    const { container } = mountTab([
      persona({
        id: WORKER,
        name: "worker",
        isSubagent: true,
        summary: "静默完成交办的单项任务",
        systemPrompt: "你是被分出来的子智能体。",
      }),
    ]);
    await nextTick();
    expect(container.textContent).toContain("静默完成交办的单项任务");
    expect(container.textContent).not.toContain("你是被分出来的子智能体。");
    // 提示词由代码固定：只展示它能做什么，不能改
    expect(container.querySelector("textarea")).toBeNull();
    expect(container.querySelector("[contenteditable]")).toBeNull();
  });

  it("新建的子智能体可以在卡片上直接写它能做什么", async () => {
    const { container, state } = mountTab([
      persona({ id: "subagent-1", name: "自定义", isSubagent: true }),
    ]);
    await nextTick();
    const area = container.querySelector<HTMLTextAreaElement>("textarea");
    expect(area).not.toBeNull();
    area!.value = "专门查数据库";
    area!.dispatchEvent(new Event("input"));
    await nextTick();
    expect(state.personas[0].systemPrompt).toBe("专门查数据库");
  });

  it("网格末尾有新建入口", async () => {
    const { container, emitted } = mountTab([
      persona({ id: WORKER, name: "worker", isSubagent: true }),
    ]);
    await nextTick();
    const add = Array.from(container.querySelectorAll<HTMLButtonElement>("button")).find((button) =>
      textOf(button).includes("新建子智能体"),
    );
    expect(add).toBeTruthy();
    add!.click();
    await nextTick();
    expect(emitted).toContain("addSubagent");
  });

  it("内置卡挂内置标、不给删除按钮；自建卡给删除并按 id 通知", async () => {
    const { container, emitted } = mountTab([
      persona({ id: WORKER, name: "worker", isSubagent: true }),
      persona({ id: "subagent-1", name: "自定义", isSubagent: true }),
    ]);
    await nextTick();
    const cards = Array.from(container.querySelectorAll<HTMLElement>(".config-grid-auto-sm > div"));
    expect(cards.length).toBe(2);

    // 同一处容器：内置卡挂标记（头像 + 模型下拉两个按钮），自建卡挂删除（多一个）
    expect(textOf(cards[0])).toContain("内置");
    expect(cards[0].querySelectorAll("button").length).toBe(2);
    expect(cards[1].querySelectorAll("button").length).toBe(3);

    const removeButton = cards[1].querySelectorAll<HTMLButtonElement>("button")[1];
    removeButton.click();
    await nextTick();
    expect(emitted).toContain("remove:subagent-1");
  });

  it("改名字直接写到人格对象上（保存仍走原有的人格保存）", async () => {
    const { container, state, emitted } = mountTab([
      persona({ id: WORKER, name: "worker", isSubagent: true }),
    ]);
    await nextTick();
    const input = container.querySelector<HTMLInputElement>("input[type='text']");
    expect(input).not.toBeNull();
    input!.value = "小黑塔";
    input!.dispatchEvent(new Event("input"));
    await nextTick();
    expect(state.personas[0].name).toBe("小黑塔");
    // 页面自己不落盘，交给既有的保存按钮
    expect(emitted).toEqual([]);
  });

  it("缺省模型是一个下拉：未配置时显示跟随会话，选快速写入哨兵值", async () => {
    const { container, state } = mountTab([
      persona({ id: WORKER, name: "worker", isSubagent: true }),
    ]);
    await nextTick();
    const trigger = container.querySelector<HTMLButtonElement>("button.select");
    expect(trigger).not.toBeNull();
    expect(textOf(trigger)).toContain("跟随会话");

    trigger!.click();
    // reka PopoverContent 内部是异步组件，多等一轮宏任务让面板挂载
    await new Promise((resolve) => setTimeout(resolve, 0));
    await nextTick();
    const quick = Array.from(document.querySelectorAll<HTMLButtonElement>("button")).find(
      (button) => textOf(button) === "快速",
    );
    expect(quick).toBeTruthy();
    quick!.click();
    await nextTick();
    expect(state.personas[0].apiConfigIds).toEqual(["role:quick"]);
    expect(textOf(container.querySelector("button.select"))).toContain("快速");
  });

  it("点头像按自己的 id 请求头像编辑器", async () => {
    const { container, emitted } = mountTab([
      persona({ id: REVIEWER, name: "reviewer", isSubagent: true }),
    ]);
    await nextTick();
    const avatarButton = container.querySelector<HTMLButtonElement>("button.avatar");
    expect(avatarButton).not.toBeNull();
    avatarButton!.click();
    await nextTick();
    expect(emitted).toEqual([`avatar:${REVIEWER}`]);
  });
});
