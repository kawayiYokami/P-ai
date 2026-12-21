import type { ChatConversationOverviewItem } from "../../../types/app";
import { defaultWorkspaceNameFromPath } from "../../../utils/shell-workspaces";
import { conversationNeedsRecentAttention } from "./conversation-item-display";

export type ConversationSection = {
  key: string;
  title: string;
  items: ChatConversationOverviewItem[];
  branchRows?: ConversationBranchRow[];
  workspaceRootPath?: string;
  /** 人格分组的 agentId，用于取人格头像；非人格分组为空 */
  personaId?: string;
  /** 联系人页的顶层层级：IM 渠道段或 ACP 工作目录段；本地与任务页为空 */
  group?: "remote_im" | "acp";
};

export type ConversationSectionOrderState = {
  local: string[];
  contact: string[];
};

export type ConversationSidebarTab = "local" | "contact" | "timer";

/** 侧边栏分组依据：智能体（agent）或项目（project） */
/** 侧边栏分组依据：综合（按项目分组 + 双行富卡片）、智能体、项目 */
export type ConversationSectionGrouping = "mixed" | "agent" | "project";

/** 旧偏好归一：persona→agent、workspace→project，mixed 原样保留，读坏落 project */
export function normalizeConversationGroupingPreference(
  stored: string | null | undefined,
  legacyCompact?: string | null,
): ConversationSectionGrouping {
  const normalized = String(stored || "").trim();
  if (normalized === "mixed") return "mixed";
  if (normalized === "agent" || normalized === "persona") return "agent";
  if (normalized === "project" || normalized === "workspace") return "project";
  if (String(legacyCompact || "").trim() === "1") return "project";
  return "project";
}

export type ConversationSectionTitles = {
  recent: string;
  pinned: string;
  other: string;
  defaultWorkspace: string;
  currentProject: string;
  unknownPersona: string;
};

export function buildConversationSections(
  items: ChatConversationOverviewItem[],
  options: {
    tab: ConversationSidebarTab;
    titles: ConversationSectionTitles;
    locale?: string | string[];
    currentWorkspaceRootPath?: string;
    activeConversationId?: string;
    /** 第三个父节点的分组依据，默认 mixed（= 工作目录 + 富卡片渲染） */
    grouping?: ConversationSectionGrouping;
    /** 人格名映射（agentId -> 展示名），人格模式用于取父节点标题 */
    personaNameMap?: Record<string, string>;
  },
): ConversationSection[] {
  const { tab, titles, locale } = options;
  const grouping = options.grouping ?? "project";
  const isPersonaGrouping = grouping === "agent";
  const normalizedActiveId = String(options.activeConversationId || "").trim();
  const visibleItems = items.filter((item) => {
    const kind = String(item.kind || "local_unarchived").trim();
    // 联系人页承载两类会话：IM 渠道会话与 ACP 会话；本地列表两者都不进。
    const isContactKind = kind === "remote_im_contact" || kind === "acp_session";
    const kindMatched = tab === "contact" ? isContactKind : !isContactKind;
    if (!kindMatched) return false;
    // 会话草稿默认隐藏：仅当它正是当前打开的会话时进入「最近会话」，
    // 且不参与置顶、当前项目与工作区分组。
    if (item.isDraft && String(item.conversationId || "").trim() !== normalizedActiveId) {
      return false;
    }
    return true;
  });
  if (tab === "contact") {
    return buildRemoteConversationSections(visibleItems, {
      fallbackTitle: titles.other,
      locale,
      pinnedFirst: true,
    });
  }

  const draftActiveItems = visibleItems.filter((item) => !!item.isDraft);
  const regularItems = visibleItems.filter((item) => !item.isDraft);
  const pinned = regularItems.filter((item) => !!item.isSystemNotificationConversation);
  const others = regularItems.filter((item) => !item.isSystemNotificationConversation);

  // 「当前项目」分组：把属于当前工作区路径的会话单独列出，
  // 并从最近会话与其他工作区分组中剔除，避免重复显示。
  // 工作树感知：host 与会话路径若落在 {gitRoot}/.pai/.worktree/{id} 内，先回溯到 gitRoot 再比较。
  const currentWorkspacePath = String(options.currentWorkspaceRootPath || "").trim();
  const normalizedCurrentWorkspacePath = canonicalWorkspaceRootForComparison(currentWorkspacePath);
  const isCurrentProjectItem = (item: ChatConversationOverviewItem) =>
    !!normalizedCurrentWorkspacePath
    && canonicalWorkspaceRootForComparison(String(item.workspaceRootPath || "").trim()) === normalizedCurrentWorkspacePath;
  // 人格模式以人格为父节点，不引入工作区概念，因而没有「当前项目」分组
  const currentProjectItems = isPersonaGrouping ? [] : others.filter(isCurrentProjectItem);
  const restOthers = isPersonaGrouping ? others : others.filter((item) => !isCurrentProjectItem(item));

  // 最近会话 = 草稿会话 + 不属于当前项目的其余工作区会话
  const recentSection = buildRecentConversationSection(
    [...draftActiveItems, ...restOthers],
    titles.recent,
  );
  const sections: ConversationSection[] = [];
  if (pinned.length > 0) {
    sections.push({
      key: "pinned",
      title: titles.pinned,
      items: pinned,
    });
  }
  if (!isPersonaGrouping && !!normalizedCurrentWorkspacePath) {
    sections.push({
      key: CURRENT_PROJECT_SECTION_KEY,
      title: titles.currentProject,
      workspaceRootPath: currentWorkspacePath,
      items: sortConversationItemsPinnedFirst(currentProjectItems),
    });
  }
  if (recentSection && !isPersonaGrouping) {
    sections.push(recentSection);
  }
  // 人格模式下没有「最近会话」，草稿会话并入人格分组，避免新建会话从列表消失
  if (isPersonaGrouping) {
    return [
      ...sections,
      ...buildPersonaConversationSections([...draftActiveItems, ...restOthers], {
        fallbackTitle: titles.unknownPersona,
        personaNameMap: options.personaNameMap,
        locale,
      }),
    ];
  }
  return [
    ...sections,
    ...buildWorkspaceConversationSections(restOthers, {
      defaultWorkspaceTitle: titles.defaultWorkspace,
      locale,
      pinnedFirst: true,
    }),
  ];
}

