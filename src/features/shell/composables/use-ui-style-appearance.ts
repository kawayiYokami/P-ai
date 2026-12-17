import { ref } from "vue";
import { emitTransportEvent, onTransportNotification } from "../../../services/tauri-api";
import { isDarkAppTheme } from "./use-app-theme";

/**
 * 现代版界面外观状态（双模式共存并隔离）。
 *
 * - `uiStyle`：classic（原版，默认）与 modern；modern 的全部样式都挂在
 *   html[data-ui-style="modern"] 作用域下，切回 classic 不改任何业务状态。
 * - `surfaceTone`：纯净（pure）与暖纸（warm）两套中性表面。
 * - `oledBlack`：深色下把画布与侧栏压到纯黑。
 * - `radiusStep`：4 / 8 / 12 / 16 四档圆角基准，容器 / 控件 / 微标签按比例派生。
 *
 * 持久化在 localStorage，并通过 storage 事件与 Tauri 跨窗口事件双向同步，
 * 桌面端、Web 端与 VS Code 侧边栏共用同一条链路（F3）。
 */

const UI_STYLE_STORAGE_KEY = "pai-ui-style-preferences";
const UI_STYLE_SYNC_EVENT = "uiStyle.changed";

export const UI_STYLE_CLASSIC = "classic";
export const UI_STYLE_MODERN = "modern";
export const UI_STYLES = [UI_STYLE_CLASSIC, UI_STYLE_MODERN] as const;
export type UiStyle = (typeof UI_STYLES)[number];

export const SURFACE_TONES = ["pure", "warm"] as const;
export type SurfaceTone = (typeof SURFACE_TONES)[number];

export const UI_RADIUS_STEPS = [4, 8, 12, 16] as const;
export type UiRadiusStep = (typeof UI_RADIUS_STEPS)[number];

export type UiStylePreferences = {
  uiStyle: UiStyle;
  surfaceTone: SurfaceTone;
  oledBlack: boolean;
  radiusStep: UiRadiusStep;
};

export const DEFAULT_UI_STYLE_PREFERENCES: UiStylePreferences = {
  uiStyle: UI_STYLE_CLASSIC,
  surfaceTone: "pure",
  oledBlack: false,
  radiusStep: 8,
};

type UiStylePayload = Partial<Record<keyof UiStylePreferences, unknown>> & {
  style?: unknown;
  tone?: unknown;
  oled?: unknown;
  radius?: unknown;
};

const uiStylePreferences = ref<UiStylePreferences>({ ...DEFAULT_UI_STYLE_PREFERENCES });
let initialized = false;
let eventUnlisten: (() => void) | null = null;
let themeObserver: MutationObserver | null = null;

function normalizeUiStyle(value: unknown): UiStyle {
  const raw = typeof value === "string" ? value.trim().toLowerCase() : value;
  return raw === UI_STYLE_MODERN ? UI_STYLE_MODERN : UI_STYLE_CLASSIC;
}

function normalizeSurfaceTone(value: unknown): SurfaceTone {
  const raw = typeof value === "string" ? value.trim().toLowerCase() : value;
  return raw === "warm" ? "warm" : "pure";
}

function normalizeOledBlack(value: unknown): boolean {
  if (typeof value === "boolean") return value;
  if (typeof value === "number") {
    if (value === 1) return true;
    if (value === 0) return false;
    return false;
  }
  if (typeof value === "string") {
    const raw = value.trim().toLowerCase();
    return raw === "1" || raw === "true" || raw === "on";
  }
  return false;
}

function normalizeRadiusStep(value: unknown): UiRadiusStep {
  const numeric = typeof value === "string" ? Number(value.trim()) : Number(value);
  if (!Number.isFinite(numeric)) return DEFAULT_UI_STYLE_PREFERENCES.radiusStep;
  const rounded = Math.round(numeric);
  let best: UiRadiusStep = UI_RADIUS_STEPS[0];
  let bestDistance = Number.POSITIVE_INFINITY;
  for (const step of UI_RADIUS_STEPS) {
    const distance = Math.abs(step - rounded);
    if (distance < bestDistance) {
      bestDistance = distance;
      best = step;
    }
  }
  return best;
}

export function normalizeUiStylePreferences(raw: unknown): UiStylePreferences {
  if (!raw || typeof raw !== "object") return { ...DEFAULT_UI_STYLE_PREFERENCES };
  const payload = raw as UiStylePayload;
  return {
    uiStyle: normalizeUiStyle(payload.uiStyle ?? payload.style),
    surfaceTone: normalizeSurfaceTone(payload.surfaceTone ?? payload.tone),
    oledBlack: normalizeOledBlack(payload.oledBlack ?? payload.oled),
    radiusStep: normalizeRadiusStep(payload.radiusStep ?? payload.radius),
  };
}

