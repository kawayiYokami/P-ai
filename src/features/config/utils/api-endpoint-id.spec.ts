import { describe, expect, it } from "vitest";
import { apiEndpointId, endpointModelStillConfigured } from "./api-endpoint-id";

function config(options: {
  providerId?: string;
  providerDeprecated?: boolean;
  models?: Array<{ model: string; deprecated?: boolean }>;
} = {}) {
  return {
    apiProviders: [
      {
        id: options.providerId ?? "provider-a",
        deprecated: options.providerDeprecated ?? false,
        models: options.models ?? [
          { model: "gpt-5.6-terra", deprecated: false },
          { model: "gpt-5.6-retired", deprecated: true },
        ],
      },
    ],
  };
}

describe("endpointModelStillConfigured", () => {
  it("引用里的思考等级对不上时，模型仍算存在（不算模型不可用）", () => {
    // 后端会把等级降到支持的最低档并写回；前端不能因为等级没匹配上就判不可用
    expect(endpointModelStillConfigured(config(), "provider-a::gpt-5.6-terra::ultra")).toBe(true);
  });

  it("等级存在时同样判存在", () => {
    expect(endpointModelStillConfigured(config(), apiEndpointId("provider-a", "gpt-5.6-terra", "medium"))).toBe(true);
  });

  it("模型不在配置里才算不存在", () => {
    expect(endpointModelStillConfigured(config(), "provider-a::gpt-5.6-missing::medium")).toBe(false);
  });

  it("模型被弃用算不存在", () => {
    expect(endpointModelStillConfigured(config(), "provider-a::gpt-5.6-retired::medium")).toBe(false);
  });

  it("供应商不存在或被弃用算不存在", () => {
    expect(endpointModelStillConfigured(config(), "provider-z::gpt-5.6-terra::medium")).toBe(false);
    expect(endpointModelStillConfigured(config({ providerDeprecated: true }), "provider-a::gpt-5.6-terra::medium")).toBe(false);
  });

  it("两段端点（无等级）与空配置不误判", () => {
    expect(endpointModelStillConfigured(config(), "provider-a::gpt-5.6-terra")).toBe(true);
    expect(endpointModelStillConfigured(null, "provider-a::gpt-5.6-terra")).toBe(false);
    expect(endpointModelStillConfigured(config(), "")).toBe(false);
  });
});
