<template>
  <div
    ref="rootRef"
    class="fixed inset-x-0 bottom-0 z-[9100]"
    :class="hideWindowHeader ? 'top-0' : 'top-10'"
    role="dialog"
    aria-modal="true"
    :aria-label="t('onboarding.guide.title')"
    data-onboarding-guide
  >
    <div class="pointer-events-none absolute inset-0 overflow-hidden" aria-hidden="true">
      <svg v-if="!compact" class="h-full w-full">
        <defs>
          <mask :id="maskId">
            <rect x="0" y="0" width="100%" height="100%" fill="white" />
            <rect
              v-for="rect in highlightRects"
              :key="`mask-${rect.key}`"
              :x="rect.maskX"
              :y="rect.maskY"
              :width="rect.maskWidth"
              :height="rect.maskHeight"
              rx="12"
              fill="black"
            />
          </mask>
        </defs>
        <rect
          x="0"
          y="0"
          width="100%"
          height="100%"
          fill="currentColor"
          class="text-neutral/60"
          :mask="`url(#${maskId})`"
        />
      </svg>
      <div v-else class="absolute inset-0 bg-neutral/60"></div>
    </div>

    <div
      v-for="rect in highlightRects"
      :key="`ring-${rect.key}`"
      class="pointer-events-none absolute z-10 rounded-field ring-2 ring-primary ring-offset-2 ring-offset-base-100"
      :style="rect.style"
      aria-hidden="true"
    ></div>

    <div class="absolute inset-x-0 top-0 z-30 flex items-center justify-center gap-2 px-4 py-2">
      <span class="min-w-0 truncate rounded-full bg-base-100/90 px-3 py-1 text-xs font-medium text-base-content shadow-sm">
        {{ t("onboarding.guide.title") }}
      </span>
      <button
        type="button"
        class="btn btn-primary btn-md shrink-0"
        @click="emit('close')"
      >
        <AppIcon name="check" class="size-4" />
        {{ t("onboarding.guide.close") }}
      </button>
    </div>

    <template v-if="!compact">
      <svg class="pointer-events-none absolute inset-0 z-20 h-full w-full overflow-visible" aria-hidden="true">
        <line
          v-for="target in lineTargets"
          :key="`line-${target.key}`"
          :x1="target.line!.x1"
          :y1="target.line!.y1"
          :x2="target.line!.x2"
          :y2="target.line!.y2"
          stroke="currentColor"
          stroke-width="1.5"
          stroke-linecap="round"
          class="text-primary"
        />
      </svg>

      <div
        v-for="target in cardTargets"
        :key="target.key"
        :ref="(el) => setCardRef(target.key, el as HTMLElement | null)"
        class="absolute z-20 grid gap-1 rounded-box bg-base-100/95 p-3 shadow-xl"
        :style="{
          left: `${target.cardLeft}px`,
          top: `${target.cardTop}px`,
          width: `${target.cardWidth}px`,
        }"
      >
        <div class="flex min-w-0 items-center gap-2">
          <span class="flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-primary text-xs font-semibold text-primary-content">
            {{ target.index }}
          </span>
          <span class="min-w-0 truncate text-sm font-semibold text-base-content">{{ target.title }}</span>
        </div>
        <p class="text-xs leading-relaxed text-base-content/70">{{ target.body }}</p>
      </div>
    </template>

    <div
      v-else
      class="absolute inset-x-3 bottom-3 z-20 rounded-box bg-base-100/95 p-3 shadow-2xl"
    >
      <OverlayScrollArea class="max-h-72" scroller-class="pr-1">
        <ol class="grid gap-2">
          <li v-for="target in listTargets" :key="target.key" class="flex items-start gap-2">
            <span class="flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-primary text-xs font-semibold text-primary-content">
              {{ target.index }}
            </span>
            <div class="grid min-w-0 gap-0.5">
              <span class="text-sm font-medium text-base-content">{{ target.title }}</span>
              <span class="text-xs leading-relaxed text-base-content/65">{{ target.body }}</span>
            </div>
          </li>
        </ol>
      </OverlayScrollArea>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../shared/components/AppIcon.vue";
import OverlayScrollArea from "../shared/components/OverlayScrollArea.vue";

defineProps<{
  hideWindowHeader: boolean;
}>();

const emit = defineEmits<{
  (e: "close"): void;
}>();

const { t } = useI18n();

interface AnchorBox {
  left: number;
  top: number;
  right: number;
  bottom: number;
  width: number;
  height: number;
}

interface GuideDefinition {
  key: string;
  anchor: string;
  fallbackAnchor?: string;
  titleKey: string;
  bodyKey: string;
  fallbackBodyKey?: string;
}

interface GuideTarget {
  key: string;
  index: number;
  title: string;
  body: string;
  anchor: AnchorBox | null;
  hole: { left: number; top: number; width: number; height: number } | null;
  side: "left" | "right";
  cardLeft: number;
  cardTop: number;
  cardWidth: number;
  cardHeight: number;
  line: { x1: number; y1: number; x2: number; y2: number } | null;
}

