import type { AgentWorkSignalPayload, AppConfig } from "../../../types/app";
import type { PersistedThemePreferences } from "../theme/theme-types";
import { clearWindowChatViewStreamBindings, invokeTauri, onTransportNotification } from "../../../services/tauri-api";
import {
  clearLastActiveConversationId,
  readLastActiveAppRoot,
  writeLastActiveAppRoot,
} from "../../chat/utils/last-active-conversation";

type ViewMode = "chat" | "archives" | "config";
type ConversationApiSettingsPayload = {
  expertApiConfigId: string;
  visionApiConfigId?: string;
  toolReviewApiConfigId?: string;
  sttApiConfigId?: string;
  sttAutoSend?: boolean;
};
type ChatSettingsPayload = {
  assistantAgentId: string;
  userAlias: string;
  responseStyleId: string;
  pdfReadMode?: "text" | "image";
  backgroundVoiceScreenshotKeywords?: string;
  backgroundVoiceScreenshotMode?: "desktop" | "focused_window";
};

export type TerminalApprovalRequestPayload = {
  requestId: string;
  title: string;
  message: string;
  approvalKind: string;
  sessionId: string;
  toolName?: string;
  summary?: string;
  callPreview?: string;
  cwd?: string;
  command?: string;
  requestedPath?: string;
  reason?: string;
  existingPaths?: string[];
  targetPaths?: string[];
  reviewOpinion?: string;
  reviewModelName?: string;
};

type AppBootstrapOptions = {
  setViewMode: (mode: ViewMode) => void;
  initWindowMode: () => ViewMode;
  onThemeChanged: (theme: PersistedThemePreferences) => void;
  onLocaleChanged: (locale: string) => void;
  onTerminalApprovalRequested?: (payload: TerminalApprovalRequestPayload) => void;
  onTerminalApprovalResolved?: (payload: { requestId?: string; approved?: boolean; reason?: string }) => void;
  onConversationApiUpdated?: (payload: ConversationApiSettingsPayload) => void;
  onChatSettingsUpdated?: (payload: ChatSettingsPayload) => void;
  onConfigUpdated?: (payload: AppConfig) => void;
  /**
   * 收到配置整体重载请求时是否刷新本窗口页面。
   *
   * 只有 chat 窗口该开：它把配置拆进大量派生状态，逐项重放的成本高于整页重载。
   * 设置与归档窗口不读这份配置，被重启只会把用户正在做的事清空。
   */
  reloadOnConfigReload?: boolean;
  /** 后台生成完人格头像后由后端推来；成功带图路径，失败带原因与触发宿主。 */
  onAvatarGenerated?: (payload: {
    agentId?: string;
    ok?: boolean;
    path?: string;
    updatedAt?: string;
    error?: string;
    origin?: string;
  }) => void;
  /** 人格表被写入后由后端推来（设置页保存、config 工具新增/改名）：各窗口就地重拉，不轮询。 */
  onPersonasUpdated?: (payload: { reason?: string }) => void;
  onAgentWorkStarted?: (payload: AgentWorkSignalPayload) => void;
  onAgentWorkStopped?: (payload: AgentWorkSignalPayload) => void;
  onRecordHotkeyProbe?: (payload: { state: "pressed" | "released"; seq: number }) => void;
  onToolReviewReportsUpdated?: (payload: { conversationId?: string; reportId?: string; status?: string }) => void;
};

