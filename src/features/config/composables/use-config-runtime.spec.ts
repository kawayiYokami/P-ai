import { computed, ref } from "vue";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ApiProviderConfigItem } from "../../../types/app";

vi.mock("../../../services/tauri-api", () => ({
  invokeTauri: vi.fn(),
  syncTransportTrayIcon: vi.fn(),
}));

import { invokeTauri } from "../../../services/tauri-api";
import { useConfigRuntime } from "./use-config-runtime";

const invokeTauriMock = vi.mocked(invokeTauri);

function createRuntime() {
  const setStatus = vi.fn();
  const setStatusError = vi.fn();
  const refreshingModels = ref(false);
  const modelRefreshError = ref("");
  const runtime = useConfigRuntime({
    t: (key: string) => key,
    setStatus,
    setStatusError,
    personas: ref([]),
    assistantAgentId: ref(""),
    toolAgentId: ref(""),
    avatarSaving: ref(false),
    avatarError: ref(""),
    selectedApiConfig: computed(() => null),
    selectedApiProvider: computed(() => null),
    refreshingModels,
    modelRefreshError,
    apiModelOptions: ref({}),
    modelRefreshOkFlags: ref({}),
    toolApiConfig: computed(() => null),
    checkingToolsStatus: ref(false),
    toolStatuses: ref([]),
    ensureAvatarCached: async () => {},
  });
  return { runtime, setStatus, setStatusError, refreshingModels, modelRefreshError };
}

function createProvider(): ApiProviderConfigItem {
  return {
    id: "provider-1",
    name: "测试供应商",
    deprecated: false,
    requestFormat: "openai",
    allowConcurrentRequests: true,
    maxConcurrentRequests: null,
    enableText: true,
    enableImage: false,
    enableAudio: false,
    enableVideo: false,
    enableTools: true,
    baseUrl: "http://127.0.0.1:18791/v1",
    loginProvider: "",
    apiKeys: ["sk-test"],
    keyCursor: 0,
    cachedModelOptions: [],
    models: [],
    failureRetryCount: 5,
    clientUserAgent: null,
  };
}

describe("useConfigRuntime refreshModels", () => {
  beforeEach(() => {
    invokeTauriMock.mockReset();
  });

  it("拉取成功后把去重的模型名和对应能力交给 onModels，并调用 onFinish", async () => {
    invokeTauriMock.mockImplementation(async (command, args) => {
      if (command === "refresh_models") return [" gpt-a ", "", "gpt-b", "gpt-a"];
      if (command === "fetch_model_metadata") {
        const input = args?.input as { model: string };
        return { found: true, enableImage: input.model === "gpt-a" };
      }
      throw new Error(`unexpected command: ${command}`);
    });
    const { runtime, refreshingModels } = createRuntime();
    const provider = createProvider();
    const onModels = vi.fn();
    const onFinish = vi.fn();

    await runtime.refreshModels(provider, { onModels, onFinish });

    expect(onModels).toHaveBeenCalledWith({
      names: ["gpt-a", "gpt-b"],
      metadata: new Map([
        ["gpt-a", expect.objectContaining({ enableImage: true })],
        ["gpt-b", expect.objectContaining({ enableImage: false })],
      ]),
    });
    expect(invokeTauriMock).toHaveBeenCalledTimes(3);
    expect(onFinish).toHaveBeenCalledTimes(1);
    expect(provider.cachedModelOptions).toEqual(["gpt-a", "gpt-b"]);
    expect(refreshingModels.value).toBe(false);
  });

  it("拉取失败时不调用 onModels，仍调用 onFinish 收掉加载态", async () => {
    invokeTauriMock.mockRejectedValue(new Error("network down"));
    const { runtime, setStatus } = createRuntime();
    const provider = createProvider();
    const onModels = vi.fn();
    const onFinish = vi.fn();

    await runtime.refreshModels(provider, { onModels, onFinish });

    expect(onModels).not.toHaveBeenCalled();
    expect(onFinish).toHaveBeenCalledTimes(1);
    expect(setStatus).toHaveBeenCalledWith("status.refreshModelsFailed", "error");
  });

  it("silent 自动刷新失败时不写入状态提示", async () => {
    invokeTauriMock.mockRejectedValue(new Error("network down"));
    const { runtime, setStatus, refreshingModels } = createRuntime();
    const provider = createProvider();

    await runtime.refreshModels(provider, { silent: true });

    expect(setStatus).not.toHaveBeenCalled();
    expect(refreshingModels.value).toBe(false);
  });
});
