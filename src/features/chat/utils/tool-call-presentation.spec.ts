import { describe, expect, it } from "vitest";
import { createToolCallPresentation } from "./tool-call-presentation";

function createPresentation(agentNames: Record<string, string> = {}) {
  const dictionary: Record<string, string> = {
    "status.toolTimeline.actionBackground": "后台任务",
    "status.toolTimeline.actionConfig": "配置 PAI",
    "status.toolTimeline.actionConnectMcp": "链接到",
    "status.toolTimeline.actionContactSendFiles": "发送附件",
    "status.toolTimeline.actionDeepRecall": "深度回忆",
    "status.toolTimeline.actionDelegate": "委托",
    "status.toolTimeline.actionDelete": "删除文件",
    "status.toolTimeline.actionExec": "执行命令",
    "status.toolTimeline.actionCodeExecution": "执行代码",
    "status.toolTimeline.actionFetch": "访问网页",
    "status.toolTimeline.actionGetSession": "查询会话",
    "status.toolTimeline.actionGoal": "目标",
    "status.toolTimeline.actionImageEdit": "编辑图片",
    "status.toolTimeline.actionImageGenerate": "生成图片",
    "status.toolTimeline.actionInformSession": "通知会话",
    "status.toolTimeline.actionListDir": "浏览目录",
    "status.toolTimeline.actionMeme": "保存表情",
    "status.toolTimeline.actionMove": "移动文件",
    "status.toolTimeline.actionOperate": "桌面操作",
    "status.toolTimeline.actionWindows": "窗口操作",
    "status.toolTimeline.windowsList": "列举窗口",
    "status.toolTimeline.windowsActivate": "激活窗口 {id}",
    "status.toolTimeline.windowsMoreSteps": "另 {count} 步",
    "status.toolTimeline.actionGetTool": "取用工具",
    "status.toolTimeline.actionAutomation": "自动化",
    "status.toolTimeline.automationGet": "查看托管入口",
    "status.toolTimeline.automationReload": "重读清单",
    "status.toolTimeline.actionKanban": "维护议题看板",
    "status.toolTimeline.actionKanbanList": "查看议题看板",
    "status.toolTimeline.actionKanbanCreate": "创建议题",
    "status.toolTimeline.actionKanbanUpdate": "更新议题",
    "status.toolTimeline.actionKanbanSetPlan": "设置议题计划",
    "status.toolTimeline.kanbanAllStatuses": "全部",
    "status.toolTimeline.kanbanNewIssue": "新议题",
    "status.toolTimeline.kanbanIssueCount": "共 {count} 条",
    "status.toolTimeline.actionContactReply": "回复联系人",
    "status.toolTimeline.actionContactNoReply": "本轮不回复",
    "status.toolTimeline.contactCurrent": "当前联系人",
    "chat.kanban.status.discussing": "待议",
    "chat.kanban.status.todo": "待办",
    "chat.kanban.status.in_progress": "解决中",
    "chat.kanban.status.in_review": "待审",
    "chat.kanban.status.blocked": "阻塞",
    "chat.kanban.status.done": "已完成",
    "status.toolTimeline.actionPatch": "应用补丁",
    "status.toolTimeline.actionPlan": "计划",
    "status.toolTimeline.actionRead": "阅读",
    "status.toolTimeline.actionRecall": "检索记忆",
    "status.toolTimeline.actionRemember": "记录记忆",
    "status.toolTimeline.actionSearch": "搜索文件",
    "status.toolTimeline.actionTimer": "定时",
    "status.toolTimeline.actionTeamInfo": "查看队伍",
    "status.toolTimeline.actionTeamCandidates": "查看候选",
    "status.toolTimeline.teamCandidatesSummary": "可招募名单",
    "status.toolTimeline.actionTeamRead": "读队员消息",
    "status.toolTimeline.actionTeamRecruit": "招募队员",
    "status.toolTimeline.actionTeamReport": "汇报队长",
    "status.toolTimeline.actionTeamDismissMember": "请离队员",
    "status.toolTimeline.actionTeamSend": "发送给队员",
    "status.toolTimeline.teamScopeActive": "当前队员",
    "status.toolTimeline.teamScopeHistory": "历史队员",
    "status.toolTimeline.actionTodo": "待办清单",
    "status.toolTimeline.actionWrapUp": "收尾",
    "status.toolTimeline.actionMarkChapter": "章节标记",
    "status.toolTimeline.actionQuestion": "会话提问",
    "status.toolTimeline.todoAdvance": "推进下一步",
    "status.toolTimeline.todoDoneSteps": "完成第 {steps} 步",
    "status.toolTimeline.todoItems": "共 {count} 项",
    "status.toolTimeline.todoStartStep": "开始第 {step} 步",
    "status.toolTimeline.actionUpdate": "更新",
    "status.toolTimeline.actionWait": "等待",
    "status.toolTimeline.actionWebSearch": "搜索网页",
    "status.toolTimeline.actionWrite": "写入文件",
    "status.toolTimeline.checkArgs": "查看参数",
    "status.toolTimeline.missingArgs": "缺少参数",
  };

  return createToolCallPresentation({
    t: (key, params) => {
      const match = dictionary[key];
      if (match) {
        if (params && Object.keys(params).length > 0) {
          return Object.entries(params).reduce(
            (acc, [name, value]) => acc.replace(new RegExp(`\\{${name}\\}`, "g"), String(value)),
            match,
          );
        }
        return match;
      }
      const name = key.split(".").pop() || key;
      return params && Object.keys(params).length > 0 ? `${name}:${JSON.stringify(params)}` : name;
    },
    agentName: (id) => agentNames[id] || id,
  });
}

