<template>
  <div :class="['ecall-chat-bubble-shell', `ecall-chat-bubble-tone-${tone}`, { 'ecall-chat-bubble-separated': separated, 'ecall-chat-bubble-wide': wide, 'ecall-chat-bubble-no-avatar': !avatarUrl && !avatarPlaceholder, 'ecall-chat-bubble-plain-body': plainBody }]">
    <template v-if="tone === 'user'">
      <div class="ecall-chat-bubble-body">
        <div class="ecall-chat-bubble-surface" :style="surfaceStyle">
          <slot />
        </div>

        <div
          v-if="$slots.cards"
          class="ecall-chat-bubble-cards"
          :class="{ 'ecall-chat-bubble-cards-with-content': !contentEmpty }"
        >
          <slot name="cards" />
        </div>

        <div v-if="$slots.footer" class="ecall-chat-bubble-footer">
          <slot name="footer" />
        </div>
      </div>
    </template>

    <template v-else>
      <div class="ecall-chat-bubble-head">
        <div v-if="avatarUrl || avatarPlaceholder" class="ecall-chat-bubble-avatar" :title="name">
          <img v-if="avatarUrl" :src="avatarUrl" :alt="name" />
          <span v-else class="ecall-chat-bubble-avatar-skeleton animate-pulse" aria-hidden="true" />
        </div>

        <div class="ecall-chat-bubble-main">
          <div class="ecall-chat-bubble-header">
            <span class="ecall-chat-bubble-name">{{ name }}</span>
            <span
              v-if="streaming"
              class="ecall-chat-bubble-meta ecall-chat-bubble-streaming-meta"
            >
              <AppLoading size="0.62rem" />
              <span class="ecall-chat-bubble-status-text">{{ streamingText || "正在生成" }}</span>
            </span>
            <span v-else-if="meta" class="ecall-chat-bubble-meta">
              <span class="ecall-chat-bubble-status-text">{{ meta }}</span>
            </span>
          </div>

          <div v-show="showActivity && !!$slots.activity" class="ecall-chat-bubble-activity">
            <slot name="activity" />
          </div>
        </div>
      </div>

      <div v-show="showActivity && !!$slots['activity-panel']" class="ecall-chat-bubble-activity-panel">
        <slot name="activity-panel" />
      </div>

      <div class="ecall-chat-bubble-body">
        <div class="ecall-chat-bubble-surface" :style="surfaceStyle">
          <slot />
        </div>

        <div
          v-if="$slots.cards"
          class="ecall-chat-bubble-cards"
          :class="{ 'ecall-chat-bubble-cards-with-content': !contentEmpty }"
        >
          <slot name="cards" />
        </div>

        <div v-if="$slots.footer" class="ecall-chat-bubble-footer">
          <slot name="footer" />
        </div>
      </div>
    </template>
  </div>
</template>

<script setup lang="ts">
import { computed, type StyleValue } from "vue";
import AppLoading from "../../shared/components/AppLoading.vue";

const props = withDefaults(defineProps<{
  tone?: "assistant" | "user" | "system";
  name: string;
  meta?: string;
  avatarUrl?: string;
  /** 没有头像图时也在头像列占一个骨架位（群友消息用） */
  avatarPlaceholder?: boolean;
  streaming?: boolean;
  streamingText?: string;
  separated?: boolean;
  wide?: boolean;
  bubbleBackground?: boolean;
  contentEmpty?: boolean;
  showActivity?: boolean;
  /** 无气泡模式：正文左缘固定贴头像左缘，用户气泡改用更浅的一档底色 */
  plainBody?: boolean;
}>(), {
  tone: "assistant",
  meta: "",
  avatarUrl: "",
  avatarPlaceholder: false,
  streaming: false,
  streamingText: "",
  separated: false,
  wide: false,
  bubbleBackground: false,
  contentEmpty: false,
  showActivity: true,
  plainBody: false,
});

const surfaceStyle = computed<StyleValue | undefined>(() => {
  if (props.contentEmpty) {
    return {
      backgroundColor: "transparent",
      padding: 0,
    };
  }
  if (props.tone === "user") {
    return {
      borderRadius: "var(--radius-box, 1rem)",
      // 无气泡模式下聊天区底色是 base-100，气泡用 base-200 才分得出来；
      // 有气泡模式底色是 base-200，气泡用 base-300 的 80% 半透明叠上去。
      backgroundColor: props.plainBody
        ? "var(--color-base-200)"
        : "color-mix(in srgb, var(--color-base-300) 80%, transparent)",
      padding: "0.68rem 1rem",
    };
  }
  if (!props.bubbleBackground) return undefined;
  return {
    borderRadius: "var(--radius-box, 1rem)",
    backgroundColor: "var(--color-base-100)",
    padding: "0.68rem 1rem",
  };
});
</script>

<style scoped>
/* ========== 表格骨架：助手/系统 = 头像列 + 内容列；user = 右对齐、无头像 ========== */
.ecall-chat-bubble-shell {
  --ecall-bubble-avatar-size: 2rem;
  --ecall-bubble-gap: 0.55rem;
  --ecall-bubble-max-width: 100%;
  position: relative;
  width: 100%;
}

