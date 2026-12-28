<template>
  <SettingsPageShell :breadcrumb="breadcrumb">
    <template #actions>
      <div class="flex shrink-0 items-center gap-1.5 sm:gap-2">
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
          :disabled="!persona || !personaDirty || personaSaving"
          :title="personaSaving ? t('config.persona.saving') : personaDirty ? t('common.save') : t('status.personaSaved')"
          @click="$emit('savePersonas')"
        >
          <span v-if="personaSaving" class="loading loading-spinner loading-xs"></span>
          <AppIcon v-else name="save" class="h-4 w-4" />
          <span>{{ personaSaving ? t("config.persona.saving") : t("common.save") }}</span>
        </button>
      </div>
    </template>

    <div v-if="persona" class="mx-auto grid w-full max-w-2xl gap-5">
      <!-- 个人名片：头像 + 内联称呼 + 关于我 -->
      <article class="overflow-hidden rounded-3xl border border-base-300/80 bg-base-100 shadow-sm">
        <!-- 顶部柔和背景带 + 身份信息 -->
        <div class="bg-gradient-to-br from-primary/10 via-primary/[0.03] to-base-100 px-6 pb-5 pt-6 sm:px-8">
          <div class="flex flex-col items-start gap-5 sm:flex-row sm:items-center">
            <button
              type="button"
              class="avatar group relative shrink-0 cursor-pointer rounded-full focus:outline-none focus-visible:ring-2 focus-visible:ring-primary/50"
              :disabled="avatarSaving"
              :title="avatarSaving ? t('config.persona.avatarSaving') : t('config.persona.editAvatar')"
              @click="$emit('openAvatarEditor')"
            >
              <div class="size-20 overflow-hidden rounded-full ring-4 ring-base-100 shadow-sm transition-transform group-hover:scale-[1.02] sm:size-22">
                <img
                  v-if="avatarUrl"
                  :src="avatarUrl"
                  :alt="persona.name || t('config.userProfile.title')"
                  class="h-full w-full object-cover"
                />
                <div
                  v-else
                  class="flex h-full w-full items-center justify-center bg-primary/15 text-2xl font-bold text-primary"
                >
                  {{ avatarInitial(persona.name) }}
                </div>
              </div>
              <span class="absolute bottom-0 right-0 flex size-7 items-center justify-center rounded-full border-2 border-base-100 bg-base-100 text-base-content/70 shadow transition-colors group-hover:bg-primary group-hover:text-primary-content">
                <AppIcon name="camera" class="size-3.5" />
              </span>
            </button>

            <div class="min-w-0 flex-1 space-y-1.5">
              <div class="text-xs text-base-content/50">{{ t("config.userProfile.nameLabel") }}</div>
              <input
                v-model="persona.name"
                type="text"
                class="-mx-2 w-full rounded-xl border border-transparent bg-transparent px-2 py-1 text-2xl font-bold tracking-tight text-base-content transition-colors hover:border-base-300/80 hover:bg-base-100/70 focus:border-primary/50 focus:bg-base-100 focus:outline-none"
                :placeholder="t('config.userProfile.namePlaceholder')"
              />
              <p class="text-xs leading-relaxed text-base-content/55">
                {{ t("config.userProfile.intro") }}
              </p>
              <p v-if="avatarError" class="pt-0.5 text-xs text-error">{{ avatarError }}</p>
            </div>
          </div>
        </div>

        <div class="border-t border-base-300/50"></div>

        <!-- 关于我：轻量自然输入区 -->
        <div class="space-y-4 px-6 py-5 sm:px-8 sm:py-6">
          <div class="flex items-center justify-between gap-2">
            <label for="user-profile-bio" class="text-sm font-semibold text-base-content">
              {{ t("config.userProfile.promptTitle") }}
            </label>
            <span class="text-xs tabular-nums text-base-content/40">
              {{ t("config.userProfile.charCount", { count: (persona.systemPrompt || "").trim().length }) }}
            </span>
          </div>

          <textarea
            id="user-profile-bio"
            v-model="persona.systemPrompt"
            rows="4"
            class="w-full resize-none rounded-2xl border border-base-300/80 bg-base-200/35 px-4 py-3 text-sm leading-relaxed text-base-content placeholder:text-base-content/40 transition-colors focus:border-primary/50 focus:bg-base-100 focus:outline-none"
            :placeholder="t('config.userProfile.promptPlaceholder')"
          ></textarea>

          <!-- 快捷偏好标签 -->
          <div class="space-y-2">
            <div class="text-xs text-base-content/45">{{ t("config.userProfile.quickChipsTitle") }}</div>
            <div class="flex flex-wrap gap-1.5">
              <button
                v-for="chip in quickChips"
                :key="chip"
                type="button"
                class="rounded-full border border-base-300/80 bg-base-100 px-3 py-1 text-xs text-base-content/75 transition-all hover:border-primary/40 hover:bg-primary/5 hover:text-primary active:scale-95"
                @click="appendChip(chip)"
              >
                + {{ chip }}
              </button>
            </div>
          </div>
        </div>
      </article>

      <!-- 底部轻量呼应：助理视角预览 -->
      <div class="flex items-center gap-3 rounded-2xl border border-base-300/60 bg-base-100/75 px-4 py-3 text-xs text-base-content/70">
        <span class="flex size-7 shrink-0 items-center justify-center rounded-full bg-primary/10 text-primary">
          <AppIcon name="sparkles" class="size-3.5" />
        </span>
        <p class="min-w-0 flex-1 leading-relaxed">
          {{ previewLine }}
        </p>
      </div>
    </div>

    <div v-else class="rounded-xl border border-dashed border-base-300 bg-base-100 py-12 text-center text-sm text-base-content/60">
      {{ t("config.userProfile.missing") }}
    </div>
  </SettingsPageShell>
