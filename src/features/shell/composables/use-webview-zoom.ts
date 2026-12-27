import { ref } from "vue";
import {
  emitTransportEvent,
  onTransportNotification,
  setCurrentWebviewZoom,
} from "../../../services/tauri-api";

const WEBVIEW_ZOOM_STORAGE_KEY = "easy-call.webview-zoom.v1";
const LEGACY_UI_SIZE_STORAGE_KEY = "easy-call.ui-size.v1";
const WEBVIEW_ZOOM_HINT_HIDE_MS = 900;
const WEBVIEW_ZOOM_HINT_ELEMENT_ID = "easy-call-webview-zoom-hint";

export const WEBVIEW_ZOOM_PERCENT_OPTIONS = [100, 110, 115, 120, 125, 150] as const;
export const WEBVIEW_ZOOM_DEFAULT_PERCENT = 100;
export type WebviewZoomPercent = (typeof WEBVIEW_ZOOM_PERCENT_OPTIONS)[number];

type WebviewZoomPayload = {
  percent?: unknown;
};

const LEGACY_VALUE_MAP: Record<string, number> = {
  small: 100,
  compact: 100,
  default: 100,
  large: 120,
  extraLarge: 150,
  xlarge: 150,
};

const webviewZoomPercent = ref<number>(WEBVIEW_ZOOM_DEFAULT_PERCENT);
let initialized = false;
let eventUnlisten: (() => void) | null = null;
let hintHideTimer: ReturnType<typeof window.setTimeout> | null = null;
let applyChain: Promise<void> = Promise.resolve();

/** 就近归入六档缩放百分比；旧字号预设与旧四档值也走同一套归一化。 */
export function normalizeWebviewZoomPercent(value: unknown): number {
  if (value == null || (typeof value === "string" && !value.trim())) {
    return WEBVIEW_ZOOM_DEFAULT_PERCENT;
  }
  const raw = typeof value === "string" ? value.trim() : value;
  if (typeof raw === "string") {
    const legacy = LEGACY_VALUE_MAP[raw] ?? LEGACY_VALUE_MAP[raw.toLowerCase()];
    if (legacy != null) return legacy;
  }
  const numeric = Math.round(Number(raw));
  if (!Number.isFinite(numeric)) return WEBVIEW_ZOOM_DEFAULT_PERCENT;
  return WEBVIEW_ZOOM_PERCENT_OPTIONS.reduce(
    (best, item) => (Math.abs(item - numeric) < Math.abs(best - numeric) ? item : best),
    WEBVIEW_ZOOM_DEFAULT_PERCENT,
  );
}

export function webviewZoomOptionIndex(value: unknown): number {
  const normalized = normalizeWebviewZoomPercent(value);
  const index = WEBVIEW_ZOOM_PERCENT_OPTIONS.findIndex((item) => item === normalized);
  return index >= 0 ? index : 2;
}

function readStoredWebviewZoomPercent(): number {
  if (typeof window === "undefined") return WEBVIEW_ZOOM_DEFAULT_PERCENT;
  const stored = window.localStorage.getItem(WEBVIEW_ZOOM_STORAGE_KEY);
  if (stored != null) return normalizeWebviewZoomPercent(stored);
  const legacy = window.localStorage.getItem(LEGACY_UI_SIZE_STORAGE_KEY);
  if (legacy != null) {
    const migrated = normalizeWebviewZoomPercent(legacy);
    persistWebviewZoomPercent(migrated);
    return migrated;
  }
  return WEBVIEW_ZOOM_DEFAULT_PERCENT;
}

function persistWebviewZoomPercent(percent: number) {
  if (typeof window === "undefined") return;
  window.localStorage.setItem(WEBVIEW_ZOOM_STORAGE_KEY, String(percent));
}

export function applyWebviewZoomToCurrentWindow(percent: number): Promise<void> {
  const normalized = normalizeWebviewZoomPercent(percent);
  const factor = normalized / 100;
  // 连续滚轮/键盘会连发多次缩放请求，串行执行保证最后一次才落到 WebView 上。
  applyChain = applyChain
    .catch(() => undefined)
    .then(() => setCurrentWebviewZoom(factor))
    .catch((error) => {
      console.error("[外观] WebView 缩放失败", error);
    });
  return applyChain;
}

function syncWebviewZoomPercentFromOtherWindow(value: unknown) {
  const percent = normalizeWebviewZoomPercent(value);
  if (percent === webviewZoomPercent.value) return;
  webviewZoomPercent.value = percent;
  persistWebviewZoomPercent(percent);
  void applyWebviewZoomToCurrentWindow(percent);
}

function handleStorageEvent(event: StorageEvent) {
  if (event.key === WEBVIEW_ZOOM_STORAGE_KEY) {
    syncWebviewZoomPercentFromOtherWindow(event.newValue);
  }
}

function hasWebviewZoomModifier(event: WheelEvent | KeyboardEvent) {
  return !!event.ctrlKey || !!event.metaKey;
}

