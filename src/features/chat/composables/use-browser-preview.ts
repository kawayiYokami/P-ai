import { computed, onUnmounted, ref, shallowRef } from "vue";
import { invokeTauri, isDesktopTauriHost, listenBrowserFrames, subscribeBrowserState } from "../../../services/tauri-api";
import { browserCommandErrorKind, browserCommandErrorText } from "../utils/browser-preview-tools";
import type { BrowserLifecycleStatus, BrowserStateView } from "../utils/browser-preview-state";
import type { BrowserElementDetails } from "../utils/browser-element-info";
import {
  EMPTY_BROWSER_STATE,
  browserStreamKey,
  claimBrowserFrame,
  reduceBrowserState,
  shouldResubscribeAfterHeartbeat,
  shouldSubscribeBrowserStream,
} from "../utils/browser-preview-state";

/**
 * 内置浏览器面板的状态机：跟随后端生命周期快照、订阅帧、换档与超时兜底。
 *
 * 四条口径都来自后端，前端不重复定义：
 * - 生命周期只认 `browser.state` 与 `browser_get_state()`，按 `version` 排序；
 *   面板**不再自己拉起浏览器**：`stopped` / `starting` / `failed` 一律不发启动请求。
 * - `browser_stream_start` / `browser_stream_stop` 是**订阅语义**：只是登记/注销
 *   「这个窗口要画面」，最后一个订阅者离开才停 screencast，进程与页面按空闲 TTL 管。
 *   窗口标签由后端从调用窗口取，前端不传、也不硬编码。
 * - 帧按 `(sessionId, epoch)` 认领：`sessionId` 必须匹配、`epoch >= 当前世代`，
 *   新世代到达即按帧同步画布尺寸；旧世代帧直接丢。
 * - 订阅要续心跳（`alive`，约 45 秒一次），超时被后端摘掉时按回包 `active=false` 重订；
 *   用户的点击与标注走 `activity`，只用来重置空闲回收计时，不解锁任何东西。
 * - 非桌面宿主（Web / VS Code 侧边栏）不串流：不订阅、不听帧通知，画面直接用快照里的
 *   全幅缩略图（`fullThumbnail`）当静态截图，其余状态机不变。
 */

export type BrowserDevice = "phone" | "tablet" | "desktop";

/** 页面明暗偏好，跟档位一起下发；`noPreference` = 不模拟，跟着系统。 */
export type BrowserColorScheme = "light" | "dark" | "noPreference";

/**
 * 画面手势的语义，底栏工具按钮切换：
 * - `touch`（默认）：点画布 = 真的点页面上那个位置，页面正常响应；
 * - `pick`：点画布 = 选元素、加编号标注框；
 * - `rect` / `ellipse`：按下拖出包围盒，松手落一条标注；
 * - `text`：点一下在该落点起一个输入框，回车落一条文字标注。
 *
 * 前两种只有「点击」，后三种只有「拖拽/落点」——一次手势只允许产生一件事，
 * 否则拖框的同时会把用户刚圈住的东西点走。
 */
export type BrowserInteractionMode = "touch" | "pick" | "rect" | "ellipse" | "text";

/** 命令层原样回给前端的 viewport。订阅回包额外带地址、标题、会话标识与世代。 */
export type BrowserViewport = {
  width: number;
  height: number;
  device: BrowserDevice;
  /** 后端当前生效的明暗偏好；由快照与命令回包下发，前端不自行保存。 */
  colorScheme?: BrowserColorScheme;
  url?: string;
  title?: string;
  /** 当前实例的会话标识；帧里的 `sessionId` 与它一致才可认领。 */
  sessionId?: string;
  /** 当前推流世代；换档重开与自愈都会前进。 */
  epoch?: number;
};

/** 页面逻辑坐标上的点；从没点过时整个 `cursor` 是 `null`。 */
export type BrowserCursor = { x: number; y: number; visible: boolean };

/**
 * 这一帧由哪条后端路径产生，随帧下发：
 * - `screencast`：CDP 订阅推帧（正常路径）；
 * - `fallback`：`startScreencast` 起不来，退回每秒一帧的定时抓帧；
 * - `still`：只在前端出现（后端不下发）——非桌面宿主不串流时，用快照里的全幅缩略图
 *   合成的静态帧。
 */
