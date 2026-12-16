import { emitTransportEvent, openTransportSettings } from "../../../services/tauri-api";
import { isConfigTab, type ConfigTab } from "../types/config-tab";

const PENDING_CONFIG_TAB_STORAGE_KEY = "easy_call.config.pending_tab.v1";
const PENDING_CONFIG_TAB_TTL_MS = 30_000;

function removePendingConfigTabRequest() {
  if (typeof window === "undefined") return;
  window.localStorage.removeItem(PENDING_CONFIG_TAB_STORAGE_KEY);
}

export function writePendingConfigTabRequest(tab: ConfigTab) {
  if (typeof window === "undefined") return;
  window.localStorage.setItem(PENDING_CONFIG_TAB_STORAGE_KEY, JSON.stringify({
    tab,
    createdAt: Date.now(),
  }));
}

export function readPendingConfigTabRequest(): ConfigTab | null {
  if (typeof window === "undefined") return null;
  const raw = window.localStorage.getItem(PENDING_CONFIG_TAB_STORAGE_KEY);
  if (!raw) return null;
  try {
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    const createdAt = Number(parsed.createdAt || 0);
    const tab = parsed.tab;
    if (!Number.isFinite(createdAt) || Date.now() - createdAt > PENDING_CONFIG_TAB_TTL_MS || !isConfigTab(tab)) {
      removePendingConfigTabRequest();
      return null;
    }
    return tab;
  } catch {
    removePendingConfigTabRequest();
    return null;
  }
}

export function clearPendingConfigTabRequest() {
  removePendingConfigTabRequest();
}

/** 从其它窗口切到设置页的某个分页：先落 pending（设置窗口尚未挂载时兜底），再唤起并通知。 */
export async function openConfigTab(tab: ConfigTab, options?: { exitSimpleSetup?: boolean }): Promise<void> {
  writePendingConfigTabRequest(tab);
  await openTransportSettings();
  await emitTransportEvent("config.navigate", {
    tab,
    exitSimpleSetup: options?.exitSimpleSetup ?? true,
  });
}
