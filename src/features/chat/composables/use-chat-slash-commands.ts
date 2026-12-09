import { computed, ref } from "vue";
import { invokeTauri } from "../../../services/tauri-api";
import type { SkillListResult, SkillSummaryItem } from "../../../types/app";

/**
 * 输入框 `/` 指令。
 *
 * 一条指令 = 一段英文正文（发送时并进 `extraTextBlocks`），不写进输入框。
 * 内置 8 项的名字与正文都定在这里；显示名与描述走 i18n key，正文本身不跟界面语言走
 * ——模型读的是正文，界面语言一换就换一套正文会让同一段话在不同语言下行为不一致。
 */
export type ChatSlashCommandKind = "builtin" | "skill";

export type ChatSlashCommand = {
  /** 菜单项唯一键：`builtin:plan` / `skill:code-review` */
  key: string;
  kind: ChatSlashCommandKind;
  /** 英文命令名，既是过滤词也是正文首行的显示标签 */
  name: string;
  /** 内置项的显示名 i18n key；skill 项没有此字段，直接用 name */
  labelKey?: string;
  /** 内置项的描述 i18n key；skill 项用 `description` 字段 */
  descriptionKey?: string;
  /** skill 项自己的描述（来自技能元数据，不翻译） */
  description?: string;
  /** 注入模型的英文正文，首行是 `/名称` */
  prompt: string;
};

/** `#` 风格的触发词元：start 是 `/` 的位置，end 是光标位置。 */
export type ChatSlashCommandTrigger = {
  start: number;
  end: number;
  query: string;
};

/** 内置指令顺序是口径的一部分，不要按字母重排。 */
export const CHAT_SLASH_BUILTIN_COMMANDS: readonly ChatSlashCommand[] = Object.freeze([
  {
    key: "builtin:plan",
    kind: "builtin",
    name: "plan",
    labelKey: "chat.slashCommands.plan.label",
    descriptionKey: "chat.slashCommands.plan.description",
    prompt: [
      "/plan",
      "Plan before acting: write the plan into a Markdown file, then wait for my confirmation before you change any code.",
    ].join("\n"),
  },
  {
    key: "builtin:goal",
    kind: "builtin",
    name: "goal",
    labelKey: "chat.slashCommands.goal.label",
    descriptionKey: "chat.slashCommands.goal.description",
    prompt: [
      "/goal",
      "Pursue this as a goal: keep working autonomously without asking me between steps, and stop only when the objective is complete or strictly blocked, then report back.",
    ].join("\n"),
  },
  {
    key: "builtin:wheel",
    kind: "builtin",
    name: "wheel",
    labelKey: "chat.slashCommands.wheel.label",
    descriptionKey: "chat.slashCommands.wheel.description",
    prompt: [
      "/wheel",
      "Wheelchair coaching on: at the end of each reply, add one short suggestion that would make our communication smoother, and keep it to one actionable point.",
    ].join("\n"),
  },
  {
    key: "builtin:compact",
    kind: "builtin",
    name: "compact",
    labelKey: "chat.slashCommands.compact.label",
    descriptionKey: "chat.slashCommands.compact.description",
    prompt: [
      "/compact",
      "Compact the conversation context first: keep what still matters for the task, drop the rest, then continue from the compacted state.",
    ].join("\n"),
  },
  {
    key: "builtin:teamwork",
    kind: "builtin",
    name: "teamwork",
    labelKey: "chat.slashCommands.teamwork.label",
    descriptionKey: "chat.slashCommands.teamwork.description",
    prompt: [
      "/teamwork",
      "Run this as teamwork: recruit the teammates you need, split the work between them, and report each teammate's result.",
    ].join("\n"),
  },
  {
    key: "builtin:swarm",
    kind: "builtin",
    name: "swarm",
    labelKey: "chat.slashCommands.swarm.label",
    descriptionKey: "chat.slashCommands.swarm.description",
    prompt: [
      "/swarm",
      "Run this as a swarm: dispatch several delegates in parallel with one object each, then merge their results into one answer.",
    ].join("\n"),
  },
  {
    key: "builtin:automation",
    kind: "builtin",
    name: "automation",
    labelKey: "chat.slashCommands.automation.label",
    descriptionKey: "chat.slashCommands.automation.description",
    prompt: [
      "/automation",
      "Set up a background automation that watches the condition I describe and notifies this session when it fires.",
    ].join("\n"),
  },
  {
    key: "builtin:pai-guide",
    kind: "builtin",
    name: "pai-guide",
    labelKey: "chat.slashCommands.paiGuide.label",
    descriptionKey: "chat.slashCommands.paiGuide.description",
    prompt: [
      "/pai-guide",
      "Read the pai-guide skill first, then answer and act strictly according to it.",
    ].join("\n"),
  },
]);

const BUILTIN_COMMAND_NAMES = new Set(CHAT_SLASH_BUILTIN_COMMANDS.map((item) => item.name));

