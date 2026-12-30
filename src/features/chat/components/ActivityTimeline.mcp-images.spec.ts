// @vitest-environment happy-dom
import { createApp, nextTick } from "vue";
import { expect, it, vi } from "vitest";
import { i18n } from "../../../i18n";
import type { ChatMessage } from "../../../types/app";
import {
  applyAssistantToolResultToStreamBlocks, assistantStreamBlocksFromMessageForDisplay,
  streamBlocksToActivityItems, streamBlocksToToolHistoryEvents,
} from "../../../utils/chat-message-semantics";
import ActivityTimeline from "./ActivityTimeline.vue";

const read = vi.hoisted(() => vi.fn());
vi.mock("../../../services/tauri-api", async (load) => ({
  ...await load<typeof import("../../../services/tauri-api")>(), readTransportChatImage: read,
}));

it.each(["stream", "history"])("MCP 图片在 %s 中展开读取缩略图，点击打开原图", async (mode) => {
  const path = `/chat/conversations/demo/downloads/${"a".repeat(64)}.png`;
  const metadata = { image_attachments: [{ path, mime: "image/png" }] };
  const blocks = applyAssistantToolResultToStreamBlocks(
    [{ text: "", reasoning: "", tools: [{ toolCallId: "pic", name: "mcp_draw", argsText: "{}", status: "doing" }] }],
    JSON.stringify({ role: "tool", tool_call_id: "pic", content: "[image:image/png]", metadata }),
  );
  const toolCall = streamBlocksToToolHistoryEvents(blocks)!;
  Object.assign(toolCall[1], { contentOmitted: true, content: "工具已执行，结果已省略。" });
  const items = streamBlocksToActivityItems(mode === "stream" ? blocks : assistantStreamBlocksFromMessageForDisplay({ toolCall } as ChatMessage));
  expect(items[0]).toMatchObject({ kind: "tool", resultMetadata: metadata });
  read.mockReset().mockImplementation(async ({ original }) => ({ mime: "image/png", dataUrl: original ? "data:image/png;base64,YQ==" : "data:image/png;base64,Yg==" }));
  const preview = vi.fn();
  const state = { expandedOverrides: { [`tool:${items[0].id}`]: true }, toolResultOverrides: {}, toolResultLoading: {}, toolResultErrors: {} };
  const app = createApp(ActivityTimeline, { items, dark: false, state, onOpenImagePreview: preview });
  app.use(i18n);
  const root = document.createElement("div");
  app.mount(root);
  try {
    await nextTick();
    await vi.waitFor(() => expect(root.querySelector("img.pai-tool-result-image")?.getAttribute("src")).toBe("data:image/png;base64,Yg=="));
    expect(read).toHaveBeenCalledTimes(1);
    root.querySelector("img")!.click();
    await vi.waitFor(() => expect(preview).toHaveBeenCalledWith({ localPath: path, mime: "image/png", dataUrl: "data:image/png;base64,YQ==" }));
  } finally { app.unmount(); }
});
