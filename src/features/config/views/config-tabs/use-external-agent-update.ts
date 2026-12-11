import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { updateExternalAgentCli } from "../../../../services/tauri-api";

/**
 * 外部 CLI 的「一键更新」状态机：只管一次升级的进行中/结果文案，
 * 探测与刷新由面板那一层（`loadModelEntry`）负责，不在这里重跑模型发现。
 *
 * 失败是结构化错误（`{ kind, ... }`），文案在展示层映射，不解析后端文本。
 */
export function useExternalAgentUpdate() {
  const { t } = useI18n();
  const updating = ref(false);
  const errorText = ref("");
  const noticeText = ref("");

  /** 升级失败时附给用户的手动兜底：后端给的命令可直接复制到终端。 */
  function manualHint(command: string, admin: boolean): string {
    const trimmed = String(command || "").trim();
    if (!trimmed) return "";
    return admin
      ? t("config.persona.external.updateManualHint", { command: trimmed })
      : t("config.persona.external.updateManualHintNoAdmin", { command: trimmed });
  }

  function describeError(error: unknown, command: string, admin: boolean): string {
    const payload = error && typeof error === "object" ? (error as Record<string, unknown>) : {};
    const kind = String(payload.kind || "").trim();
    let text: string;
    if (kind === "cliUpdateUnsupported") {
      const reason = String(payload.reason || "").trim();
      text = reason
        ? t("config.persona.external.updateUnsupportedReason", { reason })
        : t("config.persona.external.updateFailedUnsupported");
    } else if (kind === "cliUpdateBusy") {
      text = t("config.persona.external.updateFailedBusy");
    } else if (kind === "cliUpdateFailed") {
      text = t("config.persona.external.updateFailedCommand");
    } else if (kind) {
      text = kind;
    } else if (error instanceof Error) {
      text = error.message;
    } else {
      text = String(error || "");
    }
    const hint = manualHint(command, admin);
    return hint ? `${text}${t("config.persona.external.updateHintSeparator")}${hint}` : text;
  }

  /**
   * 升级一个程序。成功后由调用方重跑一次发现（版本变了按钮自然消失）。
   * `updateCommand` / `admin` 来自这一行已探测到的信息，只用于失败兜底提示。
   */
  async function update(
    program: string,
    context: { updateCommand: string; admin: boolean },
  ): Promise<{ upgraded: boolean; message: string } | null> {
    const target = String(program || "").trim();
    if (!target || updating.value) return null;
    updating.value = true;
    errorText.value = "";
    noticeText.value = "";
    try {
      const outcome = await updateExternalAgentCli({ program: target });
      const message = String(outcome?.message || "").trim();
      if (outcome?.upgraded) {
        noticeText.value = message || t("config.persona.external.updateSucceeded");
      } else {
        // `upgraded: false` 不是错误：可能是已是最新，也可能是目标版本未知。
        noticeText.value = message || t("config.persona.external.updateNoChange");
      }
      return { upgraded: !!outcome?.upgraded, message };
    } catch (error) {
      errorText.value = describeError(error, context.updateCommand, context.admin);
      return null;
    } finally {
      updating.value = false;
    }
  }

  return { updating, errorText, noticeText, update };
}