const HEADER_SPACE = 56;
const SIDE_PADDING = 12;
const CARD_GAP = 10;
const maskId = "onboarding-guide-mask";

const rootRef = ref<HTMLElement | null>(null);
const compact = ref(false);
const targets = ref<GuideTarget[]>([]);
const cardRefs = new Map<string, HTMLElement>();
let layoutVersion = 0;
let resizeHandler: (() => void) | null = null;

const guideDefinitions = computed<GuideDefinition[]>(() => [
  {
    key: "sidebar",
    anchor: "sidebar-toggle",
    titleKey: "onboarding.guide.sidebar.title",
    bodyKey: "onboarding.guide.sidebar.body",
  },
  {
    key: "rightPanel",
    anchor: "right-panel-toggle",
    titleKey: "onboarding.guide.rightPanel.title",
    bodyKey: "onboarding.guide.rightPanel.body",
  },
  {
    key: "composer",
    anchor: "composer",
    titleKey: "onboarding.guide.composer.title",
    bodyKey: "onboarding.guide.composer.body",
  },
  {
    key: "team",
    anchor: "team-entry",
    fallbackAnchor: "right-panel-toggle",
    titleKey: "onboarding.guide.team.title",
    bodyKey: "onboarding.guide.team.body",
    fallbackBodyKey: "onboarding.guide.teamFallback.body",
  },
  {
    key: "settings",
    anchor: "settings-entry",
    fallbackAnchor: "sidebar-toggle",
    titleKey: "onboarding.guide.settings.title",
    bodyKey: "onboarding.guide.settings.body",
    fallbackBodyKey: "onboarding.guide.settingsFallback.body",
  },
]);

const highlightRects = computed(() => {
  const seen = new Set<string>();
  const rects: Array<{
    key: string;
    style: Record<string, string>;
    maskX: number;
    maskY: number;
    maskWidth: number;
    maskHeight: number;
  }> = [];
  for (const target of targets.value) {
    if (!target.hole) continue;
    const key = `${Math.round(target.hole.left)}:${Math.round(target.hole.top)}:${Math.round(target.hole.width)}:${Math.round(target.hole.height)}`;
    if (seen.has(key)) continue;
    seen.add(key);
    rects.push({
      key,
      style: {
        left: `${target.hole.left}px`,
        top: `${target.hole.top}px`,
        width: `${target.hole.width}px`,
        height: `${target.hole.height}px`,
      },
      maskX: target.hole.left,
      maskY: target.hole.top,
      maskWidth: target.hole.width,
      maskHeight: target.hole.height,
    });
  }
  return rects;
});

const lineTargets = computed(() => targets.value.filter((target) => !!target.line));
const cardTargets = computed(() => targets.value.filter((target) => !!target.anchor));
const listTargets = computed(() => targets.value);

function clamp(value: number, min: number, max: number): number {
  if (max < min) return min;
  return Math.min(max, Math.max(min, value));
}

function anchorRectOf(anchor: string): AnchorBox | null {
  if (typeof document === "undefined") return null;
  const elements = Array.from(document.querySelectorAll<HTMLElement>(`[data-onboarding-anchor="${anchor}"]`));
  for (const element of elements) {
    const rect = element.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) continue;
    if (rect.bottom <= 0 || rect.top >= window.innerHeight || rect.right <= 0 || rect.left >= window.innerWidth) continue;
    return {
      left: rect.left,
      top: rect.top,
      right: rect.right,
      bottom: rect.bottom,
      width: rect.width,
      height: rect.height,
    };
  }
  return null;
}

function buildTargets(rootRect: DOMRect, isCompact: boolean): GuideTarget[] {
  const result: GuideTarget[] = [];
  let index = 1;
  for (const definition of guideDefinitions.value) {
    const primary = anchorRectOf(definition.anchor);
    const fallback = primary ? null : (definition.fallbackAnchor ? anchorRectOf(definition.fallbackAnchor) : null);
    const anchor = primary || fallback;
    if (!anchor && !isCompact) continue;
    const bodyKey = !primary && fallback && definition.fallbackBodyKey
      ? definition.fallbackBodyKey
      : definition.bodyKey;
    const hole = anchor
      ? {
          left: anchor.left - rootRect.left - 6,
          top: anchor.top - rootRect.top - 6,
          width: anchor.width + 12,
          height: anchor.height + 12,
        }
      : null;
    result.push({
      key: definition.key,
      index: index++,
      title: t(definition.titleKey),
      body: t(bodyKey),
      anchor,
      hole,
      side: "right",
      cardLeft: SIDE_PADDING,
      cardTop: HEADER_SPACE,
      cardWidth: 220,
      cardHeight: 88,
      line: null,
    });
  }
  return result;
}

