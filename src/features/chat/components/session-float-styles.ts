// 会话悬浮操作区元素的底座外观：圆钮、胶囊与预览卡共用同一套底座
// 聊天窗（工具栏对话菜单、工作区/运行监控、时间线圆钮、思维链预览条）与 Demo 页共用同一份
// 工作条内的按钮统一走 daisyUI ghost：不画底色与描边，层次只靠文字与悬停底色；
// 悬浮区其他独立面仍用无阴影描边（不透明 base-100 底色 + 边框），非交互面（如覆盖层卡片）用磨砂 FROST_GLASS
const FROST_BORDER = "border border-base-300";

export const FROST_GLASS = `${FROST_BORDER} bg-base-100/70 backdrop-blur-md backdrop-saturate-150`;

// bg-base-100 / shadow-none 是必要的显式覆盖：这些元素带 daisyUI 的 btn 类，
// 不钉住的话 btn 自带的底色与阴影会顶回来；悬停底色由各元素自己钉（见下方圆钮）
export const FROST_SURFACE =
  `${FROST_BORDER} bg-base-100 shadow-none text-base-content/85 hover:border-base-300 hover:text-base-content active:scale-[0.98] transition-all focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/40 focus-visible:ring-offset-1`;

const FROST_BASE = `btn btn-md ${FROST_SURFACE}`;

// 圆形元素：回到底部、时间线；常态保持不透明 base-100 底，悬停底色取 daisyUI ghost 的同一档
// （base-content 10%），与工作条里那批 ghost 按钮的悬停观感一致
export const SESSION_FLOAT_FROST_CIRCLE = `${FROST_BASE} btn-circle shrink-0 hover:bg-base-content/10`;

// 时间线圆钮离底态专用底盘：与工作条根（rounded-full + 不透明 bg-base-100 + 1px border-base-300 + 无阴影）
// 同一套面，图标色取全色（不走 FROST_SURFACE 的 85%），悬停底仍是条内 ghost 同一档
// （base-content 10%）。单独成常量是因为回到底部在用 SESSION_FLOAT_FROST_CIRCLE，
// 那份底座带的 text-base-content/85 与按压缩放这次不动；贴底并入工作条时
// 时间线仍换 SESSION_GHOST_CIRCLE 走条内 ghost（见 ChatView 的 timelineEntryButtonClass）。
// shadow-none 是必要的显式覆盖：btn 自带的底色与阴影变量会被它钉住。
export const SESSION_TIMELINE_CIRCLE =
  "btn btn-md btn-circle shrink-0 border border-base-300 bg-base-100 text-base-content shadow-none hover:bg-base-content/10 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/40 focus-visible:ring-offset-1";

// 胶囊元素：工作区、运行监控；工作条是特殊胶囊 UI，显式 rounded-full，不跟全局 --radius-field。
// 不写 shrink-0，窄容器里可收缩截断
const GHOST_BASE = "btn btn-md btn-ghost";
export const SESSION_GHOST_PILL = `${GHOST_BASE} rounded-full shrink min-w-0 font-normal disabled:cursor-not-allowed disabled:opacity-50`;

// 圆钮落在工作条里时的形态：与条内其他按钮同为 ghost，不画底色与描边
export const SESSION_GHOST_CIRCLE = `${GHOST_BASE} btn-circle shrink-0`;

// 预览卡元素：思维链预览条等
export const SESSION_FLOAT_FROST_CARD = `w-fit min-w-0 max-w-full cursor-pointer rounded-2xl px-3 py-2 text-left text-xs ${FROST_SURFACE}`;
