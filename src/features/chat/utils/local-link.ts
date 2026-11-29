function safeDecodeUriComponent(value: string): string {
  try {
    return decodeURIComponent(value);
  } catch {
    return value;
  }
}

export function normalizeLocalLinkHref(href: string): string {
  const trimmed = String(href || "").trim();
  if (!trimmed) return "";

  if (/^file:/i.test(trimmed)) {
    try {
      const url = new URL(trimmed);
      const decodedPath = safeDecodeUriComponent(url.pathname || "");
      if (url.host && url.host !== "localhost") {
        return `\\\\${url.host}${decodedPath.replace(/\//g, "\\")}`;
      }
      const windowsPath = decodedPath.replace(/^\/([A-Za-z]:)/, "$1");
      return windowsPath.replace(/\\/g, "/");
    } catch {
      return safeDecodeUriComponent(trimmed);
    }
  }

  const decoded = safeDecodeUriComponent(trimmed).replace(/%5C/gi, "\\");
  // /E:/path → E:/path (Windows 路径带前导斜杠)
  const windowsNormalized = decoded.replace(/^\/([A-Za-z]:)/, "$1");
  if (/^[A-Za-z]:[\\/]/.test(windowsNormalized)) {
    return `${windowsNormalized.slice(0, 2)}${windowsNormalized.slice(2).replace(/\\/g, "/")}`;
  }
  return decoded;
}

export function isAbsoluteLocalPath(href: string): boolean {
  const normalized = normalizeLocalLinkHref(href);
  return /^[A-Za-z]:[\\/]/.test(normalized) || normalized.startsWith("\\\\") || normalized.startsWith("/");
}

export const ASSISTANT_SPACE_PATH_PREFIX = "{Assistant Space}";

export function isAssistantSpacePath(value: string): boolean {
  const normalized = String(value || "").trim().replace(/\\/g, "/");
  return normalized === ASSISTANT_SPACE_PATH_PREFIX
    || normalized.startsWith(`${ASSISTANT_SPACE_PATH_PREFIX}/`);
}

export function normalizeAssistantSpacePath(value: string): string {
  const normalized = String(value || "").trim().replace(/\\/g, "/");
  if (!isAssistantSpacePath(normalized)) return normalized;
  const suffix = normalized.slice(ASSISTANT_SPACE_PATH_PREFIX.length).replace(/^\/+/, "");
  return suffix ? `${ASSISTANT_SPACE_PATH_PREFIX}/${suffix}` : ASSISTANT_SPACE_PATH_PREFIX;
}

/**
 * 行内代码里可以当文件链接打开的内容判定，口径照 Codex 的 File References 规则
 * （见 `.pai/reference-projects/openai-codex/codex-rs/models-manager/prompt.md`）：
 * 接受绝对路径、工作区相对路径、`a/` `b/` diff 前缀、裸文件名或后缀；
 * 行号列号支持 `:line[:column]` 与 `#Lline[Ccolumn]`；
 * 不接受 `file://` / `vscode://` 这类 URI，也不接受行区间。
 *
 * 模型按这套口径写，所以判定也照这套走，不额外收紧或放宽。
 */
export function looksLikeInlineCodeFileHref(raw: string): boolean {
  const text = String(raw || "").trim();
  if (!text || text.length > 400) return false;
  // 助手空间前缀本身带空格（`{Assistant Space}/...`），先放它过去
  if (isAssistantSpacePath(text)) return true;
  // 带空白的是命令行或整句话，不是单个路径引用
  if (/\s/.test(text)) return false;
  if (/^[A-Za-z][A-Za-z0-9+.-]*:\/\//.test(text) || /^file:/i.test(text)) return false;
  // 行区间不认（Codex 规则明确不提供范围）
  if (/:\d+-\d+$/.test(text) || /#L\d+(?:-L?\d+)$/.test(text)) return false;
  // 去掉行号后缀再判断，`a.ts:12`、`a.ts#L12C3` 与 `a.ts` 同等对待
  const reference = parseLocalFileReference(text);
  const path = String(reference?.path || text).trim();
  if (!path) return false;
  if (isAssistantSpacePath(path)) return true;
  if (isAbsoluteLocalPath(path)) return true;
  if (/^\.{1,2}\//.test(path)) return true;
  // 含分隔符的相对路径，`a/` `b/` diff 前缀也落在这里：
  // 末段必须带小写后缀，否则 `base-100/50` 这种色值 token 也会被当成路径
  if (/[/\\]/.test(path)) {
    if (/[=<>"'`|?{}]/.test(path)) return false;
    const lastSegment = path.split(/[/\\]/).filter(Boolean).pop() || "";
    return hasLowercaseFileExtension(lastSegment);
  }
  // 裸文件名 / 后缀：`main.rs`、`app.ts`
  return /^[^/\\.]+\.[a-z0-9]{1,10}$/.test(path);
}

/**
 * 末段是否带小写后缀。
 *
 * 后缀一律小写：`.MD`、`.Json` 这种不是文件名，而是句中点的延伸、版本号或缩写。
 * 把它当文件，就会去调系统 opener，再以「找不到指定的文件」收场。
 */
function hasLowercaseFileExtension(segment: string): boolean {
  const dotIndex = segment.lastIndexOf(".");
  if (dotIndex <= 0 || dotIndex === segment.length - 1) return false;
  const extension = segment.slice(dotIndex + 1);
  return extension === extension.toLowerCase();
}

export type LocalFileReference = {
  path: string;
  line?: number;
  column?: number;
};

export function parseLocalFileReference(href: string): LocalFileReference | null {
  const normalized = normalizeLocalLinkHref(href);
  if (!normalized) return null;
  // 两种行号写法：`a.ts:12:5` 与 `a.ts#L12C5`
  const hashMatch = normalized.match(/^(.*?)#L(\d+)(?:C(\d+))?$/);
  const colonMatch = hashMatch ? null : normalized.match(/^(.*?):(\d+)(?::(\d+))?$/);
  const match = hashMatch || colonMatch;
  const path = String(match ? match[1] : normalized).trim();
  if (!path) return null;
  const lineRaw = hashMatch ? hashMatch[2] : colonMatch?.[2];
  const columnRaw = hashMatch ? hashMatch[3] : colonMatch?.[3];
  return {
    path,
    line: lineRaw ? Math.max(1, Number.parseInt(lineRaw, 10)) : undefined,
    column: columnRaw ? Math.max(1, Number.parseInt(columnRaw, 10)) : undefined,
  };
}
