<template>
  <!--
    地址栏两件：导航三键 + URL 显示。顶部只留一条，所以这里不再自带外框、内边距和底边线，
    这几项由 `BrowserPreviewPanel` 的工具条统一排布；本组件的根节点直接成为那条 flex 的子项。
    这一层只发事件，不发命令。
  -->
  <!--
    窄档三颗一起收：刷新和前进后退是一组，不做逐颗的优先级阶梯，也不留半透明占位。
    收起后地址输入还在，页面仍可用——只是地址栏是只读的，导航靠页内操作与工具抽屉。
  -->
  <template v-if="!narrowNav">
    <button
      type="button"
      class="btn btn-ghost btn-square h-8 w-8 min-h-8 shrink-0"
      :title="t('chat.browserPreview.goBack')"
      :aria-label="t('chat.browserPreview.goBack')"
      :disabled="busy || !ready"
      @click="emit('back')"
    >
      <AppIcon name="arrow-left" class="size-4" />
    </button>
    <button
      type="button"
      class="btn btn-ghost btn-square h-8 w-8 min-h-8 shrink-0"
      :title="t('chat.browserPreview.goForward')"
      :aria-label="t('chat.browserPreview.goForward')"
      :disabled="busy || !ready"
      @click="emit('forward')"
    >
      <AppIcon name="arrow-right" class="size-4" />
    </button>
    <button
      type="button"
      class="btn btn-ghost btn-square h-8 w-8 min-h-8 shrink-0"
      :title="t('chat.browserPreview.reload')"
      :aria-label="t('chat.browserPreview.reload')"
      :disabled="busy || !ready"
      @click="emit('reload')"
    >
      <AppIcon name="rotate-cw" class="size-4" />
    </button>
  </template>
  <!--
    只读，不是 disabled：disabled 会灰掉、不能聚焦、选不中；只读只挡输入，
    地址还能聚焦、全选、复制走。`:value` 单向绑定，输入框永远显示上层给的地址。

    外观按现代浏览器地址栏的做法：靠底色划出可输入区域，不靠描边。
    平时 `bg-base-200`，聚焦深一档（`bg-base-300`），全程无边框、无描边。

    `.input` 这个 class 必须留着：项目 `style.css` 的焦点描边覆盖只认
    `.input/.textarea/.select/.btn/.menu a/[tabindex]`，去掉它就匹配不到，
    键盘聚焦时会露出浏览器默认的粗黑描边（实测 outline: 1px auto rgb(0,0,0)）。
    它自带的边框与白底由 `border-0 bg-base-200` 覆盖掉，视觉上是扁的。

    圆角这里破例用 `rounded-lg`（8px）而不是全局的 `rounded-field`（`--radius-field: 1rem`）：
    16px 半径配 200×40 的长条，两端会变成半圆、整条看着像胶囊；那个 token 是给方钮这类
    接近正方形的控件定的，套到长条上比例就过了。不是漏改，别再改回 `rounded-field`。
  -->
  <input
    :value="url"
    type="text"
    readonly
    class="input h-8 min-w-0 flex-1 rounded-lg border-0 bg-base-200 px-2 font-mono text-caption transition-colors focus:bg-base-300"
    :class="statusClass"
    :placeholder="t('chat.browserPreview.addressPlaceholder')"
    :aria-label="t('chat.browserPreview.addressLabel')"
    :title="url"
    spellcheck="false"
    autocomplete="off"
  />
</template>

<script setup lang="ts">
/**
 * 地址栏。这里不调任何命令，也不判断「能不能后退」——历史深度后端没给，
 * 前端自记一份会和页面内点击跳转脱钩，按钮就会「可点却没反应」。
 * 所以只按「有没有画面 / 是否正在导航」禁用，实际结果由上层回填。
 *
 * 输入框只读：显示的是**上层给的 url**（后端返回的那个），不是用户敲进去的原文。
 * 地址栏不再承担导航入口，所以没有本地草稿、没有编辑态、没有回车提交——
 * 那些在只读之后全是死代码。
 */
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";

const props = defineProps<{
  /** 后端最后一次返回的地址。 */
  url: string;
  /** 正在导航：按钮一律禁用。 */
  busy: boolean;
  /** 有没有画面。没有画面时三颗导航键不可点。 */
  ready: boolean;
  /** 导航失败的原因；空串表示没问题。 */
  errorText: string;
  /** 窄档：面板宽不够时整组收起返回/前进/刷新，只留地址显示。 */
  narrowNav: boolean;
}>();

const emit = defineEmits<{
  (e: "back"): void;
  (e: "forward"): void;
  (e: "reload"): void;
}>();

const { t } = useI18n();

const statusClass = computed(() => (props.errorText ? "text-error" : ""));
</script>
