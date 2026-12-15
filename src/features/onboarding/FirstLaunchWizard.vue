<template>
  <div
    class="onboarding-overlay fixed inset-x-0 bottom-0 z-[9000] overflow-hidden bg-base-200/70 backdrop-blur-2xl"
    :class="hideWindowHeader ? 'top-0' : 'top-10'"
    role="dialog"
    aria-modal="true"
    :aria-label="t('onboarding.ariaLabel')"
    :aria-busy="initializing"
    data-onboarding-wizard
  >
    <div class="pointer-events-none absolute inset-0 overflow-hidden" aria-hidden="true">
      <div class="onboarding-aurora onboarding-aurora--one"></div>
      <div class="onboarding-aurora onboarding-aurora--two"></div>
      <div class="onboarding-aurora onboarding-aurora--three"></div>
    </div>

    <OverlayScrollArea class="relative z-10 h-full w-full" scroller-class="h-full">
      <div class="flex min-h-full items-center justify-center px-4 py-6 sm:px-6">
        <section class="onboarding-glass w-full min-w-0 max-w-[560px] rounded-box bg-base-100/80 p-5 text-base-content shadow-2xl backdrop-blur-xl sm:p-6">
          <template v-if="phase === 'wizard'">
            <header class="grid gap-4">
              <div class="grid gap-2">
                <div class="flex items-center justify-between gap-3">
                  <span class="text-xs font-medium text-base-content/65">
                    {{ t("onboarding.steps.progress", { current: step, total: totalSteps }) }}
                  </span>
                  <div class="flex min-w-0 flex-1 items-center gap-1.5" aria-hidden="true">
                    <span
                      v-for="index in totalSteps"
                      :key="index"
                      class="h-1 flex-1 rounded-full transition-colors duration-300"
                      :class="index <= step ? 'bg-primary' : 'bg-base-300'"
                    ></span>
                  </div>
                </div>
                <div class="grid gap-1">
                  <h1 class="text-lg font-semibold tracking-tight text-base-content">
                    {{ t(stepMeta.titleKey) }}
                  </h1>
                  <p class="text-sm leading-relaxed text-base-content/65">
                    {{ t(stepMeta.descriptionKey) }}
                  </p>
                </div>
              </div>
            </header>

            <div class="mt-5 grid gap-4" :class="initializing ? 'pointer-events-none opacity-70' : ''">
              <!-- 1. 界面语言 -->
              <div v-if="step === 1" class="grid grid-cols-1 gap-2 sm:grid-cols-3">
                <button
                  v-for="option in languageOptions"
                  :key="option.value"
                  type="button"
                  class="btn btn-md justify-center"
                  :class="draft.uiLanguage === option.value ? 'btn-primary' : 'bg-base-200'"
                  :aria-pressed="draft.uiLanguage === option.value"
                  @click="previewLanguage(option.value)"
                >
                  {{ option.label }}
                </button>
              </div>

              <!-- 2. 明暗配色 -->
              <div v-else-if="step === 2" class="grid grid-cols-3 gap-2">
                <button
                  v-for="option in themeOptions"
                  :key="option.value"
                  type="button"
                  class="btn btn-md justify-center gap-1.5"
                  :class="selectedThemeMode === option.value ? 'btn-primary' : 'bg-base-200'"
                  :aria-pressed="selectedThemeMode === option.value"
                  @click="previewTheme(option.value)"
                >
                  <AppIcon :name="option.icon" class="size-4" />
                  <span class="truncate">{{ option.label }}</span>
                </button>
              </div>

              <!-- 3. 称呼 -->
              <div v-else-if="step === 3" class="grid gap-4">
                <label class="grid gap-1.5">
                  <span class="text-xs font-medium text-base-content/65">
                    {{ t("onboarding.names.assistantLabel") }}
                  </span>
                  <input
                    v-model="assistantName"
                    type="text"
                    class="input input-bordered input-sm w-full"
                    :placeholder="t('onboarding.names.assistantPlaceholder')"
                    maxlength="60"
                    autocomplete="off"
                  />
                  <span class="text-xs leading-relaxed text-base-content/55">
                    {{ t("onboarding.names.assistantHint") }}
                  </span>
                </label>
                <label class="grid gap-1.5">
                  <span class="text-xs font-medium text-base-content/65">
                    {{ t("onboarding.names.userLabel") }}
                  </span>
                  <input
                    v-model="userAliasInput"
                    type="text"
                    class="input input-bordered input-sm w-full"
                    :placeholder="t('archives.roleUser')"
                    maxlength="60"
                    autocomplete="off"
                  />
                  <span class="text-xs leading-relaxed text-base-content/55">
                    {{ t("onboarding.names.userHint") }}
                  </span>
                </label>
              </div>

              <!-- 4. 模型配置：与快速设置页共用同一份表单 -->
              <div v-else-if="step === 4" class="grid gap-3">
                <QuickModelSetupFields
                  :draft="draft"
                  :refreshing-models="refreshingCustomModels"
                  :model-connection-testing="modelConnectionTesting"
                  :model-connection-result="modelConnectionResult"
                  @refresh-models="refreshCustomModels"
                  @test-model="testModelConnection"
                />
                <p
                  v-if="statusText"
                  class="rounded-field bg-success/10 px-3 py-2 text-xs leading-relaxed text-success"
                >
                  {{ statusText }}
                </p>
              </div>

              <!-- 5. 记忆选择 -->
              <div v-else class="grid gap-2">
                <label
                  class="flex cursor-pointer items-start gap-3 rounded-box p-3 transition-colors"
                  :class="memoryEnabled ? 'bg-primary/10' : 'bg-base-200/60'"
                >
                  <input
                    v-model="memoryEnabled"
                    type="radio"
                    name="onboarding-memory"
                    class="radio radio-primary shrink-0"
                    :value="true"
                  />
                  <span class="grid min-w-0 gap-0.5">
                    <span class="text-sm font-medium text-base-content">
                      {{ t("onboarding.memory.enabledTitle") }}
                    </span>
                    <span class="text-xs leading-relaxed text-base-content/65">
                      {{ t("onboarding.memory.enabledDescription") }}
                    </span>
                  </span>
                </label>
                <label
                  class="flex cursor-pointer items-start gap-3 rounded-box p-3 transition-colors"
                  :class="!memoryEnabled ? 'bg-primary/10' : 'bg-base-200/60'"
                >
                  <input
                    v-model="memoryEnabled"
                    type="radio"
                    name="onboarding-memory"
                    class="radio radio-primary shrink-0"
                    :value="false"
                  />
                  <span class="grid min-w-0 gap-0.5">
                    <span class="text-sm font-medium text-base-content">
                      {{ t("onboarding.memory.disabledTitle") }}
                    </span>
                    <span class="text-xs leading-relaxed text-base-content/65">
                      {{ t("onboarding.memory.disabledDescription") }}
                    </span>
                  </span>
                </label>
              </div>
            </div>

            <div class="mt-5 grid gap-2">
              <p
                v-if="showModelIncompleteHint"
                class="rounded-field bg-base-200/70 px-3 py-2 text-xs leading-relaxed text-base-content/70"
              >
                {{ t("onboarding.errors.modelIncomplete") }}
              </p>
              <p
                v-if="errorText"
                role="alert"
                class="rounded-field bg-error/10 px-3 py-2 text-xs leading-relaxed text-error"
              >
                {{ errorText }}
              </p>
              <div class="flex items-center justify-between gap-2">
                <button
                  v-if="step > 1"
                  type="button"
                  class="btn btn-md bg-base-200"
                  :disabled="initializing"
                  @click="goBack"
                >
                  <AppIcon name="arrow-left" class="size-4" />
                  {{ t("onboarding.actions.back") }}
                </button>
                <span v-else></span>
                <button
                  type="button"
                  class="btn btn-primary btn-md"
                  :disabled="initializing || !canAdvance"
                  @click="step === 5 ? handleSubmit() : goNext()"
                >
                  <span v-if="initializing" class="loading loading-spinner loading-xs"></span>
                  <AppIcon v-else-if="step === 5" name="check" class="size-4" />
                  <AppIcon v-else name="arrow-right" class="size-4" />
                  {{
                    initializing
                      ? t("onboarding.actions.initializing")
                      : step === 5
                        ? t("onboarding.actions.initialize")
                        : t("onboarding.actions.next")
                  }}
                </button>
              </div>
            </div>
          </template>

          <template v-else>
            <header class="grid gap-1.5">
              <h1 class="text-lg font-semibold tracking-tight text-base-content">
                {{ t("onboarding.choices.title") }}
              </h1>
              <p class="text-sm leading-relaxed text-base-content/65">
                {{ t("onboarding.choices.description") }}
              </p>
            </header>

            <div class="mt-5 grid gap-4">
              <div class="grid gap-1">
                <button
                  type="button"
                  class="btn btn-md w-full justify-start gap-2"
                  :title="t('onboarding.choices.guide')"
                  @click="emit('guide')"
                >
                  <AppIcon name="book-open" class="size-4" />
                  <span class="truncate">{{ t("onboarding.choices.guide") }}</span>
                </button>
                <p class="px-1 text-xs leading-relaxed text-base-content/60">
                  {{ t("onboarding.choices.guideHint") }}
                </p>
              </div>

              <div class="grid gap-1">
                <button
                  type="button"
                  class="btn btn-md w-full justify-start gap-2"
                  :title="t('onboarding.choices.expert')"
                  @click="emit('expert')"
                >
                  <AppIcon name="settings" class="size-4" />
                  <span class="truncate">{{ t("onboarding.choices.expert") }}</span>
                </button>
                <p class="px-1 text-xs leading-relaxed text-base-content/60">
                  {{ t("onboarding.choices.expertHint") }}
                </p>
              </div>

              <div class="grid gap-1">
                <button
                  type="button"
                  class="btn btn-primary btn-md w-full justify-start gap-2"
                  :title="t('onboarding.choices.chat')"
                  @click="emit('chat')"
                >
                  <AppIcon name="zap" class="size-4" />
                  <span class="truncate">{{ t("onboarding.choices.chat") }}</span>
                </button>
                <p class="px-1 text-xs leading-relaxed text-base-content/60">
                  {{ t("onboarding.choices.chatHint") }}
                </p>
              </div>
            </div>
          </template>
        </section>
      </div>
    </OverlayScrollArea>
  </div>
