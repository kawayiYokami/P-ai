<template>
  <div
    ref="rendererRootRef"
    v-bind="attrs"
    class="pai-md-renderer"
    :class="[resolvedIsDark ? 'pai-md-dark' : 'pai-md-light', variant === 'document' ? 'pai-md-document' : 'pai-md-chat']"
    @click="emit('click', $event)"
  >
    <BlockRenderer
      :blocks="visibleBlocks"
      :is-dark="resolvedIsDark"
      :streaming="streaming"
      :local-image-base-path="localImageBasePath"
      :message-id="messageId"
      :footnote-index-map="footnoteIndexMap"
      :on-image-preview="handleImagePreview"
    />
  </div>
</template>

<script setup lang="ts">
import { computed, defineComponent, h, onBeforeUnmount, ref, useAttrs, watch, type PropType, type VNodeChild } from "vue";
import { useI18n } from "vue-i18n";
import { looksLikeInlineCodeFileHref, normalizeLocalLinkHref, parseLocalFileReference } from "../utils/local-link";
import { parseInlineSegments, normalizedTableRow, type MarkdownBlock, type InlineSegment } from "./parse-markdown";
import { IncrementalMarkdownBlockParser, UNSTABLE_TAIL_BLOCKS } from "./incremental-markdown";
import CodeBlock from "./CodeBlock";
import { useCurrentThemeIsDark } from "../../shell/composables/use-app-theme";
import LazyMarkdownImage from "./LazyMarkdownImage";
import type { MarkdownImagePreviewPayload } from "./MarkdownImage";
import { stableMarkdownRuntimeKey } from "./markdown-runtime-key";

// ========== 内联与嵌套解析缓存：避免流式每帧全量重解析 ==========
const INLINE_CACHE_MAX = 800;
const inlineSegmentCache = new Map<string, InlineSegment[]>();
function cachedParseInlineSegments(text: string): InlineSegment[] {
  const cached = inlineSegmentCache.get(text);
  if (cached) return cached;
  const segs = parseInlineSegments(text);
  if (inlineSegmentCache.size >= INLINE_CACHE_MAX) {
    const first = inlineSegmentCache.keys().next().value as string | undefined;
    if (first !== undefined) inlineSegmentCache.delete(first);
  }
  inlineSegmentCache.set(text, segs);
  return segs;
}

const NESTED_SIMPLE_CACHE_MAX = 200;
const nestedSimpleCache = new Map<string, MarkdownBlock[]>();
const nestedIncrementalParsers = new Map<string, IncrementalMarkdownBlockParser>();
function evictNestedParsersIfNeeded() {
  if (nestedIncrementalParsers.size <= 120) return;
  let count = 0;
  for (const key of nestedIncrementalParsers.keys()) {
    nestedIncrementalParsers.delete(key);
    count += 1;
    if (count >= 20) break;
  }
}

defineOptions({
  inheritAttrs: false,
});

const props = withDefaults(defineProps<{
  text?: string;
  isDark?: boolean;
  streaming?: boolean;
  variant?: "chat" | "document";
  localImageBasePath?: string;
  /** 当前渲染所属消息 id：本地图片缓存据此判断「新消息首次带图」并校验文件修改时间。 */
  messageId?: string;
}>(), {
  // 缺省留 undefined：区分「调用方显式说了明/暗」与「压根没传」，没传时跟随当前主题
  isDark: undefined,
});
const emit = defineEmits<{
  (e: "click", event: MouseEvent): void;
  (e: "mathContextMenu", payload: { clientX: number; clientY: number; copyText: string }): void;
  (e: "openImagePreview", payload: MarkdownImagePreviewPayload): void;
}>();
const attrs = useAttrs();

// 没显式传 isDark 时按当前主题自己判：暗色面板上不能用 github-light 的深色代码字
const themeIsDark = useCurrentThemeIsDark();
const resolvedIsDark = computed(() => props.isDark ?? themeIsDark.value);

// 事件处理器必须是稳定引用：写成模板里的内联箭头，每次 render 都会生成新函数，
// 子组件的 props 就被判定为变化而更新，块级边界会整片失效
function handleImagePreview(payload: MarkdownImagePreviewPayload): void {
  emit("openImagePreview", payload);
}

