import { ref } from "vue";
import type { ShellWorkspaceAccess, ShellWorkspaceLevel } from "../types/app";

/**
 * 助理空间路径（AppConfig.shellWorkspaces[0]）：由聊天窗口在配置就绪后写入。
 *
 * 工作区候选列表靠它把「助理空间」从可选项目里排除——它不是项目，是「不关联项目」那一档。
 */
export const assistantSpacePath = ref("");

export function setAssistantSpacePath(path?: string): void {
  assistantSpacePath.value = stripExtendedPathPrefix(String(path || "").trim());
}

/** 该路径是否就是助理空间（空传入一律 false，避免把空目录当助理空间） */
export function isAssistantSpacePath(path?: string): boolean {
  const target = normalizeWorkspacePathKey(path);
  const assistant = normalizeWorkspacePathKey(assistantSpacePath.value);
  if (!target || !assistant) return false;
  return target === assistant;
}

const LEGACY_SYSTEM_NAMES = [
  "system workspace",
  "系统工作目录",
  "系統工作目錄",
  "助理私人目录",
  "助理私人目錄",
  "助理空间",
  "助理空間",
  "assistant private workspace",
  "assistant space",
];

const LEGACY_MAIN_NAMES = [
  "shell directory",
  "终端目录",
  "終端目錄",
  "会话工作目录",
  "會話工作目錄",
  "session working directory",
  "main workspace",
  "主要工作目录",
  "主要工作目錄",
];

const LEGACY_SECONDARY_NAMES = [
  "secondary workspace",
  "次要工作目录",
  "次要工作目錄",
];

export const WORKSPACE_ACCESS_ORDER: ShellWorkspaceAccess[] = ["approval", "full_access"];

/** 本地会话权限档：历史 read_only 收敛为 approval。 */
export function normalizeWorkspaceAccess(value: string): ShellWorkspaceAccess {
  const normalized = String(value || "").trim().toLowerCase();
  if (normalized === "full_access") return "full_access";
  return "approval";
}

/** 远程会话权限档：只有显式 full_access 保留，其余（含历史 approval）一律收敛为 read_only。 */
export function normalizeRemoteWorkspaceAccess(value: string): ShellWorkspaceAccess {
  const normalized = String(value || "").trim().toLowerCase();
  return normalized === "full_access" ? "full_access" : "read_only";
}

export function normalizeShellWorkMode(value: string): import("../types/app").ShellWorkMode {
  const normalized = String(value || "").trim().toLowerCase();
  if (normalized === "worktree" || normalized === "isolated_worktree" || normalized === "independent_worktree") return "worktree";
  return "directory";
}

function normalizeNameToken(value: string): string {
  return String(value || "").trim().toLowerCase();
}

export function workspaceLevelRank(level: string): number {
  if (level === "system") return 0;
  if (level === "main") return 1;
  return 2;
}

export function normalizeWorkspaceLevel(level: string): ShellWorkspaceLevel {
  if (level === "system") return "system";
  if (level === "main") return "main";
  return "secondary";
}

// 剥离 Windows 扩展路径前缀（\\?\ 与 \\?\UNC\），用于前端显示与选项匹配
export function stripExtendedPathPrefix(path?: string): string {
  const raw = String(path || "").trim();
  if (!raw) return "";
  if (raw.startsWith("\\\\?\\UNC\\")) return `\\${raw.slice("\\\\?\\UNC\\".length)}`;
  if (raw.startsWith("\\\\?\\")) return raw.slice("\\\\?\\".length);
  return raw;
}

export function normalizeWorkspacePathKey(path?: string): string {
  let normalized = String(path || "").trim();
  normalized = normalized.replace(/^\\\\\?\\unc\//i, "//").replace(/^\\\\\?\\/i, "").replace(/^\\\\\.\\/i, "");
  return normalized.replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
}

export function defaultWorkspaceNameFromPath(path: string): string {
  const raw = String(path || "").trim();
  if (!raw) return "";
  const normalized = raw.replace(/\\/g, "/").replace(/\/+$/, "");
  const part = normalized.split("/").pop() || "";
  return part.trim();
}

export function isLegacyGenericWorkspaceName(level: ShellWorkspaceLevel, name: string): boolean {
  const normalized = normalizeNameToken(name);
  if (!normalized) return true;
  if (level === "system") {
    return LEGACY_SYSTEM_NAMES.includes(normalized);
  }
  if (level === "main") {
    return LEGACY_MAIN_NAMES.includes(normalized);
  }
  if (LEGACY_SECONDARY_NAMES.includes(normalized)) {
    return true;
  }
  return LEGACY_SECONDARY_NAMES.some((prefix) => normalized.startsWith(`${prefix} `));
}

export function inferWorkspaceName(level: ShellWorkspaceLevel, path: string, index: number): string {
  const fromPath = defaultWorkspaceNameFromPath(path);
  if (fromPath) return fromPath;
  if (level === "system") return "assistant-private";
  if (level === "main") return "shell";
  return `secondary-${index + 1}`;
}
