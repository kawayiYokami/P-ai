import { describe, expect, it } from "vitest";
import {
  CHAT_SLASH_BUILTIN_COMMANDS,
  SKILL_SLASH_COMMAND_ICON,
  buildSkillSlashCommandPrompt,
  filterSlashCommands,
  findSlashCommandTrigger,
  groupSlashCommands,
  slashCommandIconFromText,
  toSkillSlashCommand,
  type ChatSlashCommand,
} from "./use-chat-slash-commands";
import type { SkillSummaryItem } from "../../../types/app";

function skill(name: string, overrides: Partial<SkillSummaryItem> = {}): SkillSummaryItem {
  return {
    name,
    description: `${name} 的描述`,
    content: "",
    path: `preset/${name}`,
    ...overrides,
  };
}

describe("斜杠指令触发词元", () => {
  it("空输入框里打一个斜杠就算触发", () => {
    expect(findSlashCommandTrigger("/", 1)).toEqual({ start: 0, end: 1, query: "" });
  });

  it("空白或换行之后算触发，并吞掉已输入的词元", () => {
    expect(findSlashCommandTrigger("帮我看看 /co", 8)).toEqual({ start: 5, end: 8, query: "co" });
    expect(findSlashCommandTrigger("第一行\n/pl", 7)).toEqual({ start: 4, end: 7, query: "pl" });
  });

  it("紧贴文字的斜杠与路径里的斜杠都不算", () => {
    expect(findSlashCommandTrigger("a/b", 3)).toBeNull();
    expect(findSlashCommandTrigger("打开 /etc/hosts", 12)).toBeNull();
    expect(findSlashCommandTrigger("", 0)).toBeNull();
  });
});

describe("斜杠指令过滤与分组", () => {
  const commands: ChatSlashCommand[] = [
    ...CHAT_SLASH_BUILTIN_COMMANDS,
    toSkillSlashCommand(skill("code-review")) as ChatSlashCommand,
  ];

  it("内置 7 项按口径顺序排在前面", () => {
    expect(CHAT_SLASH_BUILTIN_COMMANDS.map((item) => item.name)).toEqual([
      "plan",
      "goal",
      "wheel",
      "compact",
      "teamwork",
      "automation",
      "pai-guide",
    ]);
  });

  it("内置项照搬各自功能在界面上用的图标，skill 统一通用图标", () => {
    expect(CHAT_SLASH_BUILTIN_COMMANDS.map((item) => [item.name, item.icon])).toEqual([
      ["plan", "quill-write-02"],
      ["goal", "target"],
      ["wheel", "wheelchair"],
      ["compact", "history"],
      ["teamwork", "users"],
      ["automation", "refresh-cw"],
      ["pai-guide", "code"],
    ]);
    expect(toSkillSlashCommand(skill("code-review"))?.icon).toBe(SKILL_SLASH_COMMAND_ICON);
  });

  it("模式切换与压缩是直接动作，其余内置项才挂正文", () => {
    const actionOf = (name: string) =>
      CHAT_SLASH_BUILTIN_COMMANDS.find((item) => item.name === name)?.action;
    expect(actionOf("plan")).toBe("planMode");
    expect(actionOf("wheel")).toBe("wheelchair");
    expect(actionOf("compact")).toBe("compact");
    // 有 action 就不能再挂正文，否则点一下既切换又塞一段死文本。
    for (const item of CHAT_SLASH_BUILTIN_COMMANDS) {
      if (item.action) expect(item.prompt).toBeUndefined();
      else expect(item.prompt).toBeTruthy();
    }
  });

  it("已发送的指令块能反查图标，非指令块返回 undefined", () => {
    expect(slashCommandIconFromText("/goal\nCreate a goal for this task.")).toBe("target");
    expect(slashCommandIconFromText("/code-review\nApply it.")).toBe(SKILL_SLASH_COMMAND_ICON);
    expect(slashCommandIconFromText("文件: E:/repo/src/app.ts")).toBeUndefined();
    expect(slashCommandIconFromText("")).toBeUndefined();
  });

  it("按名称包含匹配，大小写不敏感", () => {
    expect(filterSlashCommands(commands, "REV").map((item) => item.name)).toEqual(["code-review"]);
    expect(filterSlashCommands(commands, "co").map((item) => item.name)).toEqual(["compact", "code-review"]);
    expect(filterSlashCommands(commands, "")).toHaveLength(commands.length);
  });

  it("名称前缀命中排在包含命中前面", () => {
    const names = filterSlashCommands(commands, "t").map((item) => item.name);
    // 打 `/t` 想的是 teamwork，不能被只是名字里带 t 的 compact、automation 顶到第一行。
    expect(names[0], "/t 第一个必须是 teamwork").toBe("teamwork");
    expect(names.indexOf("compact")).toBeGreaterThan(0);
    expect(names.indexOf("automation")).toBeGreaterThan(names.indexOf("teamwork"));
  });

  it("传了 searchTextOf 就能用中文搜到英文命令名", () => {
    const labelOf = (command: ChatSlashCommand) =>
      command.name === "goal" ? "持续目标 少询问勿打扰" : command.name;
    expect(filterSlashCommands(commands, "持续目标", labelOf).map((item) => item.name)).toEqual(["goal"]);
    // 英文名匹配不能因为接了中文就失效。
    expect(filterSlashCommands(commands, "GOAL", labelOf).map((item) => item.name)).toEqual(["goal"]);
    // 不传就不搜显示名：纯函数本身不碰 i18n。
    expect(filterSlashCommands(commands, "持续目标")).toHaveLength(0);
  });

  it("分组只保留存在的段，行下标仍是扁平下标", () => {
    const groups = groupSlashCommands(filterSlashCommands(commands, "code"));
    expect(groups).toHaveLength(1);
    expect(groups[0].kind).toBe("skill");
    expect(groups[0].items[0].index).toBe(0);
  });

  it("与内置项同名的 skill 不再重复列出，未启用的 skill 不列", () => {
    expect(toSkillSlashCommand(skill("goal"))).toBeNull();
    expect(toSkillSlashCommand(skill("pai-guide"))).toBeNull();
    expect(toSkillSlashCommand(skill("disabled-one", { enabled: false }))).toBeNull();
    expect(toSkillSlashCommand(skill("kept", { enabled: true }))?.name).toBe("kept");
    // enabled 缺省视为启用：老数据不带这个字段
    expect(toSkillSlashCommand(skill("legacy"))?.name).toBe("legacy");
  });

  it("skill 正文只有一句英文，不带首行命令名", () => {
    // 附加进对话的正文不再重复指令名：名字在胶囊上，正文只讲要模型做什么。
    expect(buildSkillSlashCommandPrompt("code-review")).toBe(
      "Apply the `code-review` skill to this request.",
    );
    expect(buildSkillSlashCommandPrompt("  ")).toBe("");
  });

  it("内置指令正文不带首行命令名，反查图标仍认新老两种格式", () => {
    for (const item of CHAT_SLASH_BUILTIN_COMMANDS) {
      if (!item.prompt) continue;
      expect(item.prompt.startsWith("/"), `${item.name} 的正文不该以斜杠开头`).toBe(false);
      expect(slashCommandIconFromText(item.prompt), "按正文也要能反查到图标").toBe(item.icon);
    }
    // 老消息首行是 /名称，保留识别。
    expect(slashCommandIconFromText("/goal\nCreate a goal for this task.")).toBe("target");
    expect(slashCommandIconFromText("Apply the `code-review` skill to this request.")).toBe(SKILL_SLASH_COMMAND_ICON);
  });
});