function readStoredPreferences(): UiStylePreferences {
  if (typeof window === "undefined") return { ...DEFAULT_UI_STYLE_PREFERENCES };
  try {
    const raw = window.localStorage.getItem(UI_STYLE_STORAGE_KEY);
    if (!raw) return { ...DEFAULT_UI_STYLE_PREFERENCES };
    return normalizeUiStylePreferences(JSON.parse(raw));
  } catch {
    return { ...DEFAULT_UI_STYLE_PREFERENCES };
  }
}

function persistPreferences(preferences: UiStylePreferences) {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(UI_STYLE_STORAGE_KEY, JSON.stringify(preferences));
  } catch {
    // 存储不可用（隐私模式等）时只影响跨窗口同步，不影响当前窗口
  }
}

function applyColorScheme(mode: string | null | undefined) {
  if (typeof document === "undefined") return;
  const normalized = String(mode || "").trim().toLowerCase();
  if (normalized === "dark" || normalized === "light") {
    document.documentElement.setAttribute("data-pai-color-scheme", normalized);
  }
}

function syncColorSchemeFromThemeAttribute() {
  if (typeof document === "undefined") return;
  const themeName = document.documentElement.getAttribute("data-theme") || "";
  if (themeName === "generated") return; // 生成主题的明暗由 pai:theme-applied 事件给出
  applyColorScheme(isDarkAppTheme(themeName) ? "dark" : "light");
}

/**
 * 把外观偏好写到根节点属性上。所有 modern 样式都只认这些属性，
 * 不触碰 classic 模式下的任何 DOM。
 */
export function applyUiStylePreferences(raw: unknown): UiStylePreferences {
  const preferences = normalizeUiStylePreferences(raw);
  uiStylePreferences.value = preferences;
  if (typeof document !== "undefined") {
    const root = document.documentElement;
    root.setAttribute("data-ui-style", preferences.uiStyle);
    root.setAttribute("data-surface-tone", preferences.surfaceTone);
    root.setAttribute("data-oled-black", preferences.oledBlack ? "true" : "false");
    root.setAttribute("data-radius-step", String(preferences.radiusStep));
    root.style.setProperty("--pai-radius-step", `${preferences.radiusStep}px`);
  }
  return preferences;
}

function emitChanged(preferences: UiStylePreferences) {
  void emitTransportEvent(UI_STYLE_SYNC_EVENT, preferences).catch((error) => {
    console.warn("[界面风格] 同步外观变化失败", error);
  });
}

export function setUiStylePreferences(patch: Partial<UiStylePreferences>): UiStylePreferences {
  const next = normalizeUiStylePreferences({
    ...uiStylePreferences.value,
    ...patch,
  });
  const current = uiStylePreferences.value;
  const changed =
    next.uiStyle !== current.uiStyle
    || next.surfaceTone !== current.surfaceTone
    || next.oledBlack !== current.oledBlack
    || next.radiusStep !== current.radiusStep;
  applyUiStylePreferences(next);
  persistPreferences(next);
  if (changed) emitChanged(next);
  return next;
}

function handleStorageEvent(event: StorageEvent) {
  if (event.key !== UI_STYLE_STORAGE_KEY) return;
  if (!event.newValue) {
    applyUiStylePreferences(DEFAULT_UI_STYLE_PREFERENCES);
    return;
  }
  try {
    applyUiStylePreferences(JSON.parse(event.newValue));
  } catch {
    // 忽略损坏的存档
  }
}

function handleThemeApplied(event: Event) {
  const detail = (event as CustomEvent).detail;
  applyColorScheme(typeof detail === "string" ? detail : null);
}

export function initUiStyleAppearance() {
  if (initialized) return;
  initialized = true;
  applyUiStylePreferences(readStoredPreferences());
  syncColorSchemeFromThemeAttribute();
  if (typeof window === "undefined") return;
  window.addEventListener("storage", handleStorageEvent);
  window.addEventListener("pai:theme-applied", handleThemeApplied);
  if (typeof MutationObserver !== "undefined" && typeof document !== "undefined") {
    themeObserver = new MutationObserver(() => syncColorSchemeFromThemeAttribute());
    themeObserver.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  }
  eventUnlisten = onTransportNotification<UiStylePayload>(UI_STYLE_SYNC_EVENT, (payload) => {
    applyUiStylePreferences(payload);
    persistPreferences(uiStylePreferences.value);
  });
}

export function useUiStyleAppearance() {
  initUiStyleAppearance();
  return {
    uiStylePreferences,
    setUiStylePreferences,
  };
}