export type BrowserStreamMode = "screencast" | "fallback" | "still";

/** 一帧截图。`seq` 只对真推出去的帧自增，且跨推流任务全局单调。 */
export type BrowserFrame = {
  dataUrl: string;
  width: number;
  height: number;
  seq: number;
  /** 产生这帧的浏览器实例；与当前快照的 `sessionId` 不一致即丢。 */
  sessionId: string;
  /** 产生这帧的推流世代；换档重开与 `Lagged` 自愈都会前进。 */
  epoch: number;
  device: BrowserDevice;
  cursor: BrowserCursor | null;
  url: string;
  mode: BrowserStreamMode;
};

/**
 * `browser_pick_element` 的返回；点空白时后端给 `null`。
 *
 * `rect` 与帧同一坐标系（后端已归一），所以 `previewScale` 直接可用，这里不再做任何倍率换算。
 * `uid` 是 a11y 快照里的句柄：有了它，模型后续能在 browser_operate 脚本里用 `click "@uid"` 点回同一个元素，
 * 不用猜选择器。后端没给时留空，标注照常工作。
 */
export type BrowserPickedElement = {
  nodeId: number;
  uid?: string | null;
  outerHtml: string;
  truncated: boolean;
  rect: { x: number; y: number; width: number; height: number };
  /**
   * 元素详情（标签/路径/关键样式/兄弟元素），后端契约里可选字段：
   * 后端未交付或取不到时是 null/undefined，前端只用 label/rect/outerHtml 兜底。
   */
  details?: BrowserElementDetails | null;
};

/**
 * 没有「静默帧」这种异常状态：后端只在画面或光标变化时才推帧，
 * 一秒一拍地对静态页面截图再比对，没变化就不推。所以「久没收到帧」= 画面没变，
 * 不是卡住。曾经拿 5 秒静默当异常，静态页面上一挂就长期报警，是拿错了判据。
 */
export type BrowserPreviewStatus = "idle" | "starting" | "streaming" | "error";
/**
 * 换档上限：`set_device` 之后最多等这么久。
 * 后端换档后下一拍就是新尺寸；若 Emulation 没生效，再等一拍。
 * 两拍还没来，就是出问题了——退回原档并明说「未完成」，不留一个假的选中态。
 */
const SWITCH_TIMEOUT_MS = 5000;
const WATCHDOG_TICK_MS = 1000;
/**
 * 订阅心跳间隔。后端 120 秒收不到 `alive` 就把这个订阅当掉回收，
 * 取 45 秒：掉两拍还有余量，也不至于每几秒吵一次 IPC。
 */
const HEARTBEAT_INTERVAL_MS = 45_000;
/** 用户操作上报 `activity` 的最小间隔：拖框一次能触发几十次手势事件，不节流会刷爆。 */
const ACTIVITY_THROTTLE_MS = 5_000;

/**
 * @param getConversationId 当前会话 id 的取值函数，由宿主从它现成的活跃会话状态里传进来。
 * 后端按会话取浏览器实例：所有 `browser_*` 命令（心跳除外）都必须带真实会话 id，
 * 取不到（空串）时不发请求、面板留在空态，不用占位值顶替。
 */
