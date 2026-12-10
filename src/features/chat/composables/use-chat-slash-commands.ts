import { computed, ref } from "vue";
import { invokeTauri } from "../../../services/tauri-api";
import type { SkillListResult, SkillSummaryItem } from "../../../types/app";
import type { AppIconName } from "../../shared/icons/icon-map";

/**
 * 输入框 `/` 指令。
 *
 * 一条指令 = 一段英文正文（发送时并进 `extraTextBlocks`），不写进输入框。
 * 内置 8 项的名字与正文都定在这里；显示名与描述走 i18n key，正文本身不跟界面语言走
 * ——模型读的是正文，界面语言一换就换一套正文会让同一段话在不同语言下行为不一致。
 */
export type ChatSlashCommandKind = "builtin" | "skill";

/**
 * 内置指令里能直接做掉的那两条：不挂文本，点下就执行。
 *
 * `compact` = 立刻压缩本会话；`planMode` = 打开计划模式。
 * 其余内置项（goal / wheel / teamwork / swarm / automation / pai-guide）都需要模型
 * 从对话里提炼参数或约束行为，只能挂成正文。
 */
export type ChatSlashCommandAction = "compact" | "planMode";

export type ChatSlashCommand = {
  /** 菜单项唯一键：`builtin:plan` / `skill:code-review` */
  key: string;
  kind: ChatSlashCommandKind;
  /** 英文命令名，既是过滤词也是正文首行的显示标签 */
  name: string;
  /** 行内图标：内置项取该功能在现有界面上用的那一个，skill 项统一通用图标 */
  icon: AppIconName;
  /** 内置项的显示名 i18n key；skill 项没有此字段，直接用 name */
  labelKey?: string;
  /** 内置项的描述 i18n key；skill 项用 `description` 字段 */
  descriptionKey?: string;
  /** skill 项自己的描述（来自技能元数据，不翻译） */
  description?: string;
  /** 直接做掉的动作；有它就不挂正文，也不出现在附件区 */
  action?: ChatSlashCommandAction;
  /** 注入模型的英文正文，首行是 `/名称`；直接动作类指令没有正文 */
  prompt?: string;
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
    icon: "quill-write-02",
    labelKey: "chat.slashCommands.plan.label",
    descriptionKey: "chat.slashCommands.plan.description",
    action: "planMode",
  },
  {
    key: "builtin:goal",
    kind: "builtin",
    name: "goal",
    icon: "target",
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
    icon: "wheelchair",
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
    icon: "history",
    labelKey: "chat.slashCommands.compact.label",
    descriptionKey: "chat.slashCommands.compact.description",
    action: "compact",
  },
  {
    key: "builtin:teamwork",
    kind: "builtin",
    name: "teamwork",
    icon: "users",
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
    icon: "network",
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
    icon: "refresh-cw",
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
    icon: "code",
    labelKey: "chat.slashCommands.paiGuide.label",
    descriptionKey: "chat.slashCommands.paiGuide.description",
    prompt: [
      "/pai-guide",
      "Read the pai-guide skill first, then answer and act strictly according to it.",
    ].join("\n"),
  },
]);

const BUILTIN_COMMAND_NAMES = new Set(CHAT_SLASH_BUILTIN_COMMANDS.map((item) => item.name));

/**
 * skill 统一用的通用图标：取配置侧栏「技能」页自己的那一个（`ConfigView.vue` 的 tab 图标）。
 * skill 项不再各自配图标——skill 是用户自带的，界面没有它的专属图标可抄。
 */
export const SKILL_SLASH_COMMAND_ICON: AppIconName = "code";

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
    icon: SKILL_SLASH_COMMAND_ICON,
    description: String(skill?.description || "").trim() || undefined,
    prompt,
  };
}

/**
 * 从一条已发送的附加文本块反查图标：首行是 `/名称` 的才是指令块。
 * 内置项按名字查表，认不出的斜杠名按 skill 处理——额外文本块只有指令会以斜杠开头。
 */
export function slashCommandIconFromText(text: unknown): AppIconName | undefined {
  const firstLine = String(text || "").trim().split("\n")[0].trim();
  if (!/^\/[^\s/]+$/.test(firstLine)) return undefined;
  const name = firstLine.slice(1);
  const builtin = CHAT_SLASH_BUILTIN_COMMANDS.find((item) => item.name === name);
  return builtin ? builtin.icon : SKILL_SLASH_COMMAND_ICON;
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

/**
 * 按关键词过滤：空查询返回全量（内置在前，skill 在后）。
 *
 * `searchTextOf` 由调用方给出「这一行还能被什么词搜到」——内置项的中文显示名与描述
 * 只有界面层拿得到 `t()`，所以中英文搜索在这里靠它接进来：`/计划` 要能搜到 `plan`。
 * 不传就只按英文命令名匹配（纯函数本身不碰 i18n）。
 */
export function filterSlashCommands(
  commands: ChatSlashCommand[],
  query: string,
  searchTextOf?: (command: ChatSlashCommand) => string,
): ChatSlashCommand[] {
  const list = Array.isArray(commands) ? commands : [];
  const keyword = String(query || "").trim().toLowerCase();
  if (!keyword) return list;
  return list.filter((item) => {
    if (item.name.toLowerCase().includes(keyword)) return true;
    if (!searchTextOf) return false;
    return String(searchTextOf(item) || "").toLowerCase().includes(keyword);
  });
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
      .catch((error: unknown) => {
        // 只在这里打一次：加载是懒触发且只跑一次，失败后不再重试，
        // 所以菜单会一直只剩内置 8 项——留一条 warn 才能对上「技能没出来」的现场。
        console.warn("[斜杠指令] 技能清单加载失败，菜单只剩内置指令", error);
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
