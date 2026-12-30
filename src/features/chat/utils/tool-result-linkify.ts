/**
 * 工具卡里的本地路径识别：参数值与结果正文里出现的绝对路径都要能点开。
 *
 * 口径与消息正文的行内代码链接一致（见 `local-link.ts`）：只认 Windows 盘符绝对路径
 * 与 `{Assistant Space}/...`，不认相对路径与 URL——工具回执里的相对片段太像普通英文了。
 */
import { isAbsoluteLocalPath, isAssistantSpacePath } from "./local-link";

export type LocalPathSegment =
  | { type: "text"; text: string }
  | { type: "path"; text: string; path: string };

/** 句尾标点：路径本身不会以这些收尾，留着会把它们一起算进文件名。 */
const TRAILING_PUNCTUATION = /[.,;:!?、。，；：）)\]}>】」』"'`]/;

/**
 * 候选路径。盘符前不能紧跟字母数字：否则 `https://` 里的 `s:/` 会被当成盘符路径。
 * 值里的 JSON 转义反斜杠（`\\`）同样落在这个字符集内，交给 normalize 统一处理。
 */
const PATH_CANDIDATE_RE =
  /\{Assistant Space\}\/[^\s"'`<>|，。；：、！？（）【】「」『』《》]+|(?<![A-Za-z0-9])[A-Za-z]:[\\/][^\s"'`<>|，。；：、！？（）【】「」『』《》]+/g;

function trimTrailingPunctuation(token: string): string {
  let value = token;
  while (value.length > 1 && TRAILING_PUNCTUATION.test(value.slice(-1))) {
    value = value.slice(0, -1);
  }
  return value;
}

/** 转义反斜杠与普通反斜杠都归一到正斜杠，和消息里链接的打开口径一致。 */
function normalizeOpenPath(token: string): string {
  return token.replace(/\\\\/g, "/").replace(/\\/g, "/");
}

function isOpenableLocalPath(token: string): boolean {
  const normalized = normalizeOpenPath(token).trim();
  if (!normalized || normalized.includes("://")) return false;
  return isAbsoluteLocalPath(normalized) || isAssistantSpacePath(normalized);
}

function toPathSegment(token: string): LocalPathSegment {
  const display = trimTrailingPunctuation(token);
  return { type: "path", text: display, path: normalizeOpenPath(display) };
}

/**
 * 文本里所有本地路径切成片段。`whole` 模式只认「整段就是一条路径」的值——
 * 参数区用它，免得代码片段里的字符串被拆成链接。
 */
export function splitLocalPathSegments(text: string, options?: { whole?: boolean }): LocalPathSegment[] {
  const source = String(text ?? "");
  if (!source) return [];
  if (options?.whole) {
    const trimmed = source.trim();
    if (!trimmed) return [{ type: "text", text: source }];
    PATH_CANDIDATE_RE.lastIndex = 0;
    const match = PATH_CANDIDATE_RE.exec(trimmed);
    PATH_CANDIDATE_RE.lastIndex = 0;
    const candidate = match ? trimTrailingPunctuation(match[0]) : "";
    const matchedWhole = !!match && match.index === 0 && candidate.length === trimmed.length;
    if (matchedWhole && isOpenableLocalPath(candidate)) {
      const lead = source.slice(0, source.indexOf(trimmed));
      const tail = source.slice(lead.length + trimmed.length);
      const segments: LocalPathSegment[] = [{ type: "path", text: candidate, path: normalizeOpenPath(candidate) }];
      if (lead) segments.unshift({ type: "text", text: lead });
      if (tail) segments.push({ type: "text", text: tail });
      return segments;
    }
    return [{ type: "text", text: source }];
  }

  const segments: LocalPathSegment[] = [];
  let cursor = 0;
  PATH_CANDIDATE_RE.lastIndex = 0;
  let match: RegExpExecArray | null;
  while ((match = PATH_CANDIDATE_RE.exec(source)) !== null) {
    const raw = match[0];
    if (!raw) {
      PATH_CANDIDATE_RE.lastIndex += 1;
      continue;
    }
    const segment = toPathSegment(raw);
    if (!isOpenableLocalPath(segment.text)) continue;
    if (segment.text.length < raw.length) {
      // 句尾标点不算路径：把它留给后面的文本，`PATH_CANDIDATE_RE` 下一次从原文继续扫
      PATH_CANDIDATE_RE.lastIndex = match.index + segment.text.length;
    }
    if (match.index > cursor) {
      segments.push({ type: "text", text: source.slice(cursor, match.index) });
    }
    segments.push(segment);
    cursor = match.index + segment.text.length;
  }
  PATH_CANDIDATE_RE.lastIndex = 0;
  if (cursor < source.length) {
    segments.push({ type: "text", text: source.slice(cursor) });
  }
  return segments.length > 0 ? segments : [{ type: "text", text: source }];
}

/** 工具参数值里「整条就是一个本地路径」的快速判定，用于决定渲染成链接还是纯文本。 */
export function isWholeLocalPathValue(value: string): boolean {
  const segments = splitLocalPathSegments(value, { whole: true });
  return segments.some((segment) => segment.type === "path");
}
