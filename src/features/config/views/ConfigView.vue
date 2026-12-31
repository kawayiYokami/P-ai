<template>
  <div class="h-full min-h-0 overflow-hidden">
  <div class="config-shell flex h-full min-h-0 overflow-hidden">
    <!-- 侧栏位于窗口标题栏下方，不再覆盖标题栏。 -->
    <aside
      class="hidden md:flex relative h-full min-h-0 w-60 shrink-0 flex-col px-2"
    >
      <!-- 搜索框放在侧边栏顶部，标题栏已由上方独立占位。 -->
      <div
        ref="configSearchRootRef"
        class="relative shrink-0 px-1 pb-1.5 pt-2"
      >
        <label class="input input-sm flex h-8 w-full items-center gap-2 rounded-field border-none bg-base-200">
          <AppIcon name="search" class="size-4 shrink-0 text-base-content/45" />
          <input
            type="text"
            class="w-full min-w-0 bg-transparent text-xs outline-none"
            :value="props.configSearchQuery || ''"
            :placeholder="props.configSearchPlaceholder || t('config.search.placeholder')"
            @focus="configSearchOpen = true"
            @input="onConfigSearchInput"
            @keydown="onConfigSearchKeydown"
          />
        </label>
        <div
          v-if="configSearchOpen && String(props.configSearchQuery || '').trim()"
          class="absolute left-1 right-1 top-full z-30 mt-1 overflow-hidden rounded-box border border-base-300 bg-base-100 shadow-lg"
        >
          <button
            v-for="result in props.configSearchResults || []"
            :key="result.tab"
            type="button"
            class="flex w-full flex-col items-start gap-0.5 px-2.5 py-1.5 text-left hover:bg-base-200"
            @click="selectConfigSearchResult(result.tab)"
          >
            <span class="w-full truncate text-xs font-medium">{{ result.title }}</span>
            <span v-if="result.matchedTexts[0]" class="w-full truncate text-xs opacity-60">{{ result.matchedTexts[0] }}</span>
          </button>
          <div v-if="(props.configSearchResults || []).length === 0" class="px-2.5 py-2 text-xs opacity-60">
            {{ t("config.search.noResults") }}
          </div>
        </div>
      </div>
      <OverlayScrollArea class="min-h-0 flex-1" scroller-class="pr-1 h-full">
        <ul class="menu w-full gap-0.5 px-2 pt-2 pb-6 [&>li>a]:w-full">
          <template v-for="(group, groupIndex) in CONFIG_NAV_GROUPS" :key="group.id">
            <li class="menu-title px-1 pb-0.5" :class="groupIndex > 0 ? 'pt-2.5' : 'pt-1'">
              <div
                class="px-1.5 py-1 text-xs font-medium tracking-wider text-base-content/50 uppercase select-none"
              >
                <span class="min-w-0 truncate">{{ t(group.titleKey) }}</span>
              </div>
            </li>
            <li v-for="item in group.items" :key="item.tab">
              <a :class="configNavLinkClass(item.tab)" @click="selectConfigNavTab(item.tab)">
                <AppIcon :name="item.icon" class="h-4 w-4 shrink-0" />
                <span class="min-w-0 truncate">{{ item.labelKey ? t(item.labelKey) : item.label }}</span>
                <span
                  v-if="item.tab === 'about' && props.hasAvailableUpdate"
                  class="ml-auto inline-flex h-2.5 w-2.5 shrink-0 rounded-full bg-error"
                  :title="t('about.updateAvailableBadge')"
                ></span>
              </a>
            </li>
          </template>
        </ul>
      </OverlayScrollArea>
      <div class="border-t border-base-300/60 p-2 shrink-0">
        <button
          class="btn btn-ghost btn-md w-full justify-start gap-2 text-base-content hover:text-base-content"
          type="button"
          :title="t('config.welcome.simpleSetupTitle')"
          @click="emit('update:simpleSetupMode', true)"
        >
          <AppIcon name="sparkles" class="h-4 w-4 shrink-0" />
          <span class="truncate">{{ t("config.welcome.simpleSetupTitle") }}</span>
        </button>
      </div>
    </aside>

    <Transition name="pai-config-drawer-mask">
      <div
        v-if="configDrawerOpen"
        class="fixed inset-0 z-30 bg-black/40 md:hidden"
        @click="configDrawerOpen = false"
      ></div>
    </Transition>
    <Transition name="pai-config-drawer">
      <aside
        v-if="configDrawerOpen"
        class="fixed inset-y-0 left-0 z-40 flex h-full w-60 flex-col bg-base-200 px-2 shadow-xl md:hidden"
      >
        <OverlayScrollArea class="min-h-0 flex-1" scroller-class="pr-1 h-full">
          <ul class="menu w-full gap-0.5 px-2 pt-2 pb-6 [&>li>a]:w-full">
            <template v-for="(group, groupIndex) in CONFIG_NAV_GROUPS" :key="group.id">
              <li class="menu-title px-1 pb-0.5" :class="groupIndex > 0 ? 'pt-2.5' : 'pt-1'">
                <div
                  class="px-1.5 py-1 text-xs font-medium tracking-wider text-base-content/50 uppercase select-none"
                >
                  <span class="min-w-0 truncate">{{ t(group.titleKey) }}</span>
                </div>
              </li>
              <li v-for="item in group.items" :key="item.tab">
                <a :class="configNavLinkClass(item.tab)" @click="selectConfigNavTab(item.tab)">
                  <AppIcon :name="item.icon" class="h-4 w-4 shrink-0" />
                  <span class="min-w-0 truncate">{{ item.labelKey ? t(item.labelKey) : item.label }}</span>
                  <span
                    v-if="item.tab === 'about' && props.hasAvailableUpdate"
                    class="ml-auto inline-flex h-2.5 w-2.5 shrink-0 rounded-full bg-error"
                    :title="t('about.updateAvailableBadge')"
                  ></span>
                </a>
              </li>
            </template>
          </ul>
        </OverlayScrollArea>
        <div class="border-t border-base-300/60 p-2 shrink-0">
          <button
            class="btn btn-ghost btn-md w-full justify-start gap-2 text-base-content hover:text-base-content"
            type="button"
            :title="t('config.welcome.simpleSetupTitle')"
            @click="configDrawerOpen = false; emit('update:simpleSetupMode', true)"
          >
            <AppIcon name="sparkles" class="h-4 w-4 shrink-0" />
            <span class="truncate">{{ t("config.welcome.simpleSetupTitle") }}</span>
          </button>
        </div>
      </aside>
    </Transition>

    <div class="pai-config-pane flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      <div class="flex shrink-0 items-center gap-2 border-b border-base-300 bg-base-100/80 px-3 py-2 md:hidden">
        <button
          class="btn btn-square btn-ghost btn-md"
          :aria-label="t('config.openNavigation')"
          :title="t('config.openNavigation')"
          @click="configDrawerOpen = true"
        >
          <AppIcon name="menu" class="h-4 w-4" />
        </button>
        <div class="min-w-0 truncate text-sm font-medium">{{ activeConfigTabTitle }}</div>
      </div>

      <div class="flex min-h-0 flex-1 min-w-0 flex-col overflow-hidden">
      <Transition name="pai-config-content" mode="out-in">
        <div :key="props.simpleSetupMode ? 'simple-setup' : props.configTab" class="flex min-h-0 flex-1 min-w-0 flex-col overflow-hidden">
      <SimpleSetupPanel
        v-if="props.simpleSetupMode"
        class="flex min-h-0 flex-1"
        :set-status-action="setStatusAction"
        @switch-to-advanced="emit('update:simpleSetupMode', false)"
      />
      <div v-else-if="props.configTab === 'conversationData'" class="flex-1 min-h-0">
        <PaiConversationDataTab
          :user-alias="props.userAlias"
          :persona-name-map="props.personaNameMap"
          :current-theme="currentTheme"
          :set-status-action="setStatusAction"
        />
      </div>

      <div v-else-if="props.configTab === 'userProfile'" class="flex-1 min-h-0">
        <UserProfileTab
          :persona="props.userPersona"
          :avatar-url="props.userPersonaAvatarUrl"
          :avatar-saving="avatarSaving"
          :avatar-error="avatarError"
          :persona-saving="personaSaving"
          :persona-dirty="personaDirty"
          @open-avatar-editor="openAvatarEditorForUser"
          @save-personas="$emit('savePersonas')"
          @reset-personas="$emit('resetPersonas')"
          @back="requestTabChange('chatSettings')"
        />
      </div>

      <div v-else-if="props.configTab === 'api'" class="flex-1 min-h-0">
        <ApiTab
          :config="config"
          :base-url-reference="baseUrlReference"
          :refreshing-models="refreshingModels"
          :model-options="modelOptions"
          :model-refresh-ok="modelRefreshOk"
          :model-refresh-error="modelRefreshError"
          :config-dirty="configDirty"
          :saving-config="savingConfig"
          :save-api-config-action="props.saveConfigAction"
          :restore-api-config-action="props.restoreConfigAction"
          :normalize-api-bindings-action="normalizeApiBindingsAction"
          :last-saved-config-json="props.lastSavedConfigJson"
          :set-status-action="setStatusAction"
          @refresh-models="(provider, options) => $emit('refreshModels', provider, options)"
        />
      </div>

      <div v-else-if="props.configTab === 'mcp'" class="flex-1 min-h-0">
        <McpTab :set-status-action="setStatusAction" />
      </div>

      <div v-else-if="props.configTab === 'skill'" class="flex-1 min-h-0">
        <SkillTab />
      </div>

      <div v-else-if="props.configTab === 'catalog'" class="flex-1 min-h-0">
        <CatalogTab />
      </div>

      <div v-else-if="props.configTab === 'persona'" class="flex-1 min-h-0">
        <PersonaTab
          :personas="personas"
          :persona-avatar-url-map="props.personaAvatarUrlMap"
          :assistant-personas="assistantPersonas"
          :persona-editor-id="personaEditorId"
          :selected-persona="selectedPersona"
          :selected-persona-avatar-url="selectedPersonaAvatarUrl"
          :avatar-saving="avatarSaving"
          :avatar-error="avatarError"
          :persona-saving="personaSaving"
          :persona-dirty="personaDirty"
          :config-saving="savingConfig"
          :api-providers="props.config?.apiProviders ?? []"
          :expert-api-config-id="props.config?.expertApiConfigId ?? ''"
          :tool-review-api-config-id="props.config?.toolReviewApiConfigId ?? ''"
          :set-status-action="setStatusAction"
          @update:persona-editor-id="$emit('update:personaEditorId', $event)"
          @add-persona="$emit('addPersona')"
          @remove-selected-persona="$emit('removeSelectedPersona')"
          @reset-personas="$emit('resetPersonas')"
          @open-avatar-editor="openAvatarEditorForSelected"
          @import-persona-memories="$emit('importPersonaMemories', $event)"
          @save-personas="$emit('savePersonas')"
        />
      </div>

      <div v-else-if="props.configTab === 'subagent'" class="flex-1 min-h-0">
        <SubagentTab
          :personas="personas"
          :persona-avatar-url-map="props.personaAvatarUrlMap"
          :api-providers="props.config?.apiProviders ?? []"
          :avatar-saving="avatarSaving"
          :persona-saving="personaSaving"
          :persona-dirty="personaDirty"
          @open-avatar-editor="openAvatarEditorForAgent($event.agentId)"
          @reset-personas="$emit('resetPersonas')"
          @save-personas="$emit('savePersonas')"
          @add-subagent="$emit('addSubagent')"
          @remove-subagent="$emit('removeSubagent', $event)"
        />
      </div>

      <div v-else-if="props.configTab === 'remoteIm'" class="flex-1 min-h-0">
        <RemoteImTab
          :config="config"
          :personas="personas"
          :persona-avatar-url-map="props.personaAvatarUrlMap"
          :save-config-action="saveConfigAction"
          :set-status-action="setStatusAction"
        />
      </div>

      <SettingsStickyLayout v-else>
          <UsageTab
            v-if="props.configTab === 'welcome'"
            :config="config"
            @jump="$emit('update:configTab', $event)"
            @start-chat="$emit('start-chat')"
            @open-quick-setup="emit('update:simpleSetupMode', true)"
          />

          <HotkeyTab
            v-else-if="props.configTab === 'hotkey'"
            :config="config"
            @capture-hotkey="$emit('captureHotkey', $event)"
            @update:record-hotkey="onRecordHotkeyChanged"
          />

          <PaiRedactionTab
            v-else-if="props.configTab === 'redaction'"
            :rules="config.redaction"
            :saving-config="savingConfig"
            :config-dirty="configDirty"
            :save-config-action="saveConfigAction"
          />

          <ChatSettingsTab
            v-else-if="props.configTab === 'chatSettings'"
            :config="config"
            :stt-capable-api-configs="sttCapableApiConfigs"
            :pdf-read-mode="pdfReadMode"
            :tool-statuses="toolStatuses"
            :saving-config="savingConfig"
            :save-config-action="saveConfigAction"
            :set-status-action="setStatusAction"
            :user-persona="props.userPersona"
            :user-persona-avatar-url="props.userPersonaAvatarUrl"
            :hotkey-test-recording="hotkeyTestRecording"
            :hotkey-test-recording-ms="hotkeyTestRecordingMs"
            :hotkey-test-audio-ready="hotkeyTestAudioReady"
            :microphone-permission-state="microphonePermissionState"
            :microphone-permission-requesting="microphonePermissionRequesting"
            :background-voice-screenshot-keywords="backgroundVoiceScreenshotKeywords"
            :background-voice-screenshot-mode="backgroundVoiceScreenshotMode"
            @update:pdf-read-mode="$emit('update:pdfReadMode', $event)"
            @patch-conversation-api-settings="$emit('patchConversationApiSettings', $event)"
            @patch-chat-settings="$emit('patchChatSettings', $event)"
            @open-user-profile="requestTabChange('userProfile')"
            @start-hotkey-record-test="$emit('startHotkeyRecordTest')"
            @stop-hotkey-record-test="$emit('stopHotkeyRecordTest')"
            @play-hotkey-record-test="$emit('playHotkeyRecordTest')"
            @request-microphone-permission="$emit('requestMicrophonePermission')"
            @update:record-background-wake-enabled="onRecordBackgroundWakeChanged"
            @update:min-record-seconds="onMinRecordSecondsChanged"
            @update:max-record-seconds="onMaxRecordSecondsChanged"
            @update:background-voice-screenshot-keywords="$emit('update:backgroundVoiceScreenshotKeywords', $event)"
            @update:background-voice-screenshot-mode="$emit('update:backgroundVoiceScreenshotMode', $event)"
          />
          <NotificationTab
            v-else-if="props.configTab === 'notification'"
            :config="config"
            :saving-config="savingConfig"
            :save-config-action="saveConfigAction"
            :last-saved-config-json="lastSavedConfigJson"
          />
          <NetworkAccessTab
            v-else-if="props.configTab === 'networkAccess'"
            :config="config"
            :saving-config="savingConfig"
            :save-config-action="saveConfigAction"
            :last-saved-config-json="lastSavedConfigJson"
          />
          <MemoryTab
            v-else-if="props.configTab === 'memory'"
            :sync-locked="memorySyncLocked"
            :set-status-action="setStatusAction"
            @sync-lock-change="onMemorySyncLockChange"
          />

          <LogTab
            v-else-if="props.configTab === 'logs'"
            :config="config"
            :open-conversation-list="() => $emit('openConversationList')"
            :open-prompt-preview="() => $emit('openPromptPreview')"
            :open-system-prompt-preview="() => $emit('openSystemPromptPreview')"
            :save-config-action="saveConfigAction"
          />

          <AppearanceTab
            v-else-if="props.configTab === 'appearance'"
            :ui-language="uiLanguage"
            :ui-font="uiFont"
            :code-font="codeFont"
            :locale-options="localeOptions"
            :current-theme="currentTheme"
            :theme-mode="themeMode"
            :theme-source="themeSource"
            :preset-light-theme="presetLightTheme"
            :preset-dark-theme="presetDarkTheme"
            :generated-theme-controls="generatedThemeControls"
            :generated-light-tokens="generatedLightTokens"
            :generated-dark-tokens="generatedDarkTokens"
            @update:ui-language="$emit('update:uiLanguage', $event)"
            @update:ui-font="$emit('update:uiFont', $event)"
            @update:code-font="$emit('update:codeFont', $event)"
            @set-theme-mode="$emit('setThemeMode', $event)"
            @set-theme-source="$emit('setThemeSource', $event)"
            @set-preset-theme="(side, value) => $emit('setPresetTheme', side, value)"
            @update-generated-theme-controls="$emit('updateGeneratedThemeControls', $event)"
            @reset-generated-theme="$emit('resetGeneratedTheme')"
          />

          <StorageTab
            v-else-if="props.configTab === 'storage'"
          />

          <PaiImportExportTab
            v-else-if="props.configTab === 'importExport'"
          />

          <AboutTab
            v-else-if="props.configTab === 'about'"
            :github-update-method="props.config.githubUpdateMethod || 'auto'"
            :checking-update="checkingUpdate"
            :current-theme="currentTheme"
            @update:github-update-method="$emit('update:githubUpdateMethod', $event)"
            @check-update="$emit('checkUpdate')"
            @open-github="$emit('openGithub')"
          />
      </SettingsStickyLayout>
        </div>
      </Transition>
    </div>
    </div>
  </div>

    <!-- Dialogs -->

    <input ref="avatarFileInput" type="file" accept="image/*" class="hidden" @change="onAvatarFilePicked" />
    <dialog ref="avatarEditorDialog" class="modal">
    <div class="modal-box p-3 max-w-sm">
      <h3 class="text-sm font-semibold mb-2">{{ t("config.persona.editAvatar") }}</h3>
      <div class="rounded border border-base-300 bg-base-100 p-3">
        <div class="flex items-center gap-3">
          <div v-if="avatarEditorAvatarUrl" class="avatar">
            <div class="w-14 rounded-full">
              <img :src="avatarEditorAvatarUrl" :alt="avatarEditorName" :title="avatarEditorName" />
            </div>
          </div>
          <div v-else class="avatar placeholder">
            <div class="bg-neutral text-neutral-content w-14 rounded-full">
              <span>{{ avatarInitial(avatarEditorName) }}</span>
            </div>
          </div>
          <div class="text-sm opacity-70 break-all">{{ avatarEditorName }}</div>
        </div>
        <div class="mt-3 flex flex-wrap gap-2">
          <button class="btn btn-md" :disabled="!avatarEditorTargetId || avatarSaving" @click="openAvatarPickerForEditor">{{ t("config.persona.uploadAvatar") }}</button>
          <button class="btn btn-md" :disabled="!avatarEditorTargetId || avatarSaving || avatarGenerating" @click="generateAvatarForEditor">
            <span v-if="avatarGenerating" class="loading loading-spinner loading-xs"></span>
            {{ avatarGenerating ? t("config.persona.avatarGenerating") : t("config.persona.avatarGenerate") }}
          </button>
          <button class="btn btn-md btn-ghost" :disabled="!avatarEditorTargetHasAvatar || avatarSaving" @click="clearAvatarFromEditor">{{ t("config.persona.clearAvatar") }}</button>
        </div>
        <div class="mt-2 text-xs opacity-60">{{ t("config.persona.pasteImageHint") }}</div>
        <div v-if="cropError || avatarError" class="mt-2 text-sm text-error break-all">{{ cropError || avatarError }}</div>
      </div>
      <div class="modal-action mt-2">
        <button class="btn btn-md btn-ghost" @click="closeAvatarEditor">{{ t("common.close") }}</button>
      </div>
    </div>
    <form method="dialog" class="modal-backdrop">
      <button aria-label="close">close</button>
    </form>
    </dialog>
    <AvatarCropDialog
      :open="cropOpen"
      :source="cropSource"
      :saving="avatarSaving"
      :error="cropError || avatarError"
      @update:open="onCropOpenChange"
      @confirm="onCropConfirmed"
    />
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { ModelRefreshOptions } from "../utils/model-catalog";
import type { ApiConfigItem, ApiProviderConfigItem, AppConfig, ChatSettingsPatch, ConversationApiSettingsPatch, ImageGenerationResult, PersonaProfile, ToolLoadStatus } from "../../../types/app";
import { invokeTauri, readTransportChatImage } from "../../../services/tauri-api";
import type { GeneratedThemeControls, GeneratedThemeTokens, ThemeMode, ThemeModeKind, ThemeSourceKind } from "../../shell/theme/theme-types";
import type { StatusTone } from "../../shell/composables/use-app-core";
import SettingsStickyLayout from "../components/SettingsStickyLayout.vue";
import type { ConfigSearchResult, ConfigSearchTab } from "../search/config-search";
import AvatarCropDialog from "../components/AvatarCropDialog.vue";
import UsageTab from "./config-tabs/UsageTab.vue";
import HotkeyTab from "./config-tabs/HotkeyTab.vue";
import ApiTab from "./config-tabs/ApiTab.vue";
import McpTab from "./config-tabs/McpTab.vue";
import SkillTab from "./config-tabs/SkillTab.vue";
import CatalogTab from "./config-tabs/CatalogTab.vue";
import PersonaTab from "./config-tabs/PersonaTab.vue";
import SubagentTab from "./config-tabs/SubagentTab.vue";
// 组件库已从设置页移出，改为 dev 下独立访问 /demo.html（src/features/dev-gallery/）。
import PaiRedactionTab from "./config-tabs/PaiRedactionTab.vue";
import ChatSettingsTab from "./config-tabs/ChatSettingsTab.vue";
import UserProfileTab from "./config-tabs/UserProfileTab.vue";
import NotificationTab from "./config-tabs/NotificationTab.vue";
import NetworkAccessTab from "./config-tabs/NetworkAccessTab.vue";
import RemoteImTab from "./config-tabs/RemoteImTab.vue";
import MemoryTab from "./config-tabs/MemoryTab.vue";
import LogTab from "./config-tabs/LogTab.vue";
import AppearanceTab from "./config-tabs/AppearanceTab.vue";
import StorageTab from "./config-tabs/StorageTab.vue";
import PaiImportExportTab from "./config-tabs/PaiImportExportTab.vue";
import PaiConversationDataTab from "./config-tabs/PaiConversationDataTab.vue";
import AboutTab from "./config-tabs/AboutTab.vue";
import SimpleSetupPanel from "./config-tabs/SimpleSetupPanel.vue";
import { toErrorMessage } from "../../../utils/error";
import AppIcon from "../../shared/components/AppIcon.vue";
import type { AppIconName } from "../../shared/icons/icon-map";
import OverlayScrollArea from "../../shared/components/OverlayScrollArea.vue";
import { useUnsavedChangesGuard } from "../composables/use-unsaved-changes-guard";
import type { ConfigTab } from "../types/config-tab";

