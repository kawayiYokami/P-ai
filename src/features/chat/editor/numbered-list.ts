/**
 * 序号列表自动补充（纯文本层，不依赖 DOM）。
 *
 * 只理解行首的阿拉伯数字序号前缀：`1. `、`1) `、`1、`、`1）`、`（1）`。
 * 输入区自始至终是一个字符串；本模块只计算「新文本 + 新光标」，不写 DOM、
 * 不感知 IME、不碰粘贴路径——调用方负责在合适的时机调用。
 */

export interface NumberedListPrefix {
  /** 缩进（行首空格/制表符），续号时原样沿用。 */
  indent: string;
  /** 序号数值。 */
  number: number;
  /** 序号数字部分的位数（重排/续号后位数可能变化，用于定位行内偏移）。 */
  digits: string;
  /** 序号两侧的标点形态，决定续号与重排时拼回什么。 */
  opener: "" | "（";
  /** 序号后的标点：`.` / `)` / `、` / `）`。 */
  punctuation: "." | ")" | "、" | "）";
  /** 前缀后是否带一个半角空格（`1. ` 有、`1、` 没有）。 */
  trailingSpace: boolean;
  /** 整段前缀的长度（含缩进），重排时新旧长度差决定行内偏移如何平移。 */
  length: number;
}

export interface NumberedListEditResult {
  /** 是否消费掉这次按键（调用方应 preventDefault 并写入新文本）。 */
  handled: boolean;
  /** 新文本；handled 为 false 时与输入相同。 */
  text: string;
  /** 新光标位置（选区起点）；handled 为 false 时与输入相同。 */
  cursor: number;
  /** 新选区终点；无选区编辑场景与 cursor 相同。 */
  selectionEnd: number;
}

export interface NumberedListKeydownInput {
  text: string;
  selectionStart: number;
  selectionEnd: number;
  key: "Enter" | "Backspace";
  /** 是否允许触发补充逻辑（IME 组字期间由调用方传 false）。 */
  allowed: boolean;
}

const PREFIX_PATTERN = /^([ \t]*)(?:(\d+)([.、)])|(\d+)([）)])|（(\d+)）)( ?)/;

/** 解析单行前缀；不是序号行返回 null。行尾不保留换行符。 */
export function parseNumberedListPrefix(line: string): NumberedListPrefix | null {
  const match = PREFIX_PATTERN.exec(line);
  if (!match) return null;
  const indent = match[1] ?? "";
  // 三个备选分支共用同一个尾随空格组：`1. ` / `1) ` / `1、` / `1）` 都可带空格，
  // `（1）` 后跟空格与否由同一组捕获。
  let digits: string;
  let opener: "" | "（";
  let punctuation: NumberedListPrefix["punctuation"];
  if (match[6] !== undefined) {
    digits = match[6];
    opener = "（";
    punctuation = "）";
  } else if (match[2] !== undefined) {
    digits = match[2];
    opener = "";
    punctuation = match[3] as "." | "、";
  } else {
    digits = match[4];
    opener = "";
    punctuation = match[5] as ")" | "）";
  }
  const trailingSpace = match[7] === " ";
  const length = indent.length + digits.length + opener.length + punctuation.length + (trailingSpace ? 1 : 0);
  return {
    indent,
    number: Number.parseInt(digits, 10),
    digits,
    opener,
    punctuation,
    trailingSpace,
    length,
  };
}

/** 按前缀形态拼回前缀。 */
export function formatNumberedListPrefix(prefix: NumberedListPrefix, number: number): string {
  const digits = String(number);
  return `${prefix.indent}${prefix.opener}${digits}${prefix.punctuation}${prefix.trailingSpace ? " " : ""}`;
}

interface LineSpan {
  /** 行起始偏移（含缩进）。 */
  start: number;
  /** 行文本长度（不含换行符）。 */
  length: number;
  text: string;
}

function splitIntoLines(text: string): LineSpan[] {
  const lines: LineSpan[] = [];
  let start = 0;
  for (;;) {
    const newlineIndex = text.indexOf("\n", start);
    if (newlineIndex === -1) {
      lines.push({ start, length: text.length - start, text: text.slice(start) });
      return lines;
    }
    lines.push({ start, length: newlineIndex - start, text: text.slice(start, newlineIndex) });
    start = newlineIndex + 1;
  }
}

function lineIndexAtOffset(lines: LineSpan[], offset: number): number {
  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i];
    if (offset <= line.start + line.length) return i;
  }
  return lines.length - 1;
}

/**
 * 找到 offset 所在行所属列表块的起止行号（含当前行）。
 * 列表块 = 与当前行同前缀风格（缩进、标点形态、尾随空格一致）的连续序号行。
 */
