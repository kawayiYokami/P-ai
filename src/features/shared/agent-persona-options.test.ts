import { describe, expect, it } from "vitest";
import type { ApiConfigItem, PersonaProfile } from "../../types/app";
import { buildAgentPersonaOptions, isBuiltinDelegateAgentId } from "./agent-persona-options";

const personas = [
  { id: "alice", name: "爱丽丝", isBuiltInUser: false, isSubagent: true, apiConfigIds: ["role:expert"] },
  { id: "bob", name: "鲍勃", isBuiltInUser: false, isSubagent: true, apiConfigIds: ["model-ops"] },
  { id: "carol", name: "卡罗尔", isBuiltInUser: false, apiConfigIds: ["model-ops"] },
] as PersonaProfile[];

const apiConfigs = [
  { id: "model-ops", name: "运维模型", displayName: "ops-1", model: "ops-1", enableText: true },
] as ApiConfigItem[];

describe("buildAgentPersonaOptions", () => {
  it("maps each persona to one option", () => {
    const options = buildAgentPersonaOptions({
      personas,
      apiConfigs,
      expertApiConfigId: "model-gone",
    });
    expect(options).toHaveLength(3);
    const alice = options.find((option) => option.agentId === "alice");
    expect(alice).toBeDefined();
    expect(alice?.modelName).toBeUndefined();
    const bob = options.find((option) => option.agentId === "bob");
    expect(bob?.modelName).toBe("ops-1");
    const carol = options.find((option) => option.agentId === "carol");
    expect(carol?.modelName).toBeUndefined();
    expect(carol?.apiConfigId).not.toBe("model-ops");
  });

  it("ignores the legacy apiConfigId field even on subagents", () => {
    const legacy = [
      { id: "dave", name: "戴夫", isBuiltInUser: false, isSubagent: true, apiConfigId: "model-ops", apiConfigIds: [] },
    ] as unknown as PersonaProfile[];
    const options = buildAgentPersonaOptions({ personas: legacy, apiConfigs, expertApiConfigId: "model-gone" });
    expect(options[0]?.modelName).toBeUndefined();
  });

  it("exposes the persona direct child agents as childAgentIds", () => {
    const withChildren = [
      { id: "lead", name: "组长", isBuiltInUser: false, apiConfigIds: ["model-ops"], childAgentIds: ["alice", ""] },
    ] as PersonaProfile[];
    const options = buildAgentPersonaOptions({ personas: withChildren, apiConfigs });
    expect(options).toHaveLength(1);
    expect(options[0].childAgentIds).toEqual(["alice"]);
  });

  it("skips the built-in user persona", () => {
    const withUser = [
      { id: "user-persona", name: "用户", isBuiltInUser: true },
      ...personas,
    ] as PersonaProfile[];
    const options = buildAgentPersonaOptions({ personas: withUser, apiConfigs });
    expect(options.map((option) => option.agentId)).toEqual(["alice", "bob", "carol"]);
  });

  it("skips the built-in system personas", () => {
    const withSystem = [
      { id: "internal-system", name: "内部系统人格", isBuiltInSystem: true },
      { id: "system-persona", name: "pai system" },
      ...personas,
    ] as PersonaProfile[];
    const options = buildAgentPersonaOptions({ personas: withSystem, apiConfigs });
    expect(options.map((option) => option.agentId)).toEqual(["alice", "bob", "carol"]);
  });
});

describe("isBuiltinDelegateAgentId", () => {
  it("only accepts the three built-in delegate subagents", () => {
    expect(isBuiltinDelegateAgentId("deputy-agent")).toBe(true);
    expect(isBuiltinDelegateAgentId("reviewer")).toBe(true);
    expect(isBuiltinDelegateAgentId("explore-agent")).toBe(true);
    expect(isBuiltinDelegateAgentId("leader-agent")).toBe(false);
    expect(isBuiltinDelegateAgentId("ext-codex")).toBe(false);
    expect(isBuiltinDelegateAgentId("")).toBe(false);
    expect(isBuiltinDelegateAgentId(null)).toBe(false);
  });
});
