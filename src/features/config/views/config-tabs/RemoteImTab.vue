<template>
  <SettingsPageShell area="remote" :class="{ 'qq-details': isQq && inDetailMode }"
    :breadcrumb="remoteImBreadcrumb"
    :tabs="detailTabs"
    :tab="detailTab"
    @update:tab="onDetailTabChange"
  >
    <template #actions>
      <!-- 渠道设置面：查看日志 / 刷新 / 保存（只在渠道有改动时出现） -->
      <div
        v-if="inDetailMode && selectedChannel && !isQq && detailTab === 'channel'"
        class="flex flex-wrap items-center gap-2"
      >
        <button
          class="btn btn-md btn-ghost gap-1.5 text-base-content/70 hover:text-base-content"
          type="button"
          :title="t('config.remoteIm.viewLogs')"
          @click="openChannelLogsModalForChannel(selectedChannel.id)"
        >
          <AppIcon name="scroll-text" class="h-4 w-4" />
          <span>{{ t("config.remoteIm.viewLogs") }}</span>
        </button>
        <button
          class="btn btn-md btn-ghost gap-1.5 text-base-content/70 hover:text-base-content"
          type="button"
          :title="t('common.refresh')"
          :disabled="contactsLoading"
          @click="refreshContacts"
        >
          <AppIcon name="refresh-cw" class="h-4 w-4" :class="{ 'animate-spin': contactsLoading }" />
          <span>{{ t("common.refresh") }}</span>
        </button>
        <button
          v-if="channelDirty"
          class="btn btn-md btn-primary gap-1.5"
          type="button"
          :disabled="saving || isChannelOperationBusy(selectedChannel.id)"
          :title="t('common.save')"
          @click="saveChannels"
        >
          <span v-if="saving" class="loading loading-spinner loading-xs"></span>
          <AppIcon name="save" v-else class="h-4 w-4" />
          <span>{{ t("common.save") }}</span>
        </button>
      </div>

      <!-- 联系人面页头只有群聊行为；添加分组在列表尾部，搜索已去掉 -->
      <div
        v-else-if="inDetailMode && selectedChannel && isQq && detailTab === 'contacts'"
      >
        <ChannelBehaviorSettingsModal :channel="selectedChannel" :qq-group-behavior="qqDraft.group.behavior"
          :full-messages="!!qqCapabilities?.groupFullMessages" :save-config-action="props.saveConfigAction"
          :set-status-action="props.setStatusAction" @apply-group="qqDraft.group.behavior = $event" />
      </div>
      <div v-else-if="inDetailMode && selectedChannel && !isQq"
        class="flex flex-wrap items-center gap-2"
      >
        <ChannelBehaviorSettingsModal
          v-if="selectedChannel"
          :channel="selectedChannel"
          :save-config-action="props.saveConfigAction"
          :set-status-action="props.setStatusAction"
        />

      </div>
    </template>

    <!-- 主体区域切换：一级卡片列表 ↔ 二级详情页 -->
    <Transition name="pai-config-content" mode="out-in">
      <!-- 二级：两个设置面靠 shell 的 tabs 切换，内容整块摊开，不折叠 -->
      <div v-if="inDetailMode && selectedChannel" :key="'detail-body-' + selectedChannel.id">
        <div v-if="isQq" class="grid min-w-0 gap-2 pb-3">
          <div class="flex flex-wrap items-center gap-2">
            <span class="min-w-0 truncate text-sm font-semibold">{{ selectedChannel.name }}</span>
            <template v-if="detailTab === 'channel'">
              <label class="flex items-center gap-2 text-xs">
                <input type="checkbox" class="toggle toggle-sm" :checked="selectedChannel.enabled" :disabled="saving || qqBusy" @change="toggleSelectedChannelEnabled(!selectedChannel.enabled)" />
                {{ getChannelStatusInfo(selectedChannel).text }}
              </label>
              <button type="button" class="btn btn-md btn-ghost gap-1.5" @click="openChannelLogsModalForChannel(selectedChannel.id)">
                <AppIcon name="scroll-text" class="size-4" />{{ t('config.remoteIm.viewLogs') }}
              </button>
            </template>
            <button type="button" class="btn btn-md btn-ghost gap-1.5" :disabled="qqContactSyncBusy || contactsLoading" data-qq="sync" @click="refreshQqOfficialContacts(null)">
              <span v-if="qqContactSyncBusy" class="loading loading-spinner loading-xs" />
              <AppIcon v-else name="refresh-cw" class="size-4" />
              {{ t('config.remoteIm.qqContactSync') }}
            </button>
            <select v-if="detailTab === 'contacts'" v-model="qqDefaults" class="select select-sm w-auto" data-qq="defaults" :aria-label="t('config.remoteIm.qq.defaults')">
              <option :value="null">{{ t('config.remoteIm.qq.defaults') }}</option>
              <option v-for="key in qqDefaultKeys" :key="key" :value="key">{{ t(`config.remoteIm.qq.${key}Defaults`) }}</option>
            </select>
            <div v-if="detailTab === 'contacts' ? qqHasDrafts : channelDirty" class="ml-auto flex flex-wrap items-center gap-2">
              <button v-if="detailTab === 'contacts'" type="button" class="btn btn-md btn-ghost" data-qq="reset"
                :disabled="saving || qqBusy || contactSaving" @click="discardContactChanges">{{ t('common.reset') }}</button>
              <button type="button" class="btn btn-md btn-primary gap-1.5" data-qq="save" :disabled="saving || qqBusy || contactSaving" @click="detailTab === 'contacts' ? saveQqScenes(qqSceneKeys) : saveChannels()">
                <AppIcon name="save" class="size-4" />{{ t('common.save') }}
              </button>
            </div>
          </div>
          <div v-if="detailTab === 'channel'" class="flex flex-wrap gap-x-4 gap-y-1 text-xs text-base-content/65">
            <span v-if="!qqCapabilities">{{ t('config.remoteIm.qq.unknown') }}</span>
            <template v-else>
              <span>{{ t(qqCapabilities.groupFullMessages ? 'config.remoteIm.qq.full' : 'config.remoteIm.qq.limited') }}</span>
              <span>{{ t(qqCapabilities.guildSubscribed ? 'config.remoteIm.qq.subscribed' : 'config.remoteIm.qq.unsubscribed') }}</span>
            </template>
          </div>
          <p v-if="qqContactSyncStatusText" class="break-words text-xs" :class="qqContactSync.phase === 'error' ? 'text-error' : 'text-base-content/65'" role="status">{{ qqContactSyncStatusText }}</p>
          <p v-if="qqError || contactsError || contactGroupError" class="break-all text-xs text-error" role="alert">{{ qqError || contactsError || contactGroupError }}</p>
        </div>
        <!-- 渠道设置面 -->
        <ConfigGroup v-if="detailTab === 'channel'" :title="t('config.remoteIm.channelSettings')">
          <!-- ConfigGroup 内容区只有左右内边距，这里补上下留白，避免字段贴着分界线/卡片底边 -->
          <div class="space-y-4 py-3">
            <!-- 渠道名称与平台类型 -->
            <div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <div class="flex flex-col gap-1.5">
                <label class="text-sm">{{ t("config.remoteIm.channelName") }}</label>
                <input v-model="selectedChannel.name" class="input input-bordered input-sm h-9 w-full text-xs" :placeholder="t('config.remoteIm.channelName')" />
              </div>
              <div class="flex flex-col gap-1.5">
                <label class="text-sm">{{ t("config.remoteIm.platform") }}</label>
                <PaiSelect
                  :model-value="selectedChannel.platform"
                  :options="channelPlatformSelectOptions"
                  size="sm"
                  class="h-9 w-full text-xs"
                  @update:model-value="onChannelPlatformChange"
                />
              </div>
            </div>

            <!-- 过滤 Markdown：属于渠道设置，不进群聊策略弹窗 -->
            <div class="border-b-base-content/5 flex items-start justify-between gap-3 border-b border-dashed py-2">
              <div class="flex flex-col gap-1">
                <span class="text-xs font-bold">{{ t("config.remoteIm.filterMarkdown") }}</span>
                <span class="max-w-80 text-xs text-base-content/60">{{ t("config.remoteIm.filterMarkdownHint") }}</span>
              </div>
              <input v-model="selectedChannel.filterMarkdown" type="checkbox" class="toggle toggle-primary toggle-sm mt-0.5" />
            </div>

            <!-- OneBot 凭证配置 -->
            <template v-if="selectedChannel.platform === 'onebot_v11'">
              <div class="space-y-3 pt-1">
                <div class="text-xs font-bold">{{ t("config.remoteIm.napcatConfig") }}</div>
                <div class="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
                  <div>
                    <label class="text-sm">{{ t("config.remoteIm.wsHost") }}</label>
                    <input v-model="napcatCredentials.wsHost" class="input input-bordered input-sm h-9 w-full text-xs" placeholder="0.0.0.0" />
                  </div>
                  <div>
                    <label class="text-sm">{{ t("config.remoteIm.wsPort") }}</label>
                    <input v-model.number="napcatCredentials.wsPort" type="number" class="input input-bordered input-sm h-9 w-full text-xs" placeholder="6199" />
                  </div>
                  <div>
                    <label class="text-sm">{{ t("config.remoteIm.wsToken") }}</label>
                    <input v-model="napcatCredentials.wsToken" class="input input-bordered input-sm h-9 w-full text-xs" :placeholder="t('config.remoteIm.wsTokenPlaceholder')" />
                  </div>
                </div>
              </div>
            </template>

            <!-- 钉钉凭证 -->
            <template v-else-if="selectedChannel.platform === 'dingtalk'">
              <div class="space-y-3 pt-1">
                <div class="text-xs font-bold">{{ t("config.remoteIm.dingtalkCredentials") }}</div>
                <div class="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                  <div>
                    <label class="text-sm">{{ t("config.remoteIm.dingtalkClientId") }}</label>
                    <input v-model="dingtalkCredentials.clientId" class="input input-bordered input-sm h-9 w-full text-xs" placeholder="dingxxxxxxxxxxxx" />
                  </div>
                  <div>
                    <label class="text-sm">{{ t("config.remoteIm.dingtalkClientSecret") }}</label>
                    <div class="flex items-center gap-1.5">
                      <input
                        v-model="dingtalkCredentials.clientSecret"
                        :type="showDingtalkSecret ? 'text' : 'password'"
                        class="input input-bordered input-sm h-9 w-full text-xs"
                        placeholder="xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"
                      />
                      <button
                        class="btn btn-md btn-ghost shrink-0 text-xs"
                        type="button"
                        @click="showDingtalkSecret = !showDingtalkSecret"
                      >
                        {{ showDingtalkSecret ? t('config.remoteIm.hide') : t('config.remoteIm.show') }}
                      </button>
                    </div>
                  </div>
                </div>
              </div>
            </template>

            <!-- 微信扫码登录 -->
            <template v-else-if="selectedChannel.platform === 'weixin_oc'">
              <div class="space-y-3 pt-1">
                <div class="text-xs font-bold">{{ t('config.remoteIm.weixinScanLogin') }}</div>
                <div class="flex flex-wrap items-center justify-between gap-3">
                  <div class="flex flex-col gap-1 min-w-0">
                    <span class="text-xs font-medium">{{ weixinStatusText }}</span>
                    <span v-if="weixinStatusMessage" class="text-xs text-base-content/60 break-all">{{ weixinStatusMessage }}</span>
                  </div>
                  <button class="btn btn-md" :disabled="weixinLoginBusy" @click="onWeixinLoginButtonClick">
                    {{ weixinLoginBusy ? t('config.remoteIm.processing') : (isWeixinLoggedIn ? t('config.remoteIm.logoutAndRescan') : t('config.remoteIm.scanLogin')) }}
                  </button>
                </div>
                <div v-if="!isWeixinLoggedIn && weixinLoginState.qrcodeImgContent" class="flex flex-col items-center gap-2 pt-2">
                  <img :src="weixinQrImageSrc" alt="weixin login qr" class="w-48 h-48 rounded-box border border-base-300 object-contain bg-white p-2" />
                  <span class="text-xs text-base-content/60">{{ t('config.remoteIm.scanQrCode') }}</span>
                </div>
              </div>
            </template>

            <!-- QQ 官方机器人凭证 -->
            <template v-else-if="selectedChannel.platform === 'qq_official'">
              <div class="space-y-3 pt-1">
                <div class="text-xs font-bold">{{ t('config.remoteIm.qqOfficialCredentials') }}</div>
                <div class="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                  <div>
                    <label class="text-sm">{{ t('config.remoteIm.qqOfficialAppId') }}</label>
                    <input v-model="qqOfficialCredentials.appId" class="input input-bordered input-sm h-9 w-full text-xs" placeholder="102xxxxxxx" />
                  </div>
                  <div>
                    <label class="text-sm">{{ t('config.remoteIm.qqOfficialAppSecret') }}</label>
                    <div class="flex items-center gap-1.5">
                      <input
                        v-model="qqOfficialCredentials.appSecret"
                        :type="showQqOfficialSecret ? 'text' : 'password'"
                        class="input input-bordered input-sm h-9 w-full text-xs"
                        placeholder="xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"
                      />
                      <button
                        class="btn btn-md btn-ghost shrink-0 text-xs"
                        type="button"
                        @click="showQqOfficialSecret = !showQqOfficialSecret"
                      >
                        {{ showQqOfficialSecret ? t('config.remoteIm.hide') : t('config.remoteIm.show') }}
                      </button>
                    </div>
                  </div>
                </div>
                <label class="flex items-center gap-2 text-xs cursor-pointer">
                  <input v-model="qqOfficialCredentials.sandbox" type="checkbox" class="checkbox checkbox-sm" />
                  <span>{{ t('config.remoteIm.qqOfficialSandbox') }}</span>
                </label>
                <div class="text-xs text-base-content/60 leading-relaxed">{{ t('config.remoteIm.qqOfficialHint') }}</div>
                <div class="flex flex-wrap items-center justify-between gap-3">
                  <div class="flex flex-col gap-1 min-w-0">
                    <span class="text-xs font-medium">{{ qqBindStatusText }}</span>
                    <span v-if="qqBindStatusMessage" class="text-xs text-base-content/60 break-all">{{ qqBindStatusMessage }}</span>
                  </div>
                  <button class="btn btn-md" :disabled="qqBindBusy" @click="onQqBindButtonClick">
                    {{ qqBindBusy ? t('config.remoteIm.processing') : t('config.remoteIm.qqOfficialScanBind') }}
                  </button>
                </div>
                <div v-if="qqBindQrImageSrc" class="flex flex-col items-center gap-2 pt-2">
                  <img :src="qqBindQrImageSrc" :alt="t('config.remoteIm.qqBindQr')" class="w-48 h-48 rounded-box border border-base-300 object-contain bg-white p-2" />
                </div>
              </div>
            </template>

            <!-- 飞书凭证 JSON -->
            <template v-else>
              <div class="space-y-2 pt-1">
                <div class="text-xs font-bold">{{ t("config.remoteIm.credentialsJson") }}</div>
                <textarea
                  v-model="credentialDrafts[selectedChannel.id]"
                  class="textarea textarea-bordered w-full min-h-20 font-mono text-xs"
                  spellcheck="false"
                  @blur="syncCredentialJson(selectedChannel)"
                />
              </div>
            </template>

            <!-- 卡内底部只留删除渠道：保存统一在页头 #actions（项目惯例，一屏只留一个 btn-primary） -->
            <div class="flex items-center justify-between pt-3 border-t border-base-200">
              <button
                class="btn btn-md btn-ghost text-error gap-1.5 hover:bg-error/10"
                type="button"
                :disabled="saving || isChannelOperationBusy(selectedChannel.id)"
                @click="deleteSelectedChannel"
              >
                <AppIcon name="trash" class="size-4" />
                <span>{{ t("config.remoteIm.deleteChannel") || t("common.delete") }}</span>
              </button>
            </div>
          </div>
        </ConfigGroup>

        <!-- 联系人设置面：分组各一张 ConfigGroup，组内联系人仍是行 -->
        <div v-else class="space-y-3">

          <template v-if="isQq">
            <p v-for="key in qqSceneKeys.filter(hasQqChanges)" :key="key" class="text-xs text-base-content/65">{{ qqScopeText(key) }}</p>
            <PaiQqScene v-if="qqDefaults" :key="qqDefaults" :scene="qqDefaults" :channel="selectedChannel" :config="config" :draft="qqDraft" :items="currentChannelContacts"
              :groups="currentChannelGroups" :personas="personas" :avatars="personaAvatarUrlMap" :capabilities="qqCapabilities"
              :name="contactDisplayName" v-model:clipboard="qqClipboard" />
          </template>
          <!-- 分组编辑/重命名失败就地报错：放在分组列表上方，与「创建分组」的错误合用一处 -->
          <p
            v-if="contactGroupError"
            class="px-1 text-xs text-error break-all whitespace-pre-wrap"
            style="overflow-wrap:anywhere"
          >
            {{ contactGroupError }}
          </p>

          <RemoteImPageTemplate :error-text="contactsError" :empty-text="contactListEmptyText">
            <div class="space-y-3">
            <div
              v-for="section in contactListSections"
              :key="section.key"
              :data-contact-group-key="section.key"
              class="rounded-lg border border-base-content/12 bg-base-100 shadow-xs"
            >
              <!-- 右键菜单只挂分组头这一块：组内联系人行照常冒泡，不被劫持。
                   点分组名直接进就地重命名（「未分组」不是真分组，点不动）。 -->
              <div
                class="flex items-center justify-between gap-3 border-b border-base-content/10 px-4 py-3"
                @contextmenu="handleContactGroupHeaderContextmenu"
              >
                <div class="flex min-w-0 flex-1 items-center gap-2">
                  <button
                    type="button"
                    class="min-w-0 truncate text-left text-sm font-semibold tracking-tight transition-colors"
                    :class="section.group ? 'hover:text-primary' : 'cursor-default'"
                    :disabled="!section.group || contactGroupBusy"
                    :title="section.group ? t('config.remoteIm.contactGroupRenameTitle') : ''"
                    @click="section.group && startContactGroupRename(section.group)"
                  >
                    {{ section.name }}
                  </button>
                  <span class="inline-flex h-5 items-center rounded-full bg-base-content/8 px-2 text-xs font-medium tabular-nums text-base-content/65">
                    {{ section.items.length }}
                  </span>
                </div>
                <div class="flex shrink-0 items-center gap-2">
                  <template v-if="isContactGroupRenaming(section)">
                    <input
                      :ref="focusContactGroupRenameInput"
                      v-model="contactGroupNameDraft"
                      type="text"
                      class="input input-bordered input-xs h-7 min-w-0 w-32 rounded-md"
                      :placeholder="t('config.remoteIm.contactGroupNamePlaceholder')"
                      :disabled="contactGroupBusy"
                      @keydown.enter.prevent="submitContactGroupEdit"
                      @keydown.esc.prevent="cancelContactGroupEdit"
                    />
                    <button
                      type="button"
                      class="inline-flex h-7 items-center justify-center rounded-md bg-base-content px-2 text-xs text-base-100 disabled:opacity-40"
                      :disabled="contactGroupBusy"
                      @click="submitContactGroupEdit"
                    >
                      <span v-if="contactGroupBusy" class="loading loading-spinner loading-xs"></span>
                      <AppIcon name="check" v-else class="size-3.5" />
                    </button>
                    <button
                      type="button"
                      class="inline-flex h-7 items-center justify-center rounded-md border border-base-content/15 bg-base-100 px-2 text-xs text-base-content/70 hover:bg-base-200"
                      :disabled="contactGroupBusy"
                      @click="cancelContactGroupEdit"
                    >
                      <AppIcon name="close" class="size-3.5" />
                    </button>
                  </template>
                  <button
                    type="button"
                    class="inline-flex h-7 items-center gap-1.5 rounded-md border border-base-content/15 bg-base-100 px-2.5 text-xs font-medium text-base-content shadow-xs transition-colors hover:bg-base-200/70"
                    :title="t('config.remoteIm.batchSettingsTitle')"
                    @click="isQq ? qqBatchGroup = qqBatchGroup === section.key ? null : section.key : openBatchSettingsWizard(section.key)"
                  >
                    <AppIcon name="list-checks" class="h-3.5 w-3.5" />
                    <span>{{ t("config.remoteIm.batchSettings") }}</span>
                  </button>
                </div>
              </div>

              <template v-if="isQq && qqBatchGroup === section.key">
                <PaiQqScene v-for="key in qqSceneKeys" :key="key" :scene="key" :batch-items="section.items" @close="qqBatchGroup = null" :channel="selectedChannel" :config="config" :draft="qqDraft" :items="currentChannelContacts"
              :groups="currentChannelGroups" :personas="personas" :avatars="personaAvatarUrlMap" :capabilities="qqCapabilities"
              :name="contactDisplayName" v-model:clipboard="qqClipboard" />
              </template>
              <!-- 空分组：给一行提示 + 就地删除入口，不用绕右键菜单 -->
              <div
                v-if="section.group && section.items.length === 0"
                class="flex items-center justify-between gap-2 px-4 py-3 text-xs text-base-content/60"
              >
                <span>{{ t("config.remoteIm.contactGroupEmpty") }}</span>
                <button
                  type="button"
                  class="inline-flex h-7 items-center gap-1 rounded-md px-2 text-xs font-medium text-error hover:bg-error/10 disabled:opacity-40"
                  :disabled="contactGroupBusy"
                  @click="deleteContactGroup(section.group)"
                >
                  <AppIcon name="trash" class="size-3.5" />
                  <span>{{ t("config.remoteIm.contactGroupDeleteTitle") }}</span>
                </button>
              </div>

              <div v-if="section.items.length > 0" class="divide-y divide-base-content/10">
                <div
                  v-for="item in section.items"
                  :key="item.id"
                  class="transition-colors"
                >
                  <template v-if="isQq">
                    <PaiQqScene v-if="isQqScene(item.remoteContactType)" :scene="item.remoteContactType" :item="item"
                      :expanded="selectedContactId === item.id" @select="selectQqContact" @open="openQqConversation"
                      @move="moveContactsToGroup" @logs="openContactLogsModal" :channel="selectedChannel" :config="config" :draft="qqDraft" :items="currentChannelContacts"
              :groups="currentChannelGroups" :personas="personas" :avatars="personaAvatarUrlMap" :capabilities="qqCapabilities"
              :name="contactDisplayName" v-model:clipboard="qqClipboard">
            <template #workspace="{ item }">
              <template v-if="contactDraft && item.id === selectedContactId">
                <div class="grid min-w-0 gap-2">
                  <h4 class="text-sm font-medium">{{ t('config.remoteIm.preferredModel') }}</h4>
                  <ApiConfigPicker size="sm" :model-value="contactConversationModel.preferredApiConfigId" :api-providers="config.apiProviders" capability="all"
                    :placeholder="t('config.remoteIm.preferredModelUnset')" @update:model-value="onContactConversationModelChange" />
                </div>
                <div class="grid min-w-0 gap-2">
                  <h4 class="text-sm font-medium">{{ t('config.remoteIm.workspace') }}</h4>
                  <WorkspaceConfigCard :main-path="contactMainPath" :secondary-paths="contactSecondaryPaths" :access="contactUnifiedAccess"
                    :access-options="REMOTE_WORKSPACE_ACCESS_OPTIONS" :available-workspaces="contactAvailableWorkspaces" :show-git-features="false"
                    @update:main-path="onContactMainPathUpdate" @update:access="onContactAccessUpdate" @add-secondary="onContactAddSecondary" @remove-secondary="onContactRemoveSecondary" />
                </div>
              </template>
            </template>
                    </PaiQqScene>
                  </template>
                  <template v-else>
                  <div
                    class="flex cursor-pointer items-center gap-3 px-4 py-3 transition-colors hover:bg-base-content/3"
                    :class="isContactExpanded(item.id) ? 'bg-base-content/3' : ''"
                    @click="requestToggleContactSettings(item.id)"
                  >
                  <div class="avatar placeholder shrink-0">
                    <div class="flex h-9 w-9 items-center justify-center overflow-hidden rounded-full border border-base-content/12 bg-base-200 text-xs font-semibold leading-none text-base-content/70">
                      <img v-if="contactAvatarUrl(item)" :src="contactAvatarUrl(item)" :alt="contactSafeDisplayName(item)" class="block h-full w-full object-cover" />
                      <AppIcon name="users" v-else-if="item.remoteContactType === 'group'" class="h-4 w-4 text-base-content/60" />
                      <AppIcon name="message-square" v-else class="h-4 w-4 text-base-content/60" />
                    </div>
                  </div>
                  <div class="min-w-0 flex-1">
                    <div class="flex items-center justify-between gap-2">
                      <div class="flex min-w-0 flex-1 items-center gap-2">
                        <span class="truncate text-sm font-medium tracking-tight text-base-content">
                          <span v-if="item.remoteContactType !== 'group'" class="text-xs font-normal text-base-content/50">[{{ contactAgentLabel(item) }}]{{ " " }}</span>
                          {{ contactSafeDisplayName(item) }}
                        </span>
                        <span class="shrink-0 text-xs font-normal tabular-nums text-base-content/45">{{ contactSecondaryText(item) }}</span>
                        <span class="inline-flex h-4.5 shrink-0 items-center rounded bg-base-content/8 px-1.5 text-[10.5px] font-medium text-base-content/80">
                          {{ item.remoteContactType === "group" ? t("config.remoteIm.group") : t("config.remoteIm.private") }}
                        </span>
                      </div>
                      <div class="flex shrink-0 items-center gap-1" @click.stop>
                        <button
                          type="button"
                          role="switch"
                          :aria-checked="contactCommunicationToggleEnabled(item)"
                          class="relative mr-1 inline-flex h-[19px] w-[34px] shrink-0 cursor-pointer items-center rounded-full transition-colors"
                          :class="contactCommunicationToggleEnabled(item) ? 'bg-base-content' : 'bg-base-content/25'"
                          :title="`${t('config.remoteIm.allowReceive')} / ${t('config.remoteIm.allowSend')}`"
                          @click.stop="toggleContactCommunication(item, !contactCommunicationToggleEnabled(item))"
                        >
                          <span
                            class="pointer-events-none block h-[15px] w-[15px] rounded-full bg-base-100 shadow-xs transition-transform"
                            :class="contactCommunicationToggleEnabled(item) ? 'translate-x-[17px]' : 'translate-x-[2px]'"
                          />
                        </button>
                        <button
                          class="flex h-7 w-7 items-center justify-center rounded-md text-base-content/55 transition-colors hover:bg-base-content/8 hover:text-base-content"
                          :title="t('config.remoteIm.viewLogs')"
                          @click.stop="openContactLogsModal(item.id)"
                        >
                          <AppIcon name="scroll-text" class="h-3.5 w-3.5" />
                        </button>
                        <button
                          class="flex h-7 w-7 items-center justify-center rounded-md text-base-content/55 transition-colors hover:bg-base-content/8 hover:text-base-content disabled:opacity-40"
                          :title="t('common.copy')"
                          :disabled="isContactOperationBusy(item.id)"
                          @click.stop="copyContactSettings(item)"
                        >
                          <AppIcon name="copy" class="h-3.5 w-3.5" />
                        </button>
                        <button
                          class="flex h-7 w-7 items-center justify-center rounded-md text-base-content/55 transition-colors hover:bg-base-content/8 hover:text-base-content disabled:opacity-40"
                          :title="t('common.paste')"
                          :disabled="isContactOperationBusy(item.id) || !contactSettingsClipboard"
                          @click.stop="pasteContactSettings(item)"
                        >
                          <AppIcon name="clipboard-paste" class="h-3.5 w-3.5" />
                        </button>
                        <button
                          class="flex h-7 w-7 items-center justify-center rounded-md text-base-content/55 transition-colors hover:bg-base-content/8 hover:text-base-content"
                          :title="t('config.remoteIm.contactSettingsTitle', { name: contactSafeDisplayName(item) })"
                          @click.stop="requestToggleContactSettings(item.id)"
                        >
                          <AppIcon name="chevron-down" class="h-4 w-4 transition-transform duration-150" :class="isContactExpanded(item.id) ? 'rotate-180' : ''" />
                        </button>
                      </div>
                    </div>
                    <div class="mt-1.5 flex flex-wrap items-center gap-1.5 whitespace-nowrap text-xs" @click.stop>
                      <button
                        type="button"
                        class="inline-flex h-5.5 shrink-0 items-center gap-1 rounded-md border border-base-content/12 bg-base-100 px-2 text-xs font-medium text-base-content/70 transition-colors hover:border-base-content/25 hover:bg-base-200/70 hover:text-base-content disabled:opacity-50"
                        :title="contactActivationHintText(item)"
                        :disabled="isContactOperationBusy(item.id)"
                        @click.stop="openContactPillMenu($event, item, 'activation')"
                      >
                        {{ contactActivationModeLabel(item) }}
                        <AppIcon name="chevron-down" class="h-3 w-3 opacity-60" />
                      </button>
                      <span
                        v-if="contactKeywordModeMissingKeywords(item)"
                        class="inline-flex h-5.5 shrink-0 items-center gap-1 rounded-md border border-warning/40 bg-warning/10 px-2 text-xs font-medium text-warning"
                        :title="t('config.remoteIm.keywordMissingHint')"
                      >
                        <AppIcon name="alert-triangle" class="h-3 w-3" />
                        {{ t('config.remoteIm.keywordEmpty') }}
                      </span>
                      <button
                        type="button"
                        class="inline-flex h-5.5 shrink-0 items-center gap-1 rounded-md border border-base-content/12 bg-base-100 px-2 text-xs font-medium text-base-content/70 transition-colors hover:border-base-content/25 hover:bg-base-200/70 hover:text-base-content disabled:opacity-50"
                        :title="processingModeHintText(item)"
                        :disabled="isContactOperationBusy(item.id)"
                        @click.stop="openContactPillMenu($event, item, 'processing')"
                      >
                        {{ contactProcessingModeLabel(item) }}
                        <AppIcon name="chevron-down" class="h-3 w-3 opacity-60" />
                      </button>
                      <button
                        v-if="!isPrivateContact(item)"
                        type="button"
                        class="inline-flex h-5.5 shrink-0 items-center gap-1 rounded-md border border-base-content/12 bg-base-100 px-2 text-xs font-medium text-base-content/70 transition-colors hover:border-base-content/25 hover:bg-base-200/70 hover:text-base-content disabled:opacity-50"
                        :title="contactResponseStrategyHintText(item)"
                        :disabled="isContactOperationBusy(item.id)"
                        @click.stop="openContactPillMenu($event, item, 'response')"
                      >
                        {{ contactResponseStrategyLabel(item) }}
                        <AppIcon name="chevron-down" class="h-3 w-3 opacity-60" />
                      </button>
                      <button
                        type="button"
                        class="inline-flex h-5.5 shrink-0 items-center gap-1 rounded-md border border-base-content/12 bg-base-100 px-2 text-xs font-medium text-base-content/70 transition-colors hover:border-base-content/25 hover:bg-base-200/70 hover:text-base-content disabled:opacity-50"
                        :title="t('config.remoteIm.allowSendFiles')"
                        :disabled="isContactOperationBusy(item.id)"
                        @click.stop="openContactPillMenu($event, item, 'files')"
                      >
                        {{ contactSendFilesLabel(item) }}
                        <AppIcon name="chevron-down" class="h-3 w-3 opacity-60" />
                      </button>
                      <button
                        type="button"
                        class="inline-flex h-5.5 shrink-0 items-center gap-1 rounded-md border border-base-content/12 bg-base-100 px-2 text-xs font-medium text-base-content/70 transition-colors hover:border-base-content/25 hover:bg-base-200/70 hover:text-base-content disabled:opacity-50"
                        :title="t('config.remoteIm.moveToGroup')"
                        :disabled="isContactOperationBusy(item.id)"
                        @click.stop="openContactPillMenu($event, item, 'group')"
                      >
                        {{ contactGroupLabelById(contactGroupIdOf(item)) }}
                        <AppIcon name="chevron-down" class="h-3 w-3 opacity-60" />
                      </button>
                    </div>
                  </div>
                  </div>
                  <Transition :css="false" @enter="animateCollapseEnter" @leave="animateCollapseLeave" @enter-cancelled="cleanupCollapseAnimation" @leave-cancelled="cleanupCollapseAnimation">
                  <div
                    v-if="isContactExpanded(item.id)"
                    class="border-t border-base-content/10 bg-base-200/30"
                  >
                    <template v-if="selectedContact && contactDraft">
                      <div class="space-y-4 p-4">
                        <div class="grid gap-3 sm:grid-cols-2">
                          <!-- 处理智能体 -->
                          <div class="space-y-1.5">
                            <label class="block text-xs font-medium text-base-content">{{ t("config.remoteIm.processingAgent") }}</label>
                            <AgentPersonaSelect
                              v-model:agent-id="contactDraft.boundAgentId"
                              :personas="personas"
                              :persona-avatar-url-map="personaAvatarUrlMap"
                              :api-providers="config.apiProviders"
                              :expert-api-config-id="config.expertApiConfigId"
                              :tool-review-api-config-id="config.toolReviewApiConfigId"
                              :placeholder="t('config.remoteIm.processingAgentPlaceholder')"
                              :show-model="false"
                              size="sm"
                            />
                          </div>

                          <!-- 首选模型（挂在联系人的会话上） -->
                          <div class="space-y-1.5">
                            <label class="block text-xs font-medium text-base-content">{{ t("config.remoteIm.preferredModel") }}</label>
                            <ApiConfigPicker
                              size="sm"
                              :model-value="contactConversationModel.preferredApiConfigId"
                              :api-providers="config.apiProviders"
                              capability="all"
                              :placeholder="t('config.remoteIm.preferredModelUnset')"
                              @update:model-value="onContactConversationModelChange"
                            />
                          </div>
                        </div>

                        <!-- 点名关键词：入场时机由卡片上的入场徽章切换，此处只填关键词 -->
                        <div
                          v-if="!isPrivateContact(selectedContact) && normalizeActivationMode(selectedContact.activationMode || 'never') === 'keyword'"
                          class="space-y-1.5"
                        >
                          <label class="block text-xs font-medium text-base-content">{{ t("config.remoteIm.activateKeywords") }}</label>
                          <input
                            type="text"
                            class="input input-bordered input-sm w-full rounded-md text-xs"
                            :placeholder="t('config.remoteIm.activateKeywordsPlaceholder')"
                            v-model="contactDraft.activationKeywordsText"
                          />
                        </div>

                        <!-- 工作目录配置（沿用已统一的 WorkspaceConfigCard 固定组件，撑满整行对齐表单） -->
                        <div class="space-y-1.5">
                          <label class="block text-xs font-medium text-base-content">{{ t("config.remoteIm.workspace") }}</label>
                          <div class="w-full rounded-xl border border-base-content/12 p-2.5">
                            <WorkspaceConfigCard
                              :main-path="contactMainPath"
                              :secondary-paths="contactSecondaryPaths"
                              :access="contactUnifiedAccess"
                              :access-options="REMOTE_WORKSPACE_ACCESS_OPTIONS"
                              :available-workspaces="contactAvailableWorkspaces"
                              :show-git-features="false"
                              @update:main-path="onContactMainPathUpdate"
                              @update:access="onContactAccessUpdate"
                              @add-secondary="onContactAddSecondary"
                              @remove-secondary="onContactRemoveSecondary"
                            />
                          </div>
                        </div>
                      </div>

                      <!-- 操作栏：左侧删除，右侧还原与保存 -->
                      <div class="flex flex-wrap items-center justify-between gap-3 rounded-b-lg border-t border-base-content/10 bg-base-100 px-4 py-2.5">
                        <div class="flex items-center gap-2 min-w-0">
                          <button
                            class="inline-flex h-8 items-center gap-1.5 rounded-md px-2.5 text-xs font-medium text-error transition-colors hover:bg-error/10 disabled:opacity-40"
                            :disabled="contactSaving || contactDeleting"
                            @click="deleteContact(selectedContact)"
                          >
                            <AppIcon name="trash" class="h-3.5 w-3.5" />
                            <span>{{ t("common.delete") }}</span>
                          </button>
                          <span v-if="contactDraftDirty" class="text-warning text-xs font-medium shrink-0 ml-1">● {{ t("config.skill.modified") }}</span>
                        </div>
                        <div class="flex items-center gap-2 shrink-0">
                          <button
                            class="inline-flex h-8 items-center gap-1.5 rounded-md border border-base-content/15 bg-base-100 px-3 text-xs font-medium text-base-content transition-colors hover:bg-base-200 disabled:opacity-40"
                            :disabled="!contactDraftDirty || contactSaving"
                            @click="resetContactDraft"
                          >
                            <AppIcon name="rotate-ccw" class="h-3.5 w-3.5" />
                            <span>{{ t("common.reset") }}</span>
                          </button>
                          <button
                            class="inline-flex h-8 items-center gap-1.5 rounded-md bg-base-content px-3.5 text-xs font-medium text-base-100 transition-opacity hover:opacity-90 disabled:opacity-40"
                            :disabled="!contactDraftDirty || contactSaving || contactDeleting"
                            @click="saveContactDraft"
                          >
                            <span v-if="contactSaving" class="loading loading-spinner loading-xs"></span>
                            <AppIcon name="save" v-else class="h-3.5 w-3.5" />
                            <span>{{ t("common.save") }}</span>
                          </button>
                        </div>
                      </div>
                    </template>
                  </div>
                  </Transition>
                  </template>
                </div>
              </div>
            </div>

            <!-- 新分组入口放在列表尾部（页头不再放） -->
            <button
              type="button"
              class="flex h-[38px] w-full items-center justify-center gap-1.5 rounded-lg border border-dashed border-base-content/20 text-xs font-medium text-base-content/60 transition-colors hover:border-base-content/40 hover:bg-base-100 hover:text-base-content"
              @click="openContactGroupCreateDialog"
            >
              <AppIcon name="plus" class="h-4 w-4" />
              <span>{{ t("config.remoteIm.contactGroupCreateTitle") }}</span>
            </button>
            </div>
          </RemoteImPageTemplate>
        </div>

      </div>

      <!-- 一级概览：渠道卡片矩阵（滚动与内边距由 SettingsPageShell 提供） -->
      <RemoteImPageTemplate v-else key="overview-grid">
        <div class="config-grid-auto-sm">
          <ConfigGroup
            v-for="ch in channels"
            :key="ch.id"
            flush
            interactive
            role="button"
            tabindex="0"
            @click="enterChannel(ch.id)"
            @keydown.enter.prevent="enterChannel(ch.id)"
            @keydown.space.prevent="enterChannel(ch.id)"
          >
            <div class="flex items-start gap-3 p-4">
              <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-field border font-bold text-xs" :class="getPlatformIconColor(ch.platform)">
                {{ platformBadgeText(ch.platform) }}
              </div>
              <div class="min-w-0 flex-1">
                <div class="flex items-center justify-between gap-2">
                  <div class="min-w-0 flex-1">
                    <span class="block truncate text-sm font-semibold text-base-content">
                      {{ ch.name || platformLabelText(ch.platform) }}
                    </span>
                    <div class="mt-0.5 truncate text-xs opacity-50">
                      {{ platformLabelText(ch.platform) }}
                    </div>
                  </div>
                  <div class="flex shrink-0 items-center gap-1.5">
                    <input
                      type="checkbox"
                      class="toggle toggle-primary toggle-sm shrink-0"
                      :checked="ch.enabled"
                      :disabled="saving || isChannelOperationBusy(ch.id)"
                      @click.stop
                      @change.stop="(e) => toggleChannelEnabled(ch, (e.target as HTMLInputElement).checked)"
                    />
                  </div>
                </div>
              </div>
            </div>
            <div class="flex items-center justify-between border-t border-base-200 px-4 py-2.5 text-xs">
              <div class="flex items-center gap-1.5">
                <span class="size-2 rounded-full shrink-0" :class="getChannelStatusInfo(ch).dot"></span>
                <span class="opacity-70">{{ getChannelStatusInfo(ch).text }}</span>
              </div>
              <div class="flex items-center gap-2">
                <span class="font-mono opacity-60">{{ t("config.remoteIm.contactsCount", { count: getChannelContactCount(ch.id).toLocaleString() }) }}</span>
                <AppIcon name="chevron-right" class="size-3 text-base-content/45" />
              </div>
            </div>
          </ConfigGroup>

          <!-- 新增渠道卡：网格末位入口 -->
          <button
            type="button"
            class="flex flex-col items-center justify-center gap-1.5 rounded-box border border-dashed border-base-300 bg-base-100 p-3.5 text-base-content/50 transition-all hover:border-primary/50 hover:text-primary sm:p-4"
            @click="openAddChannelModal"
          >
            <AppIcon name="plus" class="size-4" />
            <span class="text-sm font-medium">{{ t("config.remoteIm.addChannel") }}</span>
          </button>
        </div>
      </RemoteImPageTemplate>
    </Transition>

    <Teleport to="body">
      <div
        v-if="contactPillMenu"
        class="fixed inset-0 z-9999"
        @click="closeContactPillMenu"
        @wheel.passive="closeContactPillMenu"
      >
        <ul
          class="menu menu-sm fixed rounded-box border border-base-300 bg-base-100 p-1 text-sm shadow-xl"
          :class="contactPillMenu.widthClass"
          :style="{ left: `${contactPillMenu.left}px`, top: `${contactPillMenu.top}px` }"
          @click.stop
        >
          <li v-for="option in contactPillMenu.options" :key="option.key">
            <button
              type="button"
              class="leading-5"
              :class="{ 'menu-active': option.active }"
              @click="selectContactPillMenuOption(option)"
            >
              {{ option.label }}
            </button>
          </li>
        </ul>
      </div>
    </Teleport>

    <!-- 分组右键菜单：重命名 / 删除 -->
    <Teleport to="body">
      <div
        v-if="contactGroupMenu"
        class="fixed inset-0 z-9999"
        @click="closeContactGroupMenu"
        @wheel.passive="closeContactGroupMenu"
        @contextmenu.prevent="closeContactGroupMenu"
      >
        <ul
          class="menu menu-sm fixed w-36 rounded-box border border-base-300 bg-base-100 p-1 text-sm shadow-xl"
          :style="{ left: `${contactGroupMenu.left}px`, top: `${contactGroupMenu.top}px` }"
          @click.stop
        >
          <li>
            <button type="button" class="leading-5" @click="renameContactGroupFromMenu">
              {{ t("config.remoteIm.contactGroupRenameTitle") }}
            </button>
          </li>
          <li>
            <button type="button" class="leading-5 text-error" @click="deleteContactGroupFromMenu">
              {{ t("config.remoteIm.contactGroupDeleteTitle") }}
            </button>
          </li>
        </ul>
      </div>
    </Teleport>

    <dialog ref="addChannelDialogRef" class="modal" @close="closeAddChannelModal" @cancel.prevent="closeAddChannelModal">
      <div class="modal-box max-w-md">
        <div class="flex items-center justify-between">
          <div class="font-semibold text-lg">{{ t("config.remoteIm.addChannel") }}</div>
          <button class="btn btn-ghost btn-md btn-square" @click="closeAddChannelModal">
            <AppIcon name="close" class="size-4" />
          </button>
        </div>
        <div class="mt-3 text-sm opacity-70">{{ t("config.remoteIm.choosePlatform") }}</div>
        <div class="mt-4 grid grid-cols-1 gap-2">
          <button
            v-for="option in channelPlatformOptions"
            :key="option.platform"
            class="btn btn-outline justify-start h-auto min-h-0 py-3 px-4 normal-case"
            @click="addChannel(option.platform)"
          >
            <span class="font-medium">{{ option.label }}</span>
          </button>
        </div>
        <div class="modal-action">
          <button class="btn btn-ghost" @click="closeAddChannelModal">{{ t("common.cancel") }}</button>
        </div>
      </div>
      <form method="dialog" class="modal-backdrop">
        <button @click.prevent="closeAddChannelModal">close</button>
      </form>
    </dialog>

    <dialog ref="channelLogsDialogRef" class="modal" @close="closeChannelLogsModal" @cancel.prevent="closeChannelLogsModal">
      <div class="modal-box max-w-4xl">
        <div class="flex items-center justify-between">
          <div class="font-semibold">
            {{ t("config.remoteIm.channelLogs") }} · {{ selectedChannel?.name || "-" }}
          </div>
          <div class="flex items-center gap-2">
            <button class="btn btn-md btn-ghost" :title="t('common.refresh')" @click="refreshChannelLogs">
              <AppIcon name="refresh-cw" class="h-4 w-4" :class="channelLogsLoading ? 'animate-spin' : ''" />
            </button>
            <button class="btn btn-md" @click="closeChannelLogsModal">{{ t("common.close") }}</button>
          </div>
        </div>
        <div v-if="channelLogsModalOpen" class="mt-3 max-h-[60vh] overflow-y-auto">
          <div v-if="channelLogs.length === 0" class="opacity-60 italic text-xs">{{ t("config.remoteIm.noLogs") }}</div>
          <pre v-else class="bg-base-200 rounded-box p-3 font-mono text-xs leading-relaxed whitespace-pre-wrap break-all m-0"><template v-for="(log, idx) in channelLogs" :key="idx"><span :class="log.level === 'error' ? 'text-error' : log.level === 'warn' ? 'text-warning' : ''"><span class="opacity-50">{{ formatLogTime(log.timestamp) }}</span> {{ log.message }}</span>{{ '\n' }}</template></pre>
        </div>
      </div>
      <form method="dialog" class="modal-backdrop">
        <button @click.prevent="closeChannelLogsModal">close</button>
      </form>
    </dialog>

    <dialog ref="contactLogsDialogRef" class="modal" @close="closeContactLogsModal" @cancel.prevent="closeContactLogsModal">
      <div class="modal-box max-w-4xl">
        <div class="flex items-center justify-between">
          <div class="font-semibold">
            {{ t('config.remoteIm.contactLogs') }} · {{ contactLogsTitle }}
          </div>
          <div class="flex items-center gap-2">
            <button class="btn btn-md btn-ghost" :title="t('common.refresh')" @click="refreshContactLogs">
              <AppIcon name="refresh-cw" class="h-4 w-4" :class="contactLogsLoading ? 'animate-spin' : ''" />
            </button>
            <button class="btn btn-md" @click="closeContactLogsModal">{{ t("common.close") }}</button>
          </div>
        </div>
        <div v-if="contactLogsModalOpen" class="mt-3 max-h-[60vh] overflow-y-auto">
          <div v-if="contactLogs.length === 0" class="opacity-60 italic text-xs">{{ t('config.remoteIm.noContactLogs') }}</div>
          <pre v-else class="bg-base-200 rounded-box p-3 font-mono text-xs leading-relaxed whitespace-pre-wrap break-all m-0"><template v-for="(line, idx) in contactLogDisplayLines" :key="`${idx}-${line}`"><span>{{ line }}</span>{{ '\n' }}</template></pre>
        </div>
      </div>
      <form method="dialog" class="modal-backdrop">
        <button @click.prevent="closeContactLogsModal">close</button>
      </form>
    </dialog>

    <!-- 渠道配置模态框 -->
    <dialog ref="channelConfigDialogRef" class="modal" @close="closeChannelConfigModal" @cancel.prevent="closeChannelConfigModal">
      <div class="modal-box max-w-3xl max-h-[80vh] overflow-hidden flex flex-col">
        <div class="flex items-center justify-between shrink-0">
          <div class="font-semibold text-lg">
            {{ t("config.remoteIm.channelDetails") }} · {{ selectedChannel?.name || "-" }}
          </div>
          <button class="btn btn-ghost btn-md btn-square" @click="closeChannelConfigModal">
            <AppIcon name="close" class="size-4" />
          </button>
        </div>

        <div v-if="selectedChannel" class="flex-1 min-h-0 overflow-hidden flex flex-col mt-4">
          <!-- 头部 -->
          <div class="flex items-center justify-between px-3 py-2 shrink-0">
            <div></div>
          </div>

          <!-- 状态栏 -->
          <div class="px-3 pb-2 shrink-0">
            <div class="rounded-box border border-base-300 bg-base-200/60 px-3 py-2 flex items-center justify-between gap-3">
              <div class="flex items-center gap-2 min-w-0">
                <span
                  class="size-2 rounded-full shrink-0"
                  :class="selectedChannel.platform === 'onebot_v11' || selectedChannel.platform === 'qq_official'
                    ? (channelRuntimeStates[selectedChannel.id]?.connected ? 'bg-success' : (selectedChannel.enabled ? 'bg-warning' : 'bg-base-300'))
                    : (selectedChannel.platform === 'dingtalk'
                      ? (channelRuntimeStates[selectedChannel.id]?.connected ? 'bg-success' : (selectedChannel.enabled ? 'bg-warning' : 'bg-base-300'))
                      : ((selectedChannel.platform === 'feishu')
                        ? (selectedChannel.enabled ? 'bg-warning' : 'bg-base-300')
                        : (selectedChannel.enabled ? 'bg-success' : 'bg-base-300')))"
                ></span>
                <span class="text-xs font-medium">{{ t("config.remoteIm.connectionStatus") }}</span>
                <span class="text-xs opacity-80 truncate">{{ channelStatusPreview(selectedChannel!) }}</span>
              </div>
              <div class="flex items-center gap-2">
                <button class="btn btn-xs btn-ghost" @click="openChannelLogsModal">
                  {{ t("config.remoteIm.viewLogs") }}
                </button>
              </div>
            </div>
          </div>

          <!-- 内容滚动区 -->
          <div class="flex-1 overflow-y-auto px-3 text-xs pb-4">
              <!-- 渠道名称 -->
              <div class="border-b-base-content/5 flex items-center justify-between gap-2 border-b border-dashed py-2">
                <span>{{ t("config.remoteIm.channelName") }}</span>
                <input v-model="selectedChannel.name" class="input input-bordered input-sm w-48" :placeholder="t('config.remoteIm.channelName')" />
              </div>
              <!-- 平台 -->
              <div class="border-b-base-content/5 flex items-center justify-between gap-2 border-b border-dashed py-2">
                <span>{{ t("config.remoteIm.platform") }}</span>
                <PaiSelect
                  :model-value="selectedChannel.platform"
                  :options="channelPlatformSelectOptions"
                  size="sm"
                  class="w-48"
                  @update:model-value="onChannelPlatformChange"
                />
              </div>
              <div class="border-b-base-content/5 flex items-start justify-between gap-3 border-b border-dashed py-2">
                <div class="flex flex-col gap-1">
                  <span class="text-xs font-bold">{{ t("config.remoteIm.filterMarkdown") }}</span>
                  <span class="max-w-80 text-xs text-base-content/60">{{ t("config.remoteIm.filterMarkdownHint") }}</span>
                </div>
                <input v-model="selectedChannel.filterMarkdown" type="checkbox" class="toggle toggle-primary toggle-sm mt-0.5" />
              </div>

              <!-- OneBot v11 凭证配置 -->
              <template v-if="selectedChannel.platform === 'onebot_v11'">
                <div class="border-b-base-content/5 flex flex-col gap-2 border-b border-dashed py-2 mt-2">
                  <span class="font-semibold">{{ t("config.remoteIm.napcatConfig") }}</span>
                </div>
                <div class="border-b-base-content/5 flex items-center justify-between gap-2 border-b border-dashed py-2">
                  <span>{{ t("config.remoteIm.wsHost") }}</span>
                  <input v-model="napcatCredentials.wsHost" class="input input-bordered input-sm w-32" placeholder="0.0.0.0" />
                </div>
                <div class="border-b-base-content/5 flex items-center justify-between gap-2 border-b border-dashed py-2">
                  <span>{{ t("config.remoteIm.wsPort") }}</span>
                  <input v-model.number="napcatCredentials.wsPort" type="number" class="input input-bordered input-sm w-32" placeholder="6199" />
                </div>
                <div class="border-b-base-content/5 flex items-center justify-between gap-2 border-b border-dashed py-2">
                  <span>{{ t("config.remoteIm.wsToken") }}</span>
                  <input v-model="napcatCredentials.wsToken" class="input input-bordered input-sm w-32" :placeholder="t('config.remoteIm.wsTokenPlaceholder')" />
                </div>
              </template>

              <!-- 钉钉凭证 -->
              <template v-else-if="selectedChannel.platform === 'dingtalk'">
                <div class="border-b-base-content/5 flex flex-col gap-2 border-b border-dashed py-2 mt-2">
                  <span class="font-semibold">{{ t("config.remoteIm.dingtalkCredentials") }}</span>
                </div>
                <div class="border-b-base-content/5 flex items-center justify-between gap-2 border-b border-dashed py-2">
                  <span>{{ t("config.remoteIm.dingtalkClientId") }}</span>
                  <input
                    v-model="dingtalkCredentials.clientId"
                    class="input input-bordered input-sm w-72"
                    placeholder="dingxxxxxxxxxxxxxxxx"
                  />
                </div>
                <div class="border-b-base-content/5 flex items-center justify-between gap-2 border-b border-dashed py-2">
                  <span>{{ t("config.remoteIm.dingtalkClientSecret") }}</span>
                  <div class="flex items-center gap-2">
                    <input
                      v-model="dingtalkCredentials.clientSecret"
                      :type="showDingtalkSecret ? 'text' : 'password'"
                      class="input input-bordered input-sm w-72"
                      placeholder="xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"
                    />
                    <button
                      class="btn btn-xs btn-ghost"
                      type="button"
                      @click="showDingtalkSecret = !showDingtalkSecret"
                    >
                      {{ showDingtalkSecret ? t('config.remoteIm.hide') : t('config.remoteIm.show') }}
                    </button>
                  </div>
                </div>
              </template>

              <template v-else-if="selectedChannel.platform === 'weixin_oc'">
                <div class="border-b-base-content/5 flex flex-col gap-2 border-b border-dashed py-2 mt-2">
                  <span class="font-semibold">{{ t('config.remoteIm.weixinScanLogin') }}</span>
                </div>
                <div class="border-b-base-content/5 flex items-start justify-between gap-2 border-b border-dashed py-2">
                  <div class="flex flex-col gap-1">
                    <span>{{ t('config.remoteIm.loginStatus') }}</span>
                    <span class="opacity-70 break-all">{{ weixinStatusText }}</span>
                    <span v-if="weixinStatusMessage" class="opacity-60 break-all">{{ weixinStatusMessage }}</span>
                  </div>
                  <div class="flex items-center gap-2">
                    <button class="btn btn-primary" :disabled="weixinLoginBusy" @click="onWeixinLoginButtonClick">
                      {{ weixinLoginBusy ? t('config.remoteIm.processing') : (isWeixinLoggedIn ? t('config.remoteIm.logoutAndRescan') : t('config.remoteIm.scanLogin')) }}
                    </button>
                  </div>
                </div>
                <div v-if="isWeixinLoggedIn" class="border-b-base-content/5 flex items-center gap-2 border-b border-dashed py-2 text-success">
                  <span class="font-semibold">{{ t('config.remoteIm.loggedInReady') }}</span>
                </div>
                <div v-else-if="weixinLoginState.qrcodeImgContent" class="border-b-base-content/5 flex flex-col gap-2 border-b border-dashed py-2">
                  <span class="font-semibold">{{ t('config.remoteIm.scanQrCode') }}</span>
                  <img :src="weixinQrImageSrc" alt="weixin login qr" class="w-48 h-48 rounded-box border border-base-300 object-contain bg-white p-2" />
                </div>
              </template>

              <!-- QQ 官方机器人凭证 -->
              <template v-else-if="selectedChannel.platform === 'qq_official'">
                <div class="border-b-base-content/5 flex flex-col gap-2 border-b border-dashed py-2 mt-2">
                  <span class="font-semibold">{{ t('config.remoteIm.qqOfficialCredentials') }}</span>
                  <div class="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                    <div>
                      <label class="text-sm">{{ t('config.remoteIm.qqOfficialAppId') }}</label>
                      <input v-model="qqOfficialCredentials.appId" class="input input-bordered input-sm h-9 w-full text-xs" placeholder="102xxxxxxx" />
                    </div>
                    <div>
                      <label class="text-sm">{{ t('config.remoteIm.qqOfficialAppSecret') }}</label>
                      <div class="flex items-center gap-1.5">
                        <input
                          v-model="qqOfficialCredentials.appSecret"
                          :type="showQqOfficialSecret ? 'text' : 'password'"
                          class="input input-bordered input-sm h-9 w-full text-xs"
                          placeholder="xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"
                        />
                        <button
                          class="btn btn-md btn-ghost shrink-0 text-xs"
                          type="button"
                          @click="showQqOfficialSecret = !showQqOfficialSecret"
                        >
                          {{ showQqOfficialSecret ? t('config.remoteIm.hide') : t('config.remoteIm.show') }}
                        </button>
                      </div>
                    </div>
                  </div>
                  <label class="flex items-center gap-2 text-xs cursor-pointer">
                    <input v-model="qqOfficialCredentials.sandbox" type="checkbox" class="checkbox checkbox-sm" />
                    <span>{{ t('config.remoteIm.qqOfficialSandbox') }}</span>
                  </label>
                  <span class="text-xs text-base-content/60 leading-relaxed">{{ t('config.remoteIm.qqOfficialHint') }}</span>
                  <div class="flex flex-wrap items-center justify-between gap-3">
                    <div class="flex flex-col gap-1 min-w-0">
                      <span class="text-xs font-medium">{{ qqBindStatusText }}</span>
                      <span v-if="qqBindStatusMessage" class="text-xs text-base-content/60 break-all">{{ qqBindStatusMessage }}</span>
                    </div>
                    <button class="btn btn-md btn-primary" :disabled="qqBindBusy" @click="onQqBindButtonClick">
                      {{ qqBindBusy ? t('config.remoteIm.processing') : t('config.remoteIm.qqOfficialScanBind') }}
                    </button>
                  </div>
                  <div v-if="qqBindQrImageSrc" class="flex flex-col items-center gap-2 pt-2">
                    <img :src="qqBindQrImageSrc" :alt="t('config.remoteIm.qqBindQr')" class="w-48 h-48 rounded-box border border-base-300 object-contain bg-white p-2" />
                  </div>
                </div>
              </template>

              <!-- 飞书凭证 JSON -->
              <template v-else>
                <div class="border-b-base-content/5 flex flex-col gap-2 border-b border-dashed py-2 mt-2">
                  <span class="font-semibold">{{ t("config.remoteIm.credentialsJson") }}</span>
                  <textarea
                    v-model="credentialDrafts[selectedChannel.id]"
                    class="textarea textarea-bordered w-full min-h-20 font-mono"
                    spellcheck="false"
                    @blur="syncCredentialJson(selectedChannel)"
                  />
                </div>
              </template>

            <!-- 连接状态区域 (仅 OneBot v11) -->
            <template v-if="selectedChannel.platform === 'onebot_v11'">
              <div class="border-t border-base-300 mt-2 pt-2">
                <div class="flex items-center justify-between">
                  <span class="font-semibold">{{ t("config.remoteIm.connectionStatus") }}</span>
                  <button
                    class="btn btn-square btn-ghost"
                    :title="t('common.refresh')"
                    :disabled="isChannelOperationBusy(selectedChannel.id)"
                    @click="refreshChannelStatus"
                  >
                    <AppIcon name="refresh-cw" class="size-4" />
                  </button>
                </div>
                <div class="mt-2 flex items-center gap-2">
                  <span class="size-2 rounded-full" :class="channelStatus?.connected ? 'bg-success' : 'bg-base-300'"></span>
                  <span class="text-xs">
                    {{ onebotStatusText(channelStatus) }}
                  </span>
                </div>
              </div>

            </template>
          </div>

          <!-- 底部操作区（固定在滚动区外） -->
          <div class="px-3 py-2 shrink-0 border-t border-base-300 flex items-center justify-between">
            <button
              class="btn btn-ghost"
              :title="t('common.delete')"
              :disabled="saving || isChannelOperationBusy(selectedChannel.id)"
              @click="deleteSelectedChannel"
            >
              <AppIcon name="trash" class="size-4" />
              {{ t("common.delete") }}
            </button>
            <div class="flex items-center gap-2">
              <button
                v-if="selectedChannel.platform === 'onebot_v11'"
                class="btn btn-ghost"
                :title="t('common.reset')"
                @click="resetNapcatCredentials"
              >
                <AppIcon name="rotate-ccw" class="size-4" />
                {{ t("common.reset") }}
              </button>
              <button
                class="btn"
                :class="channelDirty ? 'btn-primary' : 'btn-ghost'"
                :disabled="!channelDirty || saving || isChannelOperationBusy(selectedChannel.id)"
                @click="saveChannels"
              >
                <AppIcon name="save" v-if="!saving && !isChannelOperationBusy(selectedChannel.id)" class="size-4" />
                <span v-else class="loading loading-spinner loading-xs"></span>
                {{ t("common.save") }}
              </button>
            </div>
          </div>
        </div>
      </div>
      <form method="dialog" class="modal-backdrop">
        <button @click.prevent="closeChannelConfigModal">close</button>
      </form>
    </dialog>

    <!-- 分组批量设置向导 -->
    <dialog
      ref="batchSettingsDialogRef"
      class="modal"
      @close="closeBatchSettingsWizard"
      @cancel.prevent="closeBatchSettingsWizard"
    >
      <div class="modal-box max-w-xl flex flex-col h-[80vh] max-h-[85vh] p-6 overflow-hidden">
        <!-- 顶部 Header（标题与关闭按钮同行展示） -->
        <div class="flex items-center justify-between shrink-0 mb-1">
          <h3 class="font-bold text-base">{{ t("config.remoteIm.batchSettingsTitle") }}</h3>
          <button
            class="btn btn-ghost btn-md btn-square -mr-2"
            type="button"
            @click="closeBatchSettingsWizard"
          >
            ✕
          </button>
        </div>

        <!-- 面包屑步骤导航（简洁纯粹，上下无多余分割线） -->
        <div v-if="batchSettingsWizard" class="breadcrumbs text-xs shrink-0 py-2 text-base-content/70">
          <ul>
            <li>
              <a
                v-if="batchSettingsWizard.step > 1 && !batchSettingsWizard.executing"
                class="cursor-pointer opacity-70 hover:opacity-100 hover:text-primary transition-colors"
                @click.prevent="batchSettingsWizard.step = 1"
              >
                {{ t("config.remoteIm.batchStepFields") }}
              </a>
              <span v-else :class="batchSettingsWizard.step === 1 ? 'font-bold text-primary' : 'opacity-40'">
                {{ t("config.remoteIm.batchStepFields") }}
              </span>
            </li>
            <li>
              <a
                v-if="batchSettingsWizard.step > 2 && !batchSettingsWizard.executing"
                class="cursor-pointer opacity-70 hover:opacity-100 hover:text-primary transition-colors"
                @click.prevent="batchSettingsWizard.step = 2"
              >
                {{ t("config.remoteIm.batchStepContacts") }}
              </a>
              <span v-else :class="batchSettingsWizard.step === 2 ? 'font-bold text-primary' : 'opacity-40'">
                {{ t("config.remoteIm.batchStepContacts") }}
              </span>
            </li>
            <li>
              <a
                v-if="batchSettingsWizard.step > 3 && !batchSettingsWizard.executing"
                class="cursor-pointer opacity-70 hover:opacity-100 hover:text-primary transition-colors"
                @click.prevent="batchSettingsWizard.step = 3"
              >
                {{ t("config.remoteIm.batchStepPreview") }}
              </a>
              <span v-else :class="batchSettingsWizard.step === 3 ? 'font-bold text-primary' : 'opacity-40'">
                {{ t("config.remoteIm.batchStepPreview") }}
              </span>
            </li>
            <li>
              <span :class="batchSettingsWizard.step === 4 ? 'font-bold text-primary' : 'opacity-40'">
                {{ t("config.remoteIm.batchStepResult") }}
              </span>
            </li>
          </ul>
        </div>

        <!-- 中间独立滚动区（严格锁定高度，内容溢出时在内部滚动） -->
        <OverlayScrollArea
          v-if="batchSettingsWizard"
          class="flex-1 min-h-0 h-full overflow-hidden"
          scroller-class="h-full pr-1"
        >
          <div
            v-if="batchSettingsWizard.error"
            class="alert alert-error mb-3 py-2 text-xs break-all"
          >
            {{ batchSettingsWizard.error }}
          </div>

          <!-- 第一步：选择要批量设置的项（所有项严格统一结构：左侧复选框，右侧同宽控件，未勾选禁用展示） -->
          <div v-if="batchSettingsWizard.step === 1" class="flex flex-col">
            <!-- 处理人格 -->
            <div class="border-b-base-content/10 flex items-center justify-between gap-3 border-b border-dashed py-3 last:border-b-0">
              <label class="flex cursor-pointer items-center gap-2.5 select-none">
                <input
                  type="checkbox"
                  class="checkbox checkbox-sm"
                  :checked="batchSettingsWizard.fields.agent"
                  @change="batchWizardToggleField('agent', ($event.target as HTMLInputElement).checked)"
                />
                <span class="text-xs font-medium">{{ t("config.remoteIm.processingAgent") }}</span>
              </label>
              <div class="w-56 max-w-full shrink-0">
                <AgentPersonaSelect
                  v-model:agent-id="batchSettingsWizard.agentId"
                  :personas="personas"
                  :persona-avatar-url-map="personaAvatarUrlMap"
                  :api-providers="config.apiProviders"
                  :expert-api-config-id="config.expertApiConfigId"
                  :tool-review-api-config-id="config.toolReviewApiConfigId"
                  :placeholder="t('config.remoteIm.processingAgentPlaceholder')"
                  :show-model="false"
                  :disabled="!batchSettingsWizard.fields.agent"
                  size="sm"
                />
              </div>
            </div>

            <!-- 首选模型（独立项） -->
            <div class="border-b-base-content/10 flex items-center justify-between gap-3 border-b border-dashed py-3 last:border-b-0">
              <label class="flex cursor-pointer items-center gap-2.5 select-none">
                <input
                  type="checkbox"
                  class="checkbox checkbox-sm"
                  :checked="batchSettingsWizard.fields.model"
                  @change="batchWizardToggleField('model', ($event.target as HTMLInputElement).checked)"
                />
                <span class="text-xs font-medium">{{ t("config.remoteIm.preferredModel") }}</span>
              </label>
              <ApiConfigPicker
                class="w-56 max-w-full shrink-0"
                size="sm"
                :model-value="batchSettingsWizard.preferredApiConfigId"
                :api-providers="config.apiProviders"
                capability="all"
                :placeholder="t('config.remoteIm.preferredModelUnset')"
                :disabled="!batchSettingsWizard.fields.model"
                @update:model-value="(val: string) => { if (batchSettingsWizard) batchSettingsWizard.preferredApiConfigId = val; }"
              />
            </div>

            <!-- 处理模式 -->
            <div class="border-b-base-content/10 flex items-center justify-between gap-3 border-b border-dashed py-3 last:border-b-0">
              <label class="flex cursor-pointer items-center gap-2.5 select-none">
                <input
                  type="checkbox"
                  class="checkbox checkbox-sm"
                  :checked="batchSettingsWizard.fields.processingMode"
                  @change="batchWizardToggleField('processingMode', ($event.target as HTMLInputElement).checked)"
                />
                <span class="text-xs font-medium">{{ t("config.remoteIm.processingMode") }}</span>
              </label>
              <PaiSelect
                :model-value="batchSettingsWizard.processingMode"
                :options="batchProcessingModeSelectOptions"
                size="sm"
                class="text-xs w-56 shrink-0"
                :disabled="!batchSettingsWizard.fields.processingMode"
                @update:model-value="onBatchProcessingModeChange"
              />
            </div>

            <!-- 入场时机 -->
            <div class="border-b-base-content/10 flex flex-col border-b border-dashed py-3 last:border-b-0">
              <div class="flex items-center justify-between gap-3">
                <label class="flex cursor-pointer items-center gap-2.5 select-none">
                  <input
                    type="checkbox"
                    class="checkbox checkbox-sm"
                    :checked="batchSettingsWizard.fields.activation"
                    @change="batchWizardToggleField('activation', ($event.target as HTMLInputElement).checked)"
                  />
                  <span class="text-xs font-medium">{{ t("config.remoteIm.activateMode") }}</span>
                </label>
                <PaiSelect
                  :model-value="batchSettingsWizard.activationMode"
                  :options="batchActivationModeSelectOptions"
                  size="sm"
                  class="text-xs w-56 shrink-0"
                  :disabled="!batchSettingsWizard.fields.activation"
                  @update:model-value="onBatchActivationModeChange"
                />
              </div>
              <div
                v-if="batchSettingsWizard.fields.activation && batchSettingsWizard.activationMode === 'keyword'"
                class="mt-2.5 pl-6.5"
              >
                <input
                  v-model="batchSettingsWizard.activationKeywordsText"
                  type="text"
                  class="input input-bordered input-sm text-xs w-full"
                  :placeholder="t('config.remoteIm.activateKeywordsPlaceholder')"
                />
              </div>
            </div>

            <!-- 应答策略 -->
            <div class="border-b-base-content/10 flex items-center justify-between gap-3 border-b border-dashed py-3 last:border-b-0">
              <label class="flex cursor-pointer items-center gap-2.5 select-none">
                <input
                  type="checkbox"
                  class="checkbox checkbox-sm"
                  :checked="batchSettingsWizard.fields.responseStrategy"
                  @change="batchWizardToggleField('responseStrategy', ($event.target as HTMLInputElement).checked)"
                />
                <span class="text-xs font-medium">{{ t("config.remoteIm.responseStrategy") }}</span>
              </label>
              <PaiSelect
                :model-value="batchSettingsWizard.responseStrategy"
                :options="batchResponseStrategySelectOptions"
                size="sm"
                class="text-xs w-56 shrink-0"
                :disabled="!batchSettingsWizard.fields.responseStrategy"
                @update:model-value="onBatchResponseStrategyChange"
              />
            </div>

            <!-- 通信开关 -->
            <div class="border-b-base-content/10 flex items-center justify-between gap-3 border-b border-dashed py-3 last:border-b-0">
              <label class="flex cursor-pointer items-center gap-2.5 select-none">
                <input
                  type="checkbox"
                  class="checkbox checkbox-sm"
                  :checked="batchSettingsWizard.fields.communication"
                  @change="batchWizardToggleField('communication', ($event.target as HTMLInputElement).checked)"
                />
                <span class="text-xs font-medium">{{ t("config.remoteIm.batchCommunicationLabel") }}</span>
              </label>
              <div class="flex items-center gap-4 shrink-0">
                <label class="flex cursor-pointer items-center gap-2 select-none">
                  <span class="text-xs opacity-80">{{ t("config.remoteIm.batchCommunicationToggle") }}</span>
                  <input
                    v-model="batchSettingsWizard.allowCommunication"
                    type="checkbox"
                    class="toggle toggle-primary toggle-sm"
                    :disabled="!batchSettingsWizard.fields.communication"
                  />
                </label>
                <label class="flex cursor-pointer items-center gap-2 select-none">
                  <span class="text-xs opacity-80">{{ t("config.remoteIm.allowSendFiles") }}</span>
                  <input
                    v-model="batchSettingsWizard.allowSendFiles"
                    type="checkbox"
                    class="toggle toggle-primary toggle-sm"
                    :disabled="!batchSettingsWizard.fields.communication"
                  />
                </label>
              </div>
            </div>

            <!-- 工作区权限 -->
            <div class="border-b-base-content/10 flex items-center justify-between gap-3 border-b border-dashed py-3 last:border-b-0">
              <label class="flex cursor-pointer items-center gap-2.5 select-none min-w-0">
                <input
                  type="checkbox"
                  class="checkbox checkbox-sm"
                  :checked="batchSettingsWizard.fields.workspaceAccess"
                  @change="batchWizardToggleField('workspaceAccess', ($event.target as HTMLInputElement).checked)"
                />
                <div class="min-w-0">
                  <div class="text-xs font-medium">{{ t("config.remoteIm.batchWorkspaceAccess") }}</div>
                  <div class="text-xs opacity-50">{{ t("config.remoteIm.batchWorkspaceAccessHint") }}</div>
                </div>
              </label>
              <PaiSelect
                :model-value="batchSettingsWizard.workspaceAccess"
                :options="batchWorkspaceAccessSelectOptions"
                size="sm"
                class="text-xs w-56 shrink-0"
                :disabled="!batchSettingsWizard.fields.workspaceAccess"
                @update:model-value="onBatchWorkspaceAccessChange"
              />
            </div>

            <!-- 移动到分组 -->
            <div class="border-b-base-content/10 flex items-center justify-between gap-3 border-b border-dashed py-3 last:border-b-0">
              <label class="flex cursor-pointer items-center gap-2.5 select-none">
                <input
                  type="checkbox"
                  class="checkbox checkbox-sm"
                  :checked="batchSettingsWizard.fields.group"
                  @change="batchWizardToggleField('group', ($event.target as HTMLInputElement).checked)"
                />
                <span class="text-xs font-medium">{{ t("config.remoteIm.batchMoveToGroup") }}</span>
              </label>
              <PaiSelect
                :model-value="batchSettingsWizard.targetGroupId"
                :options="batchTargetGroupSelectOptions"
                size="sm"
                class="text-xs w-56 shrink-0"
                :disabled="!batchSettingsWizard.fields.group"
                @update:model-value="onBatchTargetGroupChange"
              />
            </div>
          </div>

          <!-- 第二步：选择联系人（按分组罗列，支持折叠与三态勾选） -->
          <template v-else-if="batchSettingsWizard.step === 2">
            <div class="flex items-center justify-between gap-2 mb-3">
              <div class="text-xs font-medium">
                {{ t("config.remoteIm.batchSelectedCount", {
                  selected: batchSettingsWizard.selectedContactIds.length,
                  total: batchWizardScopedContacts.length
                }) }}
              </div>
              <div class="flex items-center gap-2">
                <div class="relative">
                  <input
                    v-model="batchSettingsWizard.contactSearchQuery"
                    type="text"
                    class="input input-bordered input-sm text-xs pl-8 w-44"
                    :placeholder="t('config.remoteIm.contactsSearchPlaceholder')"
                  />
                  <AppIcon name="search" class="pointer-events-none absolute left-2.5 top-2.5 size-4 text-base-content/45" />
                </div>
                <button
                  type="button"
                  class="btn btn-ghost btn-xs text-xs"
                  @click="batchWizardToggleAllContacts(true)"
                >
                  {{ t("config.remoteIm.batchSelectAll") }}
                </button>
                <button
                  type="button"
                  class="btn btn-ghost btn-xs text-xs"
                  @click="batchWizardToggleAllContacts(false)"
                >
                  {{ t("config.remoteIm.batchClearAll") }}
                </button>
              </div>
            </div>

            <div
              v-if="batchWizardScopedContacts.length === 0"
              class="py-12 text-center text-xs opacity-50"
            >
              {{ t("config.remoteIm.contactGroupEmpty") }}
            </div>
            <div v-else class="space-y-3">
              <ConfigGroup
                v-for="section in batchWizardContactSections"
                :key="section.key"
                flush
              >
                <div class="flex items-center justify-between gap-3 border-b border-base-200 px-3 py-2">
                  <span class="truncate text-sm font-semibold">{{ section.name }}</span>
                  <!-- 分组全选/全不选切换 -->
                  <button
                    type="button"
                    class="btn btn-ghost btn-xs h-6 px-1.5"
                    @click="batchWizardToggleContactGroup(
                      section.contacts,
                      batchWizardGroupSelectionState(section.contacts) !== 'all',
                    )"
                  >
                    <span
                      class="flex h-3.5 w-3.5 items-center justify-center rounded border transition"
                      :class="batchWizardStateBoxClasses(batchWizardGroupSelectionState(section.contacts))"
                    >
                      <AppIcon name="check" v-if="batchWizardGroupSelectionState(section.contacts) === 'all'" class="h-2.5 w-2.5" stroke-width="3" />
                      <AppIcon name="minus" v-else-if="batchWizardGroupSelectionState(section.contacts) === 'partial'" class="h-2.5 w-2.5" stroke-width="3" />
                    </span>
                  </button>
                </div>

                <!-- 分组内联系人列表 -->
                <div class="divide-y divide-base-200">
                  <label
                    v-for="contact in section.contacts"
                    :key="contact.id"
                    class="flex items-center gap-3 px-3 py-2 cursor-pointer hover:bg-base-200/40"
                  >
                    <input
                      type="checkbox"
                      class="checkbox checkbox-sm"
                      :checked="batchSettingsWizard.selectedContactIds.includes(contact.id)"
                      @change="batchWizardToggleContact(contact.id, ($event.target as HTMLInputElement).checked)"
                    />
                    <div class="flex-1 min-w-0 flex items-center gap-2 text-xs">
                      <span class="badge badge-ghost badge-sm font-normal">
                        {{ contactAgentLabel(contact) }}
                      </span>
                      <span class="truncate font-medium">
                        {{ contactSafeDisplayName(contact) }}
                      </span>
                    </div>
                    <span
                      v-if="isPrivateContact(contact)"
                      class="badge badge-ghost badge-xs opacity-60"
                    >
                      {{ t("config.remoteIm.private") }}
                    </span>
                  </label>
                </div>
              </ConfigGroup>
            </div>
          </template>

          <!-- 第三步：变更预览 -->
          <template v-else-if="batchSettingsWizard.step === 3">
            <div
              v-if="batchWizardChangedPreviews.length === 0"
              class="rounded-box border border-base-300 p-8 text-center text-xs opacity-50"
            >
              {{ t("config.remoteIm.batchNoChange") }}
            </div>
            <div v-else class="space-y-2">
              <div class="text-xs opacity-70 font-medium px-1">
                {{ t("config.remoteIm.batchPreviewSummary", {
                  changed: batchWizardChangedPreviews.length,
                  total: batchWizardPreviews.length,
                }) }}
              </div>
              <div class="rounded-box border border-base-300 p-2 divide-y divide-base-200">
                <div
                  v-for="preview in batchWizardChangedPreviews"
                  :key="preview.contactId"
                  class="py-2.5 px-2"
                >
                  <div class="mb-1 text-xs font-semibold">{{ preview.name }}</div>
                  <div class="space-y-1">
                    <div
                      v-for="change in preview.changes"
                      :key="change.label"
                      class="flex flex-wrap items-center gap-1.5 text-xs"
                    >
                      <span class="shrink-0 opacity-70">{{ change.label }}：</span>
                      <span class="opacity-50 line-through">{{ change.from }}</span>
                      <span class="opacity-50">→</span>
                      <span class="font-medium text-primary">{{ change.to }}</span>
                    </div>
                  </div>
                </div>
              </div>
            </div>
          </template>

          <!-- 第四步：执行结果 -->
          <template v-else>
            <div v-if="batchSettingsWizard.result" class="flex flex-col items-center py-6 text-center">
              <div class="flex h-12 w-12 items-center justify-center rounded-full bg-success/15 text-success mb-3">
                <AppIcon name="check" class="h-6 w-6 stroke-[2.5]" />
              </div>
              <div class="text-sm font-semibold mb-2">{{ t("common.success") || "设置已完成" }}</div>
              <div class="space-y-1 text-xs opacity-75">
                <div v-if="batchSettingsWizard.result.updatedContactCount > 0">
                  {{ t("config.remoteIm.batchResultContacts", {
                    count: batchSettingsWizard.result.updatedContactCount,
                  }) }}
                </div>
                <div v-if="batchSettingsWizard.result.movedContactCount > 0">
                  {{ t("config.remoteIm.batchResultMoved", {
                    count: batchSettingsWizard.result.movedContactCount,
                    name: contactGroupLabelById(batchSettingsWizard.targetGroupId),
                  }) }}
                </div>
                <div v-if="batchSettingsWizard.result.workspaceChangedContactCount > 0">
                  {{ t("config.remoteIm.batchResultWorkspace", {
                    count: batchSettingsWizard.result.workspaceChangedContactCount,
                  }) }}
                </div>
                <div v-if="batchSettingsWizard.fields.model">
                  {{ t("config.remoteIm.batchResultModel", {
                    updated: batchSettingsWizard.result.modelUpdatedCount,
                    skipped: batchSettingsWizard.result.modelSkippedCount,
                  }) }}
                </div>
              </div>
            </div>
          </template>
        </OverlayScrollArea>

        <!-- DaisyUI 原生 modal-action，shrink-0 确保永远固定在底部，绝不被裁切或遮盖 -->
        <div class="modal-action shrink-0 mt-3 pt-3 border-t border-base-content/10 flex items-center justify-between">
          <!-- 左侧：取消 / 上一步 -->
          <button
            v-if="batchSettingsWizard && batchSettingsWizard.step === 1"
            class="btn btn-md btn-ghost"
            type="button"
            @click="closeBatchSettingsWizard"
          >
            {{ t("common.cancel") }}
          </button>
          <button
            v-else-if="batchSettingsWizard && batchSettingsWizard.step > 1 && batchSettingsWizard.step < 4"
            class="btn btn-md btn-ghost"
            type="button"
            :disabled="batchSettingsWizard.executing"
            @click="batchSettingsWizard.step -= 1"
          >
            {{ t("config.remoteIm.batchStepBack") }}
          </button>
          <span v-else></span>

          <!-- 右侧：下一步 / 执行设置 / 完成 -->
          <div v-if="batchSettingsWizard" class="flex items-center gap-2">
            <button
              v-if="batchSettingsWizard.step === 1"
              class="btn btn-md btn-primary"
              type="button"
              @click="goToBatchWizardContactsStep"
            >
              {{ t("config.remoteIm.batchStepNext") }}
            </button>
            <button
              v-else-if="batchSettingsWizard.step === 2"
              class="btn btn-md btn-primary"
              type="button"
              :disabled="batchSettingsWizard.preparing"
              @click="goToBatchWizardPreviewStep"
            >
              <span v-if="batchSettingsWizard.preparing" class="loading loading-spinner loading-xs"></span>
              {{ t("config.remoteIm.batchStepNext") }}
            </button>
            <button
              v-else-if="batchSettingsWizard.step === 3"
              class="btn btn-md btn-primary"
              type="button"
              :disabled="batchSettingsWizard.executing || batchWizardChangedPreviews.length === 0"
              @click="executeBatchSettings"
            >
              <span v-if="batchSettingsWizard.executing" class="loading loading-spinner loading-xs"></span>
              {{ t("config.remoteIm.batchExecute") }}
            </button>
            <button
              v-else
              class="btn btn-md btn-primary"
              type="button"
              @click="closeBatchSettingsWizard"
            >
              {{ t("common.close") }}
            </button>
          </div>
        </div>
      </div>
      <form method="dialog" class="modal-backdrop">
        <button @click.prevent="closeBatchSettingsWizard">close</button>
      </form>
    </dialog>
    <!-- 页内确认弹窗：替代浏览器原生 confirm -->
    <dialog ref="confirmDialogRef" class="modal" @cancel.prevent="settleConfirm(false)">
      <div class="modal-box max-w-sm border border-base-300 bg-base-100">
        <h3 class="text-base font-semibold">{{ confirmRequest?.title }}</h3>
        <p class="mt-2 text-sm leading-relaxed whitespace-pre-wrap text-base-content/70">
          {{ confirmRequest?.message }}
        </p>
        <div class="modal-action mt-5 flex items-center justify-end gap-2">
          <button class="btn btn-md btn-ghost" type="button" @click="settleConfirm(false)">
            {{ t("common.cancel") }}
          </button>
          <button
            class="btn btn-md btn-ghost text-error hover:bg-error/10"
            type="button"
            @click="settleConfirm(true)"
          >
            {{ confirmRequest?.confirmText || t("common.confirm") }}
          </button>
        </div>
      </div>
    </dialog>

    <!-- 新建分组：弹窗命名（列表尾部按钮触发） -->
    <dialog ref="contactGroupCreateDialogRef" class="modal" @cancel.prevent="cancelContactGroupCreate">
      <div class="modal-box max-w-sm border border-base-300 bg-base-100">
        <h3 class="text-base font-semibold">{{ t("config.remoteIm.contactGroupCreateTitle") }}</h3>
        <input
          v-model="contactGroupNameDraft"
          type="text"
          class="input input-bordered input-sm mt-4 w-full"
          :placeholder="t('config.remoteIm.contactGroupNamePlaceholder')"
          :disabled="contactGroupBusy"
          @keydown.enter.prevent="submitContactGroupCreate"
          @keydown.esc.prevent="cancelContactGroupCreate"
        />
        <p v-if="contactGroupError" class="mt-2 text-xs text-error break-all whitespace-pre-wrap" style="overflow-wrap:anywhere">
          {{ contactGroupError }}
        </p>
        <div class="modal-action mt-5 flex items-center justify-end gap-2">
          <button class="btn btn-md btn-ghost" type="button" :disabled="contactGroupBusy" @click="cancelContactGroupCreate">
            {{ t("common.cancel") }}
          </button>
          <button class="btn btn-md btn-primary" type="button" :disabled="contactGroupBusy" @click="submitContactGroupCreate">
            <span v-if="contactGroupBusy" class="loading loading-spinner loading-xs"></span>
            <span>{{ t("common.confirm") }}</span>
          </button>
        </div>
      </div>
    </dialog>

  </SettingsPageShell>