export function buildRecentConversationSections(
  items: ChatConversationOverviewItem[],
  options: {
    /**
     * 只收 kind 命中这份白名单的会话；不传或传空 = 一条都不收。
     * 调用方自己点清要显示的 kind（本地 tab 与远程 tab 各自交自己的），不做默认放行。
     */
    includeKinds: readonly NonNullable<ChatConversationOverviewItem["kind"]>[];
    titles: ConversationSectionTitles;
    locale?: string | string[];
    currentWorkspaceRootPath?: string;
    activeConversationId?: string;
    grouping?: ConversationSectionGrouping;
    personaNameMap?: Record<string, string>;
    maxCount?: number;
  },
): ConversationSection[] {
  const { titles, locale } = options;
  const isPersonaGrouping = options.grouping === "agent";
  const normalizedActiveId = String(options.activeConversationId || "").trim();
  const includeKinds = new Set<string>(
    (Array.isArray(options.includeKinds) ? options.includeKinds : []).map((kind) => String(kind || "").trim()),
  );

  const candidates = items.filter((item) => {
    // 缺 kind 的概览项按 local_unarchived 归一（与 kind 的默认值一致），再走白名单
    const itemKind = String(item.kind || "local_unarchived").trim();
    if (!includeKinds.has(itemKind)) return false;
    if (item.isSystemNotificationConversation) return false;
    if (item.isDraft && String(item.conversationId || "").trim() !== normalizedActiveId) return false;
    return true;
  });

  if (candidates.length === 0) return [];

  const seenIds = new Set<string>();
  const sortedCandidates = candidates
    .sort((left, right) => conversationRecencyMs(right) - conversationRecencyMs(left))
    .filter((item) => {
      const id = String(item.conversationId || "").trim();
      if (!id || seenIds.has(id)) return false;
      seenIds.add(id);
      return true;
    });

  const limitedCandidates = (typeof options.maxCount === "number" && options.maxCount > 0)
    ? sortedCandidates.slice(0, options.maxCount)
    : sortedCandidates;

  if (limitedCandidates.length === 0) return [];

  if (isPersonaGrouping) {
    const byPersona = new Map<string, { title: string; personaId?: string; items: ChatConversationOverviewItem[] }>();
    for (const item of limitedCandidates) {
      const agentId = String(item.agentId || "").trim();
      const title = String(options.personaNameMap?.[agentId] || "").trim() || agentId || titles.unknownPersona;
      const key = `recent:persona:${agentId || "__unknown__"}`;
      const existing = byPersona.get(key);
      if (existing) {
        existing.items.push(item);
      } else {
        byPersona.set(key, { title, personaId: agentId || undefined, items: [item] });
      }
    }
    return Array.from(byPersona.entries())
      .map(([key, group]) => {
        const branchRows = flattenConversationBranchItems(sortConversationItemsPinnedFirst(group.items));
        return {
          key,
          title: group.title,
          personaId: group.personaId,
          items: branchRows.map((row) => row.item),
          branchRows,
          recency: group.items.reduce((max, entry) => Math.max(max, conversationRecencyMs(entry)), 0),
        };
      })
      .sort((left, right) => right.recency - left.recency)
      .map(({ recency: _recency, ...section }) => section);
  }

  const currentWorkspacePath = String(options.currentWorkspaceRootPath || "").trim();
  const normalizedCurrentWorkspacePath = canonicalWorkspaceRootForComparison(currentWorkspacePath);

  const byWorkspace = new Map<string, { title: string; workspaceRootPath?: string; items: ChatConversationOverviewItem[]; isCurrent: boolean }>();
  for (const item of limitedCandidates) {
    const path = String(item.workspaceRootPath || "").trim();
    const normalizedPath = canonicalWorkspaceRootForComparison(path);
    const isCurrent = !!normalizedCurrentWorkspacePath && normalizedPath === normalizedCurrentWorkspacePath;
    const key = isCurrent
      ? "recent:current-project"
      : `recent:workspace:${normalizedPath || "__default__"}`;
    const title = isCurrent
      ? titles.currentProject
      : (String(item.workspaceLabel || "").trim() || workspaceNameFromPath(path) || titles.defaultWorkspace);

    const existing = byWorkspace.get(key);
    if (existing) {
      existing.items.push(item);
    } else {
      byWorkspace.set(key, {
        title,
        workspaceRootPath: isCurrent ? currentWorkspacePath : (path || undefined),
        items: [item],
        isCurrent,
      });
    }
  }

  const sectionsWithRecency = Array.from(byWorkspace.entries()).map(([key, group]) => {
    const branchRows = flattenConversationBranchItems(sortConversationItemsPinnedFirst(group.items));
    return {
      key,
      title: group.title,
      workspaceRootPath: group.workspaceRootPath,
      items: branchRows.map((row) => row.item),
      branchRows,
      isCurrent: group.isCurrent,
      recency: group.items.reduce((max, entry) => Math.max(max, conversationRecencyMs(entry)), 0),
    };
  });

  return sectionsWithRecency
    .sort((left, right) => {
      if (left.isCurrent !== right.isCurrent) return left.isCurrent ? -1 : 1;
      return right.recency - left.recency;
    })
    .map(({ recency: _recency, isCurrent: _isCurrent, ...section }) => section);
}

