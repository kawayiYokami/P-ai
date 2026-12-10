import { describe, expect, it } from "vitest";
import { isAssistantSelectablePersona } from "./assistant-persona-selectable";
import type { PersonaProfile } from "../../../types/app";

function persona(overrides: Partial<PersonaProfile>): PersonaProfile {
  return {
    id: "p",
    name: "p",
    systemPrompt: "",
    createdAt: "2026-12-10T00:00:00Z",
    updatedAt: "2026-12-10T00:00:00Z",
    ...overrides,
  };
}

/**
 * 守卫：主助理选项只放「能真的当对话执行者」的人格。
 *
 * 子智能体被选成主助理不会报错，只会让用户得到一个既不记事、又自认跑完就销毁的对话对象，
 * 所以这条判定单独锁住，而不是散在组件的 filter 里。
 */
describe("主助理可选口径", () => {
  it("普通人格可选", () => {
    expect(isAssistantSelectablePersona(persona({ id: "default-agent", name: "助理" }))).toBe(true);
    expect(isAssistantSelectablePersona(persona({ id: "custom-1", name: "自定义" }))).toBe(true);
  });

  it("三个子智能体一律不可选", () => {
    for (const id of ["deputy-agent", "reviewer", "explore-agent"]) {
      expect(isAssistantSelectablePersona(persona({ id, isSubagent: true }))).toBe(false);
    }
  });

  it("内置用户/系统人格不可选", () => {
    expect(isAssistantSelectablePersona(persona({ id: "user-persona" }))).toBe(false);
    expect(isAssistantSelectablePersona(persona({ id: "system-persona" }))).toBe(false);
    expect(isAssistantSelectablePersona(persona({ id: "random", isBuiltInUser: true }))).toBe(false);
    expect(isAssistantSelectablePersona(persona({ id: "random", isBuiltInSystem: true }))).toBe(false);
  });

  it("空对象与空 id 不当作可选", () => {
    expect(isAssistantSelectablePersona(null)).toBe(false);
    expect(isAssistantSelectablePersona(undefined)).toBe(false);
    expect(isAssistantSelectablePersona(persona({ id: "  " }))).toBe(false);
  });
});
