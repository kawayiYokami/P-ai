<script setup lang="ts">
import { useI18n } from "vue-i18n";
import ChatMessageItem from "./ChatMessageItem.vue";
import { useChatMessageAppearance } from "../../shell/composables/use-chat-message-appearance";
import type { ShareDocumentModel } from "./share-document-types";

const props = defineProps<ShareDocumentModel>();
const { t } = useI18n();

/** 静态文件里这些操作都无处可去，给空实现即可 */
const NO_OP = () => {};
const EMPTY_NAME_MAP: Record<string, string> = {};
const { assistantBubbleBackgroundEnabled } = useChatMessageAppearance();
</script>

/*
  页脚左栏必须 flex-1：只写 min-w-0 时它是收缩到内容宽的 flex item，盒子宽度正好等于
  URL 文本宽（760 视口下 239.45px，一分余量都没有）。PNG 走 SVG 栅格化时字形步进有
  亚像素差，最后一个字符就会被 break-all 挤到第二行。撑开到剩余宽度（约 534px）后，
  760 下永远不会断。这条注释不能写进模板里——模板注释会原样序列化进产物。
*/
<template>
  <main
    class="pai-share-static bg-base-300 text-base-content text-sm"
    :style="{ width: `${props.width || 760}px` }"
    data-share-document="1"
  >
    <header
      class="pai-share-brand mb-3 flex items-center gap-3 border border-base-300 bg-base-100 px-4 py-3 text-base-content shadow-sm"
    >
      <div class="flex min-w-0 flex-1 items-center gap-3">
        <img
          :src="props.brandIconUrl"
          alt="P-ai"
          class="pai-share-brand-mark h-10 w-10 bg-white/15 object-contain"
        />
        <div class="min-w-0 flex-1">
          <div class="text-lg font-extrabold tracking-wide">P-ai</div>
          <div class="mt-0.5 text-xs leading-snug text-base-content/55">
            {{ t("chat.share.tagline") }}
          </div>
        </div>
      </div>
    </header>

    <!-- 这一层从 ChatView 原样搬过来：pai-chat-surface 提供聊天底色，
         pai-elastic-item-shell 的 container-type 是气泡缩进里 100cqw 的参照，
         少一层，缩进就跟着浏览器窗口宽度跑。 -->
    <section
      class="pai-chat-surface overflow-hidden border border-base-300"
      :data-bubble-background="assistantBubbleBackgroundEnabled ? 'on' : 'off'"
    >
      <div class="relative flex min-h-0 min-w-0 flex-col">
        <div class="pai-chat-scroll-container relative flex min-w-0 flex-col overflow-x-hidden px-0">
          <div class="flex min-w-0 shrink-0 flex-col py-3">
            <div
              v-for="block in props.blocks"
              :key="block.id"
              class="pai-turn-container flex min-w-0 w-full shrink-0 flex-col"
            >
              <div class="w-full pai-chat-virtual-item">
                <div class="pai-elastic-item-shell">
                  <ChatMessageItem
                    active-conversation-id=""
                    :block="block"
                    :selection-key="block.id"
                    :selection-mode-enabled="false"
                    :selected="false"
                    :chatting="false"
                    :busy="false"
                    :frozen="false"
                    :user-alias="props.userAlias"
                    :user-avatar-url="props.userAvatarUrl"
                    :persona-name-map="props.personaNameMap || EMPTY_NAME_MAP"
                    :persona-avatar-url-map="props.personaAvatarUrlMap || EMPTY_NAME_MAP"
                    :markdown-is-dark="props.isDark"
                    playing-audio-id=""
                    :active-turn-user="false"
                    :compact-with-previous="false"
                    :can-regenerate="false"
                    :can-confirm-plan="false"
                    :disable-recall-and-branch-actions="true"
                    :force-activity-expanded="true"
                    @enter-selection-mode="NO_OP"
                    @toggle-message-selected="NO_OP"
                    @recall-turn="NO_OP"
                    @create-conversation-branch-from-turn="NO_OP"
                    @regenerate-turn="NO_OP"
                    @confirm-plan="NO_OP"
                    @wrap-up-action="NO_OP"
                    @copy-message="NO_OP"
                    @copy-message-image-done="NO_OP"
                    @copy-message-image-failed="NO_OP"
                    @open-image-preview="NO_OP"
                    @toggle-audio-playback="NO_OP"
                    @assistant-link-click="NO_OP"
                    @activity-toggle="NO_OP"
                  />
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </section>

    <footer class="mt-3 flex items-center justify-between gap-3.5 border border-base-300 bg-base-100 px-4 py-3.5">
      <div class="min-w-0 flex-1">
        <div class="text-xs font-semibold text-base-content/70">{{ t("chat.share.openSource") }}</div>
        <a class="link link-primary mt-1 block break-all text-xs" :href="props.projectUrl">{{ props.projectUrl }}</a>
      </div>
      <div v-if="props.qrDataUrl" class="flex shrink-0 items-center gap-2.5">
        <div class="text-right text-xs leading-snug text-base-content/55">
          {{ t("chat.share.scanProject") }}
        </div>
        <img
          :src="props.qrDataUrl"
          alt="P-ai project QR"
          class="h-[92px] w-[92px] shrink-0 border border-base-300 bg-base-100 p-1.5 object-contain"
        />
      </div>
    </footer>
  </main>