export type ConversationBranchRow = {
  item: ChatConversationOverviewItem;
  depth: number;
  hasChildren: boolean;
  isBranch: boolean;
};

type CategoryTreeNode = {
  item: ChatConversationOverviewItem;
  children: CategoryTreeNode[];
};

/**
 * 组内建分支树（以本组内存在的 parentConversationId 为准，成环或父不在组内时按根节点处理）。
 * 使用显式队列/栈，避免外部数据深度触发递归栈溢出。
 */
function buildCategoryBranchForest(items: ChatConversationOverviewItem[]): CategoryTreeNode[] {
  const nodeById = new Map<string, CategoryTreeNode>();
  const orderedNodes: CategoryTreeNode[] = [];
  for (const item of items) {
    const id = String(item.conversationId || "").trim();
    const node: CategoryTreeNode = { item, children: [] };
    orderedNodes.push(node);
    if (id && !nodeById.has(id)) {
      nodeById.set(id, node);
    }
  }

  const parentOf = new Map<CategoryTreeNode, CategoryTreeNode>();
  for (const node of orderedNodes) {
    const id = String(node.item.conversationId || "").trim();
    const parentId = String(node.item.parentConversationId || "").trim();
    if (!parentId || parentId === id) continue;
    const parentNode = nodeById.get(parentId);
    if (!parentNode) continue;
    // 检测环：沿已有父链向上走，若遇自身则断开该边
    let cursor: CategoryTreeNode | undefined = parentNode;
    let cyclic = false;
    const seen = new Set<CategoryTreeNode>([node]);
    while (cursor) {
      if (seen.has(cursor)) {
        cyclic = true;
        break;
      }
      seen.add(cursor);
      cursor = parentOf.get(cursor);
    }
    if (cyclic) continue;
    parentOf.set(node, parentNode);
    parentNode.children.push(node);
  }

  // 每层子节点按最近活跃时间倒序排列
  for (const node of orderedNodes) {
    if (node.children.length > 1) {
      node.children.sort((left, right) => conversationRecencyMs(right.item) - conversationRecencyMs(left.item));
    }
  }

  return orderedNodes.filter((node) => !parentOf.has(node));
}

function flattenCategoryForest(roots: CategoryTreeNode[]): ConversationBranchRow[] {
  const rows: ConversationBranchRow[] = [];
  const stack: Array<{ node: CategoryTreeNode; depth: number }> = [];
  for (let i = roots.length - 1; i >= 0; i--) {
    stack.push({ node: roots[i], depth: 0 });
  }
  while (stack.length > 0) {
    const current = stack.pop()!;
    const { node, depth } = current;
    rows.push({
      item: node.item,
      depth,
      hasChildren: node.children.length > 0,
      isBranch: depth > 0,
    });
    for (let i = node.children.length - 1; i >= 0; i--) {
      stack.push({ node: node.children[i], depth: depth + 1 });
    }
  }
  return rows;
}