.ecall-chat-bubble-tone-user {
  --ecall-bubble-max-width: 42rem;
  display: flex;
  justify-content: flex-end;
}

.ecall-chat-bubble-wide {
  --ecall-bubble-max-width: 100%;
}

/* 连续消息分隔线：沿气泡区域顶边 */
.ecall-chat-bubble-separated::before {
  position: absolute;
  top: -0.5rem;
  left: 0;
  width: min(var(--ecall-bubble-max-width), 100%);
  height: 1px;
  background: color-mix(in srgb, var(--color-base-content) 14%, transparent);
  content: "";
  pointer-events: none;
  transform: scaleY(0.5);
  transform-origin: center;
}

.ecall-chat-bubble-tone-user.ecall-chat-bubble-separated::before {
  left: auto;
  right: 0;
}

/* ---------- 表格：头像列 + 内容列，正文与 footer 跨全宽，天然对齐头像左缘 ---------- */
.ecall-chat-bubble-shell:not(.ecall-chat-bubble-tone-user) {
  display: grid;
  grid-template-columns: var(--ecall-bubble-avatar-size) minmax(0, 1fr);
  grid-template-areas:
    "avatar main"
    "activity-panel activity-panel"
    "body body";
  column-gap: var(--ecall-bubble-gap);
  align-items: start;
}

.ecall-chat-bubble-shell:not(.ecall-chat-bubble-tone-user) .ecall-chat-bubble-head {
  display: contents;
}

.ecall-chat-bubble-shell:not(.ecall-chat-bubble-tone-user) .ecall-chat-bubble-avatar {
  grid-area: avatar;
  margin: 0.25rem 0;
}

.ecall-chat-bubble-shell:not(.ecall-chat-bubble-tone-user) .ecall-chat-bubble-main {
  grid-area: main;
  padding: 0.25rem 0;
}

.ecall-chat-bubble-shell:not(.ecall-chat-bubble-tone-user) .ecall-chat-bubble-activity-panel {
  grid-area: activity-panel;
}

.ecall-chat-bubble-shell:not(.ecall-chat-bubble-tone-user) .ecall-chat-bubble-body {
  box-sizing: border-box;
  grid-area: body;
  width: min(var(--ecall-bubble-max-width), 100%);
  max-width: 100%;
}

/* 无头像：不占头像列 */
.ecall-chat-bubble-shell.ecall-chat-bubble-no-avatar:not(.ecall-chat-bubble-tone-user),
.ecall-chat-bubble-shell-no-avatar:not(.ecall-chat-bubble-tone-user) {
  grid-template-columns: minmax(0, 1fr);
  grid-template-areas:
    "main"
    "activity-panel"
    "body";
}

/* 留白随容器宽度线性增长，不再用断点切换：
   720px 时两边各 0，800px 时长满到「头像列宽 + 间距」，中间按比例插值。
   上限取头像列宽 + 间距而不是写死像素，正文左缘才能和名字对齐成一条线。
   用 cqw 读容器宽度（.ecall-elastic-item-shell 上开了 container-type: inline-size）。 */
.ecall-chat-bubble-shell:not(.ecall-chat-bubble-tone-user) .ecall-chat-bubble-body,
.ecall-chat-bubble-shell:not(.ecall-chat-bubble-tone-user) .ecall-chat-bubble-activity-panel {
  padding-left: clamp(0px, calc((100cqw - 720px) * 0.5), calc(var(--ecall-bubble-avatar-size) + var(--ecall-bubble-gap)));
  padding-right: clamp(0px, calc((100cqw - 720px) * 0.5), calc(var(--ecall-bubble-avatar-size) + var(--ecall-bubble-gap)));
}

/* 无气泡模式：正文与思考/工具区左缘固定贴头像左缘，不再按容器宽度让出头像列。
   上面那条 clamp 是为气泡模式准备的——气泡右缘贴着头像列时正文才需要对齐名字。 */
.ecall-chat-bubble-shell.ecall-chat-bubble-plain-body:not(.ecall-chat-bubble-tone-user) .ecall-chat-bubble-body,
.ecall-chat-bubble-shell.ecall-chat-bubble-plain-body:not(.ecall-chat-bubble-tone-user) .ecall-chat-bubble-activity-panel {
  padding-left: 0;
}

/* ---------- user：右对齐，无头像 ---------- */
.ecall-chat-bubble-tone-user .ecall-chat-bubble-body {
  width: auto;
  max-width: min(var(--ecall-bubble-max-width), 100%);
  align-items: flex-end;
}

.ecall-chat-bubble-tone-user .ecall-chat-bubble-footer {
  flex-direction: row-reverse;
}

/* ---------- 共通 ---------- */
.ecall-chat-bubble-body {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 0.25rem;
}

