import { createApp, h, nextTick } from "vue";
import { createI18n } from "vue-i18n";
import { domToPng } from "modern-screenshot";
import { i18n as appI18n } from "../../../i18n";
import { readTransportChatImage } from "../../../services/tauri-api";
import type {
  ChatActivityItem,
  ChatMessageBlock,
  ChatMessageImageEntry,
} from "../../../types/app";
import { stripToolcallMarkers } from "../../../utils/chat-message-semantics";
import { useChatMessageAppearance } from "../../shell/composables/use-chat-message-appearance";
import ShareDocument from "../components/ShareDocument.vue";
import projectQrUrl from "../../../assets/pai-project-qr.png";
import appIconUrl from "../../../../src-tauri/icons/128x128.png";
import type {
  ChatExportImageInput,
  ChatExportInput,
  ChatExportMessage,
  ChatExportResult,
} from "./chat-export-types";

const t = appI18n.global.t;

export const SHARE_PROJECT_URL = "https://github.com/kawayiYokami/P-ai";
export const SHARE_EXPORT_WIDTH = 760;

export function isDarkShareTheme(themeName: string, colorScheme: string): boolean {
  const theme = String(themeName || "").trim().toLowerCase();
  const scheme = String(colorScheme || "").trim().toLowerCase();
  return scheme.split(/\s+/).includes("dark")
    || ["dark", "dracula", "business", "dim", "crimson", "forest"].includes(theme);
}

function formatShareTime(input?: string): string {
  const raw = String(input || "").trim();
  if (!raw) return "";
  const date = new Date(raw);
  if (Number.isNaN(date.getTime())) return raw;
  return date.toLocaleString("zh-CN", {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function isOwnExportMessage(message: ChatExportMessage): boolean {
  if (message.remoteImOrigin) return false;
  if (String(message.role || "").trim() === "user") return true;
  return String(message.speakerAgentId || "").trim() === "user-persona";
}

async function fetchAsDataUrl(raw: string): Promise<string> {
  const response = await fetch(raw);
  if (!response.ok) return raw;
  const blob = await response.blob();
  return await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result || ""));
    reader.onerror = () => reject(new Error("asset read failed"));
    reader.readAsDataURL(blob);
  });
}

async function resolveAssetToDataUrl(
  raw: string,
  unresolvedAssets: string[],
): Promise<string> {
  const value = String(raw || "").trim();
  if (!value) return "";
  if (value.startsWith("data:")) return value;
  try {
    return await fetchAsDataUrl(value);
  } catch (error) {
    unresolvedAssets.push(value);
    console.warn("[分享导出] 资源未内联，已跳过", {
      task: "resolveAssetToDataUrl",
      url: value,
      error: String(error),
    });
    return "";
  }
}

async function resolveExportImageSrc(
  image: ChatExportImageInput,
  unresolvedAssets: string[],
): Promise<string> {
  const mime = String(image.mime || "").trim() || "image/png";
  const bytesBase64 = String(image.bytesBase64 || "").trim();
  if (bytesBase64) return `data:${mime};base64,${bytesBase64}`;
  const src = String(image.src || "").trim();
  if (src) return await resolveAssetToDataUrl(src, unresolvedAssets);
  const mediaRef = String(image.mediaRef || "").trim();
  if (!mediaRef) return "";
  try {
    const legacyMarker = mediaRef.startsWith("@media:") || mediaRef.startsWith("@download:");
    const result = await readTransportChatImage({
      ...(legacyMarker ? { mediaRef } : { path: mediaRef }),
      mime,
      original: true,
    });
    return String(result?.dataUrl || "").trim();
  } catch (error) {
    unresolvedAssets.push(mediaRef);
    console.warn("[分享导出] 读取图片数据失败，已跳过", {
      task: "resolveExportImageSrc",
      mediaRef,
      mime,
      error: String(error),
    });
    return "";
  }
}

/** data URL 拆成 { mime, bytesBase64 }：ChatMessageImageEntry 吃的就是这个形态 */
function dataUrlToImageEntry(dataUrl: string): ChatMessageImageEntry | null {
  const match = /^data:([^;,]+);base64,(.+)$/i.exec(String(dataUrl || "").trim());
  if (!match) return null;
  return { mime: match[1], bytesBase64: match[2] };
}

/** 图片一律落成内联 base64：离机文件读不到 mediaRef，也读不到应用内地址 */
async function resolveBlockImages(
  images: ChatMessageImageEntry[] | undefined,
  unresolvedAssets: string[],
): Promise<ChatMessageImageEntry[]> {
  const list = Array.isArray(images) ? images : [];
  const resolved = await Promise.all(list.map(async (image) => {
    const bytesBase64 = String(image?.bytesBase64 || "").trim();
    if (bytesBase64 && !bytesBase64.startsWith("@")) return image;
    const src = await resolveExportImageSrc({
      mime: String(image?.mime || "").trim() || "image/png",
      mediaRef: String(image?.mediaRef || "").trim(),
    }, unresolvedAssets);
    const entry = src ? dataUrlToImageEntry(src) : null;
    return entry ? { ...image, ...entry } : null;
  }));
  return resolved.filter((item): item is ChatMessageImageEntry => !!item);
}