type AvatarTarget = { agentId: string };
type ConfigNavItem = {
  tab: ConfigTab;
  icon: AppIconName;
  labelKey?: string;
  label?: string;
};
type ConfigNavGroup = {
  id: string;
  titleKey: string;
  items: ConfigNavItem[];
};
const CONFIG_NAV_GROUPS: ConfigNavGroup[] = [
  {
    id: "general",
    titleKey: "config.navGroups.general",
    items: [
      { tab: "chatSettings", icon: "star", labelKey: "config.tabs.chatSettings" },
      { tab: "redaction", icon: "shield-check", labelKey: "config.tabs.redaction" },
      { tab: "appearance", icon: "palette", labelKey: "config.tabs.appearance" },
      { tab: "hotkey", icon: "keyboard", labelKey: "config.tabs.hotkey" },
      { tab: "notification", icon: "bell", labelKey: "config.tabs.notification" },
    ],
  },
  {
    id: "agents",
    titleKey: "config.navGroups.agents",
    items: [
      { tab: "persona", icon: "user", labelKey: "config.tabs.persona" },
      // 子智能体单列一页：它们是固定三个、提示词只读，与人格页的可编辑项不是一回事。
      { tab: "subagent", icon: "git-branch", labelKey: "config.tabs.subagent" },
      { tab: "memory", icon: "database", labelKey: "config.tabs.memory" },
    ],
  },
  {
    id: "modelsExtensions",
    titleKey: "config.navGroups.modelsExtensions",
    items: [
      { tab: "api", icon: "cpu", labelKey: "config.tabs.api" },
      { tab: "mcp", icon: "puzzle", labelKey: "config.tabs.mcp" },
      { tab: "skill", icon: "code", labelKey: "config.tabs.skill" },
      { tab: "catalog", icon: "store", labelKey: "config.tabs.catalog" },
    ],
  },
  {
    id: "remote",
    titleKey: "config.navGroups.remote",
    items: [
      { tab: "networkAccess", icon: "wifi", labelKey: "config.tabs.networkAccess" },
      { tab: "remoteIm", icon: "customer-service", labelKey: "config.tabs.remoteIm" },
    ],
  },
  {
    id: "dataMaintenance",
    titleKey: "config.navGroups.dataMaintenance",
    items: [
      { tab: "importExport", icon: "arrow-left-right", labelKey: "config.tabs.importExport" },
      { tab: "welcome", icon: "gantt-chart", labelKey: "config.tabs.welcome" },
      { tab: "conversationData", icon: "archive", labelKey: "config.tabs.conversationData" },
    ],
  },
  {
    id: "system",
    titleKey: "config.navGroups.system",
    items: [
      { tab: "storage", icon: "hard-drive", labelKey: "config.tabs.storage" },
      { tab: "logs", icon: "scroll-text", labelKey: "config.tabs.logs" },
      { tab: "about", icon: "info", labelKey: "config.tabs.about" },
    ],
  },
];

