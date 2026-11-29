import { describe, expect, it } from "vitest";
import {
  DEFAULT_TOKEN_CHARS_FACTOR,
  estimateTokens,
  formatTokenCount,
  isJsonText,
  parseJsonLoosely,
  parseRequestPreview,
  prettyJson,
  resolveTokenFactor,
  roleTone,
} from "./prompt-preview";

describe("parseRequestPreview", () => {
  it("按真实顺序保留消息，system 在最前", () => {
    const parsed = parseRequestPreview({
      messages: [
        { role: "system", content: "系统提示词" },
        { role: "user", content: "怎么说" },
        { role: "assistant", content: "这么改" },
      ],
      tools: [],
    });
    expect(parsed.messages.map((message) => message.role)).toEqual(["system", "user", "assistant"]);
    expect(parsed.messages[0].text).toBe("系统提示词");
    expect(parsed.skipped).toEqual([]);
  });

  it("坏消息只跳过它自己，其余照常解析", () => {
    const parsed = parseRequestPreview({
      messages: [
        { role: "system", content: "a" },
        { content: "没有 role" },
        "不是对象",
        { role: "user", content: "b" },
      ],
    });
    expect(parsed.messages).toHaveLength(2);
    expect(parsed.skipped).toEqual([1, 2]);
    // 跳过坏数据后仍能对回原始下标
    expect(parsed.messages.map((message) => message.index)).toEqual([0, 3]);
  });

  it("多模态 content 数组取正文并统计图片音频", () => {
    const parsed = parseRequestPreview({
      messages: [{
        role: "user",
        content: [
          { type: "text", text: "看这张图" },
          { type: "image_url", image_url: { url: "data:image/png;base64,AAA" } },
          { type: "input_audio", input_audio: { data: "AAA" } },
        ],
      }],
    });
    expect(parsed.messages[0].text).toBe("看这张图");
    expect(parsed.messages[0].images).toBe(1);
    expect(parsed.messages[0].audios).toBe(1);
  });

  it("工具调用的 arguments 字符串会被格式化成缩进 JSON", () => {
    const parsed = parseRequestPreview({
      messages: [{
        role: "assistant",
        content: null,
        tool_calls: [{
          id: "call_1",
          type: "function",
          function: { name: "grep", arguments: "{\"pattern\":\"x\"}" },
        }],
      }],
    });
    expect(parsed.messages[0].toolCalls).toHaveLength(1);
    expect(parsed.messages[0].toolCalls[0].name).toBe("grep");
    expect(parsed.messages[0].toolCalls[0].argumentsJson).toContain("\n");
    expect(JSON.parse(parsed.messages[0].toolCalls[0].argumentsJson)).toEqual({ pattern: "x" });
  });

  it("工具清单取名字描述与参数个数，没名字的丢掉", () => {
    const parsed = parseRequestPreview({
      messages: [],
      tools: [
        { type: "function", function: { name: "read_file", description: "读文件", parameters: { properties: { path: {}, limit: {} } } } },
        { type: "function", function: { description: "没名字" } },
      ],
    });
    expect(parsed.tools).toHaveLength(1);
    expect(parsed.tools[0].name).toBe("read_file");
    expect(parsed.tools[0].paramCount).toBe(2);
  });

  it("直接传消息数组也能解析（后端 requestBodyJson 就是数组）", () => {
    const parsed = parseRequestPreview([{ role: "system", content: "x" }]);
    expect(parsed.messages).toHaveLength(1);
    expect(parsed.tools).toEqual([]);
  });
});

