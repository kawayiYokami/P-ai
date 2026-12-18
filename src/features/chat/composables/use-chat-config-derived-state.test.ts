import { describe, expect, it } from "vitest";
import type { AppConfig } from "../../../types/app";
import { MODEL_ROLE_EXPERT_API_CONFIG_ID } from "../../config/utils/model-role-options";
import { useChatConfigDerivedState } from "./use-chat-config-derived-state";

const config = {
  apiConfigs: [
    { id: "model-expert", enableText: true, requestFormat: "openai" },
    { id: "model-ops", enableText: true, requestFormat: "openai" },
  ],
  apiProviders: [],
  expertApiConfigId: "model-expert",
  visionApiConfigId: "",
  sttApiConfigId: "",
} as unknown as AppConfig;

describe("useChatConfigDerivedState agent model fields", () => {
  it("ignores apiConfigIds on ordinary agents and falls back to the expert role", () => {
    const state = useChatConfigDerivedState(config);
    const ordinary = { id: "agent-a", isSubagent: false, apiConfigIds: ["model-ops"] };
    expect(state.agentOrderedApiConfigIds(ordinary)).toEqual([MODEL_ROLE_EXPERT_API_CONFIG_ID]);
    expect(state.agentConversationApiConfigId(ordinary)).toBe("model-expert");
    expect(state.applyAgentPrimaryApiConfigLocally(ordinary, "model-expert")).toBe(false);
    expect(ordinary.apiConfigIds).toEqual(["model-ops"]);
  });

  it("reads apiConfigIds on subagents and only writes back the current field", () => {
    const state = useChatConfigDerivedState(config);
    const subagent = { id: "worker", isSubagent: true, apiConfigIds: ["model-ops"] };
    expect(state.agentOrderedApiConfigIds(subagent)).toEqual(["model-ops"]);
    expect(state.agentConversationApiConfigId(subagent)).toBe("model-ops");
    expect(state.applyAgentPrimaryApiConfigLocally(subagent, "model-expert")).toBe(true);
    expect(subagent.apiConfigIds).toEqual(["model-expert"]);
    expect("apiConfigId" in subagent).toBe(false);
  });
});
