<template>
  <!--
    待发送队列 demo：喂 mock 队列事件，渲染的是真实 InputPanelQueue。
    撤回/引导/挂起的回调只记次数不发请求；折叠/展开是组件本地状态，照常可点。
  -->
  <div
    class="relative flex flex-col overflow-hidden rounded-box border border-base-300 bg-base-100"
    :style="{ width: `min(${demoWidth}px, 100%)` }"
    data-queue-demo
  >
    <div class="flex flex-wrap items-center gap-3 border-b border-base-300 px-3 py-2 text-xs">
      <label class="flex items-center gap-1">
        宽度
        <select v-model.number="demoWidth" class="select select-bordered select-xs">
          <option :value="390">390</option>
          <option :value="618">618</option>
          <option :value="1280">1280</option>
        </select>
      </label>
      <label class="flex items-center gap-1">
        状态
        <select v-model="demoState" class="select select-bordered select-xs">
          <option value="mixed">混合（引导+正常+挂起，共 5 条）</option>
          <option value="allHeld">全部挂起</option>
          <option value="single">单条</option>
        </select>
      </label>
    </div>

    <div class="p-2">
      <InputPanelQueue
        :queue-events="demoEvents"
        user-persona-name="红豆"
        executor-name="桑多涅"
        session-state="assistant_streaming"
        @recall-to-input="recordAction('recall')"
        @mark-guided="recordAction('guide')"
        @set-held="recordAction('held')"
        @move-queue-event="recordAction('move')"
      />
    </div>

    <p class="border-t border-base-300 px-3 py-2 text-xs text-base-content/50">
      数据说明：队列事件为 mock，撤回/引导/挂起/调序只记次数（当前 {{ actionCount }} 次），不回填输入框、不改后端状态。
      折叠/展开与全部挂起按钮是真实组件行为：全部挂起只发事件、mock 数据不变，所以状态看起来不会变。
      拖拽与「上移」只发调序事件；顺序要等真后端快照回来才变，demo 里顺序不会动。
    </p>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import InputPanelQueue from "./InputPanelQueue.vue";
import type { ChatQueueEvent } from "../../composables/use-chat-queue";

const demoWidth = ref(618);
const demoState = ref<"mixed" | "allHeld" | "single">("mixed");
const actionCount = ref(0);

function demoEvent(overrides: Partial<ChatQueueEvent>): ChatQueueEvent {
  return {
    id: "demo-1",
    source: "user",
    queueMode: "normal",
    createdAt: "2026-12-12T10:00:00+08:00",
    messagePreview: "排队中的消息",
    conversationId: "demo-conversation",
    ...overrides,
  };
}

const demoEvents = computed<ChatQueueEvent[]>(() => {
  if (demoState.value === "single") {
    return [demoEvent({ id: "demo-single", messagePreview: "顺便检查一下接口超时重试的边界条件，确认幂等键不会重复扣款" })];
  }
  if (demoState.value === "allHeld") {
    return [
      demoEvent({ id: "demo-h1", messagePreview: "这条先压住，等评审结论出来再发", createdAt: "2026-12-12T10:00:00+08:00", held: true }),
      demoEvent({ id: "demo-h2", messagePreview: "附件清单整理完再一起发过去", createdAt: "2026-12-12T10:01:00+08:00", held: true }),
    ];
  }
  return [
    demoEvent({ id: "demo-g1", messagePreview: "先停一下，这个方向不对，改走另一条链路", queueMode: "guided", createdAt: "2026-12-12T10:04:00+08:00" }),
    demoEvent({ id: "demo-n1", messagePreview: "第一条正常排队消息，完成后会自动依次发送", createdAt: "2026-12-12T10:00:00+08:00" }),
    demoEvent({ id: "demo-n2", messagePreview: "第二条：生成完后输出一份简短的改动对比清单，逐项对一下数值", createdAt: "2026-12-12T10:01:00+08:00" }),
    demoEvent({ id: "demo-n3", messagePreview: "第三条：把测试用例也一并补全，覆盖折叠态和全部挂起的路径", createdAt: "2026-12-12T10:02:00+08:00" }),
    demoEvent({ id: "demo-h1", messagePreview: "这条暂时挂起，等确认后再恢复发送", createdAt: "2026-12-12T10:03:00+08:00", held: true }),
  ];
});

/** mock 回调：只计数，让 demo 页能看出按钮确实接住了事件。 */
function recordAction(_kind: string): void {
  actionCount.value += 1;
}
</script>
