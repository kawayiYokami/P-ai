export type ApiRequestFormat =
  | "auto"
  | "openai"
  | "deepseek"
  | "deepseek/kimi"
  | "openai_responses"
  | "codex"
  | "gemini"
  | "anthropic"
  | "fireworks"
  | "together"
  | "groq"
  | "mimo"
  | "minimax"
  | "moonshot"
  | "nebius"
  | "xai"
  | "zai"
  | "bigmodel"
  | "aliyun"
  | "baidu"
  | "cohere"
  | "ollama"
  | "ollama_cloud"
  | "vertex"
  | "github_copilot"
  | "opencode_go"
  | "bedrock_api"
  | "openai_tts"
  | "openai_stt"
  | "mimo_asr"
  | "openai_embedding"
  | "openai_rerank"
  | "gemini_embedding";

export type CodexAuthMode = "read_local" | "managed_oauth" | "custom_url";

export type CodexAuthStatus = {
  providerId: string;
  authMode: CodexAuthMode;
  authenticated: boolean;
  status: string;
  message: string;
  email: string;
  accountId: string;
  accessTokenPreview: string;
  localAuthPath: string;
  managedAuthPath: string;
  expiresAt: string;
};

export type CodexRateLimitWindow = {
  usedPercent: number;
  windowDurationMins?: number | null;
  resetsAt?: number | null;
};

export type CodexCreditsSnapshot = {
  hasCredits: boolean;
  unlimited: boolean;
  balance?: string | null;
};

export type CodexRateLimitSnapshot = {
  limitId: string;
  limitName: string;
  primary?: CodexRateLimitWindow | null;
  secondary?: CodexRateLimitWindow | null;
  credits?: CodexCreditsSnapshot | null;
  planType: string;
  rateLimitReachedType: string;
};

export type CodexRateLimitQueryResult = {
  usageUrl: string;
  preferredSnapshot?: CodexRateLimitSnapshot | null;
  snapshots: CodexRateLimitSnapshot[];
  rateLimitResetCreditCount: number;
};

export type CodexConsumeRateLimitResetCreditResult = { outcome: string };

export type ApiToolItem = {
  id: string;
  command: string;
  args: string[];
  enabled: boolean;
  values: Record<string, unknown>;
};

export type ApiConfigItem = {
  id: string;
  name: string;
  requestFormat: ApiRequestFormat;
  allowConcurrentRequests?: boolean;
  maxConcurrentRequests?: number | null;
  enableText: boolean;
  enableImage: boolean;
  enableAudio: boolean;
  enableVideo?: boolean;
  enableTools: boolean;
  baseUrl: string;
  loginProvider?: string;
  apiKey: string;
  codexAuthMode?: CodexAuthMode;
  codexLocalAuthPath?: string;
  codexCustomUrl?: string;
  codexCustomApiKey?: string;
  codexOriginator?: string;
  codexResidencyRequirement?: string;
  model: string;
  displayName?: string;
  /** 端点绑定的思考等级：每条端点对应模型 reasoningEfforts 里的一个值。 */
  reasoningEffort?: string;
  temperature: number;
  customTemperatureEnabled?: boolean;
  contextWindowTokens: number;
  customMaxOutputTokensEnabled?: boolean;
  maxOutputTokens?: number;
};

export type ApiModelConfigItem = {
  /** 模型名即身份：配置里也拿它做键，不再有单独的 id。 */
  model: string;
  displayName?: string;
  deprecated?: boolean;
  enableImage: boolean;
  enableAudio?: boolean;
  enableVideo?: boolean;
  enableTools: boolean;
  /** 这条模型配置支持的思考等级列表。 */
  reasoningEfforts?: string[];
  temperature: number;
  customTemperatureEnabled?: boolean;
  contextWindowTokens: number;
  customMaxOutputTokensEnabled?: boolean;
  maxOutputTokens?: number;
};

export type ApiProviderConfigItem = {
  id: string;
  name: string;
  deprecated?: boolean;
  requestFormat: ApiRequestFormat;
  allowConcurrentRequests?: boolean;
  maxConcurrentRequests?: number | null;
  enableText: boolean;
  enableImage: boolean;
  enableAudio: boolean;
  enableVideo?: boolean;
  enableTools: boolean;
  baseUrl: string;
  loginProvider?: "" | "grok";
  codexAuthMode?: CodexAuthMode;
  codexLocalAuthPath?: string;
  codexCustomUrl?: string;
  codexCustomApiKey?: string;
  codexOriginator?: string;
  codexResidencyRequirement?: string;
  apiKeys: string[];
  keyCursor?: number;
  cachedModelOptions: string[];
  models: ApiModelConfigItem[];
  failureRetryCount?: number;
  /** 客户端 User-Agent 预设 id；空值表示沿用默认 P-ai。 */
  clientUserAgent?: string | null;
};

export type ClientUserAgentPreset = {
  id: string;
  name: string;
  headers: Array<[string, string]>;
};

export type ImageGenerationProviderKind = "comfyui" | "codex" | "openai" | "xai" | "seedream" | "gemini" | "sensenova";

export type ImageGenerationModelConfigItem = {
  name: string;
  model: string;
  enabled: boolean;
  deprecated?: boolean;
  defaultSize?: string;
  defaultAspectRatio?: string;
  defaultQuality?: string;
};

export type ComfyUiNodeInputMapping = {
  nodeIds: string[];
  inputKey: string;
};

export type ComfyUiWorkflowMapping = {
  prompt: ComfyUiNodeInputMapping;
  negativePrompt: ComfyUiNodeInputMapping;
  model: ComfyUiNodeInputMapping;
  width: ComfyUiNodeInputMapping;
  height: ComfyUiNodeInputMapping;
  seed: ComfyUiNodeInputMapping;
  steps: ComfyUiNodeInputMapping;
  inputImage: ComfyUiNodeInputMapping;
  maskImage: ComfyUiNodeInputMapping;
  outputNodeIds: string[];
};

export type ImageGenerationProviderConfigItem = {
  id: string;
  name: string;
  providerType: ImageGenerationProviderKind;
  enabled: boolean;
  deprecated?: boolean;
  baseUrl: string;
  apiKeys: string[];
  codexApiProviderId?: string;
  keyCursor?: number;
  timeoutSeconds: number;
  watermark: boolean;
  models: ImageGenerationModelConfigItem[];
  comfyuiWorkflowJson: string;
  comfyuiMapping: ComfyUiWorkflowMapping;
};

export type ImageGenerationModelOption = {
  id: string;
  providerId: string;
  providerName: string;
  providerType: ImageGenerationProviderKind;
  modelId: string;
  model: string;
  name: string;
  label: string;
};

export type GeneratedImageAsset = {
  relativePath: string;
  remoteUrl?: string;
  markdown: string;
  mime: string;
  width: number;
  height: number;
  revisedPrompt?: string;
};

