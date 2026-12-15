import { describe, expect, it, vi } from "vitest";
import type { ApiConfigItem } from "../../../types/app";
import { apiConfigModelGroupKey } from "./api-config-selection-tree";
import {
  buildModelGroupIndex,
  loadModelEffortMemory,
  rememberModelEffort,
  resolveModelEffortSelection,
} from "./model-effort-memory";

function item(id: string, effort: string): ApiConfigItem {
  return {
    id: `prov::${id}`,
    name: `prov/model`,
    model: "model-a",
    reasoningEffort: effort,
  } as ApiConfigItem;
}

function groupKeyOf(options: ApiConfigItem[]): string {
  return apiConfigModelGroupKey(options[0]);
}

function entryOf(options: ApiConfigItem[], id: string) {
  return buildModelGroupIndex(options).get(`prov::${id}`);
}

describe("resolveModelEffortSelection 思维等级记忆与降级", () => {
  it("记忆命中：直接落到记忆等级的叶子", () => {
    const options = [item("m", "medium"), item("h", "high")];
    const memory = { [groupKeyOf(options)]: "high" };
    const entry = entryOf(options, "m");
    const result = entry && resolveModelEffortSelection(entry.items, entry.groupKey, "prov::m", memory);
    expect(result?.leafId).toBe("prov::h");
    expect(result?.effort).toBe("high");
  });

  it("无记忆：落 medium，不继承当前模型档位", () => {
    const options = [item("m", "medium"), item("h", "high")];
    const entry = entryOf(options, "h");
    const result = entry && resolveModelEffortSelection(entry.items, entry.groupKey, "prov::h", {});
    expect(result?.leafId).toBe("prov::m");
    expect(result?.effort).toBe("medium");
  });

  it("记忆等级不可用：优先 medium", () => {
    const options = [item("m", "medium"), item("x", "xhigh")];
    const memory = { [groupKeyOf(options)]: "high" };
    const entry = entryOf(options, "x");
    const result = entry && resolveModelEffortSelection(entry.items, entry.groupKey, "prov::x", memory);
    expect(result?.leafId).toBe("prov::m");
    expect(result?.effort).toBe("medium");
  });

  it("旧的 default 档叶子一律读作 medium", () => {
    const options = [item("d", "default"), item("h", "high")];
    const entry = entryOf(options, "d");
    const result = resolveModelEffortSelection(entry!.items, entry!.groupKey, "prov::d", {});
    expect(result?.leafId).toBe("prov::d");
    expect(result?.effort).toBe("medium");
  });

  it("无 medium：按全局档位刻度取距离 medium 最近者，平手偏向更高档", () => {
    const options = [item("n", "none"), item("l", "low"), item("x", "max")];
    const entry = entryOf(options, "n");
    // low(3) 比 none(1) / max(7) 都更靠近 medium(4)
    expect(resolveModelEffortSelection(entry!.items, entry!.groupKey, "prov::n", {})?.effort).toBe("low");

    const tie = [item("l", "low"), item("h", "high")];
    const tieEntry = entryOf(tie, "l");
    expect(resolveModelEffortSelection(tieEntry!.items, tieEntry!.groupKey, "prov::l", {})?.effort).toBe("high");
  });

  it("单档位模型组：直接返回请求的叶子", () => {
    const options = [item("only", "high")];
    const entry = entryOf(options, "only");
    const result = entry && resolveModelEffortSelection(entry.items, entry.groupKey, "prov::only", {});
    expect(result?.leafId).toBe("prov::only");
  });

  it("同模型不同配置分组互不干扰", () => {
    const sameModelOtherConfig = { ...item("t1", "medium"), customTemperatureEnabled: true } as ApiConfigItem;
    const options = [item("m", "medium"), item("h", "high"), sameModelOtherConfig];
    // t1 配置不同 → 单档位组，直接生效
    const entry = entryOf(options, "t1");
    expect(resolveModelEffortSelection(entry!.items, entry!.groupKey, "prov::t1", {})?.leafId).toBe("prov::t1");
    // d/h 组的记忆不影响 t1 组
    const other = { [apiConfigModelGroupKey(sameModelOtherConfig)]: "high" };
    expect(resolveModelEffortSelection(entry!.items, entry!.groupKey, "prov::t1", other)?.leafId).toBe("prov::t1");
  });

  it("备注名（displayName）变化不影响分组键，改名后档位记忆仍命中", () => {
    // 备注名只是展示文案：外部智能体升级后换了商品名，用户记住的档位不该跟着失配回落
    const named = (id: string, effort: string, displayName: string): ApiConfigItem =>
      ({ ...item(id, effort), displayName } as ApiConfigItem);
    const before = [named("m", "medium", "Qwen4-Max"), named("h", "high", "Qwen4-Max")];
    const renamed = [named("m", "medium", "Qwen4-Plus"), named("h", "high", "Qwen4-Plus")];

    expect(apiConfigModelGroupKey(renamed[0])).toBe(apiConfigModelGroupKey(before[0]));

    const memory = { [apiConfigModelGroupKey(before[0])]: "high" };
    const entry = entryOf(renamed, "m");
    expect(resolveModelEffortSelection(entry!.items, entry!.groupKey, "prov::m", memory)?.effort).toBe("high");
  });

  it("未知档位值：记忆命中未知档时仍能解析出叶子", () => {
    const options = [item("u", "turbo"), item("m", "medium")];
    const memory = { [groupKeyOf(options)]: "turbo" };
    const entry = entryOf(options, "m");
    expect(resolveModelEffortSelection(entry!.items, entry!.groupKey, "prov::m", memory)?.effort).toBe("turbo");
  });
});

