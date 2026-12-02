import { describe, expect, it } from "vitest";
import {
  EXTERNAL_AGENT_LOGO_KEYS,
  EXTERNAL_AGENT_LOGO_PENDING_KEYS,
  externalAgentLogoUrl,
  resolveExternalAgentLogo,
} from "./external-agent-logo";

/**
 * 候选表口径：backend 是适配器，不是产品，所以这张表必须同时给出 program——
 * 只按 backend 才能取到图标的实现，会在这里立刻红。
 *
 * 照 `EXTERNAL_AGENT_CANDIDATES` 里有官方 svg 的那几家抄。
 * `grok` / `copilot` / `muse` 不在表里：官网没有可用的官方 svg，它们走通用图标。
 */
const CANDIDATES: Array<{ backend: string; program: string; key: string }> = [
  { backend: "claude", program: "claude", key: "claude" },
  { backend: "codex", program: "codex", key: "codex" },
  { backend: "acp", program: "opencode", key: "opencode" },
  { backend: "qoder", program: "qodercli", key: "qoder" },
  { backend: "agy", program: "agy", key: "agy" },
  { backend: "pi", program: "pi", key: "pi" },
  { backend: "dsh", program: "dsh", key: "dsh" },
  { backend: "codebuddy", program: "codebuddy", key: "codebuddy" },
  { backend: "kimi", program: "kimi", key: "kimi" },
  { backend: "kiro", program: "kiro-cli", key: "kiro" },
  { backend: "traecli", program: "traecli", key: "trae" },
  { backend: "devin", program: "devin", key: "devin" },
];

const MONOCHROME_KEYS = ["claude", "codex", "opencode", "kimi", "trae", "devin"];

/** 每份 svg 的原文：`?raw` 在构建期读进来，浏览器认不认它，从这里能看出来。 */
const svgSources = import.meta.glob("../../../assets/external-agent-logos/*.svg", {
  eager: true,
  import: "default",
  query: "?raw",
}) as Record<string, string>;

