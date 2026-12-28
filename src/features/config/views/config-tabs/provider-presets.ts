import type { ApiRequestFormat } from "../../../../types/app";

export type ProviderPresetKind = "vendor" | "relay" | "local" | "remote";

export type ProviderPreset = {
  id: string;
  /** 图标键：对应 src/assets/provider-presets 下的文件名（无扩展名），命名与喜鹊 presets.go 一致 */
  icon: string;
  name: string;
  kind: ProviderPresetKind;
  requestFormat: ApiRequestFormat;
  baseUrl: string;
  aliases?: string[];
  /** 端点需要用户替换或补充时展示的说明 */
  note?: string;
};

// 与 Magpie internal/provider/presets.go 保持同步，手动维护。
// 不包含 Magpie 的自动登录订阅（Claude / ChatGPT / GitHub Copilot / Gemini Code Assist / Antigravity），
// 以及仅用于路由分组的 Decision API。Codex 订阅由 PAI 自己支持，因此保留。
export const PROVIDER_PRESETS: ProviderPreset[] = [
  { id: "codex", icon: "codex-color", name: "OpenAI Codex", kind: "vendor", requestFormat: "codex", baseUrl: "https://chatgpt.com/backend-api/codex", aliases: ["Codex 订阅", "ChatGPT", "OpenAI 订阅"] },
  { id: "anthropic", icon: "claude-color", name: "Anthropic", kind: "vendor", requestFormat: "anthropic", baseUrl: "https://api.anthropic.com", aliases: ["Claude"] },
  { id: "openai", icon: "openai", name: "OpenAI", kind: "vendor", requestFormat: "openai", baseUrl: "https://api.openai.com/v1", aliases: ["GPT"] },
  { id: "google", icon: "gemini-color", name: "Google Gemini", kind: "vendor", requestFormat: "gemini", baseUrl: "https://generativelanguage.googleapis.com", aliases: ["Gemini", "谷歌"] },
  { id: "vertex", icon: "vertexai-color", name: "Google Vertex AI", kind: "vendor", requestFormat: "vertex", baseUrl: "https://aiplatform.googleapis.com", aliases: ["Vertex AI", "谷歌云"] },
  { id: "deepseek", icon: "deepseek-color", name: "DeepSeek", kind: "vendor", requestFormat: "deepseek", baseUrl: "https://api.deepseek.com/v1", aliases: ["深度求索"] },
  { id: "xai", icon: "xai", name: "xAI", kind: "vendor", requestFormat: "xai", baseUrl: "https://api.x.ai/v1", aliases: ["Grok"] },
  { id: "meta", icon: "meta-color", name: "Meta Model API", kind: "vendor", requestFormat: "openai", baseUrl: "https://api.meta.ai/v1", aliases: ["Meta", "Llama"] },
  { id: "moonshot", icon: "kimi", name: "Kimi", kind: "vendor", requestFormat: "moonshot", baseUrl: "https://api.moonshot.ai/v1", aliases: ["Moonshot", "月之暗面"] },
  { id: "moonshot-cn", icon: "kimi", name: "Kimi (China)", kind: "vendor", requestFormat: "moonshot", baseUrl: "https://api.moonshot.cn/v1", aliases: ["Moonshot", "月之暗面", "Kimi 中国"] },
  { id: "kimi-code", icon: "kimi", name: "Kimi Code", kind: "vendor", requestFormat: "moonshot", baseUrl: "https://api.kimi.ai/coding/v1", aliases: ["Kimi 编程"] },
  { id: "kimi-code-cn", icon: "kimi", name: "Kimi Code (China)", kind: "vendor", requestFormat: "moonshot", baseUrl: "https://api.kimi.com/coding/v1", aliases: ["Kimi 编程", "Kimi Code 中国"] },
  { id: "zhipu", icon: "zhipu-color", name: "Zhipu GLM", kind: "vendor", requestFormat: "bigmodel", baseUrl: "https://open.bigmodel.cn/api/paas/v4", aliases: ["智谱", "GLM", "BigModel"] },
  { id: "zai", icon: "zai", name: "Z.ai", kind: "vendor", requestFormat: "zai", baseUrl: "https://api.z.ai/api/paas/v4", aliases: ["智谱", "GLM"] },
  { id: "minimax", icon: "minimax-color", name: "MiniMax", kind: "vendor", requestFormat: "minimax", baseUrl: "https://api.minimax.io/anthropic/v1" },
  { id: "minimax-cn", icon: "minimax-color", name: "MiniMax (China)", kind: "vendor", requestFormat: "minimax", baseUrl: "https://api.minimaxi.com/anthropic/v1", aliases: ["MiniMax 中国"] },
  { id: "stepfun", icon: "stepfun", name: "StepFun", kind: "vendor", requestFormat: "openai", baseUrl: "https://api.stepfun.ai/step_plan/v1", aliases: ["阶跃星辰"] },
  { id: "stepfun-cn", icon: "stepfun", name: "StepFun (China)", kind: "vendor", requestFormat: "openai", baseUrl: "https://api.stepfun.com/step_plan/v1", aliases: ["阶跃星辰", "StepFun 中国"] },
  { id: "xiaomi", icon: "mimocode", name: "Xiaomi MiMo", kind: "vendor", requestFormat: "mimo", baseUrl: "https://token-plan-cn.xiaomimimo.com/v1", aliases: ["MiMo", "小米"] },
  { id: "longcat", icon: "longcat", name: "LongCat", kind: "vendor", requestFormat: "openai", baseUrl: "https://api.longcat.chat/openai/v1", aliases: ["美团", "LongCat"] },
  { id: "teleai", icon: "teleai-color", name: "TeleAI", kind: "vendor", requestFormat: "openai", baseUrl: "https://api-maas.teleai.com.cn/v1", aliases: ["星辰MaaS", "中国电信"] },
  { id: "baidu-qianfan", icon: "baiducloud-color", name: "Baidu Qianfan", kind: "vendor", requestFormat: "baidu", baseUrl: "https://qianfan.baidubce.com/v2/tokenplan/personal", aliases: ["百度千帆", "千帆"] },
  { id: "tencent-cloud", icon: "tencentcloud-color", name: "Tencent Cloud", kind: "vendor", requestFormat: "openai", baseUrl: "https://tokenhub.tencentmaas.com/plan/v3", aliases: ["腾讯云", "TokenHub"] },
  { id: "huaweicloud", icon: "huaweicloud-color", name: "Huawei Cloud MaaS", kind: "vendor", requestFormat: "openai", baseUrl: "https://api.modelarts-maas.com/plan/v2", aliases: ["华为云", "ModelArts"] },
  { id: "volcengine", icon: "volcengine-color", name: "Volcengine Ark", kind: "vendor", requestFormat: "openai", baseUrl: "https://ark.cn-beijing.volces.com/api/coding/v3", aliases: ["火山方舟", "火山引擎"] },
  { id: "qwen", icon: "qwen-color", name: "Qwen", kind: "vendor", requestFormat: "aliyun", baseUrl: "https://dashscope-intl.aliyuncs.com/compatible-mode/v1", aliases: ["通义千问", "千问", "DashScope"] },
  { id: "qwen-cn", icon: "qwen-color", name: "Qwen (China)", kind: "vendor", requestFormat: "aliyun", baseUrl: "https://dashscope.aliyuncs.com/compatible-mode/v1", aliases: ["通义千问", "千问", "百炼", "DashScope"] },
  { id: "qwen-token-plan", icon: "qwen-color", name: "Qwen Token Plan", kind: "vendor", requestFormat: "openai", baseUrl: "https://token-plan.maas.qianwenaiapi.com/compatible-mode/v1", aliases: ["千问", "通义千问"] },
  { id: "bailian-token-plan", icon: "bailian-color", name: "Bailian Token Plan", kind: "vendor", requestFormat: "aliyun", baseUrl: "https://token-plan.cn-beijing.maas.aliyuncs.com/compatible-mode/v1", aliases: ["百炼"] },
  { id: "alibaba-token-plan", icon: "bailian-color", name: "Alibaba Cloud Token Plan", kind: "vendor", requestFormat: "aliyun", baseUrl: "https://token-plan.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1", aliases: ["阿里云", "百炼"] },
  { id: "qwencloud-token-plan", icon: "qwen-color", name: "Qwen Cloud Token Plan", kind: "vendor", requestFormat: "openai", baseUrl: "https://token-plan.maas.qwencloudapi.com/compatible-mode/v1", aliases: ["千问", "通义千问"] },
  { id: "qwencloud", icon: "qwen-color", name: "Qwen Cloud", kind: "vendor", requestFormat: "openai", baseUrl: "https://ap-southeast-1.maas.qwencloudapi.com/compatible-mode/v1", aliases: ["千问", "通义千问"] },
  { id: "sensenova", icon: "sensenova-color", name: "SenseNova", kind: "vendor", requestFormat: "openai", baseUrl: "https://token.sensenova.cn/v1", aliases: ["商汤", "日日新", "SenseTime"] },
  { id: "mistral", icon: "mistral-color", name: "Mistral", kind: "vendor", requestFormat: "openai", baseUrl: "https://api.mistral.ai/v1" },
  { id: "voyage", icon: "voyage-color", name: "Voyage AI", kind: "vendor", requestFormat: "openai_embedding", baseUrl: "https://api.voyageai.com/v1", aliases: ["Voyage", "Embedding", "Rerank"] },
  { id: "groq", icon: "groq", name: "Groq", kind: "vendor", requestFormat: "groq", baseUrl: "https://api.groq.com/openai/v1" },
  { id: "bedrock", icon: "bedrock-color", name: "Amazon Bedrock", kind: "vendor", requestFormat: "bedrock_api", baseUrl: "https://bedrock-runtime.us-east-1.amazonaws.com", aliases: ["AWS", "Bedrock"] },
  { id: "bedrock-mantle", icon: "bedrock-color", name: "Amazon Bedrock (Mantle)", kind: "vendor", requestFormat: "openai", baseUrl: "https://bedrock-mantle.us-east-1.api.aws/v1", aliases: ["AWS", "Bedrock", "Mantle"] },
  { id: "azure", icon: "azure-color", name: "Azure OpenAI", kind: "vendor", requestFormat: "openai", baseUrl: "https://<resource>.openai.azure.com/openai/v1", aliases: ["Azure", "微软"], note: "把 <resource> 替换为你的 Azure 资源名" },
  { id: "ollama-cloud", icon: "ollama", name: "Ollama Cloud", kind: "vendor", requestFormat: "openai", baseUrl: "https://ollama.com/v1", aliases: ["Ollama"] },
  { id: "nous", icon: "nousresearch", name: "Nous Portal", kind: "vendor", requestFormat: "openai", baseUrl: "https://inference-api.nousresearch.com/v1", aliases: ["Nous", "Hermes"] },
  { id: "perplexity", icon: "perplexity-color", name: "Perplexity", kind: "vendor", requestFormat: "openai", baseUrl: "https://api.perplexity.ai/orchestrator/v1" },

  { id: "openrouter", icon: "openrouter", name: "OpenRouter", kind: "relay", requestFormat: "openai", baseUrl: "https://openrouter.ai/api/v1" },
  { id: "vercel", icon: "vercel", name: "Vercel AI Gateway", kind: "relay", requestFormat: "openai", baseUrl: "https://ai-gateway.vercel.sh/v1", aliases: ["Vercel"] },
  { id: "gmicloud", icon: "gmicloud", name: "GMI Cloud", kind: "relay", requestFormat: "openai", baseUrl: "https://api.gmi-serving.com/v1", aliases: ["GMI"] },
  { id: "nebius", icon: "nebius", name: "Nebius Token Factory", kind: "relay", requestFormat: "nebius", baseUrl: "https://api.tokenfactory.nebius.com/v1", aliases: ["Nebius"] },
  { id: "synthetic", icon: "synthetic", name: "Synthetic", kind: "relay", requestFormat: "openai", baseUrl: "https://api.synthetic.new/openai/v1" },
  { id: "aiand", icon: "aiand", name: "ai&", kind: "relay", requestFormat: "openai", baseUrl: "https://api.aiand.com/v1", aliases: ["aiand"] },
  { id: "opencode-go", icon: "opencode", name: "OpenCode Go", kind: "relay", requestFormat: "opencode_go", baseUrl: "https://opencode.ai/inference/go/openai/v1", aliases: ["OpenCode"] },
  { id: "clinepass", icon: "cline", name: "ClinePass", kind: "relay", requestFormat: "openai", baseUrl: "https://api.cline.bot/api/v1", aliases: ["Cline"] },
  { id: "opencode-zen", icon: "opencode", name: "OpenCode Zen", kind: "relay", requestFormat: "openai", baseUrl: "https://opencode.ai/zen/v1", aliases: ["OpenCode"] },
  { id: "kilo", icon: "kilo", name: "Kilo Gateway", kind: "relay", requestFormat: "openai", baseUrl: "https://api.kilo.ai/api/openrouter", aliases: ["Kilo"] },
  { id: "commandcode", icon: "commandcode", name: "Command Code", kind: "relay", requestFormat: "openai", baseUrl: "https://api.commandcode.ai/provider/v1" },
  { id: "together", icon: "together-color", name: "Together AI", kind: "relay", requestFormat: "together", baseUrl: "https://api.together.xyz/v1", aliases: ["Together"] },
  { id: "fireworks", icon: "fireworks-color", name: "Fireworks", kind: "relay", requestFormat: "fireworks", baseUrl: "https://api.fireworks.ai/inference/v1" },
  { id: "fireworks-nexus", icon: "fireworks-color", name: "Fireworks Nexus", kind: "relay", requestFormat: "fireworks", baseUrl: "https://api.fireworks.ai/inference/v1", aliases: ["Nexus"] },
  { id: "siliconflow", icon: "siliconcloud-color", name: "SiliconFlow", kind: "relay", requestFormat: "openai", baseUrl: "https://api.siliconflow.cn/v1", aliases: ["硅基流动"] },
  { id: "nvidia", icon: "nvidia-color", name: "NVIDIA NIM", kind: "relay", requestFormat: "openai", baseUrl: "https://integrate.api.nvidia.com/v1", aliases: ["NVIDIA", "英伟达"] },
  { id: "modelscope", icon: "modelscope-color", name: "ModelScope", kind: "relay", requestFormat: "openai", baseUrl: "https://api-inference.modelscope.cn/v1", aliases: ["魔搭"] },
  { id: "aihubmix", icon: "aihubmix-color", name: "AiHubMix", kind: "relay", requestFormat: "openai", baseUrl: "https://aihubmix.com/v1" },
  { id: "pipellm", icon: "pipellm-color", name: "PipeLLM", kind: "relay", requestFormat: "openai", baseUrl: "https://api.pipellm.ai/openai/v1" },
  { id: "302ai", icon: "ai302-color", name: "302.AI", kind: "relay", requestFormat: "openai", baseUrl: "https://api.302.ai/v1" },
  { id: "cherryin", icon: "cherryin-color", name: "CherryIN", kind: "relay", requestFormat: "openai", baseUrl: "https://open.cherryin.ai/v1" },
  { id: "yylx", icon: "yylx", name: "鱼鱼连线", kind: "relay", requestFormat: "openai", baseUrl: "https://app.yylx.io/v1", aliases: ["yylx"] },
  { id: "aigocode", icon: "aigocode", name: "AIGoCode", kind: "relay", requestFormat: "openai", baseUrl: "https://api.aigocode.dev/v1" },
  { id: "packyapi", icon: "packyapi", name: "PackyAPI", kind: "relay", requestFormat: "openai", baseUrl: "https://cf.api.fan/v1", aliases: ["PackyCode"] },
  { id: "cloudflare", icon: "cloudflare-color", name: "Cloudflare Workers AI", kind: "relay", requestFormat: "openai", baseUrl: "https://api.cloudflare.com/client/v4/accounts/{account_id}/ai/v1", aliases: ["Cloudflare"], note: "把 {account_id} 替换为你的账号 ID" },

  { id: "ollama", icon: "ollama", name: "Ollama", kind: "local", requestFormat: "ollama", baseUrl: "http://localhost:11434", aliases: ["本机"] },
  { id: "lmstudio", icon: "lmstudio", name: "LM Studio", kind: "local", requestFormat: "openai", baseUrl: "http://localhost:1234/v1", aliases: ["本机"] },
  { id: "omlx", icon: "omlx", name: "oMLX", kind: "local", requestFormat: "openai", baseUrl: "http://localhost:8000/v1", aliases: ["本机"] },
  { id: "gpustack", icon: "gpustack", name: "GPUStack", kind: "local", requestFormat: "openai", baseUrl: "http://localhost/v1", aliases: ["本机"] },
  { id: "mlx-serve", icon: "mlx-serve", name: "MLX-Serve", kind: "local", requestFormat: "openai", baseUrl: "http://localhost:11234/v1", aliases: ["本机"] },
  { id: "llamacpp", icon: "llamacpp", name: "llama.cpp", kind: "local", requestFormat: "openai", baseUrl: "http://localhost:9931/v1", aliases: ["本机", "llama"] },
  { id: "strata", icon: "strata", name: "Strata", kind: "local", requestFormat: "openai", baseUrl: "http://localhost:8080/v1", aliases: ["本机"] },
  { id: "magnitude", icon: "magnitude", name: "Magnitude", kind: "local", requestFormat: "openai", baseUrl: "http://localhost:10100/inference/v1", aliases: ["本机"] },

  { id: "remote-magpie", icon: "magpie", name: "Remote magpie", kind: "remote", requestFormat: "openai", baseUrl: "http://192.168.1.20:3425/v1", aliases: ["远程", "喜鹊", "magpie"], note: "把地址替换为对方 Magpie 的局域网地址" },
];

