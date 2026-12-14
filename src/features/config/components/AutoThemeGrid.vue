<template>
  <div class="space-y-4">
    <section v-for="group in groups" :key="group.key">
      <h4 class="mb-2 text-sm font-semibold text-base-content/70">{{ group.title }}</h4>
      <div class="grid grid-cols-[repeat(auto-fill,15rem)] gap-2">
        <button
          v-for="card in group.cards"
          :key="`${group.key}-${card.id}`"
          type="button"
          class="overflow-hidden rounded-box border text-left transition-all"
          :class="cardClass(card, group.current)"
          :data-theme="cardTheme(card)"
          :style="card.custom ? customStyle(group.customTokens) : undefined"
          @click="onCardClick(card, group.key)"
        >
          <div class="flex">
            <div class="w-8 bg-base-200"></div>
            <div class="w-8 bg-base-300"></div>
            <div class="flex-1 bg-base-100 px-3 py-2">
              <div class="flex items-center justify-between gap-1">
                <div class="text-base font-semibold leading-tight text-base-content">{{ cardLabel(card) }}</div>
                <span
                  v-if="isChecked(card, group.current)"
                  class="flex h-5 w-5 shrink-0 items-center justify-center rounded-full bg-base-content text-base-100"
                >
                  <AppIcon name="check" class="h-3 w-3" />
                </span>
              </div>
              <!-- 皮肤卡没有自己的 daisyUI 主题名，卡片只报名字与来源；预设卡照旧展示品牌色与状态色 -->
              <template v-if="card.skin">
                <div class="mt-2 flex items-center gap-1">
                  <span class="badge badge-sm badge-primary">{{ t("theme.badge") }}</span>
                  <span v-if="card.builtin === false" class="badge badge-sm badge-ghost">{{ t("theme.custom") }}</span>
                </div>
                <p v-if="card.description" class="mt-1 text-caption text-base-content/60">{{ card.description }}</p>
              </template>
              <template v-else>
                <div class="mt-2 flex flex-wrap items-center gap-1">
                  <span class="badge badge-sm badge-primary">A</span>
                  <span class="badge badge-sm badge-secondary">A</span>
                  <span class="badge badge-sm badge-accent">A</span>
                  <span class="badge badge-sm badge-neutral">A</span>
                </div>
                <!-- 四大状态色：卡片不只要看品牌色，也要看出成功/警告/错误/信息在该主题下的表现 -->
                <div class="mt-1 flex flex-wrap items-center gap-1">
                  <span class="badge badge-sm badge-success">A</span>
                  <span class="badge badge-sm badge-warning">A</span>
                  <span class="badge badge-sm badge-error">A</span>
                  <span class="badge badge-sm badge-info">A</span>
                </div>
              </template>
            </div>
          </div>
        </button>
      </div>
    </section>

    <div class="flex flex-wrap items-center gap-2 border-t border-base-content/10 pt-3">
      <button type="button" class="btn btn-xs btn-ghost" @click="emit('rescanThemes')">
        {{ t("theme.rescan") }}
      </button>
      <button v-if="canOpenThemeDir" type="button" class="btn btn-xs btn-ghost" @click="emit('openThemeDir')">
        {{ t("theme.openDir") }}
      </button>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../shared/components/AppIcon.vue";
import { isDesktopTauriHost } from "../../../services/tauri-api";
import {
  GENERATED_THEME_DARK_ID,
  GENERATED_THEME_LIGHT_ID,
  GENERATED_THEME_NAME,
  generatedThemeTokensToCssVariables,
} from "../../shell/theme/theme-generator";
import type { GeneratedThemeTokens } from "../../shell/theme/theme-types";

/** 皮肤主题卡：和预设卡同一组选项，但选中它走主题框架，选中预设就回到自带外观。 */
export interface AutoThemeSkinCard {
  id: string;
  name: string;
  description?: string;
  builtin?: boolean;
}

type GridSide = "light" | "dark";

interface GridCard {
  id: string;
  custom: boolean;
  skin?: boolean;
  name?: string;
  description?: string;
  builtin?: boolean;
}

const props = withDefaults(
  defineProps<{
    lightThemes: string[];
    darkThemes: string[];
    autoLightTheme: string;
    autoDarkTheme: string;
    lightCustomTokens: GeneratedThemeTokens;
    darkCustomTokens: GeneratedThemeTokens;
    themes?: AutoThemeSkinCard[];
    activeThemeId?: string;
  }>(),
  { themes: () => [], activeThemeId: "" },
);

const emit = defineEmits<{
  (e: "selectLight", value: string): void;
  (e: "selectDark", value: string): void;
  (e: "selectTheme", value: string): void;
  (e: "rescanThemes"): void;
  (e: "openThemeDir"): void;
}>();

/** 打开本机目录只在桌面宿主成立；Web / 侧栏没有这个能力，按钮直接不出现。 */
const canOpenThemeDir = isDesktopTauriHost();

const { t, te } = useI18n();

/** 皮肤卡排在每一行末尾：同一批卡在浅色与深色两行都出现，因为皮肤跟明暗正交。 */
const skinCards = computed<GridCard[]>(() =>
  props.themes.map((theme) => ({
    id: theme.id,
    custom: false,
    skin: true,
    name: theme.name,
    description: theme.description,
    builtin: theme.builtin,
  })),
);

const groups = computed<
  Array<{ key: GridSide; title: string; current: string; cards: GridCard[]; customTokens: GeneratedThemeTokens }>
>(() => [
  {
    key: "light",
    title: t("appearance.autoThemeLight"),
    current: props.autoLightTheme,
    customTokens: props.lightCustomTokens,
    cards: [
      ...props.lightThemes.map((id) => ({ id, custom: false })),
      { id: GENERATED_THEME_LIGHT_ID, custom: true },
      ...skinCards.value,
    ],
  },
  {
    key: "dark",
    title: t("appearance.autoThemeDark"),
    current: props.autoDarkTheme,
    customTokens: props.darkCustomTokens,
    cards: [
      ...props.darkThemes.map((id) => ({ id, custom: false })),
      { id: GENERATED_THEME_DARK_ID, custom: true },
      ...skinCards.value,
    ],
  },
]);

/** 皮肤与预设互斥：皮肤生效时预设卡不再打勾，反之亦然。 */
function isChecked(card: GridCard, current: string): boolean {
  if (card.skin) return props.activeThemeId === card.id;
  return !props.activeThemeId && current === card.id;
}

function cardClass(card: GridCard, current: string): string {
  return isChecked(card, current)
    ? "border-base-content shadow-sm ring-1 ring-base-content/30"
    : "border-base-300 hover:border-base-content/30";
}

function cardTheme(card: GridCard): string | undefined {
  if (card.skin) return undefined;
  return card.custom ? GENERATED_THEME_NAME : card.id;
}

function cardLabel(card: GridCard): string {
  if (card.skin) return card.name ?? card.id;
  const key = `appearance.themeNames.${card.id}`;
  return te(key) ? t(key) : card.id;
}

function customStyle(tokens: GeneratedThemeTokens) {
  return generatedThemeTokensToCssVariables(tokens);
}

function onCardClick(card: GridCard, side: GridSide): void {
  if (card.skin) {
    emit("selectTheme", card.id);
    return;
  }
  if (side === "light") emit("selectLight", card.id);
  else emit("selectDark", card.id);
}
</script>
