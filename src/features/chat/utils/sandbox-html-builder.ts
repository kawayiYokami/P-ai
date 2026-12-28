// ==================== 交互式沙箱 HTML 构建 ====================
// 为 LLM 生成的 HTML 注入 CSP、透明底座与 Bridge 通信脚本，
// 产出可直接交给 iframe srcdoc 的完整文档。

/** 可交互沙箱的唯一代码块语言标记：html-widget */
export const INTERACTIVE_HTML_LANG_PATTERN = /^html-widget$/i;

export function isInteractiveHtmlLang(lang: string): boolean {
  return INTERACTIVE_HTML_LANG_PATTERN.test(String(lang || "").trim());
}

/** 普通 html 代码块可通过「交互预览」升级为沙箱运行 */
export function isPlainHtmlLang(lang: string): boolean {
  return /^html?$/i.test(String(lang || "").trim());
}

/**
 * ```html-widget 围栏里的两种内容形态：
 * - 完整自包含 HTML → 内联渲染
 * - 一行 html/svg 文件绝对路径 → 读磁盘挂载（页面可以很大、可以多轮重写而不动消息正文）
 */
export function extractWidgetEmbedPath(code: string): string | null {
  const raw = String(code || "").trim();
  if (!raw) return null;
  if (raw.includes("<") || raw.includes("\n")) return null;
  const path = raw.replace(/^[`"']+|[`"']+$/g, "").trim();
  if (!path) return null;
  if (!/\.(html?|svg)$/i.test(path)) return null;
  if (!/^(?:[a-zA-Z]:[\\/]|\\\\|\/)/.test(path)) return null;
  return path;
}

/** 交互式组件规范约定的消息类型；模型自带脚本与注入 bridge 共用 */
export const SANDBOX_MESSAGE_TYPE_WIDGET_RESIZE = "widget-resize";
export const SANDBOX_MESSAGE_TYPE_WIDGET_ERROR = "widget-error";
export const SANDBOX_MESSAGE_TYPE_WIDGET_THEME = "widget-theme";

export interface SandboxThemeTokens {
  isDark?: boolean;
  textPrimary?: string;
  textSecondary?: string;
  surfaceCard?: string;
  surfaceHover?: string;
  borderSubtle?: string;
}

export const SANDBOX_MIN_HEIGHT = 120;
export const SANDBOX_MAX_HEIGHT = 640;

const SANDBOX_HEIGHT_CACHE_MAX = 200;
const sandboxHeightCache = new Map<string, number>();

/** 为内联 HTML 内容生成轻量缓存键，用于虚拟列表卸载重挂载时首帧按原高度占位，避免滚动跳动 */
export function hashSandboxCode(code: string): string {
  const input = String(code || "");
  let hash = 0x811c9dc5;
  for (let i = 0; i < input.length; i += 1) {
    hash ^= input.charCodeAt(i);
    hash = Math.imul(hash, 0x01000193);
  }
  return `${input.length}:${(hash >>> 0).toString(36)}`;
}

export function getCachedSandboxHeight(key: string): number | undefined {
  if (!key) return undefined;
  const cached = sandboxHeightCache.get(key);
  if (cached !== undefined) {
    sandboxHeightCache.delete(key);
    sandboxHeightCache.set(key, cached);
  }
  return cached;
}

export function setCachedSandboxHeight(key: string, height: number): void {
  if (!key || !Number.isFinite(height) || height <= 0) return;
  if (sandboxHeightCache.has(key)) sandboxHeightCache.delete(key);
  sandboxHeightCache.set(key, height);
  if (sandboxHeightCache.size > SANDBOX_HEIGHT_CACHE_MAX) {
    const oldest = sandboxHeightCache.keys().next().value;
    if (oldest !== undefined) sandboxHeightCache.delete(oldest);
  }
}

// srcdoc 是隔离文档，拿不到宿主的 --text-* 等字号令牌，基础字号只能写死。
const SANDBOX_BASE_FONT_PX = 13;

// 规范要求零外部依赖：只允许内联脚本/样式与 data: 资源，所有 CDN 与字体外链一律不放行。
const SANDBOX_CSP = [
  "default-src 'none'",
  "script-src 'unsafe-inline'",
  "style-src 'unsafe-inline'",
  "font-src data:",
  "img-src data: blob:",
  "connect-src 'none'",
  "frame-src 'none'",
  "worker-src blob:",
  "object-src 'none'",
  "base-uri 'none'",
  "form-action 'none'",
].join("; ");

/** 注入沙箱内部的 Bridge 脚本：高度上报与错误上报，只使用规范里的两种消息 */
function buildBridgeScript(): string {
  return `<script data-pai-bridge="true">
(function () {
  var lastHeight = -1;
  function reportHeight() {
    var body = document.body;
    // 只测 body 内容高度；documentElement 尺寸受 iframe 高度影响，会回环
    var height = body ? Math.max(body.scrollHeight, body.offsetHeight) : 0;
    if (!isFinite(height) || height <= 0) return;
    var rounded = Math.ceil(height);
    if (rounded === lastHeight) return;
    lastHeight = rounded;
    try {
      window.parent.postMessage({ type: "widget-resize", height: rounded }, "*");
    } catch (e) { /* noop */ }
  }
  function reportError(message) {
    try {
      window.parent.postMessage({ type: "widget-error", message: String(message || "未知错误") }, "*");
    } catch (e) { /* noop */ }
  }
  window.addEventListener("error", function (event) {
    var detail = event && event.message ? event.message : "脚本运行错误";
    if (event && event.filename) detail += " (" + event.filename + ":" + event.lineno + ")";
    reportError(detail);
  }, true);
  window.addEventListener("unhandledrejection", function (event) {
    var reason = event && event.reason;
    reportError("未处理的 Promise 拒绝: " + (reason && reason.message ? reason.message : reason));
  });
  window.addEventListener("message", function (event) {
    if (event.source !== window.parent) return;
    var data = event.data;
    if (!data || typeof data !== "object" || data.type !== "widget-theme") return;
    var tokens = data.tokens;
    if (!tokens || typeof tokens !== "object") return;
    var rootStyle = document.documentElement && document.documentElement.style;
    if (!rootStyle) return;
    if (typeof tokens.isDark === "boolean") {
      var scheme = tokens.isDark ? "dark" : "light";
      rootStyle.colorScheme = scheme;
      if (document.body && document.body.style) {
        document.body.style.colorScheme = scheme;
      }
      var overrideStyle = document.querySelector("style[data-pai-theme-override]");
      if (overrideStyle) {
        overrideStyle.textContent = ":root, html, body { color-scheme: " + scheme + "; }";
      }
    }
    var varMap = {
      textPrimary: "--text-primary",
      textSecondary: "--text-secondary",
      surfaceCard: "--surface-card",
      surfaceHover: "--surface-hover",
      borderSubtle: "--border-subtle",
    };
    for (var key in varMap) {
      if (typeof tokens[key] === "string" && tokens[key]) {
        rootStyle.setProperty(varMap[key], tokens[key]);
      }
    }
  });
  if (typeof ResizeObserver === "function") {
    var observer = null;
    var observe = function () {
      if (!document.body) return;
      observer = new ResizeObserver(reportHeight);
      observer.observe(document.body);
    };
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", observe);
    } else {
      observe();
    }
  }
  document.addEventListener("DOMContentLoaded", reportHeight);
  window.addEventListener("load", reportHeight);
})();
<\/script>`;
}

function sanitizeCssValue(value: string | undefined, fallback: string): string {
  const cleaned = String(value || "").replace(/[;{}\n\r<>]/g, "").trim();
  return cleaned || fallback;
}

/** 固定透明底座：按宿主明暗注入 CSS 变量与 color-scheme，深浅切换同步更新 */
function buildBaseStyle(themeTokens?: SandboxThemeTokens): string {
  const hasExplicitTheme = typeof themeTokens?.isDark === "boolean";
  const colorScheme = themeTokens?.isDark === true
    ? "dark"
    : themeTokens?.isDark === false
      ? "light"
      : "light dark";
  const defaultPrimary = themeTokens?.isDark === true ? "#e6e8ee" : "#1f2328";
  const defaultSecondary = themeTokens?.isDark === true
    ? "rgba(230, 232, 238, 0.72)"
    : "rgba(31, 35, 40, 0.68)";
  const defaultCard = themeTokens?.isDark === true
    ? "rgba(255, 255, 255, 0.06)"
    : "rgba(0, 0, 0, 0.04)";
  const defaultHover = themeTokens?.isDark === true
    ? "rgba(255, 255, 255, 0.11)"
    : "rgba(0, 0, 0, 0.08)";
  const defaultBorder = themeTokens?.isDark === true
    ? "rgba(255, 255, 255, 0.18)"
    : "rgba(0, 0, 0, 0.16)";

  const varsBlock = hasExplicitTheme
    ? `
  --text-primary: ${sanitizeCssValue(themeTokens?.textPrimary, defaultPrimary)};
  --text-secondary: ${sanitizeCssValue(themeTokens?.textSecondary, defaultSecondary)};
  --surface-card: ${sanitizeCssValue(themeTokens?.surfaceCard, defaultCard)};
  --surface-hover: ${sanitizeCssValue(themeTokens?.surfaceHover, defaultHover)};
  --border-subtle: ${sanitizeCssValue(themeTokens?.borderSubtle, defaultBorder)};`
    : "";

  return `<style data-pai-base="true">
:root {
  color-scheme: ${colorScheme};${varsBlock}
}
html, body {
  margin: 0;
  padding: 0;
  background: transparent;
  overflow: hidden;
  color: ${hasExplicitTheme ? "var(--text-primary)" : "var(--text-primary, CanvasText)"};
  font-family: system-ui, sans-serif;
  font-size: ${SANDBOX_BASE_FONT_PX}px;
  line-height: 1.5;
}
</style>`;
}

/** 若宿主明确了明暗模式，则在 head 末尾钉住 color-scheme，避免组件内置 light dark 在系统/应用反相时抢覆盖 */
function buildThemeOverrideStyle(themeTokens?: SandboxThemeTokens): string {
  if (typeof themeTokens?.isDark !== "boolean") return "";
  const colorScheme = themeTokens.isDark ? "dark" : "light";
  return `<style data-pai-theme-override="true">
:root, html, body { color-scheme: ${colorScheme}; }
</style>`;
}

function injectBeforeHeadClose(html: string, payload: string): string {
  if (!payload) return html;
  const headClose = html.match(/<\/head\s*>/i);
  if (headClose) {
    const index = headClose.index || 0;
    return `${html.slice(0, index)}\n${payload}\n${html.slice(index)}`;
  }
  return injectIntoHead(html, payload);
}

function injectIntoHead(html: string, payload: string): string {
  const headMatch = html.match(/<head[^>]*>/i);
  if (headMatch) {
    const index = (headMatch.index || 0) + headMatch[0].length;
    return `${html.slice(0, index)}\n${payload}${html.slice(index)}`;
  }
  const htmlMatch = html.match(/<html[^>]*>/i);
  if (htmlMatch) {
    const index = (htmlMatch.index || 0) + htmlMatch[0].length;
    return `${html.slice(0, index)}\n<head>\n${payload}\n</head>${html.slice(index)}`;
  }
  return `${payload}\n${html}`;
}

function injectCsp(html: string): string {
  const cspMeta = `<meta http-equiv="Content-Security-Policy" content="${SANDBOX_CSP}">`;
  const existing = html.match(/<meta[^>]+http-equiv=["']?Content-Security-Policy["']?[^>]*>/i);
  if (existing) {
    return html.replace(existing[0], cspMeta);
  }
  return injectIntoHead(html, cspMeta);
}

function injectBridge(html: string, bridgeScript: string): string {
  const bodyClose = html.match(/<\/body\s*>/i);
  if (bodyClose) {
    const index = bodyClose.index || 0;
    return `${html.slice(0, index)}\n${bridgeScript}\n${html.slice(index)}`;
  }
  return `${html}\n${bridgeScript}`;
}

/**
 * 构建沙箱 srcdoc：补齐文档骨架 → 注入 CSP → 注入透明底座与主题令牌 → 注入 Bridge 脚本。
 */
export function buildSandboxSrcdoc(rawCode: string, themeTokens?: SandboxThemeTokens): string {
  const code = String(rawCode || "").trim();
  if (!code) return "";
  const hasDocument = /<html[\s>]/i.test(code) || /<!doctype/i.test(code);
  let html = hasDocument
    ? code
    : `<!DOCTYPE html>\n<html>\n<head><meta charset="utf-8"></head>\n<body>\n${code}\n</body>\n</html>`;
  html = injectCsp(html);
  html = injectIntoHead(html, buildBaseStyle(themeTokens));
  html = injectBeforeHeadClose(html, buildThemeOverrideStyle(themeTokens));
  html = injectBridge(html, buildBridgeScript());
  return html;
}
