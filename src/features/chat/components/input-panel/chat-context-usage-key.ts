import type { InjectionKey, Ref } from "vue";

/**
 * 上下文占用百分比的跨层注入键：由 ChatView 注入给 ChatContextUsageRing，
 * 避免流式期间 chatUsagePercent 变化触发整个 ChatComposerPanel（及输入框）重渲染。
 */
export const CHAT_USAGE_PERCENT_KEY: InjectionKey<Ref<number>> = Symbol("pai:chat-usage-percent");
