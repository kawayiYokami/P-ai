import { computed, onUnmounted, ref, shallowRef } from "vue";
import { invokeTauri, readTransportLocalBinaryFile } from "../../../services/tauri-api";
import { base64AttachmentFile } from "../../../services/attachment-transfer";
import { browserCommandErrorText } from "../utils/browser-preview-tools";

/**
 * GIF 录制的状态机：开始、停止、已录时长、产物路径。
 *
 * 口径：
 * - 命令名与返回字段集中在 `RECORDING_COMMANDS` / `readRecordingStart` / `readRecordingResult`，
 *   接口还在变，字段改了只动这几处。
 * - 上限由后端在 start 时下发（`maxDurationMs`）：到点后**后端自己停抓帧、自己编码落盘**，
 *   前端只负责到点停掉 ticker、发一次 stop 把产物取走。前端不写死任何秒数，0 表示上限未知。
 * - 已录时长优先取后端返回的 `duration_ms`；录制中按本地时钟走，只做给人看的进度。
 */

export type BrowserRecordingResult = {
  path: string;
  frames: number;
  durationMs: number;
  bytes: number;
  /** 后端因为超出大小上限降过帧：必须提示，不能静默。 */
  truncated: boolean;
};

/** start 的返回值。`maxDurationMs = 0` 表示后端没给上限（旧接口只回字符串），此时不倒计时。 */
export type BrowserRecordingStart = {
  id: string;
  maxDurationMs: number;
  fps: number;
};

const RECORDING_COMMANDS = Object.freeze({
  start: "browser_recording_start",
  stop: "browser_recording_stop",
});

/** 录制中每多久刷新一次已录时长。只影响数字跳动，不影响判定。 */
const TICK_MS = 250;

/**
 * start 的回包：新接口是 `{ id, maxDurationMs, fps }`，旧接口是录制 id 字符串。
 * 字符串按 id 认、上限留 0（未知 → 不倒计时自动停），等后端全量升级后这条兼容分支自然失效。
 */
function readRecordingStart(payload: unknown): BrowserRecordingStart {
  if (typeof payload === "string") {
    return { id: payload.trim(), maxDurationMs: 0, fps: 0 };
  }
  const source = (payload || {}) as {
    id?: unknown;
    maxDurationMs?: unknown;
    max_duration_ms?: unknown;
    fps?: unknown;
  };
  const limit = Number(source.maxDurationMs ?? source.max_duration_ms ?? 0);
  return {
    id: String(source.id ?? "").trim(),
    maxDurationMs: Number.isFinite(limit) && limit > 0 ? limit : 0,
    fps: Number(source.fps ?? 0) || 0,
  };
}

function readRecordingResult(payload: unknown): BrowserRecordingResult {
  const source = (payload || {}) as {
    path?: unknown;
    frames?: unknown;
    duration_ms?: unknown;
    durationMs?: unknown;
    bytes?: unknown;
    truncated?: unknown;
  };
  const duration = Number(source.duration_ms ?? source.durationMs ?? 0);
  return {
    path: String(source.path ?? "").trim(),
    frames: Number(source.frames ?? 0) || 0,
    durationMs: Number.isFinite(duration) && duration > 0 ? duration : 0,
    bytes: Number(source.bytes ?? 0) || 0,
    truncated: source.truncated === true,
  };
}

/** `m:ss`；不足一分钟只显示秒，读数不跳位。 */
export function formatRecordingDuration(millis: number): string {
  const total = Math.max(0, Math.round((Number(millis) || 0) / 1000));
  const minutes = Math.floor(total / 60);
  const seconds = total % 60;
  const pad = (value: number) => String(value).padStart(2, "0");
  return minutes > 0 ? `${minutes}:${pad(seconds)}` : `${seconds}s`;
}

/**
 * @param getConversationId 当前会话 id 的取值函数，与其余浏览器 composable 同一写法。
 * 后端按会话取实例，起停录制都必须带真实会话 id；取不到时不发请求。
 * 录制开始时把当时的 id 记下来：期间切了会话，停止仍要停在原会话那次录制上，
 * 只是结果不写进新会话、不交给新会话的面板入对话。
 */