describe("external-agent-logo", () => {
  it("候选表每家都能取到图标 url", () => {
    for (const candidate of CANDIDATES) {
      const url = externalAgentLogoUrl(candidate);
      expect(url, `${candidate.key} 没有图标`).not.toBe("");
      expect(resolveExternalAgentLogo(candidate)?.key).toBe(candidate.key);
    }
  });

  // 别名表要对 program 和 backend 两头都生效：kiro 的可执行名是 kiro-cli，
  // trae 的 backend 与 program 都叫 traecli，只认 program 会让「人格里没写 program」时丢图标。
  it("别名在 program 与 backend 两侧都认", () => {
    expect(resolveExternalAgentLogo({ program: "kiro-cli" })?.key).toBe("kiro");
    expect(resolveExternalAgentLogo({ backend: "kiro", program: "kiro-cli" })?.key).toBe("kiro");
    expect(resolveExternalAgentLogo({ backend: "traecli" })?.key).toBe("trae");
    expect(resolveExternalAgentLogo({ backend: "traecli", program: "traecli" })?.key).toBe("trae");
    expect(resolveExternalAgentLogo({ program: "C:\\Users\\me\\AppData\\Roaming\\npm\\kiro-cli.cmd" })?.key).toBe(
      "kiro",
    );
  });

  // 拿不到官方 svg 的那几家退回通用图标，不拿近似图形顶替。
  // 等文件补上时这条会红：把它从待补清单移进 EXTERNAL_AGENT_LOGO_KEYS 与 CANDIDATES。
  it("待补清单里的那几家还没图标，且确实没放文件", () => {
    const fileNames = Object.keys(svgSources).map((path) => path.split("/").pop() || path);
    for (const key of EXTERNAL_AGENT_LOGO_PENDING_KEYS) {
      expect(fileNames, `${key} 已经有 svg 了：移进覆盖清单，并把这条删掉`).not.toContain(`${key}.svg`);
      expect(externalAgentLogoUrl({ backend: key, program: key }), `${key} 不该解析出图标`).toBe("");
    }
  });

  it("已覆盖的 url 互不相同（有一条映射写错就会撞在一起）", () => {
    const urls = CANDIDATES.map((candidate) => externalAgentLogoUrl(candidate));
    expect(new Set(urls).size).toBe(CANDIDATES.length);
  });

  it("覆盖清单与这里一条不多一条不少", () => {
    expect([...EXTERNAL_AGENT_LOGO_KEYS].sort()).toEqual(CANDIDATES.map((c) => c.key).sort());
  });

  // backend 是适配器名：同一份适配器可以挂多个产品，所以解析必须先看 program。
  it("program 优先于 backend", () => {
    const opencode = externalAgentLogoUrl({ backend: "acp", program: "opencode" });
    expect(opencode).not.toBe("");
    // backend 写成别家、program 认得出时，取的是 program 的产品标记。
    expect(externalAgentLogoUrl({ backend: "claude", program: "opencode" })).toBe(opencode);
    expect(externalAgentLogoUrl({ backend: "acp", program: "" })).toBe("");
  });

  it("program 与 backend 都认得出时按 program 算", () => {
    // backend 是适配器，program 才是用户真正装的那个程序。
    expect(resolveExternalAgentLogo({ backend: "qoder", program: "opencode" })?.key).toBe("opencode");
  });

  it("program 是绝对路径或带 .cmd 后缀时也能认出来", () => {
    expect(resolveExternalAgentLogo({ program: "/usr/local/bin/opencode" })?.key).toBe("opencode");
    expect(resolveExternalAgentLogo({ program: "C:\\Users\\me\\AppData\\Roaming\\npm\\qodercli.cmd" })?.key).toBe(
      "qoder",
    );
    expect(resolveExternalAgentLogo({ program: "agy.exe" })?.key).toBe("agy");
  });

  it("认不出来的候选返回 null，不拿别的图标顶替", () => {
    expect(resolveExternalAgentLogo({ backend: "acp", program: "unknown-cli" })).toBeNull();
    expect(resolveExternalAgentLogo({})).toBeNull();
    expect(externalAgentLogoUrl({ program: "" })).toBe("");
  });

  it("单色标记只标那几家：它们要在深色主题下反相", () => {
    for (const candidate of CANDIDATES) {
      const expected = MONOCHROME_KEYS.includes(candidate.key);
      expect(resolveExternalAgentLogo(candidate)?.monochrome, candidate.key).toBe(expected);
    }
  });

  // 会话头像的槽位底色是 --color-neutral（三套主题下都深），单色标记直接用黑版等于没有图标。
  it("深色槽位用的白版只给单色那几家，其余品牌一版通用", () => {
    for (const candidate of CANDIDATES) {
      const white = externalAgentLogoUrl({ ...candidate, variant: "on-dark" });
      expect(white, `${candidate.key} 的 on-dark 版本`).not.toBe("");
      if (MONOCHROME_KEYS.includes(candidate.key)) {
        expect(white, candidate.key).not.toBe(externalAgentLogoUrl(candidate));
        expect(resolveExternalAgentLogo({ ...candidate, variant: "on-dark" })?.monochrome).toBe(false);
      } else {
        expect(white, candidate.key).toBe(externalAgentLogoUrl(candidate));
      }
    }
  });

  // 文件存在、glob 也取得到 URL，并不代表浏览器认得：SVG 是 XML，注释里出现连续两个短横
  // （照抄一行 CSS 变量名就会）整份会解析失败，界面上只剩一个裂图。这条直接读盘上的原文，
  // 因为 ?url 拿到的是 data URI，内容坏了也照样是一个不同的字符串，前面那些用例看不出来。
  it("每份 svg 的注释里不出现连续两个短横：写了浏览器就整份不认", () => {
    const entries = Object.entries(svgSources);
    expect(entries.length).toBeGreaterThanOrEqual(EXTERNAL_AGENT_LOGO_KEYS.length);
    for (const [path, text] of entries) {
      const file = path.split("/").pop() || path;
      expect(text, `${file} 里找不到 svg 根节点`).toContain("<svg");
      for (const comment of text.match(/<!--[\s\S]*?-->/g) ?? []) {
        const body = comment.slice(4, -3);
        expect(body.includes("--"), `${file} 的注释里有连续两个短横，XML 不允许`).toBe(false);
      }
    }
  });
});