/** 将组内会话按 parentConversationId 展平为带深度与子项标记的行序列（找不到父会话则独立为 depth 0） */
export function flattenConversationBranchItems(items: ChatConversationOverviewItem[]): ConversationBranchRow[] {
  return flattenCategoryForest(buildCategoryBranchForest(items));
}

/**
 * 当前打开会话的祖先链：把它的视觉父行一路收集出来。
 * 用于「切到深层会话时先把祖先展开」，避免用户看到的当前会话藏在收起的子树里。
 */
export function activeBranchAncestorIds(
  rowGroups: ConversationBranchRow[][],
  targetConversationId: string,
): Set<string> {
  const ids = new Set<string>();
  const target = String(targetConversationId || "").trim();
  if (!target) return ids;
  for (const rows of rowGroups) {
    const stack: { depth: number; id: string }[] = [];
    for (const row of rows) {
      const id = String(row.item.conversationId || "").trim();
      const depth = Math.max(0, Number(row.depth || 0));
      while (stack.length > 0 && stack[stack.length - 1].depth >= depth) {
        stack.pop();
      }
      if (id === target) {
        for (const ancestor of stack) ids.add(ancestor.id);
        return ids;
      }
      if (id) stack.push({ depth, id });
    }
  }
  return ids;
}

/**
 * 折叠后哪些行要被藏起来：一行可见的前提是它自己不是收起状态，且它最近的更浅祖先也没被藏。
 * 返回被祖先连累隐藏的行索引，供渲染层直接套收起样式。深度跳跃、多级嵌套都在这里统一处理。
 */
export function hiddenBranchRowIndexes(
  rows: ConversationBranchRow[],
  isCollapsed: (conversationId: string) => boolean,
): Set<number> {
  const hidden = new Set<number>();
  const ancestorIndexAtDepth: number[] = [];
  const collapsedAt: boolean[] = [];
  for (let i = 0; i < rows.length; i++) {
    const depth = Math.max(0, Number(rows[i].depth || 0));
    let hiddenByAncestor = false;
    const startDepth = Math.min(depth, ancestorIndexAtDepth.length) - 1;
    for (let k = startDepth; k >= 0; k--) {
      const ancestorIndex = ancestorIndexAtDepth[k];
      if (ancestorIndex >= 0) {
        hiddenByAncestor = collapsedAt[ancestorIndex] === true;
        break;
      }
    }
    const id = String(rows[i].item.conversationId || "").trim();
    const selfCollapsed = rows[i].hasChildren && id.length > 0 ? isCollapsed(id) : false;
    collapsedAt[i] = hiddenByAncestor || selfCollapsed;
    // 只追加缺失的深度并清掉更深的旧记录，绝不能碰更浅的祖先索引
    while (ancestorIndexAtDepth.length < depth + 1) ancestorIndexAtDepth.push(-1);
    ancestorIndexAtDepth.fill(-1, depth + 1);
    ancestorIndexAtDepth[depth] = i;
    if (hiddenByAncestor) hidden.add(i);
  }
  return hidden;
}

function clusterRootsByAttribute(
  roots: CategoryTreeNode[],
  clusterBy: "agent" | "project",
): CategoryTreeNode[] {
  const buckets = new Map<string, CategoryTreeNode[]>();
  for (const root of roots) {
    const key = clusterBy === "project"
      ? `project:${normalizeWorkspaceSectionPath(String(root.item.workspaceRootPath || "").trim()) || "__default__"}`
      : `agent:${String(root.item.agentId || "").trim() || "__unknown__"}`;
    const bucket = buckets.get(key);
    if (bucket) bucket.push(root);
    else buckets.set(key, [root]);
  }
  const orderedBuckets = Array.from(buckets.entries()).map(([key, nodes]) => {
    const sorted = [...nodes].sort((left, right) =>
      conversationRecencyMs(right.item) - conversationRecencyMs(left.item));
    const maxRecency = sorted.reduce((max, n) => Math.max(max, conversationRecencyMs(n.item)), 0);
    return { key, sorted, maxRecency };
  });
  orderedBuckets.sort((left, right) => {
    if (left.maxRecency !== right.maxRecency) return right.maxRecency - left.maxRecency;
    return left.key.localeCompare(right.key);
  });
  return orderedBuckets.flatMap((bucket) => bucket.sorted);
}