describe("createToolCallPresentation", () => {
  it("委派：智能体与任务正文都进摘要，不显示 mode / prompt 键名", () => {
    const presentation = createPresentation({ persona1: "八重神子" });

    const legacy = presentation.toolCallSemanticPresentation({
      name: "delegate",
      argsText: JSON.stringify({
        agent_id: "persona1",
        goal: "直接回答：你今年多大？说说你的年龄，或者你愿意讲的关于年龄的说法。不用铺垫，一句话答就行。",
        mode: "guided",
      }),
    });
    expect(legacy.action).toBe("委托");
    expect(legacy.summary).toBe("八重神子 直接回答：你今年多大？说说你的年龄，或者你愿意讲的...");
    expect(legacy.text).toBe(`委托 ${legacy.summary}`);
    expect(legacy.summary).not.toContain("mode:");
    expect(legacy.summary).not.toContain("goal:");

    // 实际 delegate 参数是 targetAgent / prompt：两者都报，正文截短
    const native = presentation.toolCallSemanticPresentation({
      name: "delegate",
      argsText: JSON.stringify({
        targetAgent: "reviewer",
        prompt: "审查工作区未提交改动（仓库 E:/github/easy_call_ai，只改一个文件）",
        mode: "wait",
      }),
    });
    expect(native.action).toBe("委托");
    expect(native.summary).toBe("reviewer 审查工作区未提交改动（仓库 E:/github/e...");
    expect(native.text).toBe(`委托 ${native.summary}`);
    expect(native.summary).not.toContain("mode");
    expect(native.summary).not.toContain("prompt:");

    // agent 别名同样认
    const alias = presentation.toolCallSemanticPresentation({
      name: "delegate",
      argsText: JSON.stringify({ agent: "reviewer", instruction: "只读检查" }),
    });
    expect(alias.summary).toBe("reviewer 只读检查");

    // 只有智能体时报智能体；没有智能体时用正文；都没有时不拼整包参数
    const agentOnly = presentation.toolCallSemanticPresentation({
      name: "delegate",
      argsText: JSON.stringify({ agent_id: "reviewer", mode: "wait" }),
    });
    expect(agentOnly.summary).toBe("reviewer");

    const promptOnly = presentation.toolCallSemanticPresentation({
      name: "delegate",
      argsText: JSON.stringify({ prompt: "在仓库里找打断与取消的实现" }),
    });
    expect(promptOnly.summary).toBe("在仓库里找打断与取消的实现");

    const missing = presentation.toolCallSemanticPresentation({
      name: "delegate",
      argsText: JSON.stringify({ mode: "wait" }),
    });
    expect(missing.summary).toBe("缺少参数");
  });

  it("工具参数缺失或不认识时用短文案兜底，不把整包参数拼进摘要", () => {
    const presentation = createPresentation();

    const waited = presentation.toolCallSemanticPresentation({
      name: "wait",
      argsText: JSON.stringify({ ms: 500 }),
    });
    expect(waited.summary).toBe("500ms");

    const cases: { name: string; expected: string }[] = [
      { name: "config", expected: "查看参数" },
      { name: "update_todo", expected: "缺少参数" },
      { name: "create_goal", expected: "缺少参数" },
      { name: "inform_session", expected: "缺少参数" },
      { name: "task", expected: "缺少参数" },
      { name: "deeprecall", expected: "缺少参数" },
      { name: "deeprecall_context", expected: "缺少参数" },
      { name: "remember", expected: "缺少参数" },
      { name: "fetch", expected: "缺少参数" },
      { name: "websearch", expected: "缺少参数" },
      { name: "operate", expected: "缺少参数" },
      { name: "windows", expected: "缺少参数" },
      { name: "wait", expected: "缺少参数" },
      { name: "contact_send_files", expected: "缺少参数" },
      { name: "meme", expected: "缺少参数" },
      { name: "image_generate", expected: "缺少参数" },
      { name: "image_to_video", expected: "缺少参数" },
      { name: "image_edit", expected: "缺少参数" },
      { name: "find", expected: "缺少参数" },
      { name: "team_recruit", expected: "缺少参数" },
      { name: "team_send", expected: "缺少参数" },
      { name: "team_read", expected: "缺少参数" },
      { name: "team_report", expected: "缺少参数" },
      { name: "team_dismiss_member", expected: "缺少参数" },
      { name: "get_tool", expected: "缺少参数" },
    ];

    for (const item of cases) {
      const result = presentation.toolCallSemanticPresentation({
        name: item.name,
        argsText: JSON.stringify({ unknown_key: "secret" }),
      });
      expect(result.summary).toBe(item.expected);
      expect(result.text).not.toContain("unknown_key");
    }
  });

  it("阅读媒体：描述进摘要行，一眼看出这次读它是为了核对什么", () => {
    const presentation = createPresentation();
    const result = presentation.toolCallSemanticPresentation({
      name: "read_media",
      argsText: JSON.stringify({
        path: "E:\\github\\paimonhome\\.meme\\agent-1790971569\\出神.webp",
        description: "描述这张表情图的内容与风格",
      }),
    });

    expect(result.action).toBe("阅读");
    expect(result.summary).toBe("出神.webp");
    expect(result.extra).toBe("（描述这张表情图的内容与风格）");
    expect(result.text).toBe("阅读 出神.webp（描述这张表情图的内容与风格）");
  });

  it("阅读媒体：文件名过长时中间省略并保留扩展名，给括号里的描述留位置", () => {
    const presentation = createPresentation();
    const result = presentation.toolCallSemanticPresentation({
      name: "read_media",
      argsText: JSON.stringify({
        path: "E:\\P-ai\\data\\media\\这是一个非常非常长的文件名_2026年11月06日_预览2.png",
        description: "核对深蓝底经营业绩页",
      }),
    });

    expect(result.summary).toBe("这是一个非常非…6日_预览2.png");
    expect(result.summary.length).toBe(18);
    expect(result.text).toBe("阅读 这是一个非常非…6日_预览2.png（核对深蓝底经营业绩页）");
  });

  it("阅读媒体：描述过长时尾部截断，不把整段说明塞进摘要行", () => {
    const presentation = createPresentation();
    const result = presentation.toolCallSemanticPresentation({
      name: "read_media",
      argsText: JSON.stringify({
        path: "E:\\P-ai\\data\\media\\p4.png",
        description: "核对这张深蓝底经营业绩页里的关键数字、图表标注与单位口径",
      }),
    });

    expect(result.extra).toBe("（核对这张深蓝底经营业绩页里的关键数字、图表...）");
  });

  it("阅读文件：文件名过长时同样中间省略，行号区间仍然保留", () => {
    const presentation = createPresentation();
    const result = presentation.toolCallSemanticPresentation({
      name: "read",
      argsText: JSON.stringify({
        absolute_path: "E:\\repo\\src\\QQ_2026-11-06_08-44-17.png",
        start_line: 10,
        end_line: 20,
      }),
    });

    expect(result.summary).toBe("QQ_2026…-44-17.png");
    expect(result.lineRange).toBe("#10-20");
  });

  it("阅读文件：提取纯文件名、扩展名及行号区间", () => {
    const presentation = createPresentation();
    const result = presentation.toolCallSemanticPresentation({
      name: "read",
      argsText: JSON.stringify({
        absolute_path: "E:\\github\\easy_call_ai\\src\\agentStore.ts",
        start_line: 1090,
        end_line: 1210,
      }),
    });

    expect(result.action).toBe("阅读");
    expect(result.summary).toBe("agentStore.ts");
    expect(result.fileExt).toBe("ts");
    expect(result.lineRange).toBe("#1090-1210");
    expect(result.text).toBe("阅读 agentStore.ts #1090-1210");
  });

  it("阅读文件：支持 offset 和 limit 转化为区间", () => {
    const presentation = createPresentation();
    const result = presentation.toolCallSemanticPresentation({
      name: "read_file",
      argsText: JSON.stringify({
        path: "/repo/src/components/ChatView.vue",
        offset: 100,
        limit: 50,
      }),
    });

    expect(result.action).toBe("阅读");
    expect(result.summary).toBe("ChatView.vue");
    expect(result.fileExt).toBe("vue");
    expect(result.lineRange).toBe("#100-150");
  });

  it("更新文件：提取纯文件名及行数变更统计 (+100 -30)", () => {
    const presentation = createPresentation();
    const oldLines = Array(30).fill("old line").join("\n");
    const newLines = Array(100).fill("new line").join("\n");
    const result = presentation.toolCallSemanticPresentation({
      name: "update",
      argsText: JSON.stringify({
        path: "C:\\projects\\agentStore.ts",
        oldString: oldLines,
        newString: newLines,
      }),
    });

    expect(result.action).toBe("更新");
    expect(result.summary).toBe("agentStore.ts");
    expect(result.adds).toBe(100);
    expect(result.removes).toBe(30);
    expect(result.text).toBe("更新 agentStore.ts");
  });

  it("写入文件：提取文件名及增加行数 (+100)", () => {
    const presentation = createPresentation();
    const content = Array(100).fill("const x = 1;").join("\n");
    const result = presentation.toolCallSemanticPresentation({
      name: "write",
      argsText: JSON.stringify({
        target: "src/utils/math.rs",
        content,
      }),
    });

    expect(result.action).toBe("写入文件");
    expect(result.summary).toBe("math.rs");
    expect(result.adds).toBe(100);
    expect(result.text).toBe("写入文件 math.rs");
  });

  it("删除文件：提取文件名与删除动作", () => {
    const presentation = createPresentation();
    const result = presentation.toolCallSemanticPresentation({
      name: "delete",
      argsText: JSON.stringify({
        path: "src/temp.json",
      }),
    });

    expect(result.action).toBe("删除文件");
    expect(result.summary).toBe("temp.json");
    expect(result.text).toBe("删除文件 temp.json");
  });

  it("移动文件：提取两端文件名与移动路径", () => {
    const presentation = createPresentation();
    const result = presentation.toolCallSemanticPresentation({
      name: "move",
      argsText: JSON.stringify({
        from: "src/oldName.ts",
        to: "src/newName.ts",
      }),
    });

    expect(result.action).toBe("移动文件");
    expect(result.summary).toBe("oldName.ts → newName.ts");
    expect(result.text).toBe("移动文件 oldName.ts → newName.ts");
  });

  it("文件编辑类工具：长文件名统一中间省略并保留扩展名", () => {
    const presentation = createPresentation();
    const longName = "这是一个非常非常长的文件名_2026年11月06日_预览2.png";
    const cases: { name: string; args: Record<string, unknown> }[] = [
      { name: "update", args: { path: `src/${longName}`, oldString: "a", newString: "b" } },
      { name: "write", args: { path: `src/${longName}`, content: "a\nb" } },
      { name: "delete", args: { path: `src/${longName}` } },
      { name: "move", args: { from: `src/${longName}`, to: "src/QQ_2026-11-06_08-44-17.png" } },
    ];

    const targets = cases.map((item) =>
      presentation.toolCallSemanticPresentation({ name: item.name, argsText: JSON.stringify(item.args) }).summary,
    );

    expect(targets).toEqual([
      "这是一个非常非…6日_预览2.png",
      "这是一个非常非…6日_预览2.png",
      "这是一个非常非…6日_预览2.png",
      "这是一个非常非…6日_预览2.png → QQ_2026…-44-17.png",
    ]);
  });

  it("执行命令：单行与多行命令精简展示", () => {
    const presentation = createPresentation();
    const single = presentation.toolCallSemanticPresentation({
      name: "exec",
      argsText: JSON.stringify({ command: "git status --short" }),
    });
    expect(single.action).toBe("执行命令");
    expect(single.summary).toBe("git status --short");
    expect(single.text).toBe("执行命令 git status --short");

    const multi = presentation.toolCallSemanticPresentation({
      name: "shell_exec",
      argsText: JSON.stringify({ command: "pnpm build\npnpm test\npnpm smoke" }),
    });
    expect(multi.action).toBe("执行命令");
    expect(multi.summary).toBe("pnpm build (3 行)");
    expect(multi.text).toBe("执行命令 pnpm build (3 行)");

    // 带 description 时摘要报描述，不报命令
    const described = presentation.toolCallSemanticPresentation({
      name: "exec",
      argsText: JSON.stringify({ command: "ls -d .pai/reference-projects/*", description: "查找本地 genai 仓库位置" }),
    });
    expect(described.action).toBe("执行命令");
    expect(described.summary).toBe("查找本地 genai 仓库位置");
    expect(described.text).toBe("执行命令（查找本地 genai 仓库位置）");
  });

  it("代码执行：description 进摘要，缺省回退默认摘要", () => {
    const presentation = createPresentation();
    const described = presentation.toolCallSemanticPresentation({
      name: "code_execution",
      argsText: JSON.stringify({ code: "print(1)", description: "汇总多条工具结果" }),
    });
    expect(described.action).toBe("执行代码");
    expect(described.summary).toBe("汇总多条工具结果");
    expect(described.text).toBe("执行代码（汇总多条工具结果）");

    const fallback = presentation.toolCallSemanticPresentation({
      name: "code_execution",
      argsText: JSON.stringify({ code: "print(1)" }),
    });
    expect(fallback.action).toBe("执行代码");
    expect(fallback.summary).toBe("执行 Python 脚本");
    expect(fallback.text).toBe("执行代码（执行 Python 脚本）");
    expect(presentation.toolCallDisplayName("code_execution")).toBe("执行代码");
    expect(presentation.internalToolNames.has("code_execution")).toBe(true);
  });

  it("配置 PAI：提取 command 命令", () => {
    const presentation = createPresentation();
    const result = presentation.toolCallSemanticPresentation({
      name: "config",
      argsText: JSON.stringify({ command: "help" }),
    });

    expect(result.action).toBe("配置 PAI");
    expect(result.summary).toBe("help");
    expect(result.text).toBe("配置 PAI help");
  });

  it("计划：提取计划文件名与动作状态", () => {
    const presentation = createPresentation();
    const result = presentation.toolCallSemanticPresentation({
      name: "plan",
      argsText: JSON.stringify({ action: "present", path: "plans/20261002_migration.md" }),
    });

    expect(result.action).toBe("计划");
    expect(result.summary).toBe("20261002_migration.md");
    expect(result.extra).toBe("提交");
    expect(result.text).toBe("计划 20261002_migration.md 提交");
  });

  it("记忆管理：提取 remember 的 judgment 和 recall 的 query", () => {
    const presentation = createPresentation();
    const memRes = presentation.toolCallSemanticPresentation({
      name: "remember",
      argsText: JSON.stringify({
        action: "create",
        memory: {
          memoryType: "knowledge",
          judgment: "用户偏好紧凑排版与纯文字界面",
        },
      }),
    });
    expect(memRes.action).toBe("记录记忆");
    expect(memRes.summary).toBe("用户偏好紧凑排版与纯文字界面");

    const recallRes = presentation.toolCallSemanticPresentation({
      name: "recall",
      argsText: JSON.stringify({ query: "用户偏好" }),
    });
    expect(recallRes.action).toBe("检索记忆");
    expect(recallRes.summary).toBe("用户偏好");
  });

  it("桌面操作：提取脚本首步与步骤数", () => {
    const presentation = createPresentation();
    const result = presentation.toolCallSemanticPresentation({
      name: "operate",
      argsText: JSON.stringify({
        script: "mouse left click @960,540\nwait 1\nkey Enter",
      }),
    });

    expect(result.action).toBe("桌面操作");
    expect(result.summary).toContain("mouse left click @960,540");
    expect(result.summary).toContain("(3 步)");
  });

  it("网络访问与网页搜索", () => {
    const presentation = createPresentation();
    const fetchRes = presentation.toolCallSemanticPresentation({
      name: "fetch",
      argsText: JSON.stringify({ url: "https://tauri.app/v2" }),
    });
    expect(fetchRes.action).toBe("访问网页");
    expect(fetchRes.summary).toBe("https://tauri.app/v2");

    const searchRes = presentation.toolCallSemanticPresentation({
      name: "websearch",
      argsText: JSON.stringify({ query: "Tauri 2 release notes" }),
    });
    expect(searchRes.action).toBe("搜索网页");
    expect(searchRes.summary).toBe("Tauri 2 release notes");
  });

  it("会话与后台工具：get_session, background, inform_session", () => {
    const presentation = createPresentation();
    const sessRes = presentation.toolCallSemanticPresentation({
      name: "get_session",
      argsText: JSON.stringify({ keyword: "设计讨论" }),
    });
    expect(sessRes.action).toBe("查询会话");
    expect(sessRes.summary).toBe("设计讨论");

    const bgRes = presentation.toolCallSemanticPresentation({
      name: "background",
      argsText: JSON.stringify({ action: "status", id: "bg_12345" }),
    });
    expect(bgRes.action).toBe("后台任务");
    expect(bgRes.summary).toBe("status bg_12345");

    const notifyRes = presentation.toolCallSemanticPresentation({
      name: "inform_session",
      argsText: JSON.stringify({ session_id: "sess_main", content: "任务已完成" }),
    });
    expect(notifyRes.action).toBe("通知会话");
    expect(notifyRes.summary).toBe("sess_main");
  });

  it("深度回忆：deeprecall, deeprecall_search, deeprecall_context", () => {
    const presentation = createPresentation();
    const drRes = presentation.toolCallSemanticPresentation({
      name: "deeprecall",
      argsText: JSON.stringify({ query: "当初的部署方案" }),
    });
    expect(drRes.action).toBe("深度回忆");
    expect(drRes.summary).toBe("当初的部署方案");

    const ctxRes = presentation.toolCallSemanticPresentation({
      name: "deeprecall_context",
      argsText: JSON.stringify({ conversation_index: 3, start_index: 10, end_index: 25 }),
    });
    expect(ctxRes.action).toBe("深度回忆");
    expect(ctxRes.summary).toBe("会话 3 #10-25");
  });

  it("附件、表情与图片生成编辑：contact_send_files, meme, image_generate, image_edit", () => {
    const presentation = createPresentation();
    const sendRes = presentation.toolCallSemanticPresentation({
      name: "contact_send_files",
      argsText: JSON.stringify({ file_paths: ["C:\\docs\\report.pdf", "C:\\img\\spec.png"] }),
    });
    expect(sendRes.action).toBe("发送附件");
    expect(sendRes.summary).toBe("report.pdf, spec.png");

    const memeRes = presentation.toolCallSemanticPresentation({
      name: "meme",
      argsText: JSON.stringify({ emotion: "坏笑", path: "/tmp/evil.png" }),
    });
    expect(memeRes.action).toBe("保存表情");
    expect(memeRes.summary).toBe(":坏笑:");

    const genRes = presentation.toolCallSemanticPresentation({
      name: "image_generate",
      argsText: JSON.stringify({ prompt: "未来城市夜景", resolution: "1024x1024" }),
    });
    expect(genRes.action).toBe("生成图片");
    expect(genRes.summary).toBe("未来城市夜景");

    const editRes = presentation.toolCallSemanticPresentation({
      name: "image_edit",
      argsText: JSON.stringify({ prompt: "去除背景人物", images: ["/tmp/avatar.png"] }),
    });
    expect(editRes.action).toBe("编辑图片");
    expect(editRes.summary).toBe("去除背景人物");
  });

  it("队伍工具：名册、候选、招募、请离、发送与汇报", () => {
    const presentation = createPresentation();

    const infoActive = presentation.toolCallSemanticPresentation({
      name: "team_info",
      argsText: JSON.stringify({ scope: "active" }),
    });
    expect(infoActive.action).toBe("查看队伍");
    expect(infoActive.summary).toBe("当前队员");
    expect(infoActive.text).toBe("查看队伍 当前队员");

    const infoHistory = presentation.toolCallSemanticPresentation({
      name: "team_info",
      argsText: JSON.stringify({ scope: "history" }),
    });
    expect(infoHistory.summary).toBe("历史队员");

    const candidates = presentation.toolCallSemanticPresentation({
      name: "team_candidates",
      argsText: "{}",
    });
    expect(candidates.action).toBe("查看候选");
    expect(candidates.summary).toBe("可招募名单");
    expect(candidates.text).toBe("查看候选 可招募名单");
    expect(presentation.toolCallDisplayName("team_candidates")).toBe("查看候选");
    expect(presentation.toolCallDisplayName("team_candidates")).not.toContain("team_candidates");
    expect(presentation.internalToolNames.has("team_candidates")).toBe(true);

    const recruit = presentation.toolCallSemanticPresentation({
      name: "team_recruit",
      argsText: JSON.stringify({ role: "李工", duty: "跟进重构" }),
    });
    expect(recruit.action).toBe("招募队员");
    expect(recruit.summary).toBe("李工");
    expect(recruit.text).toBe("招募队员 李工");

    const send = presentation.toolCallSemanticPresentation({
      name: "team_send",
      argsText: JSON.stringify({ role: "莫娜", content: "把登录接口的测试补上" }),
    });
    expect(send.action).toBe("发送给队员");
    expect(send.summary).toBe("莫娜 把登录接口的测试补上");

    const read = presentation.toolCallSemanticPresentation({
      name: "team_read",
      argsText: JSON.stringify({ role: "莫娜", limit: 2 }),
    });
    expect(read.action).toBe("读队员消息");
    expect(read.summary).toBe("莫娜");

    const report = presentation.toolCallSemanticPresentation({
      name: "team_report",
      argsText: JSON.stringify({ content: "已完成测试，分支 feature/login-test" }),
    });
    expect(report.action).toBe("汇报队长");
    expect(report.summary).toContain("已完成测试");

    // 请离自成一个语义：曾经的漏网之鱼，落到「链接到 team_dismiss_member displayName: xxx」兜底。
    const dismiss = presentation.toolCallSemanticPresentation({
      name: "team_dismiss_member",
      argsText: JSON.stringify({ displayName: "莫娜 #2" }),
    });
    expect(dismiss.action).toBe("请离队员");
    expect(dismiss.summary).toBe("莫娜 #2");
    expect(dismiss.text).toBe("请离队员 莫娜 #2");
    // 界面上那一行「连接 · team_dismiss_member displayName: xxx」来自 displayName 的兜底分支，
    // 所以必须断言这里不再落到兜底，而不是只断言语义呈现。
    expect(presentation.toolCallDisplayName("team_dismiss_member")).toBe("请离队员");
    expect(presentation.toolCallDisplayName("team_dismiss_member")).not.toContain("team_dismiss_member");

    expect(presentation.toolCallDisplayName("team_info")).toBe("查看队伍");
    expect(presentation.toolCallDisplayName("team_recruit")).toBe("招募队员");
    expect(presentation.toolCallDisplayName("team_send")).toBe("发送给队员");
    expect(presentation.toolCallDisplayName("team_read")).toBe("读队员消息");
    expect(presentation.toolCallDisplayName("team_report")).toBe("汇报队长");
  });

  it("看板 / 取工具 / 联系人回应 / 窗口：各有语义呈现，不再落到「链接到」兜底", () => {
    const presentation = createPresentation();

    const listFiltered = presentation.toolCallSemanticPresentation({
      name: "kanban_list",
      argsText: JSON.stringify({ status: "in_review" }),
    });
    expect(listFiltered.action).toBe("查看议题看板");
    expect(listFiltered.summary).toBe("待审");
    expect(listFiltered.text).toBe("查看议题看板 待审");

    const listAssigned = presentation.toolCallSemanticPresentation({
      name: "kanban_list",
      argsText: JSON.stringify({ status: "blocked", assignee: "红豆" }),
    });
    expect(listAssigned.summary).toBe("阻塞");
    expect(listAssigned.extra).toBe("红豆");
    expect(listAssigned.text).toBe("查看议题看板 阻塞 红豆");

    const listAll = presentation.toolCallSemanticPresentation({
      name: "kanban_list",
      argsText: JSON.stringify({}),
    });
    expect(listAll.summary).toBe("全部");

    const updateIssue = presentation.toolCallSemanticPresentation({
      name: "kanban_upsert",
      argsText: JSON.stringify({ issues: [{ number: 3, status: "in_progress" }] }),
    });
    expect(updateIssue.action).toBe("更新议题");
    expect(updateIssue.summary).toBe("#3 → 解决中");
    expect(updateIssue.text).toBe("更新议题 #3 → 解决中");

    const createIssue = presentation.toolCallSemanticPresentation({
      name: "kanban_upsert",
      argsText: JSON.stringify({ issues: [{ title: "补齐工具文案" }] }),
    });
    expect(createIssue.action).toBe("创建议题");
    expect(createIssue.summary).toBe("「补齐工具文案」");

    const batchIssues = presentation.toolCallSemanticPresentation({
      name: "kanban_upsert",
      argsText: JSON.stringify({
        issues: [{ number: 3, status: "done" }, { title: "新的一条" }],
      }),
    });
    expect(batchIssues.action).toBe("维护议题看板");
    expect(batchIssues.summary).toContain("共 2 条");
    expect(batchIssues.summary).toContain("#3 → 已完成");

    const setPlan = presentation.toolCallSemanticPresentation({
      name: "kanban_set_plan",
      argsText: JSON.stringify({ number: 6, planPath: "E:/repo/.pai/plan/chat/20260101_样例计划.md" }),
    });
    expect(setPlan.action).toBe("设置议题计划");
    expect(setPlan.summary).toBe("#6");
    expect(setPlan.extra).toBe("20260101_样例计划.md");
    expect(setPlan.text).toBe("设置议题计划 #6 20260101_样例计划.md");

    const getTool = presentation.toolCallSemanticPresentation({
      name: "get_tool",
      argsText: JSON.stringify({ tool_names: ["deepwiki__ask_wiki_question", "akasha_search"] }),
    });
    expect(getTool.action).toBe("取用工具");
    expect(getTool.summary).toBe("deepwiki__ask_wiki_question、akasha_search");

    const automationGet = presentation.toolCallSemanticPresentation({
      name: "automation",
      argsText: JSON.stringify({ command: "get" }),
    });
    expect(automationGet.action).toBe("自动化");
    expect(automationGet.summary).toBe("查看托管入口");
    expect(automationGet.text).toBe("自动化 查看托管入口");

    const automationReload = presentation.toolCallSemanticPresentation({
      name: "automation",
      argsText: JSON.stringify({ command: "reload" }),
    });
    expect(automationReload.action).toBe("自动化");
    expect(automationReload.summary).toBe("重读清单");
    expect(automationReload.text).toBe("自动化 重读清单");

    const replyContact = presentation.toolCallSemanticPresentation({
      name: "contact_reply",
      argsText: JSON.stringify({ contact_name: "老王", text: "已经改好了" }),
    });
    expect(replyContact.action).toBe("回复联系人");
    expect(replyContact.summary).toBe("老王");
    expect(replyContact.text).toBe("回复联系人 老王 已经改好了");

    const noReply = presentation.toolCallSemanticPresentation({
      name: "contact_no_reply",
      argsText: JSON.stringify({ reason: "这轮只是通知" }),
    });
    expect(noReply.action).toBe("本轮不回复");
    expect(noReply.summary).toBe("当前联系人");
    expect(noReply.text).toBe("本轮不回复 当前联系人 这轮只是通知");

    const listWindows = presentation.toolCallSemanticPresentation({
      name: "windows",
      argsText: JSON.stringify({ script: "list windows" }),
    });
    expect(listWindows.action).toBe("窗口操作");
    expect(listWindows.summary).toBe("列举窗口");

    const activateWindow = presentation.toolCallSemanticPresentation({
      name: "windows",
      argsText: JSON.stringify({ script: "activate window id=0x1A2B" }),
    });
    expect(activateWindow.summary).toBe("激活窗口 0x1A2B");

    const multiWindows = presentation.toolCallSemanticPresentation({
      name: "windows",
      argsText: JSON.stringify({ script: "list windows\nactivate window id=42\nactivate window id=43" }),
    });
    expect(multiWindows.summary).toBe("列举窗口 · 激活窗口 42 · 另 1 步");

    // 六个工具都不该再落到 MCP 兜底
    for (const toolName of ["kanban_list", "kanban_upsert", "kanban_set_plan", "get_tool", "contact_reply", "contact_no_reply", "windows", "update_todo", "todo", "wrap_up", "mark_chapter", "question", "automation"]) {
      expect(presentation.toolCallSemanticPresentation({ name: toolName, argsText: "{}" }).action).not.toBe("链接到");
      expect(presentation.toolCallDisplayName(toolName)).not.toContain("链接到");
    }

    const chapter = presentation.toolCallSemanticPresentation({
      name: "mark_chapter",
      argsText: JSON.stringify({ title: "代码调研", summary: "定位时间线与元数据读写路径" }),
    });
    expect(chapter.summary).toBe("代码调研");

    const advanceTodo = presentation.toolCallSemanticPresentation({
      name: "update_todo",
      argsText: JSON.stringify({ advance: true }),
    });
    expect(advanceTodo.summary).toBe("推进下一步");

    const jumpTodo = presentation.toolCallSemanticPresentation({
      name: "update_todo",
      argsText: JSON.stringify({ done: [2], start: 4 }),
    });
    expect(jumpTodo.summary).toBe("完成第 2 步 · 开始第 4 步");
  });

  it("会话提问：list 只报动作，update 报条数", () => {
    const presentation = createPresentation();

    const list = presentation.toolCallSemanticPresentation({
      name: "question",
      argsText: JSON.stringify({ action: "list" }),
    });
    expect(list.action).toBe("会话提问");
    expect(list.summary).toBe("");
    expect(list.text).toBe("会话提问");

    const update = presentation.toolCallSemanticPresentation({
      name: "question",
      argsText: JSON.stringify({
        action: "update",
        items: [{ title: "先做哪一件" }, { title: "什么时候交" }],
      }),
    });
    expect(update.action).toBe("会话提问");
    expect(update.summary).toBe("共 2 项");
    expect(update.text).toBe("会话提问 共 2 项");

    expect(presentation.toolCallDisplayName("question")).toBe("会话提问");
  });

  it("外部 / MCP 工具：统一显示「链接到 {mcp工具名}」", () => {
    const presentation = createPresentation();
    const mcp1 = presentation.toolCallSemanticPresentation({
      name: "gitlab_get_issue",
      argsText: JSON.stringify({ project: "easy_call_ai", issue_id: 42 }),
    });
    expect(mcp1.action).toBe("链接到");
    expect(mcp1.summary).toBe("gitlab_get_issue");
    expect(mcp1.text).toBe("链接到 gitlab_get_issue");

    // akasha 与 tavily 作为 MCP 外部工具，正确显示「链接到」
    const akashaRes = presentation.toolCallSemanticPresentation({
      name: "akasha_search",
      argsText: JSON.stringify({ query: "知识库搜索" }),
    });
    expect(akashaRes.action).toBe("链接到");
    expect(akashaRes.summary).toBe("akasha_search");
    expect(akashaRes.text).toBe("链接到 akasha_search");

    const tavilyRes = presentation.toolCallSemanticPresentation({
      name: "tavily_search",
      argsText: JSON.stringify({ query: "联网搜索" }),
    });
    expect(tavilyRes.action).toBe("链接到");
    expect(tavilyRes.summary).toBe("tavily_search");
    expect(tavilyRes.text).toBe("链接到 tavily_search");

    // toolCallDisplayName 也统一包含「链接到」
    expect(presentation.toolCallDisplayName("gitlab_get_issue")).toBe("链接到 gitlab_get_issue");
    expect(presentation.toolCallDisplayName("akasha_read")).toBe("链接到 akasha_read");
    expect(presentation.toolCallDisplayName("read")).toBe("阅读");
    expect(presentation.toolCallDisplayName("image_generate")).toBe("生成图片");
  });
});