const { t } = useI18n();
const rendererRootRef = ref<HTMLElement | null>(null);
const rendererInstanceId = `md-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;

// dev 下统计块组件被重渲染的次数：流式期间若只有尾部块在涨，说明块级边界生效；
// 若每帧涨 N 个（N=块数），说明 props 没稳住，组件边界白拆
const blockRenderCounts: Record<string, number> = { __blocks: 0, __containers: 0, __setups: 0 };
if (import.meta.env.DEV && typeof window !== "undefined") {
  (window as unknown as Record<string, unknown>).__ecallMdBlockRenders = blockRenderCounts;
}
const activeFootnoteId = ref("");
let activeFootnoteTimer = 0;

function resolveMathCopyText(text: string, raw: string, display: boolean): string {
  const normalizedRaw = String(raw || "").trim();
  if (normalizedRaw) return normalizedRaw;
  return display ? `$$\n${text}\n$$` : `$${text}$`;
}

// ==================== Streaming rAF 合批 ====================
const committedText = ref(props.text ?? "");
let pendingRawText = props.text ?? "";
let rafId = 0;

function flushPendingTextToCommitted() {
  rafId = 0;
  if (pendingRawText !== committedText.value) {
    committedText.value = pendingRawText;
  }
}

function scheduleRafFlush() {
  if (rafId) return;
  rafId = window.requestAnimationFrame(flushPendingTextToCommitted);
}

function commitTextImmediately(next: string) {
  if (rafId) {
    window.cancelAnimationFrame(rafId);
    rafId = 0;
  }
  pendingRawText = next;
  committedText.value = next;
}

watch(
  () => props.text,
  (nextRaw) => {
    const next = nextRaw ?? "";
    pendingRawText = next;
    if (!props.streaming) {
      commitTextImmediately(next);
      return;
    }
    scheduleRafFlush();
  },
);

watch(
  () => props.streaming,
  (streaming, prevStreaming) => {
    if (streaming && !prevStreaming) {
      pendingRawText = props.text ?? "";
      if (pendingRawText !== committedText.value) scheduleRafFlush();
    }
    if (!streaming) {
      if (rafId) {
        window.cancelAnimationFrame(rafId);
        rafId = 0;
      }
      const next = props.text ?? "";
      pendingRawText = next;
      committedText.value = next;
    }
  },
);

// 8ms 配合 rAF 逐帧攒批，120Hz≈8.3ms 直出，避免无谓的高频重复重解析
const STREAM_PARSE_THROTTLE_MS = 8;

// 实例级状态（每个组件实例独立）
const parseState = {
  lastParseTime: 0,
  cachedBlocks: [] as MarkdownBlock[],
  cachedText: "",
  incrementalParser: new IncrementalMarkdownBlockParser(),
  batchLimit: 0,
  batchTimer: 0,
  parseRetryTimer: 0,
};

const batchRendered = ref(0);
const parseRetryTick = ref(0);

function clearParseRetryTimer() {
  if (!parseState.parseRetryTimer) return;
  clearTimeout(parseState.parseRetryTimer);
  parseState.parseRetryTimer = 0;
}

function clearNestedCaches() {
  nestedSimpleCache.clear();
  nestedIncrementalParsers.clear();
}

function parseAndCacheBlocks(text: string, streaming: boolean): MarkdownBlock[] {
  clearParseRetryTimer();
  const prevText = parseState.cachedText;
  const isAppend = !prevText || text.startsWith(prevText);
  if (streaming && prevText && !isAppend) {
    // 非追加改写（如回退/重放）清空嵌套增量解析器，避免旧尾巴残留
    clearNestedCaches();
  }
  if (!streaming && (nestedSimpleCache.size > 0 || nestedIncrementalParsers.size > 0)) {
    clearNestedCaches();
  }
  parseState.lastParseTime = Date.now();
  parseState.cachedText = text;
  // 解析只有增量一条路：非流式也在同一个壳里解析完就 finalize，
  // 不能退回「全量解析 + reset」——收尾那一帧块身份会整体换新，整篇重建一次。
  const blocks = parseState.incrementalParser.parse(text);
  parseState.cachedBlocks = streaming
    ? blocks
    : parseState.incrementalParser.finalize();
  return parseState.cachedBlocks;
}

function scheduleStreamingParseRetry(delayMs: number) {
  if (parseState.parseRetryTimer) return;
  parseState.parseRetryTimer = window.setTimeout(() => {
    parseState.parseRetryTimer = 0;
    parseRetryTick.value += 1;
  }, Math.max(1, delayMs));
}

const allBlocks = computed<MarkdownBlock[]>(() => {
  void parseRetryTick.value;
  const text = props.streaming ? committedText.value : (props.text ?? "");
  if (!text) {
    parseState.incrementalParser.reset();
    parseState.cachedText = "";
    parseState.cachedBlocks = [];
    return [];
  }

  if (!props.streaming) {
    return parseAndCacheBlocks(text, false);
  }

  // Streaming: throttle re-parses
  const now = Date.now();
  if (parseState.cachedText === text) return parseState.cachedBlocks;
  const elapsed = now - parseState.lastParseTime;
  if (elapsed < STREAM_PARSE_THROTTLE_MS && parseState.cachedBlocks.length > 0) {
    scheduleStreamingParseRetry(STREAM_PARSE_THROTTLE_MS - elapsed);
    return parseState.cachedBlocks;
  }
  return parseAndCacheBlocks(text, true);
});

// Batch rendering for streaming: reveal blocks progressively
// 参考 x-markdown-vue：流式时不做 20/10/24ms 逐批放出，改为 rAF 直出；仅首包超长时仍保留批限作为保护
const visibleBlocks = computed<MarkdownBlock[]>(() => {
  const blocks = allBlocks.value;
  if (!props.streaming) {
    return blocks;
  }
  if (parseState.batchLimit > 0 && parseState.batchLimit < blocks.length) {
    return blocks.slice(0, parseState.batchLimit);
  }
  return blocks;
});

// 没有脚注的消息占绝大多数，这里必须返回同一个空对象：这个 map 会作为 props 传进每个块组件，
// 每帧新建一个空 {} 会让所有块组件的 props 变化、整篇重新渲染，块级边界就白拆了。
const EMPTY_FOOTNOTE_MAP: Record<string, number> = Object.freeze({}) as Record<string, number>;
const footnoteIndexMap = computed<Record<string, number>>(() => {
  let count = 0;
  const map: Record<string, number> = {};
  for (const block of allBlocks.value) {
    if (block.type !== "footnotes") continue;
    block.items.forEach((item, index) => {
      map[item.id] = index + 1;
      count += 1;
    });
  }
  return count > 0 ? map : EMPTY_FOOTNOTE_MAP;
});

// Progressive batch reveal during streaming
watch(
  () => allBlocks.value.length,
  (newLen) => {
    if (!props.streaming) {
      parseState.batchLimit = 0;
      batchRendered.value = newLen;
      return;
    }
    if (parseState.batchLimit === 0) {
      parseState.batchLimit = Math.min(newLen, 20);
      batchRendered.value = parseState.batchLimit;
    }
    scheduleBatchReveal(newLen);
  },
);

watch(
  () => props.streaming,
  (streaming) => {
    if (!streaming) {
      clearParseRetryTimer();
      parseState.incrementalParser.reset();
      parseState.batchLimit = 0;
      if (parseState.batchTimer) {
        clearTimeout(parseState.batchTimer);
        parseState.batchTimer = 0;
      }
    }
  },
);

function scheduleBatchReveal(targetLen: number) {
  if (parseState.batchTimer) return;
  if (parseState.batchLimit >= targetLen) return;
  parseState.batchTimer = window.setTimeout(() => {
    parseState.batchTimer = 0;
    parseState.batchLimit = Math.min(parseState.batchLimit + 10, allBlocks.value.length);
    batchRendered.value = parseState.batchLimit;
    if (parseState.batchLimit < allBlocks.value.length) {
      scheduleBatchReveal(allBlocks.value.length);
    }
  }, 24);
}

onBeforeUnmount(() => {
  if (rafId) {
    window.cancelAnimationFrame(rafId);
    rafId = 0;
  }
  clearParseRetryTimer();
  if (parseState.batchTimer) {
    clearTimeout(parseState.batchTimer);
    parseState.batchTimer = 0;
  }
  clearNestedCaches();
  if (activeFootnoteTimer) {
    clearTimeout(activeFootnoteTimer);
    activeFootnoteTimer = 0;
  }
});

// ==================== Heading Tag Helper ====================

function headingTag(level: unknown): "h1" | "h2" | "h3" | "h4" {
  const normalized = Math.min(4, Math.max(1, Number(level) || 4));
  return `h${normalized}` as "h1" | "h2" | "h3" | "h4";
}

function nestedMarkdownBlocks(text: string, streaming: boolean, blockKey?: string): MarkdownBlock[] {
  // 流式嵌套：同一个块 key 复用增量器，逐步冻结
  if (streaming && blockKey) {
    let parser = nestedIncrementalParsers.get(blockKey);
    if (!parser) {
      parser = new IncrementalMarkdownBlockParser();
      nestedIncrementalParsers.set(blockKey, parser);
      evictNestedParsersIfNeeded();
    }
    return parser.parse(text);
  }
  const cacheKey = blockKey ? `n:${blockKey}:${text}` : `n:${text}`;
  const cached = nestedSimpleCache.get(cacheKey);
  if (cached) return cached;
  if (blockKey) nestedIncrementalParsers.delete(blockKey);
  // 非流式嵌套：一次性解析完就收尾，结果进缓存
  const oneShot = new IncrementalMarkdownBlockParser();
  oneShot.parse(text);
  const blocks = oneShot.finalize();
  if (nestedSimpleCache.size >= NESTED_SIMPLE_CACHE_MAX) {
    const first = nestedSimpleCache.keys().next().value as string | undefined;
    if (first !== undefined) nestedSimpleCache.delete(first);
  }
  nestedSimpleCache.set(cacheKey, blocks);
  return blocks;
}

// ==================== Inline Renderer ====================

const InlineRenderer = defineComponent({
  name: "InlineRenderer",
  props: {
    segments: {
      type: Array as PropType<InlineSegment[]>,
      required: true,
    },
    localImageBasePath: { type: String, default: "" },
    messageId: { type: String, default: "" },
    footnoteIndexMap: {
      type: Object as PropType<Record<string, number>>,
      default: () => ({}),
    },
    onImagePreview: {
      type: Function as PropType<(payload: MarkdownImagePreviewPayload) => void>,
      default: undefined,
    },
  },
  setup(inlineProps) {
    return () => renderSegments(
      inlineProps.segments,
      "root",
      inlineProps.localImageBasePath,
      {
        footnoteIndexMap: inlineProps.footnoteIndexMap,
        onImagePreview: inlineProps.onImagePreview,
        messageId: inlineProps.messageId,
      },
    );
  },
});

type BlockRenderContext = {
  isDark: boolean;
  streaming: boolean;
  isLast: boolean;
  localImageBasePath: string;
  messageId: string;
  footnoteIndexMap: Record<string, number>;
  onImagePreview?: (payload: MarkdownImagePreviewPayload) => void;
};

const BlockRenderer = defineComponent({
  name: "BlockRenderer",
  props: {
    blocks: {
      type: Array as PropType<MarkdownBlock[]>,
      required: true,
    },
    isDark: { type: Boolean, default: false },
    streaming: { type: Boolean, default: false },
    localImageBasePath: { type: String, default: "" },
    messageId: { type: String, default: "" },
    footnoteIndexMap: {
      type: Object as PropType<Record<string, number>>,
      default: () => ({}),
    },
    onImagePreview: {
      type: Function as PropType<(payload: MarkdownImagePreviewPayload) => void>,
      default: undefined,
    },
  },
  setup(blockProps) {
    const isLastBlock = (idx: number) => idx === blockProps.blocks.length - 1;
    // 只有尾部不稳定区里的块才算「还在增长」：冻结块的内容不会再变，
    // 给它传 streaming 会让全局的流式状态漏进它的 props——收尾那一帧所有块一起
    // 判定 props 变化、整篇重渲染一次（实测 18K 单帧 463 次块渲染、83ms）。
    // 窗口与解析层的 UNSTABLE_TAIL_BLOCKS 对齐，保证被判为冻结的块真的不再变。
    const isGrowingBlock = (idx: number) => idx >= blockProps.blocks.length - UNSTABLE_TAIL_BLOCKS;

    // 块级组件边界：每个块一个实例，父层 render 只产出组件 vnode。
    // props 里列出的都是「变了就要重画」的上下文；block 引用稳定且上下文不变时，
    // Vue 会跳过这个子树的 patch，这正是整篇 VNode 重建要省掉的那部分。
    const MarkdownBlockView = defineComponent({
      name: "MarkdownBlockView",
      props: {
        block: { type: Object as PropType<MarkdownBlock>, required: true },
        index: { type: Number, required: true },
        isLast: { type: Boolean, default: false },
        streaming: { type: Boolean, default: false },
        isDark: { type: Boolean, default: false },
        localImageBasePath: { type: String, default: "" },
        messageId: { type: String, default: "" },
        footnoteIndexMap: { type: Object as PropType<Record<string, number>>, default: () => ({}) },
        onImagePreview: {
          type: Function as PropType<(payload: MarkdownImagePreviewPayload) => void>,
          default: undefined,
        },
      },
      setup(viewProps) {
        if (import.meta.env.DEV) {
          // 块级边界有没有真的跳过 patch，用这个计数证明：流式期间应该只有尾部块在重渲染
          blockRenderCounts.__setups += 1;
          const setupKey = viewProps.block.key;
          blockRenderCounts[`__setup:${setupKey}`] = (blockRenderCounts[`__setup:${setupKey}`] || 0) + 1;
        }
        return () => {
          if (import.meta.env.DEV) {
            blockRenderCounts.__blocks += 1;
            const key = viewProps.block.key;
            blockRenderCounts[key] = (blockRenderCounts[key] || 0) + 1;
          }
          return renderBlock(viewProps.block, viewProps.index, viewProps);
        };
      },
    });

    const renderBlock = (block: MarkdownBlock, index: number, ctx: BlockRenderContext): VNodeChild => {
      // 用 ctx 顶掉外层的 props 代理：块的渲染只能依赖自己的 props。
      // 直接读外层 blockProps 会把子组件的渲染副作用挂到父 props 上，
      // 父一更新（每帧 blocks 数组都是新的）所有块就跟着重渲染，块级边界等于没拆。
      const blockProps = ctx;
      const blockKey = `${block.type}-${block.key}`;
      if (block.type === "heading") {
        return h(headingTag(block.level), { key: blockKey, class: "pai-md-heading" }, [
          h(InlineRenderer, {
            segments: cachedParseInlineSegments(block.text),
            localImageBasePath: blockProps.localImageBasePath,
            messageId: blockProps.messageId,
            footnoteIndexMap: blockProps.footnoteIndexMap,
            onImagePreview: blockProps.onImagePreview,
          }),
        ]);
      }
      if (block.type === "quote") {
        const isCurrentLast = ctx.isLast;
        const nestedStreaming = blockProps.streaming && isCurrentLast;
        const nestedBlocks = nestedMarkdownBlocks(block.text, nestedStreaming, block.key);
        return h("blockquote", { key: blockKey, class: "pai-md-quote" }, [
          h(BlockRenderer, {
            blocks: nestedBlocks,
            isDark: blockProps.isDark,
            streaming: nestedStreaming,
            localImageBasePath: blockProps.localImageBasePath,
            messageId: blockProps.messageId,
            footnoteIndexMap: blockProps.footnoteIndexMap,
            onImagePreview: blockProps.onImagePreview,
          }),
        ]);
      }
      if (block.type === "list") {
        const tag = block.ordered ? "ol" : "ul";
        return h(tag, {
          key: blockKey,
          class: block.ordered ? "pai-md-list pai-md-list-ordered" : "pai-md-list",
        }, block.items.map((item, itemIndex) => h("li", {
          key: `${block.key}-${itemIndex}`,
          value: block.ordered && item.value ? item.value : undefined,
        }, [
          h(InlineRenderer, {
            segments: cachedParseInlineSegments(item.text),
            localImageBasePath: blockProps.localImageBasePath,
            messageId: blockProps.messageId,
            footnoteIndexMap: blockProps.footnoteIndexMap,
            onImagePreview: blockProps.onImagePreview,
          }),
        ])));
      }
      if (block.type === "table") {
        return h("div", { key: blockKey, class: "pai-md-table-wrap" }, [
          h("table", { class: "pai-md-table" }, [
            h("thead", [
              h("tr", block.headers.map((cell, ci) => h("th", { key: `${block.key}-h-${ci}` }, [
                h(InlineRenderer, {
                  segments: cachedParseInlineSegments(cell),
                  localImageBasePath: blockProps.localImageBasePath,
                  messageId: blockProps.messageId,
                  footnoteIndexMap: blockProps.footnoteIndexMap,
                  onImagePreview: blockProps.onImagePreview,
                }),
              ]))),
            ]),
            h("tbody", block.rows.map((row, ri) => h("tr", { key: `${block.key}-r-${ri}` }, normalizedTableRow(row, block.headers.length).map((cell, ci) => h("td", { key: `${block.key}-r-${ri}-c-${ci}` }, [
              h(InlineRenderer, {
                segments: cachedParseInlineSegments(cell),
                localImageBasePath: blockProps.localImageBasePath,
                messageId: blockProps.messageId,
                footnoteIndexMap: blockProps.footnoteIndexMap,
                onImagePreview: blockProps.onImagePreview,
              }),
            ]))))),
          ]),
        ]);
      }
      if (block.type === "code") {
        return h(CodeBlock, {
          key: blockKey,
          lang: block.lang,
          code: block.text,
          blockKey: block.key,
          messageId: blockProps.messageId,
          isDark: blockProps.isDark,
          streaming: blockProps.streaming,
          copyText: t("common.copy"),
          copiedText: "已复制",
          copyFailedText: t("chat.copyFailed"),
          expandText: t("common.expand"),
          preparingText: t("chat.statusPreparingMessage"),
        });
      }
      if (block.type === "math") {
        return h(MathBlock, {
          key: blockKey,
          text: block.text,
          raw: block.raw,
          blockKey: block.key,
          streaming: blockProps.streaming,
        });
      }
      if (block.type === "details") {
        const isCurrentLast = ctx.isLast;
        const nestedStreaming = blockProps.streaming && isCurrentLast;
        const nestedBlocks = nestedMarkdownBlocks(block.body, nestedStreaming, `${block.key}::body`);
        return h("details", {
          key: blockKey,
          class: "pai-md-details",
          open: block.open || undefined,
        }, [
          h("summary", { class: "pai-md-details-summary" }, [
            h(InlineRenderer, {
              segments: cachedParseInlineSegments(block.summary),
              localImageBasePath: blockProps.localImageBasePath,
              messageId: blockProps.messageId,
              footnoteIndexMap: blockProps.footnoteIndexMap,
              onImagePreview: blockProps.onImagePreview,
            }),
          ]),
          block.body
            ? h("div", { class: "pai-md-details-body" }, [
              h(BlockRenderer, {
                blocks: nestedBlocks,
                isDark: blockProps.isDark,
                streaming: nestedStreaming,
                localImageBasePath: blockProps.localImageBasePath,
                messageId: blockProps.messageId,
                footnoteIndexMap: blockProps.footnoteIndexMap,
                onImagePreview: blockProps.onImagePreview,
              }),
            ])
            : null,
        ]);
      }
      if (block.type === "footnotes") {
        return h("section", { key: blockKey, class: "pai-md-footnotes" }, [
          h("ol", { class: "pai-md-footnote-list" }, block.items.map((item) => h("li", {
            id: footnoteDomId(item.id),
            key: `${block.key}-${item.id}`,
            class: ["pai-md-footnote-item", activeFootnoteId.value === item.id ? "pai-md-footnote-active" : ""],
          }, [
            h(InlineRenderer, {
              segments: cachedParseInlineSegments(item.text),
              localImageBasePath: blockProps.localImageBasePath,
              messageId: blockProps.messageId,
              footnoteIndexMap: blockProps.footnoteIndexMap,
              onImagePreview: blockProps.onImagePreview,
            }),
          ]))),
        ]);
      }
      if (block.type === "hr") {
        return h("hr", { key: blockKey, class: "pai-md-hr" });
      }
      return h("p", { key: blockKey, class: "pai-md-paragraph" }, [
        h(InlineRenderer, {
          segments: cachedParseInlineSegments(block.text),
          localImageBasePath: blockProps.localImageBasePath,
          messageId: blockProps.messageId,
          footnoteIndexMap: blockProps.footnoteIndexMap,
          onImagePreview: blockProps.onImagePreview,
        }),
      ]);
    };

    return () => {
      if (import.meta.env.DEV) blockRenderCounts.__containers += 1;
      const nodes: VNodeChild[] = [];
      for (let index = 0; index < blockProps.blocks.length; index += 1) {
        const block = blockProps.blocks[index];
        nodes.push(h(MarkdownBlockView, {
          key: `${block.type}-${block.key}`,
          block,
          index,
          isLast: isLastBlock(index),
          streaming: blockProps.streaming && isGrowingBlock(index),
          isDark: blockProps.isDark,
          localImageBasePath: blockProps.localImageBasePath,
          messageId: blockProps.messageId,
          footnoteIndexMap: blockProps.footnoteIndexMap,
          onImagePreview: blockProps.onImagePreview,
        }));
      }
      return nodes;
    };
  },
});

type RenderSegmentOptions = {
  footnoteIndexMap?: Record<string, number>;
  onImagePreview?: (payload: MarkdownImagePreviewPayload) => void;
  messageId?: string;
};

function footnoteDomId(rawId: string): string {
  const id = String(rawId || "").trim();
  const slug = id
    .replace(/[^A-Za-z0-9_-]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 40) || "note";
  return `pai-fn-${rendererInstanceId}-${slug}-${stableMarkdownRuntimeKey(id)}`;
}

function scrollToFootnote(rawId: string) {
  const id = String(rawId || "").trim();
  if (!id) return;
  const target = rendererRootRef.value?.ownerDocument.getElementById(footnoteDomId(id));
  if (!(target instanceof HTMLElement)) return;
  activeFootnoteId.value = id;
  target.scrollIntoView({ behavior: "smooth", block: "center", inline: "nearest" });
  if (activeFootnoteTimer) clearTimeout(activeFootnoteTimer);
  activeFootnoteTimer = window.setTimeout(() => {
    if (activeFootnoteId.value === id) activeFootnoteId.value = "";
    activeFootnoteTimer = 0;
  }, 1800);
}

function renderSegments(
  segments: InlineSegment[],
  keyPrefix: string,
  localImageBasePath = "",
  options: RenderSegmentOptions = {},
): VNodeChild[] {
  const nodes: VNodeChild[] = [];
  for (let index = 0; index < segments.length; index += 1) {
    const segment = segments[index];
    if (segment.type === "code") {
      // 行内代码里的路径按文件链接渲染，点击走与 markdown 链接同一条链路
      if (looksLikeInlineCodeFileHref(segment.text)) {
        nodes.push(h("a", {
          key: `${keyPrefix}-c-${index}`,
          href: "#",
          "data-href": segment.text.trim(),
          "data-inline-code-link": "true",
          class: "pai-md-inline-code-link",
          title: segment.text.trim(),
        }, [h("code", { class: "pai-md-inline-code" }, segment.text)]));
        continue;
      }
      nodes.push(h("code", { key: `${keyPrefix}-c-${index}`, class: "pai-md-inline-code" }, segment.text));
      continue;
    }
    if (segment.type === "html_br") {
      nodes.push(h("br", { key: `${keyPrefix}-br-${index}` }));
      continue;
    }
    if (segment.type === "footnote_ref") {
      const footnoteIndex = options.footnoteIndexMap?.[segment.id];
      if (!footnoteIndex) {
        nodes.push(`[^${segment.id}]`);
        continue;
      }
      nodes.push(h("sup", {
        key: `${keyPrefix}-fn-${index}`,
        class: "pai-md-footnote-ref",
      }, [
        h("button", {
          type: "button",
          class: "pai-md-footnote-link",
          "aria-label": `注脚 ${footnoteIndex}`,
          onClick: (event: MouseEvent) => {
            event.preventDefault();
            event.stopPropagation();
            scrollToFootnote(segment.id);
          },
        }, String(footnoteIndex)),
      ]));
      continue;
    }
    if (segment.type === "math") {
      nodes.push(h(InlineMath, { key: `${keyPrefix}-m-${index}`, text: segment.text, raw: segment.raw, display: segment.display }));
      continue;
    }
    if (segment.type === "html_sub") {
      nodes.push(h("sub", { key: `${keyPrefix}-sub-${index}`, class: "pai-md-sub" }, renderSegments(segment.children, `${keyPrefix}-sub-${index}`, localImageBasePath, options)));
      continue;
    }
    if (segment.type === "html_sup") {
      nodes.push(h("sup", { key: `${keyPrefix}-sup-${index}`, class: "pai-md-sup" }, renderSegments(segment.children, `${keyPrefix}-sup-${index}`, localImageBasePath, options)));
      continue;
    }
    if (segment.type === "html_kbd") {
      nodes.push(h("kbd", { key: `${keyPrefix}-kbd-${index}`, class: "pai-md-kbd" }, renderSegments(segment.children, `${keyPrefix}-kbd-${index}`, localImageBasePath, options)));
      continue;
    }
    if (segment.type === "html_mark") {
      nodes.push(h("mark", { key: `${keyPrefix}-mark-${index}`, class: "pai-md-mark" }, renderSegments(segment.children, `${keyPrefix}-mark-${index}`, localImageBasePath, options)));
      continue;
    }
    if (segment.type === "link") {
      const href = sanitizeMarkdownHref(segment.href);
      if (!href) {
        nodes.push(h("span", { key: `${keyPrefix}-a-${index}` }, segment.text));
        continue;
      }
      const isExternalUrl = /^https?:\/\//i.test(href);
      const localReference = isExternalUrl ? null : parseLocalFileReference(href);
      const lineSuffix = localReference?.line
        ? `:${localReference.line}${localReference.column ? `:${localReference.column}` : ""}`
        : "";
      const linkText = lineSuffix && !segment.text.trim().endsWith(lineSuffix)
        ? `${segment.text}${lineSuffix}`
        : segment.text;
      nodes.push(h("a", {
        key: `${keyPrefix}-a-${index}`,
        href: isExternalUrl ? href : "#",
        "data-href": isExternalUrl ? undefined : href,
        class: "pai-md-link",
        ...(isExternalUrl ? { target: "_blank", rel: "noopener noreferrer" } : {}),
      }, linkText));
      continue;
    }
    if (segment.type === "image") {
      nodes.push(h(LazyMarkdownImage, {
        key: `${keyPrefix}-img-${index}`,
        src: segment.src,
        alt: segment.alt,
        localImageBasePath,
        messageId: options.messageId || "",
        onOpenPreview: options.onImagePreview,
      }));
      continue;
    }
    if (segment.type === "imageLink") {
      const href = sanitizeMarkdownHref(segment.href);
      const imageNode = h(LazyMarkdownImage, {
        src: segment.src,
        alt: segment.alt,
        localImageBasePath,
        messageId: options.messageId || "",
        onOpenPreview: options.onImagePreview,
      });
      if (!href) {
        nodes.push(imageNode);
        continue;
      }
      const isExternalUrl = /^https?:\/\//i.test(href);
      nodes.push(h("a", {
        key: `${keyPrefix}-img-link-${index}`,
        href: isExternalUrl ? href : "#",
        "data-href": isExternalUrl ? undefined : href,
        class: "pai-md-image-link",
        ...(isExternalUrl ? { target: "_blank", rel: "noopener noreferrer" } : {}),
      }, [imageNode]));
      continue;
    }
    if (segment.type === "strong") {
      nodes.push(h("strong", { key: `${keyPrefix}-b-${index}`, class: "pai-md-strong" }, renderSegments(segment.children, `${keyPrefix}-b-${index}`, localImageBasePath, options)));
      continue;
    }
    if (segment.type === "em") {
      nodes.push(h("em", { key: `${keyPrefix}-i-${index}`, class: "pai-md-em" }, renderSegments(segment.children, `${keyPrefix}-i-${index}`, localImageBasePath, options)));
      continue;
    }
    if (segment.type === "strongEm") {
      nodes.push(h("strong", { key: `${keyPrefix}-bi-${index}`, class: "pai-md-strong" }, [
        h("em", { class: "pai-md-em" }, renderSegments(segment.children, `${keyPrefix}-bi-${index}`, localImageBasePath, options)),
      ]));
      continue;
    }
    if (segment.type === "delete") {
      nodes.push(h("del", { key: `${keyPrefix}-d-${index}`, class: "pai-md-del" }, renderSegments(segment.children, `${keyPrefix}-d-${index}`, localImageBasePath, options)));
      continue;
    }
    nodes.push(segment.text);
  }
  return nodes;
}

function sanitizeMarkdownHref(rawHref: string): string {
  const href = String(rawHref || "").replace(/[\u0000-\u001F\u007F]/g, "").trim();
  if (!href) return "";
  if (href.startsWith("#") || href.startsWith("/") || href.startsWith("./") || href.startsWith("../")) {
    return href;
  }
  if (href.startsWith("\\\\") || /^[A-Za-z]:[\\/]/.test(href)) {
    return href.replace(/\\/g, "/");
  }
  if (/^file:/i.test(href)) {
    try {
      const url = new URL(href);
      const decodedPath = decodeURIComponent(url.pathname || "");
      if (url.host && url.host !== "localhost") {
        return `\\\\${url.host}${decodedPath.replace(/\//g, "\\")}`;
      }
      return decodedPath.replace(/^\/([A-Za-z]:)/, "$1");
    } catch {
      return "";
    }
  }
  const schemeMatch = href.match(/^([A-Za-z][A-Za-z0-9+.-]*):/);
  if (!schemeMatch) return href;
  const scheme = schemeMatch[1].toLowerCase();
  if (scheme === "http" || scheme === "https" || scheme === "mailto") {
    return href;
  }
  return "";
}