function setCardRef(key: string, element: HTMLElement | null) {
  if (element) cardRefs.set(key, element);
  else cardRefs.delete(key);
}

function nearestCardEdge(
  cardLeft: number,
  cardTop: number,
  cardWidth: number,
  cardHeight: number,
  targetX: number,
  targetY: number,
) {
  const cx = cardLeft + cardWidth / 2;
  const cy = cardTop + cardHeight / 2;
  const dx = targetX - cx;
  const dy = targetY - cy;
  if (dx === 0 && dy === 0) return { x: cx, y: cy };
  const scale = Math.min(
    dx !== 0 ? (cardWidth / 2) / Math.abs(dx) : Number.POSITIVE_INFINITY,
    dy !== 0 ? (cardHeight / 2) / Math.abs(dy) : Number.POSITIVE_INFINITY,
  );
  return { x: cx + dx * scale, y: cy + dy * scale };
}

async function layout() {
  const root = rootRef.value;
  if (!root) return;
  const version = ++layoutVersion;
  const rootRect = root.getBoundingClientRect();
  const isCompact = rootRect.width < 520 || rootRect.height < 420;
  compact.value = isCompact;

  const initial = buildTargets(rootRect, isCompact);
  targets.value = initial;
  if (isCompact) return;

  await nextTick();
  if (version !== layoutVersion || !rootRef.value) return;

  const rootWidth = rootRect.width;
  const rootHeight = rootRect.height;
  const cardWidth = Math.min(260, Math.max(196, rootWidth * 0.36));

  const positioned = targets.value.map((target) => {
    const anchor = target.anchor;
    if (!anchor) return target;
    const cardHeight = Math.max(72, cardRefs.get(target.key)?.getBoundingClientRect().height || 88);
    const anchorCenterX = anchor.left + anchor.width / 2 - rootRect.left;
    const anchorCenterY = anchor.top + anchor.height / 2 - rootRect.top;

    let side: "left" | "right" = anchorCenterX < rootWidth * 0.55 ? "right" : "left";
    let left = side === "right"
      ? anchor.right - rootRect.left + 24
      : anchor.left - rootRect.left - cardWidth - 24;
    if (side === "right" && left + cardWidth > rootWidth - SIDE_PADDING) {
      side = "left";
      left = anchor.left - rootRect.left - cardWidth - 24;
    }
    if (side === "left" && left < SIDE_PADDING) {
      side = "right";
      left = anchor.right - rootRect.left + 24;
    }
    left = clamp(left, SIDE_PADDING, Math.max(SIDE_PADDING, rootWidth - cardWidth - SIDE_PADDING));
    const top = clamp(
      anchorCenterY - cardHeight / 2,
      HEADER_SPACE,
      Math.max(HEADER_SPACE, rootHeight - cardHeight - SIDE_PADDING),
    );
    return {
      ...target,
      side,
      cardLeft: left,
      cardTop: top,
      cardWidth,
      cardHeight,
    };
  });

  for (const side of ["left", "right"] as const) {
    const group = positioned
      .filter((target) => target.side === side && !!target.anchor)
      .sort((a, b) => a.cardTop - b.cardTop);
    let cursor = HEADER_SPACE;
    for (const target of group) {
      if (target.cardTop < cursor) target.cardTop = cursor;
      cursor = target.cardTop + target.cardHeight + CARD_GAP;
    }
    const maxBottom = rootHeight - SIDE_PADDING;
    const last = group[group.length - 1];
    if (last && last.cardTop + last.cardHeight > maxBottom) {
      let bottom = maxBottom;
      for (let i = group.length - 1; i >= 0; i -= 1) {
        const target = group[i];
        target.cardTop = Math.max(HEADER_SPACE, Math.min(target.cardTop, bottom - target.cardHeight));
        bottom = target.cardTop - CARD_GAP;
      }
    }
  }

  targets.value = positioned.map((target) => {
    const anchor = target.anchor;
    if (!anchor) return target;
    const anchorX = anchor.left + anchor.width / 2 - rootRect.left;
    const anchorY = anchor.top + anchor.height / 2 - rootRect.top;
    const edge = nearestCardEdge(
      target.cardLeft,
      target.cardTop,
      target.cardWidth,
      target.cardHeight,
      anchorX,
      anchorY,
    );
    return {
      ...target,
      line: { x1: anchorX, y1: anchorY, x2: edge.x, y2: edge.y },
    };
  });
}

function scheduleLayout() {
  void nextTick(() => {
    void layout();
  });
}

onMounted(() => {
  scheduleLayout();
  resizeHandler = () => {
    void layout();
  };
  window.addEventListener("resize", resizeHandler);
});

onBeforeUnmount(() => {
  layoutVersion += 1;
  if (resizeHandler) {
    window.removeEventListener("resize", resizeHandler);
    resizeHandler = null;
  }
  cardRefs.clear();
});
</script>
