// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick, reactive, ref } from "vue";
import { i18n } from "../../../i18n";

vi.mock("../../../services/tauri-api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../services/tauri-api")>();
  return {
    ...actual,
    invokeTauri: vi.fn(async () => null),
    onTransportNotification: vi.fn(() => () => {}),
  };
});

import ChatComposerPanel from "./ChatComposerPanel.vue";
import {
  CHAT_SLASH_BUILTIN_COMMANDS,
  type ChatSlashCommand,
} from "../composables/use-chat-slash-commands";

/**
 * 守卫：`/` 是输入框唯一的指令入口。
 * 选中一条要么进输入框（旧行为）、要么什么都不发生，两种都得拦住——
 * 指令的落点是「挂成文本附件」，输入框文本必须原样不动。
 */
function mountComposer(extra: Record<string, unknown> = {}) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  // chatInput 与已挂指令都是受控 prop：先回流到 props，再派发 input 才读得到新值。
  const state = reactive({ chatInput: "" });
  const attached = ref<ChatSlashCommand[]>([]);
  const requested: string[] = [];
  const app = createApp({
    render: () =>
      h(ChatComposerPanel, {
        selectionModeEnabled: false,
        selectedMessageCount: 0,
        chatInput: state.chatInput,
        "onUpdate:chatInput": (value: string) => {
          state.chatInput = value;
        },
        slashCommands: CHAT_SLASH_BUILTIN_COMMANDS as ChatSlashCommand[],
        attachedSlashCommands: attached.value,
        onAttachSlashCommand: (command: ChatSlashCommand) => {
          if (attached.value.some((item) => item.key === command.key)) return;
          attached.value = [...attached.value, command];
        },
        onRemoveSlashCommand: (key: string) => {
          attached.value = attached.value.filter((item) => item.key !== key);
        },
        onRequestSlashCommands: () => {
          requested.push("request");
        },
        mentionEntries: [],
        selectedMentions: [],
        clipboardImages: [],
        queuedAttachmentNotices: [],
        conversationCallPrimaryApiConfigId: "",
        chatModelOptions: [],
        apiProviders: [],
        planModeEnabled: false,
        chatting: false,
        busy: false,
        frozen: false,
        goalActive: false,
        showSideConversationList: false,
        activeConversationId: "conv-slash",
        unarchivedConversationItems: [],
        remoteImContactConversations: [],
        userAlias: "红豆",
        userAvatarUrl: "",
        personaName: "队长",
        personaNameMap: {},
        defaultCreateConversationAgentId: "",
        ideContextGroups: [],
        attachedIdeContextReferences: [],
        queueVisible: true,
        ...extra,
      }),
  });
  app.use(i18n);
  app.mount(container);
  return {
    container,
    state,
    attached,
    requested,
    query: <T extends Element = HTMLElement>(selector: string) => container.querySelector<T>(selector),
    textarea: () => {
      const el = container.querySelector<HTMLTextAreaElement>("textarea");
      if (!el) throw new Error("composer textarea not found");
      return el;
    },
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
}

async function typeInto(panel: ReturnType<typeof mountComposer>, text: string) {
  // chatInput 是受控 prop：先让新文本回流到 props，再派发 input，
  // 否则处理函数读到的还是上一轮的旧文本（与真实父级下一轮渲染同构）。
  panel.state.chatInput = text;
  await nextTick();
  await nextTick();
  const textarea = panel.textarea();
  textarea.focus();
  textarea.value = text;
  textarea.setSelectionRange(text.length, text.length);
  textarea.dispatchEvent(new Event("input"));
  await nextTick();
  await nextTick();
}

afterEach(() => {
  document.body.innerHTML = "";
});

