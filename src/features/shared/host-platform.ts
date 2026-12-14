import { isDesktopTauriHost } from "../../services/tauri-api";

/**
 * 桌面宿主是否为使用系统窗口控件的 macOS。
 *
 * macOS 版的窗口标题栏交给系统绘制（`src-tauri/tauri.macos.conf.json` 里的
 * `titleBarStyle: "Overlay"` + `decorations: true`），关闭/最小化/全屏三颗交通灯
 * 由 AppKit 提供，前端不再渲染自绘的 Windows 式按钮，标题栏左侧要为它们让位。
 * Web 与 VS Code 侧边栏宿主一律走自绘路径。
 */
export function usesMacWindowChrome(): boolean {
  if (!isDesktopTauriHost()) return false;
  if (typeof navigator === "undefined") return false;
  return /Mac|iPhone|iPad|iPod/i.test(String(navigator.platform || ""));
}
