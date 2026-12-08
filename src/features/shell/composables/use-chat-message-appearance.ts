import { ref } from "vue";
import { emitTransportEvent, onTransportNotification } from "../../../services/tauri-api";

const CHAT_BUBBLE_BACKGROUND_STORAGE_KEY = "easy-call.chat.bubble-background.v1";
const CHAT_TIME_DISPLAY_MODE_STORAGE_KEY = "easy-call.chat.time-display-mode.v1";
const CHAT_MARKDOWN_LAYOUT_STORAGE_KEY = "easy-call.chat.markdown-layout.v1";

type ChatTimeDisplayMode = "relative" | "absolute";

/** 对话 Markdown 布局档位：紧凑（极简）/ 适中（知乎）/ 宽松（Tailwind Prose） */
export type ChatMarkdownLayout = "compact" | "comfortable" | "relaxed";

const CHAT_MARKDOWN_LAYOUT_CLASSES: ChatMarkdownLayout[] = ["compact", "comfortable", "relaxed"];

type ChatMessageAppearancePayload = {
  assistantBubbleBackgroundEnabled?: boolean;
  chatTimeDisplayMode?: ChatTimeDisplayMode;
  markdownLayout?: ChatMarkdownLayout;
};

const assistantBubbleBackgroundEnabled = ref(readBooleanPreferenceDefault(CHAT_BUBBLE_BACKGROUND_STORAGE_KEY, true));
const chatTimeDisplayMode = ref<ChatTimeDisplayMode>(readChatTimeDisplayModePreference());
const markdownLayout = ref<ChatMarkdownLayout>(readMarkdownLayoutPreference());
let initialized = false;
let eventUnlisten: (() => void) | null = null;

/** 读布尔偏好：无存储记录时返回默认值（区别于显式存 "0"） */
function readBooleanPreferenceDefault(storageKey: string, defaultValue: boolean): boolean {
  if (typeof window === "undefined") return defaultValue;
  const stored = window.localStorage.getItem(storageKey);
  return stored === null ? defaultValue : stored === "1";
}

function persistBooleanPreference(storageKey: string, enabled: boolean) {
  if (typeof window === "undefined") return;
  window.localStorage.setItem(storageKey, enabled ? "1" : "0");
}

function readChatTimeDisplayModePreference(): ChatTimeDisplayMode {
  if (typeof window === "undefined") return "relative";
  return window.localStorage.getItem(CHAT_TIME_DISPLAY_MODE_STORAGE_KEY) === "absolute" ? "absolute" : "relative";
}

function persistChatTimeDisplayMode(mode: ChatTimeDisplayMode) {
  if (typeof window === "undefined") return;
  window.localStorage.setItem(CHAT_TIME_DISPLAY_MODE_STORAGE_KEY, mode);
}

function readMarkdownLayoutPreference(): ChatMarkdownLayout {
  if (typeof window === "undefined") return "comfortable";
  const stored = window.localStorage.getItem(CHAT_MARKDOWN_LAYOUT_STORAGE_KEY);
  return stored === "compact" || stored === "comfortable" || stored === "relaxed" ? stored : "comfortable";
}

function persistMarkdownLayout(layout: ChatMarkdownLayout) {
  if (typeof window === "undefined") return;
  window.localStorage.setItem(CHAT_MARKDOWN_LAYOUT_STORAGE_KEY, layout);
}

/** 布局档位通过根元素 class 生效，CSS 覆盖规则以 `html.ecall-md-layout-*` 为前缀 */
function applyMarkdownLayoutClass(layout: ChatMarkdownLayout) {
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  for (const candidate of CHAT_MARKDOWN_LAYOUT_CLASSES) {
    root.classList.toggle(`ecall-md-layout-${candidate}`, candidate === layout);
  }
}

function applyPayload(payload: ChatMessageAppearancePayload | undefined) {
  if (typeof payload?.assistantBubbleBackgroundEnabled === "boolean") {
    assistantBubbleBackgroundEnabled.value = payload.assistantBubbleBackgroundEnabled;
  }
  if (payload?.chatTimeDisplayMode === "absolute" || payload?.chatTimeDisplayMode === "relative") {
    chatTimeDisplayMode.value = payload.chatTimeDisplayMode;
  }
  if (payload?.markdownLayout === "compact" || payload?.markdownLayout === "comfortable" || payload?.markdownLayout === "relaxed") {
    markdownLayout.value = payload.markdownLayout;
    applyMarkdownLayoutClass(payload.markdownLayout);
  }
}

function restoreFromStorage() {
  assistantBubbleBackgroundEnabled.value = readBooleanPreferenceDefault(CHAT_BUBBLE_BACKGROUND_STORAGE_KEY, true);
  chatTimeDisplayMode.value = readChatTimeDisplayModePreference();
  markdownLayout.value = readMarkdownLayoutPreference();
  applyMarkdownLayoutClass(markdownLayout.value);
}

function handleStorageEvent(event: StorageEvent) {
  if (
    event.key !== CHAT_BUBBLE_BACKGROUND_STORAGE_KEY
    && event.key !== CHAT_TIME_DISPLAY_MODE_STORAGE_KEY
    && event.key !== CHAT_MARKDOWN_LAYOUT_STORAGE_KEY
  ) return;
  restoreFromStorage();
}

export function initChatMessageAppearance() {
  if (initialized) return;
  initialized = true;
  restoreFromStorage();
  if (typeof window !== "undefined") {
    window.addEventListener("storage", handleStorageEvent);
  }
  eventUnlisten = onTransportNotification<ChatMessageAppearancePayload>("chatMessageAppearance.changed", (payload) => {
    applyPayload(payload);
  });
}

function emitAppearanceChanged() {
  void emitTransportEvent("chatMessageAppearance.changed", {
    assistantBubbleBackgroundEnabled: assistantBubbleBackgroundEnabled.value,
    chatTimeDisplayMode: chatTimeDisplayMode.value,
    markdownLayout: markdownLayout.value,
  } satisfies ChatMessageAppearancePayload).catch((error) => {
    console.warn("[聊天外观] 同步消息外观变化失败", error);
  });
}

export function useChatMessageAppearance() {
  initChatMessageAppearance();

  function setAssistantBubbleBackgroundEnabled(enabled: boolean) {
    assistantBubbleBackgroundEnabled.value = enabled;
    persistBooleanPreference(CHAT_BUBBLE_BACKGROUND_STORAGE_KEY, enabled);
    emitAppearanceChanged();
  }

  function setChatTimeDisplayMode(mode: ChatTimeDisplayMode) {
    chatTimeDisplayMode.value = mode;
    persistChatTimeDisplayMode(mode);
    emitAppearanceChanged();
  }

  function setChatMarkdownLayout(layout: ChatMarkdownLayout) {
    markdownLayout.value = layout;
    persistMarkdownLayout(layout);
    applyMarkdownLayoutClass(layout);
    emitAppearanceChanged();
  }

  return {
    assistantBubbleBackgroundEnabled,
    chatTimeDisplayMode,
    markdownLayout,
    setAssistantBubbleBackgroundEnabled,
    setChatTimeDisplayMode,
    setChatMarkdownLayout,
  };
}
