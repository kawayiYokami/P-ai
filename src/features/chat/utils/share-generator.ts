import type { ChatMessageBlock } from "../../../types/app";
import { renderChatExport, SHARE_PROJECT_URL } from "../export/chat-export-render";

export { isDarkShareTheme, SHARE_EXPORT_WIDTH, SHARE_PROJECT_URL } from "../export/chat-export-render";

export type GenerateShareFromBlocksInput = {
  /** 界面里正在用的那份消息块；导出不再重新取数，也不再另建一套投影 */
  blocks: ChatMessageBlock[];
  formats: Array<"html" | "png">;
  title?: string;
  subtitle?: string;
  userAlias: string;
  userAvatarUrl: string;
  personaNameMap: Record<string, string>;
  personaAvatarUrlMap: Record<string, string>;
  trigger?: string;
};

export type GenerateShareResult = {
  html?: string;
  pngDataUrl?: string;
  usedMessageIds: string[];
  skippedMessageIds: string[];
};

function formatExportAtText(input: Date): string {
  return input.toLocaleString("zh-CN", {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function snapshotShareTheme(): { name: string; mode: "light" | "dark" } {
  const name = String(document.documentElement.getAttribute("data-theme") || "").trim().toLowerCase();
  const colorScheme = getComputedStyle(document.documentElement).colorScheme;
  const themeName = name || "light";
  const scheme = String(colorScheme || "").trim().toLowerCase();
  const dark = scheme.split(/\s+/).includes("dark")
    || ["dark", "dracula", "business", "dim", "crimson", "forest"].includes(themeName);
  return { name: themeName, mode: dark ? "dark" : "light" };
}

/**
 * 分享导出入口：入参是消息块，出参是自包含 HTML / PNG。
 *
 * 渲染、样式内联、资源转 data URL 全在 `../export/` 模块里；
 * 这里只做「挑选哪些块、拼哪些选项」。
 */
export async function generateShareFromBlocks(
  input: GenerateShareFromBlocksInput,
): Promise<GenerateShareResult> {
  const startedAt = performance.now();
  const formats = new Set((input.formats || []).map((item) => String(item || "").trim()));
  const blocks: ChatMessageBlock[] = [];
  const usedMessageIds: string[] = [];
  const skippedMessageIds: string[] = [];

  for (const block of input.blocks || []) {
    const messageId = String(block?.sourceMessageId || block?.id || "").trim();
    if (!messageId) {
      skippedMessageIds.push(String(block?.id || "(empty)"));
      continue;
    }
    if (String(block?.text || "").trim() === ""
      && (!Array.isArray(block?.images) || block.images.length === 0)
      && (!Array.isArray(block?.activityItems) || block.activityItems.length === 0)) {
      // 思考与工具都没有、正文也没有：整块没有可读内容，导出会变成一条空气泡
      skippedMessageIds.push(messageId);
      continue;
    }
    blocks.push(block);
    usedMessageIds.push(messageId);
  }

  if (blocks.length === 0) {
    throw new Error(`没有可用消息可导出: skipped=${skippedMessageIds.join(",")}`);
  }

  const rendered = await renderChatExport({
    blocks,
    messages: [],
    personas: {},
    personaNameMap: input.personaNameMap,
    personaAvatarUrlMap: input.personaAvatarUrlMap,
    user: { alias: input.userAlias, avatarUrl: input.userAvatarUrl },
    theme: snapshotShareTheme(),
    options: {
      title: input.title,
      subtitle: input.subtitle,
      exportAtText: formatExportAtText(new Date()),
      projectUrl: SHARE_PROJECT_URL,
      png: formats.has("png"),
    },
  });

  const result: GenerateShareResult = { usedMessageIds, skippedMessageIds };
  if (formats.has("html")) result.html = rendered.html;
  if (formats.has("png")) result.pngDataUrl = rendered.png;
  console.info("[分享导出] generateShareFromBlocks 完成", {
    trigger: input.trigger || "unknown",
    usedCount: usedMessageIds.length,
    skippedCount: skippedMessageIds.length,
    formats: Array.from(formats),
    durationMs: Math.round(performance.now() - startedAt),
  });
  return result;
}

export function buildShareExportFileName(kind: "html" | "png"): string {
  const stamp = new Date().toISOString().replace(/[:.]/g, "-");
  return kind === "html"
    ? `p-ai-share-${stamp}.html`
    : `p-ai-share-${stamp}.png`;
}
