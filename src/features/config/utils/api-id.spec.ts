import { afterEach, describe, expect, it, vi } from "vitest";
import { nextApiIdSeed, resetApiIdSeedForTests } from "./api-id";

afterEach(() => {
  vi.restoreAllMocks();
  resetApiIdSeedForTests();
});

const FIXED_NOW = 1_787_687_307_381;

describe("nextApiIdSeed", () => {
  it("同一毫秒内连续调用不重复（原来这条会拿到同一个 id）", () => {
    const seeds = Array.from({ length: 50 }, () => nextApiIdSeed(FIXED_NOW));
    expect(new Set(seeds).size).toBe(50);
  });

  it("同一毫秒内调用超过序号上限也不重复", () => {
    const seeds = Array.from({ length: 1200 }, () => nextApiIdSeed(FIXED_NOW));
    expect(new Set(seeds).size).toBe(1200);
  });

  it("跨毫秒仍然唯一，且时钟回拨也不会重复", () => {
    const first = nextApiIdSeed(FIXED_NOW);
    const next = nextApiIdSeed(FIXED_NOW + 1);
    const rewound = nextApiIdSeed(FIXED_NOW - 5);
    expect(new Set([first, next, rewound]).size).toBe(3);
  });

  it("产出是纯数字，长度只比时间戳多三位（id 会进会话引用，不能变长串）", () => {
    const seed = nextApiIdSeed(FIXED_NOW);
    expect(seed).toMatch(/^\d+$/);
    expect(seed).toHaveLength(String(FIXED_NOW).length + 3);
  });
});
