import { ref } from "vue";
import { describe, expect, it } from "vitest";
import appTypesSource from "../../../types/app.ts?raw";
import {
  CONFIG_BOOTSTRAP_SYNC_FIELDS,
  applyConfigBootstrapUpdate,
  shouldApplyAvatarGenerated,
} from "./use-config-bootstrap-sync";
import type { AppConfig } from "../../../types/app";

describe("shouldApplyAvatarGenerated", () => {
  it("lets both windows apply a successful event", () => {
    const payload = { agentId: "p1", ok: true, path: "/a.png" };
    expect(shouldApplyAvatarGenerated(payload, "chat")).toBe(true);
    expect(shouldApplyAvatarGenerated(payload, "config")).toBe(true);
  });

  it("only lets the window that triggered the failure show the card", () => {
    const payload = { agentId: "p1", ok: false, error: "502", origin: "chat" };
    expect(shouldApplyAvatarGenerated(payload, "chat")).toBe(true);
    expect(shouldApplyAvatarGenerated(payload, "config")).toBe(false);

    const saved = { agentId: "p1", ok: false, error: "502", origin: "config" };
    expect(shouldApplyAvatarGenerated(saved, "config")).toBe(true);
    expect(shouldApplyAvatarGenerated(saved, "chat")).toBe(false);
  });

  it("falls back to handling events that carry no origin", () => {
    expect(shouldApplyAvatarGenerated({ agentId: "p1", ok: false }, "chat")).toBe(true);
    expect(shouldApplyAvatarGenerated({ agentId: "p1", ok: false, origin: " " }, "config")).toBe(true);
    expect(shouldApplyAvatarGenerated(null, "chat")).toBe(true);
  });
});

/**
 * 字段覆盖守卫：`AppConfig` 的字段集合与 `applyConfigBootstrapUpdate` 处理的清单做差集。
 *
 * 被抓过一次的真缺陷：同步函数是人工维护的逐字段名单，给 AppConfig 加了字段、
 * 却忘了在同步函数里加分支时，跨窗口更新会静默丢掉这个字段。名单一旦漏一个字段，
 * 这里立刻红，并指名是哪个字段。
 */
describe("CONFIG_BOOTSTRAP_SYNC_FIELDS 覆盖 AppConfig", () => {
  function parseAppConfigFields(): string[] {
    const source = appTypesSource;
    const start = source.indexOf("export type AppConfig = {");
    expect(start, "没有找到 AppConfig 类型定义，守卫的解析锚点失效了").toBeGreaterThanOrEqual(0);
    const end = source.indexOf("\n};", start);
    const block = source.slice(start, end);
    return [...block.matchAll(/^\s+([A-Za-z]+)\??:/gm)].map((match) => match[1]);
  }

  it("清单不多不少正好覆盖 AppConfig 的全部字段", () => {
    const typeFields = parseAppConfigFields();
    const handled = [...CONFIG_BOOTSTRAP_SYNC_FIELDS];

    expect(new Set(handled).size, "CONFIG_BOOTSTRAP_SYNC_FIELDS 里有重复字段").toBe(handled.length);
    expect(new Set(typeFields).size, "AppConfig 类型里有重复字段名，守卫的解析可能失效").toBe(typeFields.length);

    const missing = typeFields.filter((field) => !handled.includes(field as never));
    const extra = handled.filter((field) => !typeFields.includes(field));
    expect(missing, `AppConfig 有字段没进同步清单：${missing.join(", ")}`).toEqual([]);
    expect(extra, `同步清单里有 AppConfig 里不存在的字段：${extra.join(", ")}`).toEqual([]);
  });
});