function exportToolCalls(
  message: ChatExportMessage,
): Array<{ name: string; argsText: string; status?: "doing" | "done" }> {
  return (message.toolCalls || [])
    .map((tool) => ({
      name: String(tool?.name || "").trim(),
      argsText: String(tool?.argsText || "").trim(),
      status: tool?.status === "doing" ? "doing" as const : "done" as const,
    }))
    .filter((tool) => !!tool.name);
}

/**
 * 纯 JSON 入参 → 真实 `ChatMessageBlock`。
 *
 * 导出与界面共用同一棵组件树，所以这里不再产出「分享专用」的简化条目，
 * 而是把 JSON 里的字段摊平成一个消息块，交给 `ChatMessageItem` 渲染。
 */
function blockFromExportMessage(
  message: ChatExportMessage,
  index: number,
  images: ChatMessageImageEntry[],
): ChatMessageBlock {
  const id = String(message.id || `share-${index}`).trim() || `share-${index}`;
  const own = isOwnExportMessage(message);
  const thinkingText = String(message.activityThinkingText || "").trim();
  const toolCalls = exportToolCalls(message);
  const reasoningCharCount = Number(message.activityReasoningCharCount || 0)
    || (thinkingText ? thinkingText.length : 0);

  const activityItems: ChatActivityItem[] = [];
  if (thinkingText) {
    activityItems.push({ kind: "reasoning", id: `${id}-reasoning`, text: thinkingText, running: false });
  }
  toolCalls.forEach((tool, toolIndex) => {
    activityItems.push({
      kind: "tool",
      id: `${id}-tool-${toolIndex}`,
      toolCallId: `${id}-call-${toolIndex}`,
      name: tool.name,
      argsText: tool.argsText,
      status: tool.status,
    });
  });

  const activityToolCountsByName: Record<string, number> = {};
  toolCalls.forEach((tool) => {
    activityToolCountsByName[tool.name] = (activityToolCountsByName[tool.name] || 0) + 1;
  });

  return {
    id,
    sourceMessageId: id,
    role: own ? "user" : "assistant",
    isStreaming: false,
    streamSegments: [],
    streamTail: "",
    streamAnimatedDelta: "",
    speakerAgentId: String(message.speakerAgentId || "").trim(),
    createdAt: String(message.createdAt || "").trim() || undefined,
    mentions: [],
    text: stripToolcallMarkers(String(message.text || "")),
    images,
    audios: [],
    attachmentFiles: (message.attachmentFiles || [])
      .map((item) => {
        const fileName = (typeof item === "string" ? item : String(item?.fileName || "")).trim();
        return fileName ? { fileName, path: "" } : null;
      })
      .filter((item): item is { fileName: string; path: string } => !!item),
    remoteImOrigin: message.remoteImOrigin
      ? {
        senderName: String(message.remoteImOrigin.senderName || "").trim(),
        remoteContactName: String(message.remoteImOrigin.remoteContactName || "").trim(),
        remoteContactType: "",
        channelId: "",
        contactId: "",
      }
      : undefined,
    toolCallCount: toolCalls.length,
    lastToolName: toolCalls.length > 0 ? toolCalls[toolCalls.length - 1].name : "",
    toolCalls,
    activityItems,
    activityReasoningCharCount: Math.max(0, reasoningCharCount),
    activityToolCountsByName,
    activityRunning: false,
    activityStatus: "idle",
    contentBlocks: [{
      reasoning: thinkingText,
      reasoningCharCount: Math.max(0, reasoningCharCount),
      text: "",
      tools: toolCalls.map((tool, toolIndex) => ({
        toolCallId: `${id}-call-${toolIndex}`,
        name: tool.name,
        argsText: tool.argsText,
        status: tool.status,
      })),
    }],
  };
}

/**
 * 把输入投影成文档要渲染的消息块。
 *
 * 生产路径直接吃调用方手里的真实 `ChatMessageBlock[]`（界面里在用的那份），
 * 纯 JSON 路径则把消息摊平成同一种块——两条路之后共用同一棵组件树。
 */
