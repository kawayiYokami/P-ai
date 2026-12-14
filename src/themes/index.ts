/**
 * 主题框架入口：每个窗口入口 `import "./themes/index"` 即完成引导。
 *
 * 七个 `src/main-*.ts` 各管一个窗口，各自 import 一次 —— 保持「每个窗口独立入口」的
 * 现有结构，不做跨窗口共享 chunk。
 */
import { bootstrapPaiThemes } from "./use-pai-theme";

export { activeTheme, activeThemeId, availableThemes, reloadCustomThemes, setActiveTheme } from "./use-pai-theme";
export { BUILTIN_THEMES, SCHOLAR_THEME } from "./registry";
export type { CustomThemePayload, PaiThemeEntry, PaiThemeId } from "./types";

bootstrapPaiThemes();
