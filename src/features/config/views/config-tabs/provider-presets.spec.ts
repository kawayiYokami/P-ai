import { describe, expect, it } from "vitest";
import { PROVIDER_PRESETS } from "./provider-presets";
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
});
