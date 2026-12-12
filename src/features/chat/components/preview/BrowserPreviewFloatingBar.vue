<template>
  <!--
    底部悬浮操作条：绝对定位压在画布底部居中，不占布局高度。
    初始就显示（不再「有标注才出现」），右端可收起成一个小把手；
    进入捕获状态由父组件把 `captureActive` 置真，这里自动展开。

    八颗全常显，没有下拉：捕获 / 矩形 / 圆圈 / 文字 / 撤销 / 清空 / 收起 / 插入对话。
    窄档（334 面板宽）一行放不下，容器开 flex-wrap 折成两行、两行都居中——
    高度翻倍是接受的代价，换「所有动作一眼看得见、不用多点一层」。
  -->
  <div class="browser-preview-floating-bar pointer-events-none absolute inset-x-0 bottom-2 z-10 flex justify-center px-2">
    <div
      v-if="collapsed"
      class="pointer-events-auto"
    >
      <button
        type="button"
        class="btn btn-square h-8 w-8 min-h-8 border border-base-300 bg-base-100/95 shadow-md backdrop-blur"
        :title="t('chat.browserPreview.barExpand')"
        :aria-label="t('chat.browserPreview.barExpand')"
        :aria-expanded="false"
        @click="collapsed = false"
      >
        <AppIcon name="chevron-up" class="size-4" />
      </button>
    </div>
    <div
      v-else
      class="pointer-events-auto flex max-w-full flex-wrap items-center justify-center gap-0.5 rounded-box border border-base-300 bg-base-100/95 px-1 py-1 shadow-md backdrop-blur"
      role="toolbar"
      :aria-label="t('chat.browserPreview.barLabel')"
    >
      <!--
        工具按钮：当前模式给三个信号——底色 btn-active、图标取主题色 text-primary、
        形状三颗再把图标换成 check。不只靠颜色：色弱用户和浅色背景上都还有别的区分。
      -->
      <button
        type="button"
        class="btn btn-square h-8 w-8 min-h-8 shrink-0"
        :class="mode === 'pick' ? 'btn-active bar-tool-active' : 'btn-ghost'"
        :title="t(mode === 'pick' ? 'chat.browserPreview.captureExit' : 'chat.browserPreview.captureEnter')"
        :aria-label="t(mode === 'pick' ? 'chat.browserPreview.captureExit' : 'chat.browserPreview.captureEnter')"
        :aria-pressed="mode === 'pick' ? 'true' : 'false'"
        @click="emit('toggleCapture')"
      >
        <AppIcon name="cursor" class="size-4" :class="mode === 'pick' ? 'text-primary' : ''" />
      </button>
      <button
        type="button"
        class="btn btn-square h-8 w-8 min-h-8 shrink-0"
        :class="mode === 'rect' ? 'btn-active bar-tool-active' : 'btn-ghost'"
        :title="t('chat.browserPreview.toolRect')"
        :aria-label="t('chat.browserPreview.toolRect')"
        :aria-pressed="mode === 'rect' ? 'true' : 'false'"
        @click="toggleShape('rect')"
      >
        <AppIcon
          :name="mode === 'rect' ? 'check' : 'square'"
          class="size-4"
          :class="mode === 'rect' ? 'text-primary' : ''"
        />
      </button>
      <button
        type="button"
        class="btn btn-square h-8 w-8 min-h-8 shrink-0"
        :class="mode === 'ellipse' ? 'btn-active bar-tool-active' : 'btn-ghost'"
        :title="t('chat.browserPreview.toolEllipse')"
        :aria-label="t('chat.browserPreview.toolEllipse')"
        :aria-pressed="mode === 'ellipse' ? 'true' : 'false'"
        @click="toggleShape('ellipse')"
      >
        <AppIcon
          :name="mode === 'ellipse' ? 'check' : 'circle'"
          class="size-4"
          :class="mode === 'ellipse' ? 'text-primary' : ''"
        />
      </button>
      <button
        type="button"
        class="btn btn-square h-8 w-8 min-h-8 shrink-0"
        :class="mode === 'text' ? 'btn-active bar-tool-active' : 'btn-ghost'"
        :title="t('chat.browserPreview.toolText')"
        :aria-label="t('chat.browserPreview.toolText')"
        :aria-pressed="mode === 'text' ? 'true' : 'false'"
        @click="toggleShape('text')"
      >
        <AppIcon
          :name="mode === 'text' ? 'check' : 'text'"
          class="size-4"
          :class="mode === 'text' ? 'text-primary' : ''"
        />
      </button>
      <!--
        撤销 / 清空：曾经收在「更多」下拉里，现在常显——所有动作一眼看得见。
        撤销另挂 Ctrl+Z，但那不是唯一入口，不能拿快捷键当理由把按钮藏起来。
      -->
      <button
        type="button"
        class="btn btn-ghost btn-square h-8 w-8 min-h-8 shrink-0"
        :title="t('chat.browserPreview.undoAnnotationHint')"
        :aria-label="t('chat.browserPreview.undoAnnotation')"
        :disabled="annotationCount === 0"
        @click="emit('undo')"
      >
        <AppIcon name="undo" class="size-4" />
      </button>
      <button
        type="button"
        class="btn btn-ghost btn-square h-8 w-8 min-h-8 shrink-0"
        :title="t('chat.browserPreview.clearAnnotations')"
        :aria-label="t('chat.browserPreview.clearAnnotations')"
        :disabled="annotationCount === 0"
        @click="emit('clear')"
      >
        <AppIcon name="trash" class="size-4" />
      </button>
      <!-- 收起：收成右下角一个小把手，点它再展开。 -->
      <button
        type="button"
        class="btn btn-ghost btn-square h-8 w-8 min-h-8 shrink-0"
        :title="t('chat.browserPreview.barCollapse')"
        :aria-label="t('chat.browserPreview.barCollapse')"
        :aria-expanded="true"
        @click="collapsed = true"
      >
        <AppIcon name="chevron-down" class="size-4" />
      </button>
      <button
        type="button"
        class="btn h-8 min-h-8 shrink-0 gap-1 px-2 text-xs"
        :disabled="!canInsert || inserting || !ready"
        :title="t('chat.browserPreview.insertToChat')"
        @click="emit('insert')"
      >
        <AppIcon name="send" class="size-4" />
        <span>{{ t("chat.browserPreview.insertToChat") }}</span>
      </button>
    </div>
  </div>