const CONFIG_NAV_ITEMS: ConfigNavItem[] = CONFIG_NAV_GROUPS.flatMap((group) => group.items);

// ==================== 侧边栏搜索 ====================

const configSearchRootRef = ref<HTMLElement | null>(null);
const configSearchOpen = ref(false);

function onConfigSearchInput(event: Event) {
  emit("update:configSearchQuery", (event.target as HTMLInputElement).value);
  configSearchOpen.value = true;
}

function selectConfigSearchResult(tab: ConfigSearchTab) {
  emit("selectConfigSearchResult", tab);
  configSearchOpen.value = false;
}

function onConfigSearchKeydown(event: KeyboardEvent) {
  const results = props.configSearchResults || [];
  if (event.key === "Enter" && results.length > 0) {
    event.preventDefault();
    selectConfigSearchResult(results[0].tab);
    return;
  }
  if (event.key === "Escape") {
    event.preventDefault();
    configSearchOpen.value = false;
  }
}

/** 点到搜索区以外就收起结果，避免它挂在侧栏上挡着导航。 */
function handleConfigSearchPointerDown(event: PointerEvent) {
  const target = event.target as Node | null;
  const root = configSearchRootRef.value;
  if (configSearchOpen.value && root && target && !root.contains(target)) {
    configSearchOpen.value = false;
  }
}

