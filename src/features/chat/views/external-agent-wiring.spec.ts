import { describe, expect, it } from "vitest";
import appWindowContentSource from "../../shell/components/AppWindowContent.vue?raw";
import conversationViewSource from "./ConversationView.vue?raw";
import chatViewSource from "./ChatView.vue?raw";

/**
 * 守卫：外部智能体的执行者配置必须一路传到输入面板。
 *
 * 这条链断过两次，两次都表现为「外部会话照旧摆着内部模型选择器」：
 * 一次是主聊天窗口传了、追问面板没传；一次是判定算出来了、模板没接。
 * 传参是纯机械动作，最容易在新增入口时被漏掉，所以在这里钉住每一段。
 */
const PASSED_FROM_WINDOW = ':external-agent-specs="externalAgentSpecs"';

describe("外部智能体配置的传递链", () => {
  it("窗口层把配置交给主聊天视图与两处追问面板", () => {
    const passed = appWindowContentSource.split(PASSED_FROM_WINDOW).length - 1;
    expect(
      passed,
      "AppWindowContent 里每一个聊天视图入口都要传 externalAgentSpecs；漏一个，那个入口就摆不出该 CLI 的模型",
    ).toBe(3);
  });

  it("追问面板把配置继续交给 ChatView", () => {
    expect(conversationViewSource).toContain(PASSED_FROM_WINDOW);
    expect(conversationViewSource, "props 也要声明，否则传进来会被当成普通属性丢掉").toContain(
      "externalAgentSpecs?: Record<string,",
    );
  });

  it("ChatView 把清单与当前模型交给输入面板，并接住切换", () => {
    expect(chatViewSource).toContain(':external-model-options="currentSessionExternalModels"');
    // 受控值必须走会话优先的取值函数，不能直接读人格配置里的 model：
    // 一旦有人把它改回 `currentSessionExternalSpec?.model`，在会话里换过的模型
    // 就会在界面上弹回旧值（后端已经按会话跑，显示却还是人格那份）。
    expect(chatViewSource).toContain(':external-model-value="currentSessionExternalModel"');
    expect(chatViewSource).toContain('@update:external-model="commitExternalModel"');
  });
});