export type ImageGenerationResult = {
  providerId: string;
  providerName: string;
  providerType: ImageGenerationProviderKind;
  modelId: string;
  model: string;
  images: GeneratedImageAsset[];
  providerText?: string;
};

export type ShellWorkspaceLevel = "system" | "main" | "secondary";

/** 本地会话：审批 / 完全；远程会话：只读 / 完全。两套权限档互不越界。 */
export type ShellWorkspaceAccess = "approval" | "read_only" | "full_access";
export type ShellWorkMode = "directory" | "worktree";
/** 兼容旧数据的读写宽松类型，迁移后均归一为新枚举 */
export type LegacyShellWorkMode = ShellWorkMode | "isolated_worktree" | "independent_worktree";
export type LegacyShellWorkspaceAccess = ShellWorkspaceAccess;
export type GithubUpdateMethod = "auto" | "direct" | "proxy";

export type ShellWorkspace = {
  id: string;
  name: string;
  path: string;
  level: ShellWorkspaceLevel;
  access: ShellWorkspaceAccess;
  builtIn?: boolean;
};

export type ChatShellWorkspaceState = {
  sessionId: string;
  workspaceName: string;
  rootPath: string;
  workspaces?: ShellWorkspace[];
  autonomousMode?: boolean;
  /** 新建会话预选的队员人格（不含队长），按选择顺序在首轮发言时建成队员 */
  teamPendingMemberAgents?: string[];
  /** 是否为会话草稿：草稿一律从单人模式开始 */
  isDraft?: boolean;
  shellWorkMode?: ShellWorkMode;
  shellWorkBranch?: string;
  /** 会话记录的工作分支：本会话上次在哪个分支上工作；与 shellWorkBranch（工作树意图分支）无关 */
  shellRecordedBranch?: string;
  worktreePath?: string;
  worktreeExists?: boolean;
};

export type IdeContextWorkspaceInput = {
  path: string;
  name?: string;
};

export type IdeContextReferenceItem = {
  id: string;
  workspacePath: string;
  workspaceName: string;
  filePath: string;
  fileName: string;
  relativePath: string;
  startLine?: number;
  endLine?: number;
  displayLabel: string;
  content: string;
  languageId?: string;
  source: string;
  version?: string;
  capturedAt: string;
  textBlock: string;
};

export type IdeContextWorkspaceGroup = {
  workspacePath: string;
  workspaceName: string;
  references: IdeContextReferenceItem[];
};

export type IdeContextQueryResult = {
  groups: IdeContextWorkspaceGroup[];
  updatedAt: string;
};

export type McpToolPolicy = {
  toolName: string;
  enabled: boolean;
};

export type McpCachedTool = {
  toolName: string;
  description: string;
};

export type McpServerConfig = {
  id: string;
  name: string;
  enabled: boolean;
  definitionJson: string;
  oauthCapable?: boolean;
  hasOauthToken?: boolean;
  toolPolicies: McpToolPolicy[];
  cachedTools?: McpCachedTool[];
  /** MCP 握手时服务自述的介绍：进程内内存态，未连接或重启后为空。 */
  instructions?: string;
  lastStatus?: string;
  lastError?: string;
  updatedAt?: string;
};

export type McpOAuthStatusResult = {
  serverId: string;
  status: string;
  message: string;
  authUrl?: string;
  hasCredentials?: boolean;
};

export type AgentPermissionMode = "whitelist" | "blacklist";

export type AgentPermissionControl = {
  enabled: boolean;
  mode: AgentPermissionMode;
  builtinToolNames: string[];
  skillNames: string[];
  mcpToolNames: string[];
};

export type PermissionCatalogItem = {
  name: string;
  description: string;
  group?: string;
};

export type PermissionCatalog = {
  builtinTools: PermissionCatalogItem[];
  skills: PermissionCatalogItem[];
  mcpTools: PermissionCatalogItem[];
};

/** 单个搜索引擎的配置项，id 与后端内置引擎表对应。 */
export type SearchEngineConfigItem = {
  id: string;
  /** 该引擎的多条密钥，数组顺序就是轮换顺序；回传前端时是掩码（形如 `sk***ab`）。 */
  apiKeys?: string[];
};

/** 搜索调度模式：自动多源随机，或锁定某个填了密钥的引擎。 */
export type SearchMode = { mode: "auto" } | { mode: "fixed"; engineId: string };

export type AppConfig = {
  redaction: import("../features/config/types/redaction").RedactionConfig;
  hotkey: string;
  uiLanguage: "zh-CN" | "en-US" | "zh-TW";
  uiFont: string;
  codeFont: string;
  webAccessPort?: number;
  webAccessEnabled?: boolean;
  webAccessPassword?: string;
  githubUpdateMethod?: GithubUpdateMethod;
  skippedGithubUpdateVersion?: string;
  recordHotkey: string;
  recordBackgroundWakeEnabled: boolean;
  minRecordSeconds: number;
  maxRecordSeconds: number;
  toolMaxIterations?: number;
  llmRoundLogCapacity: 1 | 3 | 10;
  messageNotificationEnabled: boolean;
  messageNotificationSoundEnabled: boolean;
  desktopOperationNoticeEnabled: boolean;
  desktopOperateEnabled: boolean;
  // Active chat LLM provider config id (kept as legacy key name for storage compatibility).
  expertApiConfigId: string;
  visionApiConfigId?: string;
  imageGenerationModelId?: string;
  imageToVideoModelId?: string;
  toolReviewApiConfigId?: string;
  sttApiConfigId?: string;
  sttAutoSend?: boolean;
  terminalShellKind?: string;
  pythonExecutorPath?: string;
  simpleSetupMode?: boolean;
  /** 已完成首次启动引导页的稳定 id 列表。 */
  onboardingCompletedPages?: string[];
  shellWorkspaces: ShellWorkspace[];
  mcpServers: McpServerConfig[];
  remoteImChannels: RemoteImChannelConfig[];
  searchEngines?: SearchEngineConfigItem[];
  searchMode?: SearchMode;
  providerNonStreamBaseUrls?: string[];
  apiProviders: ApiProviderConfigItem[];
  imageProviders: ImageGenerationProviderConfigItem[];
  apiConfigs: ApiConfigItem[];
};

export type RecordHotkeyUpdateResult = {
  recordHotkey: string;
  recordBackgroundWakeEnabled: boolean;
  minRecordSeconds: number;
  maxRecordSeconds: number;
};

export type RemoteImPlatform = "feishu" | "dingtalk" | "onebot_v11" | "weixin_oc" | "qq_official";

