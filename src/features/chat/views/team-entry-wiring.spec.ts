import { describe, expect, it } from "vitest";
import appWindowContentSource from "../../shell/components/AppWindowContent.vue?raw";
import chatViewSource from "./ChatView.vue?raw";

/**
 * 守卫：两个新入口各自接的是哪条既有链路。
 *
 * - 工具栏队友按钮 → ChatView `openTeamMember` → AppWindowContent `openTeamMemberFromHome`
 *   （切到队员面板 + 激活该会话；不另造一条打开链路）
 * - 队员栏加号 → TeamRecruitMenu `recruit` → AppWindowContent `recruitTeamMemberFromToolbar`
 *   → 既有的 `handleTeamManageRecruit`（`conversation.teamRecruit`）→ 切到新队员会话
 *
 * 传参与接线是纯机械动作，最容易在下一个入口加进来时被漏掉或复制成第二份真相；
 * AppWindowContent 体量大到无法在测试环境里挂载，所以这里钉源码接线，行为由
 * `TeamRecruitMenu.spec.ts` 与 `ChatWorkspaceToolbar.team-entry.spec.ts` 覆盖。
 */
describe("队友入口的接线", () => {
  it("工具栏拿到队友数据，并把选中项抛给宿主的打开链路", () => {
    expect(chatViewSource).toContain(':team-members="teamMembers"');
    expect(chatViewSource).toContain(':team-member-avatar-url-map="props.personaAvatarUrlMap"');
    expect(
      chatViewSource,
      "点队友项必须走既有的 openTeamMember（→ openTeamMemberFromHome），不要在这里另开一条",
    ).toContain('@select-team-member="$emit(\'openTeamMember\', $event)"');
  });

  it("队友按钮任何时候都在，不受会话能否拥有名册影响", () => {
    expect(chatViewSource, "工具栏队友按钮不能再挂显示条件").not.toContain("show-team-button");
  });

  it("队伍面板的数字框按钮常驻（标签不溢出也在），不另造第二颗", () => {
    expect(chatViewSource).toContain(
      ':persistent-more-count="chatRightPanelMode === \'teamMember\' ? activeTeamMemberCount : undefined"',
    );
    expect(chatViewSource).not.toContain("data-team-roster-trigger");
  });

  it("队员溢出菜单只能点击打开，悬停不能弹卡片", () => {
    expect(
      chatViewSource,
      "右上角队员菜单不能跟随悬停展开；只有点击数字按钮才打开",
    ).toContain(':open-more-on-hover="chatRightPanelMode !== \'teamMember\'"');
  });

  it("队员栏加号换成招募下拉，追问栏加号仍是新建空白会话", () => {
    expect(chatViewSource).toContain("<TeamRecruitMenu");
    expect(chatViewSource).toContain("v-if=\"chatRightPanelMode === 'teamMember'\"");
    expect(chatViewSource).toContain(':leader-agent-id="String(props.activeAgentId || \'\')"');
    expect(chatViewSource).toContain('@recruit="$emit(\'recruitTeamMember\', $event)"');
    // 追问栏那颗按钮原样保留
    expect(chatViewSource).toContain('@click="emit(\'openSideChatNewPage\')"');
  });

  it("窗口层把招募接到既有的 handleTeamManageRecruit，并回吐忙碌与错误", () => {
    expect(appWindowContentSource).toContain('@recruit-team-member="recruitTeamMemberFromToolbar"');
    expect(appWindowContentSource).toContain(':team-recruit-busy="teamManageRecruiting"');
    expect(appWindowContentSource).toContain(':team-recruit-error="teamManageError"');

    // 招募命令只有这一处调用：界面新入口必须是复用，不是第二份实现
    const invokeSites = appWindowContentSource.split('"conversation.teamRecruit"').length - 1;
    expect(invokeSites, "招募只能有一个调用点，多出来就是第二份真相").toBe(1);

    // 失败原因必须能被界面读到（否则下拉里只有一行空白）
    expect(appWindowContentSource).toContain("teamManageError.value = error instanceof Error ? error.message : String(error)");
  });

  it("招募成功后切到新队员会话，拿不到会话 id 就不猜", () => {
    const start = appWindowContentSource.indexOf("async function recruitTeamMemberFromToolbar");
    expect(start, "招募入口函数必须存在").toBeGreaterThan(-1);
    const body = appWindowContentSource.slice(start, start + 900);

    expect(body).toContain("await handleTeamManageRecruit([agentId])");
    expect(body).toContain("openTeamMemberFromHome(createdConversationId)");
    // 拿不到 id 时不落到「打开第一个队员」这类猜测，而是补一条可见提示
    expect(body).toContain('props.t("chat.teamMember.recruitFailedGeneric")');
  });
});