describe("外置智能体的工具方言（agy / qoder）", () => {
  it("agy：PascalCase 参数键按内置语义读出", () => {
    const presentation = createPresentation();

    const read = presentation.toolCallSemanticPresentation({
      name: "read_file",
      argsText: JSON.stringify({ Path: "D:/x/sire.py", StartLine: "450", EndLine: "580" }),
    });
    expect(read.text).toBe("阅读 sire.py #450-580");

    const edit = presentation.toolCallSemanticPresentation({
      name: "edit_file",
      argsText: JSON.stringify({ Path: "D:/x/face.ts", Target: "旧的一行\n旧的两行", Replacement: "新的一行" }),
    });
    expect(edit.action).toBe("更新");
    expect(edit.summary).toBe("face.ts");
    expect(edit.adds).toBe(1);
    expect(edit.removes).toBe(2);

    const run = presentation.toolCallSemanticPresentation({
      name: "run_command",
      argsText: JSON.stringify({ CommandLine: "ls .pai/skills/", WaitMsBeforeAsync: 5000 }),
    });
    expect(run.action).toBe("执行命令");
    expect(run.summary).toBe("ls .pai/skills/");

    const write = presentation.toolCallSemanticPresentation({
      name: "write_file",
      argsText: JSON.stringify({ Path: "D:/x/AGENTS.md", Content: "a\nb\nc" }),
    });
    expect(write.action).toBe("写入文件");
    expect(write.summary).toBe("AGENTS.md");
  });

  it("agy：update_steps 当待办工具，不落进「链接到」", () => {
    const presentation = createPresentation();
    expect(presentation.toolCallDisplayName("update_steps")).toBe("待办清单");

    const result = presentation.toolCallSemanticPresentation({
      name: "update_steps",
      argsText: JSON.stringify({
        steps: [
          { status: "in_progress", title: "核查计划文档" },
          { status: "pending", title: "写单测" },
        ],
      }),
    });
    expect(result.action).toBe("待办清单");
    expect(result.summary).toContain("共 2 项");
  });

  it("qoder：路径被拼在工具名里时按内置语义显示，不把路径当工具名", () => {
    const presentation = createPresentation();

    const read = presentation.toolCallSemanticPresentation({
      name: "Read E:\\repo\\src\\a.ts",
      argsText: JSON.stringify({ file_path: "E:\\repo\\src\\a.ts", offset: 300, limit: 240 }),
    });
    expect(read.action).toBe("阅读");
    expect(read.summary).toBe("a.ts");
    expect(read.lineRange).toBe("#300-540");

    const search = presentation.toolCallSemanticPresentation({
      name: "Search fn conversation_delegate_source_agent_id",
      argsText: JSON.stringify({ pattern: "fn conversation_delegate_source_agent_id", path: "E:\\repo\\src" }),
    });
    expect(search.action).toBe("搜索文件");
    expect(search.text).toContain("fn conversation_delegate_source_agent_id");

    // 名字里只有短语、没有参数时，参数照旧从 args 里取。
    const edit = presentation.toolCallSemanticPresentation({
      name: "Edit file",
      argsText: JSON.stringify({ file_path: "E:\\repo\\src\\a.ts", old_string: "a", new_string: "b" }),
    });
    expect(edit.action).toBe("更新");
    expect(edit.summary).toBe("a.ts");

    expect(presentation.toolCallDisplayName("Read E:\\repo\\src\\a.ts")).toBe("阅读");
  });

  it("qoder：把命令本身当工具名时按执行命令显示", () => {
    const presentation = createPresentation();
    const result = presentation.toolCallSemanticPresentation({
      name: 'cd "E:/repo" && git status --short',
      argsText: JSON.stringify({ command: 'cd "E:/repo" && git status --short', description: "看工作区状态" }),
    });
    expect(result.action).toBe("执行命令");
    expect(result.text).toBe("执行命令（看工作区状态）");
    expect(presentation.toolCallDisplayName('cd "E:/repo" && git status --short')).toBe("执行命令");
  });

  it("真 MCP 工具与内置工具都不受归一影响", () => {
    const presentation = createPresentation();
    const mcp = presentation.toolCallSemanticPresentation({
      name: "playwright_browser_navigate",
      argsText: JSON.stringify({ url: "http://127.0.0.1:8123/" }),
    });
    expect(mcp.action).toBe("链接到");
    expect(mcp.summary).toBe("playwright_browser_navigate");

    const inner = presentation.toolCallSemanticPresentation({
      name: "read",
      argsText: JSON.stringify({ path: "src/a.ts", offset: 10, limit: 40 }),
    });
    expect(inner.text).toBe("阅读 a.ts #10-50");

    // 内置工具名与「命令行首词」重名（find / fetch）时也不能被当成命令。
    expect(presentation.toolCallDisplayName("find")).toBe("搜索文件");
    expect(presentation.toolCallDisplayName("fetch")).toBe("访问网页");
    expect(presentation.toolCallDisplayName("write")).toBe("写入文件");
  });
});