export type RemoteImChannelConfig = {
  id: string;
  name: string;
  platform: RemoteImPlatform;
  enabled: boolean;
  credentials: Record<string, unknown>;
  receiveFiles: boolean;
  streamingSend: boolean;
  showToolCalls: boolean;
  filterMarkdown: boolean;
  allowSendFiles: boolean;
  behaviorSettings?: RemoteImChannelBehaviorSettings;
  qqScenes?: QqSceneSettings;
};

export type QqToolAccess = "off" | "read" | "manage";
export type QqReplyMode = "delegate" | "direct";
export type QqContactOverride = {
  replyMode?: QqReplyMode;
  enabled?: boolean;
  agentId?: string;
  responseGuidance?: string;
  boardIds?: string[];
  everyThreadBoardIds?: string[];
  toolAccess?: QqToolAccess;
  activationMode?: string;
  activationKeywords?: string[];
  responseStrategy?: string;
  allowSendFiles?: boolean;
};

type QqSceneBase = {
  enabled: boolean;
  agentId: string;
  responseGuidance: string;
  contacts: Record<string, QqContactOverride>;
};
export type QqPrivateSettings = QqSceneBase & { mergeMessages: boolean; allowSendFiles: boolean };
export type QqGroupSettings = QqSceneBase & {
  replyMode: QqReplyMode;
  activationMode: string;
  activationKeywords: string[];
  responseStrategy: string;
  behavior: RemoteImChannelBehaviorSettings;
  allowSendFiles: boolean;
  toolAccess: QqToolAccess;
};
export type QqGuildSettings = Pick<QqSceneBase, "contacts">;
export type QqSceneSettings = {
  private: QqPrivateSettings;
  group: QqGroupSettings;
  guild: QqGuildSettings;
};

export type RemoteImGroupReplyPacing = {
  assistantDebounceSeconds: number;
  secretaryInspectionSeconds: number;
  replyCooldownSeconds: number;
  inspectionJitterRatio: number;
  maximumEnergy: number;
  baseReplyEnergyCost: number;
  energyCostPerCharacter: number;
  energyRecoveryPerSecond: number;
  positiveEnergyPhrases: string[];
  negativeEnergyPhrases: string[];
  positiveEnergyDelta: number;
  negativeEnergyDelta: number;
  normalReplyMaxChars: number;
  focusReplyMaxChars: number;
  focusInstructions: string[];
};

export type RemoteImChannelBehaviorSettings = {
  responseGuidance: string;
  blockedMessagePrefixes: string[];
  muteKeywords: string[];
  unmuteKeywords: string[];
  patienceSeconds: number;
  muteDurationSeconds: number;
  groupReplyPacing: RemoteImGroupReplyPacing;
};

export type RemoteImContact = {
  id: string;
  channelId: string;
  platform: RemoteImPlatform;
  remoteContactType: string;
  remoteContactId: string;
  remoteContactName: string;
  avatarUrl?: string;
  remarkName: string;
  allowSend: boolean;
  allowSendFiles: boolean;
  allowReceive: boolean;
  activationMode: "always" | "never" | "keyword";
  activationKeywords: string[];
  muteKeywords: string[];
  unmuteKeywords: string[];
  patienceSeconds: number;
  muteDurationSeconds: number;
  activationCooldownSeconds: number;
  responseStrategy?: "always_reply" | "smart_judge";
  blockedMessagePrefixes: string[];
  groupReplyPacing?: RemoteImGroupReplyPacing;
  routeMode?: "main_session" | "dedicated_contact_conversation";
  boundAgentId?: string;
  boundConversationId?: string;
  processingMode?: "qa" | "continuous";
  lastActivatedAt?: string;
  lastMessageAt?: string;
  dingtalkSessionWebhook?: string;
  dingtalkSessionWebhookExpiredTime?: number;
  shellWorkspaces?: ShellWorkspace[];
  groupId?: string;
};

export type RemoteImContactGroup = {
  id: string;
  channelId: string;
  name: string;
  sortOrder: number;
  createdAt: string;
  updatedAt: string;
};

export type RemoteImContactConversationSummary = {
  runningDelegateCount?: number;
  automationCount?: number;
  contactId: string;
  conversationId: string;
  title: string;
  updatedAt: string;
  lastMessageAt?: string;
  messageCount: number;
  runtimeState?: "idle" | "assistant_streaming" | "organizing_context" | "archiving" | "compacting";
  channelId: string;
  channelName?: string;
  channelEnabled?: boolean;
  platform: RemoteImPlatform;
  contactDisplayName: string;
  boundAgentId?: string;
  processingMode: "qa" | "continuous";
  remoteContactType?: string;
  previewMessages?: ConversationPreviewMessage[];
  childConversations?: ChildConversationSummary[];
};

export type RemoteImContactConversationOption = {
  contactId: string;
  conversationId: string;
  title: string;
  contactDisplayName: string;
  channelName?: string;
  channelEnabled?: boolean;
};

export type RemoteImContactDashboardSnapshot = {
  contactId: string;
  energy: number;
  maximumEnergy: number;
  energyPercent: number;
  energyRecoveryPerSecond: number;
  presence: "away" | "present";
  lastPresenceAt?: string;
  /** 下一次巡检的剩余秒数；当前没有排期时后端下发 null。 */
  nextInspectionRemainingSeconds?: number | null;
  /** 下一次巡检的类型，后端给的是给人看的说法（点名 / 常规巡检）；没有排期时下发 null。 */
  nextInspectionKind?: string | null;
  /** 正在忙的类型；空数组或缺失 = 空闲。 */
  busyKinds?: Array<"expertReply" | "inspection">;
  /** 最近一条需要让用户看见的提示：未触发原因或失败原因；缺失表示没有。 */
  notice?: {
    level: "info" | "warn" | "error";
    text: string;
    at: string;
  } | null;
  watermark: string;
  updatedAt: string;
};

export type RemoteImContactDashboardSyncResult = {
  snapshot: RemoteImContactDashboardSnapshot;
  changed: boolean;
};

export type McpValidationIssue = {
  code: string;
  message: string;
  serverName?: string;
  field?: string;
  params?: Record<string, string>;
};

export type McpDefinitionValidateResult = {
  ok: boolean;
  transport?: string;
  serverName?: string;
  message: string;
  schemaVersion?: string;
  errorCode?: string;
  details?: string[];
  issues?: McpValidationIssue[];
  migratedDefinitionJson?: string;
};

export type McpFixDefinitionResult = {
  ok: boolean;
  fixedDefinitionJson?: string;
  message: string;
  issues: McpValidationIssue[];
  modelName?: string;
};

export type McpToolDescriptor = {
  toolName: string;
  description: string;
  enabled: boolean;
  compatibilityError?: string;
  parameters: Record<string, unknown>;
};

export type McpListServerToolsResult = {
  serverId: string;
  tools: McpToolDescriptor[];
  elapsedMs: number;
};

export type SkillFileItem = {
  name: string;
  relativePath: string;
  sizeBytes: number;
};