describe("输入框斜杠指令", () => {
  it("打一个斜杠弹出菜单，内置 8 项都在，并向上层要一次 skill 清单", async () => {
    const panel = mountComposer();
    await typeInto(panel, "/");

    expect(panel.query("[data-slash-panel]"), "斜杠必须弹菜单").not.toBeNull();
    const rows = panel.container.querySelectorAll("[data-slash-option-index]");
    expect(rows).toHaveLength(CHAT_SLASH_BUILTIN_COMMANDS.length);
    // 每行行首都要有图标：漏一个就等于这行跟别行不同构
    for (const row of Array.from(rows)) {
      expect(row.querySelector("svg"), "菜单每行必须有图标").not.toBeNull();
    }
    expect(panel.requested.length).toBeGreaterThan(0);

    panel.unmount();
  });

  it("skill 行只显示英文技能名，不带斜杠", async () => {
    const skill: ChatSlashCommand = {
      key: "skill:agent-office",
      kind: "skill",
      name: "agent-office",
      icon: "code",
      description: "代办 Word、Excel、PPT",
      prompt: "/agent-office\nApply the `agent-office` skill to this request.",
    };
    const panel = mountComposer({
      slashCommands: [...CHAT_SLASH_BUILTIN_COMMANDS, skill],
    });
    await typeInto(panel, "/agent");

    const rows = Array.from(panel.container.querySelectorAll("[data-slash-option-index]"));
    expect(rows).toHaveLength(1);
    // 斜杠是输入框的触发符，不是技能名的一部分：skill 行拼上 `/` 会让人以为它能当指令键入。
    expect(rows[0].textContent).toContain("agent-office");
    expect(rows[0].textContent).not.toContain("/agent-office");

    panel.unmount();
  });

  it("用中文名也能搜到内置指令", async () => {
    const panel = mountComposer();
    await typeInto(panel, "/计划");

    const rows = Array.from(panel.container.querySelectorAll("[data-slash-option-index]"));
    expect(rows.length, "输入 /计划 必须能筛出 plan 这一行").toBeGreaterThan(0);
    expect(rows[0].textContent).toContain("/plan");

    panel.unmount();
  });

  it("输入法预输入时也能激活搜索", async () => {
    const panel = mountComposer();
    const el = panel.textarea();
    el.focus();
    // 预输入期间 Vue 的 v-model 不回流：受控 prop 还是空的，DOM 上已有「/计划」。
    el.value = "/计划";
    el.setSelectionRange(3, 3);
    el.dispatchEvent(new InputEvent("input", { isComposing: true }));
    await nextTick();
    await nextTick();

    expect(panel.query("[data-slash-panel]"), "预输入也要弹出菜单").not.toBeNull();
    const rows = Array.from(panel.container.querySelectorAll("[data-slash-option-index]"));
    expect(rows[0]?.textContent).toContain("/plan");

    panel.unmount();
  });

  it("继续输入按名称过滤", async () => {
    const panel = mountComposer();
    await typeInto(panel, "/co");

    const rows = Array.from(panel.container.querySelectorAll("[data-slash-option-index]"));
    expect(rows).toHaveLength(1);
    expect(rows[0].textContent).toContain("/compact");

    panel.unmount();
  });

  it("选中文本类指令后挂成附件、输入框文本不动", async () => {
    const panel = mountComposer();
    await typeInto(panel, "/go");

    panel.query<HTMLButtonElement>("[data-slash-option-index]")?.click();
    await nextTick();
    await nextTick();

    expect(panel.attached.value.map((item) => item.name)).toEqual(["goal"]);
    expect(panel.textarea().value, "选中指令不该往输入框里写正文").toBe("");
    const chip = panel.container.querySelector(".badge");
    expect(chip?.textContent).toContain("/goal");
    expect(chip?.querySelector("svg"), "附件区的指令标签也要带图标").not.toBeNull();
    // 胶囊只显示 /名称，具体注入什么得靠悬停看：title 里要有正文原文。
    expect(chip?.getAttribute("title"), "悬停必须能看到这条指令真正要注入的正文").toContain(
      "Pursue this as a goal",
    );

    panel.unmount();
  });

  it("直接动作类指令点下就执行，不挂附件", async () => {
    const trimmed: string[] = [];
    const planMode: boolean[] = [];
    const panel = mountComposer({
      onTrimConversation: () => trimmed.push("trim"),
      "onUpdate:planModeEnabled": (value: boolean) => planMode.push(value),
    });

    await typeInto(panel, "/compact");
    panel.query<HTMLButtonElement>("[data-slash-option-index]")?.click();
    await nextTick();
    await nextTick();
    expect(trimmed, "选中 /compact 必须立刻触发压缩").toEqual(["trim"]);
    expect(panel.attached.value, "直接动作不该留下附件").toHaveLength(0);

    await typeInto(panel, "/plan");
    panel.query<HTMLButtonElement>("[data-slash-option-index]")?.click();
    await nextTick();
    await nextTick();
    expect(planMode, "选中 /plan 必须打开计划模式").toEqual([true]);
    expect(panel.attached.value, "直接动作不该留下附件").toHaveLength(0);

    panel.unmount();
  });

  it("/plan 是切换：已经开着就关掉", async () => {
    const planMode: boolean[] = [];
    const panel = mountComposer({
      planModeEnabled: true,
      "onUpdate:planModeEnabled": (value: boolean) => planMode.push(value),
    });

    await typeInto(panel, "/plan");
    panel.query<HTMLButtonElement>("[data-slash-option-index]")?.click();
    await nextTick();
    await nextTick();

    expect(planMode, "计划模式已开着时再选一次要关掉").toEqual([false]);

    panel.unmount();
  });

  it("/wheel 也是切换：开着就关、关着就开", async () => {
    const wheelchair: boolean[] = [];
    const panel = mountComposer({
      wheelchairModeEnabled: true,
      "onUpdate:wheelchairModeEnabled": (value: boolean) => wheelchair.push(value),
    });

    await typeInto(panel, "/wheel");
    panel.query<HTMLButtonElement>("[data-slash-option-index]")?.click();
    await nextTick();
    await nextTick();
    expect(wheelchair, "轮椅模式已开着时再选一次要关掉").toEqual([false]);
    expect(panel.attached.value, "直接动作不该留下附件").toHaveLength(0);

    panel.unmount();

    const off: boolean[] = [];
    const panel2 = mountComposer({
      wheelchairModeEnabled: false,
      "onUpdate:wheelchairModeEnabled": (value: boolean) => off.push(value),
    });
    await typeInto(panel2, "/wheel");
    panel2.query<HTMLButtonElement>("[data-slash-option-index]")?.click();
    await nextTick();
    await nextTick();
    expect(off, "关着时选中要打开").toEqual([true]);

    panel2.unmount();
  });

  it("紧贴文字的斜杠不弹菜单", async () => {
    const panel = mountComposer();
    await typeInto(panel, "查看 a/co");

    expect(panel.query("[data-slash-panel]")).toBeNull();

    panel.unmount();
  });
});
