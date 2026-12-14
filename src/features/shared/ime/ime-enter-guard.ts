import { imeEnterConfirmsComposition } from "./ime-enter";

/**
 * 全局 IME 回车守卫。
 *
 * 目的：所有文本输入框（原生 input/textarea、contenteditable 编辑器）里，
 * 「输入法确认候选词」的那次回车只能被输入法吃掉，不能被应用层看见——
 * 否则 @keydown.enter、全局快捷键、表单隐式提交都会把它误当成用户确认。
 *
 * 落点选择：在 document 捕获阶段 stopPropagation。Vue 模板上的 @keydown 都绑在
 * 冒泡阶段的目标元素上，捕获阶段掐断后它们（以及 window 冒泡监听）一律收不到；
 * 不 preventDefault，输入法与浏览器默认行为照常。window 捕获阶段的监听
 * （如热键录制）无法被此层阻断，属于已知边界。
 */
const TEXT_EDITABLE_INPUT_TYPES = new Set([
  "text",
  "search",
  "url",
  "tel",
  "email",
  "password",
  "number",
]);

function isTextEditableTarget(target: Element | null): boolean {
  if (!target) return false;
  if (target instanceof HTMLTextAreaElement) return true;
  if (target instanceof HTMLInputElement) return TEXT_EDITABLE_INPUT_TYPES.has(target.type);
  return target instanceof HTMLElement && target.isContentEditable;
}

function readElementText(target: Element): string {
  if (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement) return target.value;
  if (target instanceof HTMLElement) return target.textContent ?? "";
  return "";
}

let activeTeardown: (() => void) | null = null;

/**
 * 安装全局守卫；重复调用幂等，返回卸载函数（测试与宿主切换用）。
 */
export function installImeEnterGuard(): () => void {
  if (typeof document === "undefined") return () => {};
  if (activeTeardown) return activeTeardown;

  let composing = false;
  let compositionEndedAt = 0;
  // 每次 input 后的 DOM 文本快照：keydown 时与当前 DOM 文本不一致，
  // 说明编辑器已有未派发 input 的上屏文本（主线程卡顿或组合提交中）。
  const lastInputValues = new WeakMap<Element, string>();

  const syncValue = (target: EventTarget | null) => {
    if (target instanceof Element) lastInputValues.set(target, readElementText(target));
  };

  const handleCompositionStart = () => {
    composing = true;
  };

  const handleCompositionEnd = () => {
    composing = false;
    compositionEndedAt = performance.now();
  };

  const handleFocusIn = (event: FocusEvent) => {
    syncValue(event.target);
  };

  const handleInput = (event: Event) => {
    syncValue(event.target);
    // 自愈：浏览器丢掉 compositionend 后继续派发非组合 input，主动清掉卡死的标志
    if (composing && event instanceof InputEvent && event.isComposing === false) composing = false;
  };

  const handleKeydown = (event: KeyboardEvent) => {
    const active = document.activeElement;
    if (!active || !isTextEditableTarget(active)) return;
    const known = lastInputValues.get(active);
    const hasUnsyncedDomValue = known !== undefined && known !== readElementText(active);
    if (!imeEnterConfirmsComposition(event, composing, compositionEndedAt, performance.now(), hasUnsyncedDomValue)) {
      return;
    }
    event.stopPropagation();
  };

  document.addEventListener("compositionstart", handleCompositionStart, true);
  document.addEventListener("compositionend", handleCompositionEnd, true);
  document.addEventListener("focusin", handleFocusIn, true);
  document.addEventListener("input", handleInput, true);
  document.addEventListener("keydown", handleKeydown, true);

  const teardown = () => {
    document.removeEventListener("compositionstart", handleCompositionStart, true);
    document.removeEventListener("compositionend", handleCompositionEnd, true);
    document.removeEventListener("focusin", handleFocusIn, true);
    document.removeEventListener("input", handleInput, true);
    document.removeEventListener("keydown", handleKeydown, true);
    activeTeardown = null;
  };
  activeTeardown = teardown;
  return teardown;
}