export function buildCategoryConversationSections(
  items: ChatConversationOverviewItem[],
  options: {
    titles: ConversationSectionTitles;
    locale?: string | string[];
    grouping?: ConversationSectionGrouping;
    personaNameMap?: Record<string, string>;
  },
): ConversationSection[] {
  const { titles, locale } = options;
  const isAgentGrouping = options.grouping === "agent";

  const regularItems = items.filter((item) => {
    const itemKind = String(item.kind || "local_unarchived").trim();
    if (itemKind === "remote_im_contact" || itemKind === "acp_session") return false;
    if (item.isSystemNotificationConversation || item.isDraft) return false;
    return true;
  });

  const sections = isAgentGrouping
    ? buildPersonaConversationSections(regularItems, {
        fallbackTitle: titles.unknownPersona,
        personaNameMap: options.personaNameMap,
        locale,
      })
    : buildWorkspaceConversationSections(regularItems, {
        defaultWorkspaceTitle: titles.defaultWorkspace,
        locale,
        pinnedFirst: true,
      });

  // 组内：同属性（agent 模式聚同项目，project 模式聚同智能体）相邻成段，并把分支挂在父会话后
  const clusterBy = isAgentGrouping ? "project" : "agent";
  return sections.map((section) => {
    const roots = buildCategoryBranchForest(section.items);
    const clusteredRoots = clusterRootsByAttribute(roots, clusterBy);
    return {
      ...section,
      items: flattenCategoryForest(clusteredRoots).map((row) => row.item),
    };
  });
}

export const RECENT_CONVERSATION_SECTION_KEY = "recent";
export const CURRENT_PROJECT_SECTION_KEY = "current-project";

function buildRecentConversationSection(
  items: ChatConversationOverviewItem[],
  title: string,
): ConversationSection | null {
  const seenIds = new Set<string>();
  const recentItems = [...items]
    .sort((left, right) => conversationRecencyMs(right) - conversationRecencyMs(left))
    .filter((item) => {
      const id = String(item.conversationId || "").trim();
      if (!id || seenIds.has(id)) return false;
      seenIds.add(id);
      return true;
    });
  if (recentItems.length === 0) return null;
  return {
    key: RECENT_CONVERSATION_SECTION_KEY,
    title,
    items: recentItems,
  };
}

/** 组内按最近活跃时间倒序 */
function sortConversationItemsPinnedFirst(items: ChatConversationOverviewItem[]): ChatConversationOverviewItem[] {
  return [...items].sort((left, right) => conversationRecencyMs(right) - conversationRecencyMs(left));
}

type BuildWorkspaceConversationSectionsOptions = {
  defaultWorkspaceTitle: string;
  locale?: string | string[];
  /** 项目模式：置顶会话留在组内，需置顶优先排序 */
  pinnedFirst?: boolean;
};

type BuildRemoteConversationSectionsOptions = {
  fallbackTitle: string;
  locale?: string | string[];
  pinnedFirst?: boolean;
};

function normalizeWorkspaceSectionPath(path: string): string {
  let normalized = String(path || "").trim();
  // 剥掉 Windows 扩展长度前缀（\\?\C:\...、\\?\UNC\server\share）与设备前缀（\\.\C:\...），
  // 它们与普通路径指向同一位置，比较时必须等价对待。
  normalized = normalized
    .replace(/^\\\\\?\\unc\\/i, "//")
    .replace(/^\\\\\?\\/i, "")
    .replace(/^\\\\.\\/i, "");
  return normalized.replace(/\\/g, "/").replace(/\/+$/, "").toLocaleLowerCase();
}

export function canonicalWorkspaceRootForComparison(path: string): string {
  const normalized = normalizeWorkspaceSectionPath(path);
  if (!normalized) return "";
  // 单文件单工作树固定在 {gitRoot}/.pai/.worktree/{id}（兼容 legacy 8 位与无前导点变体），
  // 打开工作树目录时回溯到 gitRoot，保证 host 与会话能归到同一「当前项目」。
  for (const marker of ["/.pai/.worktree/", "/.pai/worktree/"]) {
    const markerIndex = normalized.indexOf(marker);
    if (markerIndex !== -1) return normalized.slice(0, markerIndex);
  }
  for (const suffix of ["/.pai/.worktree", "/.pai/worktree"]) {
    if (normalized.endsWith(suffix)) return normalized.slice(0, normalized.length - suffix.length);
  }
  return normalized;
}

function compareWorkspaceSectionText(left: string, right: string, locale?: string | string[]): number {
  return left.localeCompare(right, locale, {
    numeric: true,
    sensitivity: "base",
  });
}

function conversationRecencyMs(item: ChatConversationOverviewItem): number {
  const raw = String(item.lastMessageAt || item.updatedAt || "").trim();
  if (!raw) return 0;
  const time = Date.parse(raw);
  return Number.isFinite(time) ? time : 0;
}

/**
 * 统计最近 activeHours 小时内活跃过的会话数，用于决定「最近」大区的初始展示量。
 * items 需按最近活跃降序；计数从头部开始，遇到早于窗口的条目即停止。
 */
/**
 * 「最近」超级区块的候选 kind 白名单：**按 tab 各交自己的**，白名单之外一条都不进。
 * 本地 tab 排除远程会话是业务必然（远程会话有自己的 tab），不代表远程没有「最近」。
 */
