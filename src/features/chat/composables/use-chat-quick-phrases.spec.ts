import { describe, expect, it } from "vitest";
import {
  buildQuickPhraseInput,
  createQuickPhraseId,
  normalizeQuickPhrases,
  useChatQuickPhrases,
  type QuickPhrase,
  type QuickPhraseStore,
} from "./use-chat-quick-phrases";

function fakeStore(initial: QuickPhrase[] = [], failWrite = false) {
  const writes: QuickPhrase[][] = [];
  const store: QuickPhraseStore = {
    read: async () => initial,
    write: async (phrases) => {
      if (failWrite) throw new Error("写盘失败");
      writes.push(phrases.map((item) => ({ ...item })));
    },
  };
  return { store, writes };
}

describe("快捷短语：拼进输入框", () => {
  it("输入框空时直接就是正文", () => {
    expect(buildQuickPhraseInput("", "11+2")).toBe("11+2");
  });

  it("已有文本时空行续一段，不粘在上一句后面", () => {
    expect(buildQuickPhraseInput("先这样", "11+2")).toBe("先这样\n\n11+2");
  });

  it("正文为空时原样返回，不动用户已写的字", () => {
    expect(buildQuickPhraseInput("先这样", "   ")).toBe("先这样");
  });
});

describe("快捷短语：id 与外部数据", () => {
  it("id 沿用 instruction- 前缀，两次生成不重复", () => {
    const a = createQuickPhraseId(1700000000000, () => 0.123456);
    const b = createQuickPhraseId(1700000000000, () => 0.654321);
    expect(a.startsWith("instruction-")).toBe(true);
    expect(a).not.toBe(b);
  });

  it("没正文的条目直接丢，缺字段给空串", () => {
    const normalized = normalizeQuickPhrases([
      { id: "a", name: "甲", prompt: "有正文" },
      { id: "b", name: "乙", prompt: "   " },
      { id: "c" },
      null,
      "字符串不是条目",
    ]);
    expect(normalized).toEqual([{ id: "a", name: "甲", prompt: "有正文" }]);
  });

  it("同 id 只留第一条，非数组输入按空列表处理", () => {
    expect(
      normalizeQuickPhrases([
        { id: "dup", name: "甲", prompt: "一" },
        { id: "dup", name: "乙", prompt: "二" },
      ]),
    ).toEqual([{ id: "dup", name: "甲", prompt: "一" }]);
    expect(normalizeQuickPhrases(undefined)).toEqual([]);
    expect(normalizeQuickPhrases({ phrases: [] })).toEqual([]);
  });
});

describe("快捷短语：增删改都整表写回", () => {
  it("加载失败按空列表处理，输入框照常能用", async () => {
    const store: QuickPhraseStore = {
      read: async () => {
        throw new Error("读盘失败");
      },
      write: async () => {},
    };
    const phrases = useChatQuickPhrases(store);
    await phrases.load();
    expect(phrases.phrases.value).toEqual([]);
    expect(phrases.isEmpty.value).toBe(true);
    expect(phrases.lastError.value).toContain("读盘失败");
  });

  it("新增追加到末尾，并把整表写回一次", async () => {
    const { store, writes } = fakeStore([{ id: "instruction-1", name: "旧", prompt: "旧正文" }]);
    const phrases = useChatQuickPhrases(store);
    await phrases.load();
    expect(await phrases.add({ name: "新", prompt: "新正文" })).toBe(true);
    expect(phrases.phrases.value).toHaveLength(2);
    expect(phrases.phrases.value[1].prompt).toBe("新正文");
    expect(writes).toHaveLength(1);
    expect(writes[0].map((item) => item.prompt)).toEqual(["旧正文", "新正文"]);
  });

  it("正文为空的草稿不写盘", async () => {
    const { store, writes } = fakeStore();
    const phrases = useChatQuickPhrases(store);
    await phrases.load();
    expect(await phrases.add({ name: "空", prompt: "   " })).toBe(false);
    expect(writes).toHaveLength(0);
    expect(phrases.phrases.value).toEqual([]);
  });

  it("编辑只改目标项，别的项原样带着一起写回", async () => {
    const { store, writes } = fakeStore([
      { id: "instruction-1", name: "甲", prompt: "一" },
      { id: "instruction-2", name: "乙", prompt: "二" },
    ]);
    const phrases = useChatQuickPhrases(store);
    await phrases.load();
    expect(await phrases.update("instruction-2", { name: "乙改", prompt: "二改" })).toBe(true);
    expect(phrases.phrases.value).toEqual([
      { id: "instruction-1", name: "甲", prompt: "一" },
      { id: "instruction-2", name: "乙改", prompt: "二改" },
    ]);
    expect(writes[0]).toHaveLength(2);
  });

  it("删除只删目标项，不存在的 id 不写盘", async () => {
    const { store, writes } = fakeStore([
      { id: "instruction-1", name: "甲", prompt: "一" },
      { id: "instruction-2", name: "乙", prompt: "二" },
    ]);
    const phrases = useChatQuickPhrases(store);
    await phrases.load();
    expect(await phrases.remove("instruction-1")).toBe(true);
    expect(phrases.phrases.value.map((item) => item.id)).toEqual(["instruction-2"]);
    expect(await phrases.remove("instruction-404")).toBe(false);
    expect(writes).toHaveLength(1);
  });

  it("写盘失败时回滚列表，界面不显示没存下来的结果", async () => {
    const { store } = fakeStore([{ id: "instruction-1", name: "甲", prompt: "一" }], true);
    const phrases = useChatQuickPhrases(store);
    await phrases.load();
    expect(await phrases.add({ name: "新", prompt: "新正文" })).toBe(false);
    expect(phrases.phrases.value).toEqual([{ id: "instruction-1", name: "甲", prompt: "一" }]);
    expect(phrases.lastError.value).toContain("写盘失败");
  });
});
