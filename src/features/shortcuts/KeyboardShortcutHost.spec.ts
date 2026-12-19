// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from "vitest";
import { createApp, h, nextTick } from "vue";
import { i18n } from "../../i18n";
import KeyboardShortcutHost from "./KeyboardShortcutHost.vue";

let cleanup: (() => void) | null = null;

afterEach(() => {
  cleanup?.();
  cleanup = null;
  document.body.innerHTML = "";
});

describe("KeyboardShortcutHost", () => {
  it("opens the shortcut cheat sheet with Ctrl+/ and closes on Esc", async () => {
    const mount = document.createElement("div");
    document.body.appendChild(mount);
    const app = createApp({ render: () => h(KeyboardShortcutHost) });
    app.use(i18n);
    app.mount(mount);
    cleanup = () => app.unmount();

    window.dispatchEvent(new KeyboardEvent("keydown", {
      key: "/",
      code: "Slash",
      ctrlKey: true,
      bubbles: true,
      cancelable: true,
    }));
    await nextTick();
    const dialog = document.querySelector("[role='dialog']");
    expect(dialog).not.toBeNull();
    expect(dialog?.textContent || "").toContain(i18n.global.t("shortcuts.help.title"));

    window.dispatchEvent(new KeyboardEvent("keydown", {
      key: "Escape",
      code: "Escape",
      bubbles: true,
      cancelable: true,
    }));
    await nextTick();
    expect(document.querySelector("[role='dialog']")).toBeNull();
  });
});