</template>

<script setup lang="ts">
/**
 * 底部悬浮操作条。只管工具切换与自身的收起状态，不碰会话与标注数据。
 *
 * 模式不在这里存一份：高亮完全由父组件传下来的 `mode` 派生，
 * 两处各存一份的时候它们迟早会对不上（点一下就高亮，另一处还是旧值）。
 *
 * 收起状态归用户所有：进捕获状态时强制展开（人马上要圈东西，操作得在手边），
 * 退出捕获不强制收起——用户刚收起过，再被程序打开一次会很烦。
 */
import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import type { BrowserInteractionMode } from "../../composables/use-browser-preview";

const props = defineProps<{
  annotationCount: number;
  canInsert: boolean;
  inserting: boolean;
  ready: boolean;
  /** 父组件当前是否处于捕获元素状态。 */
  captureActive: boolean;
  /** 当前手势模式，只用于高亮，bar 不往里写。 */
  mode: BrowserInteractionMode;
}>();

const emit = defineEmits<{
  (e: "undo"): void;
  (e: "clear"): void;
  (e: "insert"): void;
  (e: "toggleCapture"): void;
  (e: "mode", mode: BrowserInteractionMode): void;
}>();

const { t } = useI18n();

/** 初始就显示，不是「有标注才出现」。 */
const collapsed = ref(false);

/** 再点一次已选中的工具 = 收起工具、回到普通点击。 */
function toggleShape(shape: "rect" | "ellipse" | "text"): void {
  emit("mode", props.mode === shape ? "touch" : shape);
}

/**
 * 撤销的键盘入口。挂在 window 的 keydown 上：
 * 画布里的 img 本身不可聚焦，键盘事件没有任何可以挂的天然宿主，
 * 所以用「焦点不在可编辑元素里」当门槛——在输入框里按 Ctrl+Z 仍然是输入框自己的撤销。
 * 只有撤销有快捷键；清空与收起的误触代价太大，不给。
 */
function handleKeydown(event: KeyboardEvent): void {
  if (!(event.ctrlKey || event.metaKey) || event.shiftKey) return;
  if (event.key !== "z" && event.key !== "Z") return;
  const target = event.target as HTMLElement | null;
  const tag = target?.tagName?.toLowerCase() ?? "";
  if (tag === "input" || tag === "textarea" || tag === "select") return;
  if (target?.isContentEditable) return;
  if (props.annotationCount === 0) return;
  event.preventDefault();
  emit("undo");
}

watch(
  () => props.captureActive,
  (active) => {
    if (active) collapsed.value = false;
  },
);

onMounted(() => {
  window.addEventListener("keydown", handleKeydown);
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", handleKeydown);
});
</script>

<style scoped>
/*
  激活态叠一层主题色：`btn-active` 那层灰底保留（它是「按下」的底），
  主题色以 15% 铺在它上面。不能直接写 utilities 的 `bg-primary/15`——它会覆盖
  `background-color` 而不是叠加，灰底就没了；所以用伪元素做真正的叠层。
  ::before 在图标之前绘制，图标压在它上面，图标颜色不受影响。
*/
.bar-tool-active {
  position: relative;
}

.bar-tool-active::before {
  content: "";
  position: absolute;
  inset: 0;
  border-radius: inherit;
  background: color-mix(in oklab, var(--color-primary) 15%, transparent);
  pointer-events: none;
}
</style>