const props = defineProps<{
  config: AppConfig;
  configTab: ConfigTab;
  simpleSetupMode?: boolean;
  /** 侧边栏顶部搜索框的输入与结果，搜索并跳转到某个设置页 */
  configSearchQuery?: string;
  configSearchResults?: ConfigSearchResult[];
  configSearchPlaceholder?: string;
  uiLanguage: "zh-CN" | "en-US" | "zh-TW";
  uiFont?: string;
  codeFont?: string;
  localeOptions: Array<{ value: "zh-CN" | "en-US" | "zh-TW"; label: string }>;
  currentTheme: string;
  themeMode: ThemeModeKind;
  themeSource: ThemeSourceKind;
  presetLightTheme: string;
  presetDarkTheme: string;
  generatedThemeControls: GeneratedThemeControls;
  generatedLightTokens: GeneratedThemeTokens;
  generatedDarkTokens: GeneratedThemeTokens;
  selectedApiConfig: ApiConfigItem | null;
  baseUrlReference: string;
  refreshingModels: boolean;
  modelOptions: string[];
  modelRefreshOk: boolean;
  modelRefreshError: string;
  toolStatuses: ToolLoadStatus[];
  personas: PersonaProfile[];
  personaAvatarUrlMap: Record<string, string>;
  assistantPersonas: PersonaProfile[];
  userPersona: PersonaProfile | null;
  personaEditorId: string;
  pdfReadMode: "text" | "image";
  backgroundVoiceScreenshotKeywords: string;
  backgroundVoiceScreenshotMode: "desktop" | "focused_window";
  selectedPersona: PersonaProfile | null;
  toolPersona: PersonaProfile | null;
  selectedPersonaAvatarUrl: string;
  userPersonaAvatarUrl: string;
  sttCapableApiConfigs: ApiConfigItem[];
  avatarSaving: boolean;
  avatarError: string;
  personaSaving: boolean;
  personaDirty: boolean;
  configDirty: boolean;
  savingConfig: boolean;
  normalizeApiBindingsAction: () => void;
  hotkeyTestRecording: boolean;
  hotkeyTestRecordingMs: number;
  hotkeyTestAudioReady: boolean;
  microphonePermissionState: "granted" | "denied" | "prompt" | "unsupported" | "unknown";
  microphonePermissionRequesting: boolean;
  checkingUpdate: boolean;
  hasAvailableUpdate: boolean;
  saveConfigAction: () => Promise<boolean> | boolean;
  updateRecordHotkeyAction: (value: string) => Promise<boolean> | boolean;
  updateRecordBackgroundWakeEnabledAction: (value: boolean) => Promise<boolean> | boolean;
  restoreConfigAction: () => boolean;
  lastSavedConfigJson: string;
  setStatusAction: (text: string, tone?: StatusTone, sticky?: boolean) => void;
  userAlias: string;
  personaNameMap?: Record<string, string>;
}>();

