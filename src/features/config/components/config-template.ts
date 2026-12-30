export type ConfigTemplateControl = "toggle" | "select" | "text" | "number" | "textarea";

export type ConfigTemplateOption = {
  label: string;
  value: string;
};

export type ConfigTemplateField = {
  key: string;
  label: string;
  description?: string;
  type: ConfigTemplateControl;
  options?: ConfigTemplateOption[];
  placeholder?: string;
  min?: number;
  max?: number;
  step?: number;
  disabled?: boolean;
  stacked?: boolean;
};

export type ConfigTemplateRow = {
  key?: string;
  items: ConfigTemplateField[];
  /** 为 true 时行容器不吃内边距，由行内内容自己排到卡片边缘 */
  flush?: boolean;
};

export type ConfigTemplateGroup = {
  key?: string;
  title: string;
  rows: ConfigTemplateRow[];
};