export const RECENT_CANDIDATE_KINDS = {
  local: ["local_unarchived"],
  contact: ["remote_im_contact", "acp_session"],
} as const satisfies Record<"local" | "contact", readonly NonNullable<ChatConversationOverviewItem["kind"]>[]>;

export type RecentCandidateOptions = {
  activeConversationId?: string;
  activeHours?: number;
  nowMs?: number;
  /** 会话流水线状态：error / busy / success 都算异常，需无视时间窗口保留在「最近」 */
  pipelineStatusById?: Readonly<Record<string, string | undefined>>;
  /** 当前等待工具审批的会话 id 集合 */
  pendingApprovalConversationIds?: ReadonlySet<string>;
};

function recentCandidateNeedsAttention(
  item: ChatConversationOverviewItem,
  options: RecentCandidateOptions,
): boolean {
  const id = String(item.conversationId || "").trim();
  const pipelineStatus = id ? options.pipelineStatusById?.[id] : undefined;
  const pendingApproval = !!id && options.pendingApprovalConversationIds?.has(id) === true;
  return conversationNeedsRecentAttention(
    item,
    String(options.activeConversationId || "").trim(),
    pipelineStatus,
    pendingApproval,
  );
}

/**
 * 「最近」候选集合：按 tab 的白名单过滤，再按时间窗口过滤，最后按最近活跃倒序、按会话 id 去重。
 *
 * 时间窗口只过滤正常会话；未读、报错、待答问题、待审批、执行中、后台失败/未查看完成等异常会话
 * 无视窗口保留在候选里，并仍按活跃时间参与排序。
 */
export function recentCandidateItemsForTab(
  items: ChatConversationOverviewItem[],
  tab: "local" | "contact",
  options: RecentCandidateOptions = {},
): ChatConversationOverviewItem[] {
  const normalizedActiveId = String(options.activeConversationId || "").trim();
  const whitelistItems = recentWhitelistItemsForTab(items, tab, normalizedActiveId);
  const activeHours = Number(options.activeHours || 0);
  const cutoffMs = activeHours > 0
    ? Number(options.nowMs ?? Date.now()) - activeHours * 3600 * 1000
    : Number.NEGATIVE_INFINITY;
  const seenIds = new Set<string>();
  return whitelistItems
    .filter((item) =>
      !(activeHours > 0)
      || String(item.conversationId || "").trim() === normalizedActiveId
      || conversationRecencyMs(item) >= cutoffMs
      || recentCandidateNeedsAttention(item, options))
    .sort((left, right) => conversationRecencyMs(right) - conversationRecencyMs(left))
    .filter((item) => {
      const id = String(item.conversationId || "").trim();
      if (!id || seenIds.has(id)) return false;
      seenIds.add(id);
      return true;
    });
}

/** 白名单内、但不过时间窗口的集合：用来判断「这个 tab 到底有没有会话」，决定区块要不要渲染 */
export function recentWhitelistItemsForTab(
  items: ChatConversationOverviewItem[],
  tab: "local" | "contact",
  activeConversationId?: string,
): ChatConversationOverviewItem[] {
  const includeKinds = new Set<string>(RECENT_CANDIDATE_KINDS[tab]);
  const normalizedActiveId = String(activeConversationId || "").trim();
  return items.filter((item) => {
    const itemKind = String(item.kind || "local_unarchived").trim();
    if (!includeKinds.has(itemKind)) return false;
    if (item.isSystemNotificationConversation) return false;
    if (item.isDraft && String(item.conversationId || "").trim() !== normalizedActiveId) return false;
    return true;
  });
}

/** 只保留窗口内的会话；判据与 conversationCountWithinHours 完全一致 */
export function filterConversationsWithinHours(
  items: ChatConversationOverviewItem[],
  activeHours: number,
  nowMs: number = Date.now(),
): ChatConversationOverviewItem[] {
  if (!(activeHours > 0)) return [...items];
  const cutoffMs = nowMs - activeHours * 3600 * 1000;
  return items.filter((item) => conversationRecencyMs(item) >= cutoffMs);
}

/** 「最近」超级区块的分页/折叠记账键：每个 tab 各记各的，互不串账 */
export function recentLoadMoreSectionKey(tab: string): string {
  return `${String(tab || "").trim()}:recent`;
}

/** 读某个 tab 的「加载更多」计数；别的 tab 的计数不影响它 */
export function recentLoadMoreCount(counts: Record<string, number>, tab: string): number {
  return Math.max(0, Number(counts[recentLoadMoreSectionKey(tab)] || 0));
}

/** 只改某个 tab 的「加载更多」计数，返回新的计数表（不改入参） */
export function setRecentLoadMoreCount(
  counts: Record<string, number>,
  tab: string,
  value: number,
): Record<string, number> {
  return {
    ...counts,
    [recentLoadMoreSectionKey(tab)]: Math.max(0, Number(value) || 0),
  };
}

