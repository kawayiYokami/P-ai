/**
 * 学者（scholar）主题的专属交互层。
 *
 * 通用主题状态（当前主题 id、明暗两态、减少动效开关、持久化）由
 * `src/themes/use-pai-theme.ts` 统一管理；这里只负责「学者主题激活时才该发生的事」：
 * 鼠标划过按钮时记录光斑落点、点击时溅出一枚星火。
 *
 * 约定：本模块不读主题状态，只按 activate / deactivate 生命周期挂载与卸载；
 * 是否收敛动效只看系统「减少动态效果」设置，主题层不再有自己的静音开关。
 */
const TARGET_SELECTOR = "button,.btn,summary,.menu a,[role=button],[role=tab],[role=menuitem]";
const SKIP_SELECTOR =
  ":disabled,[aria-disabled=true],.btn-disabled,[inert],.modal-backdrop,.drawer-overlay,[data-pai-theme-skip]";
/** 这些按钮点了不该溅星火：报错/警告按钮、评审侧栏、弹窗动作、主题自己的星钥按钮。 */
const MUTED_SELECTOR = ".btn-error,.btn-warning,.text-error,[data-pai-theme-key],.modal-action,[data-pai-theme-review]";
const FLARE_CLASS = "pai-theme-flare";
const MAX_FLARES_PER_HOST = 4;
const FLARE_LIFETIME_MS = 520;

type FlareHost = Document | HTMLElement;

let activeRoot: HTMLElement | null = null;
let systemPrefersReducedMotion: MediaQueryList | null = null;

/** 只跟随系统的「减少动态效果」设置：主题层不再提供自己的静音开关。 */
function isQuiet(): boolean {
  if (!activeRoot) return true;
  return systemPrefersReducedMotion?.matches === true;
}

function resolveControl(event: Event): HTMLElement | null {
  const target = event.target instanceof Element ? event.target.closest<HTMLElement>(TARGET_SELECTOR) : null;
  if (!target) return null;
  if (target.closest(SKIP_SELECTOR)) return null;
  return target;
}

function onPointerMove(event: PointerEvent): void {
  if (isQuiet() || event.pointerType !== "mouse") return;
  const control = resolveControl(event);
  if (!control?.matches(".btn")) return;
  const rect = control.getBoundingClientRect();
  control.style.setProperty("--hx", `${Math.round(event.clientX - rect.left)}px`);
  control.style.setProperty("--hy", `${Math.round(event.clientY - rect.top)}px`);
}

function onPointerLeave(event: PointerEvent): void {
  const control = event.target instanceof Element ? event.target.closest<HTMLElement>(".btn") : null;
  control?.style.removeProperty("--hx");
  control?.style.removeProperty("--hy");
}

function spawnFlare(event: MouseEvent, control: HTMLElement): void {
  const rect = control.getBoundingClientRect();
  const strong = control.matches(".btn-primary,.pai-theme-send,.btn-success");
  const host: FlareHost = control.closest("dialog[open]") ?? document.body;
  if (host.querySelectorAll(`:scope > .${FLARE_CLASS}`).length >= MAX_FLARES_PER_HOST) return;

  const flare = document.createElement("span");
  flare.className = FLARE_CLASS;
  flare.setAttribute("aria-hidden", "true");
  flare.style.left = `${event.detail ? event.clientX : rect.left + rect.width / 2}px`;
  flare.style.top = `${event.detail ? event.clientY : rect.top + rect.height / 2}px`;

  const count = strong ? 7 : 3;
  for (let index = 0; index < count; index += 1) {
    const star = document.createElement("i");
    const angle = (index * 2 * Math.PI) / count - 0.7;
    const length = (strong ? 31 : 15) + 6 * (index % 2);
    star.style.setProperty("--dx", `${Math.cos(angle) * length}px`);
    star.style.setProperty("--dy", `${Math.sin(angle) * length}px`);
    flare.append(star);
  }
  host.append(flare);
  setTimeout(() => flare.remove(), FLARE_LIFETIME_MS);
}

function onClick(event: MouseEvent): void {
  if (isQuiet() || !event.isTrusted || event.button !== 0) return;
  const control = resolveControl(event);
  if (!control || control.closest(MUTED_SELECTOR)) return;
  spawnFlare(event, control);
}

function dropLingeringFlares(): void {
  document.querySelectorAll(`.${FLARE_CLASS}`).forEach((flare) => flare.remove());
}

/** 挂上学者主题的交互监听。重复调用只保留一份。 */
export function activateScholarEffects(root: HTMLElement): void {
  deactivateScholarEffects();
  activeRoot = root;
  if (typeof window.matchMedia === "function") {
    systemPrefersReducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
    systemPrefersReducedMotion.addEventListener("change", onMotionPreferenceChange);
  }
  document.addEventListener("pointermove", onPointerMove, { passive: true });
  document.addEventListener("pointerout", onPointerLeave, { passive: true });
  document.addEventListener("click", onClick, { capture: true, passive: true });
  if (isQuiet()) dropLingeringFlares();
}
/** 卸掉学者主题的交互监听，并清掉残留的星火元素。 */
export function deactivateScholarEffects(): void {
  document.removeEventListener("pointermove", onPointerMove);
  document.removeEventListener("pointerout", onPointerLeave);
  document.removeEventListener("click", onClick, { capture: true });
  systemPrefersReducedMotion?.removeEventListener("change", onMotionPreferenceChange);
  systemPrefersReducedMotion = null;
  activeRoot = null;
  dropLingeringFlares();
}

function onMotionPreferenceChange(): void {
  if (isQuiet()) dropLingeringFlares();
}
