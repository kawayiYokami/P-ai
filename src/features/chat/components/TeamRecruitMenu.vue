<template>
  <!--
    队员栏标签条末尾的加号：点开是「可招募的智能体」列表，点一项就直接招募成队员。
    浮层用 EcallDropdown 的 teleport 模式——标签条在右栏顶部、祖先有 overflow 裁剪，
    绝对定位面板会被切掉，只有脱离文档流按视口定位才稳。
  -->
  <EcallDropdown
    v-model="open"
    teleport
    placement="bottom"
    :match-trigger-width="false"
    root-class="w-auto min-w-0 shrink-0"
    panel-class="w-60"
  >
    <template #trigger="{ toggle }">
      <HoverTip :text="t('chat.teamMember.recruitHint')">
        <button
          type="button"
          class="btn btn-ghost btn-sm btn-circle"
          data-team-recruit-trigger
          :aria-label="t('chat.teamMember.recruitHint')"
          @click="toggle"
        >
          <AppIcon name="plus" class="size-4" />
        </button>
      </HoverTip>
    </template>
    <template #default>
      <!--
        高度上限取「面板可用高度 - 表头」，不是写死的：面板由 floating-ui 按视口求交裁高，
        这里跟着它缩，短视口下列表自己在内部滚，不会被面板的 overflow-hidden 切掉半行。
      -->
      <div
        class="flex flex-col"
        style="max-height: min(16rem, calc(var(--ecall-dropdown-available-height, 20rem) - 2.25rem))"
      >
        <div class="flex shrink-0 items-center gap-2 border-b border-base-300 px-2.5 py-1.5">
          <span class="min-w-0 flex-1 truncate text-xs font-medium text-base-content/60">
            {{ t("chat.teamMember.recruitTitle") }}
          </span>
          <AppLoading v-if="busy" size="xs" class="shrink-0 text-base-content/60" :label="t('chat.teamMember.recruitBusy')" />
        </div>
        <!--
          失败不当成静默：错误原样摊在列表上方，列表保持可点，用户不需要重新打开面板就能再试一次。
        -->
        <div
          v-if="errorText"
          class="shrink-0 whitespace-pre-line border-b border-error/20 bg-error/10 px-2.5 py-1.5 text-xs leading-relaxed text-error"
          role="alert"
        >{{ errorText }}</div>
        <OverlayScrollArea
          v-if="candidates.length"
          class="min-h-0 flex-1"
          scroller-class="ecall-recruit-menu-scroller"
        >
          <div class="flex flex-col gap-0.5 p-1">
            <button
              v-for="option in candidates"
              :key="option.agentId"
              type="button"
              class="flex h-8 min-w-0 items-center gap-2 rounded-field px-1.5 text-left transition-colors hover:bg-base-200/60 disabled:cursor-not-allowed disabled:opacity-50"
              :data-team-recruit-agent="option.agentId"
              :disabled="busy"
              @click="recruit(option.agentId)"
            >
              <!-- 头像三级兜底与队员磁贴同一套：缓存头像 → 名字首字 → 图标 -->
              <span class="flex w-5 shrink-0 items-center justify-center">
                <img
                  v-if="avatarUrl(option)"
                  :src="avatarUrl(option)"
                  :alt="option.agentName"
                  class="h-5 w-5 rounded-full object-cover"
                />
                <span
                  v-else-if="agentInitials(option.agentName)"
                  class="flex h-5 w-5 items-center justify-center rounded-full bg-primary/80 text-micro font-semibold text-primary-content"
                >{{ agentInitials(option.agentName) }}</span>
                <span
                  v-else
                  class="flex h-5 w-5 items-center justify-center rounded-full bg-base-200 text-base-content/50"
                >
                  <AppIcon name="user-round" class="h-3 w-3" aria-hidden="true" />
                </span>
              </span>
              <span class="min-w-0 flex-1 truncate text-sm text-base-content/85">{{ option.agentName }}</span>
            </button>
          </div>
        </OverlayScrollArea>
        <div v-else class="px-2.5 py-3 text-center text-xs text-base-content/50">
          {{ t("chat.teamMember.recruitEmpty") }}
        </div>
      </div>
    </template>
  </EcallDropdown>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../shared/components/AppIcon.vue";
import AppLoading from "../../shared/components/AppLoading.vue";
import EcallDropdown from "../../shared/components/EcallDropdown.vue";
import HoverTip from "../../shared/components/HoverTip.vue";
import OverlayScrollArea from "../../shared/components/OverlayScrollArea.vue";
import type { AgentPersonaOption } from "../../shared/agent-persona-options";

const props = withDefaults(defineProps<{
  /** 可招募的智能体来源：与新建会话同一个列表 */
  options?: AgentPersonaOption[];
  /** 队长本人：当前会话绑定的智能体，下拉里排掉（后端也拒绝招自己） */
  leaderAgentId?: string;
  avatarUrlMap?: Record<string, string>;
  busy?: boolean;
  /** 招募失败的原因，原样摊在列表上方；非空时面板保持打开，可直接重试 */
  errorText?: string;
}>(), {
  options: () => [],
  leaderAgentId: "",
  avatarUrlMap: () => ({}),
  busy: false,
  errorText: "",
});

const emit = defineEmits<{
  (e: "recruit", agentId: string): void;
}>();

const { t } = useI18n();
const open = ref(false);

/**
 * 可招募名单：只排队长本人。
 * 同一人格可多名在队（后端按全队编号区分），所以这里不按「已在队」去重——
 * 那会把「再招一个莫娜」这条正经用法挡在门外。
 */
const candidates = computed(() => {
  const leader = String(props.leaderAgentId || "").trim();
  return (Array.isArray(props.options) ? props.options : []).filter((option) => {
    const agentId = String(option.agentId || "").trim();
    if (!agentId || option.unavailable) return false;
    return agentId !== leader;
  });
});

function avatarUrl(option: AgentPersonaOption): string {
  const agentId = String(option.agentId || "").trim();
  if (!agentId) return "";
  return String(props.avatarUrlMap?.[agentId] || "").trim();
}

/** 与队员磁贴、招募区同一套首字规则：英文取前两位大写，中文取首字 */
function agentInitials(name: string): string {
  const text = String(name || "").trim();
  if (!text) return "";
  const firstTwo = text.slice(0, 2);
  if (/^[A-Za-z]{2}/.test(firstTwo)) return firstTwo.toUpperCase();
  return text.charAt(0).toUpperCase();
}

function recruit(agentId: string) {
  const id = String(agentId || "").trim();
  if (!id || props.busy) return;
  emit("recruit", id);
}

/**
 * 招募成功才收起面板：忙碌结束后仍然带着错误，说明这次没成，面板留着让人直接重试。
 */
watch(
  () => props.busy,
  (now, before) => {
    if (!before || now) return;
    if (String(props.errorText || "").trim()) return;
    open.value = false;
  },
);
</script>

<style scoped>
/* 滚动区要自己撑满面板给的高度，否则列表按内容长度涨、外层再裁它 */
:deep(.ecall-recruit-menu-scroller) {
  height: 100%;
}
</style>