</template>

<style scoped>
.pai-share-static {
  box-sizing: border-box;
  margin: 0 auto;
  /* 左右不留给色：应用里消息行是贴满整宽的（.pai-chat-message-row 自己带 px-5），
     文档页再加一层横向页边距会让容器变窄，气泡缩进的 clamp 跟着变，并排看就不是同一格局。 */
  /* 上下也不留白：红豆要的是页面顶部 y=0 起就是页眉，18px 的上留白就是他看到的「头部上方还有空隙」。
     页眉页尾现在是通栏条，贴着页面上下边缘，留白会把它们推成浮在页面上的两块卡片。 */
  padding: 0;
  /* 应用里聊天区就是整窗铺满的那层底色，没有卡片边、没有第二层底。
     文档页也不该自己发明一层边框/更深的底，否则并排看就是两块不同的面。 */
  background-color: var(--app-chat-surface);
}

.pai-share-brand-mark {
  letter-spacing: 0.02em;
}

/* 这两条在应用里写在 ChatView.vue 的 scoped 样式里，必须在这里按同样的语义重述：
   scoped 样式会被编译成 `.pai-chat-surface[data-v-xxxx]`，作用域属性是编译期加到
   ChatView 自己模板上的，导出的 DOM 没有这个属性，规则一条都不命中——组件树复用到了，
   样式却没有跟着走。
   命中不了的两个后果：
   1) 聊天区底色跟主题走（--app-chat-surface），丢了会退回默认白底，跟应用不是一个底；
   2) 消息项是宽度容器（container-type: inline-size），气泡缩进里的 100cqw 才是
      「这一条消息有多宽」。容器查询失去容器后退化成视口宽度，导出缩进就随浏览器
      窗口大小漂移——实测修前 760/1200/500 三宽是 20.4 / 40.8 / 0px，修后恒 5px。
   将来往 ChatView 里加「影响导出观感」的 scoped 规则时，记得同步写一份到这里。 */
.pai-chat-surface {
  background-color: var(--pai-chat-surface-color, var(--app-chat-surface));
}

.pai-chat-surface[data-bubble-background="off"] {
  --pai-chat-surface-color: var(--app-chat-surface-plain);
}

.pai-elastic-item-shell {
  container-type: inline-size;
}

/* 气泡页脚（时间 / 用量 / 操作）在产物里整条不存在——由导出侧 finalizeStaticDocument()
   在渲染前摘掉，这里不再需要任何「把它显示出来」的覆盖。
   曾经这里有一条 opacity: 1 的覆盖，理由是「静态文件没有 hover，页脚会永远不可见」。
   那条口径已经作废：界面平时看不见的东西，导出里也不该出现；把可见性按成常显等于给静态
   文件造出界面里没有的一行，跟「出图前强制展开折叠」是同一个错。 */
</style>