const emit = defineEmits<{
  (e: "update:configTab", value: ConfigTab): void;
  (e: "update:configSearchQuery", value: string): void;
  (e: "selectConfigSearchResult", tab: ConfigSearchTab): void;
  (e: "update:simpleSetupMode", value: boolean): void;
  (e: "update:uiLanguage", value: string): void;
  (e: "update:uiFont", value: string): void;
  (e: "update:codeFont", value: string): void;
  (e: "update:githubUpdateMethod", value: AppConfig["githubUpdateMethod"]): void;
  (e: "update:personaEditorId", value: string): void;
  (e: "update:pdfReadMode", value: "text" | "image"): void;
  (e: "update:backgroundVoiceScreenshotKeywords", value: string): void;
  (e: "update:backgroundVoiceScreenshotMode", value: "desktop" | "focused_window"): void;
  (e: "patchConversationApiSettings", value: ConversationApiSettingsPatch): void;
  (e: "patchChatSettings", value: ChatSettingsPatch): void;
  (e: "setThemeMode", value: ThemeModeKind): void;
  (e: "setThemeSource", value: ThemeSourceKind): void;
  (e: "setPresetTheme", side: ThemeMode, value: string): void;
  (e: "updateGeneratedThemeControls", value: Partial<GeneratedThemeControls>): void;
  (e: "resetGeneratedTheme"): void;
  (e: "refreshModels", provider: ApiProviderConfigItem | null, options?: ModelRefreshOptions): void;
  (e: "openMemoryViewer"): void;
  (e: "addApiConfig"): void;
  (e: "addPersona"): void;
  (e: "addSubagent"): void;
  (e: "removeSubagent", agentId: string): void;
  (e: "removeSelectedPersona"): void;
  (e: "resetPersonas"): void;
  (e: "savePersonas"): void;
  (e: "importPersonaMemories", value: { agentId: string; file: File }): void;
  (e: "openConversationList"): void;
  (e: "openPromptPreview"): void;
  (e: "openSystemPromptPreview"): void;
  (e: "startHotkeyRecordTest"): void;
  (e: "stopHotkeyRecordTest"): void;
  (e: "playHotkeyRecordTest"): void;
  (e: "requestMicrophonePermission"): void;
  (e: "captureHotkey", value: string): void;
  (e: "saveAgentAvatar", value: { agentId: string; mime: string; bytesBase64: string }): void;
  (e: "clearAgentAvatar", value: { agentId: string }): void;
  (e: "checkUpdate"): void;
  (e: "openGithub"): void;
  (e: "start-chat"): void;
}>();