</template>

<script setup lang="ts">
import { computed, inject, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import { invokeTauri as invokeRemote, openTransportWindow, emitTransportEvent, openTransportFileDialog } from "../../../../services/tauri-api";
import type { AppConfig, LegacyShellWorkspaceAccess, PersonaProfile, RemoteImChannelConfig, RemoteImContact, RemoteImContactGroup, RemoteImPlatform, ShellWorkspace, ShellWorkspaceAccess } from "../../../../types/app";
import { normalizeRemoteWorkspaceAccess } from "../../../../utils/shell-workspaces";
import SettingsPageShell from "../../components/SettingsPageShell.vue";
import type { SettingsBreadcrumbBadge, SettingsBreadcrumbItem } from "../../components/settings-breadcrumb-types";
import AgentPersonaSelect from "../../../shared/components/AgentPersonaSelect.vue";
import ApiConfigPicker from "../../components/ApiConfigPicker.vue";
import WorkspaceConfigCard from "../../../shared/components/WorkspaceConfigCard.vue";
import PaiSelect from "../../../shared/components/PaiSelect.vue";
import type { PaiSelectOption } from "../../../shared/components/PaiSelect.vue";
import OverlayScrollArea from "../../../shared/components/OverlayScrollArea.vue";
import ChannelBehaviorSettingsModal from "./remote-im/ChannelBehaviorSettingsModal.vue";
import ConfigGroup from "../../components/ConfigGroup.vue";
import PaiQqScene from "./remote-im/PaiQqScene.vue";
import { belongsToScene, isQqScene, qqSceneKeys, remoteImTransport, useQqSceneDrafts, type QqScene, type QqCapabilities } from "./remote-im/qq-scenes";
import { useDetailTabs } from "./remote-im/detail-tabs";
import { useUnsavedChangesGuard } from "../../composables/use-unsaved-changes-guard";
import RemoteImPageTemplate from "./remote-im/RemoteImPageTemplate.vue";
import { usePaiCollapseAnimation } from "../../components/usePaiCollapseAnimation";
import type { ChannelConnectionStatus, ChannelLogEntry, QqOfficialBindPollResult, QqOfficialBindStartResult, WeixinLoginStatus } from "./remote-im/types";
import { buildContactLogDisplayItem, type ContactLogDisplayItem } from "./remote-im/contact-log-display";
import {
  createQqSceneSettings,
  CONTACT_GROUP_KEY_ATTR,
  contactCommunicationToggleClass,
  contactCommunicationToggleEnabled,
  cloneChannelBehaviorSettings,
  contactGroupKeyFromEvent,
  formatLogTime,
  normalizeActivationMode,
  normalizeProcessingMode,
  normalizeResponseStrategy,
  parseActivationKeywords,
  shouldOpenContactGroupMenu,
} from "./remote-im/helpers";

const props = defineProps<{
  config: AppConfig;
  personas: PersonaProfile[];
  personaAvatarUrlMap: Record<string, string>;
  saveConfigAction: () => Promise<boolean> | boolean;
  setStatusAction: (text: string) => void;
}>();

const { t } = useI18n();
const unsavedGuard = useUnsavedChangesGuard();
const transport = inject(remoteImTransport, null);
const invokeTauri = transport?.invoke ?? invokeRemote;
// 联系人展开区的折叠动画与卡片组件同一套参数
const { animateCollapseEnter, animateCollapseLeave, cleanupCollapseAnimation } = usePaiCollapseAnimation();
const WEIXIN_OC_BOT_TYPE = "3";
const WEIXIN_OC_QR_POLL_INTERVAL = 1;
const WEIXIN_OC_LONG_POLL_TIMEOUT_MS = 35000;
const WEIXIN_OC_API_TIMEOUT_MS = 15000;
type ContactPillMenuKind = "activation" | "processing" | "response" | "files" | "group";
type ContactPillMenuOption = {
  key: string;
  label: string;
  active: boolean;
  value: string | boolean;
};
type ContactPillMenuState = {
  contactId: string;
  kind: ContactPillMenuKind;
  left: number;
  top: number;
  widthClass: string;
  options: ContactPillMenuOption[];
};
type BatchWizardFieldKey =
  | "agent"
  | "model"
  | "processingMode"
  | "activation"
  | "responseStrategy"
  | "communication"
  | "workspaceAccess"
  | "group";
type BatchWizardChange = { label: string; from: string; to: string };
type BatchWizardPreview = { contactId: string; name: string; changes: BatchWizardChange[] };
type BatchWizardContactSection = { key: string; name: string; contacts: RemoteImContact[] };
type BatchSettingsWizardState = {
  step: number;
  fields: Record<BatchWizardFieldKey, boolean>;
  agentId: string;
  setPreferredModel: boolean;
  preferredApiConfigId: string;
  processingMode: "qa" | "continuous";
  activationMode: RemoteImContact["activationMode"];
  activationKeywordsText: string;
  responseStrategy: NonNullable<RemoteImContact["responseStrategy"]>;
  allowCommunication: boolean;
  allowSendFiles: boolean;
  workspaceAccess: LegacyShellWorkspaceAccess;
  /** 移动到分组的目标分组 id，空字符串表示未分组。 */
  targetGroupId: string;
  selectedContactIds: string[];
  contactSearchQuery: string;
  contactModels: Record<string, ContactConversationModel>;
  preparing: boolean;
  executing: boolean;
  error: string;
  result: {
    updatedContactCount: number;
    workspaceChangedContactCount: number;
    modelUpdatedCount: number;
    modelSkippedCount: number;
    movedContactCount: number;
  } | null;
};
type ContactSettingsClipboard = {
  boundAgentId: string;
  /** 会话首选模型：模型属于联系人的会话，复制设置时一并带上。 */
  preferredApiConfigId: string;
  processingMode: "qa" | "continuous";
  activationMode: RemoteImContact["activationMode"];
  activationKeywordsText: string;
  responseStrategy: NonNullable<RemoteImContact["responseStrategy"]>;
  allowReceive: boolean;
  allowSend: boolean;
  allowSendFiles: boolean;
};
const saving = ref(false);
const contactsLoading = ref(false);
const contactsError = ref("");
const contacts = ref<RemoteImContact[]>([]);
/** QQ 官方渠道的通讯录同步状态：按渠道记，避免切换渠道后串状态。 */
const qqContactSync = ref<{
  channelId: string;
  phase: "idle" | "syncing" | "success" | "error";
  message: string;
}>({ channelId: "", phase: "idle", message: "" });
const qqContactSyncBusy = computed(() => qqContactSync.value.phase === "syncing");
const qqContactSyncStatusText = computed(() => {
  const channel = selectedChannel.value;
  if (!channel || channel.platform !== "qq_official") return "";
  if (qqContactSync.value.channelId !== channel.id) return "";
  return qqContactSync.value.message;
});
/** 联系人自定义分组：后端按渠道存储，前端只缓存当前加载结果。 */
const contactGroups = ref<RemoteImContactGroup[]>([]);
const contactGroupEditMode = ref<"create" | "rename" | null>(null);
const contactGroupEditTargetId = ref("");
const contactGroupNameDraft = ref("");
const contactGroupError = ref("");
const contactGroupBusy = ref(false);
const batchSettingsDialogRef = ref<HTMLDialogElement | null>(null);
const batchSettingsWizard = ref<BatchSettingsWizardState | null>(null);
const channelOperationIds = ref<Record<string, boolean>>({});
const contactOperationIds = ref<Record<string, boolean>>({});
const credentialDrafts = ref<Record<string, string>>({});
const napcatCredentials = ref({ wsHost: "0.0.0.0", wsPort: 6199, wsToken: "" });
const dingtalkCredentials = ref({ clientId: "", clientSecret: "" });
const qqOfficialCredentials = ref({ appId: "", appSecret: "", sandbox: false });
const weixinCredentials = ref({
  baseUrl: "https://ilinkai.weixin.qq.com",
  botType: WEIXIN_OC_BOT_TYPE,
  qrPollInterval: WEIXIN_OC_QR_POLL_INTERVAL,
  longPollTimeoutMs: WEIXIN_OC_LONG_POLL_TIMEOUT_MS,
  apiTimeoutMs: WEIXIN_OC_API_TIMEOUT_MS,
});
const showDingtalkSecret = ref(false);
const showQqOfficialSecret = ref(false);
const suppressCredentialSync = ref(false);
const inDetailMode = ref(false);

const selectedChannelId = ref<string>("");
const channels = computed(() => props.config.remoteImChannels || []);




async function enterChannel(channelId: string) {
  // 切渠道会收起联系人设置并清掉草稿，未保存的修改先问一句。
  if (contactDraftDirty.value && !(await unsavedGuard.confirmLeaveIfDirty())) return;
  selectedChannelId.value = channelId;
  inDetailMode.value = true;
  cancelContactGroupEdit();
  void refreshContactGroups();
}

// 页内确认弹窗：不用浏览器原生 confirm（系统弹窗风格与产品界面不一致，红豆明确不允许）
type ConfirmRequest = { title: string; message: string; confirmText?: string };
const confirmDialogRef = ref<HTMLDialogElement | null>(null);
const confirmRequest = ref<ConfirmRequest | null>(null);
let confirmResolver: ((ok: boolean) => void) | null = null;

function askConfirm(request: ConfirmRequest): Promise<boolean> {
  confirmRequest.value = request;
  confirmDialogRef.value?.showModal();
  return new Promise<boolean>((resolve) => {
    confirmResolver = resolve;
  });
}

function settleConfirm(ok: boolean) {
  confirmDialogRef.value?.close();
  confirmRequest.value = null;
  confirmResolver?.(ok);
  confirmResolver = null;
}

async function backToChannels() {
  if (qqBusy.value || contactSaving.value) return;
  if (isQq.value && qqHasDrafts.value && !(await unsavedGuard.confirmLeaveIfDirty())) return;
  if (channelDirty.value) {
    const confirmLeave = await askConfirm({
      title: t("config.unsavedConfirm.title"),
      message: t("config.skill.confirmLeaveUnsaved") || "当前渠道有未保存的修改，确认返回列表吗？",
      confirmText: t("common.confirm"),
    });
    if (!confirmLeave) return;
  }
  // 联系人草稿是另一份独立草稿：渠道没改、联系人改了，同样不能就这么走掉。
  if (contactDraftDirty.value && !(await unsavedGuard.confirmLeaveIfDirty())) return;
  inDetailMode.value = false;
  // 不清渠道 id 的话，重进同一个渠道时 watch 不触发，会停在上一次的 tab 上
  selectedChannelId.value = "";
  resetDetailTab();
}

function getChannelContactCount(channelId: string): number {
  return contacts.value.filter((c) => c.channelId === channelId).length;
}

function getChannelStatusInfo(channel: RemoteImChannelConfig) {
  if (!channel.enabled) {
    return { dot: "bg-base-300", text: t("config.remoteIm.statusDisabled"), connected: false };
  }
  const runtime = channelRuntimeStates.value[channel.id];
  if (
    channel.platform === "onebot_v11" ||
    channel.platform === "dingtalk" ||
    channel.platform === "qq_official"
  ) {
    if (runtime?.connected) {
      return { dot: "bg-success", text: t("config.remoteIm.statusConnected"), connected: true };
    }
    return { dot: "bg-warning", text: t("config.remoteIm.statusConnecting"), connected: false };
  }
  if (channel.platform === "weixin_oc") {
    const wLogin = weixinLoginStates.value[channel.id];
    if (runtime?.connected || wLogin?.connected) {
      return { dot: "bg-success", text: t("config.remoteIm.statusConnected"), connected: true };
    }
    return { dot: "bg-warning", text: t("config.remoteIm.waitingScan"), connected: false };
  }
  if (channel.platform === "feishu") {
    return { dot: "bg-info", text: t("config.remoteIm.statusConnected"), connected: true };
  }
  return { dot: "bg-success", text: t("config.remoteIm.statusConnected"), connected: true };
}

function platformBadgeText(platform: RemoteImPlatform): string {
  switch (platform) {
    case "weixin_oc": return "微";
    case "dingtalk": return "钉";
    case "feishu": return "飞";
    case "onebot_v11": return "QQ";
    case "qq_official": return "官";
    default: return "IM";
  }
}

function getPlatformIconColor(platform: RemoteImPlatform): string {
  switch (platform) {
    case "weixin_oc":
      return "text-emerald-500 bg-emerald-500/10 border-emerald-500/20";
    case "dingtalk":
      return "text-blue-500 bg-blue-500/10 border-blue-500/20";
    case "feishu":
      return "text-cyan-500 bg-cyan-500/10 border-cyan-500/20";
    case "onebot_v11":
      return "text-amber-500 bg-amber-500/10 border-amber-500/20";
    case "qq_official":
      return "text-sky-500 bg-sky-500/10 border-sky-500/20";
    default:
      return "text-primary bg-primary/10 border-primary/20";
  }
}

const channelStatus = ref<ChannelConnectionStatus | null>(null);
const channelLogs = ref<ChannelLogEntry[]>([]);
const channelLogsDialogRef = ref<HTMLDialogElement | null>(null);
const channelLogsModalOpen = ref(false);
const channelLogsLoading = ref(false);
const contactLogs = ref<ChannelLogEntry[]>([]);
const contactLogsDialogRef = ref<HTMLDialogElement | null>(null);
const contactLogsModalOpen = ref(false);
const contactLogsLoading = ref(false);
const contactLogsContactId = ref("");
const addChannelDialogRef = ref<HTMLDialogElement | null>(null);
const addChannelModalOpen = ref(false);
const channelConfigDialogRef = ref<HTMLDialogElement | null>(null);
const channelConfigModalOpen = ref(false);

function syncAddChannelDialog() {
  const d = addChannelDialogRef.value;
  if (!d) return;
  if (addChannelModalOpen.value) {
    if (!d.open) d.showModal();
  } else if (d.open) d.close();
}
function syncChannelLogsDialog() {
  const d = channelLogsDialogRef.value;
  if (!d) return;
  if (channelLogsModalOpen.value) {
    if (!d.open) d.showModal();
  } else if (d.open) d.close();
}
function syncContactLogsDialog() {
  const d = contactLogsDialogRef.value;
  if (!d) return;
  if (contactLogsModalOpen.value) {
    if (!d.open) d.showModal();
  } else if (d.open) d.close();
}
function syncChannelConfigDialog() {
  const d = channelConfigDialogRef.value;
  if (!d) return;
  if (channelConfigModalOpen.value) {
    if (!d.open) d.showModal();
  } else if (d.open) d.close();
}

watch(addChannelModalOpen, syncAddChannelDialog);
watch(addChannelDialogRef, syncAddChannelDialog);
watch(channelLogsModalOpen, syncChannelLogsDialog);
watch(channelLogsDialogRef, syncChannelLogsDialog);
watch(contactLogsModalOpen, syncContactLogsDialog);
watch(contactLogsDialogRef, syncContactLogsDialog);
watch(channelConfigModalOpen, syncChannelConfigDialog);
watch(channelConfigDialogRef, syncChannelConfigDialog);
const selectedContactId = ref<string>("");
const contactPillMenu = ref<ContactPillMenuState | null>(null);
const contactSettingsClipboard = ref<ContactSettingsClipboard | null>(null);
const contactSaving = ref(false);
const contactDeleting = ref(false);
const channelRuntimeStates = ref<Record<string, ChannelConnectionStatus | null>>({});
const weixinLoginStates = ref<Record<string, WeixinLoginStatus | null>>({});
const weixinLoginBusy = ref(false);
let weixinLoginPollTimer: ReturnType<typeof setInterval> | null = null;
let channelStatusTimer: ReturnType<typeof setInterval> | null = null;

const selectedChannel = computed(() =>
  channels.value.find((ch) => ch.id === selectedChannelId.value) ?? null,
);

const weixinLoginState = computed(() => {
  const channelId = selectedChannel.value?.id || "";
  return weixinLoginStates.value[channelId] || {
    channelId,
    connected: false,
    status: "",
    message: "",
    sessionKey: "",
    qrcode: "",
    qrcodeImgContent: "",
    accountId: "",
    userId: "",
    baseUrl: "",
    lastError: "",
  };
});

function looksLikeBase64(value: string): boolean {
  if (!value || value.length < 64) return false;
  return /^[A-Za-z0-9+/=]+$/.test(value);
}

const weixinQrImageSrc = computed(() => {
  const raw = String(weixinLoginState.value.qrcodeImgContent || "").trim();
  if (!raw) return "";
  if (raw.startsWith("data:image/")) return raw;
  if (/^https?:\/\//i.test(raw)) {
    return `https://api.qrserver.com/v1/create-qr-code/?size=384x384&margin=0&data=${encodeURIComponent(raw)}`;
  }
  if (looksLikeBase64(raw)) {
    return `data:image/png;base64,${raw}`;
  }
  return raw;
});
const persistedWeixinCredentials = computed(() => {
  const creds = selectedChannel.value?.credentials;
  if (!creds || typeof creds !== "object") {
    return { token: "", accountId: "", userId: "" };
  }
  const record = creds as Record<string, unknown>;
  return {
    token: String(record.token || "").trim(),
    accountId: String(record.accountId || "").trim(),
    userId: String(record.userId || "").trim(),
  };
});
const weixinRuntimeStatus = computed(() =>
  selectedChannel.value ? channelRuntimeStates.value[selectedChannel.value.id] ?? null : null,
);
const weixinStatusText = computed(() => {
  if (weixinRuntimeStatus.value?.connected) return t('config.remoteIm.weixinConnected');
  if (isWeixinLoggedIn.value) return t('config.remoteIm.weixinLoggedIn');
  const status = String(weixinLoginState.value.status || "").trim().toLowerCase();
  if (status === "wait" || status === "scanned" || status === "scaned") return t('config.remoteIm.waitingScanConfirm');
  if (status === "need_login" || status === "idle") return t('config.remoteIm.waitingScan');
  if (status === "confirmed" || status === "logged_in") return t('config.remoteIm.weixinLoggedIn');
  return t('config.remoteIm.waitingScan');
});
const weixinStatusMessage = computed(() => {
  if (weixinRuntimeStatus.value?.connected) {
    return t('config.remoteIm.credentialsSaved');
  }
  if (isWeixinLoggedIn.value) {
    return t('config.remoteIm.credentialsSaved');
  }
  const status = String(weixinLoginState.value.status || "").trim().toLowerCase();
  if (status === "wait" || status === "scanned" || status === "scaned") {
    return t('config.remoteIm.confirmLoginInWeixin');
  }
  const errorMessage = String(weixinLoginState.value.lastError || "").trim();
  return errorMessage || "";
});
const isWeixinLoggedIn = computed(() => {
  const status = String(weixinLoginState.value.status || "").trim().toLowerCase();
  if (weixinLoginState.value.connected) return true;
  if (weixinRuntimeStatus.value?.connected) return true;
  if (status === "confirmed" || status === "logged_in") return true;
  if (!!String(weixinLoginState.value.accountId || "").trim()) return true;
  if (!!persistedWeixinCredentials.value.token) return true;
  return !!persistedWeixinCredentials.value.accountId;
});
const channelPlatformOptions = computed<Array<{ platform: RemoteImPlatform; label: string }>>(() => [
  { platform: "onebot_v11", label: t("config.remoteIm.platformOptions.onebotV11") },
  { platform: "feishu", label: t("config.remoteIm.platformOptions.feishu") },
  { platform: "dingtalk", label: t("config.remoteIm.platformOptions.dingtalk") },
  { platform: "weixin_oc", label: t("config.remoteIm.platformOptions.weixinOc") },
  { platform: "qq_official", label: t("config.remoteIm.platformOptions.qqOfficial") },
]);
const channelPlatformSelectOptions = computed<PaiSelectOption[]>(() => (
  channelPlatformOptions.value.map((option) => ({ value: option.platform, label: option.label }))
));

async function onChannelPlatformChange(value: string | number) {
  if (saving.value || contactSaving.value || !selectedChannel.value) return;
  if (isQq.value && qqHasDrafts.value && !(await unsavedGuard.confirmLeaveIfDirty())) return;
  resetDetailTab();
  selectedChannel.value.platform = String(value) as RemoteImPlatform;
  if (value === "qq_official") selectedChannel.value.qqScenes ??= createQqSceneSettings();
}

const channelSnapshot = computed(() => {
  const ch = selectedChannel.value;
  if (!ch) return "";
  const credStr = JSON.stringify(ch.credentials || {}, Object.keys(ch.credentials || {}).sort());
  return JSON.stringify({
    name: ch.name,
    platform: ch.platform,
    enabled: ch.enabled,
    receiveFiles: ch.receiveFiles,
    streamingSend: ch.streamingSend,
    showToolCalls: ch.showToolCalls,
    filterMarkdown: ch.filterMarkdown,
    credentials: credStr,
  });
});
const lastSavedChannelSnapshot = ref(channelSnapshot.value);
const channelDirty = computed(() => channelSnapshot.value !== lastSavedChannelSnapshot.value);

/** 详情页两个设置面：渠道设置 / 联系人设置，靠 shell 的 tabs 切换（页面内存态，不落盘）。
 *  删掉最后一个渠道后 `hasChannel` 为 false，tabs 自动为空，不会留下无反应的 tab。
 *  头部内边距不用在这里操心：`SettingsPageShell` 按有没有 tab 自己取。 */
const legacyTabs = useDetailTabs({
  inDetailMode,
  hasChannel: computed(() => !!selectedChannel.value),
  channelDirty,
  channelLabel: computed(() => t("config.remoteIm.channelSettingsTab")),
  contactsLabel: computed(() => t("config.remoteIm.contactsSettingsTab")),
});

const isQq = computed(() => selectedChannel.value?.platform === "qq_official");
const qqDefaultKeys = ["private", "group"] as const;
const qqDefaults = ref<(typeof qqDefaultKeys)[number] | null>(null);
const qqBatchGroup = ref<string | null>(null);
const { draft: qqDraft, saved: qqSaved, clipboard: qqClipboard, busy: qqBusy,
  dirty: qqDirty, reset: resetQqDrafts, save: persistQqScenes } = useQqSceneDrafts(selectedChannel, () => props.saveConfigAction());
const qqCapabilities = ref<QqCapabilities | null>(null);
const qqError = ref("");
const { detailTab, tabs: detailTabs } = legacyTabs;
function resetDetailTab() {
  legacyTabs.resetTab();
  qqDefaults.value = null;
  qqBatchGroup.value = null;
  qqError.value = "";
}
function onDetailTabChange(key: string) {
  legacyTabs.selectTab(key);
  if (isQq.value) cancelContactGroupEdit();
}
async function refreshQqCapabilities() {
  const channelId = selectedChannelId.value;
  if (!isQq.value || !inDetailMode.value) return;
  try {
    const result = await invokeTauri<QqCapabilities>("qq_official_scene_status", { input: { channelId } });
    if (selectedChannelId.value === channelId) qqCapabilities.value = result;
  } catch {
    if (selectedChannelId.value === channelId) qqCapabilities.value = null;
  }
}
watch([selectedChannelId, isQq, inDetailMode, () => selectedChannel.value?.enabled], () => {
  qqCapabilities.value = null;
  void refreshQqCapabilities();
});

// 进入详情时按通讯录是否为空选默认面；本次进入只自动定一次，之后用户怎么切都不干预。
const detailTabAutoResolved = ref(false);

watch(selectedChannelId, () => {
  detailTabAutoResolved.value = false;
  // 换渠道先落在平台面，等联系人加载完再决定要不要切到通讯录
  resetDetailTab();
});

const remoteImBreadcrumb = computed<SettingsBreadcrumbItem[]>(() => {
  const channel = selectedChannel.value;
  if (!inDetailMode.value || !channel) return [{ label: t("config.tabs.remoteIm") }];
  const badges: SettingsBreadcrumbBadge[] = [];
  const status = getChannelStatusInfo(channel);
  badges.push({
    text: status.text,
    class: channel.enabled ? "badge-neutral" : "border-base-300 bg-base-100 text-base-content/60",
    dotClass: status.dot,
  });
  if (channelDirty.value) badges.push({ text: t("config.skill.unsaved") });
  return [
    { label: t("config.tabs.remoteIm"), title: t("config.remoteIm.backToChannels"), onClick: backToChannels },
    { label: channel.name || platformLabelText(channel.platform), badges },
  ];
});

function isChannelOperationBusy(channelId: string): boolean {
  return !!channelOperationIds.value[channelId];
}

function setChannelOperationBusy(channelId: string, busy: boolean) {
  if (busy) {
    channelOperationIds.value = { ...channelOperationIds.value, [channelId]: true };
    return;
  }
  const next = { ...channelOperationIds.value };
  delete next[channelId];
  channelOperationIds.value = next;
}

function isContactOperationBusy(contactId: string): boolean {
  return !!contactOperationIds.value[contactId];
}

async function withContactOperation(contactId: string, action: () => Promise<unknown>) {
  if (isContactOperationBusy(contactId)) return;
  contactOperationIds.value = { ...contactOperationIds.value, [contactId]: true };
  try {
    await action();
  } finally {
    const next = { ...contactOperationIds.value };
    delete next[contactId];
    contactOperationIds.value = next;
  }
}

/** 联系人按平台账号排序（QQ 号这类纯数字按数值大小，其它按字典序），避免按最近消息时间导致列表频繁变动。 */
function compareContactByRemoteId(a: RemoteImContact, b: RemoteImContact): number {
  return String(a.remoteContactId || "").localeCompare(
    String(b.remoteContactId || ""),
    undefined,
    { numeric: true },
  );
}

const currentChannelContacts = computed(() => {
  if (!selectedChannelId.value) return [];
  return contacts.value
    .filter((c) => c.channelId === selectedChannelId.value)
    .sort(compareContactByRemoteId);
});

// 进入详情时按通讯录是否为空选默认面；本次进入只自动定一次，之后用户怎么切都不干预。
watch(
  [inDetailMode, contactsLoading, () => currentChannelContacts.value.length],
  () => {
    if (!inDetailMode.value || contactsLoading.value || detailTabAutoResolved.value) return;
    detailTabAutoResolved.value = true;
    // 通讯录不为空就直接打开通讯录：进来大概率是要看联系人，不是改平台参数
    if (currentChannelContacts.value.length > 0) onDetailTabChange("contacts");
  },
);

/** 联系人分组：每个渠道各自一套，只属于一个分组，未分组用空 groupId 表示。 */
const currentChannelGroups = computed(() => (
  contactGroups.value
    .filter((group) => group.channelId === selectedChannelId.value)
    .slice()
    .sort((a, b) => (a.sortOrder - b.sortOrder) || a.name.localeCompare(b.name))
));

function contactGroupIdOf(contact: RemoteImContact): string {
  return String(contact.groupId || "").trim();
}

/** 分组名：未分组、以及指向不存在分组的 groupId，都回落为「未分组」。 */
function contactGroupLabelById(groupId: string): string {
  const id = String(groupId || "").trim();
  if (!id) return t("config.remoteIm.contactGroupUngrouped");
  return currentChannelGroups.value.find((group) => group.id === id)?.name
    ?? t("config.remoteIm.contactGroupUngrouped");
}

/** 联系人列表分段：按自定义分组罗列，未分组固定最后，空分组不占位。 */
type ContactListSection = {
  key: string;
  name: string;
  group: RemoteImContactGroup | null;
  items: RemoteImContact[];
};

const contactListSections = computed<ContactListSection[]>(() => {
  const sections: ContactListSection[] = [];
  for (const group of currentChannelGroups.value) {
    sections.push({
      key: group.id,
      name: group.name,
      group,
      items: currentChannelContacts.value.filter((item) => contactGroupIdOf(item) === group.id),
    });
  }
  // 未分组固定放尾部：即使暂时为空也留着，用户知道联系人还没归组时会长在这里
  sections.push({
    key: "ungrouped",
    name: t("config.remoteIm.contactGroupUngrouped"),
    group: null,
    items: currentChannelContacts.value.filter((item) => !contactGroupIdOf(item)),
  });
  return sections;
});

const contactListEmptyText = computed(() =>
  currentChannelContacts.value.length === 0 ? t("config.remoteIm.contactsEmpty") : "",
);

const contactActivationModeOrder: RemoteImContact["activationMode"][] = ["always", "keyword", "never"];

const selectedContact = computed(() =>
  currentChannelContacts.value.find((item) => item.id === selectedContactId.value) ?? null,
);
const contactLogsTarget = computed(() =>
  contacts.value.find((item) => item.id === contactLogsContactId.value) ?? null,
);
const contactLogsTitle = computed(() => {
  const target = contactLogsTarget.value;
  if (!target) return "-";
  return contactSafeDisplayName(target);
});
type ContactEditDraft = {
  boundAgentId: string;
  activationKeywordsText: string;
  shellWorkspaces: ShellWorkspace[];
};
const contactDraft = ref<ContactEditDraft | null>(null);
/**
 * 当前展开联系人的会话模型归属：模型存在联系人的会话（preferred_api_config_id）。
 * conversationExists 为 false 表示会话已被删除/归档，此时模型选择器禁用。
 */
const contactConversationModel = ref<{
  conversationId: string;
  conversationExists: boolean;
  preferredApiConfigId: string;
}>({ conversationId: "", conversationExists: false, preferredApiConfigId: "" });
const contactDraftSnapshot = ref("");
const contactDraftDirty = computed(() =>
  !!contactDraft.value && JSON.stringify(contactDraft.value) !== contactDraftSnapshot.value,
);
// Shell panels remount between scenes. Preserve each edited workspace under its local contact id.
const qqWorkspaces = ref<Record<string, { scene: QqScene; draft: ContactEditDraft; snapshot: string }>>({});
watch([selectedChannelId, isQq], () => { qqWorkspaces.value = {}; });
watch(contactDraft, (draft) => {
  const item = selectedContact.value;
  if (!isQq.value || !item || !draft || !isQqScene(item.remoteContactType)) return;
  if (contactDraftDirty.value) qqWorkspaces.value[item.id] = { scene: item.remoteContactType, draft, snapshot: contactDraftSnapshot.value };
  else delete qqWorkspaces.value[item.id];
}, { deep: true });
function hasQqChanges(scene: QqScene) {
  return qqDirty.value.includes(scene) || Object.values(qqWorkspaces.value).some((entry) => entry.scene === scene);
}
const qqHasDrafts = computed(() => !!qqDirty.value.length || !!Object.keys(qqWorkspaces.value).length);
function selectQqContact(id: string) {
  selectedContactId.value = id;
  const entry = qqWorkspaces.value[id];
  if (entry) {
    contactDraft.value = entry.draft;
    contactDraftSnapshot.value = entry.snapshot;
  } else syncSelectedContactDraft();
  contactConversationModel.value = { conversationId: "", conversationExists: false, preferredApiConfigId: "" };
  if (id) void refreshContactConversationModel(id);
}
function qqScopeText(key: QqScene) {
  const { contacts: next, ...defaults } = qqDraft.value[key];
  const { contacts: previous, ...before } = qqSaved.value[key];
  const all = JSON.stringify(defaults) !== JSON.stringify(before);
  const count = currentChannelContacts.value.filter((item) => belongsToScene(item, selectedChannelId.value, key)
    && (all || qqWorkspaces.value[item.id] || JSON.stringify(next[item.id]) !== JSON.stringify(previous[item.id]))).length;
  return t(all ? "config.remoteIm.qq.defaultsScope" : "config.remoteIm.qq.scope", { scene: t(`config.remoteIm.qq.${key}`), count });
}
async function saveQqScenes(keys: readonly QqScene[]) {
  if (qqBusy.value || saving.value || contactSaving.value) return false;
  qqError.value = "";
  contactSaving.value = true;
  try {
    const changed = keys.filter((key) => qqDirty.value.includes(key));
    if (changed.length && !(await persistQqScenes(changed))) {
      qqError.value = t("config.remoteIm.channelSaveFailed");
      return false;
    }
    if (changed.length) lastSavedChannelSnapshot.value = channelSnapshot.value;
    const entries = Object.entries(qqWorkspaces.value).filter(([, entry]) => keys.includes(entry.scene));
    for (const [contactId, entry] of entries) {
      const item = currentChannelContacts.value.find((row) => row.id === contactId && belongsToScene(row, selectedChannelId.value, entry.scene));
      if (!item) throw new Error(t("config.remoteIm.qq.missing"));
      const submitted = JSON.stringify(entry.draft);
      const shellWorkspaces = entry.draft.shellWorkspaces.map((ws) => ({ ...ws, builtIn: false }));
      await invokeTauri("remote_im_update_contact_workspace", { input: { contactId, shellWorkspaces } });
      item.shellWorkspaces = shellWorkspaces;
      const current = qqWorkspaces.value[contactId];
      if (JSON.stringify(entry.draft) !== submitted) continue;
      if (selectedContactId.value === contactId) contactDraftSnapshot.value = JSON.stringify(entry.draft);
      if (current === entry) delete qqWorkspaces.value[contactId];
    }
    props.setStatusAction(t("config.remoteIm.qq.saved"));
    return true;
  } catch (error) {
    qqError.value = qqContactSyncErrorText(error);
    return false;
  } finally {
    contactSaving.value = false;
  }
}
async function openQqConversation(item: RemoteImContact) {
  if (!belongsToScene(item, selectedChannelId.value, "guild")) return;
  qqError.value = "";
  try {
    const id = item.boundConversationId || (await fetchContactConversationModel(item.id)).conversationId;
    if (!id) throw new Error(t("config.remoteIm.qq.missing"));
    if (transport) return await transport.openConversation(id, item.id);
    await openTransportWindow("chat");
    await emitTransportEvent("notification.activateConversation", { kind: "remote_im_contact", conversationId: id, remoteContactId: item.id });
  } catch (err) {
    qqError.value = qqContactSyncErrorText(err);
  }
}
const contactLogDisplayItems = computed<ContactLogDisplayItem[]>(() =>
  contactLogs.value
    .map((log) => {
      const item = buildContactLogDisplayItem(log, t);
      if (!item) return null;
      // 角色（库房/前台/秘书/专家）替代通用类别显示，日志按业务分组才看得出来谁在说话。
      const role = String(log.role || "").trim();
      return role ? { ...item, kind: role } : item;
    })
    .filter((item): item is ContactLogDisplayItem => item !== null),
);
const contactLogDisplayLines = computed(() =>
  contactLogDisplayItems.value.map((item) => {
    const parts = [
      formatLogTime(item.timestamp),
      `[${item.kind}]`,
      item.title,
      item.summary,
      item.detail,
    ].filter((value) => String(value || "").trim().length > 0);
    return parts.join("  ");
  }),
);

const contactKeywordDrafts = ref<Record<string, string>>({});

function buildContactDraftFromContact(item: RemoteImContact): ContactEditDraft {
  return {
    boundAgentId: String(item.boundAgentId || "").trim() || "support",
    activationKeywordsText: item.activationKeywords.join(", "),
    // 列表接口已把绑定会话的 Conversation.shell_workspaces 回填到此字段；
    // Contact 旧字段只供数据迁移读取，业务侧不再使用。远程会话权限档只保留只读 / 完全。
    shellWorkspaces: (item.shellWorkspaces || [])
      .filter((ws) => ws.level !== "system")
      .map((ws) => ({
        id: ws.id || crypto.randomUUID(),
        name: ws.name || "",
        path: ws.path || "",
        level: ws.level || "secondary",
        access: normalizeRemoteWorkspaceAccess(String(ws.access || "")),
      })),
  };
}

function buildContactSettingsClipboard(
  item: RemoteImContact,
): Omit<ContactSettingsClipboard, "preferredApiConfigId"> {
  const isPrivate = isPrivateContact(item);
  return {
    boundAgentId: String(item.boundAgentId || "").trim() || "support",
    processingMode: normalizeProcessingMode(item.processingMode),
    activationMode: isPrivate ? "always" : normalizeActivationMode(item.activationMode || "never"),
    activationKeywordsText: isPrivate ? "" : (Array.isArray(item.activationKeywords) ? item.activationKeywords.join(", ") : ""),
    responseStrategy: isPrivate ? "always_reply" : normalizeResponseStrategy(item.responseStrategy),
    allowReceive: !!item.allowReceive,
    allowSend: !!item.allowSend,
    allowSendFiles: !!item.allowSendFiles,
  };
}

function syncSelectedContactDraft() {
  if (!selectedContact.value) {
    contactDraft.value = null;
    contactDraftSnapshot.value = "";
    return;
  }
  const draft = buildContactDraftFromContact(selectedContact.value);
  contactDraft.value = draft;
  contactDraftSnapshot.value = JSON.stringify(draft);
}

type ContactConversationModel = {
  conversationId: string;
  conversationExists: boolean;
  preferredApiConfigId: string;
};

/**
 * 解析有效文本模型：有效值直接用；为空或丢失时退到最近一次亲手选择的模型（expertApiConfigId），最后才退第一个可用的聊天文本模型。
 * 与后端 resolve_new_remote_im_contact_model 同口径：继承 → 专家（最后选择） → 第一个可用。
 */
function resolveAvailableModelId(modelId?: string | null): string {
  const raw = String(modelId || "").trim();
  const textConfigs = (props.config.apiConfigs || []).filter((item) => !!item.enableText);
  if (raw && textConfigs.some((item) => item.id === raw)) {
    return raw;
  }
  const expert = String((props.config as { expertApiConfigId?: string }).expertApiConfigId || "").trim();
  if (expert && textConfigs.some((item) => item.id === expert)) {
    return expert;
  }
  return textConfigs[0]?.id || "";
}

/** 只读解析联系人的会话模型；会话不存在时返回 conversationExists=false。模型为空或丢失时退到第一个可用聊天文本模型。 */
async function fetchContactConversationModel(contactId: string): Promise<ContactConversationModel> {
  try {
    const result = await invokeTauri<{
      conversationId?: string | null;
      conversationExists?: boolean;
      preferredApiConfigId?: string | null;
    }>("remoteIm.contact.conversationModel", { input: { contactId } });
    const rawModel = String(result.preferredApiConfigId || "").trim();
    const resolvedModel = resolveAvailableModelId(rawModel);
    return {
      conversationId: String(result.conversationId || "").trim(),
      conversationExists: !!result.conversationExists,
      preferredApiConfigId: resolvedModel,
    };
  } catch (error) {
    props.setStatusAction(t("status.saveConfigFailed", { err: String(error) }));
    return { conversationId: "", conversationExists: false, preferredApiConfigId: "" };
  }
}

async function refreshContactConversationModel(contactId: string) {
  const model = await fetchContactConversationModel(contactId);
  if (selectedContactId.value === contactId) contactConversationModel.value = model;
}

async function onContactConversationModelChange(apiConfigIdRaw: string) {
  let target = contactConversationModel.value;
  if (!target.conversationId && selectedContact.value) {
    target = await fetchContactConversationModel(selectedContact.value.id);
    contactConversationModel.value = target;
  }
  if (!target.conversationId) return;
  const nextApiConfigId = String(apiConfigIdRaw || "").trim();
  const previous = target.preferredApiConfigId;
  contactConversationModel.value = { ...target, preferredApiConfigId: nextApiConfigId };
  try {
    await invokeTauri("conversation.preferredModel.set", {
      input: {
        conversationId: target.conversationId,
        preferredApiConfigId: nextApiConfigId || null,
      },
    });
    props.setStatusAction(t("config.remoteIm.contactContinueSession"));
  } catch (error) {
    contactConversationModel.value = { ...target, preferredApiConfigId: previous };
    props.setStatusAction(t("status.saveConfigFailed", { err: String(error) }));
  }
}

function asNonEmptyString(value: unknown): string {
  return String(value || "").trim();
}

function validateChannelBeforeEnable(channel: RemoteImChannelConfig): string {
  const creds = channel.credentials || {};
  if (channel.platform === "dingtalk") {
    const clientId = asNonEmptyString(creds.clientId);
    const clientSecret = asNonEmptyString(creds.clientSecret);
    if (!clientId || !clientSecret) {
      return t("config.remoteIm.enableNeedDingtalkCredentials");
    }
  }
  if (channel.platform === "feishu") {
    const appId = asNonEmptyString(creds.appId);
    const appSecret = asNonEmptyString(creds.appSecret);
    if (!appId || !appSecret) {
      return t("config.remoteIm.enableNeedFeishuCredentials");
    }
  }
  if (channel.platform === "qq_official") {
    const appId = asNonEmptyString(creds.appId);
    const appSecret = asNonEmptyString(creds.appSecret);
    if (!appId || !appSecret) {
      return t("config.remoteIm.enableNeedQqOfficialCredentials");
    }
  }
  if (channel.platform === "weixin_oc") {
    const baseUrl = asNonEmptyString(creds.baseUrl) || "https://ilinkai.weixin.qq.com";
    channel.credentials = {
      ...creds,
      baseUrl,
      botType: WEIXIN_OC_BOT_TYPE,
      qrPollInterval: WEIXIN_OC_QR_POLL_INTERVAL,
      longPollTimeoutMs: WEIXIN_OC_LONG_POLL_TIMEOUT_MS,
      apiTimeoutMs: WEIXIN_OC_API_TIMEOUT_MS,
    };
  }
  return "";
}

function defaultChannelName(platform: RemoteImPlatform): string {
  if (platform === "feishu") return "Feishu";
  if (platform === "dingtalk") return "DingTalk";
  if (platform === "weixin_oc") return t('config.remoteIm.weixinPlatform');
  if (platform === "qq_official") return t('config.remoteIm.platformOptions.qqOfficial');
  return "OneBot v11";
}

function newChannel(platform: RemoteImPlatform = "onebot_v11"): RemoteImChannelConfig {
  return {
    id: `remote-im-${Date.now()}`,
    name: defaultChannelName(platform),
    platform,
    enabled: false,
    credentials: {},
    receiveFiles: true,
    streamingSend: false,
    showToolCalls: false,
    filterMarkdown: false,
    allowSendFiles: false,
    behaviorSettings: cloneChannelBehaviorSettings(),
    ...(platform === "qq_official" ? { qqScenes: createQqSceneSettings() } : {}),
  };
}

function openAddChannelModal() {
  addChannelModalOpen.value = true;
}

function closeAddChannelModal() {
  addChannelModalOpen.value = false;
}

function addChannel(platform: RemoteImPlatform) {
  const ch = newChannel(platform);
  props.config.remoteImChannels.push(ch);
  selectedChannelId.value = ch.id;
  channelConfigModalOpen.value = true;
  addChannelModalOpen.value = false;
}

function removeChannelById(channelId: string) {
  const idx = channels.value.findIndex((ch) => ch.id === channelId);
  if (idx >= 0) {
    props.config.remoteImChannels.splice(idx, 1);
    if (selectedChannelId.value === channelId) {
      const nextIdx = Math.min(idx, channels.value.length - 1);
      selectedChannelId.value = nextIdx >= 0 ? channels.value[nextIdx].id : "";
    }
  }
}

function cloneRemoteImChannel(channel: RemoteImChannelConfig): RemoteImChannelConfig {
  return {
    ...channel,
    credentials: channel.credentials && typeof channel.credentials === "object"
      ? { ...channel.credentials }
      : {},
    behaviorSettings: cloneChannelBehaviorSettings(channel.behaviorSettings),
  };
}

function restoreRemovedChannel(index: number, channel: RemoteImChannelConfig) {
  if (props.config.remoteImChannels.some((item) => item.id === channel.id)) return;
  const insertIndex = Math.max(0, Math.min(index, props.config.remoteImChannels.length));
  props.config.remoteImChannels.splice(insertIndex, 0, cloneRemoteImChannel(channel));
  selectedChannelId.value = channel.id;
  channelConfigModalOpen.value = true;
  lastSavedChannelSnapshot.value = channelSnapshot.value;
}

async function deleteSelectedChannel() {
  const channel = selectedChannel.value;
  if (!channel || saving.value || isChannelOperationBusy(channel.id)) return;
  const channelName = String(channel.name || channel.id).trim() || channel.id;
  const confirmed = await askConfirm({
    title: t("config.remoteIm.deleteChannel") || t("common.delete"),
    message: t("config.remoteIm.deleteChannelConfirm", { name: channelName }),
    confirmText: t("common.delete"),
  });
  if (!confirmed) return;

  const removedIndex = props.config.remoteImChannels.findIndex((item) => item.id === channel.id);
  if (removedIndex < 0) return;
  const removedChannel = cloneRemoteImChannel(channel);
  const removedChannelId = removedChannel.id;

  saving.value = true;
  setChannelOperationBusy(removedChannelId, true);
  removeChannelById(removedChannelId);
  closeChannelConfigModal();
  try {
    const saved = await Promise.resolve(props.saveConfigAction());
    if (!saved) {
      restoreRemovedChannel(removedIndex, removedChannel);
      props.setStatusAction(t("config.remoteIm.deleteChannelFailed", { error: t("config.remoteIm.channelSaveFailed") }));
      return;
    }
    const nextDrafts = { ...credentialDrafts.value };
    delete nextDrafts[removedChannelId];
    credentialDrafts.value = nextDrafts;
    const nextRuntimeStates = { ...channelRuntimeStates.value };
    delete nextRuntimeStates[removedChannelId];
    channelRuntimeStates.value = nextRuntimeStates;
    if (channelLogsModalOpen.value) {
      channelLogs.value = [];
      closeChannelLogsModal();
    }
    await nextTick();
    lastSavedChannelSnapshot.value = channelSnapshot.value;
    // 删掉最后一个渠道后详情态没有可展示对象了：直接回列表，别让页头挂着两个没反应的 tab
    if (channels.value.length === 0) backToChannels();
    props.setStatusAction(t("config.remoteIm.deleteChannelSuccess", { name: channelName }));
  } catch (error) {
    restoreRemovedChannel(removedIndex, removedChannel);
    props.setStatusAction(t("config.remoteIm.deleteChannelFailed", { error: String(error) }));
  } finally {
    setChannelOperationBusy(removedChannelId, false);
    saving.value = false;
  }
}

function syncCredentialJson(channel: RemoteImChannelConfig) {
  const raw = String(credentialDrafts.value[channel.id] || "").trim();
  if (!raw) {
    channel.credentials = {};
    return;
  }
  try {
    const parsed = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
      throw new Error("credentials json must be object");
    }
    channel.credentials = parsed as Record<string, unknown>;
  } catch (error) {
    props.setStatusAction(t("status.saveConfigFailed", { err: String(error) }));
  }
}

