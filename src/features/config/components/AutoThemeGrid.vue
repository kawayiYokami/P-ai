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
              <!-- 皮肤卡：有自带色板时和预设卡长得一样（八大主题色），描述文字只留给没色板的自定义主题 -->
              <template v-if="card.skin">
                <template v-if="card.swatches">
                  <div class="mt-2 flex flex-wrap items-center gap-1">
                    <span
                      v-for="key in BRAND_SWATCH_KEYS"
                      :key="key"
                      class="badge badge-sm"
                      :style="swatchStyle(card, key)"
                    >A</span>
                  </div>
                  <!-- 四大状态色：与预设卡一致，不只看品牌色 -->
                  <div class="mt-1 flex flex-wrap items-center gap-1">
                    <span
                      v-for="key in STATUS_SWATCH_KEYS"
                      :key="key"
                      class="badge badge-sm"
                      :style="swatchStyle(card, key)"
                    >A</span>
                  </div>
                </template>
                <template v-else>
                  <div class="mt-2 flex items-center gap-1">
                    <span class="badge badge-sm badge-primary">{{ t("theme.badge") }}</span>
                    <span v-if="card.builtin === false" class="badge badge-sm badge-ghost">{{ t("theme.custom") }}</span>
                  </div>
                  <p v-if="card.description" class="mt-1 text-caption text-base-content/60">{{ card.description }}</p>
                </template>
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
import type { PaiThemeSwatches } from "../../../themes/types";

/** 皮肤主题卡：和预设卡同一组选项，但选中它走主题框架，选中预设就回到自带外观。 */
export interface AutoThemeSkinCard {
  id: string;
  name: string;
  description?: string;
  builtin?: boolean;
  swatches?: PaiThemeSwatches;
}

type GridSide = "light" | "dark";

interface GridCard {
  id: string;
  custom: boolean;
  skin?: boolean;
  name?: string;
  description?: string;
  builtin?: boolean;
  swatches?: PaiThemeSwatches;
}

const BRAND_SWATCH_KEYS = ["primary", "secondary", "accent", "neutral"] as const;
const STATUS_SWATCH_KEYS = ["success", "warning", "error", "info"] as const;
type SwatchKey = (typeof BRAND_SWATCH_KEYS)[number] | (typeof STATUS_SWATCH_KEYS)[number];

/** 亮底用深字、暗底用白字，保证色点里的 A 读得出来。 */
function readableTextColor(hex: string): string {
  const value = hex.trim().replace(/^#/, "");
  if (!/^[0-9a-f]{6}$/i.test(value)) return "#ffffff";
  const num = parseInt(value, 16);
  const r = (num >> 16) & 0xff;
  const g = (num >> 8) & 0xff;
  const b = num & 0xff;
  const luminance = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
  return luminance > 0.6 ? "#1f1b2e" : "#ffffff";
}

function swatchStyle(card: GridCard, key: SwatchKey): Record<string, string> | undefined {
  const color = card.swatches?.[key];
  if (!color) return undefined;
  return { backgroundColor: color, borderColor: "transparent", color: readableTextColor(color) };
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
    swatches: theme.swatches,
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
