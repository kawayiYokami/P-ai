import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

/**
 * 守卫：ChatComposerPanel 声明的每个 emit 事件，ChatView 里必须有人接。
 *
 * 防的是一次真实退化：composer 的模式菜单里「退出」（stopGoalTask）漏绑，
 * 按钮点下去动作发了却没人接，表现成「退出不了」，而且没有任何报错。
 */

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");

/** 只在 queueEventsOverride（demo / 单测注入）场景才发出的两个事件：正常运行走 composable 直连，不需要父组件转接。 */
const INTENTIONALLY_UNLISTENED = new Set(["queueRecall", "queueMarkGuided"]);

function normalizeEventName(name: string): string {
  return name
    .replace(/^update:/, "")
    .replace(/-([a-z0-9])/g, (_match, char: string) => char.toUpperCase());
}

function declaredEmits(source: string): string[] {
  const afterDefine = source.split("defineEmits")[1] || "";
  const block = afterDefine.slice(0, 6000);
  return [...block.matchAll(/\(e: "([^"]+)"/g)].map((match) => match[1]);
}

function listenedEmits(source: string): string[] {
  const start = source.indexOf("<ChatComposerPanel");
  const end = source.indexOf("</ChatComposerPanel>");
  const block = start >= 0 && end > start ? source.slice(start, end) : "";
  return [...block.matchAll(/@([a-zA-Z0-9:-]+)=/g)].map((match) => normalizeEventName(match[1]));
}

describe("ChatView 的 composer 事件接线", () => {
  it("ChatComposerPanel 的每个 emit 都有人接", () => {
    const panel = readFileSync(resolve(root, "src/features/chat/components/ChatComposerPanel.vue"), "utf8");
    const view = readFileSync(resolve(root, "src/features/chat/views/ChatView.vue"), "utf8");

    const declared = declaredEmits(panel).filter((name) => !INTENTIONALLY_UNLISTENED.has(name));
    const listened = new Set(listenedEmits(view).map((name) => normalizeEventName(name)));
    const missing = declared.filter((name) => !listened.has(normalizeEventName(name)));

    expect(declared.length, "没解析到 emits，说明面板结构改过了，守卫要跟着改").toBeGreaterThan(20);
    expect(missing, `这些事件在 ChatView 里没人接，对应按钮会点不动：${missing.join("、")}`).toEqual([]);
  });
});