// ==================== Inline Math (KaTeX) ====================

const InlineMath = defineComponent({
  name: "InlineMath",
  props: {
    text: { type: String, required: true },
    raw: { type: String, default: "" },
    display: { type: Boolean, default: false },
  },
  setup(mathProps) {
    const html = computed(() => {
      try {
        const katex = (window as any).__ecall_katex;
        if (!katex) return null;
        return katex.renderToString(mathProps.text, { throwOnError: false, displayMode: false });
      } catch {
        return null;
      }
    });

    function openContextMenu(event: MouseEvent) {
      event.preventDefault();
      event.stopPropagation();
      emit("mathContextMenu", {
        clientX: event.clientX,
        clientY: event.clientY,
        copyText: resolveMathCopyText(mathProps.text, mathProps.raw, mathProps.display),
      });
    }

    return () => {
      const mathNode = html.value
        ? h("span", { class: "pai-md-inline-math", innerHTML: html.value })
        : h("code", { class: "pai-md-inline-code" }, `$${mathProps.text}$`);
      if (html.value) {
        return h("span", { class: "pai-md-inline-math-wrap", onContextmenu: openContextMenu }, [mathNode]);
      }
      return h("span", { class: "pai-md-inline-math-wrap pai-md-inline-math-fallback", onContextmenu: openContextMenu }, [mathNode]);
    };
  },
});