function loadNapcatCredentials(channel: RemoteImChannelConfig) {
  suppressCredentialSync.value = true;
  const creds = channel.credentials || {};
  napcatCredentials.value = {
    wsHost: String(creds.wsHost || "0.0.0.0"),
    wsPort: Number(creds.wsPort) || 6199,
    wsToken: String(creds.wsToken || ""),
  };
  nextTick(() => {
    suppressCredentialSync.value = false;
  });
}

function loadDingtalkCredentials(channel: RemoteImChannelConfig) {
  suppressCredentialSync.value = true;
  const creds = channel.credentials || {};
  dingtalkCredentials.value = {
    clientId: String(creds.clientId || creds.clientID || ""),
    clientSecret: String(creds.clientSecret || creds.appSecret || ""),
  };
  nextTick(() => {
    suppressCredentialSync.value = false;
  });
}

function loadQqOfficialCredentials(channel: RemoteImChannelConfig) {
  suppressCredentialSync.value = true;
  const creds = channel.credentials || {};
  qqOfficialCredentials.value = {
    appId: String(creds.appId || creds.appID || ""),
    appSecret: String(creds.appSecret || ""),
    sandbox: Boolean(creds.sandbox),
  };
  nextTick(() => {
    suppressCredentialSync.value = false;
  });
}

