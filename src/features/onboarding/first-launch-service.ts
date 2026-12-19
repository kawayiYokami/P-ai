import type { AppConfig, ChatSettings, PersonaProfile } from "../../types/app";
import {
  buildOnboardingAgents,
  buildOnboardingConfig,
  resolveCompletedOnboardingPages,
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

/** 在老用户基线与已有记录基础上追加完成页，保持既有顺序并去重。 */
function completedPagesAfter(config: AppConfig, pageId: string): string[] {
  const completed = resolveCompletedOnboardingPages(config);
  return completed.includes(pageId) ? completed : [...completed, pageId];
}

async function saveCompletedPageConfig(
  baseConfig: AppConfig,
  pageId: string,
  deps: CompleteFirstLaunchDeps,
  recordBaseConfig: AppConfig = baseConfig,
): Promise<AppConfig> {
  const nextConfig: AppConfig = {
    ...baseConfig,
    onboardingCompletedPages: completedPagesAfter(recordBaseConfig, pageId),
  };
  const saveResult = await deps.invoke<{ config?: AppConfig }>("save_config", {
    config: nextConfig,
  });
  return saveResult?.config || nextConfig;
}

async function refreshOrThrow(deps: CompleteFirstLaunchDeps): Promise<void> {
  const refreshed = await deps.loadBootstrapSnapshot();
  if (refreshed === false) {
    throw new FirstLaunchInitializationError("refreshFailed");
  }
}

/**
 * 提交单个引导页：执行该页的保存动作，成功写盘后追加该页完成记录并刷新界面。
 * 任一步失败都会向上抛出，向导停留在当前页重试，完成记录不追加该页 id。
 */
export async function submitFirstLaunchPage(
  pageId: string,
  input: CompleteFirstLaunchInput,
  deps: CompleteFirstLaunchDeps,
): Promise<{ targetAgentId: string; config: AppConfig }> {
  const assistantAgentId = String(input.assistantAgentId || "").trim();

  if (pageId === "language") {
    const nextConfig: AppConfig = {
      ...deps.buildConfigPayload(),
      uiLanguage: input.draft.uiLanguage,
    };
    const savedConfig = await saveCompletedPageConfig(nextConfig, pageId, deps);
    await refreshOrThrow(deps);
    return { targetAgentId: assistantAgentId, config: savedConfig };
  }

  if (pageId === "theme") {
    const savedConfig = await saveCompletedPageConfig(deps.buildConfigPayload(), pageId, deps);
    await refreshOrThrow(deps);
    return { targetAgentId: assistantAgentId, config: savedConfig };
  }

  if (pageId === "names") {
    const assistantName = String(input.assistantName || "").trim() || deps.fallbackAssistantName;
    const userAlias = String(input.userAlias || "").trim() || deps.fallbackUserAlias;
    await deps.invoke<ChatSettings>("patch_chat_settings", {
      input: { userAlias },
    });
    const agents = await deps.invoke<PersonaProfile[]>("load_agents");
    const targetAgentId = resolveOnboardingTargetAgentId(assistantAgentId, agents);
    const updatedAgents = buildOnboardingAgents(agents, targetAgentId, assistantName);
    await deps.invoke<PersonaProfile[]>("save_agents", {
      input: { agents: updatedAgents },
    });
    const savedConfig = await saveCompletedPageConfig(deps.buildConfigPayload(), pageId, deps);
    await refreshOrThrow(deps);
    return { targetAgentId, config: savedConfig };
  }

  if (pageId === "models") {
    if (!isSimpleSetupDraftComplete(input.draft)) {
      throw new FirstLaunchInitializationError("modelIncomplete");
    }
    const baseConfig = deps.buildConfigPayload();
    const nextConfig = buildOnboardingConfig(
      baseConfig,
      input.draft,
      deps.providerName,
    );
    if (!hasUsableTextLlm(nextConfig)) {
      throw new FirstLaunchInitializationError("noUsableModel");
    }
    const savedConfig = await saveCompletedPageConfig(nextConfig, pageId, deps, baseConfig);
    if (!hasUsableTextLlm(savedConfig)) {
      throw new FirstLaunchInitializationError("noUsableModel");
    }
    await refreshOrThrow(deps);
    return { targetAgentId: assistantAgentId, config: savedConfig };
  }

  if (pageId === "memory") {
    let targetAgentId = assistantAgentId;
    if (!input.memoryEnabled) {
      const agents = await deps.invoke<PersonaProfile[]>("load_agents");
      targetAgentId = resolveOnboardingTargetAgentId(assistantAgentId, agents);
      await deps.invoke<{ agentId: string; mode: string }>("set_agent_memory_recall_mode", {
        input: { agentId: targetAgentId, mode: "off" },
      });
    }
    const savedConfig = await saveCompletedPageConfig(deps.buildConfigPayload(), pageId, deps);
    await refreshOrThrow(deps);
    return { targetAgentId, config: savedConfig };
  }

  // 未内置的新增页：本页没有额外保存动作，只追加完成记录。
  const savedConfig = await saveCompletedPageConfig(deps.buildConfigPayload(), pageId, deps);
  await refreshOrThrow(deps);
  return { targetAgentId: assistantAgentId, config: savedConfig };
}
