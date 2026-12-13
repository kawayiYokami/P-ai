import { useAppBootstrap } from "../../shell/composables/use-app-bootstrap";
import {
  applyAgentAvatarGeneratedUpdate,
  applyChatSettingsBootstrapUpdate,
  applyConfigBootstrapUpdate,
  applyConversationApiBootstrapUpdate,
  shouldApplyAvatarGenerated,
} from "../../config/composables/use-config-bootstrap-sync";

export function useChatWindowBootstrap(bindings: Record<string, any>) {
  return useAppBootstrap({
    setViewMode: (mode) => {
      bindings.viewMode.value = mode;
    },
    initWindowMode: () => bindings.initWindow(),
    onThemeChanged: (theme) => {
      bindings.applyTheme(theme);
    },
    onLocaleChanged: (payload) => {
      const lang = bindings.normalizeLocale(payload);
      bindings.config.uiLanguage = lang;
      bindings.locale.value = lang;
    },
    onAgentWorkStarted: (payload) => {
      bindings.agentWorkPresence.markAgentWorkStarted(payload);
    },
    onAgentWorkStopped: (payload) => {
      bindings.agentWorkPresence.markAgentWorkStopped(payload);
    },
    onTerminalApprovalRequested: (payload) => {
      bindings.enqueueTerminalApprovalRequest(payload);
    },
    onTerminalApprovalResolved: (payload) => {
      bindings.removeTerminalApprovalRequest(payload?.requestId);
    },
    onConversationApiUpdated: async (payload) => {
      applyConversationApiBootstrapUpdate({ config: bindings.config }, payload);
      bindings.clearMatchingConversationChatErrors((text: string) => text.includes("不支持图片附件") || text.includes("PDF 附件"));
      if (bindings.viewMode.value === "chat") {
        await bindings.refreshConversationHistory();
      }
    },
    onChatSettingsUpdated: async (payload) => {
      applyChatSettingsBootstrapUpdate({
        assistantAgentId: bindings.assistantAgentId,
        personaEditorId: bindings.personaEditorId,
        userAlias: bindings.userAlias,
        selectedPdfReadMode: bindings.selectedPdfReadMode,
        backgroundVoiceScreenshotKeywords: bindings.backgroundVoiceScreenshotKeywords,
        backgroundVoiceScreenshotMode: bindings.backgroundVoiceScreenshotMode,
      }, payload);
      if (bindings.viewMode.value === "chat") {
        await bindings.refreshConversationHistory();
      }
    },
    onConfigUpdated: (payload) => {
      applyConfigBootstrapUpdate({
        config: bindings.config,
        createApiConfig: bindings.createApiConfig,
        buildConfigSnapshotJson: bindings.buildConfigSnapshotJson,
        lastSavedConfigJson: bindings.lastSavedConfigJson,
        normalizeUiSizeScale: bindings.normalizeUiSizeScale,
        updateGithubUpdateMethod: bindings.updateGithubUpdateMethod,
        normalizeRuntimeConfigNumbers: bindings.normalizeRuntimeConfigNumbers,
      }, payload);
    },
    // 配置整体重载：只重拉四类数据（供应商 / MCP 在 config 里，智能体在 agents 里，
    // 一次 load_app_bootstrap_snapshot 全拿），SKILL 由斜杠指令自己重拉。不重载页面。
    onConfigReloadRequested: () => {
      void bindings.loadBootstrapSnapshot?.();
    },
    onAvatarGenerated: (payload) => {
      // 失败事件带 origin：只有触发它的那个窗口弹卡；成功事件两个窗口都要当场换图。
      if (!shouldApplyAvatarGenerated(payload, "chat")) return;
      applyAgentAvatarGeneratedUpdate({
        personas: bindings.personas,
        avatarError: bindings.avatarError,
        ensureAvatarCached: bindings.ensureAvatarCached,
        onFailed: (info) => {
          bindings.quickModelUnavailable?.show?.(info);
        },
      }, payload);
    },
    onPersonasUpdated: () => {
      // 别处改了人格表：就地重拉，气泡署名才不会停在旧名字或 agent-id。
      void bindings.refreshPersonasAfterExternalChange?.();
    },
    onToolReviewReportsUpdated: (payload) => {
      const payloadConversationId = String(payload?.conversationId || "").trim();
      const currentConversationId = String(bindings.currentChatConversationId.value || "").trim();
      if (!payloadConversationId || payloadConversationId !== currentConversationId) return;
      bindings.toolReviewRefreshTick.value += 1;
    },
    onRecordHotkeyProbe: ({ state, seq }) => {
      if (seq > 0) {
        if (seq <= bindings.recordHotkeyProbeLastSeq.value) return;
        bindings.recordHotkeyProbeLastSeq.value = seq;
      }
      if (state === "released") {
        bindings.recordHotkeyProbeDown.value = false;
      }
      if (bindings.viewMode.value !== "chat") return;
      if (state === "released") {
        bindings.recordHotkey?.handleExternalState?.("released");
        return;
      }
      if (!bindings.config.recordBackgroundWakeEnabled) return;
      if (state === "pressed") {
        bindings.recordHotkeyProbeDown.value = true;
        bindings.recordHotkey?.handleExternalState?.("pressed");
      }
    },
  });
}
