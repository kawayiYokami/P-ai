/**
 * 聊天导出独立模块的入参。
 *
 * 两种喂法：真实 `ChatMessageBlock[]`（生产，界面里正在用的那份），
 * 或纯 JSON 消息（demo 页 / 夹具）。渲染（离屏挂载 ShareDocument → ChatMessageItem）、
 * 样式内联、资源转 data URL 全部在模块内部，调用方不需要挂 DOM、不需要知道 Vue。
 */
import type { ChatMessageBlock } from "../../../types/app";

export type ChatExportImageInput = {
  /** 已有直链或 data URL；http(s) / tauri.localhost 地址会在模块内取回转 data URL */
  src?: string;
  mime?: string;
  bytesBase64?: string;
  mediaRef?: string;
  alt?: string;
};

export type ChatExportRemoteOrigin = {
  senderName?: string;
  remoteContactName?: string;
};

export type ChatExportMessage = {
  id: string;
  role?: string;
  speakerAgentId?: string;
  tone?: "user" | "assistant";
  displayName?: string;
  avatarUrl?: string;
  /** ISO 时间字符串；已格式化的文本用 createdAtText，二者都给时以 createdAtText 为准 */
  createdAt?: string;
  createdAtText?: string;
  text?: string;
  activityReasoningCharCount?: number;
  thinkingSummary?: string;
  /** 折叠块里展示的思考正文 */
  activityThinkingText?: string;
  /** 工具调用清单：折叠块里逐条列出（名 + 参数摘要） */
  toolCalls?: Array<{ name: string; argsText?: string; status?: string }>;
  images?: ChatExportImageInput[];
  attachmentFiles?: Array<{ fileName?: string } | string>;
  audios?: unknown[];
  audioCount?: number;
  remoteImOrigin?: ChatExportRemoteOrigin | null;
};

export type ChatExportPersona = {
  name: string;
  avatarUrl?: string;
};

export type ChatExportInput = {
  /** 真实会话消息块（生产路径）：给了它就跳过 JSON 投影，直接渲染这份 */
  blocks?: ChatMessageBlock[];
  /** 纯 JSON 入参（demo 页 / 夹具） */
  messages: ChatExportMessage[];
  personas: Record<string, ChatExportPersona>;
  /** 消息块路径用的署名与头像映射：speakerAgentId → 名字 / 头像 */
  personaNameMap?: Record<string, string>;
  personaAvatarUrlMap?: Record<string, string>;
  user: { alias: string; avatarUrl?: string };
  theme: { name: string; mode: "light" | "dark" };
  options?: {
    title?: string;
    subtitle?: string;
    projectUrl?: string;
    /** 固定导出时间文本；不给时用当前时间。测试夹具用它保证快照稳定 */
    exportAtText?: string;
    /** true 时在同一挂载节点上跑 modern-screenshot 生成 png */
    png?: boolean;
  };
};

export type ChatExportResult = {
  html: string;
  png?: string;
};