/** skill 项的正文：只点名技能，不复读技能描述——描述语言由技能作者决定，正文要保持纯英文。 */
export function buildSkillSlashCommandPrompt(name: string): string {
  const skillName = String(name || "").trim();
  if (!skillName) return "";
  return [`/${skillName}`, `Apply the \`${skillName}\` skill to this request.`].join("\n");
}

export function toSkillSlashCommand(skill: SkillSummaryItem): ChatSlashCommand | null {
  const name = String(skill?.name || "").trim();
  if (!name || BUILTIN_COMMAND_NAMES.has(name)) return null;
  // 关掉的 skill 不进菜单：它既不会被注入，列出来只会让人选了没反应。
  if (skill?.enabled === false) return null;
  const prompt = buildSkillSlashCommandPrompt(name);
  if (!prompt) return null;
  return {
    key: `skill:${name}`,
    kind: "skill",
    name,
    description: String(skill?.description || "").trim() || undefined,
    prompt,
  };
}

/**
 * 光标处是否正在输入 `/` 词元。
 *
 * 触发条件是 `/` 在行首或空白之后——`a/b`、路径、URL 里的斜杠都不算，
 * 免得正常书写时莫名弹出面板。返回的 start 用于选中后把整段词元吃掉。
 */
export function findSlashCommandTrigger(
  text: string,
  cursor: number,
): ChatSlashCommandTrigger | null {
  const value = String(text || "");
  const position = Math.max(0, Math.min(value.length, Number(cursor) || 0));
  const match = value.slice(0, position).match(/(?:^|\s)\/([^\s/]*)$/);
  if (!match) return null;
  const query = match[1];
  return {
    start: position - 1 - query.length,
    end: position,
    query,
  };
}

/** 按名称过滤：空查询返回全量（内置在前，skill 在后）。 */
export function filterSlashCommands(
  commands: ChatSlashCommand[],
  query: string,
): ChatSlashCommand[] {
  const list = Array.isArray(commands) ? commands : [];
  const keyword = String(query || "").trim().toLowerCase();
  if (!keyword) return list;
  return list.filter((item) => item.name.toLowerCase().includes(keyword));
}

/** 拆成「内置 / 技能」两段，各自保持传入顺序；空段不出现。 */
export function groupSlashCommands(commands: ChatSlashCommand[]): {
  kind: ChatSlashCommandKind;
  items: { command: ChatSlashCommand; index: number }[];
}[] {
  const groups: { kind: ChatSlashCommandKind; items: { command: ChatSlashCommand; index: number }[] }[] = [];
  (Array.isArray(commands) ? commands : []).forEach((command, index) => {
    let group = groups.find((item) => item.kind === command.kind);
    if (!group) {
      group = { kind: command.kind, items: [] };
      groups.push(group);
    }
    group.items.push({ command, index });
  });
  return groups;
}

/**
 * 指令面板的数据与已挂载指令。
 *
 * skill 列表是异步命令：敲 `/` 先出内置 8 项，技能到货后再并进来，不阻塞输入。
 * 失败也只打一次，不在每次敲 `/` 时重试——菜单少一段比输入卡顿更可接受。
 */
export function useChatSlashCommands() {
  const skills = ref<SkillSummaryItem[]>([]);
  const skillsSettled = ref(false);
  let pending: Promise<void> | null = null;

  const commands = computed<ChatSlashCommand[]>(() => {
    const skillItems = skills.value
      .map((item) => toSkillSlashCommand(item))
      .filter((item): item is ChatSlashCommand => !!item);
    return [...CHAT_SLASH_BUILTIN_COMMANDS, ...skillItems];
  });

  function ensureSkillsLoaded(): void {
    if (skillsSettled.value || pending) return;
    pending = invokeTauri<SkillListResult>("mcp_list_skills")
      .then((result) => {
        skills.value = Array.isArray(result?.skills) ? result.skills : [];
      })
      .catch(() => {
        skills.value = [];
      })
      .finally(() => {
        skillsSettled.value = true;
        pending = null;
      });
  }

  const attachedCommands = ref<ChatSlashCommand[]>([]);

  function attachSlashCommand(command: ChatSlashCommand | null | undefined): void {
    if (!command || !String(command.prompt || "").trim()) return;
    if (attachedCommands.value.some((item) => item.key === command.key)) return;
    attachedCommands.value = [...attachedCommands.value, { ...command }];
  }

  function removeSlashCommand(key: string): void {
    const target = String(key || "").trim();
    attachedCommands.value = attachedCommands.value.filter((item) => item.key !== target);
  }

  function clearSlashCommands(): void {
    attachedCommands.value = [];
  }

  /** 发送时转成附加文本块，与 IDE 引用、议题引用走同一条 `extraTextBlocks` 通道。 */
  function buildSlashCommandBlocks(): string[] {
    return attachedCommands.value.map((item) => String(item.prompt || "").trim()).filter(Boolean);
  }

  return {
    commands,
    attachedCommands,
    ensureSkillsLoaded,
    attachSlashCommand,
    removeSlashCommand,
    clearSlashCommands,
    buildSlashCommandBlocks,
  };
}