export type SkillSummaryItem = {
  name: string;
  description: string;
  content: string;
  path: string;
  additionalFiles?: SkillFileItem[];
  isBuiltin?: boolean;
  /** 系统托管：开关与勾选权都归代码，只能查看。 */
  managed?: boolean;
  enabled?: boolean;
};

export type CatalogSourceInfo = {
  id: string;
  name: string;
  kind: string;
  description: string;
};

export type CatalogEntry = {
  id: string;
  name: string;
  description: string;
  kind: string;
  source: string;
  categories: string[];
  popularity: number;
  author: string;
  homepage: string;
  icon: string;
  transport: string;
  definitionJson: string;
  requiredEnv: string[];
  tools: string[];
  detailUrl: string;
  installReady: boolean;
  /** 是否已安装到本地工作区。 */
  installed: boolean;
  /** 已安装时的启用状态；未安装时无意义。 */
  enabled: boolean;
  /** 本地标识：Skill 为 frontmatter 技能名，MCP 为服务器本地标识。 */
  localId: string;
};

export type CatalogPage = {
  source: string;
  kind: string;
  page: number;
  pageSize: number;
  total: number;
  entries: CatalogEntry[];
  fromCache: boolean;
  updatedAt: string;
};

export type CatalogInstallResult = {
  kind: string;
  localId: string;
  enabled: boolean;
  writtenPaths: string[];
};

/**
 * 外部智能体后端类型（与后端 `scan_external_agents` 的候选表一致）。
 *
 * 取值是「适配器」，不是产品：`acp` 这类适配器名对应的是启动方式，与产品名不必然同名。
 * 加一家候选时这里必须跟着加，否则前端拿到新值要么报类型错、要么被 `as` 绕过之后静默错。
 * 权威来源是 `src-tauri/src/features/system/commands/external_agent_scan.rs` 的
 * `EXTERNAL_AGENT_CANDIDATES`，一共 15 个不同 backend。
 */
export type ExternalAgentBackend =
  | "claude"
  | "codebuddy"
  | "codex"
  | "acp"
  | "qoder"
  | "agy"
  | "pi"
  | "kimi"
  | "kiro"
  | "traecli"
  | "grok"
  | "devin"
  | "dsh"
  | "copilot"
  | "muse";

/** 本机扫描到的外部智能体：只描述「装着什么」，不含任何绑定/执行者语义 */
export type ExternalAgentScanItem = {
  backend: ExternalAgentBackend;
  displayName: string;
  program: string;
  /** 解析到的绝对路径；本机没有这个程序时是空串 */
  path: string;
  version: string | null;
  /** 本机 PATH 里有没有这个程序。没装的也会出现在结果里，以禁用态单独成组 */
  detected: boolean;
  available: boolean;
  /** 已启用时对应的外部智能体（AgentProfile）id；未启用为 null 或缺省 */
  enabledAgentId?: string | null;
  /** 已启用时保存的模型 id；未启用或缺省表示用外部智能体默认 */
  model?: string | null;
  /** 已启用时保存的思考档位；缺省/ null 表示不覆盖外部智能体自己的配置 */
  thinkingLevel?: string | null;
};

/** 一个可选模型的思考档位 */
export type ExternalAgentThinkingLevel = {
  value: string;
  label: string;
};

/** 一个可选模型 */
export type ExternalAgentModelOption = {
  id: string;
  label: string;
  isDefault?: boolean;
  thinkingLevels: ExternalAgentThinkingLevel[];
};

/** `list_external_agent_models` 的返回：永远不抛错，不支持就 supported=false */
export type ExternalAgentModelDiscovery = {
  supported: boolean;
  models: ExternalAgentModelOption[];
  /**
   * 以下六项只由 `refresh_external_agent_models`（用户主动「检查」）填值；
   * `list_external_agent_models` 恒为空。空串不是错误，是「未检查」。
   */
  installedVersion?: string;
  latestVersion?: string;
  updateCommand?: string;
  canUpdate?: boolean;
  unsupportedReason?: string;
  /** 当前进程是否具备管理员权限，用于升级失败时提示用户换管理员终端。 */
  admin?: boolean;
};

/** `update_external_agent_cli` 回执里的探测信息（字段同上面那六项，外加 program）。 */
export type ExternalAgentCliUpdateInfo = {
  program: string;
  installedVersion: string;
  latestVersion: string;
  updateCommand: string;
  canUpdate: boolean;
  unsupportedReason: string;
  admin: boolean;
};

/** `update_external_agent_cli` 的回执：升级后重读版本比对，`upgraded` 为假也会带原因。 */
export type ExternalAgentCliUpdateOutcome = {
  upgraded: boolean;
  /** 人话一句：升到了什么，或为什么没升。 */
  message: string;
  info: ExternalAgentCliUpdateInfo;
};

/** `set_external_agent_enabled` 的回执：启用时带回对应人格 id，停用为 null */
export type ExternalAgentToggleOutcome = {
  agentId: string | null;
};

/** `set_external_agent_enabled` 的入参 */
export type SetExternalAgentEnabledInput = {
  backend: ExternalAgentBackend;
  program: string;
  displayName: string;
  /** 原样传给外部智能体的模型 id；null 表示用外部智能体默认 */
  model: string | null;
  /** 思考档位，独立于 model；null 表示不覆盖外部智能体自己的配置 */
  thinkingLevel: string | null;
  enabled: boolean;
};

export type SkillListResult = {
  skills: SkillSummaryItem[];
  errors: WorkspaceLoadError[];
};

export type WorkspaceLoadError = {
  item: string;
  error: string;
  hint?: string;
  skipped?: boolean;
};

export type WorkspaceLoadedGroup = {
  kind: string;
  label: string;
  count: number;
  items: string[];
};

export type WorkspaceFailedGroup = {
  kind: string;
  label: string;
  count: number;
  items: WorkspaceLoadError[];
};

export type RefreshMcpAndSkillsResult = {
  ok?: boolean;
  status?: string;
  mcpLoaded: string[];
  mcpFailed: WorkspaceLoadError[];
  skillsLoaded: string[];
  skillsFailed: WorkspaceLoadError[];
  skills: SkillSummaryItem[];
  skillSummary: string;
  loadedGroups: WorkspaceLoadedGroup[];
  failedGroups: WorkspaceFailedGroup[];
  totalLoaded: number;
  totalFailed: number;
  loadedSummary: string;
  failedSummary: string;
  repairSummary?: string;
  repairItems?: WorkspaceLoadError[];
  needsRepair: boolean;
};

export type LlmRoundLogHeader = {
  name: string;
  value: string;
};

export type LlmRoundLogStage = {
  stage: string;
  elapsedMs: number;
  sincePrevMs: number;
  detail?: Record<string, unknown>;
};

