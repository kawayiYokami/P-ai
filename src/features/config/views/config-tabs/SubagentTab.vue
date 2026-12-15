<template>
  <SettingsPageShell area="team" :breadcrumb="subagentBreadcrumb">
    <template #actions>
      <div class="flex shrink-0 items-center gap-1.5 sm:gap-2">
        <!-- 放弃修改：回到上次保存的草稿 -->
        <button
          v-if="personaDirty"
          class="btn btn-md btn-ghost gap-1.5 text-base-content/70 hover:text-base-content"
          type="button"
          :disabled="personaSaving"
          :title="t('config.persona.restoreDraft')"
          @click="$emit('resetPersonas')"
        >
          <AppIcon name="rotate-ccw" class="h-4 w-4" />
          <span class="hidden sm:inline">{{ t("config.persona.restoreDraft") }}</span>
        </button>

        <button
          class="btn btn-md btn-ghost gap-1.5"
          :class="personaDirty ? 'btn-primary shadow-sm' : 'bg-base-100'"
          type="button"
          :disabled="!personaDirty || personaSaving"
          :title="personaSaving ? t('config.persona.saving') : personaDirty ? t('common.save') : t('status.personaSaved')"
          @click="$emit('savePersonas')"
        >
          <span v-if="personaSaving" class="loading loading-spinner loading-xs"></span>
          <AppIcon name="save" v-else class="h-4 w-4" />
          <span>{{ personaSaving ? t("config.persona.saving") : t("common.save") }}</span>
        </button>
      </div>
    </template>

    <div class="flex flex-col gap-3">
      <div v-if="subagents.length === 0" class="card border border-dashed border-base-300 bg-base-100 py-12">
        <div class="card-body items-center justify-center text-center">
          <AppIcon name="user" class="h-10 w-10 text-base-content/45" />
          <h3 class="text-sm font-medium opacity-70">{{ t("config.subagent.empty") }}</h3>
        </div>
      </div>

      <!-- 与人格页同一套自动列宽网格，卡片尺寸才对得齐 -->
      <div v-else class="config-grid-auto-sm">
        <div
          v-for="agent in subagents"
          :key="agent.id"
          class="flex flex-col justify-between gap-3 rounded-box border border-base-300 bg-base-100 p-4 transition-all"
        >
          <!-- 头部：头像 + 名字 -->
          <div class="flex items-center gap-2.5 min-w-0">
            <button
              type="button"
              class="avatar group relative flex h-10 w-10 shrink-0 cursor-pointer overflow-hidden rounded-full ring-1 ring-base-200 transition-all hover:ring-primary/50 sm:h-11 sm:w-11"
              :disabled="avatarSaving"
              :title="avatarSaving ? t('config.persona.avatarSaving') : t('config.persona.editAvatar')"
              @click="$emit('openAvatarEditor', { agentId: agent.id })"
            >
              <img
                v-if="resolveAvatarUrl(agent)"
                :src="resolveAvatarUrl(agent)"
                :alt="agent.name"
                class="h-full w-full object-cover"
              />
              <span
                v-else
                class="flex h-full w-full items-center justify-center bg-primary/10 text-sm font-bold text-primary"
              >
                {{ avatarInitial(agent.name) }}
              </span>
              <span class="absolute inset-0 flex items-center justify-center bg-black/35 opacity-0 transition-opacity group-hover:opacity-100">
                <AppIcon name="camera" class="size-4 text-white" />
              </span>
            </button>

            <input
              v-model="agent.name"
              type="text"
              class="input input-sm h-9 min-w-0 flex-1 px-2.5 text-sm font-semibold input-bordered focus:border-primary"
              :placeholder="t('config.persona.name')"
              :aria-label="t('config.subagent.nameLabel')"
            />

            <!-- 右上角同一处：内置挂标记，草稿挂草稿；自建的都能删 -->
            <div class="flex shrink-0 items-center gap-1">
              <span v-if="isBuiltInSubagent(agent)" class="badge badge-neutral badge-xs text-caption">
                {{ t("config.subagent.builtIn") }}
              </span>
              <span v-else-if="isDraftSubagent(agent)" class="badge badge-ghost badge-xs text-caption">
                {{ t("config.subagent.draft") }}
              </span>
              <button
                v-if="!isBuiltInSubagent(agent)"
                type="button"
                class="btn btn-ghost btn-xs h-6 w-6 min-h-6 px-0 text-base-content/75 hover:bg-error/10 hover:text-error"
                :title="t('config.persona.remove')"
                @click="$emit('removeSubagent', agent.id)"
              >
                <AppIcon name="trash" class="size-4" />
              </button>
            </div>
          </div>

          <!-- 中部：它能做什么。内置展示代码固定的职责摘要；自建这段就是它的提示词 -->
          <p
            v-if="isBuiltInSubagent(agent)"
            class="min-h-[2.25rem] text-xs leading-relaxed text-base-content/65 line-clamp-2 break-words"
          >
            {{ agent.summary?.trim() || t("config.subagent.noDescription") }}
          </p>
          <textarea
            v-else
            v-model="agent.systemPrompt"
            rows="2"
            class="textarea w-full resize-none textarea-bordered text-xs leading-relaxed"
            :placeholder="t('config.subagent.describePlaceholder')"
          ></textarea>

          <!-- 底部：缺省模型，三档合在同一个下拉里 -->
          <ApiConfigPicker
            variant="field"
            size="sm"
            :model-value="modelId(agent)"
            :api-providers="apiProviders"
            :extra-options="modelExtraOptions"
            :disabled="personaSaving"
            @update:model-value="(value) => writeModel(agent, value)"
          />
        </div>

        <button
          type="button"
          class="flex flex-col items-center justify-center gap-1.5 rounded-box border border-dashed border-base-300 bg-base-100 p-4 text-base-content/50 transition-all hover:border-primary/50 hover:text-primary"
          @click="$emit('addSubagent')"
        >
          <AppIcon name="plus" class="size-4" />
          <span class="text-xs">{{ t("config.subagent.add") }}</span>
        </button>
      </div>
    </div>
  </SettingsPageShell>
