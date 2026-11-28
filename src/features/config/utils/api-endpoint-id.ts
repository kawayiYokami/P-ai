/**
 * 端点 id：`供应商id::模型名::思考等级`。
 *
 * 模型名是模型身份，等级进引用：同一模型在配置里只有一条（带 reasoningEfforts 列表），
 * 后端按每个等级各派生一个端点，所以等级必须出现在 id 里。
 * 图像生成等没有等级概念的端点保持两段 `供应商id::模型名`。
 */
export function apiEndpointId(providerId: string, modelName: string, effort?: string | null): string {
  const base = `${String(providerId || "").trim()}::${String(modelName || "").trim()}`;
  // 思考等级是不透明字符串：只 trim，不改写大小写（后端拼引用同样只 trim）
  const normalized = String(effort ?? "").trim();
  return normalized ? `${base}::${normalized}` : base;
}

/** 端点 id 的前两段（`供应商id::模型名`）：用于「这个模型的所有等级」前缀匹配。 */
export function apiEndpointModelPrefix(providerId: string, modelName: string): string {
  return apiEndpointId(providerId, modelName);
}

/** 取端点 id 里的模型名：兼容两段（无等级）与三段。 */
export function apiEndpointModelName(endpointId: string): string {
  const parts = String(endpointId || "").split("::");
  return String(parts[1] || "").trim();
}

/** 端点 id 里的供应商段：`供应商id::模型名::等级` 的第一段。 */
export function apiEndpointProviderId(endpointId: string): string {
  const parts = String(endpointId || "").split("::");
  return String(parts[0] || "").trim();
}

/**
 * 端点引用的供应商与模型是否还在配置里（**不看思考等级**）。
 *
 * 等级对不上不算模型不可用：后端会把等级自动降到该模型支持的最低档并把会话的值写回。
 * 前端拿「等级不在列表里」当不可用去拦，等于把一次自动降级变成一次用户可见的失败。
 * 只有供应商或模型整个不存在（含被弃用）才算不可用。
 */
export function endpointModelStillConfigured(
  config: { apiProviders?: Array<{ id?: string; deprecated?: boolean; models?: Array<{ model?: string; deprecated?: boolean }> }> } | null | undefined,
  endpointId: string,
): boolean {
  const providerId = apiEndpointProviderId(endpointId);
  const modelName = apiEndpointModelName(endpointId);
  if (!providerId || !modelName) return false;
  const provider = (config?.apiProviders || []).find(
    (item) => String(item?.id || "").trim() === providerId && !item?.deprecated,
  );
  if (!provider) return false;
  return (provider.models || []).some(
    (model) => String(model?.model || "").trim() === modelName && !model?.deprecated,
  );
}