</template>

<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../shared/components/AppIcon.vue";
import type { AppIconName } from "../shared/icons/icon-map";
import OverlayScrollArea from "../shared/components/OverlayScrollArea.vue";
import QuickModelSetupFields from "../config/quick-setup/QuickModelSetupFields.vue";
import { useFirstLaunchWizard } from "./use-first-launch-wizard";
import type { AppConfig, PersonaProfile } from "../../types/app";

const props = defineProps<{
  config: AppConfig;
  personas: PersonaProfile[];
  assistantAgentId: string;
  userAlias: string;
  hideWindowHeader: boolean;
  buildConfigPayload: () => AppConfig;
  loadBootstrapSnapshot: () => Promise<boolean>;
}>();

const emit = defineEmits<{
  /** 初始化保存成功、进入三选一时触发：父级据此打开新对话草稿并绑定默认模型 */
  (e: "initialized", payload: { defaultModelId: string }): void;
  (e: "guide"): void;
  (e: "expert"): void;
  (e: "chat"): void;
}>();

const { t } = useI18n();

const {
  totalSteps,
  step,
  phase,
  initializing,
  errorText,
  statusText,
  savedDefaultModelId,
  selectedThemeMode,
  assistantName,
  userAliasInput,
  memoryEnabled,
  draft,
  refreshingCustomModels,
  modelConnectionTesting,
  modelConnectionResult,
  testModelConnection,
  refreshCustomModels,
  canAdvance,
  showModelIncompleteHint,
  previewLanguage,
  previewTheme,
  goNext,
  goBack,
  submit,
} = useFirstLaunchWizard({
  config: props.config,
  personas: props.personas,
  assistantAgentId: props.assistantAgentId,
  userAlias: props.userAlias,
  buildConfigPayload: props.buildConfigPayload,
  loadBootstrapSnapshot: props.loadBootstrapSnapshot,
});

