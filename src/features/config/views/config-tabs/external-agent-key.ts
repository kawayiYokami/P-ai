import type { ExternalAgentScanItem } from "../../../../types/app";

/**
 * 扫描结果列表的 key。
 *
 * backend 不是稳定唯一值：它是适配器名，同一份适配器理论上可以挂多个产品，
 * 只用 backend 迟早撞；只用 program 又依赖「同名程序不会出现两次」这个后端没保证的前提。
 * 取两者组合。
 */
export function externalAgentKey(item: Pick<ExternalAgentScanItem, "backend" | "program">): string {
  return `${item.backend}:${item.program}`;
}

/**
 * 模型发现与选择的缓存 key：带版本号，让「升级 CLI 后重扫」自动失效。
 * 版本拿不到（探测失败）时退回 path——同一个程序路径换版本也会变。
 */
export function externalAgentCacheKey(
  item: Pick<ExternalAgentScanItem, "backend" | "program" | "version" | "path">,
): string {
  const version = String(item.version || "").trim();
  return `${item.backend}:${item.program}:${version || item.path}`;
}