export function useBrowserPreview(getConversationId: () => string | null) {
  /** 后端生命周期快照的本地视图；版本号是唯一排序键。 */
  const state = ref<BrowserStateView>({ ...EMPTY_BROWSER_STATE });
  /** 用户点了但还没拿到后端回包的那一档；仅作请求在途标记，不参与展示与下发。 */
  const pendingDevice = ref<BrowserDevice | null>(null);
  const viewport = shallowRef<BrowserViewport | null>(null);
  const frame = shallowRef<BrowserFrame | null>(null);
  const status = ref<BrowserPreviewStatus>("idle");
  const errorKind = ref("");
  const errorDetail = ref("");
  const lastSeq = ref(0);
  const switchTimedOut = ref(false);
  /** 页面地址与标题：快照与帧都会回填（模型后台导航也能反映）。 */
  const pageUrl = ref("");
  const pageTitle = ref("");
  /** 当前推流路径；空串表示还没收到帧，未知。 */
  const streamMode = ref<BrowserStreamMode | "">("");
  /** 明暗设置失败的原因。与推流错误分开：推流还好好的，别把状态栏打成「出错了」。 */
  const schemeError = ref("");
  /**
   * 非桌面宿主（Web / VS Code 侧边栏）不串流：画面改用状态快照里的全幅缩略图当静态截图，
   * 既不订阅推流也不听 `browser.screenshot`。桌面宿主维持推流。
   */
  const stillPreview = !isDesktopTauriHost();

  let switchStartedAt = 0;
  let requestSeq = 0;
  let watchdog: ReturnType<typeof setInterval> | null = null;
  let heartbeat: ReturnType<typeof setInterval> | null = null;
  let unlistenFrame: (() => void) | null = null;
  let unlistenState: (() => void) | null = null;
  let started = false;
  /** 已经登记订阅的 sessionId；空串表示还没订阅上。 */
  const subscribedSessionId = ref("");
  const heartbeatFailed = ref(false);
  const connection = computed(() => {
    const view = state.value;
    if (view.status === "starting") return "connecting";
    if (view.status !== "running" || heartbeatFailed.value || errorKind.value === "start") return "disconnected";
    if (!frame.value || frame.value.sessionId !== view.sessionId || frame.value.epoch < view.epoch) return "connecting";
    if (stillPreview) return "still";
    return subscribedSessionId.value === view.sessionId && view.streamActive ? "connected" : "connecting";
  });
  /** 上次尝试订阅时的 `(sessionId, epoch)`：同一世代只试一次。 */
  let attemptedSubscribeKey = "";
  /** 本地已认领的最高世代，可能领先于快照（帧比状态事件先到）。 */
  let localEpoch = 0;
  /** 上一次上报 `activity` 的时间戳，用来节流。 */
  let lastActivityAt = 0;
  /** 订阅请求在途，避免同一拍里重复发。 */
  let streamStarting = false;
  /** 本地状态归属的会话 id；与取值函数现读现比，变了就是切了会话，要退订重置。 */
  let activeConversationId = "";

  function resolveConversationId(): string {
    try {
      return String(getConversationId() ?? "").trim();
    } catch {
      return "";
    }
  }

  /** 事件里可选的会话 id：后端还没下发这个字段时读成空串，按「一律接受」过渡。 */
  function eventConversationId(raw: unknown): string {
    if (!raw || typeof raw !== "object") return "";
    const value = (raw as { conversationId?: unknown }).conversationId;
    return typeof value === "string" ? value.trim() : "";
  }

  /** 切会话重置：状态回空态、版本水位归零，上一会话的高版本快照不能带进新会话。 */
  function resetBrowserPanelState(): void {
    state.value = { ...EMPTY_BROWSER_STATE };
    frame.value = null;
    viewport.value = null;
    streamMode.value = "";
    pageUrl.value = "";
    pageTitle.value = "";
    pendingDevice.value = null;
    switchStartedAt = 0;
    switchTimedOut.value = false;
    subscribedSessionId.value = "";
    attemptedSubscribeKey = "";
    streamStarting = false;
    localEpoch = 0;
    lastSeq.value = 0;
    lastActivityAt = 0;
    heartbeatFailed.value = false;
    status.value = "idle";
    clearError();
    schemeError.value = "";
    if (watchdog !== null) {
      clearInterval(watchdog);
      watchdog = null;
    }
    if (heartbeat !== null) {
      clearInterval(heartbeat);
      heartbeat = null;
    }
  }

  /** 退订指定会话的画面：只注销订阅，不代表后端会关浏览器进程。 */
  function unsubscribeStream(conversationId: string): void {
    if (!conversationId) return;
    void invokeTauri("browser_stream_stop", { conversationId }).catch((error) => {
      console.warn("[内置浏览器] 退订失败", { conversationId, error });
    });
  }

  /**
   * 会话同步闸口：取值函数指向了新会话时，先退掉旧会话的订阅、重置本地状态，
   * 再返回当前 id（可能为空）。所有命令入口与事件入口都先过这道闸。
   */
  function ensureConversationSynced(): string {
    const currentId = resolveConversationId();
    if (currentId === activeConversationId) return currentId;
    const previousId = activeConversationId;
    const hadSubscription = Boolean(subscribedSessionId.value || attemptedSubscribeKey);
    activeConversationId = currentId;
    // 在途的换档回包作废：请求序号推进后，旧会话的迟到结果一律丢弃。
    requestSeq += 1;
    resetBrowserPanelState();
    if (previousId && previousId !== currentId && hadSubscription) unsubscribeStream(previousId);
    return currentId;
  }

  /**
   * 面板上显示的档位只认后端：viewport 的每一次写入都来自后端快照、命令回包或推流帧。
   * 前端不保存设备真源，后端给什么就显示什么。
   */
  const selectedDevice = computed<BrowserDevice | undefined>(() => viewport.value?.device);
  /** 明暗偏好同样只认后端：取后端快照、命令回包写入的 viewport.colorScheme。 */
  const colorScheme = computed<BrowserColorScheme | undefined>(() => viewport.value?.colorScheme);
  const switching = computed(() => pendingDevice.value !== null);
  /** 生命周期状态：面板的四个分支（空态 / 启动中 / 画面 / 失败）都由它决定。 */
  const lifecycle = computed<BrowserLifecycleStatus>(() => state.value.status);
  /** `failed` 时后端给的原因；其余状态是空串。 */
  const failedReason = computed(() => state.value.reason);

  function clearError(): void {
    errorKind.value = "";
    errorDetail.value = "";
  }

  function fail(kind: string, detail: unknown): void {
    errorKind.value = kind;
    errorDetail.value = browserCommandErrorText(detail);
    status.value = "error";
    console.warn("[内置浏览器] 面板出错", { kind, detail: errorDetail.value });
  }

  /**
   * 非桌面宿主不串流：把快照里的全幅缩略图合成一张静态帧填给画面区。
   * 帧宽高取快照视口（页面逻辑坐标）而不是缩略图的像素尺寸——坐标换算只看页面尺寸，
   * 这样点击、标注的口径与推流帧一致。快照没带图时清空画面，等下一张。
   */
  function applyStillFrame(view: BrowserStateView): void {
    const viewportState = view.viewport;
    if (view.status !== "running" || !viewportState || !view.fullThumbnail) {
      frame.value = null;
      return;
    }
    const existing = frame.value;
    if (existing && existing.mode === "still" && existing.dataUrl === view.fullThumbnail) {
      // 还是同一张图：换档后视口先变了、新缩略图还没到——保留旧帧的宽高，
      // 等补拍的新图到达再一起对齐，免得这一瞬拿新视口尺寸去配旧图的比例。
      return;
    }
    frame.value = {
      dataUrl: view.fullThumbnail,
      width: viewportState.width,
      height: viewportState.height,
      seq: 0,
      sessionId: view.sessionId,
      epoch: view.epoch,
      device: viewportState.device as BrowserDevice,
      cursor: null,
      url: view.url,
      mode: "still",
    };
  }

  /** 把快照里的视口/档位/明暗同步到本地渲染状态。 */
  function adoptSnapshot(view: BrowserStateView): void {
    if (view.status === "running" && view.viewport) {
      const device = view.viewport.device as BrowserDevice;
      // 快照的世代可能落后于已经认领的帧（帧比状态事件先到）：落后时不动画布尺寸，
      // 交给新一代帧去对齐，免得把新档位的尺寸按旧快照改回去。
      const staleGeneration = view.epoch < localEpoch;
      if (!staleGeneration) {
        localEpoch = view.epoch;
        const scheme = view.viewport.colorScheme;
        const colorSchemeValue: BrowserColorScheme | undefined =
          scheme === "light" || scheme === "dark" || scheme === "noPreference" ? scheme : undefined;
        viewport.value = {
          width: view.viewport.width,
          height: view.viewport.height,
          device,
          colorScheme: colorSchemeValue,
          url: view.url || undefined,
          title: view.title || undefined,
        };
      }
      if (device === "phone" || device === "tablet" || device === "desktop") {
        if (pendingDevice.value !== null && pendingDevice.value === device) {
          pendingDevice.value = null;
          switchStartedAt = 0;
          switchTimedOut.value = false;
        }
      }
      if (view.url) pageUrl.value = view.url;
      if (view.title) pageTitle.value = view.title;
      if (stillPreview) applyStillFrame(view);
      status.value = frame.value ? "streaming" : "starting";
      return;
    }
    // 非 running：画面上那张图已经不代表任何存活实例，清掉，让面板落到空态。
    frame.value = null;
    viewport.value = null;
    streamMode.value = "";
    lastSeq.value = 0;
    pendingDevice.value = null;
    switchStartedAt = 0;
    subscribedSessionId.value = "";
    attemptedSubscribeKey = "";
    localEpoch = 0;
    if (view.status === "stopped") {
      status.value = "idle";
      pageUrl.value = "";
      pageTitle.value = "";
    } else if (view.status === "starting") {
      status.value = "starting";
    } else if (view.status === "failed") {
      status.value = "error";
    }
  }

  /**
   * 登记订阅：`browser_stream_start` 不是「起一条流」，而是「这个窗口要画面」。
   * 窗口标签由后端从调用窗口取，前端不传。同一实例重复调用是幂等的。
   */
  function maybeSubscribeStream(): void {
    // 非桌面宿主不串流：静态画面由状态快照驱动，这里不发订阅请求。
    if (stillPreview) return;
    const conversationId = ensureConversationSynced();
    if (!conversationId) return;
    const view = state.value;
    if (streamStarting) return;
    if (!shouldSubscribeBrowserStream(view, {
      sessionId: subscribedSessionId.value,
      attemptedKey: attemptedSubscribeKey,
    })) return;
    const key = browserStreamKey(view);
    attemptedSubscribeKey = key;
    streamStarting = true;
    void (async () => {
      try {
        const reply = await invokeTauri<BrowserViewport>("browser_stream_start", { conversationId });
        // 切会话后到达的旧回包不认领：订阅归属已经换了，采纳它会把画布指向上一会话的实例。
        if (!started || resolveConversationId() !== conversationId || state.value.sessionId !== view.sessionId) return;
        subscribedSessionId.value = view.sessionId;
        heartbeatFailed.value = false;
        if (errorKind.value === "start") clearError();
        if (reply && reply.width > 0 && reply.height > 0) {
          viewport.value = reply;
          if (typeof reply.epoch === "number" && reply.epoch > localEpoch) localEpoch = reply.epoch;
          if (reply.url) pageUrl.value = reply.url;
          if (typeof reply.title === "string") pageTitle.value = reply.title;
        }
        startWatchdog();
        startHeartbeat();
      } catch (error) {
        // 切会话后的迟到失败不算新会话的错，不把新面板打成错误态。
        if (!started || resolveConversationId() !== conversationId || state.value.sessionId !== view.sessionId) return;
        // notRunning 是正常空态信号：实例已经没了，等后端状态事件把面板带回空态，
        // 不弹提示、不打成错误态。把订阅键放回去，下一轮 running 还能再试。
        if (browserCommandErrorKind(error) === "notRunning") {
          subscribedSessionId.value = "";
          attemptedSubscribeKey = "";
          return;
        }
        fail("start", error);
      } finally {
        streamStarting = false;
      }
    })();
  }

  /** 续订阅。`active=false` 表示后端已经把本窗口摘掉，必须重新登记，否则画面会冻住。 */
  async function heartbeatOnce(): Promise<void> {
    try {
      const reply = await invokeTauri<{ active: boolean }>("browser_stream_heartbeat", { kind: "alive" });
      heartbeatFailed.value = !reply;
      if (!reply) return;
      if (!shouldResubscribeAfterHeartbeat(state.value, reply.active === true)) return;
      console.warn("[内置浏览器] 订阅已被回收，重新登记", { sessionId: state.value.sessionId });
      subscribedSessionId.value = "";
      attemptedSubscribeKey = "";
      maybeSubscribeStream();
    } catch (error) {
      heartbeatFailed.value = true;
      console.warn("[内置浏览器] 订阅心跳失败", { error: browserCommandErrorText(error) });
    }
  }

  function startHeartbeat(): void {
    if (heartbeat !== null) return;
    heartbeat = setInterval(() => {
      void heartbeatOnce();
    }, HEARTBEAT_INTERVAL_MS);
  }

  /**
   * 用户在面板上的操作：只报 `activity`，告诉后端「这人还在用，别按空闲回收」。
   * 它不解锁任何东西，也不代替 `alive`——两者语义不同，不能互相兼职。
   */
  function noteActivity(): void {
    if (!started) return;
    const now = Date.now();
    if (now - lastActivityAt < ACTIVITY_THROTTLE_MS) return;
    lastActivityAt = now;
    void invokeTauri<{ active: boolean }>("browser_stream_heartbeat", { kind: "activity" }).catch((error) => {
      console.warn("[内置浏览器] 活动上报失败", { error: browserCommandErrorText(error) });
    });
  }

  /**
   * 任何快照（事件或查询结果）都走这里：版本号不大于本地的一律丢弃。
   * 事件带了 conversationId 且与当前会话不一致时整条丢弃，不喂归并——
   * 那是别的会话的实例状态，采纳进来会让本面板去订别人的画面。
   * 后端还没下发该字段时读成空串，按「一律接受」过渡，等字段落地自然生效。
   */
  function applySnapshot(raw: unknown): void {
    const conversationId = ensureConversationSynced();
    const ownerId = eventConversationId(raw);
    if (ownerId && ownerId !== conversationId) return;
    const next = reduceBrowserState(state.value, raw);
    if (next === state.value) return;
    state.value = next;
    adoptSnapshot(next);
    maybeSubscribeStream();
  }

  /**
   * 帧尺寸对齐：新世代到达、或档位/像素尺寸真的变了，就按帧更新画布尺寸。
   * 帧是后端按自己那份快照抓的，本地记忆否决它只会把正常画面丢掉；
   * 同一世代内 1~2px 的抖动不重建 viewport，免得每帧都触发一次换算。
   */
  function adoptFrameSize(next: BrowserFrame, epochAdvanced: boolean): void {
    const current = viewport.value;
    if (!epochAdvanced && current) {
      const sameDevice = current.device === next.device;
      const sameSize =
        Math.abs(current.width - next.width) <= 2 && Math.abs(current.height - next.height) <= 2;
      if (sameDevice && sameSize) return;
    }
    viewport.value = {
      width: next.width,
      height: next.height,
      device: next.device,
      colorScheme: current?.colorScheme,
      url: next.url || undefined,
    };
    if (pendingDevice.value !== null && pendingDevice.value === next.device) {
      pendingDevice.value = null;
      switchStartedAt = 0;
      switchTimedOut.value = false;
    }
  }

  function onFrame(next: BrowserFrame): void {
    if (!next || !next.dataUrl) return;
    // 认领判据全部来自帧自带的 (sessionId, epoch) 与全局单调的 seq，不用本地记忆猜。
    const claim = claimBrowserFrame({
      view: state.value,
      localEpoch,
      lastSeq: lastSeq.value,
      frame: next,
    });
    if (!claim.accept) return;
    if (claim.epochAdvanced) localEpoch = claim.epoch;
    lastSeq.value = next.seq;
    adoptFrameSize(next, claim.epochAdvanced);
    frame.value = next;
    status.value = "streaming";
    // 地址随帧走：模型在后台导航，面板也能追上；帧里的值是后端最后一次已知地址。
    if (next.url) pageUrl.value = next.url;
    if (next.mode) streamMode.value = next.mode;
  }

  function startWatchdog(): void {
    if (watchdog !== null) return;
    watchdog = setInterval(() => {
      const now = Date.now();
      // 换档超时：撤销在途标记，并按后端当前档位重新对齐（同档是空操作）。
      if (pendingDevice.value !== null && switchStartedAt > 0 && now - switchStartedAt > SWITCH_TIMEOUT_MS) {
        const fallback = selectedDevice.value;
        pendingDevice.value = null;
        switchStartedAt = 0;
        switchTimedOut.value = true;
        if (fallback) void applyDevice(fallback);
      }
    }, WATCHDOG_TICK_MS);
  }

  async function applyDevice(device: BrowserDevice): Promise<void> {
    const conversationId = ensureConversationSynced();
    if (!conversationId) return;
    const seq = ++requestSeq;
    try {
      const next = await invokeTauri<BrowserViewport>("browser_stream_set_device", { device, conversationId });
      // 用户连点三档：只认最后一次请求的结果，过期返回直接丢。
      if (seq !== requestSeq) return;
      if (resolveConversationId() !== conversationId) return;
      if (!next || !next.width || !next.height) {
        throw new Error("换档返回的 viewport 无效");
      }
      viewport.value = next;
      // 换档回包带新世代：先推进本地世代，避免上一代的残帧被当成新画面认领。
      if (typeof next.epoch === "number" && next.epoch > localEpoch) localEpoch = next.epoch;
      // 后端已给出新档位，这次切换就算落地，在途标记随即撤掉。
      pendingDevice.value = null;
      switchStartedAt = 0;
      switchTimedOut.value = false;
    } catch (error) {
      if (seq !== requestSeq) return;
      pendingDevice.value = null;
      switchStartedAt = 0;
      // notRunning：实例已经不在了，这不是「换档失败」，让面板回到空态即可。
      if (browserCommandErrorKind(error) === "notRunning") return;
      // 回退失败也保持原样：选中项一直取后端档位，不留下前端自造的选中态。
      fail("switch", error);
    }
  }

  /** 只改明暗：把目标偏好发给后端，回包里的 viewport 写回前端，不做本地乐观更新。 */
  async function setColorScheme(next: BrowserColorScheme): Promise<void> {
    if (next === colorScheme.value) return;
    const conversationId = ensureConversationSynced();
    if (!conversationId) return;
    const device = selectedDevice.value;
    if (!device) return;
    try {
      const reply = await invokeTauri<BrowserViewport>("browser_set_device", {
        device,
        colorScheme: next,
        conversationId,
      });
      if (resolveConversationId() !== conversationId) return;
      if (reply && reply.width > 0 && reply.height > 0) {
        viewport.value = reply;
        if (reply.url) pageUrl.value = reply.url;
        if (typeof reply.title === "string") pageTitle.value = reply.title;
      }
      schemeError.value = "";
    } catch (error) {
      if (resolveConversationId() !== conversationId) return;
      if (browserCommandErrorKind(error) === "notRunning") return;
      schemeError.value = browserCommandErrorText(error);
      console.warn("[内置浏览器] 明暗设置失败", { device, error: schemeError.value });
    }
  }

  /**
   * 手动导航的结果也写进这唯一的地址源：面板不再让 `pageUrl` 与导航状态
   * 各存一份再做 `||` 兜底，否则刚导航完会被旧的帧地址盖回去。
   */
  function setPageUrl(url: string): void {
    pageUrl.value = url;
  }

  async function setDevice(device: BrowserDevice): Promise<void> {
    // 没有会话就没有实例可换档：不发请求、不进切换态（重置空态已由同步闸口完成）。
    if (!ensureConversationSynced()) return;
    if (device === selectedDevice.value) return;
    clearError();
    switchTimedOut.value = false;
    pendingDevice.value = device;
    switchStartedAt = Date.now();
    await applyDevice(device);
  }

  /**
   * 面板挂载入口：**先订阅状态事件，再查一次快照**，之后只跟事件。
   * 这里不主动起浏览器——订阅由 `maybeSubscribeStream` 按 `running` 状态决定。
   */
  async function start(): Promise<void> {
    if (started) return;
    started = true;
    clearError();
    if (!stillPreview && !unlistenFrame) {
      try {
        const stopListening = await listenBrowserFrames<BrowserFrame>(onFrame);
        if (!started) return stopListening();
        unlistenFrame = stopListening;
      } catch (error) {
        fail("start", error);
        return;
      }
    }
    await refreshSnapshot();
  }

  /** 按当前会话查一次快照；没有会话就不发请求，面板留在空态。 */
  async function refreshSnapshot(): Promise<void> {
    unlistenState?.();
    unlistenState = null;
    const conversationId = ensureConversationSynced();
    if (!conversationId) return;
    try {
      const subscription = subscribeBrowserState(conversationId, applySnapshot);
      unlistenState = subscription.stop;
      await subscription.ready;
    } catch (error) {
      // 查询失败只记日志：事件还在，状态会自己补上来；不当成「浏览器坏了」。
      console.warn("[内置浏览器] 读取状态失败", { error: browserCommandErrorText(error) });
    }
  }

  /**
   * 宿主在会话切换时调用：退订旧会话、重置状态与版本水位，并按新会话重新查一次快照。
   * 事件入口与命令入口也会自检切换，这里是显式路径，保证切换当帧面板就落空态。
   */
  function syncConversation(): void {
    ensureConversationSynced();
    if (!started || (!stillPreview && !unlistenFrame)) return;
    void refreshSnapshot();
  }

  async function stop(): Promise<void> {
    if (!started) return;
    started = false;
    if (unlistenState) {
      unlistenState();
      unlistenState = null;
    }
    if (unlistenFrame) {
      unlistenFrame();
      unlistenFrame = null;
    }
    if (watchdog !== null) {
      clearInterval(watchdog);
      watchdog = null;
    }
    // 心跳只在卸载时停：窗口失焦、切到后台都不该让订阅断掉。
    if (heartbeat !== null) {
      clearInterval(heartbeat);
      heartbeat = null;
    }
    try {
      // 退订这个窗口在当前会话的画面：**不代表浏览器会关**，进程与页面按空闲 TTL 管。
      // 没有会话 id 时无从退订，跳过而不是拿空串调后端；不串流的宿主压根没订阅过。
      const conversationId = activeConversationId || resolveConversationId();
      if (!stillPreview && conversationId) await invokeTauri("browser_stream_stop", { conversationId });
    } catch (error) {
      // 退订失败不该影响界面退出，记一条就够。
      console.warn("[内置浏览器] 退订失败", { error });
    }
    subscribedSessionId.value = "";
    attemptedSubscribeKey = "";
    localEpoch = 0;
    status.value = "idle";
    pendingDevice.value = null;
  }

  /** 画面点击 → 取元素。坐标换算在调用方用几何函数算好再传进来。 */
  async function pickElement(
    x: number,
    y: number,
    options: { silent?: boolean } = {},
  ): Promise<BrowserPickedElement | null> {
    const conversationId = ensureConversationSynced();
    if (!conversationId) return null;
    noteActivity();
    try {
      return await invokeTauri<BrowserPickedElement | null>("browser_pick_element", { x, y, conversationId });
    } catch (error) {
      // notRunning：实例没了，面板会自己落到空态，不把状态栏打成「出错了」。
      if (browserCommandErrorKind(error) === "notRunning") return null;
      // 补元素身份是后台动作：失败只记日志，不把状态栏打成「出错了」吓用户一跳。
      if (options.silent) {
        console.warn("[内置浏览器] 中心点取元素失败", { error });
        return null;
      }
      fail("pick", error);
      return null;
    }
  }

  /**
   * 画面点击 → 真的点页面（面板「触摸点击」模式）。
   * 坐标口径与 `pickElement` 完全一致（帧像素），后端负责换成 CDP 的视口坐标。
   */
  async function clickPoint(x: number, y: number): Promise<void> {
    const conversationId = ensureConversationSynced();
    if (!conversationId) return;
    noteActivity();
    try {
      await invokeTauri("browser_click_point", { x, y, conversationId });
      if (conversationId === activeConversationId && errorKind.value === "clickPoint") clearError();
    } catch (error) {
      if (!started || conversationId !== activeConversationId) return;
      fail("clickPoint", error);
      if (browserCommandErrorKind(error) === "notRunning") {
        resetBrowserPanelState();
        await refreshSnapshot();
      }
    }
  }

  onUnmounted(() => {
    void stop();
  });

  return {
    frame,
    viewport,
    status,
    connection,
    lifecycle,
    failedReason,
    switching,
    switchTimedOut,
    selectedDevice,
    pendingDevice,
    colorScheme,
    schemeError,
    errorKind,
    errorDetail,
    pageUrl,
    pageTitle,
    streamMode,
    setPageUrl,
    start,
    stop,
    syncConversation,
    setDevice,
    setColorScheme,
    pickElement,
    clickPoint,
    noteActivity,
  };
}
