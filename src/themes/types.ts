/** 一套主题在运行时的元信息与生命周期钩子。 */
export interface PaiThemeEntry {
  /** 小写 kebab，同时是 `:root[data-pai-theme="<id>"]` 的作用域值。 */
  id: string;
  /** 展示名，设置页直接显示。 */
  name: string;
  description?: string;
  /** 内置主题打包进前端；自定义主题从数据目录 `theme/<id>/` 读入。 */
  builtin: boolean;
  /**
   * 主题激活时挂自己的交互监听（学者主题靠它挂星火特效）。
   * 只由主题框架在切换时调用，业务组件不要直接调。
   */
  activate?: (root: HTMLElement) => void;
  /** 主题停用时卸掉 `activate` 挂的一切；框架保证切换时先调它。 */
  deactivate?: () => void;
}

/** 后端 `pai_theme_load_custom` 的返回项。 */
export interface CustomThemePayload {
  id: string;
  name: string;
  description?: string | null;
  css: string;
}

/** 生效的主题 id；空串表示「不使用主题」，回到 PAI 自带外观。 */
export type PaiThemeId = string;
