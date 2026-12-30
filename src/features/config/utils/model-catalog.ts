import { invokeTauri } from "../../../services/tauri-api";
import type { ApiRequestFormat } from "../../../types/app";
import { AUTO_CONTEXT_WINDOW_TOKENS } from "./draft-model-groups";
import { buildModelCapability, type ModelCapabilitySnapshot } from "./model-capability";

type FetchModelMetadataResult = {
  found: boolean;
  fuzzyMatch?: boolean | null;
  providerName?: string | null;
  providerApi?: string | null;
  matchedModelId?: string | null;
  contextWindowTokens?: number | null;
  maxOutputTokens?: number | null;
  enableImage?: boolean | null;
  enableVideo?: boolean | null;
  enableTools?: boolean | null;
  enableAudio?: boolean | null;
  reasoning?: boolean | null;
  reasoningEffortOptions?: string[] | null;
  documentationUrl?: string | null;
};
/** 从模型元数据识别出、要写进生成模型定义的能力。 */
export type ModelRecommendation = {
  enableImage?: boolean;
  enableAudio?: boolean;
  enableVideo?: boolean;
  enableTools?: boolean;
  contextWindowTokens?: number;
};

type Source = { baseUrl: string; requestFormat: ApiRequestFormat };
type CatalogRequest = Source & {
  apiKey: string;
  providerId: string | null;
  loginProvider?: string;
  codexAuthMode: string;
  codexLocalAuthPath: string;
};
export type ModelMetadata = ModelCapabilitySnapshot & { metadataFound: boolean };
export type ModelCatalog = { names: string[]; metadata: Map<string, ModelMetadata> };
export type ModelRefreshOptions = {
  silent?: boolean;
  onModels?: (catalog: ModelCatalog) => void;
  onFinish?: () => void;
};

export function recommendedContextWindow(max = AUTO_CONTEXT_WINDOW_TOKENS) {
  return Math.max(16_000, Math.min(AUTO_CONTEXT_WINDOW_TOKENS, Math.round(max)));
}

export function modelRecommendation(metadata: ModelMetadata): ModelRecommendation {
  const result: ModelRecommendation = {};
  if (!metadata.metadataFound) return result;
  for (const key of ["enableImage", "enableAudio", "enableVideo", "enableTools"] as const) {
    if (typeof metadata[key] === "boolean") result[key] = metadata[key];
  }
  if (metadata.contextWindowMax !== undefined) result.contextWindowTokens = recommendedContextWindow(metadata.contextWindowMax);
  return result;
}

export async function fetchModelMetadata({ requestFormat, baseUrl }: Source, model: string): Promise<ModelMetadata> {
  const data = await invokeTauri<FetchModelMetadataResult>("fetch_model_metadata", {
    input: { requestFormat, baseUrl, model },
  });
  if (!data?.found) return { metadataFound: false, ...buildModelCapability({ metadataFound: false }) };
  return {
    metadataFound: true,
    fuzzyMatch: data.fuzzyMatch === true,
    providerName: data.providerName?.trim() || undefined,
    providerApi: data.providerApi?.trim() || undefined,
    ...buildModelCapability({ ...data, metadataFound: true, contextWindowTokens: data.contextWindowTokens ?? undefined }),
  };
}

export async function loadModelMetadata(source: Source, names: string[]) {
  const metadata = new Map<string, ModelMetadata>();
  const queue = names.values();
  const worker = async () => {
    for (const model of queue) {
      try {
        metadata.set(model, await fetchModelMetadata(source, model));
      } catch (error) {
        console.warn("[API] 获取模型元数据失败:", model, error);
      }
    }
  };
  await Promise.all(Array.from({ length: Math.min(6, names.length) }, worker));
  return metadata;
}

// 刷新候选后再识别能力，此时后端已更新模型元数据缓存。
export async function refreshModelCatalog(input: CatalogRequest, mode: "names" | "full" = "full"): Promise<ModelCatalog> {
  const models = await invokeTauri<string[]>("refresh_models", { input });
  const names = [...new Set((models ?? []).map((name) => String(name || "").trim()).filter(Boolean))];
  const metadata = mode === "full" ? await loadModelMetadata(input, names) : new Map<string, ModelMetadata>();
  return { names, metadata };
}