export async function projectChatExportBlocks(
  input: ChatExportInput,
): Promise<{ blocks: ChatMessageBlock[]; unresolvedAssets: string[] }> {
  const unresolvedAssets: string[] = [];

  const sourceBlocks = Array.isArray(input.blocks) ? input.blocks : [];
  if (sourceBlocks.length > 0) {
    const blocks = await Promise.all(sourceBlocks.map(async (block) => ({
      ...block,
      // 静态文件里没有流式，也没有悬停才露出的用量浮层
      isStreaming: false,
      streamSegments: [],
      streamTail: "",
      streamAnimatedDelta: "",
      turnUsage: undefined,
      images: await resolveBlockImages(block.images, unresolvedAssets),
    })));
    return { blocks, unresolvedAssets };
  }

  const blocks = await Promise.all((input.messages || []).map(async (message, index) => {
    const resolved = await Promise.all((message.images || []).map(async (image, imageIndex) => {
      const src = await resolveExportImageSrc(image, unresolvedAssets);
      const entry = src ? dataUrlToImageEntry(src) : null;
      if (!entry) return null;
      const name = String(image.alt || "").trim() || `image-${index + 1}-${imageIndex + 1}`;
      const withName: ChatMessageImageEntry = { ...entry, name };
      return withName;
    }));
    const images = await resolveBlockImages(
      resolved.filter((item) => item !== null),
      unresolvedAssets,
    );
    return blockFromExportMessage(message, index, images);
  }));

  if (unresolvedAssets.length > 0) {
    console.warn("[分享导出] 资源未内联清单", {
      task: "projectChatExportBlocks",
      unresolvedAssets: unresolvedAssets.slice(0, 20),
      unresolvedCount: unresolvedAssets.length,
    });
  }
  return { blocks, unresolvedAssets };
}

/**
 * 导出 HTML 必须自包含：生产构建的样式是 /assets 下的独立 CSS 文件，
 * link.href 在应用内解析成 tauri.localhost 地址，文件存到桌面后双击打开
 * 链接全部失效。所以这里遍历 document.styleSheets 把规则文本读出来内联，
 * 规则里的 url(...) 相对资源再取回来转成 data URL 一并内联。
 * 单个资源超过上限或读取失败时保留原引用并记日志，不让整个导出失败。
 */
const SHARE_CSS_ASSET_INLINE_MAX_BYTES = 512 * 1024;

type ShareCssCollectContext = {
  assetCache: Map<string, Promise<string>>;
  unresolvedUrls: Set<string>;
  sheetCount: number;
  skippedSheets: string[];
};

async function fetchCssAssetAsDataUrl(url: string): Promise<string> {
  const response = await fetch(url);
  if (!response.ok) {
    throw new Error(`HTTP ${response.status}`);
  }
  const blob = await response.blob();
  if (blob.size > SHARE_CSS_ASSET_INLINE_MAX_BYTES) {
    throw new Error(`资源过大未内联: ${blob.size} bytes`);
  }
  return await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result || ""));
    reader.onerror = () => reject(new Error("css asset read failed"));
    reader.readAsDataURL(blob);
  });
}

function isRemoteCssUrl(raw: string): boolean {
  return raw.startsWith("data:")
    || raw.startsWith("#")
    || raw.startsWith("blob:")
    || raw.startsWith("//")
    || /^https?:\/\//i.test(raw);
}

async function inlineCssUrls(
  cssText: string,
  baseHref: string,
  context: ShareCssCollectContext,
): Promise<string> {
  const pattern = /url\(\s*(?:"([^"]*)"|'([^']*)'|([^)]*?))\s*\)/g;
  let result = "";
  let lastIndex = 0;
  let match: RegExpExecArray | null;
  while ((match = pattern.exec(cssText)) !== null) {
    const raw = String(match[1] ?? match[2] ?? match[3] ?? "").trim();
    result += cssText.slice(lastIndex, match.index);
    lastIndex = match.index + match[0].length;
    if (!raw || isRemoteCssUrl(raw)) {
      result += match[0];
      continue;
    }
    let resolved = "";
    try {
      resolved = new URL(raw, baseHref).href;
    } catch {
      resolved = "";
    }
    if (!resolved) {
      context.unresolvedUrls.add(raw);
      result += match[0];
      continue;
    }
    try {
      let pending = context.assetCache.get(resolved);
      if (!pending) {
        pending = fetchCssAssetAsDataUrl(resolved);
        context.assetCache.set(resolved, pending);
      }
      const dataUrl = await pending;
      result += `url("${dataUrl}")`;
    } catch (error) {
      context.assetCache.delete(resolved);
      context.unresolvedUrls.add(resolved);
      console.warn("[分享导出] CSS 资源未内联，保留原引用", {
        task: "inlineCssUrls",
        url: resolved,
        error: String(error),
      });
      result += match[0];
    }
  }
  result += cssText.slice(lastIndex);
  return result;
}

async function collectSheetCssText(
  sheet: CSSStyleSheet,
  context: ShareCssCollectContext,
): Promise<string> {
  let rules: CSSRuleList;
  try {
    rules = sheet.cssRules;
  } catch (error) {
    // 跨源样式表读不到规则，跳过这张表而不是让整个导出失败
    const href = String(sheet.href || "(style 元素)");
    context.skippedSheets.push(href);
    console.warn("[分享导出] 样式表读取失败，已跳过", {
      task: "collectInlineStyles",
      href,
      error: String(error),
    });
    return "";
  }
  context.sheetCount += 1;
  const baseHref = String(sheet.href || document.baseURI || "");
  const parts: string[] = [];
  for (const rule of Array.from(rules)) {
    if (rule.type === CSSRule.IMPORT_RULE) {
      const importRule = rule as CSSImportRule;
      const importedSheet = importRule.styleSheet;
      if (!importedSheet) continue;
      const importedCss = await collectSheetCssText(importedSheet, context);
      if (!importedCss.trim()) continue;
      const mediaText = String(importRule.media?.mediaText || "").trim();
      parts.push(mediaText ? `@media ${mediaText} {\n${importedCss}\n}` : importedCss);
      continue;
    }
    const cssText = await inlineCssUrls(rule.cssText, baseHref, context);
    if (cssText.trim()) parts.push(cssText);
  }
  return parts.join("\n");
}