function createSyncBindings() {
  const existingApiConfig = { id: "existing-model", providerId: "p1", modelId: "m1" } as unknown as AppConfig["apiConfigs"][number];
  const config = {
    hotkey: "",
    uiLanguage: "zh-CN",
    uiFont: "",
    codeFont: "",
    recordHotkey: "",
    recordBackgroundWakeEnabled: false,
    minRecordSeconds: 1,
    maxRecordSeconds: 60,
    llmRoundLogCapacity: 3,
    messageNotificationEnabled: true,
    messageNotificationSoundEnabled: false,
    desktopOperationNoticeEnabled: true,
    desktopOperateEnabled: true,
    expertApiConfigId: "",
    shellWorkspaces: [],
    mcpServers: [],
    remoteImChannels: [],
    apiProviders: [],
    imageProviders: [],
    apiConfigs: [existingApiConfig],
  } as unknown as AppConfig & Record<string, unknown>;
  const bindings = {
    config,
    createApiConfig: (id: string) => ({ id }) as unknown as AppConfig["apiConfigs"][number],
    buildConfigSnapshotJson: () => "{}",
    lastSavedConfigJson: ref(""),
    normalizeUiSizeScale: (value: unknown) => Number(value) || 100,
    updateGithubUpdateMethod: () => {},
  };
  return { bindings, config, existingApiConfig };
}

describe("applyConfigBootstrapUpdate", () => {
  it("apiConfigs 缺失时保持本窗口现有的模型列表", () => {
    const { bindings, config, existingApiConfig } = createSyncBindings();
    applyConfigBootstrapUpdate(bindings, { hotkey: "Alt+/" });
    expect(config.apiConfigs).toEqual([existingApiConfig]);
  });

  it("apiConfigs 是空数组时保持现状，不刷回默认配置", () => {
    const { bindings, config, existingApiConfig } = createSyncBindings();
    applyConfigBootstrapUpdate(bindings, { apiConfigs: [] });
    expect(config.apiConfigs).toEqual([existingApiConfig]);
  });

  it("apiConfigs 非空时才覆盖", () => {
    const { bindings, config } = createSyncBindings();
    applyConfigBootstrapUpdate(bindings, {
      apiConfigs: [{ id: "new-model", providerId: "p2", modelId: "m2" }],
    });
    expect(config.apiConfigs.map((item) => item.id)).toEqual(["new-model"]);
  });

  it("补齐的字段会应用到本窗口配置", () => {
    const { bindings, config } = createSyncBindings();
    applyConfigBootstrapUpdate(bindings, {
      uiLanguage: "en-US",
      skippedGithubUpdateVersion: "1.2.3",
      toolMaxIterations: 25,
      llmRoundLogCapacity: 10,
      messageNotificationEnabled: false,
      messageNotificationSoundEnabled: true,
      desktopOperationNoticeEnabled: false,
      desktopOperateEnabled: false,
      simpleSetupMode: true,
      onboardingCompletedPages: ["language", " dummy ", ""],
      shellWorkspaces: [{ id: "ws1", name: "工作区", path: "E:/repo", level: "system", access: "full_access", builtIn: true }],
      searchMode: { mode: "fixed", engineId: "bing" },
      providerNonStreamBaseUrls: [" https://a.example ", "", "https://a.example", "https://b.example"],
    });
    expect(config.uiLanguage).toBe("en-US");
    expect(config.skippedGithubUpdateVersion).toBe("1.2.3");
    expect(config.toolMaxIterations).toBe(25);
    expect(config.llmRoundLogCapacity).toBe(10);
    expect(config.messageNotificationEnabled).toBe(false);
    expect(config.messageNotificationSoundEnabled).toBe(true);
    expect(config.desktopOperationNoticeEnabled).toBe(false);
    expect(config.desktopOperateEnabled).toBe(false);
    expect(config.simpleSetupMode).toBe(true);
    expect(config.onboardingCompletedPages).toEqual(["language", "dummy"]);
    expect(config.shellWorkspaces).toHaveLength(1);
    expect(config.searchMode).toEqual({ mode: "fixed", engineId: "bing" });
    expect(config.providerNonStreamBaseUrls).toEqual(["https://a.example", "https://b.example"]);
  });
});