export function conversationCountWithinHours(
  items: ChatConversationOverviewItem[],
  activeHours: number,
  nowMs: number = Date.now(),
): number {
  if (!(activeHours > 0)) return items.length;
  const cutoffMs = nowMs - activeHours * 3600 * 1000;
  let count = 0;
  for (const item of items) {
    if (conversationRecencyMs(item) < cutoffMs) break;
    count += 1;
  }
  return count;
}

export function workspaceNameFromPath(path: string): string {
  return defaultWorkspaceNameFromPath(path);
}

export function applyConversationSectionOrder(
  sections: ConversationSection[],
  savedOrder: string[],
): { sections: ConversationSection[]; nextOrder: string[]; changed: boolean } {
  const normalizedSavedOrder = Array.isArray(savedOrder)
    ? savedOrder.map((item) => String(item || "").trim()).filter(Boolean)
    : [];
  const sectionByKey = new Map(sections.map((section) => [section.key, section] as const));
  const orderedSections: ConversationSection[] = [];
  const nextOrder: string[] = [];

  // 固定分区（置顶 / 当前项目 / 最近）不参与用户排序，始终按固定顺序排在最前。
  const FIXED_SECTION_KEYS = ["pinned", CURRENT_PROJECT_SECTION_KEY, RECENT_CONVERSATION_SECTION_KEY];
  const fixedKeySet = new Set(FIXED_SECTION_KEYS);

  for (const key of FIXED_SECTION_KEYS) {
    const section = sectionByKey.get(key);
    if (!section) continue;
    orderedSections.push(section);
    nextOrder.push(key);
    sectionByKey.delete(key);
  }

  for (const key of normalizedSavedOrder) {
    if (fixedKeySet.has(key)) continue;
    const section = sectionByKey.get(key);
    if (!section) continue;
    orderedSections.push(section);
    nextOrder.push(key);
    sectionByKey.delete(key);
  }

  for (const section of sections) {
    if (!sectionByKey.has(section.key)) continue;
    orderedSections.push(section);
    nextOrder.push(section.key);
    sectionByKey.delete(section.key);
  }

  const changed = nextOrder.length !== normalizedSavedOrder.length
    || nextOrder.some((key, index) => key !== normalizedSavedOrder[index]);

  return {
    sections: orderedSections,
    nextOrder,
    changed,
  };
}

function resolveWorkspaceSectionTitle(
  currentTitle: string,
  nextTitle: string,
  workspaceRootPath: string,
): string {
  const current = String(currentTitle || "").trim();
  const next = String(nextTitle || "").trim();
  if (!current) return next;
  if (!next) return current;
  if (current === next) return current;

  const fallback = workspaceNameFromPath(workspaceRootPath);
  const currentIsFallback = !!fallback && current.localeCompare(fallback, undefined, { sensitivity: "accent" }) === 0;
  const nextIsFallback = !!fallback && next.localeCompare(fallback, undefined, { sensitivity: "accent" }) === 0;

  if (currentIsFallback && !nextIsFallback) return next;
  if (nextIsFallback && !currentIsFallback) return current;

  return current.length >= next.length ? current : next;
}

function resolveRemoteConversationSectionMeta(
  item: ChatConversationOverviewItem,
  fallbackTitle: string,
): { channelId: string; channelName: string; hasChannel: boolean; title: string; key: string } {
  const channelId = String(item.channelId || "").trim();
  const channelName = String(item.channelName || "").trim();
  const hasChannel = !!(channelId || channelName);
  const title = channelName || channelId || fallbackTitle;
  return {
    channelId,
    channelName,
    hasChannel,
    title,
    key: `channel:${channelId || channelName || "__fallback__"}`,
  };
}

export function buildWorkspaceConversationSections(
  items: ChatConversationOverviewItem[],
  options: BuildWorkspaceConversationSectionsOptions,
): ConversationSection[] {
  const sections: ConversationSection[] = [];
  const byWorkspace = new Map<string, ConversationSection>();
  for (const item of items) {
    const path = String(item.workspaceRootPath || "").trim();
    const normalizedPath = normalizeWorkspaceSectionPath(path);
    const title = String(item.workspaceLabel || "").trim()
      || workspaceNameFromPath(path)
      || options.defaultWorkspaceTitle;
    const key = `workspace:${normalizedPath || "__default__"}`;
    const existing = byWorkspace.get(key);
    if (existing) {
      existing.title = resolveWorkspaceSectionTitle(existing.title, title, path || existing.workspaceRootPath || "");
      existing.items.push(item);
      continue;
    }
    const section = {
      key,
      title,
      workspaceRootPath: path || undefined,
      items: [item],
    };
    byWorkspace.set(key, section);
    sections.push(section);
  }
  if (options.pinnedFirst) {
    for (const section of sections) {
      section.items = sortConversationItemsPinnedFirst(section.items);
    }
  }
  return sections.sort((left, right) => {
    const leftPath = normalizeWorkspaceSectionPath(left.workspaceRootPath || "");
    const rightPath = normalizeWorkspaceSectionPath(right.workspaceRootPath || "");
    if (!!leftPath !== !!rightPath) {
      return leftPath ? -1 : 1;
    }
    return compareWorkspaceSectionText(leftPath || left.title, rightPath || right.title, options.locale)
      || compareWorkspaceSectionText(left.title, right.title, options.locale)
      || compareWorkspaceSectionText(left.key, right.key, options.locale);
  });
}