export function useAppBootstrap(options: AppBootstrapOptions) {
  const unlisteners: Array<() => void> = [];

  async function mount() {
    try {
      const info = await invokeTauri<{ appRoot: string; dataPath: string; configPath: string; isPortable: boolean }>("get_app_runtime_info");
      const currentRoot = String((info as any)?.appRoot || (info as any)?.app_root || (info as any)?.dataPath || (info as any)?.data_path || "").trim();
      if (currentRoot) {
        const lastRoot = readLastActiveAppRoot();
        if (lastRoot && lastRoot !== currentRoot) {
          clearLastActiveConversationId();
        }
        writeLastActiveAppRoot(currentRoot);
      }
    } catch {
      // 非 Tauri 环境（如纯 Web）或命令未就绪时忽略
    }
    const mode = options.initWindowMode();
    options.setViewMode(mode);
    // 窗口启动/重载后先清理本窗口残留的流式绑定（旧 bindingId 的 channel 在 JS 侧
    // 已失效但 Rust 侧注册仍残留，且 Tauri 的 Channel::send 在 callback 不存在时仍
    // 返回 Ok，僵尸注册无法自动清理）。必须在重新绑定之前执行——绑定只发生在用户
    // 切换会话或发送消息时，晚于本处。
    void clearWindowChatViewStreamBindings();
    try {
      const subscribe = <T>(method: string, handler: (payload: T) => void) => {
        unlisteners.push(onTransportNotification<T>(method, handler));
      };
      subscribe<PersistedThemePreferences>("theme.changed", (payload) => {
        options.onThemeChanged(payload);
      });
      subscribe<string>("locale.changed", (payload) => {
        options.onLocaleChanged(payload);
      });
      subscribe<TerminalApprovalRequestPayload>("terminalApproval.requested", (payload) => {
        options.onTerminalApprovalRequested?.(payload);
      });
      subscribe<{ requestId?: string; approved?: boolean; reason?: string }>("terminalApproval.resolved", (payload) => {
        options.onTerminalApprovalResolved?.(payload);
      });
      subscribe<ConversationApiSettingsPayload>("conversation.apiUpdated", (payload) => {
        options.onConversationApiUpdated?.(payload);
      });
      subscribe<ChatSettingsPayload>("chat.settingsUpdated", (payload) => {
        options.onChatSettingsUpdated?.(payload);
      });
      subscribe<AppConfig>("config.updated", (payload) => {
        options.onConfigUpdated?.(payload);
      });
      // 后端 reload 后内存态已经换新。只有 chat 窗口需要整页重载：它把配置拆进大量派生
      // 状态，逐项重放的成本高于重载；设置与归档窗口不读这份配置，被重启只会清空用户
      // 正在做的事——在设置页改完再保存，页面自己跳回入口，就是这条被无差别触发的后果。
      subscribe<{ reason?: string }>("config.reloadRequested", () => {
        if (!options.reloadOnConfigReload) return;
        window.location.reload();
      });
      subscribe<{
        agentId?: string;
        ok?: boolean;
        path?: string;
        updatedAt?: string;
        error?: string;
        origin?: string;
      }>("persona.avatarGenerated", (payload) => {
        options.onAvatarGenerated?.(payload || {});
      });
      subscribe<{ reason?: string }>("persona.listUpdated", (payload) => {
        options.onPersonasUpdated?.(payload || {});
      });
      subscribe<AgentWorkSignalPayload>("agentWork.started", (payload) => {
        options.onAgentWorkStarted?.(payload);
      });
      subscribe<AgentWorkSignalPayload>("agentWork.stopped", (payload) => {
        options.onAgentWorkStopped?.(payload);
      });
      subscribe<unknown>("recordHotkey.probe", (payload) => {
          const normalizedPayload = payload as
            | { state?: unknown; seq?: unknown }
            | string
            | null
            | undefined;
          if (typeof normalizedPayload === "string") {
            const text = normalizedPayload.trim().toLowerCase();
            if (text === "pressed" || text === "released") {
              options.onRecordHotkeyProbe?.({ state: text, seq: 0 });
            }
            return;
          }
          const text = String(normalizedPayload?.state || "").trim().toLowerCase();
          if (text !== "pressed" && text !== "released") return;
          const seqRaw = Number(normalizedPayload?.seq);
          const seq = Number.isFinite(seqRaw) && seqRaw > 0 ? Math.floor(seqRaw) : 0;
          options.onRecordHotkeyProbe?.({ state: text, seq });
      });
      subscribe<{ conversationId?: string; reportId?: string; status?: string }>("toolReview.reportsUpdated", (payload) => {
        options.onToolReviewReportsUpdated?.(payload || {});
      });
    } catch (error) {
      unmount();
      throw error;
    }
  }

  function unmount() {
    while (unlisteners.length > 0) {
      const fn = unlisteners.pop();
      if (fn) fn();
    }
  }

  return {
    mount,
    unmount,
  };
}