// ==================== Math Block (KaTeX) ====================

const MathBlock = defineComponent({
  name: "MathBlock",
  props: {
    text: { type: String, required: true },
    raw: { type: String, default: "" },
    blockKey: { type: String, default: "" },
    streaming: { type: Boolean, default: false },
  },
  setup(mathProps) {
    const html = computed(() => {
      try {
        const katex = (window as any).__ecall_katex;
        if (!katex) return null;
        return katex.renderToString(mathProps.text, { throwOnError: false, displayMode: true });
      } catch {
        return null;
      }
    });

    function openContextMenu(event: MouseEvent) {
      event.preventDefault();
      event.stopPropagation();
      emit("mathContextMenu", {
        clientX: event.clientX,
        clientY: event.clientY,
        copyText: resolveMathCopyText(mathProps.text, mathProps.raw, true),
      });
    }

    return () => {
      const mathNode = html.value
        ? h("div", { class: "pai-md-math-block", innerHTML: html.value })
        : h("pre", { class: "pai-md-math-fallback" }, [h("code", null, mathProps.text)]);
      return h("div", { class: "pai-md-math-block-shell", onContextmenu: openContextMenu }, [mathNode]);
    };
  },
});

</script>

<style>
.pai-md-renderer {
  --pai-md-block-radius: var(--radius-box, 0.5rem);
  min-width: 0;
  max-width: 100%;
  overflow-wrap: anywhere;
  white-space: normal;
  font-size: var(--text-sm);
  line-height: 1.5;
  font-weight: var(--pai-md-body-weight-setting, var(--app-font-weight, 400));
  font-variation-settings: "wght" var(--pai-md-body-weight-setting, var(--app-font-weight, 400));
}