function findBlockRange(
  lines: LineSpan[],
  prefixes: Array<NumberedListPrefix | null>,
  lineIndex: number,
): { start: number; end: number } | null {
  const anchor = prefixes[lineIndex];
  if (!anchor) return null;
  const sameStyle = (candidate: NumberedListPrefix | null): boolean =>
    candidate !== null &&
    candidate.indent === anchor.indent &&
    candidate.opener === anchor.opener &&
    candidate.punctuation === anchor.punctuation &&
    candidate.trailingSpace === anchor.trailingSpace;
  let start = lineIndex;
  while (start > 0 && sameStyle(prefixes[start - 1])) start -= 1;
  let end = lineIndex;
  while (end < lines.length - 1 && sameStyle(prefixes[end + 1])) end += 1;
  return { start, end };
}

/**
 * 把 [start, end] 列表块自某一项起按序重排：从该项序号开始依次 +1。
 * 返回重排后受影响行的新文本（仅前缀变化）。
 */
function renumberFrom(
  lines: LineSpan[],
  prefixes: Array<NumberedListPrefix | null>,
  block: { start: number; end: number },
  fromIndex: number,
  firstNumber: number,
): Array<{ lineIndex: number; text: string }> {
  const changes: Array<{ lineIndex: number; text: string }> = [];
  let expected = firstNumber;
  for (let i = fromIndex; i <= block.end; i += 1) {
    const prefix = prefixes[i];
    if (!prefix) break;
    if (prefix.number !== expected) {
      const head = lines[i].text.slice(prefix.length);
      changes.push({ lineIndex: i, text: formatNumberedListPrefix(prefix, expected) + head });
    }
    expected += 1;
  }
  return changes;
}

function applyLineChanges(
  text: string,
  lines: LineSpan[],
  changes: Array<{ lineIndex: number; text: string }>,
): string {
  if (changes.length === 0) return text;
  const byIndex = new Map(changes.map((change) => [change.lineIndex, change.text]));
  const parts = lines.map((line, index) => byIndex.get(index) ?? line.text);
  return parts.join("\n");
}

/** 光标所在行在重排前后的行内偏移差值（新前缀长度 − 旧前缀长度），仅当前行被改才非零。 */
function cursorDeltaForLine(
  lines: LineSpan[],
  prefixes: Array<NumberedListPrefix | null>,
  changes: Array<{ lineIndex: number; text: string }>,
  lineIndex: number,
): number {
  const change = changes.find((item) => item.lineIndex === lineIndex);
  if (!change) return 0;
  const before = prefixes[lineIndex];
  if (!before) return 0;
  return change.text.length - lines[lineIndex].length;
}

function unhandled(input: NumberedListKeydownInput): NumberedListEditResult {
  return {
    handled: false,
    text: input.text,
    cursor: input.selectionStart,
    selectionEnd: input.selectionEnd,
  };
}

function handleEnter(input: NumberedListKeydownInput): NumberedListEditResult {
  const { text, selectionStart: cursor } = input;
  const lines = splitIntoLines(text);
  const lineIndex = lineIndexAtOffset(lines, cursor);
  const line = lines[lineIndex];
  const prefix = parseNumberedListPrefix(line.text);
  if (!prefix) return unhandled(input);

  const body = line.text.slice(prefix.length);
  const offsetInLine = cursor - line.start;

  // 空项（整行只有前缀，或正文已删光只剩前缀）：清掉前缀回到普通行，不续号。
  if (body.trim() === "" && offsetInLine >= prefix.length) {
    const nextText = text.slice(0, line.start) + text.slice(line.start + prefix.length);
    return { handled: true, text: nextText, cursor: line.start, selectionEnd: line.start };
  }

  // 光标还在前缀里（序号未写完）：不续号，让默认换行接管。
  if (offsetInLine < prefix.length) return unhandled(input);

  const nextPrefix = formatNumberedListPrefix(prefix, prefix.number + 1);
  const inserted = `\n${nextPrefix}`;
  const provisionalText = text.slice(0, cursor) + inserted + text.slice(cursor);
  const provisionalCursor = cursor + inserted.length;

  // 新行插在列表中间时，其后各项顺延一位，避免出现两个相同序号；
  // 顺延只从新行往下算，拆分行以上的序号不动。
  const provisionalLines = splitIntoLines(provisionalText);
  const newLineIndex = lineIndexAtOffset(provisionalLines, provisionalCursor);
  const provisionalPrefixes = provisionalLines.map((item) => parseNumberedListPrefix(item.text));
  const block = findBlockRange(provisionalLines, provisionalPrefixes, newLineIndex);
  if (!block) {
    return { handled: true, text: provisionalText, cursor: provisionalCursor, selectionEnd: provisionalCursor };
  }
  const changes = renumberFrom(provisionalLines, provisionalPrefixes, block, newLineIndex, prefix.number + 1);
  if (changes.length === 0) {
    return { handled: true, text: provisionalText, cursor: provisionalCursor, selectionEnd: provisionalCursor };
  }
  const nextText = applyLineChanges(provisionalText, provisionalLines, changes);
  const nextCursor =
    provisionalCursor + cursorDeltaForLine(provisionalLines, provisionalPrefixes, changes, newLineIndex);
  return { handled: true, text: nextText, cursor: nextCursor, selectionEnd: nextCursor };
}