describe("Claude Code 方言（PascalCase）", () => {
  it("名字不带参数时按 Pascal 表认，参数仍从 args 读", () => {
    const presentation = createPresentation();

    expect(presentation.toolCallDisplayName("Read")).toBe("阅读");
    expect(presentation.toolCallDisplayName("Edit")).toBe("更新");
    expect(presentation.toolCallDisplayName("Write")).toBe("写入文件");
    expect(presentation.toolCallDisplayName("Bash")).toBe("执行命令");
    expect(presentation.toolCallDisplayName("Grep")).toBe("搜索文件");
    expect(presentation.toolCallDisplayName("Glob")).toBe("搜索文件");

    const read = presentation.toolCallSemanticPresentation({
      name: "Read",
      argsText: JSON.stringify({ file_path: "E:\\repo\\src\\a.ts", offset: 10, limit: 40 }),
    });
    expect(read.text).toBe("阅读 a.ts #10-50");

    const edit = presentation.toolCallSemanticPresentation({
      name: "Edit",
      argsText: JSON.stringify({ file_path: "E:\\repo\\src\\a.ts", old_string: "a", new_string: "b\nc" }),
    });
    expect(edit.action).toBe("更新");
    expect(edit.summary).toBe("a.ts");
    expect(edit.adds).toBe(2);
    expect(edit.removes).toBe(1);

    const bash = presentation.toolCallSemanticPresentation({
      name: "Bash",
      argsText: JSON.stringify({ command: "pnpm typecheck", description: "跑前端类型检查" }),
    });
    expect(bash.action).toBe("执行命令");
    expect(bash.text).toBe("执行命令（跑前端类型检查）");
  });

  it("Agent / TodoWrite / EnterPlanMode 各归其位", () => {
    const presentation = createPresentation();

    const agent = presentation.toolCallSemanticPresentation({
      name: "Agent",
      argsText: JSON.stringify({
        description: "查调度状态机",
        subagent_type: "Explore",
        prompt: "在仓库里找打断与取消的实现",
      }),
    });
    expect(agent.action).toBe("委托");
    expect(agent.summary).toBe("查调度状态机");

    expect(presentation.toolCallDisplayName("TodoWrite")).toBe("待办清单");

    const todo = presentation.toolCallSemanticPresentation({
      name: "TodoWrite",
      argsText: JSON.stringify({
        todos: [
          { content: "改渲染层", status: "completed" },
          { content: "跑测试", status: "in_progress" },
        ],
      }),
    });
    expect(todo.action).toBe("待办清单");
    expect(todo.summary).toContain("共 2 项");

    expect(presentation.toolCallDisplayName("EnterPlanMode")).toBe("计划");
  });
});