export function buildRemoteConversationSections(
  items: ChatConversationOverviewItem[],
  options: BuildRemoteConversationSectionsOptions,
): ConversationSection[] {
  const byChannel = new Map<string, {
    section: ConversationSection;
    hasChannel: boolean;
    sortTitle: string;
    sortKey: string;
  }>();
  for (const item of items) {
    const { channelId, channelName, hasChannel, title, key } = resolveRemoteConversationSectionMeta(
      item,
      options.fallbackTitle,
    );
    const existing = byChannel.get(key);
    if (existing) {
      existing.section.items.push(item);
      continue;
    }
    byChannel.set(key, {
      section: {
        key,
        title,
        items: [item],
        group: "remote_im",
      },
      hasChannel,
      sortTitle: title,
      sortKey: channelId || channelName || title,
    });
  }
  return Array.from(byChannel.values())
    .sort((left, right) => {
      if (left.hasChannel !== right.hasChannel) {
        return left.hasChannel ? -1 : 1;
      }
      return compareWorkspaceSectionText(left.sortTitle, right.sortTitle, options.locale)
        || compareWorkspaceSectionText(left.sortKey, right.sortKey, options.locale);
    })
    .map((entry) => entry.section)
    .map((section) => (options.pinnedFirst ? { ...section, items: sortConversationItemsPinnedFirst(section.items) } : section));
}

type BuildAcpConversationSectionsOptions = {
  fallbackTitle: string;
  locale?: string | string[];
  pinnedFirst?: boolean;
};

/** ACP 分组：以会话 cwd（workspaceRootPath）为父节点，标题取目录名；cwd 缺失时统一回退到 fallbackTitle。 */
export function buildAcpConversationSections(
  items: ChatConversationOverviewItem[],
  options: BuildAcpConversationSectionsOptions,
): ConversationSection[] {
  const byWorkspace = new Map<string, { section: ConversationSection; sortTitle: string }>();
  for (const item of items) {
    const rawPath = String(item.workspaceRootPath || "").trim();
    const normalizedPath = normalizeWorkspaceSectionPath(rawPath);
    const title = (rawPath ? defaultWorkspaceNameFromPath(rawPath) : "") || options.fallbackTitle;
    const key = `acp:${normalizedPath || "__unknown__"}`;
    const existing = byWorkspace.get(key);
    if (existing) {
      existing.section.items.push(item);
      continue;
    }
    byWorkspace.set(key, {
      section: {
        key,
        title,
        items: [item],
        workspaceRootPath: rawPath || undefined,
        group: "acp",
      },
      sortTitle: title,
    });
  }
  return Array.from(byWorkspace.values())
    .sort((left, right) => compareWorkspaceSectionText(left.sortTitle, right.sortTitle, options.locale))
    .map((entry) => entry.section)
    .map((section) => (options.pinnedFirst ? { ...section, items: sortConversationItemsPinnedFirst(section.items) } : section));
}

type BuildPersonaConversationSectionsOptions = {
  fallbackTitle: string;
  personaNameMap?: Record<string, string>;
  locale?: string | string[];
};

/** 人格分组：以会话的 agentId 作为父节点，标题取人格名（缺名时回退 agentId，再无则回退 fallbackTitle） */
export function buildPersonaConversationSections(
  items: ChatConversationOverviewItem[],
  options: BuildPersonaConversationSectionsOptions,
): ConversationSection[] {
  const byPersona = new Map<string, ConversationSection>();
  for (const item of items) {
    const agentId = String(item.agentId || "").trim();
    const title = String(options.personaNameMap?.[agentId] || "").trim() || agentId || options.fallbackTitle;
    const key = `persona:${agentId || "__unknown__"}`;
    const existing = byPersona.get(key);
    if (existing) {
      existing.items.push(item);
      continue;
    }
    byPersona.set(key, { key, title, items: [item], personaId: agentId || undefined });
  }
  // 组内置顶优先，其余按最近活跃时间倒序
  for (const section of byPersona.values()) {
    section.items = sortConversationItemsPinnedFirst(section.items);
  }
  return Array.from(byPersona.values())
    .sort((left, right) => compareWorkspaceSectionText(left.title, right.title, options.locale)
      || compareWorkspaceSectionText(left.key, right.key, options.locale));
}
