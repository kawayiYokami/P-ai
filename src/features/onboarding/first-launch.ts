import type { AppConfig, PersonaProfile } from "../../types/app";
import { applyLlmDraftToConfig, type SimpleSetupDraft } from "../config/quick-setup/quick-setup-provider";
import { hasUsableTextLlm } from "../config/quick-setup/usable-text-llm";
import {
  LEGACY_COMPLETED_ONBOARDING_PAGES,
  ONBOARDING_PAGES,
  type OnboardingPageDefinition,
} from "./onboarding-pages";

export const FIRST_LAUNCH_ASSISTANT_FALLBACK = "Pai";

/** 已完成引导页：读记录；缺失或为空时，有可用模型的老用户按基线推导（不写盘）。 */
export function resolveCompletedOnboardingPages(config: AppConfig | null | undefined): string[] {
  if (!config) return [];
  const recorded = Array.isArray(config.onboardingCompletedPages)
    ? config.onboardingCompletedPages.map((id) => String(id || "").trim()).filter(Boolean)
    : [];
  if (recorded.length > 0) return Array.from(new Set(recorded));
  return hasUsableTextLlm(config) ? [...LEGACY_COMPLETED_ONBOARDING_PAGES] : [];
}

/** 待补页：注册表中适用于当前用户且尚未完成的页，按注册顺序排列。 */
export function resolvePendingOnboardingPages(
  config: AppConfig | null | undefined,
  pages: readonly OnboardingPageDefinition[] = ONBOARDING_PAGES,
): OnboardingPageDefinition[] {
  if (!config) return [];
  const completed = new Set(resolveCompletedOnboardingPages(config));
  return pages.filter((page) => (
    !completed.has(page.id) && (page.isApplicable ? page.isApplicable(config) : true)
  ));
}

/** 启动就绪后是否展示首次启动向导：存在待补页就展示。 */
export function shouldShowFirstLaunchWizard(config: AppConfig | null | undefined): boolean {
  if (!config) return false;
  return resolvePendingOnboardingPages(config).length > 0;
}

/** 向导第 3 步预填的主助理称呼：当前主助理名，空值时回退 Pai。 */
export function resolveOnboardingAssistantName(personas: PersonaProfile[], assistantAgentId: string): string {
  const targetId = String(assistantAgentId || "").trim();
  const list = Array.isArray(personas) ? personas : [];
  const target = list.find((persona) => String(persona.id || "").trim() === targetId)
    || list.find((persona) => String(persona.id || "").trim() === "default-agent");
  const name = String(target?.name || "").trim();
  return name || FIRST_LAUNCH_ASSISTANT_FALLBACK;
}

/** 记忆里保存的默认主助理：优先当前 assistantAgentId，缺失时回落到 default-agent 或首个非用户/系统人格。 */
export function resolveOnboardingTargetAgentId(preferredAgentId: string, agents: PersonaProfile[]): string {
  const list = Array.isArray(agents) ? agents : [];
  const selectable = list.filter((agent) => {
    const id = String(agent.id || "").trim();
    return !agent.isBuiltInUser
      && !agent.isBuiltInSystem
      && id !== "user-persona"
      && id !== "system-persona";
  });
  const preferred = String(preferredAgentId || "").trim();
  if (preferred && selectable.some((agent) => String(agent.id || "").trim() === preferred)) {
    return preferred;
  }
  if (selectable.some((agent) => String(agent.id || "").trim() === "default-agent")) {
    return "default-agent";
  }
  return String(selectable[0]?.id || preferred || "default-agent").trim();
}

/** 只改目标主助理的称呼；其他自建人格与记忆设置保持原样。 */
export function buildOnboardingAgents(
  agents: PersonaProfile[],
  targetAgentId: string,
  assistantName: string,
): PersonaProfile[] {
  const targetId = String(targetAgentId || "").trim();
  const name = String(assistantName || "").trim();
  if (!name) return agents;
  return (Array.isArray(agents) ? agents : []).map((agent) => (
    String(agent.id || "").trim() === targetId
      ? { ...agent, name }
      : agent
  ));
}

/** 在配置副本上合并语言与快速模型配置，避免保存失败时污染当前运行态。 */
export function buildOnboardingConfig(
  baseConfig: AppConfig,
  draft: SimpleSetupDraft,
  providerName: string,
): AppConfig {
  const next: AppConfig = {
    ...baseConfig,
    shellWorkspaces: Array.isArray(baseConfig.shellWorkspaces) ? [...baseConfig.shellWorkspaces] : [],
    mcpServers: Array.isArray(baseConfig.mcpServers) ? [...baseConfig.mcpServers] : [],
    remoteImChannels: Array.isArray(baseConfig.remoteImChannels) ? [...baseConfig.remoteImChannels] : [],
    searchEngines: Array.isArray(baseConfig.searchEngines) ? [...baseConfig.searchEngines] : undefined,
    searchMode: baseConfig.searchMode ? { ...baseConfig.searchMode } : undefined,
    providerNonStreamBaseUrls: Array.isArray(baseConfig.providerNonStreamBaseUrls)
      ? [...baseConfig.providerNonStreamBaseUrls]
      : undefined,
    apiProviders: Array.isArray(baseConfig.apiProviders) ? [...baseConfig.apiProviders] : [],
    imageProviders: Array.isArray(baseConfig.imageProviders) ? [...baseConfig.imageProviders] : [],
    apiConfigs: Array.isArray(baseConfig.apiConfigs) ? [...baseConfig.apiConfigs] : [],
  };
  next.uiLanguage = draft.uiLanguage;
  next.simpleSetupMode = false;
  applyLlmDraftToConfig(next, draft, providerName);
  return next;
}
