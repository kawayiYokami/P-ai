import { ref } from "vue";
import {
  BUILTIN_SHORTCUTS,
  SHORTCUT_ACTION_BY_ID,
  SHORTCUT_ACTIONS,
  type ShortcutActionDefinition,
} from "./shortcut-definitions";
import {
  bindingFromKeyboardEvent,
  isEditableEventTarget,
  normalizeShortcutBinding,
} from "./shortcut-keyboard";

/**
 * 快捷键绑定的持久化与分发。
 *
 * 用户改动存在 localStorage（与发送模式等前端偏好同一层），不写后端配置文件；
 * 多个窗口共享同一份 key，storage 事件负责把另一窗口的改动同步过来。
 */

const STORAGE_KEY = "easy_call.keyboard_shortcuts.v1";

function readStoredOverrides(): Record<string, string> {
  if (typeof window === "undefined") return {};
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return {};
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return {};
    const result: Record<string, string> = {};
    for (const [actionId, value] of Object.entries(parsed as Record<string, unknown>)) {
      if (!SHORTCUT_ACTION_BY_ID.has(actionId) || typeof value !== "string") continue;
      const normalized = value ? normalizeShortcutBinding(value) : "";
      if (value && !normalized) continue;
      result[actionId] = normalized;
    }
    return result;
  } catch {
    return {};
  }
}

export const shortcutOverrides = ref<Record<string, string>>(readStoredOverrides());

function persistOverrides() {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(shortcutOverrides.value));
  } catch {
    // 存储不可用时只在本次会话生效
  }
}

export function getShortcutBinding(actionId: string): string {
  const overrides = shortcutOverrides.value;
  if (Object.prototype.hasOwnProperty.call(overrides, actionId)) {
    return overrides[actionId] || "";
  }
  return SHORTCUT_ACTION_BY_ID.get(actionId)?.defaultBinding || "";
}

export function setShortcutBinding(actionId: string, binding: string) {
  if (!SHORTCUT_ACTION_BY_ID.has(actionId)) return;
  const normalized = binding ? normalizeShortcutBinding(binding) : "";
  if (binding && !normalized) return;
  shortcutOverrides.value = {
    ...shortcutOverrides.value,
    [actionId]: normalized,
  };
  persistOverrides();
}

export function isShortcutCustomized(actionId: string): boolean {
  return Object.prototype.hasOwnProperty.call(shortcutOverrides.value, actionId);
}

export function resetShortcutBinding(actionId: string) {
  if (!Object.prototype.hasOwnProperty.call(shortcutOverrides.value, actionId)) return;
  const next = { ...shortcutOverrides.value };
  delete next[actionId];
  shortcutOverrides.value = next;
  persistOverrides();
}

export function resetAllShortcutBindings() {
  shortcutOverrides.value = {};
  persistOverrides();
}

export type ShortcutConflict =
  | { kind: "action"; action: ShortcutActionDefinition }
  | { kind: "builtin"; labelKey: string }
  | { kind: "reserved"; label: string };

export interface ShortcutReservedBinding {
  binding: string;
  label: string;
}

/** 找出与给定组合键冲突的另一条快捷键（排除自身）；没有冲突返回 null。 */
export function findShortcutConflict(
  binding: string,
  excludeActionId?: string,
  reservedBindings: ShortcutReservedBinding[] = [],
): ShortcutConflict | null {
  const normalized = normalizeShortcutBinding(binding);
  if (!normalized) return null;
  const target = normalized.toLowerCase();
  for (const reserved of reservedBindings) {
    if (!reserved.binding) continue;
    if (normalizeShortcutBinding(reserved.binding).toLowerCase() === target) {
      return { kind: "reserved", label: reserved.label };
    }
  }
  for (const action of SHORTCUT_ACTIONS) {
    if (action.id === excludeActionId) continue;
    if (getShortcutBinding(action.id).toLowerCase() === target) {
      return { kind: "action", action };
    }
  }
  for (const builtin of BUILTIN_SHORTCUTS) {
    if (builtin.binding.includes(" ") || builtin.binding.includes("滚轮")) continue;
    if (normalizeShortcutBinding(builtin.binding).toLowerCase() === target) {
      return { kind: "builtin", labelKey: builtin.labelKey };
    }
  }
  return null;
}

export interface ShortcutHandler {
  run: () => void;
  isEnabled?: () => boolean;
}

const handlers = new Map<string, ShortcutHandler>();

/** 注册动作处理函数；返回注销函数。同一动作后注册的覆盖先注册的。 */
export function registerShortcutHandlers(
  map: Partial<Record<string, ShortcutHandler>>,
): () => void {
  const entries = Object.entries(map).filter(([, handler]) => !!handler) as Array<[string, ShortcutHandler]>;
  for (const [actionId, handler] of entries) {
    handlers.set(actionId, handler);
  }
  return () => {
    for (const [actionId, handler] of entries) {
      if (handlers.get(actionId) === handler) handlers.delete(actionId);
    }
  };
}

export function hasShortcutHandler(actionId: string): boolean {
  return handlers.has(actionId);
}

function findActionByBinding(binding: string): ShortcutActionDefinition | null {
  const target = binding.toLowerCase();
  for (const action of SHORTCUT_ACTIONS) {
    const current = getShortcutBinding(action.id);
    if (current && current.toLowerCase() === target) return action;
  }
  return null;
}

let dispatchSuspended = false;

/** 帮助弹窗、录制快捷键等前景层打开时，暂停底层快捷键分发。 */
export function setShortcutDispatchSuspended(value: boolean) {
  dispatchSuspended = value;
}

/** 安装全局监听；幂等，返回清理函数。 */
export function installShortcutKeydownListener(): () => void {
  if (typeof window === "undefined") return () => {};
  const onKeydown = (event: KeyboardEvent) => {
    if (event.defaultPrevented || event.isComposing) return;
    if (dispatchSuspended) return;
    const combo = bindingFromKeyboardEvent(event);
    if (!combo) return;
    const action = findActionByBinding(combo);
    if (!action) return;
    const handler = handlers.get(action.id);
    if (!handler) return;
    if (action.allowInEditable === false && isEditableEventTarget(event.target)) return;
    try {
      if (handler.isEnabled && !handler.isEnabled()) return;
    } catch {
      return;
    }
    event.preventDefault();
    try {
      handler.run();
    } catch (error) {
      console.warn(`[快捷键] 执行动作失败 动作=${action.id}`, error);
    }
  };
  const onStorage = (event: StorageEvent) => {
    if (event.key !== STORAGE_KEY) return;
    shortcutOverrides.value = readStoredOverrides();
  };
  window.addEventListener("keydown", onKeydown);
  window.addEventListener("storage", onStorage);
  return () => {
    window.removeEventListener("keydown", onKeydown);
    window.removeEventListener("storage", onStorage);
  };
}
