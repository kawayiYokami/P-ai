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

  it("内置 8 项按口径顺序排在前面", () => {
    expect(CHAT_SLASH_BUILTIN_COMMANDS.map((item) => item.name)).toEqual([
      "plan",
      "goal",
      "wheel",
      "compact",
      "teamwork",
      "swarm",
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
      ["swarm", "network"],
      ["automation", "refresh-cw"],
      ["pai-guide", "code"],
    ]);
    expect(toSkillSlashCommand(skill("code-review"))?.icon).toBe(SKILL_SLASH_COMMAND_ICON);
  });

  it("已发送的指令块能反查图标，非指令块返回 undefined", () => {
    expect(slashCommandIconFromText("/plan\nPlan before acting.")).toBe("quill-write-02");
    expect(slashCommandIconFromText("/code-review\nApply it.")).toBe(SKILL_SLASH_COMMAND_ICON);
    expect(slashCommandIconFromText("文件: E:/repo/src/app.ts")).toBeUndefined();
    expect(slashCommandIconFromText("")).toBeUndefined();
  });

  it("按名称包含匹配，大小写不敏感", () => {
    expect(filterSlashCommands(commands, "REV").map((item) => item.name)).toEqual(["code-review"]);
    expect(filterSlashCommands(commands, "co").map((item) => item.name)).toEqual(["compact", "code-review"]);
    expect(filterSlashCommands(commands, "")).toHaveLength(commands.length);
  });

  it("传了 searchTextOf 就能用中文搜到英文命令名", () => {
    const labelOf = (command: ChatSlashCommand) =>
      command.name === "plan" ? "制定计划 先写出计划文件" : command.name;
    expect(filterSlashCommands(commands, "计划", labelOf).map((item) => item.name)).toEqual(["plan"]);
    // 英文名匹配不能因为接了中文就失效。
    expect(filterSlashCommands(commands, "PLAN", labelOf).map((item) => item.name)).toEqual(["plan"]);
    // 不传就不搜显示名：纯函数本身不碰 i18n。
    expect(filterSlashCommands(commands, "计划")).toHaveLength(0);
  });

  it("分组只保留存在的段，行下标仍是扁平下标", () => {
    const groups = groupSlashCommands(filterSlashCommands(commands, "code"));
    expect(groups).toHaveLength(1);
    expect(groups[0].kind).toBe("skill");
    expect(groups[0].items[0].index).toBe(0);
  });

  it("与内置项同名的 skill 不再重复列出，未启用的 skill 不列", () => {
    expect(toSkillSlashCommand(skill("plan"))).toBeNull();
    expect(toSkillSlashCommand(skill("pai-guide"))).toBeNull();
    expect(toSkillSlashCommand(skill("disabled-one", { enabled: false }))).toBeNull();
    expect(toSkillSlashCommand(skill("kept", { enabled: true }))?.name).toBe("kept");
    // enabled 缺省视为启用：老数据不带这个字段
    expect(toSkillSlashCommand(skill("legacy"))?.name).toBe("legacy");
  });

  it("skill 正文是英文且首行是命令名", () => {
    expect(buildSkillSlashCommandPrompt("code-review")).toBe(
      "/code-review\nApply the `code-review` skill to this request.",
    );
    expect(buildSkillSlashCommandPrompt("  ")).toBe("");
  });
});