describe("codex 方言", () => {
  it("shell_command / update_plan / apply_patch 各归其位", () => {
    const presentation = createPresentation();

    const shell = presentation.toolCallSemanticPresentation({
      name: "shell_command",
      argsText: JSON.stringify({
        command: "Get-Location; Get-Command python",
        workdir: "E:\\repo",
        timeout_ms: 20000,
      }),
    });
    expect(shell.action).toBe("执行命令");
    expect(shell.summary).toBe("Get-Location; Get-Command python");

    const plan = presentation.toolCallSemanticPresentation({
      name: "update_plan",
      argsText: JSON.stringify({
        explanation: "先统一客户端",
        plan: [
          { step: "梳理创建点", status: "in_progress" },
          { step: "实现共享 client", status: "pending" },
        ],
      }),
    });
    expect(plan.action).toBe("待办清单");
    expect(plan.summary).toContain("共 2 项");

    // apply_patch 的入参是补丁正文本身，不是 JSON。
    const patch = presentation.toolCallSemanticPresentation({
      name: "apply_patch",
      argsText: "*** Begin Patch\n*** Update File: E:\\repo\\src\\a.ts\n@@\n-a\n+b\n*** End Patch",
    });
    expect(patch.action).toBe("应用补丁");
    expect(patch.text).toContain("a.ts");
  });
});

