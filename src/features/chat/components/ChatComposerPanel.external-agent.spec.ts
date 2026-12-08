import { describe, expect, it } from "vitest";
import { createSSRApp, h } from "vue";
import { renderToString } from "vue/server-renderer";
import ChatComposerPanel from "./ChatComposerPanel.vue";
import { i18n } from "../../../i18n";

/**
 * 守卫：外部 CLI 执行的会话，输入区不得再出现 PAI 内部模型选择器。
 *
 * 这条曾静默失效过——判定算对了、模板没接上，界面照旧显示内部模型。
 * 所以这里断言的是最终渲染出来的标记文本，而不是组件里有没有某个变量。
 */
async function render(extra: Record<string, unknown>): Promise<string> {
  const app = createSSRApp({
    render: () => h(ChatComposerPanel, {
      selectionModeEnabled: false,
      selectedMessageCount: 0,
      chatInput: "",
      instructionPresets: [],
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
      goalTitle: "",
      showSideConversationList: false,
      activeConversationId: "conv-external",
      unarchivedConversationItems: [],
      remoteImContactConversations: [],
      userAlias: "红豆",
      userAvatarUrl: "",
      personaName: "外部执行者",
      personaNameMap: {},
      defaultCreateConversationAgentId: "",
      ideContextGroups: [],
      attachedIdeContextReferences: [],
      ...extra,
    }),
  });
  app.use(i18n);
  return renderToString(app);
}

describe("ChatComposerPanel 外部智能体会话用自己的模型清单", () => {
  it("内置会话照旧显示 PAI 自己的模型", async () => {
    const html = await render({
      externalAgentActive: false,
      conversationCallPrimaryApiConfigId: "internal-model-marker",
    });
    expect(html).toContain("internal-model-marker");
  });

  it("外部智能体会话不显示 PAI 的内部模型", async () => {
    const html = await render({ externalAgentActive: true, externalModelOptions: [] });
    expect(html).not.toContain("internal-model-marker");
    expect(html).toContain("此 CLI 未报可用模型");
  });

  it("外部智能体会话用同一个选择器摆该 CLI 的模型，选中项就是 CLI 认的模型", async () => {
    const html = await render({
      externalAgentActive: true,
      externalModelOptions: [
        { id: "anthropic/claude-sonnet-4", label: "Anthropic / Claude Sonnet 4" },
        { id: "openai/gpt-5", label: "OpenAI / GPT-5" },
      ],
      externalModelValue: "openai/gpt-5",
    });
    // 选中项显示 CLI 自报的备注名，不是驱动参数里的模型键
    expect(html).toContain("GPT-5");
    expect(html, "模型键不该出现在界面上").not.toContain("openai/gpt-5");
    expect(html, "外部会话里不许再出现 PAI 的模型").not.toContain("internal-model-marker");
  });

  it("CLI 没报 name（label 回退成 id）时照旧显示模型键，不重复写一遍", async () => {
    const html = await render({
      externalAgentActive: true,
      externalModelOptions: [{ id: "gemini-3-pro-preview", label: "gemini-3-pro-preview" }],
      externalModelValue: "gemini-3-pro-preview",
    });
    expect(html).toContain("gemini-3-pro-preview");
  });
});
