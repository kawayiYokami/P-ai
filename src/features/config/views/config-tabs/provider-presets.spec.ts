import { describe, expect, it } from "vitest";
import { matchProviderPresetIcon, PROVIDER_PRESETS } from "./provider-presets";
import { providerPresetIconInfo } from "./provider-preset-icons";

describe("PROVIDER_PRESETS", () => {
  it("预设 id 唯一且字段完整", () => {
    const ids = PROVIDER_PRESETS.map((preset) => preset.id);
    expect(new Set(ids).size).toBe(ids.length);
    for (const preset of PROVIDER_PRESETS) {
      expect(preset.name.trim()).not.toBe("");
      expect(preset.baseUrl.trim()).not.toBe("");
      expect(preset.requestFormat).toBeTruthy();
      expect(["vendor", "relay", "local", "remote"]).toContain(preset.kind);
    }
  });

  it("每个预设都有可加载的喜鹊图标资源", () => {
    for (const preset of PROVIDER_PRESETS) {
      expect(preset.icon.trim()).not.toBe("");
      expect(providerPresetIconInfo(preset.icon)?.url).toBeTruthy();
    }
  });

  it("包含 PAI 的 Codex 订阅并保留 Azure/Cloudflare 替换提示", () => {
    const codex = PROVIDER_PRESETS.find((preset) => preset.id === "codex");
    expect(codex).toMatchObject({
      name: "OpenAI Codex",
      requestFormat: "codex",
      baseUrl: "https://chatgpt.com/backend-api/codex",
    });
    expect(PROVIDER_PRESETS.find((preset) => preset.id === "azure")?.note).toBeTruthy();
    expect(PROVIDER_PRESETS.find((preset) => preset.id === "cloudflare")?.note).toBeTruthy();
  });

  it("能按 baseUrl、专属协议、名称和 OpenAI 兜底匹配图标", () => {
    expect(matchProviderPresetIcon({ baseUrl: "https://openrouter.ai/api/v1", requestFormat: "openai" })).toBe("openrouter");
    expect(matchProviderPresetIcon({ baseUrl: "https://my-res.openai.azure.com/openai/v1", requestFormat: "openai" })).toBe("azure-color");
    expect(matchProviderPresetIcon({ baseUrl: "http://localhost:11434/v1", requestFormat: "openai" })).toBe("ollama");
    expect(matchProviderPresetIcon({ name: "简单供应商", baseUrl: "http://127.0.0.1:3425/v1", requestFormat: "openai" })).toBe("magpie");
    expect(matchProviderPresetIcon({ baseUrl: "https://token.sensenova.cn/v1", requestFormat: "openai" })).toBe("sensenova-color");
    expect(matchProviderPresetIcon({ baseUrl: "https://proxy.example.com/v1", requestFormat: "sensenova" })).toBe("sensenova-color");
    expect(matchProviderPresetIcon({ baseUrl: "https://proxy.example.com/v1", requestFormat: "anthropic" })).toBe("claude-color");
    expect(matchProviderPresetIcon({ name: "DeepSeek", baseUrl: "https://proxy.example.com/v1", requestFormat: "openai" })).toBe("deepseek-color");
    expect(matchProviderPresetIcon({ name: "Magpie 局域网", baseUrl: "http://192.168.1.88:8080/v1", requestFormat: "openai" })).toBe("magpie");
    expect(matchProviderPresetIcon({ name: "自定义服务", baseUrl: "https://proxy.example.com/v1", requestFormat: "openai" })).toBe("openai");
    expect(matchProviderPresetIcon({ name: "自定义服务", baseUrl: "https://proxy.example.com/v1", requestFormat: "auto" })).toBeNull();
  });
});
