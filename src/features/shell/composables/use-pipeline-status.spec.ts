// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, nextTick } from "vue";

const notificationHandlers = vi.hoisted(
  () => new Map<string, (payload: unknown) => void>(),
);

vi.mock("../../../services/tauri-api", () => ({
  onTransportNotification: vi.fn(
    (method: string, handler: (payload: unknown) => void) => {
      notificationHandlers.set(method, handler);
      return () => {
        if (notificationHandlers.get(method) === handler) {
          notificationHandlers.delete(method);
        }
      };
    },
  ),
}));

import { usePipelineStatus, type PipelineState } from "./use-pipeline-status";

describe("usePipelineStatus", () => {
  let app: ReturnType<typeof createApp> | null = null;

  afterEach(() => {
    app?.unmount();
    app = null;
    notificationHandlers.clear();
    document.body.innerHTML = "";
  });

  it("clears the error light when chat errors are cleared without touching busy", async () => {
    let pipeline!: PipelineState;
    app = createApp({
      setup() {
        pipeline = usePipelineStatus();
        return () => null;
      },
    });
    app.mount(document.createElement("div"));
    await nextTick();

    const workStatus = notificationHandlers.get("conversation.workStatus");
    const errorCleared = notificationHandlers.get("conversation.chatErrorCleared");
    expect(workStatus).toBeTypeOf("function");
    expect(errorCleared).toBeTypeOf("function");

    workStatus?.({ conversationId: "conv-error", status: "error" });
    workStatus?.({ conversationId: "conv-busy", status: "working" });
    await nextTick();
    expect(pipeline.conversationStatusById.value["conv-error"]).toBe("error");
    expect(pipeline.conversationStatusById.value["conv-busy"]).toBe("busy");

    errorCleared?.({ conversationId: "conv-error" });
    errorCleared?.({ conversationId: "conv-busy" });
    await nextTick();
    expect(pipeline.conversationStatusById.value["conv-error"]).toBeUndefined();
    expect(pipeline.conversationStatusById.value["conv-busy"]).toBe("busy");
  });
});
