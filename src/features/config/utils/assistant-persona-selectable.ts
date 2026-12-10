import type { PersonaProfile } from "../../../types/app";

/**
 * 能不能被选成「主助理」。
 *
 * 排除内置用户/系统人格（它们不是对话执行者），以及子智能体：子智能体的提示词开口就是
 * 「你是被分出来的子智能体，跑完这个会话就销毁」，而且没有记忆、权限与注入顺序。
 * 让它当主助理，用户拿到的是一个既不记事、又自认要被销毁的对话对象。
 *
 * 这里判的是「可选为当前对话执行者」，不是「能不能出现在列表里」——子智能体有自己的设置页。
 */
export function isAssistantSelectablePersona(persona: PersonaProfile | null | undefined): boolean {
  if (!persona) return false;
  if (persona.isBuiltInUser || persona.isBuiltInSystem) return false;
  if (persona.isSubagent) return false;
  const id = String(persona.id || "").trim();
  return id !== "" && id !== "user-persona" && id !== "system-persona";
}