/** 初始化成功后先通知父级开启新对话，再进入三选一。 */
async function handleSubmit() {
  const ok = await submit();
  if (ok) {
    emit("initialized", { defaultModelId: String(savedDefaultModelId.value || "").trim() });
  }
}

const languageOptions = computed<Array<{ value: AppConfig["uiLanguage"]; label: string }>>(() => [
  { value: "zh-CN", label: t("quickSetup.languages.zhCN") },
  { value: "zh-TW", label: t("quickSetup.languages.zhTW") },
  { value: "en-US", label: t("quickSetup.languages.enUS") },
]);

const themeOptions = computed<Array<{ value: "light" | "dark" | "auto"; label: string; icon: AppIconName }>>(() => [
  { value: "light", label: t("onboarding.theme.light"), icon: "sun" },
  { value: "dark", label: t("onboarding.theme.dark"), icon: "moon" },
  { value: "auto", label: t("onboarding.theme.auto"), icon: "sun-moon" },
]);

const stepMeta = computed(() => {
  if (step.value === 1) {
    return {
      titleKey: "onboarding.steps.language.title",
      descriptionKey: "onboarding.steps.language.description",
    };
  }
  if (step.value === 2) {
    return {
      titleKey: "onboarding.steps.theme.title",
      descriptionKey: "onboarding.steps.theme.description",
    };
  }
  if (step.value === 3) {
    return {
      titleKey: "onboarding.steps.names.title",
      descriptionKey: "onboarding.steps.names.description",
    };
  }
  if (step.value === 4) {
    return {
      titleKey: "onboarding.steps.models.title",
      descriptionKey: "onboarding.steps.models.description",
    };
  }
  return {
    titleKey: "onboarding.steps.memory.title",
    descriptionKey: "onboarding.steps.memory.description",
  };
});
</script>

