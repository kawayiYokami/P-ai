import type { ChatMessageBlock } from "../../../types/app";

/**
 * 导出文档的渲染模型。
 *
 * 消息区直接吃真实 `ChatMessageBlock[]`，交给 `ChatMessageItem` 渲染 ——
 * 导出与界面共用同一棵组件树，不再维护一套平行的简化模板。
 */
export type ShareDocumentModel = {
  title: string;
  subtitle?: string;
  exportAtText: string;
  projectUrl: string;
  qrDataUrl: string;
  brandIconUrl: string;
  isDark: boolean;
  userAlias: string;
  userAvatarUrl: string;
  personaNameMap: Record<string, string>;
  personaAvatarUrlMap: Record<string, string>;
  blocks: ChatMessageBlock[];
  width?: number;
};
