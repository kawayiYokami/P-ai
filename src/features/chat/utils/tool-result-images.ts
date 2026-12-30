/**
 * 工具结果里的内联图片：read_media / 图片生成 / 截图类回执会把图片以 base64 回执正文里，
 * 界面上不该把这几百 KB 字符摊成文本，直接画成图、能点开放大。
 *
 * 只认两种形态，其余照旧当文本：
 * - JSON 里的 `imageBase64` / `image_base64`（配 `imageMime` 等同族字段）
 * - JSON 里 `{ type: "image", data, mimeType }`（MCP / 多模态 parts 形状）
 * - 正文里直接出现的 `data:image/...;base64,...`
 */

export type ToolResultImage = {
  mime: string;
  dataUrl: string;
};

export type ExtractedToolResult = {
  /** 去掉 base64 后的可读文本；只有图时为空串 */
  text: string;
  images: ToolResultImage[];
};

/** 一张结果里最多认这么多张：再多就是回执异常，没必要把整页撑爆。 */
const MAX_TOOL_RESULT_IMAGES = 8;

function isRecord(value: unknown): value is Record<string, unknown> {
  return !!value && typeof value === "object" && !Array.isArray(value);
}

function firstString(record: Record<string, unknown>, keys: string[]): string {
  for (const key of keys) {
    const value = record[key];
    if (typeof value === "string" && value.trim()) return value.trim();
  }
  return "";
}

function buildDataUrl(mime: string, base64: string): string {
  const normalizedMime = mime.trim().toLowerCase().startsWith("image/") ? mime.trim().toLowerCase() : "image/png";
  return `data:${normalizedMime};base64,${base64.trim()}`;
}

/** 把 JSON 树里内联的图片捞出来，返回去掉 base64 字段的副本。 */
function collectImagesFromJson(value: unknown, images: ToolResultImage[]): unknown {
  if (Array.isArray(value)) {
    return value.map((item) => collectImagesFromJson(item, images));
  }
  if (!isRecord(value)) return value;
  const base64 = firstString(value, ["imageBase64", "image_base64"]);
  if (base64 && images.length < MAX_TOOL_RESULT_IMAGES) {
    const mime = firstString(value, ["imageMime", "image_mime", "mimeType", "mime"]) || "image/png";
    images.push({ mime, dataUrl: buildDataUrl(mime, base64) });
    const rest: Record<string, unknown> = {};
    for (const [key, child] of Object.entries(value)) {
      if (key === "imageBase64" || key === "image_base64") continue;
      rest[key] = collectImagesFromJson(child, images);
    }
    return rest;
  }
  if (String(value.type || "").trim().toLowerCase() === "image") {
    const data = firstString(value, ["data"]);
    if (data && images.length < MAX_TOOL_RESULT_IMAGES) {
      const mime = firstString(value, ["mimeType", "mime_type", "mime"]) || "image/png";
      images.push({ mime, dataUrl: buildDataUrl(mime, data) });
      const rest: Record<string, unknown> = {};
      for (const [key, child] of Object.entries(value)) {
        if (key === "data") continue;
        rest[key] = collectImagesFromJson(child, images);
      }
      return rest;
    }
  }
  const cloned: Record<string, unknown> = {};
  for (const [key, child] of Object.entries(value)) {
    cloned[key] = collectImagesFromJson(child, images);
  }
  return cloned;
}

const INLINE_DATA_URL_RE = /data:(image\/[A-Za-z0-9.+-]+);base64,([A-Za-z0-9+/=]+)/g;

function extractInlineDataUrls(source: string, images: ToolResultImage[]): string {
  INLINE_DATA_URL_RE.lastIndex = 0;
  const replaced = source.replace(INLINE_DATA_URL_RE, (whole, mime: string, base64: string) => {
    if (images.length >= MAX_TOOL_RESULT_IMAGES) return whole;
    images.push({ mime, dataUrl: buildDataUrl(mime, base64) });
    return "";
  });
  INLINE_DATA_URL_RE.lastIndex = 0;
  return replaced;
}

export function extractToolResultImages(text: string): ExtractedToolResult {
  const source = String(text ?? "");
  if (!source.trim()) return { text: source, images: [] };

  const images: ToolResultImage[] = [];
  let display = source;

  const trimmed = source.trim();
  if (trimmed.startsWith("{") || trimmed.startsWith("[")) {
    try {
      const parsed: unknown = JSON.parse(trimmed);
      const collected: ToolResultImage[] = [];
      const cleaned = collectImagesFromJson(parsed, collected);
      if (collected.length > 0) {
        images.push(...collected);
        display = JSON.stringify(cleaned, null, 2);
      }
    } catch {
      // 不是完整 JSON：按正文处理
    }
  }

  if (display.includes("data:image/")) {
    display = extractInlineDataUrls(display, images);
  }

  const displayText = images.length > 0 ? display.trim() : source;
  return { text: displayText, images };
}
