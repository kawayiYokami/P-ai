/**
 * 人格「缺省模型」的存储映射。
 *
 * 跟随会话 = `["role:session"]`，快速 = `["role:quick"]`，自定义 = `[具体 endpoint]`。
 * 专家模型已改为隐形兜底，不再作为可选项；存量 `role:expert` 与后端语义一致地按「跟随会话」解释，
 * 下次保存即固化。
 *
 * 人格能力页与子智能体页共用这一份：两处各写一遍哨兵值，改一处漏一处时界面会读出错误的选中项。
 */
export const DELEGATE_MODEL_ROLE_SESSION = "role:session";
export const DELEGATE_MODEL_ROLE_EXPERT = "role:expert";
export const DELEGATE_MODEL_ROLE_QUICK = "role:quick";

export type DelegateModelOption = "follow_session" | "quick" | "custom";

/** 取人格当前生效的那一条模型 id（`role:*` 哨兵也已包含在内）。 */
export function delegateModelRawIdOf(apiConfigIds: string[] | undefined | null): string {
  const ids = Array.isArray(apiConfigIds) ? apiConfigIds : [];
  return String(ids[0] || "").trim();
}

/** 存储值 → 三选一的选中项。未配置时默认跟随会话。 */
export function delegateModelOptionFromStorage(apiConfigIds: string[] | undefined | null): DelegateModelOption {
  const rawId = delegateModelRawIdOf(apiConfigIds);
  if (!rawId) return "follow_session";
  if (rawId === DELEGATE_MODEL_ROLE_SESSION) return "follow_session";
  if (rawId === DELEGATE_MODEL_ROLE_EXPERT) return "follow_session";
  if (rawId === DELEGATE_MODEL_ROLE_QUICK) return "quick";
  return "custom";
}

/** 自定义档当前选中的模型 id；非自定义档返回空串。 */
export function delegateModelCustomIdOf(apiConfigIds: string[] | undefined | null): string {
  const rawId = delegateModelRawIdOf(apiConfigIds);
  if (!rawId || rawId.startsWith("role:")) return "";
  return rawId;
}
