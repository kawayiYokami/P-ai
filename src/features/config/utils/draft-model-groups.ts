import type { ApiModelConfigItem, ApiProviderConfigItem } from "../../../types/app";

// 草稿模型组：一个模型名就是一条配置，编辑期固定结构；保存时拆回 config.models。
// 模型没有 id，思考等级是配置自己的列表字段，所以这里不再按等级拆卡。
export type DraftModelGroup = {
  /** 会话内渲染令牌：模型名会随输入变化，不能拿它做 v-for key 与展开状态。 */
  uid: string;
  /** 编辑载体（config 卡的克隆，编辑不碰 config）。 */
  primary: ApiModelConfigItem;
};

let draftGroupUidSeed = 0;

export function createDraftGroupUid(): string {
  draftGroupUidSeed += 1;
  return `draft-model-${draftGroupUidSeed}`;
}

export function isModelDeprecated(model: ApiModelConfigItem | null | undefined): boolean {
  return !!model?.deprecated;
}

/** 模型名即身份；空名不能做端点。 */
export function modelNameOf(model: ApiModelConfigItem | null | undefined): string {
  return String(model?.model || "").trim();
}

/** 排序并去重思考等级；空列表按「默认」处理。等级是不透明字符串，只 trim、不改写大小写。 */
export function normalizedReasoningEfforts(model: ApiModelConfigItem | null | undefined): string[] {
  const raw = Array.isArray(model?.reasoningEfforts) ? model?.reasoningEfforts : [];
  const unique: string[] = [];
  for (const item of raw) {
    const value = String(item || "").trim();
    if (!value || unique.includes(value)) continue;
    unique.push(value);
  }
  return unique.length > 0 ? unique : ["default"];
}

export const AUTO_CONTEXT_WINDOW_TOKENS = 256_000;

// 读取时聚合一次：config.models → 草稿组，一条模型一条组
export function buildDraftGroups(provider: ApiProviderConfigItem | null | undefined): DraftModelGroup[] {
  if (!provider) return [];
  return (provider.models || [])
    .filter((model) => !isModelDeprecated(model))
    .map((model) => ({
      uid: createDraftGroupUid(),
      primary: { ...model, reasoningEfforts: normalizedReasoningEfforts(model) },
    }));
}

// 草稿组 → 模型列表（纯读，不产生副作用）；弃用项原样保留
//
// 模型名即身份，磁盘 models 是以模型名为键的 map，所以同名必须收敛成一条：
// - 草稿里出现同名启用项：只留第一条，后面的静默吞掉（否则写盘时互相覆盖）；
// - 草稿里的模型名与 provider 里的弃用项同名：等于把它复活，弃用副本不再追加。
export function draftModelsFromGroups(
  provider: ApiProviderConfigItem | null | undefined,
  groups: DraftModelGroup[],
): ApiModelConfigItem[] {
  if (!provider) return [];
  const nextModels: ApiModelConfigItem[] = [];
  const claimedNames = new Set<string>();
  for (const group of groups) {
    const name = modelNameOf(group.primary);
    if (name) {
      if (claimedNames.has(name)) continue;
      claimedNames.add(name);
    }
    nextModels.push({
      ...group.primary,
      reasoningEfforts: normalizedReasoningEfforts(group.primary),
      deprecated: false,
    });
  }
  for (const model of provider.models || []) {
    if (!isModelDeprecated(model)) continue;
    // 同名弃用项已被草稿复活，不再追加一条弃用副本
    if (claimedNames.has(modelNameOf(model))) continue;
    nextModels.push(model);
  }
  return nextModels;
}