.pai-md-chat {
  font-size: var(--text-sm);
}

.pai-md-renderer > :first-child {
  margin-top: 0;
}

.pai-md-renderer > :last-child {
  margin-bottom: 0;
}

/* ==================== Headings ==================== */
.pai-md-heading {
  margin: 0.25rem 0;
  font-weight: var(--pai-md-heading-weight-setting, var(--app-font-strong-weight, 600));
  font-variation-settings: "wght" var(--pai-md-heading-weight-setting, var(--app-font-strong-weight, 600));
  line-height: 1.45;
}

h1.pai-md-heading { font-size: var(--text-2xl); }
h2.pai-md-heading { font-size: var(--text-xl); }
h3.pai-md-heading { font-size: var(--text-lg); }
h4.pai-md-heading { font-size: var(--text-base); }

/* ==================== Paragraph ==================== */
.pai-md-paragraph {
  margin: 0.25rem 0;
  white-space: pre-wrap;
}

/* ==================== Footnotes ==================== */
.pai-md-footnote-ref {
  margin-left: 0.08rem;
  font-size: var(--text-xs);
  font-weight: var(--pai-md-strong-weight-setting, var(--app-font-strong-weight, 600));
  font-variation-settings: "wght" var(--pai-md-strong-weight-setting, var(--app-font-strong-weight, 600));
  line-height: 0;
  vertical-align: super;
}

