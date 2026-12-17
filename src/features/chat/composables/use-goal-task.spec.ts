import { beforeEach, describe, expect, it, vi } from "vitest";
import { ref } from "vue";
import { invokeTauri } from "../../../services/tauri-api";
import { useGoalTask } from "./use-goal-task";

vi.mock("../../../services/tauri-api", () => ({
  invokeTauri: vi.fn(),
}));

const invokeMock = vi.mocked(invokeTauri);

function createGoalTask() {
  return useGoalTask({
    t: (key) => key,
    currentConversationId: ref("conv-1"),
    setStatus: vi.fn(),
  });
}

beforeEach(() => {
  invokeMock.mockReset();
});

describe("use-goal-task", () => {
  it("goal.create 回执不带 objective 时，仍用提交的目标正文填充当前目标", async () => {
    invokeMock.mockResolvedValue({
      conversationId: "conv-1",
      goal: {
        goalId: "goal-1",
        status: "active",
        startedAt: "2026-12-17T19:53:00+08:00",
      },
    });
    const goal = createGoalTask();

    await goal.startGoalTaskWithObjective("把目标正文完整显示在菜单里");

    expect(goal.activeGoalTask.value?.goal).toBe("把目标正文完整显示在菜单里");
    expect(goal.chatGoalActive.value).toBe(true);
  });

  it("从旧弹窗保存目标时同样能保留目标正文", async () => {
    invokeMock.mockResolvedValue({
      conversationId: "conv-1",
      goal: {
        goalId: "goal-2",
        status: "active",
        startedAt: "2026-12-17T19:53:00+08:00",
      },
    });
    const goal = createGoalTask();

    await goal.saveGoalTask({
      durationHours: 24,
      goal: "从弹窗提交的目标",
      why: "",
      todo: "请自行判断",
    });

    expect(goal.activeGoalTask.value?.goal).toBe("从弹窗提交的目标");
  });
});
