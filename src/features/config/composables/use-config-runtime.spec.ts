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

  it("拉取成功后把清洗后的模型名交给 onModels，并调用 onFinish", async () => {
    invokeTauriMock.mockResolvedValue([" gpt-a ", "", "gpt-b"]);
    const { runtime, refreshingModels } = createRuntime();
    const provider = createProvider();
    const onModels = vi.fn();
    const onFinish = vi.fn();

    await runtime.refreshModels(provider, { onModels, onFinish });

    expect(onModels).toHaveBeenCalledWith(["gpt-a", "gpt-b"]);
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
