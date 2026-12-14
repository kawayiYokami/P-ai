/**
 * 内置主题注册表。
 *
 * 主题 CSS 按需加载：只有第一次激活某主题时才把它的样式表拉进页面，未激活时
 * 一个字节都不生效 —— 主题不该在「不使用主题」时还动界面。
 *
 * 作用域约定：主题 CSS 最外层自带 `:root[data-pai-theme="<id>"]`（以及
 * `[data-pai-theme-mode="dark|light"]` 分支），所以样式表常驻、切换主题只需要改
 * 根节点属性，不必反复增删 `<style>`。
 */
import { activateScholarEffects, deactivateScholarEffects } from "./scholar";
import type { PaiThemeEntry } from "./types";

let scholarCssLoaded: Promise<void> | null = null;

/** 学者主题的六份样式表只在首次启用时加载，之后复用同一个 Promise。 */
function loadScholarCss(): Promise<void> {
  if (!scholarCssLoaded) {
    scholarCssLoaded = Promise.all([
      import("./scholar/skin.css"),
      import("./scholar/depth.css"),
      import("./scholar/sky.css"),
      import("./scholar/workspaces.css"),
      import("./scholar/chat-stage.css"),
      import("./scholar/chat-dialog.css"),
    ])
      .then(() => undefined)
      .catch(() => {
        // 样式拉取失败只影响外观，不影响主题状态；允许下次激活重试。
        scholarCssLoaded = null;
      });
  }
  return scholarCssLoaded;
}

/** 学者主题：紫金深空调色 + 按钮点击溅星火。框架的第一个样本。 */
export const SCHOLAR_THEME: PaiThemeEntry = {
  id: "scholar",
  name: "学者",
  description: "紫金调色的深空皮肤，按钮与侧栏带金色描边，点击溅出星火。",
  builtin: true,
  swatches: {
    primary: "#ceafff",
    secondary: "#efce94",
    accent: "#90e2ed",
    neutral: "#463660",
    success: "#73dbb0",
    warning: "#ffcb7a",
    error: "#ff9cae",
    info: "#9dccff",
  },
  activate: (root) => {
    void loadScholarCss();
    activateScholarEffects(root);
  },
  deactivate: deactivateScholarEffects,
};

/** 打包进前端的全部主题；设置页按这个顺序展示。 */
export const BUILTIN_THEMES: readonly PaiThemeEntry[] = [SCHOLAR_THEME];