.ecall-chat-bubble-avatar {
  display: inline-flex;
  flex: 0 0 var(--ecall-bubble-avatar-size);
  width: var(--ecall-bubble-avatar-size);
  height: var(--ecall-bubble-avatar-size);
  margin-top: 0.18rem;
  align-items: center;
  justify-content: center;
  overflow: hidden;
  border-radius: 999px;
  /* 不垫底色：内置头像是位图，铺满整个圆，底色从来露不出来；外部智能体是品牌
     图标，本身带透明区，一垫底就成了一黑圈边。骨架另有自己的背景，不靠这一层。 */
  background: transparent;
  color: var(--color-neutral-content);
  font-size: var(--app-text-sm-size);
  font-weight: 650;
  line-height: 1;
}

.ecall-chat-bubble-avatar img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

/* 无头像图的头像列占位：只给形状，不冒充真实头像 */
.ecall-chat-bubble-avatar-skeleton {
  width: 100%;
  height: 100%;
  border-radius: 999px;
  background: color-mix(in srgb, var(--color-base-content) 12%, transparent);
}

.ecall-chat-bubble-main {
  display: flex;
  min-width: 0;
  flex-direction: column;
  align-items: flex-start;
  gap: 0.2rem;
}

.ecall-chat-bubble-header,
.ecall-chat-bubble-footer {
  display: inline-flex;
  min-width: 0;
  max-width: 100%;
  align-items: baseline;
  gap: 0.45rem;
}

.ecall-chat-bubble-name {
  min-width: 0;
  overflow: hidden;
  color: color-mix(in srgb, var(--color-base-content) 80%, transparent);
  font-size: var(--app-text-xs-size);
  font-weight: 400;
  line-height: 1.2;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ecall-chat-bubble-meta {
  /* 状态条与名字抢同一行：名字可截断，状态条也必须可截断，
     否则窄屏（手机）上文字挤不下就会折成两行，把消息头顶高。
     宽度不在这里定死，交给上级容器收缩，这里只保证不换行、溢出截断 */
  min-width: 0;
  overflow: hidden;
  color: color-mix(in srgb, var(--color-base-content) 55%, transparent);
  font-size: var(--app-text-xs-size);
  line-height: 1.2;
}

/* 状态文字本体：外层胶囊是 flex 容器，裸文本会变成匿名 flex item，
   text-overflow 在 flex 容器上不生效，所以文字单独包一层来截断 */
.ecall-chat-bubble-status-text {
  display: block;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ecall-chat-bubble-footer {
  align-items: center;
  color: color-mix(in srgb, var(--color-base-content) 42%, transparent);
  font-size: var(--app-text-xs-size);
  line-height: 1.2;
}

.ecall-chat-bubble-streaming-meta {
  display: inline-flex;
  align-items: center;
  /* 头部是基线对齐的，这层里装了非文字的加载指示器，基线会取到它底边，把整段状态文字顶高；
     让它自己按行居中，文字才会和左边的名字站在同一条线上 */
  align-self: center;
  /* 行高必须钉成 1。这层带上下 padding，如果继承正文的 1.2 行高，盒高会到 17.6px，
     比名字的 15.6px 更高，反而成了头部这一行里最高的一项——align-self:center 再没有余量可居中，
     结果顶边对齐名字、底边多出 2px，看起来就是「胶囊往下坠」。钉成 1 之后盒高 15.2px，
     低于名字，名字重新成为行高基准，胶囊上下各留 0.2px，才是真的居中 */
  line-height: 1;
  gap: 0.2rem;
  /* 状态用中性胶囊：彩色只留给工具图标，这里一旦上主色就会比说话人名字还亮，主次颠倒。
     文字取前景色 72%，和头像行同层，深浅主题都靠明暗自适应 */
  padding: 0.1rem 0.45rem;
  border-radius: 999px;
  background: color-mix(in oklab, var(--color-base-content) 8%, transparent);
  color: color-mix(in oklab, var(--color-base-content) 72%, transparent);
  font-size: var(--app-text-caption-size);
}

/* 气泡头的状态点比正文小一号，尺寸由 AppLoading 的 size 传（约 0.62rem），不再用类压 */

.ecall-chat-bubble-surface {
  width: fit-content;
  max-width: 100%;
  color: var(--color-base-content);
  font-size: var(--app-chat-message-text-size, var(--app-text-sm-size));
  line-height: 1.5;
}

.ecall-chat-bubble-wide .ecall-chat-bubble-surface {
  width: 100%;
}

.ecall-chat-bubble-activity {
  width: 100%;
}

.ecall-chat-bubble-cards {
  display: flex;
  width: 100%;
  min-width: 0;
  flex-direction: column;
  gap: 0.75rem;
}

.ecall-chat-bubble-cards-with-content {
  margin-top: 0.5rem;
}

/* 展开区与气泡左缘对齐，无额外偏移 */

.ecall-chat-bubble-footer {
  min-height: 1.25rem;
  opacity: 0;
  pointer-events: none;
  transition: opacity 120ms ease;
}

.ecall-chat-bubble-shell:hover .ecall-chat-bubble-footer,
.ecall-chat-bubble-footer:has(:focus-visible) {
  opacity: 1;
  pointer-events: auto;
}
</style>
