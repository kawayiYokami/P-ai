import { computed, type Ref } from "vue";
import type { AppConfig, PersonaProfile } from "../../../types/app";
import { buildPersonasSnapshotJson as buildPersonasSnapshotJsonValue } from "./use-chat-window-message-helpers";

type UseChatConfigUiDerivedStateOptions = {
  config: AppConfig;
  apiModelOptions: Ref<Record<string, string[]>>;
  modelRefreshOkFlags: Ref<Record<string, boolean>>;
  selectedApiConfig: Ref<{ id?: string; requestFormat?: string } | null>;
  personas: Ref<PersonaProfile[]>;
  lastSavedConfigJson: Ref<string>;
  lastSavedPersonasJson: Ref<string>;
  buildConfigSnapshotJson: () => string;
  t: (key: string) => string;
};

export function useChatConfigUiDerivedState(options: UseChatConfigUiDerivedStateOptions) {
  const selectedModelOptions = computed(() => {
    const id = String(options.selectedApiConfig.value?.id || "").trim();
    if (!id) return [];
    const fromApiOptions = options.apiModelOptions.value[id] ?? [];
    const [providerId] = id.split("::");
    const provider = options.config.apiProviders.find((p) => p.id === providerId);
    const fromCache = Array.isArray(provider?.cachedModelOptions) ? provider.cachedModelOptions : [];
    return Array.from(new Set([...fromApiOptions, ...fromCache].map((item) => String(item || "").trim()).filter(Boolean)));
  });
  const selectedModelRefreshOk = computed(() => {
    const id = String(options.selectedApiConfig.value?.id || "").trim();
    if (!id) return false;
    const fromCache = selectedModelOptions.value.length > 0;
    return fromCache;
  });
  const baseUrlReference = computed(() => {
    const format = options.selectedApiConfig.value?.requestFormat ?? "openai";
    if (format === "gemini") return "https://generativelanguage.googleapis.com";
    if (format === "gemini_embedding") return "https://generativelanguage.googleapis.com";
    if (format === "anthropic") return "https://api.anthropic.com";
    if (format === "openai_tts") return "https://api.openai.com/v1/audio/speech";
    if (format === "openai_stt") return "https://api.openai.com/v1";
    if (format === "mimo_asr") return "https://api.xiaomimimo.com/v1";
    if (format === "openai_embedding") return "https://api.openai.com/v1";
    if (format === "openai_rerank") return "https://api.openai.com/v1";
    return "https://api.openai.com/v1";
  });
  const defaultCreateConversationAgentId = computed(() => "default-agent");
  const configDirty = computed(() => options.buildConfigSnapshotJson() !== options.lastSavedConfigJson.value);
  const personaDirty = computed(() => buildPersonasSnapshotJsonValue(options.personas.value) !== options.lastSavedPersonasJson.value);

  return {
    selectedModelOptions,
    selectedModelRefreshOk,
    baseUrlReference,
    defaultCreateConversationAgentId,
    configDirty,
    personaDirty,
  };
}
