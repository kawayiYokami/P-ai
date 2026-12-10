import { reactive } from "vue";
import type { ExternalAgentBackend, ExternalAgentModelDiscovery } from "../../../../types/app";

/** 一个外部智能体的模型发现状态（缓存条目） */
export type ExternalAgentModelEntry = {
  discovery: ExternalAgentModelDiscovery | null;
  loading: boolean;
  error: string;
};

/** 渲染期读到缺失 key 时用的空条目：只读，不往缓存里写 */
const EMPTY_ENTRY: ExternalAgentModelEntry = Object.freeze({
  discovery: null,
  loading: false,
  error: "",
});

/**
 * 模型发现与用户选择的模块级缓存，key = backend:program:version（version 为空时用 path）。
 *
 * 为什么放在模块而不是组件里：外部面板会随分类切换整块卸载，卡片更是每次重扫都重建；
 * 发现一次最多要 20 秒（后端超时），状态跟着组件走就等于每次切回来重扫一遍。
 *
 * 为什么 key 里带版本：模型清单本来就跟着外部智能体版本走。升级外部智能体后重扫会拿到新版本号，
 * 旧 key 自然失配、自动重取；否则「不支持选择模型」这类结论会一直卡到重启应用。
 */
const entries = reactive(new Map<string, ExternalAgentModelEntry>());
// 已保存的选择：面板重挂后要能恢复，否则界面显示「外部智能体默认」而库里存着别的值
const models = reactive(new Map<string, string | null>());
const thinkings = reactive(new Map<string, string | null>());

/** 渲染期只读：缺 key 返回空条目，不写缓存。 */
export function peekModelEntry(key: string): ExternalAgentModelEntry {
  return entries.get(key) ?? EMPTY_ENTRY;
}

export function peekModelSelection(key: string): string | null | undefined {
  return models.get(key);
}

export function peekThinkingSelection(key: string): string | null | undefined {
  return thinkings.get(key);
}

export function setModelSelection(key: string, value: string | null): void {
  models.set(key, value);
}

export function setThinkingSelection(key: string, value: string | null): void {
  thinkings.set(key, value);
}

function modelEntry(key: string): ExternalAgentModelEntry {
  const existing = entries.get(key);
  if (existing) return existing;
  const created = reactive<ExternalAgentModelEntry>({ discovery: null, loading: false, error: "" });
  entries.set(key, created);
  return created;
}

/**
 * 拉一次发现结果。已加载过就复用；`force` 用于「重试 / 重新检查」。
 * 同一 key 在途时直接返回，避免连点打多个进程。
 */
export async function loadModelEntry(
  key: string,
  input: { backend: ExternalAgentBackend; program: string },
  loader: (input: { backend: ExternalAgentBackend; program: string }) => Promise<ExternalAgentModelDiscovery>,
  options: { force?: boolean } = {},
): Promise<void> {
  const entry = modelEntry(key);
  if (entry.loading) return;
  if (!options.force && (entry.discovery || entry.error)) return;
  entry.loading = true;
  entry.error = "";
  try {
    entry.discovery = await loader(input);
  } catch (error) {
    // 发现命令 reject 是常态，不能伪装成「不支持选择模型」
    entry.error = error instanceof Error ? error.message : String(error);
  } finally {
    entry.loading = false;
  }
}

/** 测试用：清空缓存，避免用例之间互相污染。 */
export function resetExternalAgentModelCache(): void {
  entries.clear();
  models.clear();
  thinkings.clear();
}