</template>

<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import SettingsPageShell from "../../components/SettingsPageShell.vue";
import type { SettingsBreadcrumbItem } from "../../components/settings-breadcrumb-types";
import type { PersonaProfile } from "../../../../types/app";

const props = withDefaults(defineProps<{
  persona: PersonaProfile | null;
  avatarUrl?: string;
  avatarSaving?: boolean;
  avatarError?: string;
  personaSaving?: boolean;
  personaDirty?: boolean;
}>(), {
  avatarUrl: "",
  avatarSaving: false,
  avatarError: "",
  personaSaving: false,
  personaDirty: false,
});

const emit = defineEmits<{
  (e: "openAvatarEditor"): void;
  (e: "savePersonas"): void;
  (e: "resetPersonas"): void;
  (e: "back"): void;
}>();

const { t } = useI18n();

const breadcrumb = computed<SettingsBreadcrumbItem[]>(() => [
  { label: t("config.tabs.chatSettings"), title: t("config.userProfile.backToChatSettings"), onClick: () => emit("back") },
  { label: t("config.userProfile.title") },
]);

const quickChips = computed(() => [
  t("config.userProfile.chipConclusionFirst"),
  t("config.userProfile.chipKeepBrief"),
  t("config.userProfile.chipLessEmoji"),
  t("config.userProfile.chipFriendlyTone"),
  t("config.userProfile.chipExplainBeforeCode"),
]);

const previewLine = computed(() => {
  const displayName = String(props.persona?.name ?? "").trim() || t("config.userProfile.previewFallbackName");
  const bio = String(props.persona?.systemPrompt ?? "").trim();
  return bio
    ? t("config.userProfile.previewFilled", { name: displayName })
    : t("config.userProfile.previewEmpty", { name: displayName });
});

function avatarInitial(name: string): string {
  const text = String(name ?? "").trim();
  if (!text) return "?";
  return text[0].toUpperCase();
}

function appendChip(chip: string) {
  if (!props.persona) return;
  const current = String(props.persona.systemPrompt ?? "").trim();
  if (current.includes(chip)) return;
  props.persona.systemPrompt = current ? `${current}\n${chip}` : chip;
}
</script>
