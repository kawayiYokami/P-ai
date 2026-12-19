/**
 * 键盘快捷键的按键规范化与匹配。
 *
 * 统一格式：修饰键按 `Ctrl+Alt+Shift+Meta` 顺序在前，主键在后，例如 `Ctrl+Shift+B`。
 * 主键优先取 `KeyboardEvent.code`（物理按键），不受输入法与大写锁定影响；
 * 只有拿不到 code 时才退回 `event.key`。
 */

export type ShortcutLikeEvent = Pick<
  KeyboardEvent,
  "code" | "key" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey"
> & {
  /** 部分宿主会先按 ctrlKey 算成 metaKey；这里只认原始字段。 */
  readonly isComposing?: boolean;
};

const PUNCTUATION_BY_CODE: Record<string, string> = {
  Backquote: "`",
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  Comma: ",",
  Period: ".",
  Slash: "/",
};

const NAMED_KEYS: Record<string, string> = {
  Space: "Space",
  Tab: "Tab",
  Enter: "Enter",
  NumpadEnter: "Enter",
  Escape: "Esc",
  Backspace: "Backspace",
  Delete: "Delete",
  Insert: "Insert",
  Home: "Home",
  End: "End",
  PageUp: "PageUp",
  PageDown: "PageDown",
  ArrowUp: "ArrowUp",
  ArrowDown: "ArrowDown",
  ArrowLeft: "ArrowLeft",
  ArrowRight: "ArrowRight",
};

const MODIFIER_TOKENS = new Set(["CTRL", "CONTROL", "ALT", "SHIFT", "META", "CMD", "COMMAND", "WIN", "SUPER"]);

/** 从事件里取主键；纯修饰键返回 null。 */
export function mainKeyFromKeyboardEvent(event: ShortcutLikeEvent): string | null {
  const code = String(event.code || "");
  if (code.startsWith("Key") && code.length === 4) return code.slice(3).toUpperCase();
  if (code.startsWith("Digit") && code.length === 6) return code.slice(5);
  if (/^F\d{1,2}$/.test(code)) return code;
  if (PUNCTUATION_BY_CODE[code]) return PUNCTUATION_BY_CODE[code];
  if (NAMED_KEYS[code]) return NAMED_KEYS[code];
  const key = String(event.key || "");
  if (!key || key === "Dead" || key === "Unidentified") return null;
  if (key.length === 1) return key.toUpperCase();
  if (key === "Escape") return "Esc";
  if (MODIFIER_TOKENS.has(key.toUpperCase())) return null;
  return key;
}

/** 把一次按键事件转成规范组合键；只有修饰键时返回 null。 */
export function bindingFromKeyboardEvent(event: ShortcutLikeEvent): string | null {
  const mainKey = mainKeyFromKeyboardEvent(event);
  if (!mainKey) return null;
  const modifiers: string[] = [];
  if (event.ctrlKey) modifiers.push("Ctrl");
  if (event.altKey) modifiers.push("Alt");
  if (event.shiftKey) modifiers.push("Shift");
  if (event.metaKey) modifiers.push("Meta");
  return [...modifiers, mainKey].join("+");
}

/** 规范化手工填写的组合键文本（`"ctrl + n"` → `"Ctrl+N"`）；无法识别时返回空串。 */
export function normalizeShortcutBinding(raw: string): string {
  const text = String(raw || "").trim();
  if (!text) return "";
  const parts = text.split("+").map((part) => part.trim()).filter(Boolean);
  // `Ctrl++` 这类主键就是 `+` 的写法：split 后末尾会掉一个空项，这里补回。
  if (text.endsWith("+") && text.length > 1) parts.push("+");
  if (parts.length === 0) return "";
  let ctrl = false;
  let alt = false;
  let shift = false;
  let meta = false;
  let mainKey = "";
  for (const part of parts) {
    const upper = part.toUpperCase();
    if (upper === "CTRL" || upper === "CONTROL") {
      ctrl = true;
      continue;
    }
    if (upper === "ALT") {
      alt = true;
      continue;
    }
    if (upper === "SHIFT") {
      shift = true;
      continue;
    }
    if (upper === "META" || upper === "CMD" || upper === "COMMAND" || upper === "WIN" || upper === "SUPER") {
      meta = true;
      continue;
    }
    if (MODIFIER_TOKENS.has(upper)) continue;
    if (!mainKey) {
      mainKey = part.length === 1 ? part.toUpperCase() : part;
    } else if (part === "+") {
      mainKey = "+";
    }
  }
  if (!mainKey) return "";
  const modifiers: string[] = [];
  if (ctrl) modifiers.push("Ctrl");
  if (alt) modifiers.push("Alt");
  if (shift) modifiers.push("Shift");
  if (meta) modifiers.push("Meta");
  return [...modifiers, mainKey].join("+");
}

/** 是否落在可输入文字的控件上。 */
export function isEditableEventTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return true;
  if (target.isContentEditable) return true;
  return !!target.closest("[contenteditable='true']");
}

/** 录入快捷键时对主键的额外约束：非功能键必须带上 Ctrl / Alt / Meta 之一。 */
export function isAcceptableShortcutBinding(binding: string): boolean {
  const normalized = normalizeShortcutBinding(binding);
  if (!normalized) return false;
  const parts = normalized.split("+");
  const hasModifier = parts.includes("Ctrl") || parts.includes("Alt") || parts.includes("Meta");
  if (hasModifier) return true;
  const mainKey = parts[parts.length - 1] || "";
  return /^F\d{1,2}$/.test(mainKey);
}