type RootCustomProperties = {
  cssText: string;
  count: number;
};

function collectCustomPropertyNamesFromSheet(
  sheet: CSSStyleSheet,
  names: Set<string>,
  depth: number,
): void {
  if (depth > 10) return;
  let rules: CSSRuleList;
  try {
    rules = sheet.cssRules;
  } catch {
    // 跨源表读不到规则，名字收不到就跳过；正文收集时已记过日志
    return;
  }
  for (const rule of Array.from(rules)) {
    const style = (rule as CSSStyleRule).style;
    if (style) {
      for (let index = 0; index < style.length; index += 1) {
        const propertyName = style.item(index);
        if (propertyName.startsWith("--")) names.add(propertyName);
      }
    }
    const nestedRules = (rule as CSSGroupingRule).cssRules;
    if (nestedRules) {
      for (const childRule of Array.from(nestedRules)) {
        collectCustomPropertyNamesFromSheet(
          { cssRules: [childRule] } as unknown as CSSStyleSheet,
          names,
          depth + 1,
        );
      }
    }
    const importedSheet = (rule as CSSImportRule).styleSheet;
    if (importedSheet) {
      collectCustomPropertyNamesFromSheet(importedSheet, names, depth + 1);
    }
  }
}

/**
 * 运行时外观（界面缩放、字体、Markdown 外观）把字号等令牌的实际值写在
 * documentElement 的内联样式上，样式表里只有 var(--app-text-*) 引用、
 * 没有值。导出时必须把这些实际值读出来以 :root 形式内联，否则产物在
 * 别的机器上打开时缩放档位丢失，只剩样式表里的回退值。
 * 导出产物里字号跟随缩放靠这里，不在渲染代码里另写字号数值。
 */
function collectRootCustomProperties(): RootCustomProperties {
  const inlineStyle = document.documentElement.style;
  const computedStyle = getComputedStyle(document.documentElement);
  const names = new Set<string>();
  for (let index = 0; index < inlineStyle.length; index += 1) {
    const propertyName = inlineStyle.item(index);
    if (propertyName.startsWith("--")) names.add(propertyName);
  }
  for (const match of inlineStyle.cssText.matchAll(/--[\w-]+(?=\s*:)/g)) {
    names.add(match[0]);
  }
  const sheets: CSSStyleSheet[] = Array.from(document.styleSheets);
  const adopted = (document as Document & { adoptedStyleSheets?: CSSStyleSheet[] }).adoptedStyleSheets;
  if (Array.isArray(adopted)) {
    sheets.push(...adopted);
  }
  for (const sheet of sheets) {
    if (sheet.disabled) continue;
    collectCustomPropertyNamesFromSheet(sheet, names, 0);
  }
  const declarations: string[] = [];
  for (const name of names) {
    const value = computedStyle.getPropertyValue(name).trim()
      || inlineStyle.getPropertyValue(name).trim();
    if (!value) continue;
    declarations.push(`${name}: ${value};`);
  }
  return {
    count: declarations.length,
    cssText: declarations.length > 0 ? `:root {\n${declarations.join("\n")}\n}` : "",
  };
}

export function collectRootCustomPropertiesCss(): string {
  return collectRootCustomProperties().cssText;
}

export async function collectInlineStyles(): Promise<string> {
  const startedAt = performance.now();
  const context: ShareCssCollectContext = {
    assetCache: new Map(),
    unresolvedUrls: new Set(),
    sheetCount: 0,
    skippedSheets: [],
  };
  const sheets: CSSStyleSheet[] = Array.from(document.styleSheets);
  const adopted = (document as Document & { adoptedStyleSheets?: CSSStyleSheet[] }).adoptedStyleSheets;
  if (Array.isArray(adopted)) {
    sheets.push(...adopted);
  }
  const parts: string[] = [];
  for (const sheet of sheets) {
    if (sheet.disabled) continue;
    const cssText = await collectSheetCssText(sheet, context);
    if (cssText.trim()) parts.push(cssText);
  }
  // 根元素运行时令牌实际值追加在样式表文本之后，保证同特异性的 :root 定义以跟随缩放的值为准
  const rootProperties = collectRootCustomProperties();
  if (rootProperties.cssText) parts.push(rootProperties.cssText);
  const unresolved = Array.from(context.unresolvedUrls);
  console.info("[分享导出] 样式内联完成", {
    task: "collectInlineStyles",
    sheetCount: context.sheetCount,
    skippedSheetCount: context.skippedSheets.length,
    rootCustomPropertyCount: rootProperties.count,
    unresolvedUrlCount: unresolved.length,
    unresolvedUrls: unresolved.slice(0, 20),
    cssLength: parts.join("\n").length,
    durationMs: Math.round(performance.now() - startedAt),
  });
  // 规则文本里若出现字面 </style 会提前关掉 style 标签，转义掉
  return parts.join("\n").replace(/<\/style/gi, "<\\/style");
}

