export const CONFIG_TABS = [
  "welcome",
  "hotkey",
  "api",
  "mcp",
  "skill",
  "catalog",
  "persona",
  "subagent",
  "redaction",
  "chatSettings",
  "userProfile",
  "notification",
  "networkAccess",
  "remoteIm",
  "memory",
  "logs",
  "appearance",
  "importExport",
  "conversationData",
  "storage",
  "about",
] as const;

export type ConfigTab = (typeof CONFIG_TABS)[number];

const CONFIG_TAB_SET = new Set<string>(CONFIG_TABS);

export function isConfigTab(value: unknown): value is ConfigTab {
  return typeof value === "string" && CONFIG_TAB_SET.has(value);
}