describe("raw 档位（外部智能体自带档位）", () => {
  const rawOptions = [item("d", "default"), item("l", "low"), item("h", "high")];

  it("raw 无记忆：优先落 default 哨兵叶子，不读成 medium", () => {
    const entry = entryOf(rawOptions, "h");
    const result = resolveModelEffortSelection(
      entry!.items,
      entry!.groupKey,
      "prov::h",
      {},
      { preserveRawEffort: true },
    );
    expect(result?.leafId).toBe("prov::d");
    expect(result?.effort).toBe("default");
  });

  it("raw 记忆命中 default：往返后仍落 default 叶子", () => {
    const entry = entryOf(rawOptions, "l");
    const memory = { [entry!.groupKey]: "default" };
    const result = resolveModelEffortSelection(
      entry!.items,
      entry!.groupKey,
      "prov::l",
      memory,
      { preserveRawEffort: true },
    );
    expect(result?.leafId).toBe("prov::d");
    expect(result?.effort).toBe("default");
  });

  it("常规路径下记忆里的 default 仍按旧口径读作 medium", () => {
    const options = [item("m", "medium"), item("h", "high")];
    const entry = entryOf(options, "h");
    const memory = { [entry!.groupKey]: "default" };
    const result = resolveModelEffortSelection(entry!.items, entry!.groupKey, "prov::h", memory);
    expect(result?.leafId).toBe("prov::m");
    expect(result?.effort).toBe("medium");
  });
});

describe("等级记忆持久化往返", () => {
  function stubStorage(initial: Record<string, string> = {}) {
    const store = new Map<string, string>(Object.entries(initial));
    vi.stubGlobal("localStorage", {
      getItem: (key: string) => store.get(key) ?? null,
      setItem: (key: string, value: string) => { store.set(key, value); },
      removeItem: (key: string) => { store.delete(key); },
    });
    return store;
  }

  it("raw 的 default 哨兵写入后原样读回，不被改写成 medium", () => {
    const store = stubStorage();
    try {
      rememberModelEffort("group-raw", "default", { preserveRawEffort: true });
      const persisted = JSON.parse(store.get("ecall.model.effort.memory") || "{}");
      expect(persisted["group-raw"]).toBe("default");
      expect(loadModelEffortMemory()["group-raw"]).toBe("default");
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("历史记忆里的 default 读回时保留原值，由解析路径决定按哪套口径解释", () => {
    const store = stubStorage({ "ecall.model.effort.memory": JSON.stringify({ "group-old": "default" }) });
    try {
      const memory = loadModelEffortMemory();
      expect(memory["group-old"]).toBe("default");
      // raw 口径保留 default；常规口径解析时再归一成 medium
      expect(memory["group-old"]).not.toBe("medium");
      expect(store.get("ecall.model.effort.memory")).toBe(JSON.stringify({ "group-old": "default" }));
    } finally {
      vi.unstubAllGlobals();
    }
  });
});
