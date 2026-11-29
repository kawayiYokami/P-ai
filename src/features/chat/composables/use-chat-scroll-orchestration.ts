import type { ChatRenderItem } from "../utils/chat-render";
import { nextTick, onBeforeUnmount, ref, watch, type Ref } from "vue";
import { probeChatScroll } from "./chat-scroll-probe";

export interface UseChatScrollOrchestrationOptions {
  scrollContainer: Ref<HTMLElement | null>;
  chatScrollbarRef: Ref<{ updateThumb: () => void; hide?: () => void } | null>;
  prepareBottomAlignmentLayout?: () => Promise<void> | void;
  onScroll: (options?: { suppressFollowIntent?: boolean }) => void;
  scheduleVirtualMeasure: () => void;
  resetConversationToBottom: (behavior?: "auto" | "smooth") => void;
  // 把最新用户消息对齐到视口顶部（与时间线跳转同一套 align: "start"）
  alignLatestOwnMessageToTop?: () => void;
  // 显式解锁贴底跟随（切到正在流式的会话时使用：立即贴底并让后续增长持续跟随）
  startFollowBottom?: () => void;
  // 手动「回到底部」时按当前离底距离解析真实滚动行为（近平滑、远瞬移）
  resolveManualScrollToBottomBehavior?: () => "auto" | "smooth";
  olderHistoryCorrectionAllowed?: Ref<boolean>;
  props: {
    hasMoreHistory: Ref<boolean>;
    loadingOlderHistory: Ref<boolean>;
    chatting: Ref<boolean>;
    conversationBusy: Ref<boolean>;
    frozen: Ref<boolean>;
    activeConversationId: Ref<string>;
    conversationScrollToBottomRequest: Ref<number>;
    scrollToBottomBehavior: Ref<"auto" | "smooth" | "own_top" | "manual" | "follow">;
    renderItems: Ref<ChatRenderItem[]>;
  };
  emit: {
    loadOlderHistory: () => void;
    jumpToConversationBottom: () => void;
  };
}

