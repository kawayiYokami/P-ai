import { ref, computed, watch, onMounted, onBeforeUnmount, type Ref } from "vue";
import { invokeTauri, isDesktopTauriHost, isVsCodeHost, onTransportNotification } from "../../../services/tauri-api";
import type { IdeContextQueryResult, IdeContextReferenceItem, IdeContextWorkspaceGroup, IdeContextWorkspaceInput, ShellWorkspace } from "../../../types/app";

interface UseIdeContextOptions {
  activeConversationId: Ref<string>;
  workspaces: Ref<ShellWorkspace[]>;
  currentWorkspaceRootPath: Ref<string>;
  currentWorkspaceName: Ref<string>;
  enabled?: Ref<boolean> | boolean;
}

export function useIdeContext(options: UseIdeContextOptions) {
  const { activeConversationId, workspaces, currentWorkspaceRootPath, currentWorkspaceName } = options;

  const ideContextGroups = ref<IdeContextWorkspaceGroup[]>([]);
  const attachedIdeContextReferences = ref<IdeContextReferenceItem[]>([]);
  const enabled = computed(() => {
    // IDE 上下文查询只服务桌面宿主与 VS Code 侧边栏：VS Code 侧由扩展就地读文件后上报快照，
    // 侧边栏的 IDE 文件标签要回读这份快照才显示得出来。纯浏览器宿主没有 IDE 也没有本机工作区，
    // 不该轮询它拿不到也用不上的数据。
    if (!isDesktopTauriHost() && !isVsCodeHost()) return false;
    const configured = options.enabled;
    const configuredValue = typeof configured === "object" && configured && "value" in configured
      ? configured.value
      : configured;
    return configuredValue !== false;
  });

  let refreshTimer: ReturnType<typeof setInterval> | null = null;
  let eventUnlisten: (() => void) | null = null;
  let refreshSeq = 0;

  function normalizedWorkspaceInputs(): IdeContextWorkspaceInput[] {
    const sourceWorkspaces = Array.isArray(workspaces.value) ? workspaces.value : [];
    const normalized = sourceWorkspaces
      .map((ws) => ({
        path: String(ws?.path || "").trim(),
        name: String(ws?.name || "").trim() || undefined,
      }))
      .filter((ws) => !!ws.path);
    if (normalized.length > 0) return normalized;
    const fallbackPath = String(currentWorkspaceRootPath.value || "").trim();
    if (!fallbackPath) return [];
    return [{
      path: fallbackPath,
      name: String(currentWorkspaceName.value || "").trim() || undefined,
    }];
  }

  async function refresh() {
    if (!enabled.value) {
      ideContextGroups.value = [];
      return;
    }
    const wsInputs = normalizedWorkspaceInputs();
    if (wsInputs.length === 0) {
      ideContextGroups.value = [];
      return;
    }
    const seq = ++refreshSeq;
    try {
      const result = await invokeTauri<IdeContextQueryResult>("ideContext.query", { workspaces: wsInputs });
      if (seq !== refreshSeq) return;
      ideContextGroups.value = Array.isArray(result?.groups) ? result.groups : [];
    } catch (error) {
      if (seq === refreshSeq) ideContextGroups.value = [];
      console.warn("[IDE 上下文] 查询引用失败", error);
    }
  }

  function startTimer() {
    if (!enabled.value) return;
    stopTimer();
    refreshTimer = window.setInterval(() => void refresh(), 5000);
  }

  function stopTimer() {
    if (!refreshTimer) return;
    clearInterval(refreshTimer);
    refreshTimer = null;
  }

  function startEventListener() {
    if (!enabled.value) return;
    stopEventListener();
    eventUnlisten = onTransportNotification("ideContext.updated", () => void refresh());
  }

  function stopEventListener() {
    if (!eventUnlisten) return;
    eventUnlisten();
    eventUnlisten = null;
  }

  function attachReference(reference: IdeContextReferenceItem) {
    if (attachedIdeContextReferences.value.some((item) => item.id === reference.id)) return;
    attachedIdeContextReferences.value = [...attachedIdeContextReferences.value, { ...reference }];
  }

  function removeReference(referenceId: string) {
    attachedIdeContextReferences.value = attachedIdeContextReferences.value.filter((item) => item.id !== referenceId);
  }

  function clearAttachedReferences() {
    attachedIdeContextReferences.value = [];
  }

  // 会话切换时清空附加引用并刷新
  watch(activeConversationId, () => {
    clearAttachedReferences();
    void refresh();
  });

  // 工作区路径变化时刷新
  watch(
    () => normalizedWorkspaceInputs().map((item) => `${item.path}\n${item.name || ""}`).join("|"),
    () => void refresh(),
    { immediate: true },
  );

  onMounted(() => {
    if (!enabled.value) return;
    void refresh();
    startEventListener();
    startTimer();
  });

  onBeforeUnmount(() => {
    stopTimer();
    stopEventListener();
  });

  return {
    visibleIdeContextGroups: computed<IdeContextWorkspaceGroup[]>(() => ideContextGroups.value),
    attachedIdeContextReferences,
    attachReference,
    removeReference,
    clearAttachedReferences,
  };
}
