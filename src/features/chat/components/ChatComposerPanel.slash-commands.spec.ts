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

describe("管理输入临时只读", () => {
  it("频道切到历史不消费草稿，返回会话后才可发送", async () => {
    const onSendChat = vi.fn();
    const options = reactive({ readOnly: false, onSendChat });
    const panel = mountComposer(options);
    try {
      await typeInto(panel, "只给负责人的草稿");
      const textarea = panel.textarea();
      const enter = () => textarea.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
      options.readOnly = true;
      await nextTick();
      expect(textarea.disabled).toBe(true);
      enter();
      expect(onSendChat).not.toHaveBeenCalled();
      options.readOnly = false;
      await nextTick();
      expect(panel.textarea()).toBe(textarea);
      expect(textarea.value).toBe("只给负责人的草稿");
      enter();
      expect(onSendChat).toHaveBeenCalledTimes(1);
    } finally {
      panel.unmount();
    }
  });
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
    await typeInto(panel, "/持续目标");

    const rows = Array.from(panel.container.querySelectorAll("[data-slash-option-index]"));
    expect(rows.length, "输入 /持续目标 必须能筛出 goal 这一行").toBeGreaterThan(0);
    expect(rows[0].textContent).toContain("goal");

    panel.unmount();
  });

  it("输入法预输入时也能激活搜索", async () => {
    const panel = mountComposer();
    const el = panel.textarea();
    el.focus();
    // 预输入期间 Vue 的 v-model 不回流：受控 prop 还是空的，DOM 上已有「/持续目标」。
    el.value = "/持续目标";
    el.setSelectionRange(5, 5);
    el.dispatchEvent(new InputEvent("input", { isComposing: true }));
    await nextTick();
    await nextTick();

    expect(panel.query("[data-slash-panel]"), "预输入也要弹出菜单").not.toBeNull();
    const rows = Array.from(panel.container.querySelectorAll("[data-slash-option-index]"));
    expect(rows[0]?.textContent).toContain("goal");

    panel.unmount();
  });

  it("继续输入按名称过滤", async () => {
    const panel = mountComposer();
    await typeInto(panel, "/te");

    const rows = Array.from(panel.container.querySelectorAll("[data-slash-option-index]"));
    expect(rows).toHaveLength(1);
    expect(rows[0].textContent).toContain("teamwork");

    panel.unmount();
  });

  it("行内只有图标、英文指令名和描述，输入的字符染主题色", async () => {
    const panel = mountComposer();
    await typeInto(panel, "/go");

    const row = panel.container.querySelector("[data-slash-option-index]");
    expect(row?.querySelector("svg"), "行首是图标").not.toBeNull();
    expect(row?.textContent).toContain("goal");
    expect(row?.textContent, "名称后面不再挂一条 /goal 等宽标签").not.toContain("/goal");
    const hit = Array.from(row?.querySelectorAll("span") ?? []).find(
      (el) => el.textContent === "go" && el.classList.contains("text-primary"),
    );
    expect(hit, "输入的 go 必须染主题色").toBeTruthy();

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
    expect(chip?.textContent, "胶囊里不写斜杠，斜杠是输入框的触发符").toContain("goal");
    expect(chip?.textContent).not.toContain("/goal");
    expect(chip?.querySelector("svg"), "附件区的指令标签也要带图标").not.toBeNull();
    expect(chip?.getAttribute("title"), "不许用原生 title 当提示").toBeNull();

    panel.unmount();
  });

  it("悬停指令胶囊时弹出不被裁剪的浮层", async () => {
    vi.useFakeTimers();
    const panel = mountComposer();
    await typeInto(panel, "/go");
    panel.query<HTMLButtonElement>("[data-slash-option-index]")?.click();
    await nextTick();
    await nextTick();

    const chip = panel.container.querySelector(".badge");
    const anchor = chip?.parentElement;
    expect(anchor, "胶囊必须挂在一个可悬停的锚点上").not.toBeNull();
    anchor?.dispatchEvent(new Event("mouseenter"));
    await vi.advanceTimersByTimeAsync(200);
    await nextTick();

    const tip = document.querySelector('[role="tooltip"]');
    expect(tip, "悬停必须弹提示").not.toBeNull();
    expect(tip?.textContent, "提示里是这条指令真正要注入的正文").toContain(
      "Create a goal for this task",
    );
    // 名字与 /命令名 已经显示在胶囊上，提示里不再复述这两行。
    expect(tip?.textContent).not.toContain("/goal");
    expect(tip?.textContent).not.toContain("持续目标");
    // 关键：伪元素提示会被输入面板的 overflow 容器整块裁掉，浮层必须 teleport 到 body 之外。
    expect(panel.container.contains(tip), "浮层必须脱离输入面板的裁剪容器").toBe(false);

    anchor?.dispatchEvent(new Event("mouseleave"));
    await nextTick();
    expect(document.querySelector('[role="tooltip"]'), "移开就收起").toBeNull();

    panel.unmount();
    vi.useRealTimers();
  });

  it("压缩指令点下就执行，不挂附件", async () => {
    let trimmed = 0;
    const panel = mountComposer({ onTrimConversation: () => (trimmed += 1) });
    await typeInto(panel, "/com");

    const row = Array.from(panel.container.querySelectorAll<HTMLButtonElement>("[data-slash-option-index]"))
      .find((item) => item.textContent?.includes("compact"));
    expect(row, "/com 要能筛出 compact").toBeTruthy();
    row?.click();
    await nextTick();
    await nextTick();

    expect(trimmed).toBe(1);
    expect(panel.attached.value).toEqual([]);
    expect(panel.textarea().value).toBe("");

    panel.unmount();
  });

  it("计划模式指令是切换：关着点一下开，开着点一下关", async () => {
    const toggles: boolean[] = [];
    const offPanel = mountComposer({
      planModeEnabled: false,
      "onUpdate:planModeEnabled": (value: boolean) => toggles.push(value),
    });
    await typeInto(offPanel, "/pl");
    const openRow = Array.from(offPanel.container.querySelectorAll<HTMLButtonElement>("[data-slash-option-index]"))
      .find((item) => item.textContent?.includes("plan"));
    openRow?.click();
    await nextTick();
    expect(toggles, "关着的时候点一下要打开").toEqual([true]);
    expect(offPanel.attached.value).toEqual([]);
    offPanel.unmount();

    const onPanel = mountComposer({
      planModeEnabled: true,
      "onUpdate:planModeEnabled": (value: boolean) => toggles.push(value),
    });
    await typeInto(onPanel, "/pl");
    const closeRow = Array.from(onPanel.container.querySelectorAll<HTMLButtonElement>("[data-slash-option-index]"))
      .find((item) => item.textContent?.includes("plan"));
    closeRow?.click();
    await nextTick();
    expect(toggles, "开着的时候点一下要关闭，不是再打开一次").toEqual([true, false]);
    onPanel.unmount();
  });

  it("轮椅模式指令同样是切换", async () => {
    const toggles: boolean[] = [];
    const panel = mountComposer({
      wheelchairModeEnabled: true,
      "onUpdate:wheelchairModeEnabled": (value: boolean) => toggles.push(value),
    });
    await typeInto(panel, "/wh");
    const row = Array.from(panel.container.querySelectorAll<HTMLButtonElement>("[data-slash-option-index]"))
      .find((item) => item.textContent?.includes("wheel"));
    expect(row, "/wh 要能筛出 wheel").toBeTruthy();
    row?.click();
    await nextTick();

    expect(toggles).toEqual([false]);
    expect(panel.attached.value).toEqual([]);
    panel.unmount();
  });

  it("紧贴文字的斜杠不弹菜单", async () => {
    const panel = mountComposer();
    await typeInto(panel, "查看 a/co");

    expect(panel.query("[data-slash-panel]")).toBeNull();

    panel.unmount();
  });
});
