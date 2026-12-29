// @vitest-environment happy-dom
import { describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick } from "vue";
import { i18n } from "../../../../i18n";

const skillList = vi.hoisted(() => ({
  skills: [
    {
      name: "mhydps",
      description: "desc",
      content: "# 标题",
      path: "/skills/mhydps/SKILL.md",
      additionalFiles: [
        { name: "bosses.json", relativePath: "data/bosses.json", sizeBytes: 100 },
        { name: "api.js", relativePath: "src/api.js", sizeBytes: 200 },
        { name: "uid.js", relativePath: "src/uid.js", sizeBytes: 300 },
        { name: "mhydps.js", relativePath: "scripts/mhydps.js", sizeBytes: 50 },
      ],
    },
  ],
  errors: [],
}));

vi.mock("../../../../services/tauri-api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../../services/tauri-api")>();
  return {
    ...actual,
    invokeTauri: vi.fn(async () => skillList),
    getTransportCapabilities: () => ({ localFileSystem: true }),
    onTransportNotification: vi.fn(() => () => {}),
  };
});

import SkillTab from "./SkillTab.vue";

async function settle() {
  await nextTick();
  await new Promise((resolve) => setTimeout(resolve, 0));
  await nextTick();
}

// 详情页走 <Transition mode="out-in">，点开技能后正文要等过渡结束才出现，这里轮询等它
async function waitFor<T>(read: () => T, ready: (value: T) => boolean): Promise<T> {
  let value = read();
  for (let attempt = 0; attempt < 40; attempt += 1) {
    if (ready(value)) return value;
    await settle();
    value = read();
  }
  return value;
}

async function mountSkillList() {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const app = createApp({ render: () => h(SkillTab) });
  app.use(i18n);
  app.mount(container);

  const skillCard = await waitFor(
    () => Array.from(container.querySelectorAll<HTMLElement>("[role=button]"))
      .find((element) => (element.textContent || "").includes("mhydps")),
    (element) => Boolean(element),
  );
  expect(skillCard, "技能列表里应有 mhydps").toBeTruthy();

  return { container, app, skillCard: skillCard! };
}

async function mountSkillDetail() {
  const { container, app, skillCard } = await mountSkillList();
  skillCard.click();

  await waitFor(
    () => container.querySelectorAll(".pai-theme-config").length,
    (count) => count === 3,
  );

  return { container, app };
}

function fileRowKeys(container: HTMLElement): string[] {
  return Array.from(container.querySelectorAll<HTMLElement>("[data-skill-file-row]"))
    .map((element) => element.dataset.skillFileRow || "");
}

describe("SkillTab 详情页", () => {
  it("正文与附加文件合在一张卡里：选项卡在卡内顶部，一条分割线接附件树", async () => {
    const { container, app } = await mountSkillDetail();

    // 详情页只有两块：上面是「技能信息」分组，下面那张是正文 + 附加文件
    const cards = Array.from(container.querySelectorAll<HTMLElement>(".h-manual > *"));
    const metaCard = cards[0];
    const mergedCard = cards[1];
    expect(metaCard.querySelector(":scope > header h3")!.textContent).toContain(i18n.global.t("config.skill.metadata"));

    // 卡片都要 min-w-0，否则长代码行会把网格列撑出容器
    expect(metaCard.classList.contains("min-w-0")).toBe(true);
    expect(mergedCard.classList.contains("min-w-0")).toBe(true);
    expect(mergedCard.classList.contains("h-body")).toBe(true);

    // 选项卡与复制按钮都在卡片框内，不占外置标题行
    expect(mergedCard.querySelector(":scope > header")).toBeNull();
    const slotHost = mergedCard.firstElementChild!;
    const topRow = slotHost.firstElementChild!;
    expect(Array.from(topRow.children)).toHaveLength(2);
    expect(topRow.children[0].querySelector("[data-pai-segment-item]")).toBeTruthy();
    expect(topRow.children[1].tagName.toLowerCase()).toBe("button");

    // 附件树在正文下方，中间一条分割线
    expect(mergedCard.querySelectorAll('[data-skill-file-row="dir:data"]')).toHaveLength(1);
    const dividerIndex = Array.from(slotHost.children)
      .findIndex((element) => element.classList.contains("border-t"));
    expect(dividerIndex).toBeGreaterThan(-1);
    expect(slotHost.children[dividerIndex + 1].querySelector('[data-skill-file-row="dir:data"]')).toBeTruthy();

    app.unmount();
    container.remove();
  });

  it("附加文件按目录层级成树，目录默认收起，点开才露子文件，文件行只留「查看」", async () => {
    const { container, app } = await mountSkillDetail();

    expect(fileRowKeys(container)).toEqual(["dir:data", "dir:scripts", "dir:src"]);

    // 展开 data 目录：子文件出现在它紧下方，其余目录照旧收起
    container.querySelector<HTMLElement>('[data-skill-file-row="dir:data"] button')!.click();
    await waitFor(() => fileRowKeys(container).length, (count) => count === 4);
    expect(fileRowKeys(container)).toEqual(["dir:data", "file:bosses.json", "dir:scripts", "dir:src"]);

    // 文件行不再留复制按钮，只剩查看
    const fileRow = container.querySelector<HTMLElement>('[data-skill-file-row="file:bosses.json"]');
    const actionButtons = Array.from(fileRow!.querySelectorAll("button"));
    expect(actionButtons).toHaveLength(1);
    expect(actionButtons[0].textContent).toContain(i18n.global.t("config.skill.viewFile"));

    // 再点一次收起，回到只剩三个目录
    container.querySelector<HTMLElement>('[data-skill-file-row="dir:data"] button')!.click();
    await waitFor(() => fileRowKeys(container).length, (count) => count === 3);
    expect(fileRowKeys(container)).toEqual(["dir:data", "dir:scripts", "dir:src"]);

    app.unmount();
    container.remove();
  });

  it("「已加载 N 个 SKILL」只在列表页出现，进详情页不带过去", async () => {
    const { container, app, skillCard } = await mountSkillList();
    const loadedCount = i18n.global.t("config.skill.loadedCount", { count: 1 });

    expect(container.textContent).toContain(loadedCount);

    skillCard.click();
    await waitFor(
      () => container.querySelectorAll(".pai-theme-config").length,
      (count) => count === 3,
    );
    expect(container.textContent).not.toContain(loadedCount);

    app.unmount();
    container.remove();
  });
});