export function useBrowserRecording(getConversationId: () => string | null) {
  const recordingId = ref("");
  const starting = ref(false);
  const stopping = ref(false);
  const elapsedMs = ref(0);
  /** 后端下发的录制上限（毫秒）；0 表示未知，此时不倒计时自动停。 */
  const maxDurationMs = ref(0);
  const errorText = ref("");
  const lastResult = shallowRef<BrowserRecordingResult | null>(null);
  /** 最近一次产物是不是到点自动结束的：界面据此换一句提示。 */
  const lastResultAutoStopped = ref(false);

  let ticker: ReturnType<typeof setInterval> | null = null;
  let startedAt = 0;
  /** 本次录制归属的会话 id；空串表示当前没有进行中的录制。 */
  let recordingConversationId = "";
  /** 到点自动停只触发一次：ticker 每 250ms 一跳，不设标志会反复发 stop。 */
  let autoStopFired = false;

  function resolveConversationId(): string {
    try {
      return String(getConversationId() ?? "").trim();
    } catch {
      return "";
    }
  }

  const recording = computed(() => !!recordingId.value);

  function stopTicker(): void {
    if (ticker !== null) {
      clearInterval(ticker);
      ticker = null;
    }
  }

  function startTicker(): void {
    stopTicker();
    startedAt = Date.now();
    elapsedMs.value = 0;
    autoStopFired = false;
    ticker = setInterval(() => {
      elapsedMs.value = Date.now() - startedAt;
      const limit = maxDurationMs.value;
      if (limit <= 0 || autoStopFired) return;
      if (elapsedMs.value < limit) return;
      // 秒数停在限值上，不再往上涨；产物由这一次 stop 取走，只发一次。
      autoStopFired = true;
      elapsedMs.value = limit;
      void stop(true);
    }, TICK_MS);
  }

  async function start(): Promise<void> {
    if (recording.value || starting.value) return;
    // 没有会话就没有实例可录：不发请求（不拿空串或占位值顶替）。
    const conversationId = resolveConversationId();
    if (!conversationId) return;
    starting.value = true;
    errorText.value = "";
    try {
      const reply = await invokeTauri<unknown>(RECORDING_COMMANDS.start, { conversationId });
      const info = readRecordingStart(reply);
      // 等待期间切了会话：这次录制属于旧会话，不认领进新会话状态，顺手停掉免得无人收尾地一直录。
      if (resolveConversationId() !== conversationId) {
        void invokeTauri(RECORDING_COMMANDS.stop, { conversationId }).catch(() => undefined);
        console.warn("[内置浏览器] 开始录制期间已切会话，已停掉迟到的录制", { conversationId });
        return;
      }
      recordingConversationId = conversationId;
      recordingId.value = info.id || "recording";
      maxDurationMs.value = info.maxDurationMs;
      startTicker();
    } catch (error) {
      if (resolveConversationId() !== conversationId) return;
      errorText.value = browserCommandErrorText(error);
      console.warn("[内置浏览器] 开始录制失败", { error: errorText.value });
    } finally {
      starting.value = false;
    }
  }

  /**
   * 停止并返回产物；失败时返回 null，原因留在 `errorText` 里。
   * 停止命令带的是录制开始时记下的会话 id（可能与当前会话不同）：那次录制确实在原会话上，
   * 停错会话等于没停。切会话后停掉的结果按迟到结果处理——不写状态、返回 null，
   * 调用方据此不会把旧会话的录制文件插进新会话的对话。
   *
   * `auto` 只在到点自动结束（ticker）时传 true，与手动停止共用这一条路径；
   * 它只影响回执上的标记，不改变停法。
   */
  async function stop(auto = false): Promise<BrowserRecordingResult | null> {
    if (!recording.value || stopping.value) return null;
    const conversationId = recordingConversationId || resolveConversationId();
    stopping.value = true;
    errorText.value = "";
    try {
      // 没有可用的会话 id 就不发请求；本地录制态在 finally 里照常清掉。
      if (!conversationId) return null;
      const reply = await invokeTauri<unknown>(RECORDING_COMMANDS.stop, { conversationId });
      if (resolveConversationId() !== conversationId) return null;
      const result = readRecordingResult(reply);
      // 后端给了时长就以它为准：本地计时含了命令往返的零头。
      elapsedMs.value = result.durationMs || elapsedMs.value;
      // 先写标记再写产物：观察 lastResult 的那一侧读到产物时标记已经就位。
      lastResultAutoStopped.value = auto;
      lastResult.value = result;
      return result;
    } catch (error) {
      if (resolveConversationId() !== conversationId) return null;
      errorText.value = browserCommandErrorText(error);
      console.warn("[内置浏览器] 停止录制失败", { error: errorText.value });
      return null;
    } finally {
      stopping.value = false;
      recordingId.value = "";
      recordingConversationId = "";
      stopTicker();
    }
  }

  /** 组件卸载时后端那边可能还在录：尽力停一次，不改变界面状态。 */
  function abandon(): void {
    if (!recording.value) return;
    const conversationId = recordingConversationId || resolveConversationId();
    recordingId.value = "";
    recordingConversationId = "";
    stopTicker();
    if (!conversationId) return;
    void invokeTauri(RECORDING_COMMANDS.stop, { conversationId }).catch(() => undefined);
  }

  onUnmounted(abandon);

  return {
    recording,
    starting,
    stopping,
    elapsedMs,
    maxDurationMs,
    errorText,
    lastResult,
    lastResultAutoStopped,
    start,
    stop,
  };
}

/**
 * 录制产物路径 → 可直接塞进对话附件通道的 `File`。
 *
 * 走的是既有的本机二进制读取通道（`read_local_binary_file`），
 * 与拖拽本机文件、截图入对话用的是同一条 ingest，不另开 IPC。
 */
export async function recordingFileFromPath(path: string, fileName: string): Promise<File> {
  const binary = await readTransportLocalBinaryFile<{ mime?: string; bytesBase64?: string }>({ path });
  const bytesBase64 = String(binary?.bytesBase64 ?? "").trim();
  if (!bytesBase64) throw new Error("录制文件内容为空");
  const mime = String(binary?.mime ?? "").trim() || "image/gif";
  return base64AttachmentFile(fileName, bytesBase64, mime);
}