// ==================== QQ 官方机器人扫码绑定 ====================
// 与微信扫码登录同一套写法：一次 start 拿二维码 → 定时轮询 → confirmed 后回填表单。
// 绑定任务与渠道无关（新建未保存的渠道也能扫），所以命令入参里没有 channelId。

type QqBindPhase = "idle" | "starting" | "waiting" | "confirmed" | "expired" | "error";

const qqBindState = ref<{ phase: QqBindPhase; taskId: string; qrImage: string; lastError: string }>({
  phase: "idle",
  taskId: "",
  qrImage: "",
  lastError: "",
});
let qqBindPollTimer: ReturnType<typeof setInterval> | null = null;

/** 后端给的是 data URL；沿用微信那套三路兜底（data URL / http / 裸 base64） */
const qqBindQrImageSrc = computed(() => {
  const raw = String(qqBindState.value.qrImage || "").trim();
  if (!raw) return "";
  if (raw.startsWith("data:image/")) return raw;
  if (/^https?:\/\//i.test(raw)) return raw;
  if (looksLikeBase64(raw)) return `data:image/png;base64,${raw}`;
  return raw;
});

const qqBindBusy = computed(() => qqBindState.value.phase === "starting");

const qqBindStatusText = computed(() => {
  switch (qqBindState.value.phase) {
    case "starting":
      return t('config.remoteIm.qqOfficialScanStarting');
    case "waiting":
      return t('config.remoteIm.qqOfficialScanWaiting');
    case "expired":
      return t('config.remoteIm.qqOfficialScanExpired');
    case "confirmed":
      return t('config.remoteIm.qqOfficialScanFilled');
    case "error":
      return qqBindState.value.lastError || t('config.remoteIm.qqOfficialScanExpired');
    default:
      return "";
  }
});

/** 失败原因只在出错时作为第二行显示，其余状态没有说明文字 */
const qqBindStatusMessage = computed(() =>
  qqBindState.value.phase === "error" ? qqBindState.value.lastError : "",
);

function clearQqBindPoll() {
  if (qqBindPollTimer) {
    clearInterval(qqBindPollTimer);
    qqBindPollTimer = null;
  }
}

async function cancelQqBind() {
  clearQqBindPoll();
  const taskId = qqBindState.value.taskId;
  qqBindState.value = { phase: "idle", taskId: "", qrImage: "", lastError: "" };
  if (!taskId) return;
  try {
    await invokeTauri<void>("qq_official_bind_cancel", { input: { taskId } });
  } catch (error) {
    console.warn("[QQ 官方扫码绑定] 取消任务失败", error);
  }
}

async function startQqBind() {
  await cancelQqBind();
  qqBindState.value = { phase: "starting", taskId: "", qrImage: "", lastError: "" };
  try {
    const result = await invokeTauri<QqOfficialBindStartResult>("qq_official_bind_start", { input: {} });
    qqBindState.value = {
      phase: "waiting",
      taskId: String(result.taskId || ""),
      qrImage: String(result.qrImage || ""),
      lastError: "",
    };
    if (!qqBindState.value.taskId) {
      qqBindState.value = {
        phase: "error",
        taskId: "",
        qrImage: "",
        lastError: t('config.remoteIm.qqOfficialScanFail', { error: "empty taskId" }),
      };
      return;
    }
    clearQqBindPoll();
    qqBindPollTimer = setInterval(() => {
      void pollQqBindStatus();
    }, 2000);
  } catch (error) {
    qqBindState.value = {
      phase: "error",
      taskId: "",
      qrImage: "",
      lastError: t('config.remoteIm.qqOfficialScanFail', { error: String(error) }),
    };
  }
}

async function pollQqBindStatus() {
  const taskId = qqBindState.value.taskId;
  if (!taskId) return;
  try {
    const result = await invokeTauri<QqOfficialBindPollResult>("qq_official_bind_poll", {
      input: { taskId },
    });
    if (qqBindState.value.taskId !== taskId) return;
    const status = String(result?.status || "").trim().toLowerCase();
    if (status === "confirmed") {
      clearQqBindPoll();
      qqBindState.value = { phase: "confirmed", taskId: "", qrImage: "", lastError: "" };
      onQqOfficialBound({
        appId: String(result?.appId || "").trim(),
        appSecret: typeof result?.appSecret === "string" ? result.appSecret : undefined,
      });
      return;
    }
    if (status === "expired") {
      clearQqBindPoll();
      qqBindState.value = { phase: "expired", taskId: "", qrImage: "", lastError: "" };
      return;
    }
    qqBindState.value = { ...qqBindState.value, phase: "waiting" };
  } catch (error) {
    clearQqBindPoll();
    qqBindState.value = {
      phase: "error",
      taskId: "",
      qrImage: "",
      lastError: t('config.remoteIm.qqOfficialScanFail', { error: String(error) }),
    };
  }
}

async function onQqBindButtonClick() {
  if (qqBindBusy.value) return;
  await startQqBind();
}

/**
 * 扫码取到凭据后只回填表单：不保存、不触发连接，回填本身就是一次待保存改动，
 * 用户点「保存」时按现有流程落盘。
 */
function onQqOfficialBound(payload: { appId: string; appSecret?: string }) {
  const channel = selectedChannel.value;
  if (!channel || channel.platform !== "qq_official") return;
  qqOfficialCredentials.value = {
    ...qqOfficialCredentials.value,
    appId: payload.appId || qqOfficialCredentials.value.appId,
    // 没拿到 appSecret 时保留原值，不写空覆盖已有凭据
    appSecret: payload.appSecret ?? qqOfficialCredentials.value.appSecret,
  };
  props.setStatusAction(t("config.remoteIm.qqOfficialScanFilled"));
}

function loadWeixinCredentials(channel: RemoteImChannelConfig) {
  suppressCredentialSync.value = true;
  const creds = channel.credentials || {};
  weixinCredentials.value = {
    baseUrl: String(creds.baseUrl || "https://ilinkai.weixin.qq.com"),
    botType: WEIXIN_OC_BOT_TYPE,
    qrPollInterval: WEIXIN_OC_QR_POLL_INTERVAL,
    longPollTimeoutMs: WEIXIN_OC_LONG_POLL_TIMEOUT_MS,
    apiTimeoutMs: WEIXIN_OC_API_TIMEOUT_MS,
  };
  nextTick(() => {
    suppressCredentialSync.value = false;
  });
}

function resetNapcatCredentials() {
  if (!selectedChannel.value) return;
  loadNapcatCredentials(selectedChannel.value);
  // 同时更新 channelSnapshot 以清除 dirty 状态
  lastSavedChannelSnapshot.value = channelSnapshot.value;
}

async function saveChannels() {
  if (saving.value || !selectedChannel.value) return false;
  const savedId = selectedChannelId.value;
  if (isChannelOperationBusy(savedId)) return false;
  if (selectedChannel.value.platform === "feishu") {
    syncCredentialJson(selectedChannel.value);
  }
  saving.value = true;
  setChannelOperationBusy(savedId, true);
  try {
    const result = await Promise.resolve(props.saveConfigAction());
    if (result) {
      if (channels.value.some((ch) => ch.id === savedId)) {
        selectedChannelId.value = savedId;
      }
      if (selectedChannel.value) {
        if (selectedChannel.value.platform === "onebot_v11") {
          loadNapcatCredentials(selectedChannel.value);
        } else if (selectedChannel.value.platform === "dingtalk") {
          loadDingtalkCredentials(selectedChannel.value);
        } else if (selectedChannel.value.platform === "weixin_oc") {
          loadWeixinCredentials(selectedChannel.value);
        } else if (selectedChannel.value.platform === "qq_official") {
          loadQqOfficialCredentials(selectedChannel.value);
        }
        if (selectedChannel.value.platform === "onebot_v11" || selectedChannel.value.platform === "dingtalk" || selectedChannel.value.platform === "weixin_oc" || selectedChannel.value.platform === "qq_official") {
          try {
            const status = await invokeTauri<ChannelConnectionStatus>(
              "remote_im_restart_channel",
              { channelId: selectedChannel.value.id },
            );
            channelStatus.value = status;
            channelRuntimeStates.value = {
              ...channelRuntimeStates.value,
              [selectedChannel.value.id]: status,
            };
          } catch (err) {
            console.warn("[远程IM] restart channel failed:", err);
            void refreshChannelStatus();
          }
        }
      }
      await nextTick();
      lastSavedChannelSnapshot.value = channelSnapshot.value;
      if (isQq.value) void refreshQqCapabilities();
      return true;
    }
    return false;
  } finally {
    setChannelOperationBusy(savedId, false);
    saving.value = false;
  }
}

async function toggleChannelEnabled(channel: RemoteImChannelConfig, enabled: boolean) {
  if (saving.value || isChannelOperationBusy(channel.id)) return;
  const previousEnabled = channel.enabled;
  props.setStatusAction(t('config.remoteIm.togglingChannel', { action: enabled ? t('config.remoteIm.show') : t('config.remoteIm.hide'), name: channel.name || channel.id }));
  if (enabled) {
    const validationError = validateChannelBeforeEnable(channel);
    if (validationError) {
      props.setStatusAction(validationError);
      return;
    }
  }
  channel.enabled = enabled;
  saving.value = true;
  setChannelOperationBusy(channel.id, true);
  try {
    const result = await Promise.resolve(props.saveConfigAction());
    if (result) {
      props.setStatusAction(enabled ? t('config.remoteIm.channelEnabled') : t('config.remoteIm.channelToggled'));
      if (channel.platform === "onebot_v11" || channel.platform === "dingtalk" || channel.platform === "weixin_oc" || channel.platform === "qq_official") {
        try {
          const status = await invokeTauri<ChannelConnectionStatus>(
            "remote_im_restart_channel",
            { channelId: channel.id },
          );
          channelStatus.value = status;
          channelRuntimeStates.value = {
            ...channelRuntimeStates.value,
            [channel.id]: status,
          };
        } catch (err) {
          console.warn("[远程IM] restart channel failed:", err);
          props.setStatusAction(t('config.remoteIm.channelToggleFailed', { error: String(err) }));
          void refreshChannelStatus();
        }
      }
      await nextTick();
      lastSavedChannelSnapshot.value = channelSnapshot.value;
    } else {
      channel.enabled = previousEnabled;
      props.setStatusAction(t('config.remoteIm.channelSaveFailed'));
    }
  } catch (error) {
    channel.enabled = previousEnabled;
    props.setStatusAction(t("status.saveConfigFailed", { err: String(error) }));
  } finally {
    setChannelOperationBusy(channel.id, false);
    saving.value = false;
  }
}

async function toggleSelectedChannelEnabled(enabled: boolean) {
  if (!selectedChannel.value) return;
  await toggleChannelEnabled(selectedChannel.value, enabled);
}

async function toggleContactCommunication(item: RemoteImContact, enabled: boolean) {
  const oldSend = item.allowSend;
  const oldReceive = item.allowReceive;
  item.allowSend = enabled;
  item.allowReceive = enabled;
  try {
    await invokeTauri<RemoteImContact>("remote_im_update_contact_allow_send", {
      input: { contactId: item.id, allowSend: enabled },
    });
    await refreshContacts();
  } catch (error) {
    item.allowSend = oldSend;
    item.allowReceive = oldReceive;
    props.setStatusAction(t("status.saveConfigFailed", { err: String(error) }));
    await refreshContacts();
  }
}

async function toggleContactAllowSendFiles(item: RemoteImContact, enabled: boolean) {
  const oldValue = item.allowSendFiles;
  item.allowSendFiles = enabled;
  try {
    await invokeTauri<RemoteImContact>("remote_im_update_contact_allow_send_files", {
      input: { contactId: item.id, allowSendFiles: enabled },
    });
    await refreshContacts();
  } catch (error) {
    item.allowSendFiles = oldValue;
    props.setStatusAction(t("status.saveConfigFailed", { err: String(error) }));
  }
}

async function saveContactActivation(
  item: RemoteImContact,
  patch?: Partial<
    Pick<
      RemoteImContact,
      | "activationMode"
      | "activationKeywords"
      | "responseStrategy"
    >
  >,
): Promise<boolean> {
  const oldMode = item.activationMode;
  const oldKeywords = [...item.activationKeywords];
  const oldResponseStrategy = normalizeResponseStrategy(item.responseStrategy);
  if (patch?.activationMode) item.activationMode = patch.activationMode;
  if (patch?.activationKeywords) item.activationKeywords = [...patch.activationKeywords];
  if (patch?.responseStrategy) item.responseStrategy = normalizeResponseStrategy(patch.responseStrategy);
  try {
    await invokeTauri<RemoteImContact>("remote_im_update_contact_activation", {
      input: {
        contactId: item.id,
        activationMode: item.activationMode,
        activationKeywords: item.activationKeywords,
        responseStrategy: normalizeResponseStrategy(item.responseStrategy),
      },
    });
    await refreshContacts();
    return true;
  } catch (error) {
    item.activationMode = oldMode;
    item.activationKeywords = oldKeywords;
    item.responseStrategy = oldResponseStrategy;
    props.setStatusAction(t("status.saveConfigFailed", { err: String(error) }));
    return false;
  }
}

async function copyContactSettings(item: RemoteImContact) {
  // 模型挂在联系人的会话上，复制设置时一并带上，粘贴时写回目标联系人会话。
  const model = await fetchContactConversationModel(item.id);
  contactSettingsClipboard.value = {
    ...buildContactSettingsClipboard(item),
    preferredApiConfigId: model.preferredApiConfigId,
  };
  props.setStatusAction(t("config.remoteIm.contactSettingsCopied"));
}

function buildContactClipboardPatch(
  clipboard: ContactSettingsClipboard,
  target: RemoteImContact,
) {
  const isPrivate = isPrivateContact(target);
  return {
    boundAgentId: clipboard.boundAgentId,
    processingMode: clipboard.processingMode,
    activationMode: isPrivate ? "always" : clipboard.activationMode,
    activationKeywords: isPrivate ? [] : parseActivationKeywords(clipboard.activationKeywordsText),
    responseStrategy: isPrivate ? "always_reply" : clipboard.responseStrategy,
    allowReceive: clipboard.allowReceive,
    allowSend: clipboard.allowSend,
    allowSendFiles: clipboard.allowSendFiles,
  } as const;
}

async function pasteContactSettings(item: RemoteImContact) {
  const clipboard = contactSettingsClipboard.value;
  if (!clipboard) return;
  if (isContactOperationBusy(item.id)) return;
  const patch = buildContactClipboardPatch(clipboard, item);
  await withContactOperation(item.id, async () => {
    try {
      const updated = await invokeTauri<RemoteImContact>("remote_im_patch_contact_settings", {
        input: {
          contactId: item.id,
          agentId: patch.boundAgentId || null,
          processingMode: patch.processingMode,
          activationMode: patch.activationMode,
          activationKeywords: patch.activationKeywords,
          responseStrategy: patch.responseStrategy,
          allowReceive: patch.allowReceive,
          allowSend: patch.allowSend,
          allowSendFiles: patch.allowSendFiles,
        },
      });
      // 会话不存在（被删/归档）时不写模型，避免顺手重建会话。
      const targetModel = await fetchContactConversationModel(item.id);
      if (targetModel.conversationExists && targetModel.conversationId) {
        await invokeTauri("conversation.preferredModel.set", {
          input: {
            conversationId: targetModel.conversationId,
            preferredApiConfigId: clipboard.preferredApiConfigId || null,
          },
        });
      }
      contacts.value = contacts.value.map((contact) => (
        contact.id === updated.id ? updated : contact
      ));
      props.setStatusAction(t("config.remoteIm.contactSettingsPasted"));
    } catch (error) {
      props.setStatusAction(t("status.saveConfigFailed", { err: String(error) }));
    }
  });
}

function onContactActivationModeChange(item: RemoteImContact, modeRaw: string) {
  const mode = normalizeActivationMode(modeRaw);
  void saveContactActivation(item, { activationMode: mode });
}

function contactActivationModeOptions(
  item: Pick<RemoteImContact, "remoteContactType">,
): Array<{ value: RemoteImContact["activationMode"]; label: string }> {
  if (isPrivateContact(item)) {
    return [{ value: "always", label: t("config.remoteIm.activateModeAlways") }];
  }
  return [
    { value: "always", label: t("config.remoteIm.activateModeAlways") },
    { value: "keyword", label: t("config.remoteIm.activateModeKeyword") },
    { value: "never", label: t("config.remoteIm.activateModeNever") },
  ];
}

async function selectContactActivationMode(
  item: RemoteImContact,
  mode: RemoteImContact["activationMode"],
) {
  const nextMode = normalizeActivationMode(mode);
  if (normalizeActivationMode(item.activationMode || "never") === nextMode) return;
  await withContactOperation(item.id, () => saveContactActivation(item, { activationMode: nextMode }));
}

function closeContactPillMenu() {
  contactPillMenu.value = null;
}

type ContactGroupMenuState = { left: number; top: number; groupId: string };
const contactGroupMenu = ref<ContactGroupMenuState | null>(null);

/** 分组头右键：事件来自组件透传，靠 data 键找回是哪个分组（避免在模板里内联箭头函数） */
function handleContactGroupHeaderContextmenu(event: MouseEvent) {
  const key = contactGroupKeyFromEvent(event);
  if (!key && import.meta.env.DEV) {
    console.warn(
      `[remote-im] 分组头右键没有取到 ${CONTACT_GROUP_KEY_ATTR}：` +
        "分组头的 data 键没挂上（或分组卡换了实现），分组右键菜单会整体失效。",
    );
  }
  const section = contactListSections.value.find((item) => item.key === key) ?? null;
  openContactGroupMenu(event, section?.group ?? null);
}

/** 分组头右键菜单：只对真实分组生效，未分组段没有菜单。 */
function openContactGroupMenu(event: MouseEvent, group: RemoteImContactGroup | null) {
  if (!shouldOpenContactGroupMenu(group)) return;
  // 只有真要弹自己的菜单时才吃掉浏览器默认菜单；没挂监听的消费方保留原生右键
  event.preventDefault();
  // 用鼠标坐标而不是 currentTarget 的矩形：事件从分组头冒上来时 currentTarget 可能是整组，
  // 菜单会跑到组底部。
  const menuWidth = 144;
  const left = Math.max(8, Math.min(window.innerWidth - menuWidth - 8, event.clientX));
  const top = Math.min(window.innerHeight - 8, event.clientY + 4);
  contactGroupMenu.value = { left, top, groupId: String(group?.id ?? "") };
}

function closeContactGroupMenu() {
  contactGroupMenu.value = null;
}

function contactGroupMenuTarget(): RemoteImContactGroup | null {
  const groupId = contactGroupMenu.value?.groupId;
  if (!groupId) return null;
  return currentChannelGroups.value.find((group) => group.id === groupId) ?? null;
}

function renameContactGroupFromMenu() {
  const group = contactGroupMenuTarget();
  closeContactGroupMenu();
  if (group) startContactGroupRename(group);
}

function deleteContactGroupFromMenu() {
  const group = contactGroupMenuTarget();
  closeContactGroupMenu();
  if (group) void deleteContactGroup(group);
}

function contactPillMenuWidthClass(kind: ContactPillMenuKind): string {
  if (kind === "processing") return "w-40";
  if (kind === "files") return "w-32";
  if (kind === "group") return "w-40";
  return "w-36";
}

function contactPillMenuOptions(
  item: RemoteImContact,
  kind: ContactPillMenuKind,
): ContactPillMenuOption[] {
  if (kind === "activation") {
    const current = isPrivateContact(item) ? "always" : normalizeActivationMode(item.activationMode || "never");
    return contactActivationModeOptions(item).map((option) => ({
      key: option.value,
      label: option.label,
      active: current === option.value,
      value: option.value,
    }));
  }
  if (kind === "processing") {
    const current = normalizeProcessingMode(item.processingMode);
    return contactProcessingModeOptions().map((option) => ({
      key: option.value,
      label: option.label,
      active: current === option.value,
      value: option.value,
    }));
  }
  if (kind === "response") {
    const current = normalizeResponseStrategy(item.responseStrategy);
    return contactResponseStrategyOptions().map((option) => ({
      key: option.value,
      label: option.label,
      active: current === option.value,
      value: option.value,
    }));
  }
  if (kind === "group") {
    return contactGroupOptionsForMove(item);
  }
  return contactSendFilesOptions().map((option) => ({
    key: String(option.value),
    label: option.label,
    active: !!item.allowSendFiles === option.value,
    value: option.value,
  }));
}

function openContactPillMenu(
  event: MouseEvent,
  item: RemoteImContact,
  kind: ContactPillMenuKind,
) {
  if (isContactOperationBusy(item.id)) return;
  const target = event.currentTarget as HTMLElement | null;
  const rect = target?.getBoundingClientRect();
  if (!rect) return;
  const options = contactPillMenuOptions(item, kind);
  const menuHeight = options.length * 32 + 10;
  const menuWidth = kind === "processing" || kind === "group" ? 160 : kind === "files" ? 128 : 144;
  const left = Math.max(8, Math.min(window.innerWidth - menuWidth - 8, rect.left));
  const top = Math.max(8, rect.top - menuHeight - 4);
  contactPillMenu.value = {
    contactId: item.id,
    kind,
    left,
    top,
    widthClass: contactPillMenuWidthClass(kind),
    options,
  };
}

async function selectContactPillMenuOption(option: ContactPillMenuOption) {
  const menu = contactPillMenu.value;
  if (!menu) return;
  const item = contacts.value.find((contact) => contact.id === menu.contactId);
  closeContactPillMenu();
  if (!item) return;
  if (menu.kind === "activation") {
    await selectContactActivationMode(item, option.value as RemoteImContact["activationMode"]);
  } else if (menu.kind === "processing") {
    await selectContactProcessingMode(item, option.value as "continuous" | "qa");
  } else if (menu.kind === "response") {
    await selectContactResponseStrategy(item, option.value as NonNullable<RemoteImContact["responseStrategy"]>);
  } else if (menu.kind === "group") {
    await moveContactsToGroup([item.id], String(option.value || ""));
  } else {
    await selectContactAllowSendFiles(item, option.value === true);
  }
}

function contactActivationModeIndex(item: RemoteImContact): number {
  const mode = normalizeActivationMode(item.activationMode || "never");
  const index = contactActivationModeOrder.indexOf(mode);
  return index >= 0 ? index : contactActivationModeOrder.length - 1;
}

function reorderContactAfterActivationMove(
  contactId: string,
  targetMode: RemoteImContact["activationMode"],
  direction: -1 | 1,
) {
  const moved = contacts.value.find((contact) => contact.id === contactId);
  if (!moved) return;
  const channelId = moved.channelId;
  const channelItems = contacts.value.filter((contact) => contact.channelId === channelId && contact.id !== contactId);
  const targetGroup = channelItems.filter(
    (contact) => normalizeActivationMode(contact.activationMode || "never") === targetMode,
  );
  const rebuiltChannelItems: RemoteImContact[] = [];
  for (const mode of contactActivationModeOrder) {
    const items = channelItems.filter((contact) => normalizeActivationMode(contact.activationMode || "never") === mode);
    if (mode === targetMode && direction === 1) {
      rebuiltChannelItems.push(moved);
    }
    rebuiltChannelItems.push(...items);
    if (mode === targetMode && direction === -1) {
      rebuiltChannelItems.push(moved);
    }
  }
  if (targetGroup.length === 0 && !rebuiltChannelItems.some((contact) => contact.id === contactId)) {
    rebuiltChannelItems.push(moved);
  }
  const next = [...contacts.value];
  let cursor = 0;
  for (let index = 0; index < next.length; index += 1) {
    if (next[index].channelId !== channelId) continue;
    const replacement = rebuiltChannelItems[cursor];
    if (replacement) {
      next[index] = replacement;
      cursor += 1;
    }
  }
  contacts.value = next;
}

async function moveContactActivationMode(item: RemoteImContact, direction: -1 | 1) {
  const currentIndex = contactActivationModeIndex(item);
  const nextIndex = (currentIndex + direction + contactActivationModeOrder.length) % contactActivationModeOrder.length;
  const nextMode = contactActivationModeOrder[nextIndex];
  if (!nextMode) return;
  await withContactOperation(item.id, async () => {
    await saveContactActivation(item, { activationMode: nextMode });
    reorderContactAfterActivationMove(item.id, nextMode, direction);
  });
}

async function onContactAgentChange(
  item: RemoteImContact,
  agentIdRaw: string,
): Promise<boolean> {
  const oldAgentId = item.boundAgentId;
  const nextAgentId = String(agentIdRaw || "").trim() || "";
  item.boundAgentId = nextAgentId || undefined;
  try {
    await invokeTauri<RemoteImContact>("remote_im_update_contact_agent_binding", {
      input: {
        contactId: item.id,
        agentId: nextAgentId || null,
      },
    });
    props.setStatusAction(t('config.remoteIm.contactContinueSession'));
    await refreshContacts();
    return true;
  } catch (error) {
    item.boundAgentId = oldAgentId;
    props.setStatusAction(t("status.saveConfigFailed", { err: String(error) }));
    return false;
  }
}

async function onContactProcessingModeChange(
  item: RemoteImContact,
  processingModeRaw: string,
) {
  const oldValue = normalizeProcessingMode(item.processingMode);
  item.processingMode = normalizeProcessingMode(processingModeRaw);
  try {
    await invokeTauri<RemoteImContact>("remote_im_update_contact_processing_mode", {
      input: {
        contactId: item.id,
        processingMode: item.processingMode,
      },
    });
    await refreshContacts();
  } catch (error) {
    item.processingMode = oldValue;
    props.setStatusAction(t("status.saveConfigFailed", { err: String(error) }));
  }
}

function contactProcessingModeOptions(): Array<{ value: "continuous" | "qa"; label: string }> {
  return [
    { value: "continuous", label: t("config.remoteIm.processingModeContinuous") },
    { value: "qa", label: t("config.remoteIm.processingModeQa") },
  ];
}

async function selectContactProcessingMode(
  item: RemoteImContact,
  mode: "continuous" | "qa",
) {
  const nextMode = normalizeProcessingMode(mode);
  if (normalizeProcessingMode(item.processingMode) === nextMode) return;
  await withContactOperation(item.id, () => onContactProcessingModeChange(item, nextMode));
}

async function cycleContactProcessingMode(item: RemoteImContact) {
  const current = normalizeProcessingMode(item.processingMode);
  const next = current === "qa" ? "continuous" : "qa";
  await withContactOperation(item.id, () => onContactProcessingModeChange(item, next));
}

function contactResponseStrategyOptions(): Array<{
  value: NonNullable<RemoteImContact["responseStrategy"]>;
  label: string;
}> {
  return [
    { value: "always_reply", label: t("config.remoteIm.responseStrategyAlways") },
    { value: "smart_judge", label: t("config.remoteIm.responseStrategySmart") },
  ];
}

const batchProcessingModeSelectOptions = computed<PaiSelectOption[]>(() => contactProcessingModeOptions());
const batchActivationModeSelectOptions = computed<PaiSelectOption[]>(() => [
  { value: "always", label: t("config.remoteIm.activateModeAlways") },
  { value: "keyword", label: t("config.remoteIm.activateModeKeyword") },
  { value: "never", label: t("config.remoteIm.activateModeNever") },
]);
const batchResponseStrategySelectOptions = computed<PaiSelectOption[]>(() => contactResponseStrategyOptions());
const batchWorkspaceAccessSelectOptions = computed<PaiSelectOption[]>(() => [
  { value: "read_only", label: t("config.tools.workspaceAccessReadOnly") },
  { value: "full_access", label: t("config.tools.workspaceAccessFullAccess") },
]);
const batchTargetGroupSelectOptions = computed<PaiSelectOption[]>(() => [
  { value: "", label: t("config.remoteIm.contactGroupUngrouped") },
  ...currentChannelGroups.value.map((group) => ({ value: group.id, label: group.name })),
]);

function onBatchProcessingModeChange(value: string | number) {
  if (!batchSettingsWizard.value) return;
  batchSettingsWizard.value.processingMode = String(value) as BatchSettingsWizardState["processingMode"];
}

function onBatchActivationModeChange(value: string | number) {
  if (!batchSettingsWizard.value) return;
  batchSettingsWizard.value.activationMode = String(value) as RemoteImContact["activationMode"];
}

function onBatchResponseStrategyChange(value: string | number) {
  if (!batchSettingsWizard.value) return;
  batchSettingsWizard.value.responseStrategy = String(value) as NonNullable<RemoteImContact["responseStrategy"]>;
}

function onBatchWorkspaceAccessChange(value: string | number) {
  if (!batchSettingsWizard.value) return;
  batchSettingsWizard.value.workspaceAccess = String(value) as LegacyShellWorkspaceAccess;
}

function onBatchTargetGroupChange(value: string | number) {
  if (!batchSettingsWizard.value) return;
  batchSettingsWizard.value.targetGroupId = String(value);
}

function isPrivateContact(item: Pick<RemoteImContact, "remoteContactType"> | null | undefined): boolean {
  return String(item?.remoteContactType || "").trim().toLowerCase() === "private";
}

function contactResponseStrategy(item: RemoteImContact): NonNullable<RemoteImContact["responseStrategy"]> {
  return isPrivateContact(item) ? "always_reply" : normalizeResponseStrategy(item.responseStrategy);
}

function contactResponseStrategyLabel(item: RemoteImContact): string {
  return contactResponseStrategy(item) === "smart_judge"
    ? t("config.remoteIm.responseStrategySmart")
    : t("config.remoteIm.responseStrategyAlways");
}

async function selectContactResponseStrategy(
  item: RemoteImContact,
  strategy: NonNullable<RemoteImContact["responseStrategy"]>,
) {
  if (isPrivateContact(item)) return;
  const nextStrategy = normalizeResponseStrategy(strategy);
  if (normalizeResponseStrategy(item.responseStrategy) === nextStrategy) return;
  await withContactOperation(item.id, () => saveContactActivation(item, { responseStrategy: nextStrategy }));
}


function contactSendFilesOptions(): Array<{ value: boolean; label: string }> {
  return [
    { value: true, label: t('config.remoteIm.allowSendFiles') },
    { value: false, label: t('config.remoteIm.denySendFiles') },
  ];
}

function contactSendFilesLabel(item: RemoteImContact): string {
  return item.allowSendFiles ? t('config.remoteIm.allowSendFiles') : t('config.remoteIm.denySendFiles');
}

async function selectContactAllowSendFiles(item: RemoteImContact, enabled: boolean) {
  if (!!item.allowSendFiles === enabled) return;
  await withContactOperation(item.id, () => toggleContactAllowSendFiles(item, enabled));
}

async function cycleContactAllowSendFiles(item: RemoteImContact) {
  await withContactOperation(item.id, () => toggleContactAllowSendFiles(item, !item.allowSendFiles));
}

function onContactActivationKeywordsBlur(item: RemoteImContact) {
  const raw = contactKeywordDrafts.value[item.id] ?? item.activationKeywords.join(", ");
  const keywords = parseActivationKeywords(raw);
  contactKeywordDrafts.value[item.id] = keywords.join(", ");
  void saveContactActivation(item, { activationKeywords: keywords });
}

// ========== 联系人工作区配置（迁移会话工作目录最新卡片设计） ==========
const contactMainPath = computed(() => {
  if (!contactDraft.value?.shellWorkspaces) return "";
  const main = contactDraft.value.shellWorkspaces.find((ws) => ws.level === "main");
  if (main) return String(main.path || "").trim();
  return String(contactDraft.value.shellWorkspaces[0]?.path || "").trim();
});

const contactSecondaryPaths = computed(() => {
  if (!contactDraft.value?.shellWorkspaces) return [];
  const main = contactMainPath.value.toLowerCase();
  return contactDraft.value.shellWorkspaces
    .filter((ws) => ws.path.toLowerCase() !== main)
    .map((ws) => String(ws.path || "").trim())
    .filter(Boolean);
});

/** 远程联系人会话的合法权限档：只读 / 完全，绝不出现审批 */
const REMOTE_WORKSPACE_ACCESS_OPTIONS: ShellWorkspaceAccess[] = ["read_only", "full_access"];

const contactUnifiedAccess = computed<ShellWorkspaceAccess>(() => {
  if (!contactDraft.value?.shellWorkspaces?.length) return "read_only";
  const main = contactDraft.value.shellWorkspaces.find((ws) => ws.level === "main");
  const raw = String(main?.access || contactDraft.value.shellWorkspaces[0]?.access || "");
  return normalizeRemoteWorkspaceAccess(raw);
});

const contactAvailableWorkspaces = computed(() => {
  const result: Array<{ id: string; name: string; path: string; access: ShellWorkspaceAccess }> = [];
  const seenPaths = new Set<string>();

  // 1. 联系人自己的工作区
  for (const ws of contactDraft.value?.shellWorkspaces || []) {
    const p = String(ws.path || "").trim();
    if (p && !seenPaths.has(p.toLowerCase())) {
      seenPaths.add(p.toLowerCase());
      result.push({
        id: ws.id,
        name: ws.name,
        path: ws.path,
        access: ws.access as ShellWorkspaceAccess,
      });
    }
  }

  // 2. 全局配置里的非助理空间工作区供联系人挑选（助理空间本体禁止进入远程会话视野）
  for (const ws of props.config.shellWorkspaces || []) {
    if (ws.level === "system") continue;
    const p = String(ws.path || "").trim();
    if (p && !seenPaths.has(p.toLowerCase())) {
      seenPaths.add(p.toLowerCase());
      result.push({
        id: ws.id || p,
        name: ws.name || p.replace(/[/\\]+$/, "").split(/[/\\]/).pop() || p,
        path: ws.path,
        access: normalizeRemoteWorkspaceAccess(String(ws.access || "")),
      });
    }
  }

  return result;
});

function onContactMainPathUpdate(path: string) {
  if (!contactDraft.value) return;
  const normalized = String(path || "").trim();
  if (!normalized) {
    const mainIdx = contactDraft.value.shellWorkspaces.findIndex((ws) => ws.level === "main");
    if (mainIdx >= 0) contactDraft.value.shellWorkspaces.splice(mainIdx, 1);
    return;
  }

  const existed = contactDraft.value.shellWorkspaces.find(
    (ws) => ws.path.toLowerCase() === normalized.toLowerCase(),
  );

  if (existed) {
    for (const ws of contactDraft.value.shellWorkspaces) {
      ws.level = ws.id === existed.id ? "main" : "secondary";
    }
  } else {
    for (const ws of contactDraft.value.shellWorkspaces) {
      if (ws.level === "main") {
        ws.level = "secondary";
      }
    }
    const name = normalized.replace(/[/\\]+$/, "").split(/[/\\]/).pop() || normalized;
    contactDraft.value.shellWorkspaces.unshift({
      id: crypto.randomUUID(),
      name,
      path: normalized,
      level: "main",
      access: contactUnifiedAccess.value,
    });
  }
}

function onContactAccessUpdate(access: ShellWorkspaceAccess) {
  if (!contactDraft.value) return;
  for (const ws of contactDraft.value.shellWorkspaces) {
    ws.access = access;
  }
}

function onContactAddSecondary(path: string) {
  if (!contactDraft.value) return;
  const normalized = String(path || "").trim();
  if (!normalized) return;
  const existed = contactDraft.value.shellWorkspaces.some(
    (ws) => ws.path.toLowerCase() === normalized.toLowerCase(),
  );
  if (existed) return;
  const name = normalized.replace(/[/\\]+$/, "").split(/[/\\]/).pop() || normalized;
  contactDraft.value.shellWorkspaces.push({
    id: crypto.randomUUID(),
    name,
    path: normalized,
    level: "secondary",
    access: contactUnifiedAccess.value,
  });
}

function onContactRemoveSecondary(path: string) {
  if (!contactDraft.value) return;
  const normalized = String(path || "").trim();
  const idx = contactDraft.value.shellWorkspaces.findIndex(
    (ws) => ws.path.toLowerCase() === normalized.toLowerCase(),
  );
  if (idx >= 0) {
    contactDraft.value.shellWorkspaces.splice(idx, 1);
  }
}

function discardContactChanges() {
  if (isQq.value) {
    resetQqDrafts();
    qqWorkspaces.value = {};
    qqError.value = "";
  }
  resetContactDraft();
}

function resetContactDraft() {
  syncSelectedContactDraft();
}

async function saveContactDraft(): Promise<boolean> {
  // 正在保存时不要当成「保存成功」放行离开。
  if (contactSaving.value) return false;
  if (isQq.value) return saveQqScenes(qqSceneKeys);
  if (!selectedContact.value || !contactDraft.value || !contactDraftDirty.value) return true;
  const item = selectedContact.value;
  const draft = contactDraft.value;
  contactSaving.value = true;
  try {
    const nextAgentId = String(draft.boundAgentId || "").trim();
    const currentAgentId = String(item.boundAgentId || "").trim();
    if (nextAgentId !== currentAgentId) {
      const ok = await onContactAgentChange(item, nextAgentId);
      // 子保存失败时它自己回滚并写状态栏，这里必须把失败浮上来，
      // 否则随后的 refreshContacts 会用服务端旧值重建草稿，脏标记消失，被当成保存成功。
      if (!ok) return false;
    }

    // 触发时机：卡片 pill 负责模式切换，展开区只负责点名关键词，故模式取联系人当前值。
    const nextKeywords = parseActivationKeywords(draft.activationKeywordsText);
    const currentKeywords = Array.isArray(item.activationKeywords) ? item.activationKeywords : [];
    const keywordsChanged = JSON.stringify(nextKeywords) !== JSON.stringify(currentKeywords);
    if (keywordsChanged) {
      const ok = await saveContactActivation(item, {
        activationMode: normalizeActivationMode(item.activationMode || "never"),
        activationKeywords: nextKeywords,
      });
      if (!ok) return false;
    }

    // 保存联系人工作区配置
    try {
      await invokeTauri<RemoteImContact>("remote_im_update_contact_workspace", {
        input: {
          contactId: item.id,
          shellWorkspaces: (draft.shellWorkspaces || []).map((ws) => ({
            id: ws.id,
            name: ws.name,
            path: ws.path,
            level: ws.level,
            access: ws.access,
            builtIn: false,
          })),
        },
      });
    } catch (e) {
      console.error("[联系人工作区保存失败]", e);
      props.setStatusAction(t("status.saveConfigFailed", { err: String(e) }));
      return false;
    }
    await refreshContacts();
    syncSelectedContactDraft();
    return true;
  } finally {
    contactSaving.value = false;
  }
}

async function startWeixinLogin() {
  if (!selectedChannel.value || selectedChannel.value.platform !== "weixin_oc") return;
  weixinLoginBusy.value = true;
  try {
    const result = await invokeTauri<WeixinLoginStatus | {
      channelId: string;
      sessionKey: string;
      qrcode: string;
      qrcodeImgContent: string;
      status: string;
      message: string;
    }>("remote_im_weixin_oc_start_login", {
      input: {
        channelId: selectedChannel.value.id,
        forceRefresh: true,
      },
    });
    weixinLoginStates.value = {
      ...weixinLoginStates.value,
      [selectedChannel.value.id]: {
        channelId: result.channelId,
        connected: false,
        status: result.status,
        message: result.message,
        sessionKey: result.sessionKey,
        qrcode: result.qrcode,
        qrcodeImgContent: result.qrcodeImgContent,
        accountId: "",
        userId: "",
        baseUrl: "",
        lastError: "",
      },
    };
    if (weixinLoginPollTimer) clearInterval(weixinLoginPollTimer);
    weixinLoginPollTimer = setInterval(() => {
      void pollWeixinLoginStatus();
    }, 2500);
  } catch (error) {
    props.setStatusAction(t('config.remoteIm.weixinScanLoginFailed', { error: String(error) }));
  } finally {
    weixinLoginBusy.value = false;
  }
}

async function onWeixinLoginButtonClick() {
  if (weixinLoginBusy.value) return;
  if (channelDirty.value) {
    props.setStatusAction(t('config.remoteIm.savingWeixinConfig'));
    const saved = await saveChannels();
    if (!saved) {
      props.setStatusAction(t('config.remoteIm.saveWeixinFirst'));
      return;
    }
  }
  if (isWeixinLoggedIn.value) {
    await logoutWeixin();
  }
  await startWeixinLogin();
}

async function pollWeixinLoginStatus() {
  if (!selectedChannel.value || selectedChannel.value.platform !== "weixin_oc") return;
  const channelId = selectedChannel.value.id;
  try {
    const result = await invokeTauri<WeixinLoginStatus>("remote_im_weixin_oc_get_login_status", {
      input: { channelId },
    });
    weixinLoginStates.value = {
      ...weixinLoginStates.value,
      [channelId]: result,
    };
    if (result.connected || result.status === "expired") {
      if (weixinLoginPollTimer) {
        clearInterval(weixinLoginPollTimer);
        weixinLoginPollTimer = null;
      }
      if (result.connected) {
        await refreshChannelStatus();
        await refreshContacts();
      }
    }
  } catch (error) {
    const errMsg = t('config.remoteIm.weixinStatusQueryFailed', { error: String(error) });
    weixinLoginStates.value = {
      ...weixinLoginStates.value,
      [channelId]: {
        ...(weixinLoginStates.value[channelId] || {
          channelId,
          connected: false,
          status: "wait",
          message: "",
          sessionKey: "",
          qrcode: "",
          qrcodeImgContent: "",
          accountId: "",
          userId: "",
          baseUrl: "",
          lastError: "",
        }),
        message: errMsg,
        lastError: errMsg,
      },
    };
    props.setStatusAction(errMsg);
  }
}

async function syncWeixinContacts() {
  if (!selectedChannel.value || selectedChannel.value.platform !== "weixin_oc") return;
  try {
    const result = await invokeTauri<{ message: string }>("remote_im_weixin_oc_sync_contacts", {
      input: { channelId: selectedChannel.value.id },
    });
    props.setStatusAction(result.message);
    await refreshContacts();
  } catch (error) {
    props.setStatusAction(t('config.remoteIm.weixinContactSyncFailed', { error: String(error) }));
  }
}

type QqOfficialSyncContactsResult = {
  channelId: string;
  totalGuilds: number;
  createdContacts: number;
  existingContacts: number;
  failedContacts: number;
  groups: number;
};

/** 同步失败文案：优先取后端错误对象里的 display_string，退回原始错误文本。 */
function qqContactSyncErrorText(error: unknown): string {
  const record = error && typeof error === "object" ? error as Record<string, unknown> : null;
  const display = record?.display_string ?? record?.displayString;
  if (typeof display === "string" && display.trim()) return display.trim();
  if (typeof error === "string" && error.trim()) return error.trim();
  return String(error);
}

async function refreshQqOfficialContacts(scene: QqScene | null) {
  const channel = selectedChannel.value;
  if (channel?.platform !== "qq_official" || scene === "private" || qqContactSyncBusy.value) return;
  const channelId = channel.id;
  qqContactSync.value = { channelId, phase: "syncing", message: "" };
  const messages: string[] = [];
  let failed = false;
  if (scene !== "group") {
    try {
      const result = await invokeTauri<QqOfficialSyncContactsResult>("qq_official_sync_channel_contacts", { input: { channelId } });
      failed = result.failedContacts > 0;
      messages.push(result.totalGuilds ? t("config.remoteIm.qq.synced", { total: result.totalGuilds, added: result.createdContacts, failed: result.failedContacts }) : t("config.remoteIm.qq.notJoined"));
    } catch (error) {
      failed = true;
      messages.push(t("config.remoteIm.qq.syncError", { error: qqContactSyncErrorText(error) }));
    }
  }
  await refreshContacts();
  if (scene !== "guild" && !contactsError.value) {
    messages.push(t("config.remoteIm.qq.reloaded", { count: contacts.value.filter((item) => belongsToScene(item, channelId, "group")).length }));
  }
  const message = messages.join(" ");
  qqContactSync.value = { channelId, phase: failed || contactsError.value ? "error" : "success", message };
  if (selectedChannelId.value !== channelId) return;
  props.setStatusAction(message);
  void refreshQqCapabilities();
}

async function logoutWeixin() {
  if (!selectedChannel.value || selectedChannel.value.platform !== "weixin_oc") return;
  try {
    await invokeTauri<boolean>("remote_im_weixin_oc_logout", {
      input: { channelId: selectedChannel.value.id },
    });
    weixinLoginStates.value = {
      ...weixinLoginStates.value,
      [selectedChannel.value.id]: {
        channelId: selectedChannel.value.id,
        connected: false,
        status: "logged_out",
        message: t('config.remoteIm.loggedOut'),
      },
    };
    await refreshChannelStatus();
    props.setStatusAction(t('config.remoteIm.weixinLoggedOut'));
  } catch (error) {
    props.setStatusAction(t('config.remoteIm.weixinLogoutFailed', { error: String(error) }));
  }
}

async function refreshContacts() {
  contactsLoading.value = true;
  contactsError.value = "";
  try {
    contacts.value = await invokeTauri<RemoteImContact[]>("remote_im_list_contacts");
    for (const item of contacts.value) {
      item.activationMode = normalizeActivationMode(item.activationMode || "never");
      item.activationKeywords = Array.isArray(item.activationKeywords) ? item.activationKeywords : [];
      item.processingMode = normalizeProcessingMode(item.processingMode);
      item.responseStrategy = normalizeResponseStrategy(item.responseStrategy);
      item.allowSendFiles = !!item.allowSendFiles;
      contactKeywordDrafts.value[item.id] = item.activationKeywords.join(", ");
    }
    if (selectedContactId.value && !contacts.value.some((item) => item.id === selectedContactId.value)) {
      closeContactSettings();
    }
    if (contactLogsContactId.value && !contacts.value.some((item) => item.id === contactLogsContactId.value)) {
      contactLogsModalOpen.value = false;
      contactLogsContactId.value = "";
      contactLogs.value = [];
    }
  } catch (error) {
    contactsError.value = String(error);
  } finally {
    contactsLoading.value = false;
  }
  await refreshContactGroups();
}

// ==================== 联系人自定义分组 ====================

async function refreshContactGroups() {
  const channelId = selectedChannelId.value;
  if (!channelId) {
    contactGroups.value = [];
    return;
  }
  try {
    const groups = await invokeTauri<RemoteImContactGroup[]>("remote_im_list_contact_groups", {
      channelId,
    });
    if (selectedChannelId.value !== channelId) return;
    contactGroups.value = groups;
  } catch (error) {
    if (selectedChannelId.value !== channelId) return;
    contactGroups.value = [];
    contactGroupError.value = String(error);
  }
}

const contactGroupCreateDialogRef = ref<HTMLDialogElement | null>(null);

/** 新分组用弹窗命名（列表尾部按钮触发），不再在列表里插一行输入框 */
function openContactGroupCreateDialog() {
  contactGroupEditMode.value = "create";
  contactGroupEditTargetId.value = "";
  contactGroupNameDraft.value = "";
  contactGroupError.value = "";
  contactGroupCreateDialogRef.value?.showModal();
}

function closeContactGroupCreateDialog() {
  contactGroupCreateDialogRef.value?.close();
}

/** 弹窗里提交：成功后 mode 会被清掉，失败则留在弹窗里显示错误 */
async function submitContactGroupCreate() {
  await submitContactGroupEdit();
  if (contactGroupEditMode.value !== "create") closeContactGroupCreateDialog();
}

function cancelContactGroupCreate() {
  cancelContactGroupEdit();
  closeContactGroupCreateDialog();
}

function startContactGroupRename(group: RemoteImContactGroup) {
  contactGroupEditMode.value = "rename";
  contactGroupEditTargetId.value = group.id;
  contactGroupNameDraft.value = group.name;
  contactGroupError.value = "";
}

/** 当前分组是否正处于就地重命名状态：仅对真实分组（非「未分组」段）生效。 */
function isContactGroupRenaming(section: ContactListSection): boolean {
  return contactGroupEditMode.value === "rename"
    && !!section.group
    && contactGroupEditTargetId.value === section.group.id;
}

/** 就地重命名输入框挂载后自动聚焦并全选，省去再次点击。 */
function focusContactGroupRenameInput(el: unknown) {
  const node = el as HTMLInputElement | null;
  if (!node || typeof node.focus !== "function") return;
  nextTick(() => {
    node.focus();
    node.select?.();
  });
}

function cancelContactGroupEdit() {
  contactGroupEditMode.value = null;
  contactGroupEditTargetId.value = "";
  contactGroupNameDraft.value = "";
  contactGroupError.value = "";
}

async function submitContactGroupEdit() {
  const mode = contactGroupEditMode.value;
  const channelId = selectedChannelId.value;
  if (!mode || contactGroupBusy.value || !channelId) return;
  const name = contactGroupNameDraft.value.trim();
  if (!name) {
    contactGroupError.value = t("config.remoteIm.contactGroupNameRequired");
    return;
  }
  contactGroupBusy.value = true;
  contactGroupError.value = "";
  try {
    if (mode === "create") {
      await invokeTauri<RemoteImContactGroup>("remote_im_create_contact_group", {
        input: { channelId, name },
      });
      await refreshContactGroups();
    } else {
      await invokeTauri("remote_im_rename_contact_group", {
        input: { groupId: contactGroupEditTargetId.value, name },
      });
      await refreshContactGroups();
    }
    cancelContactGroupEdit();
    props.setStatusAction(t("config.remoteIm.contactGroupSaved"));
  } catch (error) {
    contactGroupError.value = String(error);
  } finally {
    contactGroupBusy.value = false;
  }
}

async function deleteContactGroup(group: RemoteImContactGroup) {
  const channelId = selectedChannelId.value;
  if (!channelId || contactGroupBusy.value) return;
  contactGroupBusy.value = true;
  contactGroupError.value = "";
  try {
    const result = await invokeTauri<{ detachedContactCount: number }>(
      "remote_im_delete_contact_group",
      { input: { groupId: group.id } },
    );
    await refreshContacts();
    props.setStatusAction(
      t("config.remoteIm.contactGroupDeleted", { count: result.detachedContactCount }),
    );
  } catch (error) {
    contactGroupError.value = String(error);
  } finally {
    contactGroupBusy.value = false;
  }
}

async function moveContactsToGroup(contactIds: string[], groupId: string) {
  const channelId = selectedChannelId.value;
  if (!channelId || contactIds.length === 0) return;
  try {
    await invokeTauri("remote_im_set_contact_group", {
      input: { channelId, contactIds, groupId: groupId || null },
    });
    await refreshContacts();
    props.setStatusAction(t("config.remoteIm.moveToGroupDone"));
  } catch (error) {
    props.setStatusAction(t("status.saveConfigFailed", { err: String(error) }));
  }
}

function contactGroupOptionsForMove(contact: RemoteImContact): ContactPillMenuOption[] {
  const currentGroupId = contactGroupIdOf(contact);
  return [
    {
      key: "ungrouped",
      label: t("config.remoteIm.contactGroupUngrouped"),
      active: !currentGroupId,
      value: "",
    },
    ...currentChannelGroups.value.map((group) => ({
      key: group.id,
      label: group.name,
      active: currentGroupId === group.id,
      value: group.id,
    })),
  ];
}

function contactDisplayName(item: RemoteImContact): string {
  const remark = String(item.remarkName || "").trim();
  if (remark) return remark;
  const remoteName = String(item.remoteContactName || "").trim();
  if (remoteName) return remoteName;
  return item.remoteContactId;
}

function contactSafeDisplayName(item: RemoteImContact): string {
  if (item.platform === "weixin_oc") {
    const remark = String(item.remarkName || "").trim();
    if (remark) return remark;
    const remoteName = String(item.remoteContactName || "").trim();
    if (remoteName && !remoteName.includes("@")) return remoteName;
    return t('config.remoteIm.weixinContact');
  }
  return contactDisplayName(item);
}

function contactSecondaryText(item: RemoteImContact): string {
  if (item.platform === "weixin_oc") {
    return item.remoteContactType === "group" ? t('config.remoteIm.weixinGroupContact') : t('config.remoteIm.weixinPrivateContact');
  }
  return item.remoteContactId;
}

async function deleteContact(item: RemoteImContact) {
  if (contactDeleting.value) return;
  const displayName = contactSafeDisplayName(item);
  const confirmed = await askConfirm({
    title: t("common.delete"),
    message: t('config.remoteIm.deleteContactConfirm', { name: displayName }),
    confirmText: t("common.delete"),
  });
  if (!confirmed) return;
  contactDeleting.value = true;
  try {
    const removed = await invokeTauri<boolean>("remote_im_delete_contact", {
      input: { contactId: item.id },
    });
    if (!removed) {
      props.setStatusAction(t('config.remoteIm.deleteContactNotFound', { name: displayName }));
      return;
    }
    if (selectedContactId.value === item.id) {
      closeContactSettings();
    }
    await refreshContacts();
    props.setStatusAction(t('config.remoteIm.deleteContactSuccess', { name: displayName }));
  } catch (error) {
    props.setStatusAction(t('config.remoteIm.deleteContactFailed', { error: String(error) }));
  } finally {
    contactDeleting.value = false;
  }
}

function contactAgentLabel(item: RemoteImContact): string {
  const agentId = String(item.boundAgentId || "").trim() || "support";
  const persona = (props.personas || []).find((agent) => String(agent.id || "").trim() === agentId);
  return String(persona?.name || "").trim() || agentId;
}

function contactProcessingModeLabel(item: RemoteImContact): string {
  return normalizeProcessingMode(item.processingMode) === "qa"
    ? t("config.remoteIm.processingModeQa")
    : t("config.remoteIm.processingModeContinuous");
}

function contactAvatarUrl(item: RemoteImContact): string {
  return String(item.avatarUrl || "").trim();
}

function contactProcessingModeBadgeClass(item: RemoteImContact): string {
  return normalizeProcessingMode(item.processingMode) === "qa" ? "badge-secondary" : "badge-info";
}

function processingModeHintText(item: RemoteImContact): string {
  return normalizeProcessingMode(item.processingMode) === "qa"
    ? t("config.remoteIm.processingModeQaHint")
    : t("config.remoteIm.processingModeContinuousHint");
}

function contactActivationModeLabel(item: RemoteImContact): string {
  if (isPrivateContact(item)) return t("config.remoteIm.activateModeAlways");
  const mode = normalizeActivationMode(item.activationMode || "never");
  if (mode === "always") return t("config.remoteIm.activateModeAlways");
  if (mode === "keyword") return t("config.remoteIm.activateModeKeyword");
  return t("config.remoteIm.activateModeNever");
}

function contactActivationBadgeClass(item: RemoteImContact): string {
  if (isPrivateContact(item)) return "badge-success";
  const mode = normalizeActivationMode(item.activationMode || "never");
  if (mode === "always") return "badge-success";
  if (mode === "keyword") return "badge-primary";
  return "badge-ghost";
}

function contactKeywordModeMissingKeywords(item: RemoteImContact): boolean {
  if (isPrivateContact(item)) return false;
  if (normalizeActivationMode(item.activationMode || "never") !== "keyword") return false;
  return !Array.isArray(item.activationKeywords)
    || item.activationKeywords.every((keyword) => !String(keyword || "").trim());
}

function contactActivationHintText(item: RemoteImContact): string {
  if (isPrivateContact(item)) return t("config.remoteIm.activateModeAlwaysHint");
  const mode = normalizeActivationMode(item.activationMode);
  if (mode === "always") return t("config.remoteIm.activateModeAlwaysHint");
  if (mode === "keyword") return t("config.remoteIm.activateModeKeywordHint");
  return t("config.remoteIm.activateModeNeverHint");
}

function contactResponseStrategyHintText(item: RemoteImContact): string {
  return contactResponseStrategy(item) === "smart_judge"
    ? t("config.remoteIm.responseStrategySmartHint")
    : t("config.remoteIm.responseStrategyAlwaysHint");
}

function contactNeedsQuickModel(item: RemoteImContact): boolean {
  return normalizeResponseStrategy(item.responseStrategy) === "smart_judge";
}

function platformLabelText(platform: string): string {
  const value = String(platform || "").trim().toLowerCase();
  if (value === "weixin_oc") return t("config.remoteIm.platformOptions.weixinOc");
  if (value === "feishu") return t("config.remoteIm.platformOptions.feishu");
  if (value === "dingtalk") return t("config.remoteIm.platformOptions.dingtalk");
  if (value === "qq_official") return t("config.remoteIm.platformOptions.qqOfficial");
  return t("config.remoteIm.platformOptions.onebotV11");
}

async function refreshChannelStatus() {
  if (!selectedChannel.value) return;
  const channelId = selectedChannel.value.id;
  try {
    const status = await invokeTauri<ChannelConnectionStatus>("remote_im_get_channel_status", {
      channelId,
    });
    if (selectedChannel.value?.id === channelId) {
      channelStatus.value = status;
    }
    channelRuntimeStates.value = {
      ...channelRuntimeStates.value,
      [channelId]: status,
    };
  } catch (error) {
    console.error("[远程IM] refreshChannelStatus failed:", error);
    if (selectedChannel.value?.id === channelId) {
      channelStatus.value = null;
    }
    channelRuntimeStates.value = {
      ...channelRuntimeStates.value,
      [channelId]: null,
    };
  }
}

async function refreshChannelStatusById(channelId: string) {
  try {
    const status = await invokeTauri<ChannelConnectionStatus>("remote_im_get_channel_status", { channelId });
    channelRuntimeStates.value = {
      ...channelRuntimeStates.value,
      [channelId]: status,
    };
    if (selectedChannel.value?.id === channelId) {
      channelStatus.value = status;
    }
  } catch {
    channelRuntimeStates.value = {
      ...channelRuntimeStates.value,
      [channelId]: null,
    };
    if (selectedChannel.value?.id === channelId) {
      channelStatus.value = null;
    }
  }
}

async function refreshAllChannelStatuses() {
  const jobs = channels.value
    .filter((item) => item.platform === "onebot_v11" || item.platform === "dingtalk" || item.platform === "weixin_oc" || item.platform === "qq_official")
    .map((item) => refreshChannelStatusById(item.id));
  await Promise.all(jobs);
}

function onebotStatusText(status: ChannelConnectionStatus | null): string {
  if (!status) return t("config.remoteIm.serverNotStarted");
  if (status.connected) return `${t("config.remoteIm.connected")} (${status.peerAddr})`;
  if (status.statusText === "binding_retry") return status.lastError || t('config.remoteIm.portOccupiedRetry');
  if (status.statusText === "bind_failed") return status.lastError || t('config.remoteIm.portBindFailed');
  if (status.statusText === "disabled") return t('config.remoteIm.channelDisabledBadge');
  if (status.statusText === "binding") return t('config.remoteIm.bindingPort');
  if (status.listenAddr) return t('config.remoteIm.onebotListening', { addr: status.listenAddr });
  return t("config.remoteIm.serverNotStarted");
}

function channelStatusPreview(channel: RemoteImChannelConfig): string {
  if (channel.platform === "weixin_oc") {
    const status = channelRuntimeStates.value[channel.id];
    if (!status) return t('config.remoteIm.statusUninitialized');
    if (status.connected) return t('config.remoteIm.statusWeixinConnected');
    if (!channel.enabled) {
      if (status.statusText === "confirmed" || status.statusText === "logged_in") {
        return t('config.remoteIm.statusWeixinLoggedInNotEnabled');
      }
      if (status.accountId) return t('config.remoteIm.statusWeixinLoggedInNotEnabled');
      if (status.statusText === "need_login") return t('config.remoteIm.statusWeixinNotEnabledScan');
      return t("config.remoteIm.disabledState");
    }
    if (status.statusText === "need_login") return t('config.remoteIm.statusWeixinWaitingScan');
    if (status.statusText === "confirmed" || status.statusText === "logged_in") {
      return t('config.remoteIm.statusWeixinLoggedIn');
    }
    if (status.statusText === "wait" || status.statusText === "scaned") return t('config.remoteIm.statusWeixinWaitingConfirm');
    return status.lastError || status.statusText || t('config.remoteIm.statusWeixinNotConnected');
  }
  if (channel.platform === "dingtalk") {
    const status = channelRuntimeStates.value[channel.id];
    if (!channel.enabled) return t("config.remoteIm.disabledState");
    if (!status) return t("config.remoteIm.dingtalkConnectingState");
    if (status.connected) return t("config.remoteIm.connected");
    return t("config.remoteIm.dingtalkConnectingState");
  }
  if (channel.platform === "qq_official") {
    const status = channelRuntimeStates.value[channel.id];
    if (!channel.enabled) return t("config.remoteIm.disabledState");
    if (!status) return t("config.remoteIm.dingtalkConnectingState");
    if (status.connected) return t("config.remoteIm.connected");
    return status.lastError || status.statusText || t("config.remoteIm.dingtalkConnectingState");
  }
  if (channel.platform === "feishu") {
    return channel.enabled
      ? t("config.remoteIm.feishuSendOnlyState")
      : t("config.remoteIm.disabledState");
  }
  if (channel.platform !== "onebot_v11") {
    return channel.enabled ? t("config.remoteIm.enabledState") : t("config.remoteIm.disabledState");
  }
  const status = channelRuntimeStates.value[channel.id];
  if (!status) {
    return channel.enabled ? t("config.remoteIm.serverNotStarted") : t("config.remoteIm.disabledState");
  }
  if (status.connected) {
    return t("config.remoteIm.connected");
  }
  if (status.statusText === "binding_retry") return status.lastError || t('config.remoteIm.portOccupiedRetry');
  if (status.statusText === "bind_failed") return status.lastError || t('config.remoteIm.portBindFailed');
  if (status.statusText === "disabled") return t('config.remoteIm.channelDisabledBadge');
  if (status.statusText === "binding") return t('config.remoteIm.bindingPort');
  return status.listenAddr ? t('config.remoteIm.onebotListening', { addr: status.listenAddr }) : t("config.remoteIm.serverNotStarted");
}

function channelListStatusBadgeText(channel: RemoteImChannelConfig): string {
  if (!channel.enabled) return t("config.remoteIm.disabledState");
  if (channel.platform === "onebot_v11" || channel.platform === "dingtalk" || channel.platform === "weixin_oc" || channel.platform === "qq_official") {
    const status = channelRuntimeStates.value[channel.id];
    if (status?.connected) return t("config.remoteIm.connected");
    if (channel.platform === "onebot_v11" && status?.statusText === "binding_retry") return t('config.remoteIm.statusRetryBinding');
    if (channel.platform === "onebot_v11" && status?.statusText === "bind_failed") return t('config.remoteIm.statusBindFailed');
    if (channel.platform === "onebot_v11" && status?.statusText === "disabled") return t('config.remoteIm.statusDisabled');
    if (channel.platform === "onebot_v11" && status?.statusText === "binding") return t('config.remoteIm.statusBinding');
    if (channel.platform === "onebot_v11" && status?.listenAddr) return t('config.remoteIm.statusWaitingConnection');
    if (channel.platform === "weixin_oc" && status?.statusText === "need_login") return t('config.remoteIm.statusWaitingLogin');
    return t("config.remoteIm.enabledState");
  }
  return t("config.remoteIm.enabledState");
}

function channelListStatusBadgeClass(channel: RemoteImChannelConfig): string {
  if (!channel.enabled) return "badge-ghost";
  if (channel.platform === "onebot_v11" || channel.platform === "dingtalk" || channel.platform === "weixin_oc" || channel.platform === "qq_official") {
    const status = channelRuntimeStates.value[channel.id];
    if (channel.platform === "onebot_v11" && status?.statusText === "bind_failed") return "badge-error";
    if (channel.platform === "onebot_v11" && status?.statusText === "disabled") return "badge-ghost";
    if (channel.platform === "weixin_oc" && status?.statusText === "need_login") return "badge-warning";
    return status?.connected ? "badge-success" : "badge-warning";
  }
  return "badge-success";
}

async function refreshChannelLogs() {
  if (!selectedChannel.value) return;
  channelLogsLoading.value = true;
  try {
    channelLogs.value = await invokeTauri<ChannelLogEntry[]>("remote_im_get_channel_logs", {
      channelId: selectedChannel.value.id,
    });
  } catch {
    channelLogs.value = [];
  } finally {
    channelLogsLoading.value = false;
  }
}

async function refreshContactLogs() {
  if (!contactLogsContactId.value) return;
  contactLogsLoading.value = true;
  try {
    contactLogs.value = await invokeTauri<ChannelLogEntry[]>("remote_im_get_contact_logs", {
      input: { contactId: contactLogsContactId.value },
    });
  } catch {
    contactLogs.value = [];
  } finally {
    contactLogsLoading.value = false;
  }
}

function openChannelLogsModal() {
  if (!selectedChannel.value) return;
  channelLogsModalOpen.value = true;
  void refreshChannelLogs();
}

function openChannelLogsModalForChannel(channelId: string) {
  selectedChannelId.value = channelId;
  channelLogsModalOpen.value = true;
  void refreshChannelLogs();
}

function closeChannelLogsModal() {
  channelLogsModalOpen.value = false;
}

function openContactLogsModal(contactId: string) {
  contactLogsContactId.value = contactId;
  contactLogsModalOpen.value = true;
  void refreshContactLogs();
}

function closeContactLogsModal() {
  contactLogsModalOpen.value = false;
}

function closeChannelConfigModal() {
  channelConfigModalOpen.value = false;
}

function isContactExpanded(contactId: string): boolean {
  return selectedContactId.value === contactId;
}

/** 展开联系人设置：同时只展开一个，草稿跟随展开的联系人。 */
function toggleContactSettings(contactId: string) {
  if (selectedContactId.value === contactId) {
    closeContactSettings();
    return;
  }
  selectedContactId.value = contactId;
  syncSelectedContactDraft();
  void refreshContactConversationModel(contactId);
}

/** 收起或换一个联系人都会覆盖草稿，先过一道未保存确认。 */
async function requestToggleContactSettings(contactId: string) {
  if (contactDraftDirty.value && !(await unsavedGuard.confirmLeaveIfDirty())) return;
  toggleContactSettings(contactId);
}

function closeContactSettings() {
  selectedContactId.value = "";
  syncSelectedContactDraft();
}

watch(
  channels,
  (list) => {
    if (list.length > 0 && !list.some((ch) => ch.id === selectedChannelId.value)) {
      selectedChannelId.value = list[0].id;
    }
    for (const item of list) {
      if (!(item.id in credentialDrafts.value)) {
        credentialDrafts.value[item.id] = JSON.stringify(item.credentials || {}, null, 2);
      }
    }
  },
  { immediate: true },
);

watch(selectedChannelId, () => {
  if (selectedChannel.value) {
    credentialDrafts.value[selectedChannel.value.id] = JSON.stringify(
      selectedChannel.value.credentials || {}, null, 2,
    );
    if (selectedChannel.value.platform === "onebot_v11") {
      loadNapcatCredentials(selectedChannel.value);
      channelStatus.value = channelRuntimeStates.value[selectedChannel.value.id] ?? null;
      void refreshChannelStatus();
    } else if (selectedChannel.value.platform === "dingtalk") {
      loadDingtalkCredentials(selectedChannel.value);
      channelStatus.value = channelRuntimeStates.value[selectedChannel.value.id] ?? null;
      void refreshChannelStatus();
    } else if (selectedChannel.value.platform === "weixin_oc") {
      loadWeixinCredentials(selectedChannel.value);
      channelStatus.value = channelRuntimeStates.value[selectedChannel.value.id] ?? null;
      void refreshChannelStatus();
    } else if (selectedChannel.value.platform === "qq_official") {
      loadQqOfficialCredentials(selectedChannel.value);
      channelStatus.value = channelRuntimeStates.value[selectedChannel.value.id] ?? null;
      void refreshChannelStatus();
    } else {
      channelStatus.value = null;
    }
    if (channelLogsModalOpen.value) {
      void refreshChannelLogs();
    } else {
      channelLogs.value = [];
    }
    // 切渠道即收起联系人设置，避免残留上一个渠道的联系人草稿。
    closeContactSettings();
  }
  lastSavedChannelSnapshot.value = channelSnapshot.value;
});

watch(napcatCredentials, () => {
  if (suppressCredentialSync.value) return;
  if (selectedChannel.value && selectedChannel.value.platform === "onebot_v11") {
    selectedChannel.value.credentials = {
      wsHost: napcatCredentials.value.wsHost || "0.0.0.0",
      wsPort: napcatCredentials.value.wsPort || 6199,
      wsToken: napcatCredentials.value.wsToken || "",
    };
  }
}, { deep: true });

watch(dingtalkCredentials, () => {
  if (suppressCredentialSync.value) return;
  if (selectedChannel.value && selectedChannel.value.platform === "dingtalk") {
    const current = selectedChannel.value.credentials || {};
    selectedChannel.value.credentials = {
      ...current,
      clientId: dingtalkCredentials.value.clientId || "",
      clientSecret: dingtalkCredentials.value.clientSecret || "",
    };
  }
}, { deep: true });

watch(qqOfficialCredentials, () => {
  if (suppressCredentialSync.value) return;
  if (selectedChannel.value && selectedChannel.value.platform === "qq_official") {
    const current = selectedChannel.value.credentials || {};
    selectedChannel.value.credentials = {
      ...current,
      appId: qqOfficialCredentials.value.appId || "",
      appSecret: qqOfficialCredentials.value.appSecret || "",
      sandbox: Boolean(qqOfficialCredentials.value.sandbox),
    };
  }
}, { deep: true });

watch(weixinCredentials, () => {
  if (suppressCredentialSync.value) return;
  if (selectedChannel.value && selectedChannel.value.platform === "weixin_oc") {
    const current = selectedChannel.value.credentials || {};
    selectedChannel.value.credentials = {
      ...current,
      baseUrl: weixinCredentials.value.baseUrl || "https://ilinkai.weixin.qq.com",
      botType: WEIXIN_OC_BOT_TYPE,
      qrPollInterval: WEIXIN_OC_QR_POLL_INTERVAL,
      longPollTimeoutMs: WEIXIN_OC_LONG_POLL_TIMEOUT_MS,
      apiTimeoutMs: WEIXIN_OC_API_TIMEOUT_MS,
    };
  }
}, { deep: true });

let unregisterContactDraftGuard: (() => void) | null = null;

onMounted(() => {
  unregisterContactDraftGuard = unsavedGuard.registerDirtyChecker("remote-im-contact", {
    // 优先级高于全局 config checker：「保存并离开」应落在联系人草稿上。
    priority: 10,
    isDirty: () => isQq.value ? qqHasDrafts.value : contactDraftDirty.value,
    onSave: async () => saveContactDraft(),
    onDiscard: discardContactChanges,
  });
  if (channels.value.length > 0 && !selectedChannelId.value) {
    selectedChannelId.value = channels.value[0].id;
  }
  // channels watcher (immediate: true) 已在 selectedChannelId watcher 注册前
  // 就同步设置了 selectedChannelId，导致 selectedChannelId watcher 不会触发。
  // 这里需要手动执行初始化操作：加载 napcatCredentials 和刷新连接状态/日志。
  if (selectedChannel.value) {
    credentialDrafts.value[selectedChannel.value.id] = JSON.stringify(
      selectedChannel.value.credentials || {}, null, 2,
    );
    if (selectedChannel.value.platform === "onebot_v11") {
      loadNapcatCredentials(selectedChannel.value);
      channelStatus.value = channelRuntimeStates.value[selectedChannel.value.id] ?? null;
      void refreshChannelStatus();
    } else if (selectedChannel.value.platform === "dingtalk") {
      loadDingtalkCredentials(selectedChannel.value);
      channelStatus.value = channelRuntimeStates.value[selectedChannel.value.id] ?? null;
      void refreshChannelStatus();
    } else if (selectedChannel.value.platform === "weixin_oc") {
      loadWeixinCredentials(selectedChannel.value);
      channelStatus.value = channelRuntimeStates.value[selectedChannel.value.id] ?? null;
      void refreshChannelStatus();
    } else if (selectedChannel.value.platform === "qq_official") {
      loadQqOfficialCredentials(selectedChannel.value);
      channelStatus.value = channelRuntimeStates.value[selectedChannel.value.id] ?? null;
      void refreshChannelStatus();
    }
  }
  void refreshAllChannelStatuses();
  channelStatusTimer = setInterval(() => {
    void refreshAllChannelStatuses();
    if (channelLogsModalOpen.value) {
      void refreshChannelLogs();
    }
  }, 3000);
  lastSavedChannelSnapshot.value = channelSnapshot.value;
  void refreshContacts();
});

onUnmounted(() => {
  if (unregisterContactDraftGuard) {
    unregisterContactDraftGuard();
    unregisterContactDraftGuard = null;
  }
  if (channelStatusTimer) {
    clearInterval(channelStatusTimer);
    channelStatusTimer = null;
  }
  if (weixinLoginPollTimer) {
    clearInterval(weixinLoginPollTimer);
    weixinLoginPollTimer = null;
  }
  void cancelQqBind();
});
// ==================== 联系人批量设置 ====================

const batchWizardFieldKeys: BatchWizardFieldKey[] = [
  "agent",
  "model",
  "processingMode",
  "activation",
  "responseStrategy",
  "communication",
  "workspaceAccess",
  "group",
];

/** 需要在联系人字段上批量写入的设置项（「移动到分组」走分组命令，「首选模型」走会话模型命令）。 */
const batchWizardPatchFieldKeys: BatchWizardFieldKey[] = batchWizardFieldKeys.filter((key) => key !== "group" && key !== "model");

function personaNameById(agentId: string): string {
  const id = String(agentId || "").trim() || "support";
  const persona = (props.personas || []).find((agent) => String(agent.id || "").trim() === id);
  return String(persona?.name || "").trim() || id;
}

function apiConfigLabelById(apiConfigId: string): string {
  const resolvedId = resolveAvailableModelId(apiConfigId);
  if (!resolvedId) return t("config.remoteIm.preferredModelUnset");
  const apiConfig = (props.config.apiConfigs || []).find((item) => String(item.id || "").trim() === resolvedId);
  return String(apiConfig?.name || "").trim() || resolvedId;
}

function workspaceAccessLabel(access: string): string {
  if (access === "full_access") return t("config.tools.workspaceAccessFullAccess");
  return t("config.tools.workspaceAccessReadOnly");
}

function batchWizardEnabledLabel(enabled: boolean): string {
  return enabled ? t("config.remoteIm.batchToggleOn") : t("config.remoteIm.batchToggleOff");
}

/** 向导候选集为当前渠道全部联系人，按分组分段呈现，不随主界面切换分组而变。 */
const batchWizardScopedContacts = computed(() => {
  const wizard = batchSettingsWizard.value;
  if (!wizard) return [];
  const scope = currentChannelContacts.value;
  const q = wizard.contactSearchQuery.trim().toLowerCase();
  if (!q) return scope;
  return scope.filter((item) => {
    const name = contactSafeDisplayName(item).toLowerCase();
    const agent = contactAgentLabel(item).toLowerCase();
    return name.includes(q) || agent.includes(q);
  });
});

/** 第二步的分组分段：空分组不占位，未分组固定排在最后。 */
const batchWizardContactSections = computed<BatchWizardContactSection[]>(() => {
  const scope = batchWizardScopedContacts.value;
  const sections: BatchWizardContactSection[] = [];
  for (const group of currentChannelGroups.value) {
    const contacts = scope.filter((item) => contactGroupIdOf(item) === group.id);
    if (contacts.length > 0) sections.push({ key: group.id, name: group.name, contacts });
  }
  const ungrouped = scope.filter((item) => !contactGroupIdOf(item));
  if (ungrouped.length > 0) {
    sections.push({
      key: "ungrouped",
      name: t("config.remoteIm.contactGroupUngrouped"),
      contacts: ungrouped,
    });
  }
  return sections;
});

const batchWizardSelectedContacts = computed(() => {
  const wizard = batchSettingsWizard.value;
  if (!wizard) return [];
  return currentChannelContacts.value.filter((item) => wizard.selectedContactIds.includes(item.id));
});

function batchWizardHasFieldSelection(wizard: BatchSettingsWizardState): boolean {
  return batchWizardFieldKeys.some((key) => wizard.fields[key]);
}

function batchWizardHasPatchFieldSelection(wizard: BatchSettingsWizardState): boolean {
  return batchWizardPatchFieldKeys.some((key) => wizard.fields[key]);
}

function batchWizardGroupSelectedCount(contacts: RemoteImContact[]): number {
  const wizard = batchSettingsWizard.value;
  if (!wizard) return 0;
  return contacts.filter((contact) => wizard.selectedContactIds.includes(contact.id)).length;
}

function batchWizardGroupSelectionState(contacts: RemoteImContact[]): "all" | "none" | "partial" {
  const selected = batchWizardGroupSelectedCount(contacts);
  if (selected === 0) return "none";
  return selected === contacts.length ? "all" : "partial";
}

function batchWizardToggleContactGroup(contacts: RemoteImContact[], selected: boolean) {
  const wizard = batchSettingsWizard.value;
  if (!wizard) return;
  const selectedIds = new Set(wizard.selectedContactIds);
  for (const contact of contacts) {
    if (selected) selectedIds.add(contact.id);
    else selectedIds.delete(contact.id);
  }
  wizard.selectedContactIds = Array.from(selectedIds);
}

function batchWizardStateBoxClasses(state: "all" | "none" | "partial") {
  if (state === "all") return "border-primary bg-primary text-primary-content shadow-xs";
  if (state === "partial") return "border-primary/50 bg-primary/20 text-primary";
  return "border-base-content/40 bg-transparent text-transparent";
}

/** 按单联系人设置同一口径推导「将会发生什么」，未变化项不列出。 */
function batchWizardPreviewFor(contact: RemoteImContact): BatchWizardChange[] {
  const wizard = batchSettingsWizard.value;
  if (!wizard) return [];
  const changes: BatchWizardChange[] = [];
  const isPrivate = isPrivateContact(contact);

  if (wizard.fields.agent) {
    const fromAgent = contactAgentLabel(contact);
    const toAgent = personaNameById(wizard.agentId);
    if (fromAgent !== toAgent) {
      changes.push({ label: t("config.remoteIm.processingAgent"), from: fromAgent, to: toAgent });
    }
  }

  if (wizard.fields.model) {
    const model = wizard.contactModels[contact.id];
    if (model?.conversationExists) {
      const fromModel = apiConfigLabelById(model.preferredApiConfigId);
      const toModel = apiConfigLabelById(wizard.preferredApiConfigId);
      if (fromModel !== toModel) {
        changes.push({ label: t("config.remoteIm.preferredModel"), from: fromModel, to: toModel });
      }
    }
  }

  if (wizard.fields.processingMode) {
    const from = contactProcessingModeLabel(contact);
    const to = wizard.processingMode === "qa"
      ? t("config.remoteIm.processingModeQa")
      : t("config.remoteIm.processingModeContinuous");
    if (from !== to) {
      changes.push({ label: t("config.remoteIm.processingMode"), from, to });
    }
  }

  if (wizard.fields.activation) {
    const from = contactActivationModeLabel(contact);
    const to = isPrivate
      ? t("config.remoteIm.activateModeAlways")
      : wizard.activationMode === "always"
        ? t("config.remoteIm.activateModeAlways")
        : wizard.activationMode === "keyword"
          ? t("config.remoteIm.activateModeKeyword")
          : t("config.remoteIm.activateModeNever");
    if (from !== to) {
      changes.push({ label: t("config.remoteIm.activateMode"), from, to });
    }
    if (!isPrivate && wizard.activationMode === "keyword") {
      const fromKeywords = (contact.activationKeywords || []).join(", ");
      const toKeywords = parseActivationKeywords(wizard.activationKeywordsText).join(", ");
      if (fromKeywords !== toKeywords) {
        changes.push({
          label: t("config.remoteIm.activateKeywords"),
          from: fromKeywords || t("config.remoteIm.keywordEmpty"),
          to: toKeywords || t("config.remoteIm.keywordEmpty"),
        });
      }
    }
  }

  if (wizard.fields.responseStrategy) {
    const from = contactResponseStrategyLabel(contact);
    const to = isPrivate || wizard.responseStrategy === "always_reply"
      ? t("config.remoteIm.responseStrategyAlways")
      : t("config.remoteIm.responseStrategySmart");
    if (from !== to) {
      changes.push({ label: t("config.remoteIm.responseStrategy"), from, to });
    }
  }

  if (wizard.fields.communication) {
    const fromCommunication = !!(contact.allowReceive || contact.allowSend);
    if (fromCommunication !== wizard.allowCommunication) {
      changes.push({
        label: t("config.remoteIm.batchCommunicationLabel"),
        from: batchWizardEnabledLabel(fromCommunication),
        to: batchWizardEnabledLabel(wizard.allowCommunication),
      });
    }
    if (!!contact.allowSendFiles !== wizard.allowSendFiles) {
      changes.push({
        label: t("config.remoteIm.allowSendFiles"),
        from: batchWizardEnabledLabel(!!contact.allowSendFiles),
        to: batchWizardEnabledLabel(wizard.allowSendFiles),
      });
    }
  }

  if (wizard.fields.workspaceAccess) {
    const workspaces = contact.shellWorkspaces || [];
    if (workspaces.length > 0) {
      const currentAccess = Array.from(new Set(workspaces.map((workspace) => workspace.access)));
      if (currentAccess.some((access) => access !== wizard.workspaceAccess)) {
        changes.push({
          label: t("config.remoteIm.workspace"),
          from: currentAccess.map(workspaceAccessLabel).join(" / "),
          to: workspaceAccessLabel(wizard.workspaceAccess),
        });
      }
    }
  }

  if (wizard.fields.group) {
    const fromGroup = contactGroupLabelById(contactGroupIdOf(contact));
    const toGroup = contactGroupLabelById(wizard.targetGroupId);
    if (fromGroup !== toGroup) {
      changes.push({
        label: t("config.remoteIm.contactGroupLabel"),
        from: fromGroup,
        to: toGroup,
      });
    }
  }

  return changes;
}

const batchWizardPreviews = computed<BatchWizardPreview[]>(() => {
  if (!batchSettingsWizard.value) return [];
  return batchWizardSelectedContacts.value.map((contact) => ({
    contactId: contact.id,
    name: contactSafeDisplayName(contact),
    changes: batchWizardPreviewFor(contact),
  }));
});

const batchWizardChangedPreviews = computed(() => (
  batchWizardPreviews.value.filter((preview) => preview.changes.length > 0)
));

function syncBatchSettingsDialog() {
  const dialog = batchSettingsDialogRef.value;
  if (!dialog) return;
  if (batchSettingsWizard.value) {
    if (!dialog.open) dialog.showModal();
  } else if (dialog.open) {
    dialog.close();
  }
}

watch(batchSettingsWizard, syncBatchSettingsDialog);
watch(batchSettingsDialogRef, syncBatchSettingsDialog);

function openBatchSettingsWizard(defaultGroupKey: string) {
  const all = currentChannelContacts.value;
  const defaultScope = defaultGroupKey === "ungrouped"
    ? all.filter((contact) => !contactGroupIdOf(contact))
    : all.filter((contact) => contactGroupIdOf(contact) === defaultGroupKey);
  if (defaultScope.length === 0) return;
  batchSettingsWizard.value = {
    step: 1,
    fields: {
      agent: false,
      model: false,
      processingMode: false,
      activation: false,
      responseStrategy: false,
      communication: false,
      workspaceAccess: false,
      group: false,
    },
    agentId: "support",
    setPreferredModel: false,
    preferredApiConfigId: resolveAvailableModelId(),
    processingMode: "continuous",
    activationMode: "always",
    activationKeywordsText: "",
    responseStrategy: "always_reply",
    allowCommunication: true,
    allowSendFiles: false,
    workspaceAccess: "read_only",
    targetGroupId: "",
    // 第二步范围是渠道全部联系人，默认只选中进入时的分组，其余分组可自行勾选。
    selectedContactIds: defaultScope.map((contact) => contact.id),
    contactSearchQuery: "",
    contactModels: {},
    preparing: false,
    executing: false,
    error: "",
    result: null,
  };
}

function closeBatchSettingsWizard() {
  batchSettingsWizard.value = null;
}

function batchWizardToggleField(key: BatchWizardFieldKey, enabled: boolean) {
  const wizard = batchSettingsWizard.value;
  if (!wizard) return;
  wizard.fields[key] = enabled;
  if (key === "agent" && enabled && !wizard.agentId) {
    wizard.agentId = "support";
  }
  if (key === "model" && enabled && !wizard.preferredApiConfigId) {
    wizard.preferredApiConfigId = resolveAvailableModelId();
  }
  wizard.error = "";
}

function batchWizardToggleContact(contactId: string, selected: boolean) {
  const wizard = batchSettingsWizard.value;
  if (!wizard) return;
  const selectedIds = new Set(wizard.selectedContactIds);
  if (selected) selectedIds.add(contactId);
  else selectedIds.delete(contactId);
  wizard.selectedContactIds = Array.from(selectedIds);
}

function batchWizardToggleAllContacts(selected: boolean) {
  const wizard = batchSettingsWizard.value;
  if (!wizard) return;
  wizard.selectedContactIds = selected
    ? batchWizardScopedContacts.value.map((contact) => contact.id)
    : [];
}

function goToBatchWizardContactsStep() {
  const wizard = batchSettingsWizard.value;
  if (!wizard) return;
  if (!batchWizardHasFieldSelection(wizard)) {
    wizard.error = t("config.remoteIm.batchSelectAtLeastOne");
    return;
  }
  wizard.error = "";
  wizard.step = 2;
}

async function goToBatchWizardPreviewStep() {
  const wizard = batchSettingsWizard.value;
  if (!wizard || wizard.preparing) return;
  if (wizard.selectedContactIds.length === 0) {
    wizard.error = t("config.remoteIm.batchNoContactSelected");
    return;
  }
  wizard.preparing = true;
  wizard.error = "";
  try {
    if (wizard.fields.model) {
      const entries = await Promise.all(
        batchWizardSelectedContacts.value.map(async (contact) => (
          [contact.id, await fetchContactConversationModel(contact.id)] as const
        )),
      );
      wizard.contactModels = Object.fromEntries(entries);
    } else {
      wizard.contactModels = {};
    }
    wizard.step = 3;
  } finally {
    wizard.preparing = false;
  }
}

async function executeBatchSettings() {
  const wizard = batchSettingsWizard.value;
  if (!wizard || wizard.executing) return;
  const targets = batchWizardSelectedContacts.value;
  if (targets.length === 0) {
    wizard.error = t("config.remoteIm.batchNoContactSelected");
    return;
  }
  wizard.executing = true;
  wizard.error = "";
  try {
    const contactIds = targets.map((contact) => contact.id);
    let updatedContactCount = 0;
    let workspaceChangedContactCount = 0;
    let movedContactCount = 0;

    // 移动到分组是整批一次写入，字段设置走批量 patch，两者可同时勾选。
    const channelId = selectedChannelId.value;
    if (wizard.fields.group && channelId) {
      await invokeTauri("remote_im_set_contact_group", {
        input: { channelId, contactIds, groupId: wizard.targetGroupId || null },
      });
      movedContactCount = contactIds.length;
    }

    if (batchWizardHasPatchFieldSelection(wizard)) {
      const input: Record<string, unknown> = { contactIds };
      if (wizard.fields.agent) input.agentId = wizard.agentId;
      if (wizard.fields.processingMode) input.processingMode = wizard.processingMode;
      if (wizard.fields.activation) {
        input.activationMode = wizard.activationMode;
        input.activationKeywords = parseActivationKeywords(wizard.activationKeywordsText);
      }
      if (wizard.fields.responseStrategy) input.responseStrategy = wizard.responseStrategy;
      if (wizard.fields.communication) {
        input.allowCommunication = wizard.allowCommunication;
        input.allowSendFiles = wizard.allowSendFiles;
      }
      if (wizard.fields.workspaceAccess) input.workspaceAccess = wizard.workspaceAccess;

      const result = await invokeTauri<{
        updatedContactIds: string[];
        updatedWorkspaceContactCount: number;
      }>("remote_im_batch_patch_contact_settings", { input });
      updatedContactCount = result.updatedContactIds.length;
      workspaceChangedContactCount = result.updatedWorkspaceContactCount;
    }

    // 首选模型挂在各自会话上，联系人不存储该字段，只能按会话逐个写入。
    let modelUpdatedCount = 0;
    let modelSkippedCount = 0;
    if (wizard.fields.model) {
      for (const contact of targets) {
        const model = wizard.contactModels[contact.id];
        if (!model?.conversationExists || !model.conversationId) {
          modelSkippedCount += 1;
          continue;
        }
        try {
          await invokeTauri("conversation.preferredModel.set", {
            input: {
              conversationId: model.conversationId,
              preferredApiConfigId: wizard.preferredApiConfigId || null,
            },
          });
          modelUpdatedCount += 1;
        } catch (error) {
          modelSkippedCount += 1;
          console.warn("[联系人批量设置] 首选模型写入失败", contact.id, error);
        }
      }
    }

    await refreshContacts();
    wizard.result = {
      updatedContactCount,
      workspaceChangedContactCount,
      modelUpdatedCount,
      modelSkippedCount,
      movedContactCount,
    };
    wizard.step = 4;
    props.setStatusAction(
      movedContactCount > 0 && updatedContactCount === 0
        ? t("config.remoteIm.moveToGroupDone")
        : t("config.remoteIm.batchSettingsDone", { count: updatedContactCount }),
    );
  } catch (error) {
    wizard.error = String(error);
  } finally {
    wizard.executing = false;
  }
}

</script>

<style scoped>
.qq-details { container-type: inline-size; }
@container (max-width: 34rem) {
  .qq-details :deep(.pai-theme-page-head) { gap: 0.25rem; }
  .qq-details :deep(.pai-theme-page-head > :first-child button span) { display: none; }
  .qq-details :deep([role="tablist"]) { flex-wrap: nowrap; gap: 0; width: 100%; }
  .qq-details :deep([role="tab"]) { padding-inline: 0.25rem; flex-shrink: 1; min-width: 0; gap: 0.125rem; }
}
</style>
