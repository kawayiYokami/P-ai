import { isDesktopTauriHost } from "../../../services/tauri-api";

/** 手机 UA 的显式标记；只认设备自报，不靠触控点或屏幕尺寸反推。 */
const MOBILE_USER_AGENT_PATTERN = /iPhone|iPod|Windows Phone|Android.*Mobile|Mobile Safari|Mobi|Opera Mini|IEMobile/i;

type NavigatorWithUaData = Navigator & {
  userAgentData?: {
    mobile?: boolean;
  };
};

/**
 * 按设备判定是否手机，桌面/平板一律返回 false。
 * 只读取 UA 与 UA-CH 的 mobile 标记，用户主动改写或模拟 UA 时按其声明结果生效。
 * 桌面 Tauri 宿主（含触摸屏电脑）不进入手机模式。
 */
export function isMobileDevice(): boolean {
  if (typeof navigator === "undefined") return false;
  if (isDesktopTauriHost()) return false;

  const userAgent = String(navigator.userAgent || "");
  // iPad 旧版 UA 也带 Mobile 段，先按平板排除
  if (/iPad/i.test(userAgent)) return false;
  if (MOBILE_USER_AGENT_PATTERN.test(userAgent)) return true;

  const uaData = (navigator as NavigatorWithUaData).userAgentData;
  return uaData?.mobile === true;
}