const GENERIC_REQUEST_FORMATS = new Set([
  "",
  "auto",
  "openai",
  "openai_responses",
  "openai_stt",
  "openai_tts",
  "openai_embedding",
  "openai_rerank",
]);

function extractHostAndPort(rawUrl: string): { host: string; port: string } | null {
  const trimmed = String(rawUrl || "").trim();
  if (!trimmed) return null;
  // 处理预设或用户填入的占位符 URL（如 https://<resource>.openai.azure.com/openai/v1）
  const normalized = /^https?:\/\//i.test(trimmed) ? trimmed : `https://${trimmed}`;
  try {
    const parsed = new URL(normalized.replace(/[<>]/g, "").replace(/[{}]/g, ""));
    return {
      host: parsed.hostname.toLowerCase(),
      port: parsed.port || "",
    };
  } catch {
    return null;
  }
}

function isLocalHost(host: string): boolean {
  return host === "localhost" || host === "127.0.0.1" || host === "::1";
}

function matchByBaseUrl(baseUrl: string): ProviderPreset | null {
  const target = extractHostAndPort(baseUrl);
  if (!target?.host) return null;
  if (target.host.endsWith(".openai.azure.com")) {
    return PROVIDER_PRESETS.find((preset) => preset.id === "azure") ?? null;
  }
  if (target.host === "api.cloudflare.com") {
    return PROVIDER_PRESETS.find((preset) => preset.id === "cloudflare") ?? null;
  }
  if (isLocalHost(target.host)) {
    if (!target.port) return null;
    return PROVIDER_PRESETS.find((preset) => {
      if (preset.kind !== "local" && preset.kind !== "remote") return false;
      const presetTarget = extractHostAndPort(preset.baseUrl);
      return presetTarget?.port === target.port;
    }) ?? null;
  }
  return PROVIDER_PRESETS.find((preset) => {
    const presetTarget = extractHostAndPort(preset.baseUrl);
    if (!presetTarget?.host || isLocalHost(presetTarget.host)) return false;
    return presetTarget.host === target.host;
  }) ?? null;
}

