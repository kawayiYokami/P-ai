import { computed } from "vue";
import type { ChatMentionEntry } from "../../../types/app";
import { resolveExternalAgentLogo } from "../../config/utils/external-agent-logo";
import { resolveModelRoleApiConfigId } from "../../config/utils/model-role-options";
import { isAssistantSelectablePersona } from "../../config/utils/assistant-persona-selectable";
import { buildAgentPersonaOptions, isBuiltinDelegateAgentId } from "../../shared/agent-persona-options";

export function useChatPersonaConversationDerivedState(bindings: Record<string, any>) {
  const userPersona = computed(
    () => bindings.personas.value.find((p: any) => p.isBuiltInUser || p.id === "user-persona") ?? null,
  );
  const assistantPersonas = computed(() =>
    bindings.personas.value.filter((p: any) => isAssistantSelectablePersona(p)),
  );
  const assistantPersona = computed(
    () =>
      assistantPersonas.value.find((p: any) => p.id === bindings.assistantAgentId.value)
      ?? assistantPersonas.value[0]
      ?? null,
  );
  const currentForegroundConversationSummary = computed(() => {
    const currentConversationId = String(bindings.currentChatConversationId.value || "").trim();
    if (currentConversationId) {
      const matched = bindings.chatConversationItems.value.find(
        (item: any) => String(item.conversationId || "").trim() === currentConversationId,
      );
      if (matched) return matched;
    }
    return (
      bindings.unarchivedConversations.value.find((item: any) => !!item.isSystemNotificationConversation)
      || bindings.unarchivedConversations.value[0]
      || null
    );
  });
  const currentForegroundAgentId = computed(
    () => String(currentForegroundConversationSummary.value?.agentId || "").trim(),
  );
  const currentForegroundPersona = computed(
    () =>
      bindings.personas.value.find((p: any) => p.id === currentForegroundAgentId.value)
      ?? assistantPersona.value
      ?? assistantPersonas.value[0]
      ?? null,
  );
  function resolveForegroundTextApiConfigId(apiConfigId: string): string {
    const resolvedId = resolveModelRoleApiConfigId(apiConfigId, bindings.config);
    return bindings.config.apiConfigs.some((item: any) => item.id === resolvedId && item.enableText)
      ? resolvedId
      : "";
  }
  const currentConversationPreferredApiConfigId = computed(() => {
    const apiConfigId = String(bindings.currentChatPreferredApiConfigId?.value || "").trim();
    if (!apiConfigId) return "";
    return resolveForegroundTextApiConfigId(apiConfigId);
  });
  const currentForegroundApiConfigIds = computed(() => {
    const agentIds = bindings.agentOrderedApiConfigIds(currentForegroundPersona.value);
    return Array.from(new Set([
      currentConversationPreferredApiConfigId.value,
      ...agentIds,
    ].map((item: string) => resolveForegroundTextApiConfigId(String(item || "").trim())).filter(Boolean)));
  });
  const currentForegroundApiConfigId = computed(
    () => {
      return currentForegroundApiConfigIds.value[0]
        || resolveForegroundTextApiConfigId(bindings.agentConversationApiConfigId(currentForegroundPersona.value));
    },
  );
  const currentForegroundApiConfig = computed(
    () => {
      const resolvedId = resolveModelRoleApiConfigId(currentForegroundApiConfigId.value, bindings.config);
      return bindings.config.apiConfigs.find((a: any) => a.id === resolvedId) ?? null;
    },
  );
  const selectedPersonaEditor = computed(
    () => bindings.personas.value.find((p: any) => p.id === bindings.personaEditorId.value) ?? null,
  );
  const toolPersona = computed(() =>
    bindings.personas.value.find((p: any) => p.id === bindings.assistantAgentId.value)
    ?? assistantPersona.value
    ?? null,
  );
  const toolApiConfig = computed(() => {
    const resolvedId = bindings.agentConversationApiConfigId(toolPersona.value);
    if (!resolvedId) return null;
    return bindings.config.apiConfigs.find((a: any) => a.id === resolvedId) ?? null;
  });
  const userAvatarUrl = computed(
    () => bindings.resolveAvatarUrl(userPersona.value?.avatarPath, userPersona.value?.avatarUpdatedAt),
  );
  const userPersonaAvatarUrl = computed(() => userAvatarUrl.value);
  const selectedPersonaAvatarUrl = computed(
    () => bindings.resolveAvatarUrl(assistantPersona.value?.avatarPath, assistantPersona.value?.avatarUpdatedAt),
  );
  const currentForegroundPersonaAvatarUrl = computed(
    () => bindings.resolveAvatarUrl(currentForegroundPersona.value?.avatarPath, currentForegroundPersona.value?.avatarUpdatedAt),
  );
  const selectedPersonaEditorAvatarUrl = computed(
    () => bindings.resolveAvatarUrl(selectedPersonaEditor.value?.avatarPath, selectedPersonaEditor.value?.avatarUpdatedAt),
  );
  const chatPersonaNameMap = computed<Record<string, string>>(() => {
    const next: Record<string, string> = {};
    for (const persona of bindings.personas.value) {
      const id = String(persona.id || "").trim();
      if (!id) continue;
      const name = String(persona.name || "").trim();
      next[id] = name || id;
    }
    return next;
  });
  /**
   * 外部智能体自己的品牌图标（program → 内置静态资源 url）。
   *
   * 图标是前端静态资源，三端同一份，同步就能算出来：不调后端命令、不发请求，
   * 也就不会出现「头像先空一格再跳出来」。
   *
   * 用原色版，不用 `on-dark` 白版：头像槽不再给外部图标垫深色底，白版会看不见。
   * 单色标记（claude / codex / opencode / kimi / trae / devin）在深色主题下由
   * 全局样式反相，标记就编在 url 的 fragment 上——`#cli` 表示这是品牌图标，
   * `#cli-mono` 表示它还要按主题反相。fragment 不参与资源请求，图片照常加载。
   */
  const externalAgentIconMap = computed<Record<string, string>>(() => {
    const next: Record<string, string> = {};
    for (const persona of bindings.personas.value) {
      const program = String(persona?.external?.program || "").trim();
      if (!program || next[program]) continue;
      const logo = resolveExternalAgentLogo({
        backend: persona?.external?.backend,
        program,
      });
      if (!logo?.url) continue;
      next[program] = `${logo.url}${logo.monochrome ? "#cli-mono" : "#cli"}`;
    }
    return next;
  });

  const chatPersonaAvatarUrlMap = computed<Record<string, string>>(() => {
    const next: Record<string, string> = {};
    for (const persona of bindings.personas.value) {
      const id = String(persona.id || "").trim();
      if (!id) continue;
      const url = bindings.resolveAvatarUrl(persona.avatarPath, persona.avatarUpdatedAt);
      if (url) {
        next[id] = url;
        continue;
      }
      // 外部智能体还没上传头像时，用它自己品牌的图标：那是它本来的标志，
      // 拿 PAI 的品牌 logo 顶上等于给它换了个身份。
      const program = String(persona.external?.program || "").trim();
      const cliIcon = program ? String(externalAgentIconMap.value[program] || "").trim() : "";
      if (cliIcon) {
        next[id] = cliIcon;
        continue;
      }
      if (!persona.isBuiltInUser && persona.id !== "user-persona") {
        next[id] = bindings.resolveBrandAvatarUrl();
      }
    }
    return next;
  });
  const chatMentionEntries = computed<ChatMentionEntry[]>(() => {
    const localeName = bindings.config.uiLanguage === "en-US" ? "en" : "zh-CN";
    const currentAgentId = String(currentForegroundAgentId.value || "").trim();
    const textCapableApiIds = new Set(
      (bindings.config.apiConfigs || [])
        .filter((api: any) => !!api.enableText && bindings.isTextRequestFormat(api.requestFormat))
        .map((api: any) => String(api.id || "").trim())
        .filter(Boolean),
    );
    const items: ChatMentionEntry[] = [];
    for (const persona of bindings.personas.value) {
      if (persona.isBuiltInSystem || persona.id === "system-persona") continue;
      const agentId = String(persona.id || "").trim();
      if (!agentId) continue;
      const agentName = String(persona.name || "").trim() || agentId;
      const avatarUrl = String(chatPersonaAvatarUrlMap.value[agentId] || "").trim() || undefined;
      const backgroundTaskCount = bindings.agentWorkPresence.activeWorkCountForAgent(
        String(bindings.currentChatConversationId.value || "").trim(),
        agentId,
      );
      const isUserPersona = agentId === "user-persona" || persona.isBuiltInUser;
      const isExternalAgent = !!persona.external;
      const isCurrentRuntimeAgent = agentId === currentAgentId;
      const hasTextModel = bindings.agentOrderedApiConfigIds(persona).some((apiConfigId: string) => {
        const resolvedId = resolveModelRoleApiConfigId(apiConfigId, bindings.config);
        return textCapableApiIds.has(resolvedId);
      });
      let mentionable = true;
      let unavailableReason = "";
      let hidden = false;
      if (isUserPersona) {
        mentionable = false;
        hidden = true;
        unavailableReason = bindings.t("chat.mentionUnavailableUserPersona");
      } else if (isCurrentRuntimeAgent) {
        mentionable = false;
        hidden = true;
        unavailableReason = bindings.t("chat.mentionUnavailableSelf");
      } else if (isExternalAgent) {
        // 外部智能体不能作为委托目标（@ 提及走委托链路），只能经 team_recruit 招募为队友。
        mentionable = false;
        hidden = true;
        unavailableReason = bindings.t("chat.mentionUnavailableExternal");
      } else if (!isBuiltinDelegateAgentId(agentId)) {
        // 用户侧只能发起三种内置子智能体委托（worker / reviewer / explore）。
        mentionable = false;
        hidden = true;
        unavailableReason = bindings.t("chat.mentionUnavailableNotSubagent");
      } else if (!hasTextModel) {
        mentionable = false;
        unavailableReason = bindings.t("chat.mentionUnavailableNoModel");
      }
      items.push({
        agentId,
        agentName,
        avatarUrl,
        isFrontSpeaking: isCurrentRuntimeAgent,
        hasBackgroundTask: backgroundTaskCount > 0,
        mentionable,
        hidden,
        unavailableReason: unavailableReason || undefined,
      });
    }
    return items.sort((left, right) => {
      if (left.isFrontSpeaking !== right.isFrontSpeaking) return left.isFrontSpeaking ? -1 : 1;
      if (left.mentionable !== right.mentionable) return left.mentionable ? -1 : 1;
      if (left.hasBackgroundTask !== right.hasBackgroundTask) return left.hasBackgroundTask ? -1 : 1;
      if (left.agentId === "user-persona" && right.agentId !== "user-persona") return -1;
      if (right.agentId === "user-persona" && left.agentId !== "user-persona") return 1;
      return left.agentName.localeCompare(right.agentName, localeName);
    });
  });
  const createConversationAgentOptions = computed(() =>
    buildAgentPersonaOptions({
      personas: bindings.personas.value || [],
      apiConfigs: bindings.config.apiConfigs || [],
      expertApiConfigId: bindings.config.expertApiConfigId,
      toolReviewApiConfigId: bindings.config.toolReviewApiConfigId,
    }),
  );
  return {
    userPersona,
    assistantPersonas,
    assistantPersona,
    currentForegroundConversationSummary,
    currentForegroundAgentId,
    currentConversationPreferredApiConfigId,
    currentForegroundApiConfigIds,
    currentForegroundApiConfigId,
    currentForegroundApiConfig,
    currentForegroundPersona,
    selectedPersonaEditor,
    toolPersona,
    toolApiConfig,
    userAvatarUrl,
    userPersonaAvatarUrl,
    selectedPersonaAvatarUrl,
    currentForegroundPersonaAvatarUrl,
    selectedPersonaEditorAvatarUrl,
    chatPersonaNameMap,
    chatPersonaAvatarUrlMap,
    chatMentionEntries,
    createConversationAgentOptions,
  };
}