describe("agy 冷门工具（报告四、五类）", () => {
  it("manage_task / run_workflow / invoke_subagent / ask_question 都不落兜底", () => {
    const presentation = createPresentation();

    const manage = presentation.toolCallSemanticPresentation({
      name: "manage_task",
      argsText: JSON.stringify({ Action: "status", TaskId: "task-1" }),
    });
    expect(manage.action).toBe("后台任务");

    const workflow = presentation.toolCallSemanticPresentation({
      name: "run_workflow",
      argsText: JSON.stringify({ ScriptPath: "tools/auto/drive.py" }),
    });
    expect(workflow.action).toBe("执行命令");

    const subagent = presentation.toolCallSemanticPresentation({
      name: "invoke_subagent",
      argsText: JSON.stringify({ Prompt: "数一下技能数量", Role: "explore" }),
    });
    expect(subagent.action).toBe("委托");

    expect(presentation.toolCallDisplayName("ask_question")).toBe("会话提问");
  });
});

describe("qoder 把命令整行当工具名上报", () => {
  it("环境变量开头的命令不能被当成 Pascal 工具名", () => {
    const presentation = createPresentation();

    const withEnv = presentation.toolCallSemanticPresentation({
      name: "CARGO_TARGET_DIR=src-tauri/target-tests cargo check --manifest-path src-tauri/Cargo.toml",
      argsText: "{}",
    });
    expect(withEnv.action).toBe("执行命令");

    const chained = presentation.toolCallSemanticPresentation({
      name: "pwd; ls -la .pai/game | head",
      argsText: "{}",
    });
    expect(chained.action).toBe("执行命令");

    const relativeBin = presentation.toolCallSemanticPresentation({
      name: "tools/uv run python tools/cea/cea-to-scp.py x.json",
      argsText: "{}",
    });
    expect(relativeBin.action).toBe("执行命令");
  });
});

