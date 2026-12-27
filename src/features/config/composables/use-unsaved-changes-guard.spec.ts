import { describe, expect, it, vi } from "vitest";
import { createUnsavedChangesGuard } from "./use-unsaved-changes-guard";

vi.mock("vue-i18n", () => ({
  useI18n: () => ({
    t: (key: string) => key,
  }),
}));

describe("useUnsavedChangesGuard", () => {
  it("无 dirty checker 时应直接允许离开且不打开弹窗", async () => {
    const guard = createUnsavedChangesGuard();

    const result = await guard.confirmLeaveIfDirty();

    expect(result).toBe(true);
    expect(guard.dialogOpen.value).toBe(false);
  });

  it("checker 为 dirty 时应打开弹窗，用户点击取消时返回 false", async () => {
    const guard = createUnsavedChangesGuard();
    guard.registerDirtyChecker("test-1", {
      isDirty: () => true,
    });

    const leavePromise = guard.confirmLeaveIfDirty();
    expect(guard.dialogOpen.value).toBe(true);

    guard.handleCancel();
    const result = await leavePromise;

    expect(result).toBe(false);
    expect(guard.dialogOpen.value).toBe(false);
  });

  it("用户点击放弃修改时应触发 onDiscard 并返回 true", async () => {
    const guard = createUnsavedChangesGuard();
    const onDiscard = vi.fn();
    guard.registerDirtyChecker("test-2", {
      isDirty: () => true,
      onDiscard,
    });

    const leavePromise = guard.confirmLeaveIfDirty();
    expect(guard.dialogOpen.value).toBe(true);

    await guard.handleDiscard();
    const result = await leavePromise;

    expect(result).toBe(true);
    expect(onDiscard).toHaveBeenCalledTimes(1);
    expect(guard.dialogOpen.value).toBe(false);
  });

  it("用户点击保存并离开时应触发 onSave 并返回 true", async () => {
    const guard = createUnsavedChangesGuard();
    const onSave = vi.fn().mockResolvedValue(true);
    guard.registerDirtyChecker("test-3", {
      isDirty: () => true,
      onSave,
    });

    const leavePromise = guard.confirmLeaveIfDirty();
    expect(guard.dialogOptions.value.canSaveAndLeave).toBe(true);

    await guard.handleSaveAndLeave();
    const result = await leavePromise;

    expect(result).toBe(true);
    expect(onSave).toHaveBeenCalledTimes(1);
    expect(guard.dialogOpen.value).toBe(false);
  });

  it("保存失败（onSave 返回 false）时不应关闭弹窗且不 resolve 离开", async () => {
    const guard = createUnsavedChangesGuard();
    const onSave = vi.fn().mockResolvedValue(false);
    guard.registerDirtyChecker("test-4", {
      isDirty: () => true,
      onSave,
    });

    void guard.confirmLeaveIfDirty();
    await guard.handleSaveAndLeave();

    expect(onSave).toHaveBeenCalledTimes(1);
    expect(guard.dialogOpen.value).toBe(true);

    // 后续用户点击取消
    guard.handleCancel();
    expect(guard.dialogOpen.value).toBe(false);
  });

  it("注销 checker 后不再触发拦截", async () => {
    const guard = createUnsavedChangesGuard();
    const unregister = guard.registerDirtyChecker("test-5", {
      isDirty: () => true,
    });

    expect(guard.hasDirtyState()).toBe(true);
    unregister();
    expect(guard.hasDirtyState()).toBe(false);

    const result = await guard.confirmLeaveIfDirty();
    expect(result).toBe(true);
    expect(guard.dialogOpen.value).toBe(false);
  });

  it("弹窗已打开时重复调用 confirmLeaveIfDirty 复用同一 Promise", async () => {
    const guard = createUnsavedChangesGuard();
    guard.registerDirtyChecker("test-6", {
      isDirty: () => true,
    });

    const first = guard.confirmLeaveIfDirty();
    const second = guard.confirmLeaveIfDirty({
      title: "should-be-ignored",
    });

    expect(first).toBe(second);
    expect(guard.dialogOptions.value.title).not.toBe("should-be-ignored");

    guard.handleCancel();
    await expect(first).resolves.toBe(false);
    await expect(second).resolves.toBe(false);
  });

  it("priority 决定保存顺序：高优先级先存，随后把剩下脏的也存掉", async () => {
    const guard = createUnsavedChangesGuard();
    const lowSave = vi.fn().mockResolvedValue(true);
    const highSave = vi.fn().mockResolvedValue(true);
    // 先注册低优先级（模拟 global-config），再注册高优先级（模拟 api-provider）
    guard.registerDirtyChecker("global", {
      isDirty: () => true,
      priority: 0,
      onSave: lowSave,
    });
    guard.registerDirtyChecker("api-provider", {
      isDirty: () => true,
      priority: 10,
      onSave: highSave,
    });

    const leavePromise = guard.confirmLeaveIfDirty();
    await guard.handleSaveAndLeave();
    await leavePromise;

    expect(highSave).toHaveBeenCalledTimes(1);
    expect(lowSave).toHaveBeenCalledTimes(1);
    expect(highSave.mock.invocationCallOrder[0]).toBeLessThan(
      lowSave.mock.invocationCallOrder[0],
    );
  });

  it("dev 模式下应把 checker 给出的字段清单带进弹窗", async () => {
    const guard = createUnsavedChangesGuard();
    guard.registerDirtyChecker("test-detail", {
      isDirty: () => true,
      describeDirty: () => [
        { path: "apiProviders[p1].apiKeys", before: "***", after: "***" },
        { path: "webAccessPort", before: "8429", after: "8500" },
      ],
    });

    void guard.confirmLeaveIfDirty();

    expect(guard.dialogOptions.value.dirtyDetails).toEqual([
      { path: "apiProviders[p1].apiKeys", before: "***", after: "***" },
      { path: "webAccessPort", before: "8429", after: "8500" },
    ]);

    guard.handleCancel();
  });

  it("checker 不提供清单或清单为空时，弹窗里不出现 dirtyDetails", async () => {
    const guard = createUnsavedChangesGuard();
    guard.registerDirtyChecker("test-no-detail", {
      isDirty: () => true,
    });

    void guard.confirmLeaveIfDirty();
    expect(guard.dialogOptions.value.dirtyDetails).toBeUndefined();
    guard.handleCancel();

    const emptyGuard = createUnsavedChangesGuard();
    emptyGuard.registerDirtyChecker("test-empty-detail", {
      isDirty: () => true,
      describeDirty: () => [],
    });
    void emptyGuard.confirmLeaveIfDirty();
    expect(emptyGuard.dialogOptions.value.dirtyDetails).toBeUndefined();
    emptyGuard.handleCancel();
  });

  it("明细计算抛错时弹窗照常打开，脏判定不受影响", async () => {
    const guard = createUnsavedChangesGuard();
    guard.registerDirtyChecker("test-broken-detail", {
      isDirty: () => true,
      describeDirty: () => {
        throw new Error("diff failed");
      },
    });

    void guard.confirmLeaveIfDirty();

    expect(guard.dialogOpen.value).toBe(true);
    expect(guard.dialogOptions.value.dirtyDetails).toBeUndefined();

    guard.handleCancel();
  });

  it("保存并离开要把所有脏 checker 都存掉，不能只存被选中的那个", async () => {
    const guard = createUnsavedChangesGuard();
    const saveHigh = vi.fn().mockResolvedValue(true);
    const saveLow = vi.fn().mockResolvedValue(true);
    // 低优先级先注册，高优先级后注册：弹窗会选中高优先级那个。
    guard.registerDirtyChecker("channel-draft", {
      isDirty: () => true,
      onSave: saveLow,
    });
    guard.registerDirtyChecker("contact-draft", {
      isDirty: () => true,
      priority: 10,
      onSave: saveHigh,
    });

    const leavePromise = guard.confirmLeaveIfDirty();
    await guard.handleSaveAndLeave();

    expect(await leavePromise).toBe(true);
    expect(saveHigh).toHaveBeenCalledTimes(1);
    expect(saveLow).toHaveBeenCalledTimes(1);
  });

  it("任一份草稿保存失败时留在弹窗上，并给出失败提示", async () => {
    const guard = createUnsavedChangesGuard();
    guard.registerDirtyChecker("channel-draft", {
      isDirty: () => true,
      onSave: vi.fn().mockResolvedValue(false),
    });
    guard.registerDirtyChecker("contact-draft", {
      isDirty: () => true,
      priority: 10,
      onSave: vi.fn().mockResolvedValue(true),
    });

    let left: boolean | null = null;
    void guard.confirmLeaveIfDirty().then((value) => {
      left = value;
    });
    await guard.handleSaveAndLeave();

    expect(guard.dialogOpen.value).toBe(true);
    expect(guard.saveErrorText.value).toBe("config.unsavedConfirm.saveFailed");
    expect(left).toBeNull();

    guard.handleCancel();
  });
});

