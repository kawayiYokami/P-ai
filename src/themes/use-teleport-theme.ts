import { computed, onBeforeUnmount, onMounted, ref } from "vue";

function readDocumentTheme(): string {
  return typeof document === "undefined" ? "" : document.documentElement.getAttribute("data-theme") || "";
}

function readPaiTheme(): string {
  return typeof document === "undefined" ? "" : document.documentElement.getAttribute("data-pai-theme") || "";
}

/**
 * Teleport 到 body 的浮层要挂的 `data-theme`。
 *
 * 平时跟根节点的 data-theme 走（浮层脱离文档流后没有祖先主题变量可继承）；
 * 皮肤主题激活时（根节点有 data-pai-theme）返回 undefined —— 让浮层直接继承根节点的
 * 皮肤变量，否则自带一套预设 data-theme 会在浮层上重新声明 base 变量，把皮肤盖掉。
 */
export function useTeleportTheme(explicitTheme?: () => string | undefined) {
  const documentTheme = ref(readDocumentTheme());
  const paiTheme = ref(readPaiTheme());
  let observer: MutationObserver | null = null;

  onMounted(() => {
    observer = new MutationObserver(() => {
      documentTheme.value = readDocumentTheme();
      paiTheme.value = readPaiTheme();
    });
    observer.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["data-theme", "data-pai-theme"],
    });
  });

  onBeforeUnmount(() => {
    observer?.disconnect();
    observer = null;
  });

  return computed<string | undefined>(() => {
    // 皮肤优先于任何预设主题名：调用方传来的 theme 是 daisyUI 预设 id（如 dark），
    // 皮肤激活时挂上它会把根节点的皮肤变量整套盖回预设。
    if (paiTheme.value) return undefined;
    const fromProp = String(explicitTheme?.() || "").trim();
    if (fromProp) return fromProp;
    return documentTheme.value || "light";
  });
}