export type LlmRoundLogEntry = {
  id: string;
  createdAt: string;
  traceId?: string;
  scene: string;
  requestFormat: string;
  provider: string;
  model: string;
  baseUrl: string;
  headers: LlmRoundLogHeader[];
  tools?: unknown;
  response?: unknown;
  error?: string;
  elapsedMs: number;
  timeline?: LlmRoundLogStage[];
  roundCount?: number;
  toolCallCount?: number;
  rounds?: LlmRoundLogEntry[];
  success: boolean;
};

export type RuntimeLogEntry = {
  id: string;
  createdAt: string;
  level: string;
  message: string;
  repeat: number;
};

export type MemoryRecallMode = "auto" | "manual" | "off";

/** 保存配置时后端归一化自动补上的内容（自修复记录），由保存结果显式回报。 */
export type ConfigRepairNotice = {
  kind: string;
  agentId: string;
};

export type PersonaProfile = {
  id: string;
  name: string;
  systemPrompt: string;
  summary?: string;
  residentSkillNames?: string[];
  optionalSkillNames?: string[];
  /** 是否向该人格系统提示词注入全局系统准则（最高准则），缺省视为开启。 */
  includeSystemRules?: boolean;
  apiConfigIds?: string[];
  childAgentIds?: string[];
  permissionControl?: AgentPermissionControl;
  privateMemoryEnabled?: boolean;
  memoryRecallMode?: MemoryRecallMode;
  createdAt: string;
  updatedAt: string;
  avatarPath?: string;
  avatarUpdatedAt?: string;
  isBuiltInUser?: boolean;
  isBuiltInSystem?: boolean;
  /**
   * 子智能体：内置、固定三个，提示词由程序固定，用户只能改名字、头像与缺省模型。
   * 判定只看这个字段，不要按显示名（worker / reviewer / explore 只是显示名）去猜。
   */
  isSubagent?: boolean;
  source?: string;
  scope?: string;
  /**
   * 外部智能体：存在表示这个智能体的「执行那一步」交给外部智能体，模型与档位由它决定，
   * 界面不得再摆 PAI 内部模型选择器。
   */
  external?: {
    backend: string;
    program?: string | null;
    model?: string | null;
    thinkingLevel?: string | null;
    cwd?: string | null;
    /** 上次发现到的可用模型清单（落在这份配置里，界面直接读，不必每次起外部智能体） */
    models?: Array<{
      id: string;
      label: string;
      isDefault?: boolean;
      thinkingLevels?: Array<{ value: string; label: string }>;
    }>;
  } | null;
};

export type MessagePart =
  | { type: "text"; text: string; reasoningContent?: string; reasoning_content?: string }
  | { type: "image"; mime: string; bytesBase64: string; name?: string; compressed?: boolean }
  | { type: "audio"; mime: string; bytesBase64: string; name?: string; compressed?: boolean }
  | { type: "attachment"; path: string; mime: string; name: string };

export type ChatIngressPart =
  | { type: "text"; text: string }
  | {
    type: "attachment";
    path?: string;
    bytesBase64?: string;
    mime: string;
    name: string;
  };

export type ChatRole = "user" | "assistant" | "tool" | "system";

export type ToolCallFunction = {
  name: string;
  arguments?: unknown;
};

export type ToolCallItem = {
  id?: string;
  type?: string;
  call_id?: string;
  function?: ToolCallFunction;
};

export type ToolCallMessage = {
  role: "assistant" | "tool";
  content?: string | null;
  reasoning_content?: string;
  tool_call_id?: string;
  tool_calls?: ToolCallItem[];
  metadata?: Record<string, unknown>;
  /** 本轮模型请求的用量四元组 [输入, 输出, 缓存读, 缓存写]；旧消息没有该字段。 */
  u?: number[];
};

export type TaskTriggerMessageCard = {
  taskId?: string;
  goal: string;
  why?: string;
  todo?: string;
  runAt?: string;
  cronExpression?: string;
  endAt?: string;
  nextRunAt?: string;
};

export type PlanMessageCard = {
  action: "present" | "complete";
  path: string;
  context?: string;
};

export type WrapUpMessageCard = {
  recap: string;
  ask?: string;
  actions?: string[];
  answered?: boolean;
  answeredText?: string;
};

export type ConversationChapterMark = {
  id: string;
  messageId: string;
  title: string;
  summary?: string;
  createdAt: string;
  messageSequence?: number;
};

export type MemeMessageSegment =
  | { type: "text"; text: string }
  | {
    type: "meme";
    name: string;
    category: string;
    mime: string;
    relativePath: string;
    bytesBase64: string;
  };

export type MemeAnnotation = { meme: string; path: string; };

export type ChatTodoItem = {
  content: string;
  status: "pending" | "in_progress" | "completed";
};

/**
 * 消息里一条待展示的图片。三态：
 * - `bytesBase64`：已经拿到内联数据，直接渲染；
 * - `mediaRef`：本地绝对路径或旧存储媒体引用，经传输读取；
 * - `remoteMediaUrl`：远程入站图片尚未下载，只渲染草稿，任何自动路径都不得下载。
 */
export type ChatMessageImageEntry = {
  mime: string;
  bytesBase64?: string;
  mediaRef?: string;
  name?: string;
  /** `bytesBase64` 里 `@remote:` 前缀后的原始 URL；有它就意味着「未下载」 */
  remoteMediaUrl?: string;
  /** 该图片在原消息 `parts` 里的下标，供 download_chat_remote_media 定位 */
  partIndex?: number;
};

/**
 * 消息里一条待展示的语音。三态与图片一致：
 * - `bytesBase64`：已经拿到内联数据；
 * - `mediaRef`：本地绝对路径或旧存储媒体引用，经传输读取；
 * - `remoteMediaUrl`：远程入站语音尚未下载，只渲染草稿，任何自动路径都不得下载。
 */
export type ChatMessageAudioEntry = {
  mime: string;
  bytesBase64?: string;
  mediaRef?: string;
  name?: string;
  /** `bytesBase64` 里 `@remote:` 前缀后的原始 URL；有它就意味着「未下载」 */
  remoteMediaUrl?: string;
  /** 该语音在原消息 `parts` 里的下标，供 download_chat_remote_media 定位 */
  partIndex?: number;
};

/** download_chat_remote_media 入参：定位到某条消息的某一条 part */
export type DownloadChatRemoteMediaInput = {
  conversationId: string;
  messageId: string;
  partIndex: number;
};

/** download_chat_remote_media 返回：下载后的那条 part 原文 */
export type DownloadChatRemoteMediaResult = {
  conversationId: string;
  messageId: string;
  partIndex: number;
  part: MessagePart;
};

