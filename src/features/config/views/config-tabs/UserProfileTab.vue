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

    <div v-if="persona" class="grid w-full gap-5">
      <!-- 身份区：头像 + 称呼，先回答「你是谁」里的「怎么称呼」 -->
      <ConfigGroup flush>
        <div class="flex flex-col gap-4 p-4 sm:flex-row sm:items-center sm:gap-5">
          <button
            type="button"
            class="avatar group relative h-20 w-20 shrink-0 cursor-pointer overflow-hidden rounded-full ring-2 ring-base-200 transition-all hover:ring-primary/50 sm:h-24 sm:w-24"
            :disabled="avatarSaving"
            :title="avatarSaving ? t('config.persona.avatarSaving') : t('config.persona.editAvatar')"
            @click="$emit('openAvatarEditor')"
          >
            <img
              v-if="avatarUrl"
              :src="avatarUrl"
              :alt="persona.name || t('config.userProfile.title')"
              class="h-full w-full object-cover"
            />
            <div
              v-else
              class="flex h-full w-full items-center justify-center bg-primary/10 text-primary text-2xl font-bold"
            >
              {{ avatarInitial(persona.name) }}
            </div>
            <span class="absolute inset-0 flex items-center justify-center bg-black/35 opacity-0 transition-opacity group-hover:opacity-100">
              <AppIcon name="camera" class="size-5 text-white" />
            </span>
          </button>

          <div class="min-w-0 flex-1">
            <h2 class="text-base font-semibold text-base-content">{{ t("config.userProfile.heading") }}</h2>
            <p class="mt-1 text-xs leading-relaxed text-base-content/60">{{ t("config.userProfile.intro") }}</p>
            <label class="mt-3 block max-w-sm">
              <span class="text-xs text-base-content/60">{{ t("config.userProfile.nameLabel") }}</span>
              <input
                v-model="persona.name"
                type="text"
                class="input input-sm input-bordered mt-1 h-9 w-full px-2.5 text-sm font-medium focus:border-primary"
                :placeholder="t('config.userProfile.namePlaceholder')"
              />
            </label>
            <p v-if="avatarError" class="mt-1.5 text-xs text-error">{{ avatarError }}</p>
          </div>
        </div>
      </ConfigGroup>

      <!-- 自我介绍：交给助理的用户设定 -->
      <MarkdownEditor
        v-model="persona.systemPrompt"
        :title="t('config.userProfile.promptTitle')"
        :placeholder="t('config.userProfile.promptPlaceholder')"
        height="20rem"
      />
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
import ConfigGroup from "../../components/ConfigGroup.vue";
import MarkdownEditor from "../../components/MarkdownEditor.vue";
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

function avatarInitial(name: string): string {
  const text = String(name ?? "").trim();
  if (!text) return "?";
  return text[0].toUpperCase();
}
</script>
