import { describe, expect, it, vi } from "vitest";
import { nextTick, ref } from "vue";
import type { RemoteImChannelConfig, RemoteImContact } from "../../../../../types/app";
import { createQqSceneSettings } from "./helpers";
import { applyQqBatch, belongsToScene, canApplyQqPreferences, copyQqPreferences, effectiveAccess, patchQqContactOverride, qqEnabled, useQqSceneDrafts } from "./qq-scenes";

const contact = (id: string, type: string, channelId = "a") => ({
  id, platform: "qq_official", channelId, remoteContactType: type, allowReceive: true, allowSend: true, boundAgentId: "generated",
} as RemoteImContact);
const items = [contact("dm", "private"), contact("g", "group"), contact("s", "guild"), contact("t", "guild"), contact("b", "guild", "b")];
const robot = (id: string) => ({ id, platform: "qq_official", qqScenes: createQqSceneSettings() } as RemoteImChannelConfig);

describe("QQ 独立接管设置", () => {
  it("频道禁止通过复制或批量操作切换到主会话", () => {
    const draft = createQqSceneSettings();
    expect(draft.group.replyMode).toBe("delegate");
    expect(draft.guild).toEqual({ contacts: {} });
    const direct = copyQqPreferences("guild", items[2], { replyMode: "direct" });
    expect(applyQqBatch("a", "guild", items, ["t"], draft, direct.patch)).toBe(true);
    expect(draft.guild.contacts.t).not.toHaveProperty("replyMode");
    expect(applyQqBatch("a", "guild", items, ["t"], draft, { replyMode: "direct" })).toBe(false);
    expect(applyQqBatch("a", "private", items, ["dm"], draft, { replyMode: "direct" })).toBe(false);
  });
  it("频道联系人覆盖里的旧回复方式和工具权限在改动时被清掉，群聊保留工具权限", () => {
    const draft = createQqSceneSettings();
    draft.guild.contacts.s = { enabled: true, boardIds: ["101"], replyMode: "direct", toolAccess: "manage" };
    patchQqContactOverride(draft, "guild", "s", { responseGuidance: "解答" });
    expect(draft.guild.contacts.s).toEqual({ enabled: true, boardIds: ["101"], responseGuidance: "解答" });
    draft.guild.contacts.t = { replyMode: "direct", toolAccess: "off" };
    expect(applyQqBatch("a", "guild", items, ["t"], draft, { enabled: true })).toBe(true);
    expect(draft.guild.contacts.t).toEqual({ enabled: true });
    draft.private.contacts.dm = { allowSendFiles: true, replyMode: "direct", toolAccess: "read" };
    patchQqContactOverride(draft, "private", "dm", { enabled: false });
    expect(draft.private.contacts.dm).toEqual({ allowSendFiles: true, enabled: false });
    draft.group.contacts.g = { replyMode: "direct", toolAccess: "read", activationMode: "mention" };
    patchQqContactOverride(draft, "group", "g", { enabled: true });
    expect(draft.group.contacts.g).toEqual({ replyMode: "direct", toolAccess: "read", activationMode: "mention", enabled: true });
  });
  it("按真实类型和本地机器人区分联系人，不把子频道或未知类型当成私聊", () => {
    expect(items.filter((item) => belongsToScene(item, "a", "guild")).map((item) => item.id)).toEqual(["s", "t"]);
    expect(belongsToScene(contact("board", "channel"), "a", "private")).toBe(false);
    expect(belongsToScene({ ...items[0], platform: "onebot_v11" }, "a", "private")).toBe(false);
    expect(qqEnabled(items[0])).toBe(true);
    expect(qqEnabled({ ...items[0], allowReceive: false })).toBe(false);
    expect(qqEnabled(items[0], { enabled: false })).toBe(false);
  });
  it("跨类或跨机器人批量拒绝全部修改；只允许对应场景字段", () => {
    const draft = createQqSceneSettings();
    for (const id of ["g", "b", "dm", "missing"]) expect(applyQqBatch("a", "guild", items, ["s", id], draft, { enabled: true })).toBe(false);
    for (const patch of [{ everyThreadBoardIds: ["123"] }, { boardIds: ["123"] }, { toolAccess: "manage" as const }, { allowSendFiles: true }, { activationMode: "always" }]) {
      expect(applyQqBatch("a", "guild", items, ["s"], draft, patch)).toBe(false);
    }
    expect(draft).toEqual(createQqSceneSettings());
  });
  it("频道粘贴保留各自授权与子频道，自动绑定的人格不进入模板", () => {
    const draft = createQqSceneSettings();
    draft.guild.contacts.t = { boardIds: ["201"], toolAccess: "off", enabled: false, agentId: "old" };
    const clipboard = copyQqPreferences("guild", items[2], { boardIds: ["202"], everyThreadBoardIds: ["202"], enabled: true, toolAccess: "manage", responseGuidance: "公示" });
    expect(canApplyQqPreferences(clipboard, "a", "group", items)).toBe(false);
    expect(canApplyQqPreferences(clipboard, "b", "guild", items)).toBe(false);
    expect(canApplyQqPreferences(clipboard, "a", "guild", items)).toBe(true);
    expect(applyQqBatch("a", "guild", items, ["t"], draft, clipboard.patch)).toBe(true);
    expect(draft.guild.contacts.t).toEqual({ boardIds: ["201"], enabled: false, agentId: "", responseGuidance: "公示" });
  });
  it("群模板只快照偏好，不让关键词在对象之间共用数组", () => {
    const group = contact("g2", "group");
    const draft = createQqSceneSettings();
    const input = { activationMode: "keyword", activationKeywords: ["求助"], responseStrategy: "smart_judge", allowSendFiles: true };
    const clipboard = copyQqPreferences("group", items[1], input);
    input.activationKeywords.push("不传");
    expect(applyQqBatch("a", "group", [...items, group], ["g", "g2"], draft, clipboard.patch)).toBe(true);
    draft.group.contacts.g.activationKeywords?.push("仅本群");
    expect(draft.group.contacts.g2.activationKeywords).toEqual(["求助"]);
    expect(draft.group.contacts.g2.allowSendFiles).toBeUndefined();
  });
  it("抬高权限上限不自动授予管理权，降级立刻反映有效权限", () => {
    expect(effectiveAccess("manage")).toBe("read");
    expect(effectiveAccess("manage", "off")).toBe("off");
    expect(effectiveAccess("read", "manage")).toBe("read");
    expect(effectiveAccess("off", "read")).toBe("off");
    expect(effectiveAccess("manage", "manage")).toBe("manage");
  });
  it("保留各类草稿，保存并回读只发布一个场景", async () => {
    const current = ref(robot("a"));
    const persist = vi.fn(() => true);
    const editor = useQqSceneDrafts(current, persist);
    editor.draft.value.private.agentId = "p";
    editor.draft.value.group.behavior.patienceSeconds = 45;
    editor.draft.value.guild.contacts.s = { enabled: true, boardIds: ["101"], everyThreadBoardIds: ["101"] };
    editor.draft.value.guild.contacts.other = { enabled: false };
    expect(persist).not.toHaveBeenCalled();
    expect(await editor.save(["guild"])).toBe(true);
    expect(editor.dirty.value).toEqual(["private", "group"]);
    const reload = useQqSceneDrafts(current, persist);
    expect(reload.draft.value.guild).toEqual(editor.draft.value.guild);
    expect(reload.draft.value.private.agentId).toBe("");
    expect(reload.draft.value.group).toEqual(createQqSceneSettings().group);
    current.value = robot("b");
    await nextTick();
    expect(editor.dirty.value).toEqual([]);
  });
  it("异步保存成功后即使切走也不回滚已落盘的场景，新的机器人仍保有自己的配置", async () => {
    const current = ref(robot("a"));
    const first = current.value;
    const editor = useQqSceneDrafts(current, () => true);
    editor.draft.value.guild.contacts.s = { agentId: "owner" };
    const pending = editor.save(["guild"]);
    current.value = robot("b");
    await pending;
    await nextTick();
    expect(first.qqScenes?.guild.contacts.s.agentId).toBe("owner");
    expect(editor.draft.value.guild.contacts.s).toBeUndefined();
    expect(editor.saved.value.guild.contacts.s).toBeUndefined();
  });
  it("保存失败时还原配置，不丢草稿；保存期间继续编辑仍显示未保存", async () => {
    const current = ref(robot("a"));
    let succeed = false;
    const editor = useQqSceneDrafts(current, () => succeed);
    editor.draft.value.group.responseGuidance = "A";
    expect(await editor.save(["group"])).toBe(false);
    expect(current.value.qqScenes?.group.responseGuidance).toBe("");
    expect(editor.draft.value.group.responseGuidance).toBe("A");
    succeed = true;
    const pending = editor.save(["group"]);
    editor.draft.value.group.responseGuidance = "B";
    expect(await pending).toBe(true);
    expect(current.value.qqScenes?.group.responseGuidance).toBe("A");
    expect(editor.dirty.value).toEqual(["group"]);
  });
});