export type ChatMessage = {
  id: string;
  role: ChatRole;
  createdAt?: string;
  speakerAgentId?: string;
  parts: MessagePart[];
  /** 助理消息的正式内容源；流式快照直接写入，完成/停止不得重建。 */
  contentBlocks?: AssistantStreamBlock[];
  extraTextBlocks?: string[];
  providerMeta?: {
    dispatchElapsedMs?: number;
    messageKind?: string;
    hiddenPromptText?: string;
    /** 旧消息只读兼容；新消息不再写入附件清单。 */
    attachments?: Array<{ fileName: string; relativePath: string; mime?: string }>;
    taskTrigger?: TaskTriggerMessageCard;
    planCard?: PlanMessageCard;
    wrapUpCard?: WrapUpMessageCard;
    [key: string]: unknown;
  };
  toolCall?: ToolCallMessage[];
  activityItems?: ChatActivityItem[];
  memeAnnotations?: MemeAnnotation[];
};

export type ChatActivityStatus = "idle" | "requesting" | "thinking" | "running_tool" | "complete";

export type ChatActivityItem =
  | {
    kind: "reasoning";
    id: string;
    text: string;
    running?: boolean;
  }
  | {
    kind: "content";
    id: string;
    text: string;
    running?: boolean;
  }
  | {
    kind: "tool";
    id: string;
    toolCallId?: string;
    name: string;
    argsText: string;
    resultText?: string;
    resultMetadata?: Record<string, unknown>;
    contentOmitted?: boolean;
    status?: "doing" | "done";
  };

export type AssistantStreamToolBlock = {
  toolCallId: string;
  name: string;
  argsText: string;
  resultText?: string;
  resultMetadata?: Record<string, unknown>;
  contentOmitted?: boolean;
  status?: "doing" | "done";
};

export type AssistantStreamBlock = {
  reasoning?: string;
  reasoningCharCount?: number;
  text?: string;
  tools?: AssistantStreamToolBlock[];
  pendingTextBreak?: boolean;
};

export type ChatSnapshot = {
  conversationId: string;
  latestUser?: ChatMessage;
  latestAssistant?: ChatMessage;
  activeMessageCount: number;
};

export type ChatMessageBlock = {
  id: string;
  /** 仅供开发诊断使用：生成展示块时对应的原始 ChatMessage。 */
  rawMessage?: ChatMessage;
  sourceMessageId?: string;
  /** 一条聚合助理消息按正文拆分为多个气泡时的分段序号（0 为首个气泡）。 */
  segmentIndex?: number;
  isExtraTextBlock?: boolean;
  role: ChatRole;
  dividerKind?: "plan_started";
  isStreaming?: boolean;
  streamSegments?: string[];
  streamTail?: string;
  streamAnimatedDelta?: string;
  speakerAgentId?: string;
  createdAt?: string;
  providerMeta?: ChatMessage["providerMeta"];
  contentBlocks?: AssistantStreamBlock[];
  mentions?: ChatMentionTarget[];
  text: string;
  images: ChatMessageImageEntry[];
  audios: ChatMessageAudioEntry[];
  attachmentFiles: Array<{ fileName: string; path: string }>;
  extraTextReferences?: Array<{ label: string; text: string }>;
  taskTrigger?: TaskTriggerMessageCard;
  planCard?: PlanMessageCard;
  wrapUpCard?: WrapUpMessageCard;
  chapterMarks?: ConversationChapterMark[];
  remoteImOrigin?: {
    senderName: string;
    remoteContactName?: string;
    remoteContactType: string;
    channelId: string;
    contactId: string;
  };
  dispatchElapsedMs?: number;
  frontendDispatchElapsedMs?: number;
  /** 本条消息组的用量汇总；旧消息没有该字段（前端不显示用量）。 */
  turnUsage?: {
    input: number;
    output: number;
    cacheRead: number;
    /** 缓存读 / 输入；输入为 0 时缺省（不显示命中率）。 */
    cacheHitRate?: number;
  };
  toolCallCount: number;
  lastToolName: string;
  toolCalls: Array<{ toolCallId?: string; name: string; argsText: string; status?: "doing" | "done" }>;
  activityItems: ChatActivityItem[];
  activityReasoningCharCount: number;
  activityToolCountsByName: Record<string, number>;
  activityRunning: boolean;
  activityStatus: ChatActivityStatus;
};

export type ChatPersonaPresenceChip = {
  id: string;
  name: string;
  avatarUrl: string;
  isFrontSpeaking: boolean;
  hasBackgroundTask: boolean;
};

export type ChatMentionTarget = {
  agentId: string;
  agentName: string;
  avatarUrl?: string;
};

export type ChatMentionEntry = {
  agentId: string;
  agentName: string;
  avatarUrl?: string;
  isFrontSpeaking: boolean;
  hasBackgroundTask: boolean;
  mentionable: boolean;
  /** 完全隐藏：不进入候选面板（如 @自己、用户人格），区别于灰显的 mentionable=false */
  hidden?: boolean;
  /** @deprecated 改用 selectedChatMentionKeys */
  unavailableReason?: string;
  selected?: boolean;
};

export type ArchiveSummary = {
  archiveId: string;
  archivedAt: string;
  title: string;
  messageCount?: number;
};

export type ConversationBlockSummary = {
  blockId: number;
  messageCount: number;
  firstMessageId: string;
  lastMessageId: string;
  firstCreatedAt?: string;
  lastCreatedAt?: string;
  isLatest: boolean;
};

export type ArchiveBlockPage = {
  blocks: ConversationBlockSummary[];
  selectedBlockId: number;
  messages: ChatMessage[];
  hasPrevBlock: boolean;
  hasNextBlock: boolean;
};

export type ConversationGoalUsage = {
  inputTokens: number;
  outputTokens: number;
  cacheReadTokens: number;
  cacheWriteTokens: number;
};

export type ConversationGoalState = {
  goalId: string;
  status: "active" | "complete" | "blocked" | "cancelled_by_user" | string;
  objective: string;
  startedAt: string;
  endedAt?: string | null;
  usageStart?: ConversationGoalUsage;
  usageEnd?: ConversationGoalUsage | null;
};

export type FastRequestTurn = {
  id: string;
  kind: string;
  requestText: string;
  responseText: string;
  success: boolean;
  error?: string | null;
  modelName?: string | null;
  durationMs?: number | null;
  createdAt: string;
};

