import { i18n } from "../../../i18n";
import { invokeTauri } from "../../../services/tauri-api";
import type { AppConfig } from "../../../types/app";
import { resolveModelRoleApiConfigId } from "../../config/utils/model-role-options";
import { endpointModelStillConfigured } from "../../config/utils/api-endpoint-id";
import type { Ref } from "vue";

const t = i18n.global.t;

type ConversationPreferredModelBindings = {
  config?: AppConfig;
  currentChatConversationId: Ref<string>;
  currentChatPreferredApiConfigId: Ref<string>;
  setStatus: (value: string) => void;
  setStatusError: (key: string, error: unknown) => void;
  isTextRequestFormat?: (format: string) => boolean;
  isModelAvailable?: (apiConfigId: string) => boolean;
  afterPersist?: (result: { conversationId: string; preferredApiConfigId?: string | null }) => Promise<void> | void;
};

export function useConversationPreferredModel(bindings: ConversationPreferredModelBindings) {
  const preferredModelPersistPending = new Map<string, Promise<boolean>>();

  function updateConversationPreferredApiConfigId(value: string) {
    void updateConversationPreferredApiConfig(value);
  }

  async function waitPendingConversationPreferredModelPersist(conversationId?: string | null): Promise<boolean> {
    const cid = String(conversationId || bindings.currentChatConversationId.value || "").trim();
    if (!cid) return true;
    const pending = preferredModelPersistPending.get(cid);
    return pending ? await pending : true;
  }

  function currentConversationPreferredModelId(conversationId: string): string {
    const cid = String(conversationId || "").trim();
    if (!cid || cid !== String(bindings.currentChatConversationId.value || "").trim()) return "";
    return String(bindings.currentChatPreferredApiConfigId.value || "").trim();
  }

  async function updateConversationPreferredApiConfig(
    value: string,
    options?: { silent?: boolean },
  ) {
    const nextId = String(value || "").trim();
    const resolvedId = bindings.config
      ? resolveModelRoleApiConfigId(nextId, bindings.config)
      : nextId;
    const endpointAvailable = !!bindings.config?.apiConfigs.some((item: any) =>
      item.id === resolvedId
      && item.enableText
      && (!bindings.isTextRequestFormat || bindings.isTextRequestFormat(item.requestFormat)),
    );
    // 等级对不上不算模型不可用：供应商与模型都还在，只是引用的等级没了，
    // 后端会自动降到该模型支持的最低档并把会话的值写回。这里只管「供应商/模型整个不存在」。
    const modelAvailable = !nextId
      || bindings.isModelAvailable?.(resolvedId)
      || endpointAvailable
      || endpointModelStillConfigured(bindings.config, resolvedId);
    if (!modelAvailable) {
      bindings.setStatus(t("chat.localTools.modelNotAvailable"));
      return;
    }
    const conversationId = String(bindings.currentChatConversationId.value || "").trim();
    if (!conversationId) {
      bindings.setStatus(t("chat.localTools.noSwitchableSession"));
      return;
    }
    const previousId = String(bindings.currentChatPreferredApiConfigId.value || "").trim();
    if (previousId === nextId) return;
    bindings.currentChatPreferredApiConfigId.value = nextId;
    let persist!: Promise<boolean>;
    persist = (async () => {
      try {
        const result = await invokeTauri<{ conversationId: string; preferredApiConfigId?: string | null }>("conversation.preferredModel.set", {
          input: {
            conversationId,
            preferredApiConfigId: nextId || null,
          },
        });
        await bindings.afterPersist?.(result);
      } catch (error) {
        console.error("[会话首选模型] 保存失败，准备回滚", {
          conversationId,
          preferredApiConfigId: nextId || null,
          previousPreferredApiConfigId: previousId || null,
          error,
        });
        const isLatestPersist = preferredModelPersistPending.get(conversationId) === persist;
        const currentPreferredId = currentConversationPreferredModelId(conversationId);
        if (isLatestPersist && currentPreferredId === nextId) {
          bindings.currentChatPreferredApiConfigId.value = previousId;
        }
        bindings.setStatusError("status.saveConfigFailed", error);
        return false;
      } finally {
        if (preferredModelPersistPending.get(conversationId) === persist) {
          preferredModelPersistPending.delete(conversationId);
        }
      }
      if (!options?.silent) {
        bindings.setStatus(t("chat.localTools.modelSwitched"));
      }
      return true;
    })();
    preferredModelPersistPending.set(conversationId, persist);
    return await persist;
  }

  return {
    updateConversationPreferredApiConfigId,
    updateConversationPreferredApiConfig,
    waitPendingConversationPreferredModelPersist,
  };
}
