import { ref, type Ref } from "vue";
import { alertDialog } from "../../shared/services/confirm-dialog";
import { invokeTauri } from "../../../services/tauri-api";

/**
 * 外部智能体会话的「清空上下文」入口。
 *
 * 只摘远端续接：后端删掉会话上的续接 id，下一轮自然 `session/new`；
 * 本地消息一条不删，也不插入摘要消息。圆环归零由后端随后广播的 0% 占用事件完成。
 */
export function useExternalContextClear(options: {
  t: (key: string, params?: Record<string, unknown>) => string;
  currentConversationId: Readonly<Ref<string>>;
}) {
  const clearing = ref(false);

  async function clearExternalContext(): Promise<boolean> {
    const conversationId = String(options.currentConversationId.value || "").trim();
    if (!conversationId || clearing.value) return false;
    clearing.value = true;
    try {
      await invokeTauri<void>("clear_external_agent_context", { conversationId });
      return true;
    } catch (error) {
      await alertDialog({
        title: options.t("chat.contextClearFailed"),
        message: String((error as { message?: string })?.message ?? error ?? ""),
      });
      return false;
    } finally {
      clearing.value = false;
    }
  }

  return { clearing, clearExternalContext };
}
