/**
 * 主题框架的状态层：谁在生效、明暗哪一态，以及自定义主题的载入。
 *
 * 单源约定：
 * - 明暗（dark / light）由现有外观链路权威：本模块只监听 `pai:theme-applied`
 *   事件读取结果，从不写回原生明暗设置。
 * - 主题 CSS 自带 `:root[data-pai-theme="<id>"]` 作用域，本模块只负责把 id 与
 *   明暗两态写到根节点、以及调主题自己的 activate / deactivate。
 * - 无主题（空 id）时两个属性都删掉，界面回到 PAI 自带外观。
 */
import { computed, ref, watch } from "vue";
import { invokeTauri, isDesktopTauriHost } from "../services/tauri-api";
import { BUILTIN_THEMES, SCHOLAR_THEME } from "./registry";
import type { CustomThemePayload, PaiThemeEntry } from "./types";

const ACTIVE_KEY = "pai.theme.active";
/** v1 的黑塔主题状态：读到 night / day 就迁成学者主题。 */
const LEGACY_ACTIVE_KEY = "pai.herta.mode";
const NO_THEME = "";
const THEME_APPLIED_EVENT = "pai:theme-applied";

type ResolvedMode = "dark" | "light";

function readStorage(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function writeStorage(key: string, value: string | null): void {
  try {
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  } catch {
    /* 受限存储环境：主题状态退回本会话内有效 */
  }
}

function readActiveThemeId(): string {
  const saved = readStorage(ACTIVE_KEY);
  if (saved !== null) return saved;
  const legacy = readStorage(LEGACY_ACTIVE_KEY);
  if (legacy === "night" || legacy === "day") {
    writeStorage(ACTIVE_KEY, SCHOLAR_THEME.id);
    writeStorage(LEGACY_ACTIVE_KEY, null);
    return SCHOLAR_THEME.id;
  }
  return NO_THEME;
}

/** 当前明暗：先信源声明（daisyUI 主题会写 `color-scheme`），再退回 `data-theme` 名字表。 */
const DARK_DATASET_THEMES = new Set(["dark", "forest", "dracula", "business", "dim", "crimson"]);

function resolveCurrentMode(): ResolvedMode {
  if (typeof document === "undefined") return "light";
  if (typeof getComputedStyle === "function") {
    const scheme = getComputedStyle(document.documentElement).colorScheme;
    if (scheme === "dark") return "dark";
    if (scheme === "light") return "light";
  }
  const datasetTheme = document.documentElement.getAttribute("data-theme") ?? "";
  return DARK_DATASET_THEMES.has(datasetTheme) ? "dark" : "light";
}

export const activeThemeId = ref<string>(readActiveThemeId());
export const customThemes = ref<PaiThemeEntry[]>([]);
const themeMode = ref<ResolvedMode>(resolveCurrentMode());
let activeEntry: PaiThemeEntry | null = null;
let customThemesLoaded = false;

/** 可选主题：内置在前，自定义随后；同 id 的自定义主题覆盖内置的皮肤与文案，但保留内置行为。 */
export const availableThemes = computed<PaiThemeEntry[]>(() => {
  const merged: PaiThemeEntry[] = BUILTIN_THEMES.map((theme) => ({ ...theme }));
  for (const custom of customThemes.value) {
    const index = merged.findIndex((theme) => theme.id === custom.id);
    if (index >= 0) {
      merged[index] = {
        ...merged[index],
        name: custom.name || merged[index].name,
        description: custom.description ?? merged[index].description,
      };
      continue;
    }
    merged.push(custom);
  }
  return merged;
});

export const activeTheme = computed<PaiThemeEntry | null>(
  () => availableThemes.value.find((theme) => theme.id === activeThemeId.value) ?? null,
);

function teardownActiveEntry(): void {
  if (!activeEntry) return;
  activeEntry.deactivate?.();
  activeEntry = null;
}

/** 把当前主题落到根节点：id 与明暗两态，并挂/卸主题自己的交互。 */
function applyTheme(): void {
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  const entry = availableThemes.value.find((theme) => theme.id === activeThemeId.value) ?? null;
  if (!entry) {
    if (activeEntry) teardownActiveEntry();
    delete root.dataset.paiTheme;
    delete root.dataset.paiThemeMode;
    return;
  }
  root.dataset.paiTheme = entry.id;
  root.dataset.paiThemeMode = themeMode.value;
  if (activeEntry?.id !== entry.id) {
    teardownActiveEntry();
    activeEntry = entry;
    entry.activate?.(root);
  }
}

/** 选一个主题；传空串表示回到 PAI 自带外观。 */
export function setActiveTheme(id: string): void {
  activeThemeId.value = id;
}

function injectCustomThemeCss(payload: CustomThemePayload): void {
  const selector = `style[data-pai-theme-style="${payload.id}"]`;
  const existing = document.querySelector<HTMLStyleElement>(selector);
  const style = existing ?? document.createElement("style");
  style.dataset.paiThemeStyle = payload.id;
  style.textContent = payload.css;
  if (!existing) document.head.append(style);
}

/**
 * 拉取数据目录 `theme/<id>/` 下的自定义主题并注入样式。
 *
 * 只在桌面宿主有这条能力：Web / VS Code 侧栏没有本机目录，直接跳过（不是错误）。
 * 失败一律当成「这次没读到主题」处理，不影响内置主题与界面其它部分。
 */
export async function reloadCustomThemes(): Promise<void> {
  if (typeof document === "undefined" || !isDesktopTauriHost()) return;
  try {
    const payloads = await invokeTauri<CustomThemePayload[]>("pai_theme_load_custom");
    const entries: PaiThemeEntry[] = [];
    for (const payload of payloads ?? []) {
      if (!payload || typeof payload.id !== "string" || typeof payload.css !== "string") continue;
      injectCustomThemeCss(payload);
      entries.push({
        id: payload.id,
        name: payload.name || payload.id,
        description: payload.description ?? undefined,
        builtin: false,
      });
    }
    customThemes.value = entries;
  } catch {
    /* 读不到就保持现有列表；下次启动再试 */
  }
}

/**
 * 打开数据根下的自定义主题目录（不存在会先建出来）。
 *
 * Web / VS Code 侧栏没有本机目录，直接跳过；失败不抛给调用方，那只是「这次没打开」。
 */
export async function openCustomThemeDir(): Promise<void> {
  if (!isDesktopTauriHost()) return;
  try {
    await invokeTauri<string>("pai_theme_open_dir");
  } catch {
    /* 打开失败不影响任何状态 */
  }
}

function onSystemThemeApplied(event: Event): void {  const detail = (event as CustomEvent<unknown>).detail;
  if (detail !== "dark" && detail !== "light") return;
  themeMode.value = detail;
}

/** 别的窗口切了皮肤主题：localStorage 的 storage 事件只在其它窗口触发，这里跟上。 */
function onThemeStorageChanged(event: StorageEvent): void {
  if (event.key !== null && event.key !== ACTIVE_KEY) return;
  const next = readActiveThemeId();
  if (activeThemeId.value !== next) activeThemeId.value = next;
}

/** 引导：落一次主题状态、装明暗监听、拉一次自定义主题。各窗口入口 import 即执行。 */
export function bootstrapPaiThemes(): void {
  if (typeof window !== "undefined") {
    window.addEventListener(THEME_APPLIED_EVENT, onSystemThemeApplied);
    window.addEventListener("storage", onThemeStorageChanged);
  }
  applyTheme();
  if (!customThemesLoaded) {
    customThemesLoaded = true;
    void reloadCustomThemes();
  }
}

watch([activeThemeId, themeMode], () => {
  applyTheme();
  writeStorage(ACTIVE_KEY, activeThemeId.value);
});

// 自定义主题异步载入后补落一次样式，避免恢复存档时主题还没读进来被当成无主题。
watch(availableThemes, () => {
  applyTheme();
});
