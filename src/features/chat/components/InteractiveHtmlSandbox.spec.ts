// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, nextTick } from "vue";
import InteractiveHtmlSandbox from "./InteractiveHtmlSandbox.vue";

vi.setConfig({ testTimeout: 30000 });

const mounted: Array<{ unmount: () => void }> = [];

afterEach(() => {
  while (mounted.length > 0) {
    mounted.pop()?.unmount();
  }
  document.documentElement.removeAttribute("data-theme");
  document.documentElement.style.removeProperty("--color-base-content");
});

async function mountSandbox(props: { code: string; themeMode?: "light" | "dark" }) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const app = createApp(InteractiveHtmlSandbox, props);
  app.mount(container);
  await nextTick();
  const handle = {
    container,
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
  mounted.push(handle);
  return handle;
}

describe("InteractiveHtmlSandbox", () => {
  it("injects dark theme color-scheme and --text-primary when themeMode is dark", async () => {
    document.documentElement.style.setProperty("--color-base-content", "#f0f2f5");
    const view = await mountSandbox({
      code: "<div>demo</div>",
      themeMode: "dark",
    });

    const iframe = view.container.querySelector("iframe");
    expect(iframe).not.toBeNull();
    expect((iframe as HTMLIFrameElement).style.colorScheme).toBe("dark");
    const srcdoc = iframe?.getAttribute("srcdoc") || "";
    expect(srcdoc).toContain("--text-primary: #f0f2f5;");
    expect(srcdoc).toContain(":root, html, body { color-scheme: dark; }");
  });

  it("derives theme from document data-theme when themeMode prop is omitted", async () => {
    document.documentElement.setAttribute("data-theme", "dark");
    document.documentElement.style.setProperty("--color-base-content", "#ffffff");
    const view = await mountSandbox({
      code: "<div>demo</div>",
    });

    const iframe = view.container.querySelector("iframe");
    expect((iframe as HTMLIFrameElement).style.colorScheme).toBe("dark");
    const srcdoc = iframe?.getAttribute("srcdoc") || "";
    expect(srcdoc).toContain("--text-primary: #ffffff;");
  });
});