describe("token 估算", () => {
  it("有账单时按账反推系数，逐条加起来对得上总量", () => {
    const parsed = parseRequestPreview({
      messages: [
        { role: "system", content: "一".repeat(300) },
        { role: "user", content: "二".repeat(200) },
      ],
    });
    const factor = resolveTokenFactor(parsed.totalChars, 200);
    expect(factor).toBeCloseTo(2.5, 5);
    const sum = parsed.messages.reduce(
      (total, message) => total + estimateTokens(message.chars, factor),
      0,
    );
    expect(Math.abs(sum - 200)).toBeLessThanOrEqual(1);
  });

  it("账单缺失或明显不合理时退回默认系数", () => {
    expect(resolveTokenFactor(0, 100)).toBe(DEFAULT_TOKEN_CHARS_FACTOR);
    expect(resolveTokenFactor(1000, 0)).toBe(DEFAULT_TOKEN_CHARS_FACTOR);
    // 0.1 字符/token 这种离谱值不采用
    expect(resolveTokenFactor(100, 1000)).toBe(DEFAULT_TOKEN_CHARS_FACTOR);
  });

  it("千位折 K，空值不炸", () => {
    expect(formatTokenCount(0)).toBe("0");
    expect(formatTokenCount(999)).toBe("999");
    expect(formatTokenCount(1500)).toBe("1.5K");
    expect(formatTokenCount(2000)).toBe("2K");
    expect(formatTokenCount(undefined)).toBe("0");
  });
});

describe("正文与工具文本判定", () => {
  it("JSON 正文走结构化展示", () => {
    expect(isJsonText('{"a":1}')).toBe(true);
    expect(isJsonText("[1,2]")).toBe(true);
    expect(isJsonText("普通文字")).toBe(false);
    expect(isJsonText("{不是合法 json}")).toBe(false);
    expect(prettyJson('{"a":1}')).toContain("\n");
    // 解析不动就原样返回，不抛错
    expect(prettyJson("{坏数据}")).toBe("{坏数据}");
  });

  it("后端字符串字段与已解析值都能收", () => {
    expect(parseJsonLoosely('[{"role":"system","content":"x"}]')).toEqual([{ role: "system", content: "x" }]);
    expect(parseJsonLoosely("不是 JSON")).toEqual([]);
    expect(parseJsonLoosely(undefined)).toEqual([]);
    expect(parseJsonLoosely([1, 2])).toEqual([1, 2]);
  });

  it("四档 role 颜色互不相同", () => {
    const tones = ["system", "user", "assistant", "tool"] as const;
    const accents = tones.map((role) => roleTone(role).accent);
    expect(new Set(accents).size).toBe(4);
  });
});

describe("用户消息的附加块", () => {
  it("system-reminder 这类注入块不进正文，单独挂成可折叠附件", () => {
    const reminder = '<system-reminder>\n"retrieved_memory_ids": ["a","b"]\n</system-reminder>';
    const parsed = parseRequestPreview({
      messages: [{
        role: "user",
        content: [
          { type: "text", text: reminder },
          { type: "text", text: "这句话才是用户说的" },
        ],
      }],
    });
    const message = parsed.messages[0];
    // 正文只剩用户原话，注入内容不再冒充正文
    expect(message.text).toBe("这句话才是用户说的");
    expect(message.attachments).toHaveLength(1);
    expect(message.attachments[0].label).toBe("system-reminder");
    expect(message.attachments[0].text).toBe(reminder);
    // 字符数仍含附加块，逐条 token 加起来才对得上账单
    expect(message.chars).toBeGreaterThan(Array.from("这句话才是用户说的").length);
  });

  it("时间行算附加块，纯正文消息没有附件", () => {
    const parsed = parseRequestPreview({
      messages: [
        { role: "user", content: [{ type: "text", text: "[红豆] 2026-11-29T22:22" }, { type: "text", text: "正文" }] },
        { role: "user", content: [{ type: "text", text: "只有正文" }] },
      ],
    });
    expect(parsed.messages[0].text).toBe("正文");
    expect(parsed.messages[0].attachments[0].label).toBe("时间");
    expect(parsed.messages[1].text).toBe("只有正文");
    expect(parsed.messages[1].attachments).toEqual([]);
  });

  it("历史消息的 extra_text_blocks 同样折进附件", () => {
    const parsed = parseRequestPreview({
      messages: [{
        role: "user",
        content: "正文",
        extra_text_blocks: ["<memory_context>记忆</memory_context>"],
      }],
    });
    expect(parsed.messages[0].text).toBe("正文");
    expect(parsed.messages[0].attachments[0].label).toBe("memory_context");
  });
});