<style scoped>
.onboarding-aurora {
  position: absolute;
  border-radius: 9999px;
  filter: blur(72px);
  opacity: 0.48;
  will-change: transform;
}

.onboarding-aurora--one {
  left: -18%;
  top: -16%;
  width: 62%;
  aspect-ratio: 1 / 1;
  background: radial-gradient(
    circle at 35% 35%,
    color-mix(in oklab, var(--color-primary) 70%, transparent) 0%,
    transparent 70%
  );
  animation: onboarding-drift-one 18s ease-in-out infinite alternate;
}

.onboarding-aurora--two {
  right: -22%;
  top: 12%;
  width: 58%;
  aspect-ratio: 1 / 1;
  background: radial-gradient(
    circle at 55% 45%,
    color-mix(in oklab, var(--color-secondary) 62%, transparent) 0%,
    transparent 72%
  );
  animation: onboarding-drift-two 22s ease-in-out infinite alternate;
}

.onboarding-aurora--three {
  left: 18%;
  bottom: -24%;
  width: 64%;
  aspect-ratio: 1 / 1;
  background: radial-gradient(
    circle at 50% 50%,
    color-mix(in oklab, var(--color-accent) 55%, transparent) 0%,
    transparent 72%
  );
  animation: onboarding-drift-three 20s ease-in-out infinite alternate;
}

@keyframes onboarding-drift-one {
  from {
    transform: translate3d(-6%, -4%, 0) scale(1);
  }
  to {
    transform: translate3d(12%, 10%, 0) scale(1.16);
  }
}

@keyframes onboarding-drift-two {
  from {
    transform: translate3d(8%, 4%, 0) scale(1.08);
  }
  to {
    transform: translate3d(-10%, -8%, 0) scale(0.94);
  }
}

@keyframes onboarding-drift-three {
  from {
    transform: translate3d(4%, 6%, 0) scale(0.96);
  }
  to {
    transform: translate3d(-8%, -10%, 0) scale(1.18);
  }
}

@media (prefers-reduced-motion: reduce) {
  .onboarding-aurora {
    animation: none;
    transform: none;
  }
}
</style>