function ensureWebviewZoomHintElement(): HTMLElement | null {
  if (typeof document === "undefined") return null;
  const existing = document.getElementById(WEBVIEW_ZOOM_HINT_ELEMENT_ID);
  if (existing) return existing;
  const el = document.createElement("div");
  el.id = WEBVIEW_ZOOM_HINT_ELEMENT_ID;
  el.setAttribute("role", "status");
  el.setAttribute("aria-live", "polite");
  el.style.cssText = [
    "position:fixed",
    "left:50%",
    "top:50%",
    "transform:translate(-50%,-50%) scale(0.96)",
    "z-index:2147483000",
    "min-width:4.5rem",
    "padding:0.7rem 1.1rem",
    "border-radius:9999px",
    "border:1px solid color-mix(in oklab, var(--color-base-content) 18%, transparent)",
    "background:color-mix(in oklab, var(--color-base-100) 88%, transparent)",
    "color:var(--color-base-content)",
    "box-shadow:0 10px 30px color-mix(in oklab, var(--color-base-content) 18%, transparent)",
    "backdrop-filter:blur(8px)",
    "font-size:1.25rem",
    "font-weight:700",
    "font-variant-numeric:tabular-nums",
    "letter-spacing:0.01em",
    "line-height:1",
    "text-align:center",
    "pointer-events:none",
    "opacity:0",
    "transition:opacity 120ms ease, transform 120ms ease",
  ].join(";");
  document.body.appendChild(el);
  return el;
}

export function showWebviewZoomHint(percent: number) {
  if (typeof document === "undefined" || typeof window === "undefined") return;
  const el = ensureWebviewZoomHintElement();
  if (!el) return;
  el.textContent = `${normalizeWebviewZoomPercent(percent)}%`;
  el.style.opacity = "1";
  el.style.transform = "translate(-50%, -50%) scale(1)";
  if (hintHideTimer) {
    window.clearTimeout(hintHideTimer);
    hintHideTimer = null;
  }
  hintHideTimer = window.setTimeout(() => {
    el.style.opacity = "0";
    el.style.transform = "translate(-50%, -50%) scale(0.96)";
    hintHideTimer = null;
  }, WEBVIEW_ZOOM_HINT_HIDE_MS);
}

export function setWebviewZoomPercent(value: unknown): number {
  const percent = normalizeWebviewZoomPercent(value);
  const changed = webviewZoomPercent.value !== percent;
  webviewZoomPercent.value = percent;
  persistWebviewZoomPercent(percent);
  void applyWebviewZoomToCurrentWindow(percent);
  if (changed) {
    void emitTransportEvent("webviewZoom.changed", { percent }).catch((error) => {
      console.warn("[外观] 同步缩放比例失败", error);
    });
  }
  return percent;
}

export function stepWebviewZoomPercent(direction: number): number {
  const currentIndex = webviewZoomOptionIndex(webviewZoomPercent.value);
  const nextIndex = Math.min(
    WEBVIEW_ZOOM_PERCENT_OPTIONS.length - 1,
    Math.max(0, currentIndex + (direction > 0 ? 1 : -1)),
  );
  const next = setWebviewZoomPercent(WEBVIEW_ZOOM_PERCENT_OPTIONS[nextIndex]);
  showWebviewZoomHint(next);
  return next;
}

function resetWebviewZoomPercent() {
  setWebviewZoomPercent(WEBVIEW_ZOOM_DEFAULT_PERCENT);
  showWebviewZoomHint(WEBVIEW_ZOOM_DEFAULT_PERCENT);
}

function handleGlobalWebviewZoomWheel(event: WheelEvent) {
  if (!hasWebviewZoomModifier(event)) return;
  event.preventDefault();
  event.stopPropagation();
  stepWebviewZoomPercent(event.deltaY < 0 ? 1 : -1);
}

function handleGlobalWebviewZoomKeydown(event: KeyboardEvent) {
  if (!hasWebviewZoomModifier(event)) return;
  const key = String(event.key || "").trim();
  if (key === "+" || key === "=") {
    event.preventDefault();
    stepWebviewZoomPercent(1);
    return;
  }
  if (key === "-" || key === "_") {
    event.preventDefault();
    stepWebviewZoomPercent(-1);
    return;
  }
  if (key === "0") {
    event.preventDefault();
    resetWebviewZoomPercent();
  }
}

export function initWebviewZoom() {
  if (initialized) return;
  initialized = true;
  const stored = readStoredWebviewZoomPercent();
  webviewZoomPercent.value = stored;
  void applyWebviewZoomToCurrentWindow(stored);
  if (typeof window === "undefined") return;
  window.addEventListener("storage", handleStorageEvent);
  window.addEventListener("wheel", handleGlobalWebviewZoomWheel, { passive: false, capture: true });
  window.addEventListener("keydown", handleGlobalWebviewZoomKeydown);
  eventUnlisten = onTransportNotification<WebviewZoomPayload>("webviewZoom.changed", (payload) => {
    syncWebviewZoomPercentFromOtherWindow(payload?.percent);
  });
}

export function useWebviewZoom() {
  initWebviewZoom();
  return { webviewZoomPercent, setWebviewZoomPercent, stepWebviewZoomPercent };
}