function matchByName(name: string): ProviderPreset | null {
  const normalized = String(name || "").trim().toLowerCase();
  if (!normalized) return null;
  for (const preset of PROVIDER_PRESETS) {
    const candidates = [preset.id, preset.name, ...(preset.aliases ?? [])];
    if (candidates.some((item) => item.trim().toLowerCase() === normalized)) {
      return preset;
    }
  }
  // 常见场景：用户会在自定义名称里加后缀（如 "Magpie 办公室"、"商汤 日日新"）
  for (const preset of PROVIDER_PRESETS) {
    const candidates = [preset.id, preset.name, ...(preset.aliases ?? [])];
    if (candidates.some((item) => {
      const key = item.trim().toLowerCase();
      return key.length >= 2 && normalized.includes(key);
    })) {
      return preset;
    }
  }
  return null;
}

/**
 * 为已保存的供应商匹配预设图标键（对应 src/assets/provider-presets 下的文件名，无扩展名）。
 * 优先级：baseUrl 域名/本机端口 → 专属协议（requestFormat）→ 名称精确匹配 → OpenAI 通用协议兜底。
 */
export function matchProviderPresetIcon(input: {
  name?: string;
  baseUrl?: string;
  requestFormat?: string;
}): string | null {
  const byUrl = matchByBaseUrl(input.baseUrl || "");
  if (byUrl) return byUrl.icon;

  // 图像生成 providerType 直接匹配预设 id（如 sensenova / codex / xai / gemini）
  const format = String(input.requestFormat || "").trim().toLowerCase();
  if (format && !GENERIC_REQUEST_FORMATS.has(format)) {
    const byId = PROVIDER_PRESETS.find((preset) => preset.id.toLowerCase() === format);
    if (byId) return byId.icon;
    const byFormat = PROVIDER_PRESETS.find(
      (preset) => String(preset.requestFormat).toLowerCase() === format,
    );
    if (byFormat) return byFormat.icon;
  }

  const byName = matchByName(input.name || "");
  if (byName) return byName.icon;

  if (format.startsWith("openai")) return "openai";
  return null;
}
