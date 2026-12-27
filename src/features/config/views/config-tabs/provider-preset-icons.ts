/**
 * 供应商预设图标：静态资源直接取自 Magpie 的 internal/gui/assets/icons。
 *
 * 渲染口径与 Magpie 一致：`-color` 结尾与 png 当作彩色图直接显示；
 * 其余 SVG 是单色图，用 CSS mask 染成 currentColor，跟随主题明暗。
 */
const iconModules = import.meta.glob("../../../../assets/provider-presets/*", {
  eager: true,
  import: "default",
  query: "?url",
}) as Record<string, string>;

const iconUrlByKey: Record<string, string> = {};
const pngKeys = new Set<string>();

for (const [path, url] of Object.entries(iconModules)) {
  const fileName = path.split("/").pop() || "";
  const key = fileName.replace(/\.(svg|png)$/i, "");
  if (!key) continue;
  iconUrlByKey[key] = url;
  if (/\.png$/i.test(fileName)) pngKeys.add(key);
}

export type ProviderPresetIconInfo = {
  url: string;
  /** true 表示单色 SVG，需要按 currentColor 做 mask */
  mask: boolean;
};

export function providerPresetIconInfo(icon: string): ProviderPresetIconInfo | null {
  const key = String(icon || "").trim();
  const url = iconUrlByKey[key];
  if (!url) return null;
  return {
    url,
    mask: !key.endsWith("-color") && !pngKeys.has(key),
  };
}

export function providerPresetMaskStyle(icon: string): Record<string, string> {
  const info = providerPresetIconInfo(icon);
  if (!info) return {};
  const mask = `url("${info.url}") center / contain no-repeat`;
  return {
    backgroundColor: "currentColor",
    WebkitMask: mask,
    mask,
  };
}
