/**
 * Token 数量的紧凑写法：1234 → 1.23K，2500000 → 2.5M。
 * 用量墙与侧栏设置菜单共用一份口径，避免同一数字在两处显示成不同形态。
 */
export function formatTokens(value: number): string {
  const numeric = Number(value || 0);
  if (!Number.isFinite(numeric)) return "0";
  const abs = Math.abs(numeric);
  const units = [
    { threshold: 1_000_000_000_000, suffix: "T" },
    { threshold: 1_000_000_000, suffix: "B" },
    { threshold: 1_000_000, suffix: "M" },
    { threshold: 1_000, suffix: "K" },
  ];
  for (const unit of units) {
    if (abs >= unit.threshold) {
      const scaled = numeric / unit.threshold;
      const digits = Math.abs(scaled) >= 100 ? 0 : Math.abs(scaled) >= 10 ? 1 : 2;
      return `${scaled.toFixed(digits).replace(/\.0+$|(\.\d*[1-9])0+$/, "$1")}${unit.suffix}`;
    }
  }
  return new Intl.NumberFormat("zh-CN").format(Math.round(numeric));
}
