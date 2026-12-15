import type { AppConfig, ChatSettings, PersonaProfile } from "../../types/app";
import {
  buildOnboardingAgents,
  buildOnboardingConfig,
  resolveOnboardingTargetAgentId,
} from "./first-launch";
import { isSimpleSetupDraftComplete, type SimpleSetupDraft } from "../config/quick-setup/quick-setup-provider";
import { hasUsableTextLlm } from "../config/quick-setup/usable-text-llm";

export type FirstLaunchFailureCode = "modelIncomplete" | "noUsableModel" | "refreshFailed";

export class FirstLaunchInitializationError extends Error {
  readonly code: FirstLaunchFailureCode;

  constructor(code: FirstLaunchFailureCode) {
    super(code);
    this.name = "FirstLaunchInitializationError";
    this.code = code;
  }
}

export type FirstLaunchInvoke = <T>(command: string, args?: Record<string, unknown>) => Promise<T>;

export interface CompleteFirstLaunchInput {
  draft: SimpleSetupDraft;
  assistantName: string;
  userAlias: string;
  memoryEnabled: boolean;
  assistantAgentId: string;
}

export interface CompleteFirstLaunchDeps {
  invoke: FirstLaunchInvoke;
  buildConfigPayload: () => AppConfig;
  loadBootstrapSnapshot: () => Promise<boolean>;
  providerName: string;
  fallbackAssistantName: string;
  fallbackUserAlias: string;
}

/**
 * 第 5 步确认后的初始化保存。
 * 模型配置最后写并作为提交点；任一步失败都会向上抛出，向导停留在第 5 步重试。
 */
export async function completeFirstLaunchOnboarding(
  input: CompleteFirstLaunchInput,
  deps: CompleteFirstLaunchDeps,
): Promise<{ targetAgentId: string; config: AppConfig }> {
  if (!isSimpleSetupDraftComplete(input.draft)) {
    throw new FirstLaunchInitializationError("modelIncomplete");
  }

  const assistantName = String(input.assistantName || "").trim() || deps.fallbackAssistantName;
  const userAlias = String(input.userAlias || "").trim() || deps.fallbackUserAlias;

  await deps.invoke<ChatSettings>("patch_chat_settings", {
    input: { userAlias },
  });

  const agents = await deps.invoke<PersonaProfile[]>("load_agents");
  const targetAgentId = resolveOnboardingTargetAgentId(input.assistantAgentId, agents);
  const updatedAgents = buildOnboardingAgents(agents, targetAgentId, assistantName);
  await deps.invoke<PersonaProfile[]>("save_agents", {
    input: { agents: updatedAgents },
  });

  if (!input.memoryEnabled) {
    await deps.invoke<{ agentId: string; mode: string }>("set_agent_memory_recall_mode", {
      input: { agentId: targetAgentId, mode: "off" },
    });
  }

  const nextConfig = buildOnboardingConfig(
    deps.buildConfigPayload(),
    input.draft,
    deps.providerName,
  );
  if (!hasUsableTextLlm(nextConfig)) {
    throw new FirstLaunchInitializationError("noUsableModel");
  }

  const saveResult = await deps.invoke<{ config?: AppConfig }>("save_config", {
    config: nextConfig,
  });
  const savedConfig = saveResult?.config || nextConfig;
  if (!hasUsableTextLlm(savedConfig)) {
    throw new FirstLaunchInitializationError("noUsableModel");
  }

  const refreshed = await deps.loadBootstrapSnapshot();
  if (refreshed === false) {
    throw new FirstLaunchInitializationError("refreshFailed");
  }

  return { targetAgentId, config: savedConfig };
}