const { t } = useI18n();
const unsavedGuard = useUnsavedChangesGuard();

const avatarFileInput = ref<HTMLInputElement | null>(null);
const avatarEditorDialog = ref<HTMLDialogElement | null>(null);
const cropSource = ref("");
const cropOpen = ref(false);
const cropError = ref("");
const avatarEditorTargetId = ref("");
const avatarGenerating = ref(false);
const configDrawerOpen = ref(false);
const memorySyncLocked = ref(false);
let cropTarget: AvatarTarget | null = null;
const MIN_RECORD_SECONDS = 1;
const MAX_MIN_RECORD_SECONDS = 30;
const MAX_RECORD_SECONDS = 600;

const activeConfigNavItem = computed(() =>
  CONFIG_NAV_ITEMS.find((item) => item.tab === props.configTab)
  ?? CONFIG_NAV_ITEMS.find((item) => item.tab === "welcome")
  ?? null,
);
const activeConfigTabTitle = computed(() => {
  if (props.configTab === "userProfile") return t("config.userProfile.title");
  const item = activeConfigNavItem.value;
  if (!item) return "";
  return item.labelKey ? t(item.labelKey) : (item.label || "");
});

function isConfigNavItemLocked(tab: ConfigTab): boolean {
  return memorySyncLocked.value && tab !== "memory";
}

