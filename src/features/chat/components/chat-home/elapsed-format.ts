/**
 * 首页磁贴计时显示格式化：
 * - 等宽紧凑格式：`02:34` / `01:02:34`（配合 `tabular-nums`，跳秒时不改变布局宽度）
 * - 中文完整格式：`2分34秒` / `1小时2分34秒`（用于 hover title 提示）
 */
export function formatElapsedTimer(value: number): string {
  if (!Number.isFinite(value) || value <= 0) return "00:00";
  const totalSeconds = Math.floor(value / 1000);
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = totalSeconds % 60;
  const mm = String(minutes).padStart(2, "0");
  const ss = String(seconds).padStart(2, "0");
  if (hours > 0) {
    return `${String(hours).padStart(2, "0")}:${mm}:${ss}`;
  }
  return `${mm}:${ss}`;
}

export function formatElapsedChinese(value: number): string {
  if (!Number.isFinite(value) || value <= 0) return "0秒";
  const totalSeconds = Math.floor(value / 1000);
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = totalSeconds % 60;
  if (hours > 0) return `${hours}小时${minutes}分${seconds}秒`;
  if (minutes > 0) return `${minutes}分${seconds}秒`;
  return `${seconds}秒`;
}
