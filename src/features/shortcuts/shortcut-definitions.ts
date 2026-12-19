/**
 * 应用内键盘快捷键清单。
 *
 * 只登记 PAI 真正具备的功能；默认按键参考 codex 的分组习惯。
 * 新增动作时：在这里登记定义与默认键，再在对应组件里注册处理函数即可。
 */

export type ShortcutGroupId = "conversations" | "composer" | "interface";

export interface ShortcutActionDefinition {
  id: string;
  group: ShortcutGroupId;
  labelKey: string;
  descriptionKey: string;
  /** 默认组合键；留空表示默认不绑定。 */
  defaultBinding: string;
  /** 默认允许在输入框、文本域里触发；显式写 false 表示只在非输入区生效。 */
  allowInEditable?: boolean;
}

export interface BuiltinShortcutDefinition {
  id: string;
  labelKey: string;
  descriptionKey: string;
  /** 只用于展示，例如 `Enter / Ctrl+Enter`。 */
  binding: string;
}

export const SHORTCUT_GROUP_ORDER: ShortcutGroupId[] = ["conversations", "composer", "interface"];

export const SHORTCUT_ACTIONS: ShortcutActionDefinition[] = [
  {
    id: "new-conversation",
    group: "conversations",
    labelKey: "shortcuts.actions.newConversation.label",
    descriptionKey: "shortcuts.actions.newConversation.description",
    defaultBinding: "Ctrl+N",
  },
  {
    id: "search-conversation",
    group: "conversations",
    labelKey: "shortcuts.actions.searchConversation.label",
    descriptionKey: "shortcuts.actions.searchConversation.description",
    defaultBinding: "Ctrl+K",
  },
  {
    id: "next-conversation",
    group: "conversations",
    labelKey: "shortcuts.actions.nextConversation.label",
    descriptionKey: "shortcuts.actions.nextConversation.description",
    defaultBinding: "Ctrl+Shift+]",
  },
  {
    id: "prev-conversation",
    group: "conversations",
    labelKey: "shortcuts.actions.prevConversation.label",
    descriptionKey: "shortcuts.actions.prevConversation.description",
    defaultBinding: "Ctrl+Shift+[",
  },
  {
    id: "branch-conversation",
    group: "conversations",
    labelKey: "shortcuts.actions.branchConversation.label",
    descriptionKey: "shortcuts.actions.branchConversation.description",
    defaultBinding: "Ctrl+Alt+B",
  },
  {
    id: "archive-conversation",
    group: "conversations",
    labelKey: "shortcuts.actions.archiveConversation.label",
    descriptionKey: "shortcuts.actions.archiveConversation.description",
    defaultBinding: "Ctrl+Shift+A",
  },
  {
    id: "open-side-chat",
    group: "conversations",
    labelKey: "shortcuts.actions.openSideChat.label",
    descriptionKey: "shortcuts.actions.openSideChat.description",
    defaultBinding: "Ctrl+Alt+S",
  },
  {
    id: "focus-composer",
    group: "composer",
    labelKey: "shortcuts.actions.focusComposer.label",
    descriptionKey: "shortcuts.actions.focusComposer.description",
    defaultBinding: "Alt+L",
  },
  {
    id: "attach-file",
    group: "composer",
    labelKey: "shortcuts.actions.attachFile.label",
    descriptionKey: "shortcuts.actions.attachFile.description",
    defaultBinding: "Ctrl+U",
  },
  {
    id: "attach-image",
    group: "composer",
    labelKey: "shortcuts.actions.attachImage.label",
    descriptionKey: "shortcuts.actions.attachImage.description",
    defaultBinding: "Alt+U",
  },
  {
    id: "toggle-left-sidebar",
    group: "interface",
    labelKey: "shortcuts.actions.toggleLeftSidebar.label",
    descriptionKey: "shortcuts.actions.toggleLeftSidebar.description",
    defaultBinding: "Ctrl+B",
  },
  {
    id: "toggle-right-panel",
    group: "interface",
    labelKey: "shortcuts.actions.toggleRightPanel.label",
    descriptionKey: "shortcuts.actions.toggleRightPanel.description",
    defaultBinding: "Ctrl+Shift+B",
  },
  {
    id: "open-settings",
    group: "interface",
    labelKey: "shortcuts.actions.openSettings.label",
    descriptionKey: "shortcuts.actions.openSettings.description",
    defaultBinding: "Ctrl+,",
    allowInEditable: true,
  },
  {
    id: "show-shortcuts",
    group: "interface",
    labelKey: "shortcuts.actions.showShortcuts.label",
    descriptionKey: "shortcuts.actions.showShortcuts.description",
    defaultBinding: "Ctrl+/",
    allowInEditable: true,
  },
];

/** 已经写死在交互里的固定快捷键，只做展示，不在录制器里改。 */
export const BUILTIN_SHORTCUTS: BuiltinShortcutDefinition[] = [
  {
    id: "builtin-stop",
    labelKey: "config.hotkey.builtinEscStopReplying",
    descriptionKey: "config.hotkey.builtinEscStopReplyingHint",
    binding: "Esc",
  },
  {
    id: "builtin-quick-phrase",
    labelKey: "config.hotkey.builtinTabInstruction",
    descriptionKey: "config.hotkey.builtinTabInstructionHint",
    binding: "Tab",
  },
  {
    id: "builtin-plan-mode",
    labelKey: "config.hotkey.builtinShiftTabPlanMode",
    descriptionKey: "config.hotkey.builtinShiftTabPlanModeHint",
    binding: "Shift+Tab",
  },
  {
    id: "builtin-send-alt",
    labelKey: "shortcuts.builtin.sendAltLabel",
    descriptionKey: "shortcuts.builtin.sendAlt",
    binding: "Alt+S",
  },
  {
    id: "builtin-shift-wheel",
    labelKey: "config.hotkey.builtinShiftWheelConversationSwitch",
    descriptionKey: "config.hotkey.builtinShiftWheelConversationSwitchHint",
    binding: "Shift+滚轮",
  },
  {
    id: "builtin-line-wrap",
    labelKey: "config.hotkey.builtinAltZLineWrap",
    descriptionKey: "config.hotkey.builtinAltZLineWrapHint",
    binding: "Alt+Z",
  },
];

export const SHORTCUT_ACTION_BY_ID = new Map<string, ShortcutActionDefinition>(
  SHORTCUT_ACTIONS.map((action) => [action.id, action]),
);