export function useChatScrollOrchestration(options: UseChatScrollOrchestrationOptions) {
  const {
    scrollContainer,
    chatScrollbarRef,
    prepareBottomAlignmentLayout,
    onScroll,
    scheduleVirtualMeasure,
    resetConversationToBottom,
    alignLatestOwnMessageToTop,
    startFollowBottom,
    resolveManualScrollToBottomBehavior,
    olderHistoryCorrectionAllowed,
    props,
    emit,
  } = options;

  const LOAD_OLDER_HISTORY_THRESHOLD_PX = 8;
  const OLDER_HISTORY_MAX_COOLDOWN_MS = 1000;
  const SCROLL_SETTLE_DELAY_MS = 120;
  // 前插后布局真正稳定所需的兜底时长：异步测高（Markdown、代码块、工具卡）常超过两帧，
  // 固定两帧就放手会让「还没修正」的 scrollTop 直接触发下一次加载。
  const OLDER_HISTORY_LAYOUT_SETTLE_TIMEOUT_MS = 800;
  const OLDER_HISTORY_SETTLE_STABLE_FRAMES = 3;
  const olderHistoryRequestPending = ref(false);
  // 补载历史期间 virtua 会程序化抬高 scrollTop 保持视口锚定，这期间的滚动事件不是用户手势，
  // 不得据此翻转 followBottom（否则紧随其后的内容增高会把视口一把拽到最底）
  const olderHistoryPrependScrollActive = ref(false);
  const suppressOlderHistoryPaginationOnce = ref(false);
  // 一次补载收尾后，必须先真正离开顶部触发区（或用户自己再向上滚一次），才允许下一次自动补载。
  // 少了这道门，「布局还没修正 + 冷却被清零」会在同一个位置连打请求。
  const olderHistoryDepartureRequired = ref(false);
  const olderHistoryUserIntentSinceRelease = ref(false);
  let pendingProgrammaticScrollPaginationResetFrame = 0;
  let pendingScrollSettleTimer = 0;
  let pendingOlderHistoryReleaseTimer = 0;
  let pendingOlderHistorySettleFrame = 0;
  let olderHistoryCooldownUntil = 0;

  function clearOlderHistoryReleaseTimer() {
    if (!pendingOlderHistoryReleaseTimer) return;
    window.clearTimeout(pendingOlderHistoryReleaseTimer);
    pendingOlderHistoryReleaseTimer = 0;
  }

  function clearOlderHistorySettleFrame() {
    if (!pendingOlderHistorySettleFrame) return;
    cancelAnimationFrame(pendingOlderHistorySettleFrame);
    pendingOlderHistorySettleFrame = 0;
  }

  /**
   * 等虚拟列表把 scrollTop 推离顶部、且 scrollHeight 连续若干帧不再变化。
   *
   * 只等固定两帧不够：Markdown、代码块、工具卡的测高是 ResizeObserver 异步回来的，
   * 等待结束时 scrollTop 常常还在 0 附近，随后被误判成「用户又滚到顶了」。
   */
  function waitPrependLayoutSettled(scrollEl: HTMLElement): Promise<void> {
    clearOlderHistorySettleFrame();
    return new Promise<void>((resolve) => {
      const startedAt = performance.now();
      let lastHeight = -1;
      let stableFrames = 0;
      const step = () => {
        pendingOlderHistorySettleFrame = 0;
        const height = scrollEl.scrollHeight;
        if (height === lastHeight) {
          stableFrames += 1;
        } else {
          lastHeight = height;
          stableFrames = 0;
        }
        const departed = scrollEl.scrollTop > LOAD_OLDER_HISTORY_THRESHOLD_PX;
        const timedOut = performance.now() - startedAt >= OLDER_HISTORY_LAYOUT_SETTLE_TIMEOUT_MS;
        if ((stableFrames >= OLDER_HISTORY_SETTLE_STABLE_FRAMES && departed) || timedOut) {
          resolve();
          return;
        }
        pendingOlderHistorySettleFrame = requestAnimationFrame(step);
      };
      pendingOlderHistorySettleFrame = requestAnimationFrame(step);
    });
  }

  function releaseOlderHistoryRequestGate(options: { keepCooldown?: boolean } = {}) {
    clearOlderHistoryReleaseTimer();
    // 冷却只在真正结束一段补载后保留残余：加载往往快于 1s，归零等于没有冷却。
    if (!options.keepCooldown) {
      olderHistoryCooldownUntil = 0;
    }
    olderHistoryRequestPending.value = false;
    olderHistoryPrependScrollActive.value = false;
    olderHistoryDepartureRequired.value = false;
    olderHistoryUserIntentSinceRelease.value = false;
    if (olderHistoryCorrectionAllowed) {
      olderHistoryCorrectionAllowed.value = false;
    }
  }

  function armOlderHistoryRequestGate() {
    clearOlderHistoryReleaseTimer();
    olderHistoryRequestPending.value = true;
    olderHistoryPrependScrollActive.value = true;
    if (olderHistoryCorrectionAllowed) {
      olderHistoryCorrectionAllowed.value = true;
    }
    olderHistoryCooldownUntil = Date.now() + OLDER_HISTORY_MAX_COOLDOWN_MS;
    pendingOlderHistoryReleaseTimer = window.setTimeout(() => {
      pendingOlderHistoryReleaseTimer = 0;
      if (props.loadingOlderHistory.value) return;
      releaseOlderHistoryRequestGate();
      scheduleSettledOlderHistoryCheck();
    }, OLDER_HISTORY_MAX_COOLDOWN_MS);
  }

  function armProgrammaticScrollPaginationSuppression() {
    suppressOlderHistoryPaginationOnce.value = true;
    if (pendingProgrammaticScrollPaginationResetFrame) {
      cancelAnimationFrame(pendingProgrammaticScrollPaginationResetFrame);
      pendingProgrammaticScrollPaginationResetFrame = 0;
    }
    pendingProgrammaticScrollPaginationResetFrame = requestAnimationFrame(() => {
      pendingProgrammaticScrollPaginationResetFrame = requestAnimationFrame(() => {
        suppressOlderHistoryPaginationOnce.value = false;
        pendingProgrammaticScrollPaginationResetFrame = 0;
      });
    });
  }

  function maybeRequestOlderHistory() {
    const scrollEl = scrollContainer.value;
    if (!scrollEl) return;
    if (!props.hasMoreHistory.value || props.loadingOlderHistory.value || olderHistoryRequestPending.value) return;
    if (scrollEl.scrollTop > LOAD_OLDER_HISTORY_THRESHOLD_PX) {
      // 已经离开过触发区：门禁解除，下次回到顶部可以正常加载。
      olderHistoryDepartureRequired.value = false;
      olderHistoryUserIntentSinceRelease.value = false;
      return;
    }
    // 还在顶部：上一次补载结束后必须等布局把它推开，或者用户自己再向上滚一次，
    // 否则同一位置的连续滚动事件会把它当成新的加载意图。
    if (olderHistoryDepartureRequired.value && !olderHistoryUserIntentSinceRelease.value) return;
    if (Date.now() < olderHistoryCooldownUntil) return;
    olderHistoryDepartureRequired.value = false;
    olderHistoryUserIntentSinceRelease.value = false;
    armOlderHistoryRequestGate();
    emit.loadOlderHistory();
  }

  function isNearOlderHistoryTriggerPoint() {
    const scrollEl = scrollContainer.value;
    return !!scrollEl && scrollEl.scrollTop <= LOAD_OLDER_HISTORY_THRESHOLD_PX;
  }

  function scheduleSettledOlderHistoryCheck() {
    if (pendingScrollSettleTimer) {
      window.clearTimeout(pendingScrollSettleTimer);
      pendingScrollSettleTimer = 0;
    }
    pendingScrollSettleTimer = window.setTimeout(() => {
      pendingScrollSettleTimer = 0;
      maybeRequestOlderHistory();
    }, SCROLL_SETTLE_DELAY_MS);
  }

  function shouldLockUpwardWheelInput(deltaY: number): boolean {
    if (deltaY >= 0) return false;
    if (!props.hasMoreHistory.value) return false;
    if (props.loadingOlderHistory.value || olderHistoryRequestPending.value) return true;
    const inCooldown = Date.now() < olderHistoryCooldownUntil;
    return isNearOlderHistoryTriggerPoint() && inCooldown;
  }

  function onConversationWheel(event: WheelEvent) {
    if (event.shiftKey) return;
    if (event.deltaY < 0) {
      // 用户真的在往上顶：这就是新的一次加载意图，即便布局还没把它推开。
      olderHistoryUserIntentSinceRelease.value = true;
      if (isNearOlderHistoryTriggerPoint()) {
        maybeRequestOlderHistory();
      }
    }
    if (!shouldLockUpwardWheelInput(event.deltaY)) return;
    event.preventDefault();
    event.stopPropagation();
  }

  function onConversationScroll() {
    onScroll({ suppressFollowIntent: olderHistoryPrependScrollActive.value });
    chatScrollbarRef.value?.updateThumb();
    if (suppressOlderHistoryPaginationOnce.value) {
      suppressOlderHistoryPaginationOnce.value = false;
      if (pendingProgrammaticScrollPaginationResetFrame) {
        cancelAnimationFrame(pendingProgrammaticScrollPaginationResetFrame);
        pendingProgrammaticScrollPaginationResetFrame = 0;
      }
    } else {
      scheduleSettledOlderHistoryCheck();
    }
  }

  function doScrollToBottom(behavior: "auto" | "smooth" = "auto") {
    armProgrammaticScrollPaginationSuppression();
    scheduleVirtualMeasure();
    void nextTick(async () => {
      await prepareBottomAlignmentLayout?.();
      resetConversationToBottom(behavior);
    });
  }

  function handleJumpToBottom(behavior: "auto" | "smooth" = "auto") {
    doScrollToBottom(behavior);
    if (props.chatting.value || props.conversationBusy.value || props.frozen.value) return;
    emit.jumpToConversationBottom();
  }

  // ==================== watchers ====================

  watch(
    () => String(props.activeConversationId.value || "").trim(),
    () => {
      chatScrollbarRef.value?.hide?.();
      releaseOlderHistoryRequestGate();
      armProgrammaticScrollPaginationSuppression();
      void prepareBottomAlignmentLayout?.();
    },
    { immediate: true },
  );

  watch(
    () => props.conversationScrollToBottomRequest.value,
    (nextValue, prevValue) => {
      if (!nextValue || nextValue === prevValue) return;
      probeChatScroll("滚动请求", { behavior: props.scrollToBottomBehavior.value, request: nextValue });
      if (props.scrollToBottomBehavior.value === "own_top") {
        armProgrammaticScrollPaginationSuppression();
        alignLatestOwnMessageToTop?.();
        return;
      }
      if (props.scrollToBottomBehavior.value === "follow") {
        // 切到正在流式的会话：视为「有滚到最下的意图」——解锁跟随并立即贴底，
        // 后续无限增长的流式内容由跟随机制持续顶在底部，不再等落库/超时补滚。
        armProgrammaticScrollPaginationSuppression();
        startFollowBottom?.();
        doScrollToBottom("auto");
        return;
      }
      if (props.scrollToBottomBehavior.value === "manual") {
        doScrollToBottom(resolveManualScrollToBottomBehavior?.() ?? "auto");
        return;
      }
      doScrollToBottom(props.scrollToBottomBehavior.value);
    },
    // 必须 immediate：侧面板（追问 / 队员）按会话 id 整棵重建，宿主在子视图挂载之前就
    // 把请求号推到 1 了。watch 不是 immediate 的话，等它建立时读到的初值已经是 1，
    // 之后不再变化，这一次落位请求就永远没人消费——表现是打开就停在最顶上。
    // 主会话的视图常驻，请求总是在 watch 建立之后才递增，所以只有侧面板会踩。
    //
    // flush: post 同样必要：pre 阶段 DOM 还是上一轮的，按它算 scrollHeight 会滚到旧高度。
    { immediate: true, flush: "post" },
  );

  watch(
    () => props.renderItems.value,
    () => {
      void nextTick(() => {
        chatScrollbarRef.value?.updateThumb();
      });
    },
  );

  watch(
    () => props.loadingOlderHistory.value,
    async (loading, wasLoading) => {
      if (loading || !wasLoading) return;
      await nextTick();
      const scrollEl = scrollContainer.value;
      if (scrollEl) {
        await waitPrependLayoutSettled(scrollEl);
      }
      chatScrollbarRef.value?.updateThumb();
      // 保留残余冷却，并且不在收尾自动排一次复检：
      // 正常前插后 virtua 会把视口推离顶部，用户再滚上来时会自然触发；
      // 自动复检只会在「布局还没修正」时把同一个位置打成第二次请求。
      releaseOlderHistoryRequestGate({ keepCooldown: true });
      olderHistoryDepartureRequired.value = true;
      olderHistoryUserIntentSinceRelease.value = false;
    },
  );

  onBeforeUnmount(() => {
    if (pendingProgrammaticScrollPaginationResetFrame) {
      cancelAnimationFrame(pendingProgrammaticScrollPaginationResetFrame);
      pendingProgrammaticScrollPaginationResetFrame = 0;
    }
    if (pendingScrollSettleTimer) {
      window.clearTimeout(pendingScrollSettleTimer);
      pendingScrollSettleTimer = 0;
    }
    clearOlderHistoryReleaseTimer();
    clearOlderHistorySettleFrame();
  });

  return {
    onConversationScroll,
    onConversationWheel,
    handleJumpToBottom,
    activeConversationChangedCleanup: () => {
      releaseOlderHistoryRequestGate();
    },
    armProgrammaticScrollPaginationSuppression,
  };
}