.pai-md-footnote-link {
  border: 0;
  padding: 0;
  background: transparent;
  color: var(--color-primary);
  font: inherit;
  text-decoration: none;
  cursor: pointer;
}

.pai-md-footnote-link:hover {
  text-decoration: underline;
  text-underline-offset: 0.12em;
}

.pai-md-footnotes {
  margin: 0.75rem 0 0.25rem;
  padding-top: 0.45rem;
  border-top: 1px solid color-mix(in srgb, currentColor 14%, transparent);
  color: color-mix(in srgb, currentColor 76%, transparent);
  font-size: var(--text-xs);
  line-height: 1.45;
}

.pai-md-footnote-list {
  margin: 0;
  padding-left: 1.15rem;
  list-style: decimal;
  list-style-position: outside;
}

.pai-md-footnote-item {
  margin: 0.18rem 0;
  padding-left: 0.12rem;
  white-space: pre-wrap;
}

.pai-md-footnote-item::marker {
  color: color-mix(in srgb, currentColor 72%, transparent);
  font-weight: var(--pai-md-strong-weight-setting, var(--app-font-strong-weight, 600));
  font-variation-settings: "wght" var(--pai-md-strong-weight-setting, var(--app-font-strong-weight, 600));
}

.pai-md-footnote-item:target,
.pai-md-footnote-active {
  border-radius: 0.25rem;
  background: color-mix(in srgb, var(--color-primary) 12%, transparent);
}

