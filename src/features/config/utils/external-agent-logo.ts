/**
 * 外部智能体的品牌图标。
 *
 * 图标是各家 CLI 自己的品牌标记，内置成前端静态资源，三端同一份。
 * （早先后端从可执行文件里抠图标，非 Windows 端取不到、三端观感也对不齐，那条链已退役。）
 *
 * 命名口径：文件名就是「产品键」，与 `backend` 不是一个东西——`backend` 是适配器名，
 * 同一份适配器理论上可以挂多个产品，只有 `program` 能区分它们。所以解析顺序
 * 是「先 program、后 backend」：program 认得出产品，backend 只在它本身就是产品键时兜底。
 */
const logoModules = import.meta.glob("../../../assets/external-agent-logos/*.svg", {
  eager: true,
  import: "default",
  query: "?url",
}) as Record<string, string>;

/** 覆盖清单。加一家就在这里加一个键，并放一个同名 svg。 */
export const EXTERNAL_AGENT_LOGO_KEYS = [
  "claude",
  "codex",
  "opencode",
  "qoder",
  "agy",
  "pi",
  "dsh",
  "codebuddy",
  "kimi",
  "kiro",
  "trae",
  "devin",
] as const;

export type ExternalAgentLogoKey = (typeof EXTERNAL_AGENT_LOGO_KEYS)[number];

/**
 * 单色标记：这几份 SVG 里一行 `fill` 都没有，浏览器按默认黑色渲染。
 * 深色主题下黑色图标会沉进底色，调用方要按这个标记做反相。
 */
const MONOCHROME_KEYS: ReadonlySet<string> = new Set([
  "claude",
  "codex",
  "opencode",
  "kimi",
  "trae",
  "devin",
]);

/**
 * `program` 与产品键不同名的那几个。能直接同名的不要往这里加。
 *
 * 这张表对 `program` 和 `backend` 都生效：`traecli` 两头都是它，产品键却是 `trae`。
 */
const LOGO_KEY_BY_PROGRAM: Record<string, ExternalAgentLogoKey> = {
  qodercli: "qoder",
  "kiro-cli": "kiro",
  traecli: "trae",
};

/**
 * 还没有官方 svg 的那几家：`grok` 官网只给 `.ico` 位图，simple-icons 上没有它自己的标记
 * （只有 X 的，那是另一家的标识，不能顶用）。文件补上时把它移进 `EXTERNAL_AGENT_LOGO_KEYS`，
 * spec 里那条「待补清单」会先红一次，提醒两处一起改。
 */
export const EXTERNAL_AGENT_LOGO_PENDING_KEYS = ["grok", "copilot", "muse"] as const;

const DEFAULT_VARIANT_SUFFIX = "";
const ON_DARK_VARIANT_SUFFIX = "-on-dark";

const logoUrlByKey: Record<string, string> = {};
/** 深色槽位用的白版：只有单色标记需要，从同一份 glob 里按 `-on-dark` 后缀分出来。 */
const logoUrlOnDarkByKey: Record<string, string> = {};

for (const [path, url] of Object.entries(logoModules)) {
  const name = fileNameOf(path);
  if (name.endsWith(ON_DARK_VARIANT_SUFFIX)) {
    logoUrlOnDarkByKey[name.slice(0, -ON_DARK_VARIANT_SUFFIX.length)] = url;
  } else {
    logoUrlByKey[name] = url;
  }
}

function fileNameOf(path: string) {
  const name = path.split("/").pop() || "";
  return name.replace(/\.svg$/i, "");
}

function knownLogoKey(value: string): ExternalAgentLogoKey | null {
  if (!value) return null;
  return (EXTERNAL_AGENT_LOGO_KEYS as readonly string[]).includes(value)
    ? (value as ExternalAgentLogoKey)
    : null;
}

/** 别名表里查一次再当键认：可执行名与产品键不同名的那几家走这条。 */
function aliasedLogoKey(value: string): ExternalAgentLogoKey | null {
  if (!value) return null;
  return knownLogoKey(LOGO_KEY_BY_PROGRAM[value] || "");
}

/** 可执行文件名归一：去掉目录、后缀，转小写。扫描结果给的是 `program`，人格里也可能存绝对路径。 */
function normalizeProgramName(program: string) {
  const lowered = String(program || "").trim().toLowerCase();
  if (!lowered) return "";
  const base = lowered.split(/[\\/]/).pop() || "";
  return base.replace(/\.(exe|cmd|bat|ps1)$/, "");
}

export type ExternalAgentLogo = {
  key: ExternalAgentLogoKey;
  url: string;
  /** 单色标记：深色主题下需要反相才看得见 */
  monochrome: boolean;
};

export type ExternalAgentLogoInput = {
  backend?: string | null;
  program?: string | null;
  /**
   * 放在什么底上。默认是卡片那种随主题变的底；`on-dark` 是固定的深色槽位
   * （会话头像的底色就是 `--color-neutral`，三套主题下都深）。
   * 只有单色标记有两种版本，其余品牌一版通用。
   */
  variant?: "default" | "on-dark";
};

/**
 * 解析一份品牌图标；认不出来返回 null（调用方退回通用图标，不要拿 PAI 的 logo 顶替）。
 *
 * `backend` 排在 `program` 后面是刻意的：`backend = "acp"` 底下挂着三家产品，
 * 先看 backend 会把它们并成同一个图标。
 */
export function resolveExternalAgentLogo(input: ExternalAgentLogoInput): ExternalAgentLogo | null {
  const program = normalizeProgramName(String(input.program ?? ""));
  const backend = String(input.backend ?? "").trim().toLowerCase();
  const key =
    knownLogoKey(program) ||
    aliasedLogoKey(program) ||
    aliasedLogoKey(backend) ||
    knownLogoKey(backend);
  if (!key) return null;
  const monochrome = MONOCHROME_KEYS.has(key);
  const url = (input.variant === "on-dark" ? logoUrlOnDarkByKey[key] : "") || logoUrlByKey[key] || "";
  if (!url) return null;
  // 白版本来就是给深色底用的，不再需要调用方反相。
  return { key, url, monochrome: monochrome && input.variant !== "on-dark" };
}

/** 只要 url 的调用方用这个：取不到返回空串。 */
export function externalAgentLogoUrl(input: ExternalAgentLogoInput): string {
  return resolveExternalAgentLogo(input)?.url ?? "";
}