export type UnarchivedConversationSummary = {
  conversationId: string;
  title: string;
  summaryTitle?: string;
  updatedAt: string;
  lastMessageAt?: string;
  messageCount: number;
  bodyMessageCount?: number;
  bodyTextLength?: number;
  hasAssistantReply?: boolean;
  unreadCount: number;
  /** 待答问题数：提问工具按会话统计，0 表示没有待答问题（列表按 0 不渲染） */
  questionCount?: number;
  automationCount?: number;
  agentId: string;
  conversationKind?: string;
  childConversationIds?: string[];
  childConversations?: ChildConversationSummary[];
  runningDelegateCount?: number;
  parentConversationId?: string;
  forkMessageCursor?: string;
  apiConfigId?: string;
  workspaceLabel?: string;
  workspaceRootPath?: string;
  isActive?: boolean;
  isSystemNotificationConversation?: boolean;
  isMainConversation?: boolean;
  isPinned?: boolean;
  isDraft?: boolean;
  pinIndex?: number;
  runtimeState?: "idle" | "assistant_streaming" | "organizing_context" | "archiving" | "compacting";
  currentTodo?: string;
  planModeEnabled?: boolean;
  wheelchairModeEnabled?: boolean;
  wheelchairSuggestion?: { type?: string; text?: string; options?: string[] } | null;
  autoPushRemoteContactId?: string;
  activeGoal?: ConversationGoalState | null;
  currentTodos?: ChatTodoItem[];
  lastError?: string;
  detachedWindowOpen?: boolean;
  detachedWindowLabel?: string;
  previewMessages?: ConversationPreviewMessage[];
  chapters?: ConversationChapterMark[];
  state?: ConversationListItemState;
  /** 会话上记录的外部模型：这条会话里选过的模型。空表示没选过。
   *  与人格上的 `external.model` 是两件事——人格那份只是新建会话时的默认值。 */
  externalModel?: string;
  /** 会话上记录的外部思考档位，口径同 externalModel。 */
  externalThinkingLevel?: string;
  /** 这条会话有没有外部执行绑定记录：用来区分「显式选了外部智能体默认」与「从没选过」。 */
  externalBindingPresent?: boolean;
};

export type ChildConversationSummary = {
  conversationId: string;
  title: string;
  status: string;
  conversationKind: string;
  parentConversationId?: string;
  updatedAt: string;
  /** 该追问会话自己的执行人格；侧边面板据此显示人格名与头像。 */
  agentId?: string;
  /** 队员身份标记：在队时是它的角色（人格名），普通追问为空。编号不再下发。 */
  teamName?: string;
  /** 这名队员名下此刻在办的那条议题；没有议题、或只剩已完成 / 已关闭时为空。
      一个队员最多一条在办，所以这里是单个对象，不是数组。 */
  activeIssue?: {
    number: number;
    title: string;
    status: string;
  };
  /** 他此刻在不在跑：busy / idle / error，只在队员会话上有值 */
  memberState?: string;
  /** 该会话当前生效模型的模型名 */
  modelName?: string;
  /** 该会话自己的待办列表 */
  currentTodos?: ChatTodoItem[];
  /** 磁贴直显基线：后端持久化的未读、运行态、轮次错误 */
  unreadCount?: number;
  runtimeState?: string;
  lastError?: string;
  /** 秘书会话等只读流水仓：前端禁用输入与发送，只读查看 */
  readOnly?: boolean;
  /** 最近两条消息的纯文本预览，溢出标签卡片用它显示摘要与发言人左右 */
  previewMessages?: ConversationPreviewMessage[];
};

export type ConversationListItemState = {
  activity: "idle" | "busy" | "completed" | "failed";
  runtimeState: "idle" | "assistant_streaming" | "organizing_context";
  unreadCount: number;
  openState: "closed" | "open";
  openViewerId?: string;
  currentViewerId?: string;
  openedBy?: "main" | "detached" | "vscode";
  disabledReason?: "organizing_context";
  failedMessage?: string;
  completedAt?: string;
};

export type ConversationPreviewMessage = {
  messageId: string;
  role: ChatRole;
  speakerAgentId?: string;
  createdAt?: string;
  textPreview?: string;
  hasImage?: boolean;
  hasPdf?: boolean;
  hasAudio?: boolean;
  hasAttachment?: boolean;
};

export type ChatConversationOverviewItem = {
  runningChildCount?: number;
  runningDelegateCount?: number;
  remotePlatform?: string;
  conversationId: string;
  title: string;
  summaryTitle?: string;
  kind?: "local_unarchived" | "remote_im_contact" | "acp_session";
  conversationKind?: "chat" | "side_chat" | string;
  childConversationIds?: string[];
  remoteContactId?: string;
  remoteContactDisplayName?: string;
  /** private / group：远程联系人会话的队伍入口判据用 */
  remoteContactType?: string;
  /** 队长会话的在队队员数（远程联系人会话随摘要下发） */
  teamMemberCount?: number;
  /** 队长会话的在队队员名单（远程联系人会话随摘要下发） */
  teamMembers?: Array<{ conversationId: string; number: number; name: string }>;
  channelId?: string;
  channelName?: string;
  messageCount: number;
  bodyMessageCount?: number;
  bodyTextLength?: number;
  hasAssistantReply?: boolean;
  unreadCount?: number;
  /** 会话问题队列里待回答的条数；0/缺省表示没有待定问题，列表行不显示提醒 */
  questionCount?: number;
  automationCount?: number;
  agentId?: string;
  parentConversationId?: string;
  forkMessageCursor?: string;
  updatedAt?: string;
  lastMessageAt?: string;
  workspaceLabel?: string;
  workspaceRootPath?: string;
  isActive?: boolean;
  isSystemNotificationConversation?: boolean;
  isMainConversation?: boolean;
  isPinned?: boolean;
  isDraft?: boolean;
  pinIndex?: number;
  runtimeState?: "idle" | "assistant_streaming" | "organizing_context" | "archiving" | "compacting";
  currentTodo?: string;
  planModeEnabled?: boolean;
  wheelchairModeEnabled?: boolean;
  wheelchairSuggestion?: { type?: string; text?: string; options?: string[] } | null;
  autoPushRemoteContactId?: string;
  activeGoal?: ConversationGoalState | null;
  currentTodos?: ChatTodoItem[];
  detachedWindowOpen?: boolean;
  detachedWindowLabel?: string;
  color?: string;
  canCreateNew?: boolean;
  backgroundStatus?: "completed" | "failed";
  previewMessages?: ConversationPreviewMessage[];
  chapters?: ConversationChapterMark[];
  state?: ConversationListItemState;
  /** 会话上记录的外部模型：这条会话里选过的模型。空表示没选过。
   *  与人格上的 `external.model` 是两件事——人格那份只是新建会话时的默认值。 */
  externalModel?: string;
  /** 会话上记录的外部思考档位，口径同 externalModel。 */
  externalThinkingLevel?: string;
  /** 这条会话有没有外部执行绑定记录：用来区分「显式选了外部智能体默认」与「从没选过」。 */
  externalBindingPresent?: boolean;
};

export type ConversationForwardTarget = {
  kind: "local_unarchived" | "remote_im_contact";
  conversationId: string;
  remoteContactId?: string;
};

export type DelegateConversationSummary = {
  conversationId: string;
  title: string;
  updatedAt: string;
  lastMessageAt?: string;
  messageCount: number;
  agentId: string;
  apiConfigId: string;
  delegateId?: string;
  rootConversationId?: string;
  archivedAt?: string;
};

