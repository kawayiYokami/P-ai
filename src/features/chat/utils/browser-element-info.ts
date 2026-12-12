/**
 * 选中元素自动附加的那份元素信息 `.md`：纯格式化，不碰 DOM、不读后端。
 *
 * 字段口径来自 `pick_element` 的 `details`（后端契约，字段名定死）：
 * 后端没交付或没取到时 `details` 为 null/undefined，这时只准用标注已有的
 * `label` / `outerHtml` / `rect` 兜底（标签从开标签里解析，路径用 label），
 * 不许硬造样式、兄弟元素这些只有后端知道的信息。
 *
 * 缺项整行不输出，不写「无」——清单是给模型读的，一行「无」只会多一次无谓判断。
 */

export type BrowserElementDetails = {
  tag: string;
  id: string;
  classes: string[];
  path: string;
  styles: [string, string][];
  siblings: string[];
};

export type BrowserElementInfoInput = {
  label?: string | null;
  outerHtml?: string | null;
  rect?: { x: number; y: number; width: number; height: number } | null;
  details?: BrowserElementDetails | null;
};

function clean(value: unknown): string {
  return String(value ?? "").trim();
}

function flatLine(value: unknown): string {
  return String(value ?? "").replace(/\s+/g, " ").trim();
}

/**
 * 坐标数字只做无损收尾：整数保持整数，28.8 这类小数不四舍五入成 29，
 * 但 184.0000001 这种浮点尾巴要收掉，不然清单里全是噪声数字。
 */
function formatNumber(value: number): string | null {
  if (!Number.isFinite(value)) return null;
  if (Number.isInteger(value)) return String(value);
  return String(Math.round(value * 100) / 100);
}

/** 从开标签原文里解析标签名与 id，只在后端 `details` 缺失时兜底，正则够用，不做 DOM 解析。 */
function parseTagAndId(source: string): { tag: string; id: string } {
  const match = source.match(/<\s*([a-zA-Z][\w-]*)([^>]*)>/);
  if (!match) return { tag: "", id: "" };
  const attrs = match[2] || "";
  const idMatch = attrs.match(/\bid\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'`>]+))/i);
  return {
    tag: match[1],
    id: clean(idMatch?.[1] ?? idMatch?.[2] ?? idMatch?.[3] ?? ""),
  };
}

export function buildElementInfoMarkdown(input: BrowserElementInfoInput): string {
  const details = input?.details ?? null;
  const label = flatLine(input?.label);
  const outerHtml = String(input?.outerHtml ?? "").trim();
  // label 是开标签摘要，outerHtml 是原文；两边都试，谁有完整开标签谁兜底。
  const parsedFromLabel = parseTagAndId(label);
  const parsed = parsedFromLabel.tag ? parsedFromLabel : parseTagAndId(outerHtml);

  const detailsTag = clean(details?.tag);
  const detailsId = clean(details?.id);
  const tag = detailsTag || parsed.tag;
  // details 在场时 id 以后端为准（空串就是没有，不拿 label 里的 id 覆盖）；
  // details 缺失时才允许解析 label，标题 `input#t1` 就是这时候凑出来的。
  const titleId = details ? detailsId : parsed.id;
  const title = tag
    ? `${tag}${titleId ? `#${titleId}` : ""}`
    : label || "元素";

  const classes = Array.isArray(details?.classes)
    ? details.classes.map((item) => clean(item)).filter(Boolean)
    : [];
  // 路径后端给了就用后端的；给空或压根没有时用 label 兜底（label 本来就是开标签摘要）。
  const path = clean(details?.path) || label;
  const siblings = Array.isArray(details?.siblings)
    ? details.siblings.map((item) => clean(item)).filter(Boolean)
    : [];

  const rect = input?.rect;
  const x = formatNumber(Number(rect?.x));
  const y = formatNumber(Number(rect?.y));
  const width = formatNumber(Number(rect?.width));
  const height = formatNumber(Number(rect?.height));
  const hasRect = rect != null && x !== null && y !== null && width !== null && height !== null;

  const styles = Array.isArray(details?.styles)
    ? details.styles
      .map((entry) => [clean(entry?.[0]), clean(entry?.[1])] as [string, string])
      .filter(([key, value]) => key && value)
    : [];

  const facts: string[] = [];
  if (tag) facts.push(`- 标签：${tag}`);
  if (detailsId) facts.push(`- id：${detailsId}`);
  if (classes.length > 0) facts.push(`- class：${classes.join(", ")}`);
  if (path) facts.push(`- 路径：${path}`);
  if (hasRect) facts.push(`- 位置尺寸：x=${x} y=${y} 宽=${width} 高=${height}（页面坐标）`);
  if (siblings.length > 0) facts.push(`- 兄弟元素：${siblings.join("、")}`);

  const lines: string[] = [`# 选中元素：${title}`];
  if (facts.length > 0) lines.push("", ...facts);
  if (styles.length > 0) {
    lines.push("", "## 关键样式", "");
    for (const [key, value] of styles) lines.push(`- ${key}: ${value}`);
  }
  if (outerHtml) {
    lines.push("", "## HTML", "", "```html", outerHtml, "```");
  }
  return `${lines.join("\n")}\n`;
}