describe("Claude Code Desktop 方言（mcp__ 前缀的回合工具）", () => {
  it("ccd_turn / ccd_session 的回合工具归一到内置口径", () => {
    const presentation = createPresentation();

    expect(presentation.toolCallDisplayName("mcp__ccd_turn__update_plan")).toBe("待办清单");
    expect(presentation.toolCallDisplayName("mcp__ccd_turn__wrap_up")).toBe("收尾");
    expect(presentation.toolCallDisplayName("mcp__ccd_session__mark_chapter")).toBe("章节标记");

    const plan = presentation.toolCallSemanticPresentation({
      name: "mcp__ccd_turn__update_plan",
      argsText: JSON.stringify({
        items: [
          { content: "查看 preview 启动配置", status: "in_progress" },
          { content: "后台起前端 dev 服务", status: "pending" },
        ],
      }),
    });
    expect(plan.action).toBe("待办清单");
    expect(plan.summary).toContain("共 2 项");
  });

  it("其余 mcp__ 工具剥掉命名空间前缀后显示，仍归到「链接到」", () => {
    const presentation = createPresentation();

    const browser = presentation.toolCallSemanticPresentation({
      name: "mcp__Claude_Browser__preview_start",
      argsText: JSON.stringify({ url: "http://localhost:1420" }),
    });
    expect(browser.summary).toBe("preview_start");
    expect(browser.action).toBe("链接到");

    const sessionMgmt = presentation.toolCallSemanticPresentation({
      name: "mcp__ccd_session_mgmt__list_sessions",
      argsText: "{}",
    });
    expect(sessionMgmt.summary).toBe("list_sessions");
    expect(sessionMgmt.action).toBe("链接到");
  });

  it("TaskStop 归到后台，小写 edit 归到更新", () => {
    const presentation = createPresentation();

    expect(presentation.toolCallDisplayName("TaskStop")).toBe("后台任务");
    expect(presentation.toolCallDisplayName("edit")).toBe("更新");
  });
});
