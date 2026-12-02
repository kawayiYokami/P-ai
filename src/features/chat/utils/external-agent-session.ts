/**
 * 外部 CLI 执行的会话判定。
 *
 * 外部智能体和内置智能体在会话上是同一种东西，差别只在「执行那一步」交给谁：
 * 带 `external` 标记的智能体，模型与思考档位由 CLI 决定，PAI 内部的模型选择器对它无效。
 * 这个判定决定输入区渲染哪种控件，所以只认智能体 id，不认会话标题、不看消息内容。
 */

/** 收口空白与大小写：id 由后端生成，但配置可能被手改过，比较时不要被空白坑掉。 */
function normalizeAgentId(value: string | null | undefined): string {
  return String(value || "").trim();
}

/**
 * 当前会话是否由外部 CLI 执行。
 *
 * - `agentId` 缺失（新会话尚未定型）时返回 false：此时还没有执行者，按内置渲染。
 * - `externalAgentIds` 缺失或为空时返回 false：拿不到外部名单就不能假设会话是外部的。
 */
export function isExternalAgentSession(input: {
  agentId?: string | null;
  externalAgentIds?: string[] | null;
}): boolean {
  const agentId = normalizeAgentId(input.agentId);
  if (!agentId) return false;
  const externalIds = input.externalAgentIds || [];
  return externalIds.some((id) => normalizeAgentId(id) === agentId);
}