</template>

<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import type { ApiProviderConfigItem, PersonaProfile } from "../../../../types/app";
import SettingsPageShell from "../../components/SettingsPageShell.vue";
import ApiConfigPicker from "../../components/ApiConfigPicker.vue";
import type { SettingsBreadcrumbItem } from "../../components/settings-breadcrumb-types";
import {
  DELEGATE_MODEL_ROLE_QUICK,
  DELEGATE_MODEL_ROLE_SESSION,
  delegateModelRawIdOf,
} from "../../utils/persona-delegate-model";

/**
 * 子智能体设置页：每张卡只有名字、描述与缺省模型，与人格页同一套网格。
 *
 * 内置三个的提示词、记忆、注入顺序与权限由后端闸门锁死，卡片上只做只读预览，
 * 用户可改的只有名字、头像与缺省模型。自建的子智能体提示词可以自由写，
 * 名字或描述还空着时是草稿态，不能被委派。
 */
const props = withDefaults(defineProps<{
  personas: PersonaProfile[];
  personaAvatarUrlMap?: Record<string, string>;
  apiProviders?: ApiProviderConfigItem[];
  avatarSaving?: boolean;
  personaSaving?: boolean;
  personaDirty?: boolean;
}>(), {
  personaAvatarUrlMap: () => ({}),
  apiProviders: () => [],
  avatarSaving: false,
  personaSaving: false,
  personaDirty: false,
});

defineEmits<{
  (e: "openAvatarEditor", value: { agentId: string }): void;
  (e: "resetPersonas"): void;
  (e: "savePersonas"): void;
  (e: "addSubagent"): void;
  (e: "removeSubagent", agentId: string): void;
}>();

const { t } = useI18n();

/**
 * 内置子智能体按 id 固定顺序排列。
 *
 * 只认 id：显示名用户可以改（worker / reviewer / explore 只是出厂显示名），
 * 按名字匹配会在用户改过一次名字后失效。
 */
const SUBAGENT_ORDER: readonly string[] = ["deputy-agent", "reviewer", "explore-agent"];

function subagentRank(id: string): number {
  const index = SUBAGENT_ORDER.indexOf(id);
  return index < 0 ? SUBAGENT_ORDER.length : index;
}

/** 内置的那三个：提示词由后端闸门锁死，页面上只读展示它「能做什么」的职责摘要。 */
function isBuiltInSubagent(agent: PersonaProfile): boolean {
  return SUBAGENT_ORDER.includes(agent.id);
}

/**
 * 草稿态：名字或职责还空着。
 *
 * 这样的一条还不能被委派——后端按「名字与职责都非空」筛可委托目标，
 * 这里只是把同一判据画出来，让用户知道它还差什么。
 */
function isDraftSubagent(agent: PersonaProfile): boolean {
  return !agent.name.trim() || !agent.systemPrompt.trim();
}

const subagents = computed(() =>
  props.personas
    .filter((persona) => persona.isSubagent === true)
    .sort((a, b) => subagentRank(a.id) - subagentRank(b.id)),
);

const subagentBreadcrumb = computed<SettingsBreadcrumbItem[]>(() => [
  { label: t("config.tabs.subagent") },
]);

/**
 * 「跟随会话 / 快速」与具体模型合在同一个下拉里，三档一眼可选。
 *
 * 哨兵值与能力页共用 `persona-delegate-model`：两处各写一遍，改一处漏一处就会读出错误选中项。
 */
const modelExtraOptions = computed(() => [
  { id: DELEGATE_MODEL_ROLE_SESSION, label: t("config.persona.delegateModelFollowSession") },
  { id: DELEGATE_MODEL_ROLE_QUICK, label: t("config.persona.delegateModelQuick") },
]);

/** 当前值：未配置时落在「跟随会话」，与后端语义一致。 */
function modelId(agent: PersonaProfile): string {
  return delegateModelRawIdOf(agent.apiConfigIds) || DELEGATE_MODEL_ROLE_SESSION;
}

function writeModel(agent: PersonaProfile, value: string) {
  const trimmed = String(value || "").trim();
  agent.apiConfigIds = trimmed ? [trimmed] : [];
}

function resolveAvatarUrl(agent: PersonaProfile): string {
  return props.personaAvatarUrlMap?.[agent.id] || "";
}

function avatarInitial(name: string): string {
  const text = (name || "").trim();
  if (!text) return "?";
  return text[0].toUpperCase();
}
</script>