/**
 * Markdown 疏密档位（ecall-md-layout-{compact|comfortable|relaxed}）是挂在 html 上的
 * 后代选择器条件，产物里 html 不带这个类，所有档位规则就整片失效：表格字号回落到
 * 基础 0.875em、正文行高从 1.70 掉到默认值。档位只有一个权威来源——运行中的文档根，
 * 直接照搬，不再另传一份配置。
 */
function collectLayoutClassAttr(): string {
  const layoutClasses = Array.from(document.documentElement.classList)
    .filter((name) => name.startsWith("ecall-md-layout-"));
  if (layoutClasses.length === 0) return "";
  return ` class="${layoutClasses.join(" ").replace(/"/g, "&quot;")}"`;
}

export function buildStandaloneHtml(
  documentHtml: string,
  title: string,
  inlineCssText: string,
  themeName: string,
): string {
  const theme = String(themeName || "light").trim() || "light";
  const themeAttr = `data-theme="${theme.replace(/"/g, "&quot;")}"`;
  const layoutClassAttr = collectLayoutClassAttr();
  return `<!doctype html>
<html lang="zh-CN" ${themeAttr}${layoutClassAttr}>
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <title>${escapeHtml(title)}</title>
    <style>
${inlineCssText}
    </style>
    <style>
      html, body {
        margin: 0;
        padding: 0;
        background: var(--color-base-200, #f3f4f6);
        width: 100%;
        min-height: 100%;
        height: auto !important;
        overflow-x: hidden !important;
        overflow-y: auto !important;
        position: static !important;
      }
      body {
        display: block !important;
      }
    </style>
  </head>
  <body>
    ${documentHtml}
  </body>
</html>`;
}