function configNavLinkClass(tab: ConfigTab) {
  // 简单设置占着内容区时不属于任何导航项，不高亮任何一项，避免点进去看到「当前在这页」的假象。
  // 「个人设定」从常用进入、侧栏没有独立项，停留时仍把常用标成当前项。
  const active = !props.simpleSetupMode
    && (props.configTab === tab || (tab === "chatSettings" && props.configTab === "userProfile"));
  return {
    active,
    "menu-active": active,
    "opacity-50 pointer-events-none": isConfigNavItemLocked(tab),
  };
}

async function selectConfigNavTab(tab: ConfigTab) {
  if (isConfigNavItemLocked(tab)) return;
  // 简单设置和导航项共用同一条导航栏：点任一项都得先退出简单设置，
  // 否则点到当前 tab 时 requestTabChange 会因「tab 没变」直接返回，点了没反应。
  if (props.simpleSetupMode) emit("update:simpleSetupMode", false);
  await requestTabChange(tab);
  configDrawerOpen.value = false;
}

function avatarInitial(name: string): string {
  const text = (name || "").trim();
  if (!text) return "?";
  return text[0].toUpperCase();
}

function openAvatarPicker(target: AvatarTarget) {
  cropTarget = target;
  if (avatarFileInput.value) {
    avatarFileInput.value.value = "";
    avatarFileInput.value.click();
  }
}

function openAvatarEditorForSelected() {
  if (!props.selectedPersona) return;
  openAvatarEditorForAgent(props.selectedPersona.id);
}

function openAvatarEditorForUser() {
  if (!props.userPersona) return;
  openAvatarEditorForAgent(props.userPersona.id);
}

// 头像编辑器按目标 id 打开：人格页用当前选中项，子智能体页传自己的 id。
// 保存链路仍走既有的 saveAgentAvatar / clearAgentAvatar，不新增命令。
function openAvatarEditorForAgent(targetId: string) {
  const id = String(targetId || "").trim();
  if (!id) return;
  avatarEditorTargetId.value = id;
  cropTarget = { agentId: id };
  cropError.value = "";
  avatarEditorDialog.value?.showModal();
}

function closeAvatarEditor() {
  avatarEditorDialog.value?.close();
}

function openAvatarPickerForEditor() {
  if (!avatarEditorTargetId.value) return;
  openAvatarPicker({ agentId: avatarEditorTargetId.value });
}

function ensureEditorCropTarget() {
  if (cropTarget || !avatarEditorTargetId.value) return;
  cropTarget = { agentId: avatarEditorTargetId.value };
}

function clearAvatarFromEditor() {
  if (!avatarEditorTargetId.value) return;
  emit("clearAgentAvatar", { agentId: avatarEditorTargetId.value });
}

function avatarGenerationPrompt(): string {
  const target = avatarEditorTarget();
  const name = String(target?.name || "").trim() || t("config.persona.avatarFallbackName");
  const setting = String(target?.summary || "").trim()
    || String(target?.systemPrompt || "").trim().slice(0, 300);
  const description = setting ? `设定：${setting}。` : "";
  return `为人工智能助手「${name}」生成一张头像。${description}单一主体居中，正方形构图，裁成圆形后主体仍完整，干净简洁的背景，配色克制，不要出现文字、水印或拼贴。`;
}

async function generateAvatarForEditor() {
  if (!avatarEditorTargetId.value || avatarGenerating.value) return;
  ensureEditorCropTarget();
  if (!cropTarget) return;
  cropError.value = "";
  avatarGenerating.value = true;
  try {
    const result = await invokeTauri<ImageGenerationResult>("generate_image", {
      request: { prompt: avatarGenerationPrompt(), n: 1 },
    });
    const relativePath = String(result?.images?.[0]?.relativePath || "").trim();
    if (!relativePath) throw new Error(t("config.persona.avatarGenerateEmpty"));
    // 生图产物落在 Assistant Space：预览命令只认这个前缀，裸相对路径会按进程工作目录解析。
    const preview = await readTransportChatImage({ path: `{Assistant Space}/${relativePath}`, original: true });
    const dataUrl = String(preview?.dataUrl || "").trim();
    if (!dataUrl) throw new Error(t("config.persona.avatarGenerateReadFailed"));
    cropSource.value = await downscaleDataUrl(dataUrl, 1024);
    cropOpen.value = true;
  } catch (error) {
    cropError.value = t("config.persona.avatarGenerateFailed", { err: toErrorMessage(error) });
  } finally {
    avatarGenerating.value = false;
  }
}

function avatarById(id: string): PersonaProfile | null {
  return props.personas.find((p) => p.id === id) ?? null;
}

const avatarEditorTarget = () => avatarById(avatarEditorTargetId.value);