export type ConversationDelegateStatusSummary = {
  delegateId: string;
  kind: string;
  conversationId: string;
  rootConversationId: string;
  title: string;
  status: string;
  active: boolean;
  startedAt: string;
  updatedAt: string;
  completedAt?: string;
  archivedAt?: string;
  elapsedMs: number;
  requestCount: number;
  toolCallCount: number;
  lastToolName: string;
  tokenCount: number;
  inputTokenCount?: number;
  outputTokenCount?: number;
  cacheReadTokenCount?: number;
  cacheWriteTokenCount?: number;
  /** 本次委托在联系人会话里落下的那组消息 id：详情面板照它定位过程 */
  processMessageIds: string[];
  targetAgentId?: string;
  /** 发起委托的人格：磁贴卡片用它显示「谁派的」小头像 */
  sourceAgentId?: string;
};

export type BackgroundShellTaskSummary = {
  id: string;
  kind: string;
  status: string;
  exitCode: number | null;
  description: string;
  command: string;
  cwd: string;
  /** 发起这条后台命令的人格：磁贴卡片用它显示小头像 */
  agentId?: string;
  /** 该后台任务所属会话：磁贴聚合多会话时用它回指，打断也按它路由 */
  conversationId?: string;
  /**
   * 后台服务登记的可访问地址（`server` 工具起服务时挂上，1~4 个）。
   * 老快照没有这个字段；`label` 可能是空串（模型没给用途标签）。
   */
  urls?: { url: string; label: string }[];
  startedAt: string;
  timeoutMs: number | null;
  log: string;
  outputTail: string;
};

export type ScheduleEvent = {
  id: string;
  runId: string;
  conversationId: string;
  delegateId?: string;
  rootConversationId?: string;
  phase: string;
  createdAt: string;
  elapsedMs: number;
  success?: boolean;
  detail: Record<string, unknown>;
};

export type ScheduleRun = {
  runId: string;
  conversationId: string;
  delegateId?: string;
  rootConversationId?: string;
  traceId?: string;
  scene?: string;
  requestFormat?: string;
  provider?: string;
  model?: string;
  baseUrl?: string;
  headers?: Array<{ name: string; value: string }>;
  tools?: unknown;
  status: string;
  startedAt: string;
  updatedAt: string;
  elapsedMs: number;
  requestCount: number;
  toolCallCount: number;
  lastToolName?: string;
  lastModelName?: string;
  events: ScheduleEvent[];
};

export type AgentWorkSignalPayload = {
  conversationId: string;
  agentId: string;
  delegateId: string;
};

/** 会话撤回完成事件：后端截断会话后广播给所有已打开该会话的端。 */
export type ChatRewindCompletedPayload = {
  conversationId: string;
  /** 被撤回的目标消息 ID（该消息及其之后均已被后端删除）。 */
  targetMessageId: string;
  /** 截断后保留的最后一条消息 ID；为空表示后端未能给出（正常不会发生）。 */
  remainingLastMessageId?: string;
  removedCount: number;
  remainingCount: number;
};

export type PdfReadMode = "text" | "image";

export type ChatSettings = {
  assistantAgentId: string;
  userAlias: string;
  pdfReadMode: PdfReadMode;
  backgroundVoiceScreenshotKeywords: string;
  backgroundVoiceScreenshotMode: "desktop" | "focused_window";
};

export type ChatSettingsPatch = {
  assistantAgentId?: string;
  userAlias?: string;
  pdfReadMode?: PdfReadMode;
  backgroundVoiceScreenshotKeywords?: string;
  backgroundVoiceScreenshotMode?: "desktop" | "focused_window";
};

export type ConversationApiSettings = {
  expertApiConfigId: string;
  visionApiConfigId?: string;
  toolReviewApiConfigId?: string;
  sttApiConfigId?: string;
  sttAutoSend?: boolean;
};

export type ConversationApiSettingsPatch = {
  expertApiConfigId?: string;
  visionApiConfigId?: string | null;
  toolReviewApiConfigId?: string | null;
  sttApiConfigId?: string | null;
  sttAutoSend?: boolean;
};

export type AppBootstrapSnapshot = {
  config: AppConfig;
  agents: PersonaProfile[];
  chatSettings: ChatSettings;
};

export type ToolLoadStatus = {
  id: string;
  status: "loaded" | "failed" | "timeout" | "disabled" | "unavailable";
  detail: string;
};

export type FrontendToolFunctionDefinition = {
  name: string;
  description: string;
  parameters: Record<string, unknown>;
};

export type FrontendToolDefinition = {
  type: string;
  function: FrontendToolFunctionDefinition;
};

export type UsageOverviewTotals = {
  conversationCount: number;
  archivedConversationCount: number;
  activeConversationCount: number;
  delegateConversationCount: number;
  withUsageConversationCount: number;
  weightedTokens: number;
  inputTokens: number;
  outputTokens: number;
  totalTokens: number;
  cacheReadTokens: number;
  cacheWriteTokens: number;
  reasoningTokens: number;
};

export type UsageAggregateItem = {
  key: string;
  label: string;
  conversationCount: number;
  weightedTokens: number;
  inputTokens: number;
  outputTokens: number;
  totalTokens: number;
  cacheReadTokens: number;
  cacheWriteTokens: number;
  reasoningTokens: number;
};

export type UsageProviderModelAggregateItem = {
  key: string;
  providerKey: string;
  providerLabel: string;
  modelName: string;
  conversationCount: number;
  weightedTokens: number;
  inputTokens: number;
  outputTokens: number;
  totalTokens: number;
  cacheReadTokens: number;
  cacheWriteTokens: number;
  reasoningTokens: number;
};

export type UsageConversationItem = {
  conversationId: string;
  title: string;
  summaryTitle?: string;
  updatedAt: string;
  archivedAt?: string | null;
  agentId: string;
  agentName: string;
  avatarPath?: string;
  avatarUpdatedAt?: string;
  apiConfigId: string;
  apiConfigName: string;
  modelName: string;
  conversationKind: string;
  isDelegate: boolean;
  isSystemNotificationConversation: boolean;
  messageCount: number;
  weightedTokens: number;
  inputTokens: number;
  outputTokens: number;
  totalTokens: number;
  cacheReadTokens: number;
  cacheWriteTokens: number;
  reasoningTokens: number;
};

export type UsageOverview = {
  generatedAt: string;
  totals: UsageOverviewTotals;
  conversations: UsageConversationItem[];
  byProviderModel: UsageProviderModelAggregateItem[];
  byModel: UsageAggregateItem[];
  byApiConfig: UsageAggregateItem[];
  byAgent: UsageAggregateItem[];
  byKind: UsageAggregateItem[];
};