function escapeHtml(value: string): string {
  return String(value)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

/**
 * 正文里的 markdown 图片是懒加载的：骨架屏先占位，进入视口后组件才挂出真正的 <img>。
 * 导出的离屏 host 必须留在视口里（见 renderChatExport 的 host 样式），骨架屏才会退场；
 * 这里等骨架屏退干净，再让 waitForImages 等新挂出来的图片加载完。
 */
async function nextFrame(): Promise<void> {
  await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
}

async function waitForLazyMarkdownImages(root: HTMLElement): Promise<void> {
  // 观察器回调只在页面真的产生帧之后才派发：先等两帧，别让轮询跑在回调前面。
  await nextFrame();
  await nextFrame();
  // 离屏 host 比一屏高，光把它放进视口只能覆盖第一屏：把 host 逐屏上移，
  // 让每一段正文都真的经过视口一次，后面的图才会挂出来。
  const step = Math.max(320, Math.floor((window.innerHeight || 800) * 0.8));
  const steps = Math.min(24, Math.ceil((root.scrollHeight || 0) / step));
  for (let index = 1; index < steps; index += 1) {
    if (!root.querySelector(".ecall-md-image-skeleton")) break;
    root.style.top = `${-index * step}px`;
    await nextFrame();
    await nextFrame();
  }
  root.style.top = "0px";
  await nextFrame();
  const deadline = Date.now() + 3000;
  let waited = 0;
  while (root.querySelector(".ecall-md-image-skeleton") && Date.now() < deadline) {
    await new Promise<void>((resolve) => setTimeout(resolve, 50));
    waited += 1;
  }
  const remaining = root.querySelectorAll(".ecall-md-image-skeleton").length;
  console.info("[分享导出] 懒加载图片等待完成", {
    task: "waitForLazyMarkdownImages",
    remainingSkeletonCount: remaining,
    waitedRounds: waited,
  });
}

async function waitForImages(root: HTMLElement): Promise<void> {
  const images = Array.from(root.querySelectorAll("img"));
  if (images.length === 0) return;
  await Promise.all(
    images.map(
      (image) => new Promise<void>((resolve) => {
        if (image.complete && image.naturalWidth > 0) {
          resolve();
          return;
        }
        // 个别图片既不 load 也不 error 时不能让整个导出挂死，到期放行
        const timer = setTimeout(() => resolve(), 3000);
        const done = () => {
          clearTimeout(timer);
          resolve();
        };
        image.addEventListener("load", done, { once: true });
        image.addEventListener("error", done, { once: true });
      }),
    ),
  );
}

async function renderMountedShareToPng(host: HTMLElement): Promise<string> {
  await waitForImages(host);
  const page = host.querySelector("[data-share-document='1']") as HTMLElement | null;
  const target = page || host;
  const width = Math.max(SHARE_EXPORT_WIDTH, Math.ceil(target.scrollWidth || SHARE_EXPORT_WIDTH));
  const height = Math.max(200, Math.ceil(target.scrollHeight || 200));
  console.info("[分享导出] 开始生成 PNG", {
    renderer: "modern-screenshot",
    width,
    height,
    scrollWidth: target.scrollWidth,
    scrollHeight: target.scrollHeight,
  });
  const backgroundColor = getComputedStyle(target).backgroundColor
    || getComputedStyle(document.body).backgroundColor
    || "#f3f4f6";
  // scale 固定 1：导出是快照不是网页，同一份内容在 HTML 里是 760、在 PNG 里就该是 760。
  // 跟着设备像素比放大（1.375 → 1045）会让同一份内容出现两个尺寸，一致性优先于清晰度。
  const dataUrl = await domToPng(target, {
    backgroundColor,
    width,
    height,
    scale: 1,
    timeout: 30000,
    fetch: {
      requestInit: {
        cache: "force-cache",
      },
    },
    style: {
      width: `${width}px`,
      minHeight: `${height}px`,
      transform: "none",
    },
  });
  console.info("[分享导出] PNG 生成完成", {
    renderer: "modern-screenshot",
    width,
    height,
    dataUrlLength: dataUrl.length,
  });
  return dataUrl;
}

async function resolveBrandAssets(unresolvedAssets: string[]): Promise<{ qrDataUrl: string; brandIconUrl: string }> {
  const [qrDataUrl, brandIconUrl] = await Promise.all([
    resolveAssetToDataUrl(String(projectQrUrl || "").trim(), unresolvedAssets),
    resolveAssetToDataUrl(String(appIconUrl || "").trim(), unresolvedAssets),
  ]);
  return { qrDataUrl, brandIconUrl };
}

/**
 * 独立渲染入口：纯 JSON 进，自包含 HTML（按需另加 PNG）出。
 * 离屏挂载真实的 ShareDocument 渲染，取其 HTML 后拼内联样式；
 * 样式与资源全部内联，产物挪到任何机器打开都不变形。
 */
/** 相对时间在离机文件里会变成「3 天前」并随打开时间漂移，导出固定用绝对时间 */
async function buildPersonaMaps(
  input: ChatExportInput,
  unresolvedAssets: string[],
): Promise<{ personaNameMap: Record<string, string>; personaAvatarUrlMap: Record<string, string> }> {
  const personaNameMap: Record<string, string> = { ...(input.personaNameMap || {}) };
  const rawAvatarMap: Record<string, string> = { ...(input.personaAvatarUrlMap || {}) };
  for (const [agentId, persona] of Object.entries(input.personas || {})) {
    const key = String(agentId || "").trim();
    if (!key) continue;
    const name = String(persona?.name || "").trim();
    if (!personaNameMap[key] && name) personaNameMap[key] = name;
    const avatarUrl = String(persona?.avatarUrl || "").trim();
    if (!rawAvatarMap[key] && avatarUrl) rawAvatarMap[key] = avatarUrl;
  }
  for (const message of input.messages || []) {
    const speakerAgentId = String(message.speakerAgentId || "").trim();
    if (!speakerAgentId) continue;
    const displayName = String(message.displayName || "").trim();
    if (!personaNameMap[speakerAgentId] && displayName) personaNameMap[speakerAgentId] = displayName;
    const avatarUrl = String(message.avatarUrl || "").trim();
    if (!rawAvatarMap[speakerAgentId] && avatarUrl) rawAvatarMap[speakerAgentId] = avatarUrl;
  }
  const personaAvatarUrlMap: Record<string, string> = {};
  for (const [agentId, avatarUrl] of Object.entries(rawAvatarMap)) {
    const resolved = avatarUrl
      ? await resolveAssetToDataUrl(avatarUrl, unresolvedAssets)
      : "";
    if (resolved) personaAvatarUrlMap[agentId] = resolved;
  }
  return { personaNameMap, personaAvatarUrlMap };
}

/**
 * 静态文件里没有 hover，也没有运行时元数据：气泡页脚（时间 / 用量 / 操作）整条从产物 DOM 里摘掉。
 * 判据是「界面平时看不见的东西，导出里也不该出现」——页脚在应用里 opacity:0、只有 hover 才露，
 * 静态文件既没有 hover，时间与用量对它也没有意义。注意不是把 opacity 改回 0：那样仍占布局、
 * 留一条空白带，还是「看不见却占位置」。同时给活动面板的开关按钮挂一小段内联脚本——
 * 静态 HTML 里没有 Vue，点一下切换 `is-open` 即可复现界面里的展开/收起，结构与几何都不动。
 */
function finalizeStaticDocument(root: HTMLElement): void {
  // 整条摘掉，不是隐藏。页脚里的操作按钮（复制 / 图片 / 撤回）也随它一起去，
  // 不需要再单独筛 `.ecall-message-footer-action`。
  root.querySelectorAll(".ecall-chat-bubble-footer").forEach((element) => element.remove());

  // ——— 活动面板里的按钮：下面三段讲的是紧跟着的那个循环，不是上面删页脚那段 ———
  // ① 工具结果正文在产物里保持「结果已省略」，这是有意为之，不是缺口：
  // 后端投影（conversation_service_v2.rs 的 project_tool_history_event_for_frontend_message_display_only）
  // 对前端一律只下发占位文案，真实结果要用户点「查看结果」走 IPC 取回；静态文件没有 IPC，
  // 按钮点了也取不回，所以这里连按钮一起摘掉、只留组件自己的那句说明。
  // 文案不是我另写的：用的就是组件在「取不回结果」分支上的 chat.toolReview.resultOmitted（结果已省略）。
  // 谁要把结果内联进产物，等于给静态文件补一条数据通道，先过用户那一关，别顺手补全。
  // ② 面板底部的「收起」按钮只走组件内部的收起逻辑，静态文件里没有 Vue 接它；
  // 收起能力由页面上那行状态胶囊提供（见下面的内联脚本），这里连它预留的底部留白一起收掉。
  // ③ 思考正文底部那 2rem 淡出热区是纯折叠开关，静态文件里由内联脚本接管，必须留下——
  // 它的 data-selection-ignore 只说明「别当成文本选择」，不代表它是死控件。
  root.querySelectorAll("[data-activity-panel-box]").forEach((box) => {
    box.querySelectorAll("button[data-selection-ignore]:not(.ecall-reasoning-fade-hit)").forEach((element) => element.remove());
    (box as HTMLElement).style.setProperty("--ecall-activity-collapse-h", "0px");
  });

  // 二级折叠（思考行 / 工具行）在静态文件里没有 Vue 接点击：给标题行与它自己的正文挂标记，
  // 由内联脚本按行切换。只切 class，不改结构、不改首屏状态。
  root.querySelectorAll(".ecall-activity-row").forEach((row) => {
    const title = row.querySelector(".ecall-activity-title");
    const body = row.querySelector(".ecall-tool-body, .ecall-reasoning-text");
    if (!title || !body) return;
    title.setAttribute("data-share-activity-item-toggle", "1");
    body.setAttribute("data-share-activity-item-body", "1");
  });
  root.querySelectorAll(".ecall-chat-bubble-shell").forEach((shell) => {
    const capsule = shell.querySelector(".ecall-status-capsule");
    const toggle = capsule ? capsule.closest("button") : null;
    const panel = shell.querySelector(".ecall-activity-panel-shell");
    if (!toggle || !panel) return;
    toggle.setAttribute("data-share-activity-toggle", "1");
    panel.setAttribute("data-share-activity-panel", "1");
    // 首屏状态必须跟界面一致：面板默认收起。渲染时 forceActivityExpanded 只是为了让
    // 内容进 DOM（组件里内容区带 v-if，不展开就没有节点），所以这里把展开态收回去。
    // is-open 与 aria-expanded、箭头角度是同一份状态的三个出口，一起改，别只改一个。
    panel.classList.remove("is-open");
    toggle.setAttribute("aria-expanded", "false");
    const arrow = toggle.querySelector("svg");
    if (arrow) arrow.classList.remove("rotate-90");
  });
}

// PNG 与 HTML 共用同一棵 DOM：出图前不许为了「图里好看」改任何折叠状态、内联宽度或过渡。
// 想改的话先想清楚——HTML 是浏览器直接排版，PNG 走 SVG foreignObject 栅格化，
// 两边一旦不同源，就会出现「截图跟 HTML 长得不一样」这种无从查起的偏差。

const SHARE_ACTIVITY_TOGGLE_SCRIPT = `<script>
(function () {
  document.querySelectorAll('[data-share-activity-toggle]').forEach(function (toggle) {
    var shell = toggle.closest('.ecall-chat-bubble-shell');
    var panel = shell ? shell.querySelector('[data-share-activity-panel]') : null;
    if (!panel) return;
    toggle.addEventListener('click', function () {
      var open = panel.classList.toggle('is-open');
      toggle.setAttribute('aria-expanded', open ? 'true' : 'false');
      var arrow = toggle.querySelector('svg');
      if (arrow) arrow.classList.toggle('rotate-90', open);
    });
  });

  // 二级折叠：思考行与工具行各自切换自己的正文，互不牵连。
  document.querySelectorAll('[data-share-activity-item-toggle]').forEach(function (title) {
    var row = title.closest('.ecall-activity-row');
    if (!row) return;
    var body = row.querySelector('[data-share-activity-item-body]');
    if (!body) return;
    var isTool = body.classList.contains('ecall-tool-body');
    function toggle() {
      if (isTool) {
        var opened = body.classList.toggle('is-open');
        title.setAttribute('aria-expanded', opened ? 'true' : 'false');
        var node = title.querySelector('.ecall-fold-node');
        if (node) node.classList.toggle('is-expanded', opened);
        return;
      }
      // 思考行照搬界面判据：装得下四行就不切，短思考点一下不该有任何反应
      var style = getComputedStyle(body);
      var lineHeight = parseFloat(style.lineHeight) || 21;
      var paddingTop = parseFloat(style.paddingTop) || 0;
      if (body.scrollHeight <= lineHeight * 4 + paddingTop + 1) return;
      var open = body.classList.toggle('is-open');
      title.classList.toggle('ecall-reasoning-stuck', open);
      title.setAttribute('aria-expanded', open ? 'true' : 'false');
      var fold = title.querySelector('.ecall-fold-node');
      if (fold) fold.classList.toggle('is-expanded', open);
    }
    title.addEventListener('click', toggle);
    // 收起态底部那 2rem 淡出区也是开合热区，跟标题同一个动作
    var fadeHit = row.querySelector('.ecall-reasoning-fade-hit');
    if (fadeHit) fadeHit.addEventListener('click', toggle);
  });
})();
</script>`;

export async function renderChatExport(input: ChatExportInput): Promise<ChatExportResult> {
  const startedAt = performance.now();
  const { blocks, unresolvedAssets } = await projectChatExportBlocks(input);
  const title = String(input.options?.title || t("chat.shareDocumentTitle")).trim() || "P-ai 对话分享";
  const subtitle = String(
    input.options?.subtitle || t("chat.shareDocumentSubtitle", { count: blocks.length }),
  ).trim();
  const exportAtText = String(input.options?.exportAtText || "").trim()
    || formatShareTime(new Date().toISOString());
  const projectUrl = String(input.options?.projectUrl || SHARE_PROJECT_URL).trim() || SHARE_PROJECT_URL;
  const themeName = String(input.theme?.name || "light").trim() || "light";
  const themeMode = input.theme?.mode;
  const isDark = isDarkShareTheme(themeName, themeMode === "dark" ? "dark" : "");
  const { qrDataUrl, brandIconUrl } = await resolveBrandAssets(unresolvedAssets);
  const { personaNameMap, personaAvatarUrlMap } = await buildPersonaMaps(input, unresolvedAssets);

  const host = document.createElement("div");
  host.setAttribute(
    "style",
    [
      // 离屏方式必须留在视口里：markdown 正文图片是 IntersectionObserver 懒加载的，
      // 一旦用 translateY(-200vh) 推出视口，观察器永不命中，产物里就只剩骨架屏占位。
      // 用 opacity:0 + pointer-events:none 隐形，既不影响观察器，也不挡住界面。
      "position:fixed",
      "left:0",
      "top:0",
      `width:${SHARE_EXPORT_WIDTH}px`,
      "opacity:0",
      "pointer-events:none",
      "z-index:-1",
    ].join(";"),
  );
  document.body.appendChild(host);

  // ShareDocument / ChatMessageItem 依赖 vue-i18n；离屏挂载时提供最小实例
  const localI18n = createI18n({
    legacy: false,
    locale: String(appI18n.global.locale.value || "zh-CN"),
    messages: appI18n.global.messages.value as never,
  });

  // 时间显示档位是模块级 ref：临时按到绝对时间，出图后恢复，不落盘。
  const { chatTimeDisplayMode } = useChatMessageAppearance();
  const previousTimeDisplayMode = chatTimeDisplayMode.value;
  chatTimeDisplayMode.value = "absolute";

  const app = createApp({
    render: () => h(ShareDocument, {
      title,
      subtitle,
      exportAtText,
      projectUrl,
      qrDataUrl,
      brandIconUrl,
      isDark,
      userAlias: String(input.user?.alias || "").trim(),
      userAvatarUrl: String(input.user?.avatarUrl || "").trim(),
      personaNameMap,
      personaAvatarUrlMap,
      blocks,
      width: SHARE_EXPORT_WIDTH,
    }),
  });
  app.use(localI18n);
  app.mount(host);

  try {
    await nextTick();
    await waitForLazyMarkdownImages(host);
    await waitForImages(host);
    // 再等一帧，让 markdown / 头像布局稳定
    await new Promise((resolve) => requestAnimationFrame(() => resolve(null)));
    await new Promise((resolve) => setTimeout(resolve, 50));

    finalizeStaticDocument(host);

    const page = host.querySelector("[data-share-document='1']") as HTMLElement | null;
    const documentHtml = `${page ? page.outerHTML : host.innerHTML}\n${SHARE_ACTIVITY_TOGGLE_SCRIPT}`;
    const inlineCssText = await collectInlineStyles();
    const html = buildStandaloneHtml(documentHtml, title, inlineCssText, themeName);

    const result: ChatExportResult = { html };
    if (input.options?.png) {
      // 出图用的就是生成 HTML 串的那棵 DOM，一行不动：折叠状态、宽度、内联样式全部同源。
      // 见上方 renderMountedShareToPng 前的注释——两边不同源就是「截图跟 HTML 不一样」的源头。
      result.png = await renderMountedShareToPng(host);
    }
    console.info("[分享导出] renderChatExport 完成", {
      task: "renderChatExport",
      blockCount: blocks.length,
      needPng: !!input.options?.png,
      htmlLength: html.length,
      unresolvedAssetCount: unresolvedAssets.length,
      durationMs: Math.round(performance.now() - startedAt),
    });
    return result;
  } finally {
    chatTimeDisplayMode.value = previousTimeDisplayMode;
    app.unmount();
    host.remove();
  }
}