const avatarEditorName = computed(() => avatarEditorTarget()?.name || t("config.persona.avatarFallbackName"));
const avatarEditorAvatarUrl = computed(() => {
  const target = avatarEditorTarget();
  if (!target) return "";
  if (target.id === props.userPersona?.id) return props.userPersonaAvatarUrl;
  if (target.id === props.selectedPersona?.id) return props.selectedPersonaAvatarUrl;
  // 子智能体等「不在人格页当前选中项里」的目标：用页面已有的头像映射兜底，
  // 否则有头像的目标会显示成占位符，且「移除头像」按钮被禁成假的。
  return props.personaAvatarUrlMap?.[target.id] || "";
});
const avatarEditorTargetHasAvatar = computed(() => !!avatarEditorTarget()?.avatarPath);

async function readFileAsDataUrl(file: File): Promise<string> {
  return await new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result || ""));
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
}

async function loadImage(dataUrl: string): Promise<HTMLImageElement> {
  return await new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error("load image failed"));
    img.src = dataUrl;
  });
}

async function downscaleDataUrl(dataUrl: string, maxSide = 1024): Promise<string> {
  const img = await loadImage(dataUrl);
  const w = img.naturalWidth || img.width;
  const h = img.naturalHeight || img.height;
  if (w <= maxSide && h <= maxSide) return dataUrl;
  const scale = Math.min(1, maxSide / Math.max(w, h));
  const targetW = Math.max(1, Math.round(w * scale));
  const targetH = Math.max(1, Math.round(h * scale));
  const canvas = document.createElement("canvas");
  canvas.width = targetW;
  canvas.height = targetH;
  const ctx = canvas.getContext("2d");
  if (!ctx) return dataUrl;
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(img, 0, 0, targetW, targetH);
  return canvas.toDataURL("image/webp", 0.9);
}

function onCropOpenChange(open: boolean) {
  cropOpen.value = open;
  if (!open) {
    // 裁剪目标随本次裁剪作废：下次选图或粘贴重新认领，避免头像存到上一个人格
    cropTarget = null;
  }
}

function onCropConfirmed(payload: { mime: string; bytesBase64: string }) {
  if (!cropTarget) return;
  emit("saveAgentAvatar", { agentId: cropTarget.agentId, ...payload });
}

// `config` is a shared reactive object from the root app state.
// Direct mutation here is intentional and immediately reflected upstream.
async function onRecordHotkeyChanged(value: string) {
  const next = String(value || "").trim();
  if (props.config.recordHotkey === next) return;
  await Promise.resolve(props.updateRecordHotkeyAction(next));
}

async function onRecordBackgroundWakeChanged(value: boolean) {
  const next = !!value;
  if (!!props.config.recordBackgroundWakeEnabled === next) return;
  await Promise.resolve(props.updateRecordBackgroundWakeEnabledAction(next));
}

function onMinRecordSecondsChanged(value: number) {
  const next = Math.max(MIN_RECORD_SECONDS, Math.min(MAX_MIN_RECORD_SECONDS, Math.round(Number(value) || MIN_RECORD_SECONDS)));
  props.config.minRecordSeconds = next;
  if (props.config.maxRecordSeconds < next) {
    props.config.maxRecordSeconds = next;
  }
}

function onMaxRecordSecondsChanged(value: number) {
  const next = Math.max(
    props.config.minRecordSeconds,
    Math.min(MAX_RECORD_SECONDS, Math.round(Number(value) || props.config.minRecordSeconds)),
  );
  props.config.maxRecordSeconds = next;
}

async function requestTabChange(nextTab: ConfigTab) {
  if (memorySyncLocked.value && nextTab !== "memory") {
    return;
  }
  if (nextTab === props.configTab) {
    return;
  }
  const allow = await unsavedGuard.confirmLeaveIfDirty();
  if (!allow) return;

  emit("update:configTab", nextTab);
}

function onMemorySyncLockChange(locked: boolean) {
  memorySyncLocked.value = !!locked;
}

async function onAvatarFilePicked(event: Event) {
  const input = event.target as HTMLInputElement;
  const file = input.files?.[0];
  if (!file) return;
  void processAvatarFile(file);
}

async function processAvatarFile(file: File) {
  ensureEditorCropTarget();
  if (!cropTarget) return;
  cropError.value = "";
  try {
    const dataUrl = await readFileAsDataUrl(file);
    cropSource.value = await downscaleDataUrl(dataUrl, 1024);
    cropOpen.value = true;
  } catch (e) {
    cropError.value = t("config.persona.avatarReadFailed", { err: String(e) });
  }
}

function handleAvatarPaste(event: ClipboardEvent) {
  if (!avatarEditorDialog.value?.open) return;
  const items = event.clipboardData?.items;
  if (!items || items.length === 0) {
    cropError.value = t("config.persona.pasteNoImage");
    return;
  }
  const imageItem = Array.from(items).find((item) => item.type.startsWith("image/"));
  if (!imageItem) {
    cropError.value = t("config.persona.pasteNoImage");
    return;
  }
  const file = imageItem.getAsFile();
  if (!file) {
    cropError.value = t("config.persona.pasteReadFailed");
    return;
  }
  event.preventDefault();
  event.stopPropagation();
  void processAvatarFile(file);
}

onMounted(() => {
  window.addEventListener("paste", handleAvatarPaste);
  document.addEventListener("pointerdown", handleConfigSearchPointerDown);
});

onBeforeUnmount(() => {
  window.removeEventListener("paste", handleAvatarPaste);
  document.removeEventListener("pointerdown", handleConfigSearchPointerDown);
});
</script>