/* ==================== Blockquote ==================== */
.pai-md-quote {
  margin: 0.35rem 0;
  padding: 0.5rem 0.68rem 0.5rem 0.82rem;
  border: 1px solid color-mix(in srgb, var(--color-base-300) 72%, transparent);
  border-radius: var(--pai-md-block-radius);
  background: color-mix(in srgb, var(--color-base-300) 58%, transparent);
  color: color-mix(in srgb, currentColor 86%, transparent);
  white-space: pre-wrap;
}

/* ==================== Lists ==================== */
.pai-md-list {
  margin: 0.25rem 0;
  padding-left: 0.85rem;
}

.pai-md-list li {
  margin: 0.12rem 0;
  padding-left: 0;
}

.pai-md-list-ordered {
  list-style: decimal;
}

ul.pai-md-list {
  list-style: disc;
}

/* ==================== Table ==================== */
.pai-md-table-wrap {
  max-width: 100%;
  overflow-x: auto;
  overflow-y: hidden;
  margin: 0.35rem 0;
  border-radius: var(--pai-md-block-radius);
}

.pai-md-table {
  width: max-content;
  min-width: 100%;
  border-collapse: separate;
  border-spacing: 0;
  border: 1px solid color-mix(in srgb, var(--color-base-300) 72%, transparent);
  border-radius: inherit;
  font-size: var(--text-xs);
  line-height: 1.45;
  overflow: hidden;
  margin: 0;
}

.pai-md-table th,
.pai-md-table td {
  border: 0;
  border-bottom: 1px solid color-mix(in srgb, currentColor 20%, transparent);
  padding: 0.32rem 0.48rem;
  text-align: left;
  vertical-align: top;
  word-break: break-word;
  overflow-wrap: anywhere;
}

.pai-md-table th {
  font-weight: var(--pai-md-table-heading-weight-setting, var(--app-font-strong-weight, 600));
  font-variation-settings: "wght" var(--pai-md-table-heading-weight-setting, var(--app-font-strong-weight, 600));
  background: var(--color-base-300);
}

.pai-md-table td {
  background: color-mix(in srgb, var(--color-base-300) 34%, transparent);
}

.pai-md-table th:last-child,
.pai-md-table td:last-child {
  border-right: 0;
}

.pai-md-table tbody tr:last-child td {
  border-bottom: 0;
}

/* ==================== Code Block ==================== */
.pai-md-code-block {
  margin: 0.25rem 0;
  border-radius: var(--pai-md-block-radius);
  overflow: hidden;
  background: var(--pai-md-code-bg);
}

.pai-md-code-title {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 0.4rem 0.75rem;
  background: transparent;
}

.pai-md-code-lang {
  font-size: var(--text-xs);
  color: color-mix(in srgb, currentColor 80%, transparent);
}

.pai-md-code-actions {
  display: flex;
  align-items: center;
  gap: 0.3rem;
}

.pai-md-code-action,
.pai-md-code-copy {
  border: none;
  background: none;
  padding: 0.1rem 0.35rem;
  font-size: var(--text-xs);
  color: color-mix(in srgb, currentColor 80%, transparent);
  cursor: pointer;
  border-radius: 0.25rem;
}

.pai-md-code-action {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  padding: 0.18rem;
}

.pai-md-code-action-icon {
  width: 0.9rem;
  height: 0.9rem;
}

.pai-md-code-action:hover,
.pai-md-code-copy:hover {
  background: color-mix(in srgb, currentColor 10%, transparent);
  color: currentColor;
}

.pai-md-code-body {
  overflow-x: auto;
  padding: 0.75rem;
  font-family: var(--app-code-font-family);
  font-weight: var(--pai-md-code-weight-setting, var(--app-font-medium-weight, 500));
  font-variation-settings: "wght" var(--pai-md-code-weight-setting, var(--app-font-medium-weight, 500));
  font-size: inherit;
  line-height: inherit;
  margin: 0 !important;
  white-space: pre;
}

.pai-md-code-plain {
  margin: 0 !important;
}

.pai-md-code-plain code {
  background: transparent;
  border: 0;
  padding: 0;
  font: inherit;
  color: inherit;
}

/* shiki 输出的 pre 去掉自带的 margin/padding/圆角，由外壳统一控制 */
.pai-md-code-body pre,
.pai-md-code-body pre.shiki,
.pai-md-code-body .shiki {
  margin: 0 !important;
  padding: 0 !important;
  border-radius: 0 !important;
  border: 0 !important;
  overflow: visible !important;
  background: transparent !important;
}

.pai-md-code-body pre code {
  background: transparent !important;
  border: 0 !important;
  padding: 0 !important;
  box-shadow: none !important;
  font: inherit;
}

.pai-md-code-body .line,
.pai-md-code-body .shiki span {
  background: transparent !important;
  box-shadow: none !important;
  text-shadow: none !important;
}

/* 代码块背景跟随 DaisyUI 主题，Shiki 只负责 token 颜色 */
.pai-md-dark .pai-md-code-block {
  --pai-md-code-bg: color-mix(in srgb, var(--color-base-300) 50%, transparent);
}

.pai-md-light .pai-md-code-block {
  --pai-md-code-bg: color-mix(in srgb, var(--color-base-300) 50%, transparent);
}

