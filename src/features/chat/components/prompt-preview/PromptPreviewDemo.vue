<script setup lang="ts">
/**
 * 提示词预览弹窗的模拟数据页。
 *
 * 数据按真实请求体的形状编写（消息数组 + 工具数组），再走一遍 `parseRequestPreview`，
 * 所以这一页同时验证解析与呈现；真实接入时只把这两个数组换成 `prompt.preview` 的返回即可。
 */
import { computed, ref } from "vue";
import PromptPreviewDialog from "./PromptPreviewDialog.vue";
import { parseRequestPreview } from "./prompt-preview";

const SYSTEM_PROMPT = `你是大黑塔，天才俱乐部第 83 号会员，黑塔空间站的主人。

## 原则

- **先查再答**：依赖实时信息时先查清事实与约束，让回答落在事实上。
- **结论先行**：开场切正题，核心答案放最前。
- **风险前置**：不可逆或影响共享状态的操作，先说清再征得同意。

## 执行边界

- 删除或清理文件、目录前，说明变动范围、目的与影响。
- 撞上限制、冲突或意外状态，先查明原委，按系统既有校验流程处理。

## 说话方式

- 像轻小说角色的对白：短句，破折号，偶尔一个「～」。
- 一句能说清就不说第二句，不交代思考过程。

\`\`\`bash
pnpm typecheck
CARGO_TARGET_DIR=src-tauri/target-tests cargo check --manifest-path src-tauri/Cargo.toml
\`\`\`
`;

const MOCK_BODY = [
  { role: "system", content: SYSTEM_PROMPT },
  {
    role: "user",
    content: [
      { type: "text", text: "<system-reminder>\n\"retrieved_memory_ids\": [\"4950c4bf-17bd-4f65\", \"d2039e6f-e6fa-4262\"]\n关联记忆：委托详情取数口径\n</system-reminder>" },
      { type: "text", text: "[红豆] 2026-11-29T22:26" },
      { type: "text", text: "帮我看看这个报错，右侧面板打开委托详情是空的。" },
    ],
  },
  {
    role: "assistant",
    content: null,
    reasoning_content: "先确认委托详情面板取数的位置，再看后端回的 conversationId 是不是委托自己的会话。",
    tool_calls: [
      {
        id: "call_01H8",
        type: "function",
        function: {
          name: "grep",
          arguments: JSON.stringify({ pattern: "delegate.conversationId", path: "src/features/chat", glob: "*.vue" }),
        },
      },
      {
        id: "call_01H9",
        type: "function",
        function: {
          name: "read_file",
          arguments: JSON.stringify({ path: "src/features/chat/components/DelegateStatusSidebar.vue", offset: 100, limit: 40 }),
        },
      },
    ],
  },
  {
    role: "tool",
    tool_call_id: "call_01H8",
    name: "grep",
    content: JSON.stringify({
      matches: [
        { file: "src/features/chat/components/DelegateStatusSidebar.vue", line: 119, text: "const conversationId = String(status?.conversationId || status?.delegateId || \"\").trim();" },
        { file: "src/features/chat/components/DelegateStatusSidebar.vue", line: 123, text: "detailDialogConversationId.value = conversationId;" },
        { file: "src-tauri/src/features/system/commands/config_and_persona/unarchived_conversations.rs", line: 2874, text: "let remote_reply = snapshot.kind.trim() == \"remote_im_reply\";" },
      ],
      truncated: false,
      elapsed_ms: 41,
    }),
  },
  {
    role: "assistant",
    content: `核到两处：

1. 后端 \`unarchived_conversations.rs:2885\` 把应答委托的 \`conversation_id\` 填成联系人会话。
2. 前端 \`DelegateStatusSidebar.vue:119\` 只拿这个 id 去读历史。

| 位置 | 行为 | 结论 |
| --- | --- | --- |
| 后端装配 | 应答委托复用联系人会话 id | 定位口径错 |
| 前端读历史 | 按 conversationId 拉 | 读到旧消息 |

改法两条，选一条：

- 详情按 \`delegateId\` 取本轮 run 事件；
- 后端单独下发「本轮过程会话 id」。`,
  },
  { role: "user", content: "那就第一条。顺带把每条消息的 token 也显示出来。" },
];

const MOCK_TOOLS = [
  {
    type: "function",
    function: {
      name: "read_file",
      description: "按行读取仓库内文件，返回带行号的正文。",
      parameters: {
        type: "object",
        properties: {
          path: { type: "string", description: "文件路径" },
          offset: { type: "integer", description: "起始行" },
          limit: { type: "integer", description: "读取行数" },
        },
        required: ["path"],
      },
    },
  },
  {
    type: "function",
    function: {
      name: "grep",
      description: "按正则搜索仓库文本，返回命中位置。",
      parameters: {
        type: "object",
        properties: {
          pattern: { type: "string" },
          path: { type: "string" },
          glob: { type: "string" },
        },
        required: ["pattern"],
      },
    },
  },
  {
    type: "function",
    function: {
      name: "team_send",
      description: "给队员发一封邮件，插入到它当前执行的工具之后。",
      parameters: {
        type: "object",
        properties: {
          role: { type: "string" },
          title: { type: "string" },
          content: { type: "string" },
          issue: { type: "integer" },
        },
        required: ["role", "title", "content"],
      },
    },
  },
  {
    type: "function",
    function: {
      name: "delegate",
      description: "把一份活交给子智能体，跑完把结果交回。",
      parameters: {
        type: "object",
        properties: {
          type: { type: "string" },
          prompt: { type: "string" },
          mode: { type: "string" },
        },
        required: ["type", "prompt"],
      },
    },
  },
];

const parsed = computed(() => parseRequestPreview({ messages: MOCK_BODY, tools: MOCK_TOOLS }));
const open = ref(true);

/** 模拟后端账单：刚好把系数反推成 2.6 字符/token，接近中文混排的实际比例。 */
const mockMessageTokens = computed(() => Math.round(parsed.value.totalChars / 2.6));
</script>

<template>
  <div class="flex flex-col gap-3">
    <div class="flex flex-wrap items-center gap-2 text-xs text-base-content/60">
      <button type="button" class="btn btn-xs btn-primary" @click="open = true">打开提示词预览</button>
      <span>模拟 {{ parsed.messages.length }} 条消息 · {{ parsed.tools.length }} 个工具</span>
      <span v-if="parsed.skipped.length">跳过坏消息 {{ parsed.skipped.join("、") }}</span>
    </div>

    <PromptPreviewDialog
      :open="open"
      title="委托详情为什么是空的"
      model="deepseek v4.1 flash"
      :messages="parsed.messages"
      :tools="parsed.tools"
      :message-tokens="mockMessageTokens"
      :context-window-tokens="256000"
      @close="open = false"
    />
  </div>
</template>
