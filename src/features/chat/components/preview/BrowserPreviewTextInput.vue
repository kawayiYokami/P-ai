<template>
  <!--
    落点上的文字输入框。单行、自动聚焦，回车确认、Esc 取消、失焦也确认。
    失焦即确认是有意的：用户点别处多半是「就这样吧」，此时丢掉刚敲的字最恼人；
    真敲错了还能用底栏的撤销拿掉。
  -->
  <input
    ref="inputRef"
    v-model="value"
    type="text"
    class="browser-preview-text-input absolute z-20 rounded-box border border-base-300 bg-base-100 px-2 py-1 shadow-md outline-none"
    :style="inputStyle"
    :aria-label="t('chat.browserPreview.textInputLabel')"
    :placeholder="t('chat.browserPreview.textInputPlaceholder')"
    @keydown.enter.prevent="confirm"
    @keydown.esc.prevent="cancel"
    @blur="confirm"
  />
</template>

<script setup lang="ts">
/**
 * 标注用的文字输入框。
 *
 * 为什么不塞进 `BrowserPreviewOverlay`：那层是 `pointer-events: none` 的纯展示层，
 * 输入框需要真实焦点与键盘事件，放进去要么破坏该层契约，要么得给它开洞。
 * 位置由 stage 算好以像素传进来，这里不碰任何比例换算。
 *
 * 事件都要带上 `draftId`：输入框会被复用，用户点第二个位置时这个旧框会先失焦发出
 * `confirm`，父组件要靠版本号认出这是上一份草稿的迟到结算，不能落到新落点上。
 */
import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";

const props = defineProps<{
  /** 相对 stage 左上角的像素位置，由 stage 按图片盒子算好。 */
  left: number;
  top: number;
  /** 这份草稿的版本号，结算时原样回传。 */
  draftId: string;
  /** 字号跟着画面比例缩放，敲的时候大致等于它落上去之后的大小。 */
  fontSize: number;
}>();

const emit = defineEmits<{
  (e: "confirm", payload: { draftId: string; text: string }): void;
  (e: "cancel", payload: { draftId: string }): void;
}>();

const { t } = useI18n();

const inputRef = ref<HTMLInputElement | null>(null);
const value = ref("");
/** 只能结算一次：Esc 之后紧跟着的 blur 不该再确认一遍。 */
let settled = false;

const inputStyle = computed(() => ({
  left: `${props.left}px`,
  top: `${props.top}px`,
  width: "200px",
  fontSize: `${Math.max(11, props.fontSize)}px`,
}));

function confirm(): void {
  if (settled) return;
  settled = true;
  emit("confirm", { draftId: props.draftId, text: value.value });
}

function cancel(): void {
  if (settled) return;
  settled = true;
  emit("cancel", { draftId: props.draftId });
}

onMounted(() => {
  inputRef.value?.focus();
});
</script>

<style scoped>
.browser-preview-text-input {
  /* 贴着落点左上角长出去，与合成图里文字左上角的位置一致 */
  transform: translate(0, -1px);
}
</style>