/* ==================== Inline Code ==================== */
.pai-md-inline-code {
  border-radius: 0.28rem;
  /* 行内代码统一红字、无底色：底色在 code 密集处会盖过文字本身 */
  color: var(--pai-md-inline-code-color);
  background: transparent;
  padding: 0.08rem 0.28rem;
  font-family: var(--app-code-font-family);
  font-weight: var(--pai-md-code-weight-setting, var(--app-font-medium-weight, 500));
  font-variation-settings: "wght" var(--pai-md-code-weight-setting, var(--app-font-medium-weight, 500));
  font-size: inherit;
  line-height: inherit;
}

/*
 * 行内代码里的文件链接：外观仍是行内代码，只补可点的手感。
 * 不加下划线，避免密集路径变得花。
 */
.pai-md-inline-code-link {
  cursor: pointer;
  text-decoration: none;
}

.pai-md-inline-code-link:hover .pai-md-inline-code,
.pai-md-inline-code-link:focus-visible .pai-md-inline-code {
  text-decoration: underline;
  text-decoration-thickness: 0.08em;
  text-underline-offset: 0.18em;
}

/* ==================== Links ==================== */
.pai-md-link {
  color: var(--color-primary);
  text-decoration: underline;
  text-decoration-thickness: 0.08em;
  text-underline-offset: 0.18em;
}

.pai-md-image-link {
  display: inline-flex;
  max-width: 100%;
  text-decoration: none;
  vertical-align: middle;
}

/* ==================== Images ==================== */
.pai-md-image {
  display: inline-block;
  max-width: min(28rem, 80vw);
  max-height: 18rem;
  border-radius: 0.5rem;
  object-fit: contain;
  vertical-align: middle;
}

.pai-md-meme-image {
  max-width: min(150px, 40vw);
  max-height: 150px;
}

.pai-md-local-image {
  cursor: zoom-in;
}

.pai-md-image-placeholder {
  display: inline-flex;
  min-width: 4rem;
  max-width: min(16rem, 60vw);
  min-height: 2.75rem;
  align-items: center;
  justify-content: center;
  padding: 0.35rem 0.55rem;
  border: 1px dashed color-mix(in srgb, currentColor 28%, transparent);
  border-radius: 0.5rem;
  color: color-mix(in srgb, currentColor 62%, transparent);
  font-size: var(--text-xs);
  line-height: 1.25;
  vertical-align: middle;
  cursor: zoom-in;
}

.pai-md-image-error {
  cursor: default;
  color: color-mix(in srgb, currentColor 42%, transparent);
}

/* ==================== Emphasis ==================== */
.pai-md-strong {
  font-weight: var(--pai-md-strong-weight-setting, var(--app-font-strong-weight, 600));
  font-variation-settings: "wght" var(--pai-md-strong-weight-setting, var(--app-font-strong-weight, 600));
}

.pai-md-em {
  font-style: italic;
}

.pai-md-del {
  text-decoration: line-through;
  color: color-mix(in srgb, currentColor 76%, transparent);
}

/* ==================== HR ==================== */
.pai-md-hr {
  margin: 0.65rem 0;
  border: 0;
  border-top: 1px solid color-mix(in srgb, currentColor 16%, transparent);
}

/* ==================== Math ==================== */
.pai-md-inline-math-wrap {
  position: relative;
  display: inline-flex;
  max-width: 100%;
  align-items: baseline;
  gap: 0.15rem;
  vertical-align: baseline;
}

.pai-md-inline-math {
  display: inline;
}

.pai-md-inline-math-fallback {
  align-items: center;
}

.pai-md-math-block-shell {
  display: block;
  position: relative;
  width: 100%;
  max-width: 100%;
  margin: 0.35rem 0;
  vertical-align: top;
}

.pai-md-math-block {
  margin: 0;
  width: 100%;
  max-width: 100%;
  overflow-x: auto;
  overflow-y: hidden;
  padding: 0.1rem 2rem 0.1rem 0.25rem;
  text-align: center;
  scrollbar-gutter: auto;
}

.pai-md-math-block :where(.katex-display) {
  margin: 0;
  overflow: visible;
}

.pai-md-math-fallback {
  margin: 0;
  padding: 0.5rem 2.2rem 0.5rem 0.65rem;
  background: color-mix(in srgb, currentColor 8%, transparent);
  border-radius: 0.4rem;
  font-size: var(--text-xs);
  overflow-x: auto;
}

/* ==================== Mermaid ==================== */
.pai-md-mermaid-shell {
  position: relative;
  margin: 0.35rem 0;
}

.pai-md-mermaid-copy {
  position: absolute;
  top: 0.35rem;
  right: 0.35rem;
  z-index: 1;
  opacity: 0.58;
}

.pai-md-mermaid-shell:hover .pai-md-mermaid-copy,
.pai-md-mermaid-copy:focus-visible {
  opacity: 1;
}

.pai-md-mermaid-block {
  margin: 0;
  overflow-x: auto;
  padding-right: 2.2rem;
  text-align: center;
  transition: opacity 120ms ease;
}

.pai-md-mermaid-block-buffering {
  opacity: 0.82;
}

.pai-md-mermaid-block svg {
  max-width: 100%;
  height: auto;
}

.pai-md-mermaid-loading {
  margin: 0.35rem 0;
  min-height: 3.5rem;
  padding: 1.1rem 2.2rem 1.1rem 0.65rem;
  display: flex;
  align-items: center;
  justify-content: center;
  text-align: center;
  color: color-mix(in srgb, currentColor 55%, transparent);
  font-size: var(--text-xs);
}

.pai-md-mermaid-error {
  margin: 0.35rem 0;
}

.pai-md-mermaid-error pre {
  padding: 0.5rem 2.2rem 0.5rem 0.65rem;
  background: color-mix(in srgb, currentColor 8%, transparent);
  border-radius: 0.4rem;
  font-size: var(--text-xs);
  overflow-x: auto;
}

.pai-md-mermaid-error-msg {
  margin-top: 0.25rem;
  font-size: var(--text-xs);
  color: var(--color-error, #ef4444);
}

/* ==================== Document Variant ==================== */
/* document 变体（文档阅读）与对话的「宽松」档共用同一套排版：间距、行高都来自
   markdown-content.css 里那组 :is(宽松档 .pai-md-chat, .pai-md-document) 规则。
   这里只定字号来源与行高，别的都不再重复一遍 —— 两套各写一份必然越走越偏，
   历史上它就是因为自挂 line-height: 1.7 而看起来「永远是宽松但又不完全是」。 */
.pai-md-document {
  font-size: var(--text-sm);
  line-height: 1.75;
}

</style>