function handleBackspace(input: NumberedListKeydownInput): NumberedListEditResult {
  const { text, selectionStart: cursor } = input;
  const lines = splitIntoLines(text);
  const lineIndex = lineIndexAtOffset(lines, cursor);
  const line = lines[lineIndex];
  const prefix = parseNumberedListPrefix(line.text);
  if (!prefix) return unhandled(input);

  const offsetInLine = cursor - line.start;
  // 光标必须紧跟前缀末尾，或整行只剩前缀；其余位置退格走默认删除 + 重排路径（见下方）。
  const body = line.text.slice(prefix.length);
  const atPrefixEnd = offsetInLine === prefix.length;
  const onlyPrefix = body.trim() === "" && offsetInLine >= prefix.length;
  if (atPrefixEnd || onlyPrefix) {
    const nextText = text.slice(0, line.start) + text.slice(line.start + prefix.length);
    // 删前缀后该行脱离列表块，其后不重排；但块内若在当前行之前还有序号，
    // 它们保持不变即可（块从当前行开始断开）。
    return { handled: true, text: nextText, cursor: line.start, selectionEnd: line.start };
  }
  return unhandled(input);
}

/**
 * 处理一次 Enter / Backspace。
 *
 * - Enter：光标在列表项正文内 → 续号；空项 → 清前缀退回普通行。
 * - Backspace：光标紧跟前缀末尾或整行只有前缀 → 整段删前缀退出列表（其后不重排）。
 *   光标在正文内的普通退格本函数不代劳，调用方放行默认删除后需再调
 *   `applyAfterDelete` 做其后项重排。
 */
export function applyNumberedListKeydown(input: NumberedListKeydownInput): NumberedListEditResult {
  if (!input.allowed) return unhandled(input);
  if (input.selectionStart !== input.selectionEnd) return unhandled(input);
  if (input.key === "Enter") return handleEnter(input);
  return handleBackspace(input);
}

/**
 * 默认退格/删除执行完之后的处理：对当前行所属列表块自当前行起重排
 * （起点为上一项序号 +1；当前行是块首则以自身序号为起点），即删项后其后序号递减。
 *
 * 只做重排，不连带删前缀：正文删空剩下的前缀、空项按 Enter 清前缀等退出动作
 * 都在 keydown 路径已处理，一次按键只发生一步编辑。
 *
 * 调用时机：浏览器已把一次删除写进文本之后。参数里的 text/cursor 是删除后的新值。
 * 若当前行已不是序号行（前缀已被删掉或从未是），原样返回。
 */
export function applyAfterDelete(input: {
  text: string;
  cursor: number;
  allowed: boolean;
}): NumberedListEditResult {
  const base: NumberedListEditResult = {
    handled: false,
    text: input.text,
    cursor: input.cursor,
    selectionEnd: input.cursor,
  };
  if (!input.allowed) return base;

  const { text, cursor } = input;
  const lines = splitIntoLines(text);
  const lineIndex = lineIndexAtOffset(lines, cursor);
  const prefix = parseNumberedListPrefix(lines[lineIndex].text);
  if (!prefix) return base;

  // 列表块自当前行起重排：起点取上一项序号 +1；当前行是块首则保持自身序号。
  const prefixes = lines.map((item) => parseNumberedListPrefix(item.text));
  const block = findBlockRange(lines, prefixes, lineIndex);
  if (!block) return base;
  const firstNumber =
    lineIndex > block.start ? (prefixes[lineIndex - 1]?.number ?? prefix.number) + 1 : prefix.number;
  const changes = renumberFrom(lines, prefixes, block, lineIndex, firstNumber);
  if (changes.length === 0) return base;
  const nextText = applyLineChanges(text, lines, changes);
  const nextCursor = cursor + cursorDeltaForLine(lines, prefixes, changes, lineIndex);
  return { handled: true, text: nextText, cursor: nextCursor, selectionEnd: nextCursor };
}
