<template>
  <aside class="h-chat-nav conversation-time-container flex h-full w-full shrink-0 flex-col">
    <div class="flex items-center gap-1 px-2 pb-0 pt-0">
      <div class="tabs tabs-border sidebar-tabs min-w-0 flex-1">
        <button
          v-for="option in conversationTabOptions"
          :key="option.value"
          type="button"
          class="tab px-2.5"
          :class="activeConversationTab === option.value ? 'tab-active' : ''"
          :aria-selected="activeConversationTab === option.value"
          @click="activeConversationTab = option.value"
        >
          {{ option.label }}
        </button>
      </div>
      <slot name="top-actions" />
    </div>
    <button
      v-if="activeConversationTab === 'local'"
      type="button"
      data-pai-theme-create
      class="btn btn-ghost btn-md mx-2 mb-1 mt-1.5 w-[calc(100%-1rem)] shrink-0 justify-start gap-2 px-2.5 text-left font-normal text-base-content/80 hover:text-base-content"
      :title="t('chat.newConversation')"
      @click="createConversationFromSidebar"
    >
      <AppIcon name="square-pen" class="h-4 w-4" />
      <span>{{ t("chat.newConversation") }}</span>
    </button>
    <button
      v-if="activeConversationTab === 'local'"
      type="button"
      data-pai-theme-create
      class="btn btn-ghost btn-md mx-2 mb-1 w-[calc(100%-1rem)] shrink-0 justify-start gap-2 px-2.5 text-left font-normal text-base-content/80 hover:text-base-content"
      :title="t('chat.conversationSearchPanel.openTitle')"
      @click="emit('openConversationSearch')"
    >
      <AppIcon name="search" class="h-4 w-4" />
      <span>{{ t("chat.searchHistory") }}</span>
    </button>
    <ChatConversationFloatingScroll
      ref="conversationFloatingScrollRef"
      class="flex-1 min-h-0 p-1 pai-fade-bottom"
    >
      <Transition :name="conversationTabTransitionName" mode="out-in" @after-enter="handleConversationTabTransitionSettled">
        <div :key="activeConversationTab" class="conversation-tab-panel">
          <PaiTimerSidebarPanel
            v-if="activeConversationTab === 'timer'"
            :conversation-items="items"
            :active-conversation-id="activeConversationId"
            :grouping="conversationGrouping"
            :persona-name-map="personaNameMap"
            :persona-avatar-url-map="personaAvatarUrlMap"
            :section-orders="conversationSectionOrders"
            @select="emit('select', $event)"
            @layout-change="scheduleConversationListScrollbarUpdate"
          />
          <template v-else>
            <!-- 1. 最近大区：本地与远程两个 tab 共用同一个超级区块。
                 窗口内一条都没有时区块照常渲染，只在列表位置给一行空态。 -->
            <div v-if="recentBlockVisible" class="super-section mb-1">
              <div class="conversation-section-heading mx-1 mt-1 mb-0.5 flex select-none items-center justify-between rounded px-1.5 py-0.5 text-sm text-base-content/60">
                <!-- 左边：折叠/展开按钮（只控制内容区开合） -->
                <button
                  type="button"
                  class="recent-super-toggle group flex items-center gap-1 min-w-0 rounded px-1 py-0.5 transition-colors hover:text-base-content/90"
                  :title="t('chat.recentConversations')"
                  @click="toggleRecentSuperSection"
                >
                  <span class="truncate">{{ t("chat.recentConversations") }}</span>
                  <AppIcon name="chevron-right"
                    class="h-3 w-3 shrink-0 ml-0.5 transition-transform duration-200 ease-out opacity-0 group-hover:opacity-60"
                    :class="recentSuperCollapsed ? '' : 'rotate-90'"
                  />
                </button>

                <div class="flex shrink-0 items-center">
                  <PaiConversationGroupingMenu v-model="conversationGrouping" />
                  <PaiDropdown
                    v-model="recentTimeFilterOpen"
                    teleport
                    :match-trigger-width="false"
                    panel-class="w-36 p-1"
                    placement="bottom"
                  >
                    <template #trigger="{ open, toggle: toggleTimeFilter }">
                      <button
                        type="button"
                        class="conversation-heading-action btn btn-ghost btn-md btn-square text-base-content/60 hover:text-base-content"
                        :title="currentRecentTimeLabel"
                        :aria-expanded="open"
                        @click.stop="toggleTimeFilter"
                      >
                        <AppIcon name="clock" class="h-4 w-4" />
                      </button>
                    </template>
                    <template #default="{ close: closeTimeFilter }">
                      <ul class="menu w-full p-0">
                        <li v-for="opt in recentTimeFilterOptions" :key="opt.value">
                          <button type="button" class="flex-nowrap" @click="selectRecentTimeFilter(opt.value, closeTimeFilter)">
                            <AppIcon name="clock" class="h-3.5 w-3.5 shrink-0" />
                            <span class="whitespace-nowrap">{{ opt.label }}</span>
                            <AppIcon name="check" v-if="recentTimeFilterHours === opt.value" class="ml-auto h-3.5 w-3.5 shrink-0 text-primary" />
                          </button>
                        </li>
                      </ul>
                    </template>
                  </PaiDropdown>
                </div>
              </div>

              <div class="super-section-shell" :class="{ 'is-collapsed': recentSuperCollapsed }">
                <div class="super-section-inner">
                  <template v-for="section in displayedRecentSections" :key="section.key">
                    <CollapsibleGroup
                    :ref="(el) => setConversationSectionElement(section.key, el)"
                      :title="section.title"
                      :model-value="isConversationSectionCollapsed(section.key)"
                      :icon="conversationSectionIcon(section)"
                      :avatar-url="conversationSectionAvatarUrl(section)"
                      :draggable="false"
                      @update:model-value="toggleConversationSection(section.key)"
                      @collapse-all="collapseAllConversationSections"
                      @after-enter="scheduleConversationListScrollbarUpdate"
                      @after-leave="scheduleConversationListScrollbarUpdate"
                    >
                      <template #actions>
                        <button
                          v-if="section.workspaceRootPath"
                          type="button"
                          class="btn btn-ghost btn-xs btn-square ml-auto shrink-0 text-base-content opacity-0 transition-opacity group-hover/section:opacity-100"
                          :title="t('chat.newConversation')"
                          @click.stop="createConversationInSection(section)"
                          @dblclick.stop
                        >
                          <AppIcon name="square-pen" class="h-3.5 w-3.5" />
                        </button>
                      </template>
                      <template v-if="activeConversationTab === 'local'">
                        <template v-for="(branchRow, rowIndex) in branchRowsOf(section)" :key="branchRowShellKey(section.key, branchRow)">
                          <div
                            class="conv-branch-shell"
                            :class="{ 'is-collapsed': isBranchRowCollapsed(section.key, branchRow) }"
                            :inert="isBranchRowCollapsed(section.key, branchRow) || undefined"
                          >
                            <div class="conv-branch-shell-inner">
                          <ChatConversationItem
                            :item="branchRow.item"
                            level="single"
                            :show-avatar="conversationGrouping === 'mixed'"
                            :avatar-visible="shouldShowRowAvatar(branchRowsOf(section), rowIndex)"
                            :show-summary-row="conversationGrouping === 'mixed'"
                            :streaming-summary-row="streamingSummaryRow"
                            :branch-depth="branchRow.depth"
                            :has-children="branchRow.hasChildren"
                            :branch-collapsed="isBranchCollapsed(branchRow.item.conversationId)"
                            :active-conversation-id="props.activeConversationId"
                            :user-alias="props.userAlias"
                            :user-avatar-url="props.userAvatarUrl"
                            :persona-name-map="props.personaNameMap"
                            :persona-avatar-url-map="props.personaAvatarUrlMap"
                            :pipeline-status-by-id="conversationStatusById"
                            :pending-approval="hasPendingApproval(branchRow.item)"
                            :show-source-badge="false"
                            :show-jump-to-section="true"
                            @select="(payload) => emit('select', payload)"
                            @rename="(payload) => emit('rename', payload)"
                            @archive-conversation="(conversationId) => emit('archiveConversation', conversationId)"
                            @export-conversation="(conversationId) => emit('exportConversation', conversationId)"
                            @branch-conversation="(conversationId) => emit('branchConversation', conversationId)"
                            @delete-conversation="(conversationId) => emit('deleteConversation', conversationId)"
                            @reveal-section="revealConversationSection(branchRow.item)"
                            @toggle-branch-collapse="toggleBranchCollapse"
                          />
                            </div>
                          </div>
                        </template>
                      </template>
                      <template v-else>
                        <ChatConversationItem
                          v-for="item in section.visibleItems"
                          :key="item.conversationId"
                          :item="item"
                          level="remote"
                          compact-indicator
                          :active-conversation-id="props.activeConversationId"
                          :user-alias="props.userAlias"
                          :user-avatar-url="props.userAvatarUrl"
                          :persona-name-map="props.personaNameMap"
                          :persona-avatar-url-map="props.personaAvatarUrlMap"
                          :pipeline-status-by-id="conversationStatusById"
                          :pending-approval="hasPendingApproval(item)"
                          :show-source-badge="false"
                          :show-jump-to-section="true"
                          @select="(payload) => emit('select', payload)"
                          @rename="(payload) => emit('rename', payload)"
                          @archive-conversation="(conversationId) => emit('archiveConversation', conversationId)"
                          @export-conversation="(conversationId) => emit('exportConversation', conversationId)"
                          @branch-conversation="(conversationId) => emit('branchConversation', conversationId)"
                          @delete-conversation="(conversationId) => emit('deleteConversation', conversationId)"
                          @reveal-section="revealConversationSection(item)"
                        />
                      </template>
                    </CollapsibleGroup>
                  </template>
                  <div
                    v-if="recentEmptyWithinWindowVisible"
                    class="px-3 py-3 text-center text-xs text-base-content/50"
                  >
                    {{ t("chat.recentEmptyWithinWindow") }}
                  </div>
                  <div
                    v-if="recentHiddenCount > 0 || recentExpandedCount > 0"
                    class="mx-1 mt-1 flex min-w-0 items-center gap-2 pb-1.5 pt-1.5"
                  >
                    <button
                      v-if="recentHiddenCount > 0"
                      type="button"
                      class="recent-expand-more group flex h-7.5 items-center gap-1.5 rounded-lg px-2.5 text-left text-xs text-base-content/50 transition-colors hover:bg-base-300/50 hover:text-base-content active:bg-base-300/80"
                      :title="t('chat.expandRecentConversations')"
                      @click.stop="loadMoreRecentConversations"
                    >
                      <AppIcon name="chevron-down" class="h-3.5 w-3.5 shrink-0" />
                      <span>{{ t("chat.expandRecentConversations") }}</span>
                    </button>
                    <button
                      v-if="recentExpandedCount > 0"
                      type="button"
                      class="ml-auto flex h-7.5 items-center gap-1.5 rounded-lg px-2.5 text-xs text-base-content/50 transition-colors hover:bg-base-300/50 hover:text-base-content active:bg-base-300/80"
                      :title="t('chat.collapseSection')"
                      @click.stop="collapseRecentConversations"
                    >
                      <AppIcon name="chevron-up" class="h-3.5 w-3.5" />
                      {{ t("chat.collapseSection") }}
                    </button>
                  </div>
                </div>
              </div>
            </div>

            <!-- 2. 远程 tab：IM 渠道 / ACP 工作目录 -->
            <template v-if="activeConversationTab === 'contact'">
              <template v-for="(section, sectionIndex) in displayedContactSections" :key="section.key">
                <div
                  v-if="contactSectionGroupLabel(section, sectionIndex)"
                  class="px-3 pt-3 pb-1 text-xs font-medium opacity-60"
                >
                  {{ contactSectionGroupLabel(section, sectionIndex) }}
                </div>
                <CollapsibleGroup
                  :ref="(el) => setConversationSectionElement(section.key, el)"
                  :title="section.title"
                  :model-value="isConversationSectionCollapsed(section.key)"
                  :icon="conversationSectionIcon(section)"
                  :avatar-url="conversationSectionAvatarUrl(section)"
                  :draggable="isConversationSectionDraggable(section)"
                  :drop-indicator="conversationSectionDragIndicator(section)"
                  @update:model-value="toggleConversationSection(section.key)"
                  @collapse-all="collapseAllConversationSections"
                  @after-enter="scheduleConversationListScrollbarUpdate"
                  @after-leave="scheduleConversationListScrollbarUpdate"
                  @dragstart="handleConversationSectionDragStart(section, $event)"
                  @dragover="handleConversationSectionDragOver(section, $event)"
                  @drop="handleConversationSectionDrop(section, $event)"
                  @dragend="handleConversationSectionDragEnd"
                >
                  <template v-for="item in section.visibleItems" :key="item.conversationId">
                    <ChatConversationItem
                      :item="item"
                      level="remote"
                      compact-indicator
                      :active-conversation-id="props.activeConversationId"
                      :user-alias="props.userAlias"
                      :user-avatar-url="props.userAvatarUrl"
                      :persona-name-map="props.personaNameMap"
                      :persona-avatar-url-map="props.personaAvatarUrlMap"
                      :pipeline-status-by-id="conversationStatusById"
                      :pending-approval="hasPendingApproval(item)"
                      :show-source-badge="false"
                      @select="(payload) => emit('select', payload)"
                      @rename="(payload) => emit('rename', payload)"
                      @archive-conversation="(conversationId) => emit('archiveConversation', conversationId)"
                      @export-conversation="(conversationId) => emit('exportConversation', conversationId)"
                      @delete-conversation="(conversationId) => emit('deleteConversation', conversationId)"
                    />
                  </template>
                  <div
                    v-if="section.hiddenItemCount > 0 || conversationSectionHasExtraItems(section.key)"
                    class="mx-1 flex min-w-0 items-center gap-2 pb-1.5 pt-0.5"
                  >
                    <button
                      v-if="section.hiddenItemCount > 0"
                      type="button"
                      class="group flex h-7.5 items-center gap-2 rounded-lg px-2.5 text-left text-xs text-base-content/50 transition-colors hover:bg-base-300/50 hover:text-base-content active:bg-base-300/80"
                      :title="t('chat.loadMore')"
                      @click.stop="loadMoreConversationsInSection(section.key)"
                    >
                      <span class="shrink-0" :style="conversationSectionLeadStyle"></span>
                      <span>{{ t("chat.loadMore") }}（{{ section.hiddenItemCount }}）</span>
                    </button>
                    <button
                      v-if="conversationSectionHasExtraItems(section.key)"
                      type="button"
                      class="flex flex-1 h-7.5 items-center rounded-lg px-2 text-xs text-base-content/50 transition-colors hover:bg-base-300/50 hover:text-base-content active:bg-base-300/80"
                      :title="t('chat.collapseSection')"
                      @click.stop="collapseConversationSection(section.key)"
                    >
                      {{ t("chat.collapseSection") }}
                    </button>
                  </div>
                </CollapsibleGroup>
              </template>
              <div
                v-if="displayedContactSections.length === 0 && displayedRecentSections.length === 0"
                class="px-3 py-4 text-center text-sm text-base-content/60"
              >
                {{ t("chat.conversationSearchEmpty") }}
              </div>
            </template>

            <!-- 3. 本地 tab：分类名大区 -->
            <div v-if="displayedCategorySections.length > 0" class="super-section">
              <div class="conversation-section-heading mx-1 mt-2 mb-0.5 flex select-none items-center justify-between rounded px-1.5 py-0.5 text-sm text-base-content/60">
                <!-- 左边：折叠/展开按钮（只控制内容区开合） -->
                <button
                  type="button"
                  class="group flex items-center gap-1 min-w-0 rounded px-1 py-0.5 transition-colors hover:text-base-content/90"
                  :title="conversationGroupingLabel"
                  @click="toggleCategorySuperSection"
                >
                  <span class="truncate">{{ conversationGroupingLabel }}</span>
                  <AppIcon name="chevron-right"
                    class="h-3 w-3 shrink-0 ml-0.5 transition-transform duration-200 ease-out opacity-0 group-hover:opacity-60"
                    :class="categorySuperCollapsed ? '' : 'rotate-90'"
                  />
                </button>

                <PaiConversationGroupingMenu v-model="conversationGrouping" />
              </div>

              <div class="super-section-shell" :class="{ 'is-collapsed': categorySuperCollapsed }">
                <div class="super-section-inner">
                  <template v-for="section in displayedCategorySections" :key="section.key">
                    <CollapsibleGroup
                    :ref="(el) => setConversationSectionElement(section.key, el)"
                      :title="section.title"
                      :model-value="isConversationSectionCollapsed(section.key)"
                      :icon="conversationSectionIcon(section)"
                      :avatar-url="conversationSectionAvatarUrl(section)"
                      :draggable="isConversationSectionDraggable(section)"
                      :drop-indicator="conversationSectionDragIndicator(section)"
                      @update:model-value="toggleConversationSection(section.key)"
                      @collapse-all="collapseAllConversationSections"
                      @after-enter="scheduleConversationListScrollbarUpdate"
                      @after-leave="scheduleConversationListScrollbarUpdate"
                      @dragstart="handleConversationSectionDragStart(section, $event)"
                      @dragover="handleConversationSectionDragOver(section, $event)"
                      @drop="handleConversationSectionDrop(section, $event)"
                      @dragend="handleConversationSectionDragEnd"
                    >
                      <template #actions>
                        <button
                          v-if="section.workspaceRootPath"
                          type="button"
                          class="btn btn-ghost btn-xs btn-square ml-auto shrink-0 text-base-content opacity-0 transition-opacity group-hover/section:opacity-100"
                          :title="t('chat.newConversation')"
                          @click.stop="createConversationInSection(section)"
                          @dblclick.stop
                        >
                          <AppIcon name="square-pen" class="h-3.5 w-3.5" />
                        </button>
                      </template>
                      <template v-for="(branchRow, rowIndex) in branchRowsOf(section)" :key="branchRowShellKey(section.key, branchRow)">
                        <div
                          class="conv-branch-shell"
                          :class="{ 'is-collapsed': isBranchRowCollapsed(section.key, branchRow) }"
                          :inert="isBranchRowCollapsed(section.key, branchRow) || undefined"
                        >
                          <div class="conv-branch-shell-inner">
                        <ChatConversationItem
                          :item="branchRow.item"
                          level="single"
                          :show-avatar="conversationGrouping === 'mixed'"
                          :avatar-visible="shouldShowRowAvatar(branchRowsOf(section), rowIndex)"
                          :show-summary-row="conversationGrouping === 'mixed'"
                          :streaming-summary-row="streamingSummaryRow"
                          :branch-depth="branchRow.depth"
                          :has-children="branchRow.hasChildren"
                          :branch-collapsed="isBranchCollapsed(branchRow.item.conversationId)"
                          :active-conversation-id="props.activeConversationId"
                          :user-alias="props.userAlias"
                          :user-avatar-url="props.userAvatarUrl"
                          :persona-name-map="props.personaNameMap"
                          :persona-avatar-url-map="props.personaAvatarUrlMap"
                          :pipeline-status-by-id="conversationStatusById"
                          :pending-approval="hasPendingApproval(branchRow.item)"
                          :show-source-badge="false"
                          @select="(payload) => emit('select', payload)"
                          @rename="(payload) => emit('rename', payload)"
                          @archive-conversation="(conversationId) => emit('archiveConversation', conversationId)"
                          @export-conversation="(conversationId) => emit('exportConversation', conversationId)"
                          @branch-conversation="(conversationId) => emit('branchConversation', conversationId)"
                          @delete-conversation="(conversationId) => emit('deleteConversation', conversationId)"
                          @reveal-section="revealConversationSection(branchRow.item)"
                          @toggle-branch-collapse="toggleBranchCollapse"
                        />
                          </div>
                        </div>
                      </template>
                      <div
                        v-if="section.hiddenItemCount > 0 || conversationSectionHasExtraItems(section.key)"
                        class="mx-1 flex min-w-0 items-center gap-2 pb-1.5 pt-0.5"
                      >
                        <button
                          v-if="section.hiddenItemCount > 0"
                          type="button"
                          class="group flex h-7.5 items-center gap-2 rounded-lg px-2.5 text-left text-xs text-base-content/50 transition-colors hover:bg-base-300/50 hover:text-base-content active:bg-base-300/80"
                          :title="t('chat.loadMore')"
                          @click.stop="loadMoreConversationsInSection(section.key)"
                        >
                          <span class="shrink-0" :style="conversationSectionLeadStyle"></span>
                          <span>{{ t("chat.loadMore") }}（{{ section.hiddenItemCount }}）</span>
                        </button>
                        <button
                          v-if="conversationSectionHasExtraItems(section.key)"
                          type="button"
                          class="flex flex-1 h-7.5 items-center rounded-lg px-2 text-xs text-base-content/50 transition-colors hover:bg-base-300/50 hover:text-base-content active:bg-base-300/80"
                          :title="t('chat.collapseSection')"
                          @click.stop="collapseConversationSection(section.key)"
                        >
                          {{ t("chat.collapseSection") }}
                        </button>
                      </div>
                    </CollapsibleGroup>
                  </template>
                </div>
              </div>
            </div>

            <!-- 空状态（本地 tab；远程 tab 的空状态在上面的渠道/ACP 区） -->
            <div
              v-if="activeConversationTab === 'local' && displayedRecentSections.length === 0 && displayedCategorySections.length === 0"
              class="px-3 py-4 text-center text-sm text-base-content/60"
            >
              {{ t("chat.conversationSearchEmpty") }}
            </div>
          </template>
        </div>
      </Transition>
    </ChatConversationFloatingScroll>
    <div class="h-nav-account shrink-0 px-2 py-2">
      <div class="flex items-center justify-between gap-2">
        <PaiDropdown
          v-model="settingsMenuOpen"
          teleport
          placement="top"
          :match-trigger-width="false"
          root-class="min-w-0"
          panel-class="relative w-[224px] overflow-visible! rounded-none! border-0! bg-transparent! p-0! shadow-none!"
        >
          <template #trigger="{ toggle }">
            <button
              type="button"
              class="btn btn-ghost btn-md gap-2 px-2.5 font-normal text-base-content/80 hover:text-base-content"
              :class="settingsMenuOpen ? 'bg-base-200 text-base-content' : ''"
              :title="t('common.settings')"
              data-onboarding-anchor="settings-entry"
              :aria-expanded="settingsMenuOpen"
              @click="toggle"
            >
              <AppIcon name="settings" class="h-4 w-4" />
              <span>{{ t("common.settings") }}</span>
            </button>
          </template>
          <template #default="{ close }">
            <!-- 一级菜单：独立一张小卡，顶部是本人身份，下面才是入口 -->
            <div class="w-[224px] shrink-0 rounded-box border border-base-300 bg-base-100 p-1 text-[13px] shadow-xl">
              <div class="flex items-center gap-2.5 px-1.5 py-1.5">
                <img
                  v-if="props.userAvatarUrl"
                  :src="props.userAvatarUrl"
                  :alt="settingsMenuUserLabel"
                  class="h-7 w-7 shrink-0 rounded-full object-cover"
                />
                <div
                  v-else
                  class="flex h-7 w-7 shrink-0 items-center justify-center rounded-full bg-base-300 text-xs text-base-content/70"
                >
                  {{ settingsMenuUserInitial }}
                </div>
                <span class="min-w-0 flex-1 truncate font-medium text-base-content">{{ settingsMenuUserLabel }}</span>
              </div>
              <div class="my-1 h-px bg-base-300"></div>
              <button
                type="button"
                class="flex h-8 w-full items-center gap-2 rounded-lg px-2 text-left text-base-content transition-colors hover:bg-base-200"
                data-settings-menu-open
                @click="handleSettingsMenuOpenSettings(close)"
              >
                <AppIcon name="settings" class="h-4 w-4 shrink-0 text-base-content/60" />
                <span class="truncate">{{ t("chat.settingsMenu.open") }}</span>
              </button>
              <button
                type="button"
                class="flex h-8 w-full items-center gap-2 rounded-lg px-2 text-left transition-colors hover:bg-base-200"
                :class="settingsMenuAppearanceOpen ? 'bg-base-200 text-base-content' : 'text-base-content/70'"
                data-settings-menu-appearance
                :aria-expanded="settingsMenuAppearanceOpen"
                @click="settingsMenuAppearanceOpen = !settingsMenuAppearanceOpen"
              >
                <AppIcon name="palette" class="h-4 w-4 shrink-0" />
                <span class="flex-1 truncate">{{ t("chat.settingsMenu.appearance") }}</span>
                <AppIcon name="chevron-right" class="h-3.5 w-3.5 shrink-0 text-base-content/40" />
              </button>
              <button
                type="button"
                class="flex h-8 w-full items-center gap-2 rounded-lg px-2 text-left text-base-content/70 transition-colors hover:bg-base-200 hover:text-base-content"
                data-settings-menu-usage
                @click="handleSettingsMenuOpenUsage(close)"
              >
                <AppIcon name="gantt-chart" class="h-4 w-4 shrink-0 text-base-content/60" />
                <span class="shrink-0">{{ t("config.tabs.welcome") }}</span>
                <span class="min-w-0 flex-1 truncate text-right text-[11px] tabular-nums text-base-content/45">{{ settingsMenuTodayUsageLabel }}</span>
              </button>
              <button
                type="button"
                class="flex h-8 w-full items-center gap-2 rounded-lg px-2 text-left text-base-content/70 transition-colors hover:bg-base-200 hover:text-base-content"
                data-settings-menu-check-update
                @click="handleSettingsMenuOpenAbout(close)"
              >
                <AppIcon name="refresh-cw" class="h-4 w-4 shrink-0 text-base-content/60" />
                <span class="shrink-0">{{ t("about.checkUpdate") }}</span>
                <span class="min-w-0 flex-1 truncate text-right text-[11px] tabular-nums text-base-content/45">{{ settingsMenuVersionLabel }}</span>
              </button>
            </div>

            <!-- 二级菜单：绝对定位浮在一级菜单右侧，避免撑宽 PopoverContent 导致一级菜单/头像跳动 -->
            <Transition name="settings-appearance-pop">
            <div
              v-if="settingsMenuAppearanceOpen"
              class="settings-menu-appearance-panel absolute bottom-0 left-[calc(100%+0.5rem)] flex w-[300px] min-w-0 flex-col overflow-hidden rounded-box border border-base-300 bg-base-100 text-[13px] shadow-xl"
              data-settings-menu-appearance-panel
            >
              <OverlayScrollArea
                scroller-class="max-h-[min(26rem,calc(var(--reka-popover-content-available-height,_32rem)_-_5rem))] p-1"
              >
                <div class="px-2 pb-0.5 pt-1.5 text-[11px] text-base-content/50">{{ t("appearance.chatBubble") }}</div>
                <label class="flex h-8 cursor-pointer items-center justify-between gap-3 rounded-lg px-2 hover:bg-base-200">
                  <span>{{ t("appearance.chatBubbleBackground") }}</span>
                  <input
                    :checked="assistantBubbleBackgroundEnabled"
                    type="checkbox"
                    class="toggle toggle-sm"
                    @change="setAssistantBubbleBackgroundEnabled(($event.target as HTMLInputElement).checked)"
                  />
                </label>
                <label class="flex h-8 cursor-pointer items-center justify-between gap-3 rounded-lg px-2 hover:bg-base-200">
                  <span>{{ t("appearance.chatBubbleFullTime") }}</span>
                  <input
                    :checked="chatTimeDisplayMode === 'absolute'"
                    type="checkbox"
                    class="toggle toggle-sm"
                    @change="setChatTimeDisplayMode(($event.target as HTMLInputElement).checked ? 'absolute' : 'relative')"
                  />
                </label>
                <div class="flex flex-col items-stretch gap-1 rounded-lg px-2 py-1">
                  <span class="text-[11px] text-base-content/50">{{ t("appearance.webviewZoom") }}</span>
                  <PaiSegmentedControl
                    :model-value="webviewZoomPercent"
                    :options="webviewZoomOptions"
                    size="xs"
                    :full-width="true"
                    class="w-full"
                    @change="setWebviewZoomPercent"
                  />
                </div>
                <div class="flex flex-col items-stretch gap-1 rounded-lg px-2 py-1">
                  <span class="text-[11px] text-base-content/50">{{ t("appearance.chatBubbleMarkdownLayout") }}</span>
                  <PaiSegmentedControl
                    :model-value="markdownLayout"
                    :options="markdownLayoutOptions"
                    size="xs"
                    :full-width="true"
                    class="w-full"
                    @change="setChatMarkdownLayout"
                  />
                </div>
                <div class="px-2 pb-0.5 pt-1.5 text-[11px] text-base-content/50">{{ t("appearance.inputPanel") }}</div>
                <label class="flex h-8 cursor-pointer items-center justify-between gap-3 rounded-lg px-2 hover:bg-base-200">
                  <span>{{ t("appearance.inputPanelIdeBridgeFileTags") }}</span>
                  <input
                    :checked="ideBridgeFileTagsEnabled"
                    type="checkbox"
                    class="toggle toggle-sm"
                    @change="setIdeBridgeFileTagsEnabled(($event.target as HTMLInputElement).checked)"
                  />
                </label>
                <div class="px-2 pb-0.5 pt-1.5 text-[11px] text-base-content/50">{{ t("appearance.fileReader") }}</div>
                <label class="flex h-8 cursor-pointer items-center justify-between gap-3 rounded-lg px-2 hover:bg-base-200">
                  <span>{{ t("appearance.fileReaderLineWrap") }}</span>
                  <input
                    :checked="fileReaderLineWrapEnabled"
                    type="checkbox"
                    class="toggle toggle-sm"
                    @change="setFileReaderLineWrapEnabled(($event.target as HTMLInputElement).checked)"
                  />
                </label>
              </OverlayScrollArea>
              <div class="border-t border-base-300 p-1">
                <button
                  type="button"
                  class="flex h-7 w-full items-center gap-2 rounded-lg px-2 text-left text-xs text-base-content/70 transition-colors hover:bg-base-200 hover:text-base-content"
                  data-settings-menu-open-appearance
                  @click="handleSettingsMenuOpenAppearance(close)"
                >
                  <AppIcon name="settings" class="h-3.5 w-3.5 shrink-0 text-base-content/50" />
                  <span class="truncate">{{ t("chat.settingsMenu.openAppearanceSettings") }}</span>
                  <AppIcon name="chevron-right" class="ml-auto h-3.5 w-3.5 shrink-0 text-base-content/40" />
                </button>
              </div>
            </div>
            </Transition>
          </template>
        </PaiDropdown>
        <div class="flex items-center gap-1">
          <button
            type="button"
            class="btn btn-ghost btn-md btn-square"
            :title="themeToggleTitle"
            @click="cycleThemeMode"
          >
            <AppIcon name="sun-moon" v-if="themeMode === 'auto'" class="h-4 w-4" />
            <AppIcon name="sun" v-else-if="themeMode === 'light'" class="h-4 w-4" />
            <AppIcon name="moon" v-else class="h-4 w-4" />
          </button>
          <button
            v-for="item in systemNotificationItems"
            :key="`system-notification-${item.conversationId}`"
            type="button"
            class="btn btn-ghost btn-md btn-square"
            :class="isActiveSystemNotificationConversation(item)
              ? 'bg-base-100 text-base-content'
              : 'text-base-content/55'"
            :title="conversationDisplayTitle(item)"
            @click="selectSystemNotificationConversation(item)"
          >
            <AppIcon name="bell" class="h-4 w-4" />
          </button>
          <button
            type="button"
            class="btn btn-ghost btn-md btn-square"
            :title="t('chat.batchArchive.title')"
            @click="openBatchArchiveCard"
          >
            <AppIcon name="archive" class="h-4 w-4" />
          </button>
        </div>
      </div>
    </div>
    <DialogRoot :open="batchArchiveCardOpen" @update:open="handleBatchArchiveOpenChange">
      <DialogPortal>
        <DialogOverlay class="fixed inset-0 z-[70] bg-neutral/40 backdrop-blur-[1px]" />
        <DialogContent
          class="fixed left-1/2 top-1/2 z-[80] flex h-[min(88vh,44rem)] w-[min(94vw,64rem)] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-box border border-base-300 bg-base-100 text-base-content shadow-2xl outline-none"
        >
          <DialogTitle class="sr-only">{{ t("chat.batchArchive.title") }}</DialogTitle>
          <DialogDescription class="sr-only">{{ t("chat.batchArchive.description") }}</DialogDescription>
          <div class="flex shrink-0 items-center justify-between gap-3 border-b border-base-300 px-5 py-4">
            <h3 class="text-base font-semibold">{{ t("chat.batchArchive.title") }}</h3>
          </div>
          <div class="flex min-h-0 flex-1 flex-col gap-4 overflow-hidden bg-base-200/35 px-5 py-4">
            <section class="shrink-0 space-y-3">
              <div class="text-sm font-semibold">{{ t("chat.batchArchive.conditionTitle") }}</div>
              <div class="grid gap-4 md:grid-cols-[minmax(0,1fr)_minmax(0,1.8fr)]">
                <div class="space-y-1.5">
                  <label class="block text-sm font-medium" for="batch-archive-days">
                    {{ t("chat.batchArchive.daysLabel") }}
                  </label>
                  <div class="flex items-center gap-2">
                    <NumberFieldRoot
                      v-model="batchArchiveDays"
                      :min="1"
                      :step="1"
                      :format-options="{ useGrouping: false }"
                      class="join"
                    >
                      <NumberFieldDecrement
                        class="btn btn-ghost btn-md join-item btn-square"
                        :aria-label="t('chat.batchArchive.decreaseDays')"
                      >
                        <AppIcon name="minus" class="size-4" />
                      </NumberFieldDecrement>
                      <NumberFieldInput
                        id="batch-archive-days"
                        class="input input-bordered input-sm join-item h-8 w-20 text-center tabular-nums"
                      />
                      <NumberFieldIncrement
                        class="btn btn-ghost btn-md join-item btn-square"
                        :aria-label="t('chat.batchArchive.increaseDays')"
                      >
                        <AppIcon name="plus" class="size-4" />
                      </NumberFieldIncrement>
                    </NumberFieldRoot>
                    <span class="text-sm text-base-content/70">{{ t("chat.batchArchive.daysSuffix") }}</span>
                  </div>
                </div>
                <div class="space-y-1.5">
                  <label class="block text-sm font-medium" for="batch-archive-model">
                    {{ t("chat.batchArchive.modelLabel") }}
                  </label>
                  <ApiConfigPicker
                    id="batch-archive-model"
                    v-model="batchArchiveSelectedModelId"
                    :api-providers="apiProviders"
                  />
                </div>
              </div>
              <div class="flex items-start gap-3 px-1 py-1">
                <CheckboxRoot
                  id="batch-archive-keep-one"
                  v-model="batchArchiveKeepOnePerWorkspace"
                  class="checkbox checkbox-sm mt-0.5"
                />
                <label for="batch-archive-keep-one" class="min-w-0 flex-1 cursor-pointer select-none space-y-1 text-sm">
                  <span class="block font-medium leading-5">{{ t("chat.batchArchive.keepOnePerWorkspace") }}</span>
                  <span class="block text-xs leading-5 text-base-content/65">{{ t("chat.batchArchive.keepOnePerWorkspaceHint") }}</span>
                </label>
              </div>
            </section>

            <section v-if="batchArchiveCardOpen" class="flex min-h-0 flex-1 flex-col">
              <div class="flex items-center justify-between gap-3">
                <div class="text-sm font-semibold">
                  {{ t("chat.batchArchive.previewTitle", { count: batchArchiveCandidateConversations.length }) }}
                </div>
              </div>
              <div v-if="batchArchiveCandidateConversations.length === 0" class="mt-3 px-1 py-4 text-sm text-base-content/60">
                {{ t("chat.batchArchive.empty") }}
              </div>
              <div v-else class="mt-3 min-h-0 flex-1 overflow-hidden rounded-box border border-base-300 bg-base-100">
                <OverlayScrollArea class="h-full" scroller-class="h-full">
                  <div class="divide-y divide-base-200/70">
                    <article
                      v-for="item in batchArchiveCandidateConversations"
                      :key="item.conversationId"
                      class="flex items-center gap-3 px-3 py-2 transition-colors hover:bg-base-200/50"
                    >
                      <CheckboxRoot
                        :model-value="isBatchArchiveConversationSelected(item)"
                        class="checkbox checkbox-sm shrink-0"
                        :aria-label="conversationDisplayTitle(item)"
                        @update:model-value="(value) => toggleBatchArchiveConversation(item, value === true)"
                      />
                      <AppIcon name="archive" class="size-4 shrink-0 text-base-content/55" />
                      <div class="min-w-0 flex-1">
                        <div class="truncate text-sm font-medium">{{ conversationDisplayTitle(item) }}</div>
                      </div>
                      <div class="badge badge-sm max-w-28 shrink-0 truncate border-0 bg-base-200 text-base-content/70">
                        {{ conversationWorkspaceLabel(item) }}
                      </div>
                      <div class="w-24 shrink-0 text-right text-xs text-base-content/65">
                        {{ t("chat.batchArchive.olderThanDays", { count: conversationAgeDays(item) }) }}
                      </div>
                      <div class="w-12 shrink-0 text-right text-xs text-base-content/60">
                        {{ formatConversationTime(item.updatedAt) }}
                      </div>
                    </article>
                  </div>
                </OverlayScrollArea>
              </div>
            </section>
          </div>
          <div class="flex shrink-0 items-center justify-between gap-3 border-t border-base-300 px-5 py-4">
            <div class="flex items-center gap-2">
              <button type="button" class="btn btn-ghost btn-md" :disabled="batchArchiveCandidateConversations.length === 0" @click="selectAllBatchArchiveCandidates">
                {{ t("chat.batchArchive.selectAll") }}
              </button>
              <button type="button" class="btn btn-ghost btn-md" :disabled="batchArchiveSelectedConversationIds.size === 0" @click="clearBatchArchiveSelection">
                {{ t("chat.batchArchive.selectNone") }}
              </button>
              <span class="text-xs text-base-content/60">
                {{ t("chat.batchArchive.selectedCount", { count: batchArchiveSelectedConversationIds.size }) }}
              </span>
            </div>
            <div class="flex items-center gap-2">
              <button type="button" class="btn btn-ghost btn-md" @click="closeBatchArchiveCard">
                {{ t("common.cancel") }}
              </button>
              <button
                type="button"
                class="btn btn-primary btn-md"
                :disabled="batchArchiveStartDisabled"
                @click="submitBatchArchive"
              >
                <AppLoading v-if="batchArchiveSubmitting" size="xs" />
                {{ t("chat.batchArchive.startArchive") }}
              </button>
            </div>
          </div>
        </DialogContent>
      </DialogPortal>
    </DialogRoot>
  </aside>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import {
  CheckboxRoot,
  DialogContent,
  DialogDescription,
  DialogOverlay,
  DialogPortal,
  DialogRoot,
  DialogTitle,
  NumberFieldDecrement,
  NumberFieldIncrement,
  NumberFieldInput,
  NumberFieldRoot,
} from "reka-ui";
import { buildSelectionApiConfigs } from "../../config/utils/api-config-selection-tree";
import AppIcon from "../../shared/components/AppIcon.vue";
import AppLoading from "../../shared/components/AppLoading.vue";
import OverlayScrollArea from "../../shared/components/OverlayScrollArea.vue";
import PaiConversationGroupingMenu from "./PaiConversationGroupingMenu.vue";
import CollapsibleGroup from "./CollapsibleGroup.vue";
import ChatConversationItem from "./ChatConversationItem.vue";
import type { ApiConfigItem, ApiProviderConfigItem, ChatConversationOverviewItem } from "../../../types/app";
import { invokeTauri } from "../../../services/tauri-api";
import { usePipelineStatus } from "../../shell/composables/use-pipeline-status";
import { useAppTheme } from "../../shell/composables/use-app-theme";
import ApiConfigPicker from "../../config/components/ApiConfigPicker.vue";
import { formatConversationListTime } from "../utils/conversation-time";
import {
  conversationLastUsedMs,
} from "../utils/conversation-aggregation";
import {
  applyConversationSectionOrder,
  buildAcpConversationSections,
  buildCategoryConversationSections,
  buildRecentConversationSections,
  buildRemoteConversationSections,
  canonicalWorkspaceRootForComparison,
  CURRENT_PROJECT_SECTION_KEY,
  flattenConversationBranchItems,
  activeBranchAncestorIds as activeBranchAncestorIdsOf,
  hiddenBranchRowIndexes,
  normalizeConversationGroupingPreference,
  RECENT_CANDIDATE_KINDS,
  recentCandidateItemsForTab,
  recentLoadMoreCount,
  recentLoadMoreSectionKey,
  recentWhitelistItemsForTab,
  setRecentLoadMoreCount,
  RECENT_CONVERSATION_SECTION_KEY,
  workspaceNameFromPath,
  type ConversationBranchRow,
  type ConversationSection,
  type ConversationSectionGrouping,
  type ConversationSectionOrderState,
  type ConversationSidebarTab,
} from "../utils/conversation-sections";
import { conversationNeedsRecentAttention } from "../utils/conversation-item-display";
import { resolveConversationDisplayTitle } from "../utils/conversation-title";
import ChatConversationFloatingScroll from "./ChatConversationFloatingScroll.vue";
import PaiTimerSidebarPanel from "./PaiTimerSidebarPanel.vue";
import PaiDropdown from "../../shared/components/PaiDropdown.vue";
import PaiSegmentedControl from "../../shared/components/PaiSegmentedControl.vue";
import { useChatComposerAppearance } from "../../shell/composables/use-chat-composer-appearance";
import { useChatMessageAppearance, type ChatMarkdownLayout } from "../../shell/composables/use-chat-message-appearance";
import {
  WEBVIEW_ZOOM_PERCENT_OPTIONS,
  useWebviewZoom,
  type WebviewZoomPercent,
} from "../../shell/composables/use-webview-zoom";
import { useFileReaderAppearance } from "../../shell/composables/use-file-reader-appearance";
import { openConfigTab } from "../../config/utils/config-navigation";
import { formatTokens } from "../../shared/utils/format-tokens";

type DisplayConversationSection = ConversationSection & {
  visibleItems: ChatConversationOverviewItem[];
  branchRows?: ConversationBranchRow[];
  visibleCount: number;
  hiddenItemCount: number;
  totalItemCount: number;
};
type BatchArchiveConversationsOutput = {
  success: boolean;
  acceptedConversationIds: string[];
  skipped: Array<{ conversationId: string; reason: string }>;
  activeConversationId?: string;
};

const CONVERSATION_SECTION_UNUSED_DAYS = 7;
const CONVERSATION_SECTION_MIN_VISIBLE = 5;
const CONVERSATION_SECTION_LOAD_MORE_STEP = 10;
const RECENT_CONVERSATION_LOAD_MORE_STEP = 5;
const CONVERSATION_SECTION_RESET_DELAY_MS = 30_000;
const CONVERSATION_GROUPING_STORAGE_KEY = "easy-call.chat.conversation-grouping.v1";
const LEGACY_COMPACT_VIEW_STORAGE_KEY = "easy-call.chat.conversation-compact-view.v1";

/** 读分组依据偏好：优先新键；旧值 mixed/workspace/读坏 归一到 project，persona 归一到 agent */
function readConversationGroupingPreference(): ConversationSectionGrouping {
  if (typeof window === "undefined") return "project";
  try {
    const stored = window.localStorage.getItem(CONVERSATION_GROUPING_STORAGE_KEY);
    const legacyCompact = window.localStorage.getItem(LEGACY_COMPACT_VIEW_STORAGE_KEY);
    return normalizeConversationGroupingPreference(stored, legacyCompact);
  } catch {
    // 存储不可用（如隐私模式）时用默认值
  }
  return "project";
}

const props = defineProps<{
  items: ChatConversationOverviewItem[];
  activeConversationId: string;
  userAlias: string;
  userAvatarUrl: string;
  personaNameMap: Record<string, string>;
  personaAvatarUrlMap: Record<string, string>;
  activeTab: ConversationSidebarTab;
  chatModelOptions: ApiConfigItem[];
  /** 模型选择器的嵌套配置 */
  apiProviders: ApiProviderConfigItem[];
  toolReviewApiConfigId?: string;
  currentWorkspaceRootPath?: string;
  /** 当前有待审批工具请求的会话集合：用于指示位点灯 */
  pendingApprovalConversationIds?: Set<string>;
}>();

const emit = defineEmits<{
  (e: "select", payload: { conversationId: string; kind?: "local_unarchived" | "remote_im_contact" | "acp_session"; remoteContactId?: string }): void;
  (e: "rename", payload: { conversationId: string; title: string }): void;
  (e: "archiveConversation", conversationId: string): void;
  (e: "exportConversation", conversationId: string): void;
  (e: "branchConversation", conversationId: string): void;
  (e: "deleteConversation", conversationId: string): void;
  (e: "update:activeTab", value: ConversationSidebarTab): void;
  (e: "batchArchiveCompleted", payload: { archivedConversationIds: string[]; activeConversationId?: string }): void;
  (e: "openSettings"): void;
  (e: "openConversationSearch"): void;
}>();

const { t, locale } = useI18n();
const { themeMode, setThemeMode } = useAppTheme();

/**
 * 侧栏底部的主题按钮：三态循环，自动 → 明 → 暗 → 自动。
 * 只在明暗之间翻的话，自动档永远没有入口，等于白做。
 */
const THEME_MODE_CYCLE = ["auto", "light", "dark"] as const;
const themeToggleTitle = computed(() => {
  if (themeMode.value === "auto") return t("appearance.displayMode.auto");
  return themeMode.value === "dark" ? t("appearance.displayMode.dark") : t("appearance.displayMode.light");
});

function cycleThemeMode() {
  const index = THEME_MODE_CYCLE.indexOf(themeMode.value as (typeof THEME_MODE_CYCLE)[number]);
  const next = THEME_MODE_CYCLE[(index + 1) % THEME_MODE_CYCLE.length];
  setThemeMode(next);
}

/* ==================== 设置按钮二级菜单 ==================== */
const settingsMenuOpen = ref(false);
/** 外观二级面板只在点了「外观」之后展开；每次重开菜单都回到收起态 */
const settingsMenuAppearanceOpen = ref(false);

watch(settingsMenuOpen, (open) => {
  if (open) void loadSettingsMenuMeta();
  else settingsMenuAppearanceOpen.value = false;
});

/** 头部身份：与聊天里用户气泡同一份昵称与头像，没有头像时用昵称首字兜底 */
const settingsMenuUserLabel = computed(() => String(props.userAlias || "").trim() || t("archives.roleUser"));
const settingsMenuUserInitial = computed(() => settingsMenuUserLabel.value.slice(0, 1).toUpperCase());

const settingsMenuVersion = ref("");
const settingsMenuTodayTokens = ref<number | null>(null);
const settingsMenuVersionLabel = computed(() => (settingsMenuVersion.value ? `v${settingsMenuVersion.value}` : ""));
const settingsMenuTodayUsageLabel = computed(() =>
  settingsMenuTodayTokens.value === null
    ? ""
    : t("chat.settingsMenu.todayUsage", { tokens: formatTokens(settingsMenuTodayTokens.value) }),
);

let settingsMenuMetaLoading = false;
type SettingsMenuTrailView = { totals?: { totalTokens?: number } };

/** 版本号与今日用量都是菜单里的附属信息：取不到就留空，不让菜单出现假数字。 */
async function loadSettingsMenuMeta() {
  if (settingsMenuMetaLoading) return;
  settingsMenuMetaLoading = true;
  try {
    const [version, trail] = await Promise.all([
      settingsMenuVersion.value
        ? Promise.resolve(settingsMenuVersion.value)
        : invokeTauri<string>("get_app_version"),
      invokeTauri<SettingsMenuTrailView>("get_usage_trail", { input: { view: "today" } }),
    ]);
    settingsMenuVersion.value = String(version || "").trim();
    const tokens = Number(trail?.totals?.totalTokens || 0);
    settingsMenuTodayTokens.value = Number.isFinite(tokens) ? tokens : null;
  } catch {
    // 降级：两项附属信息留空，菜单本身照常可用
  } finally {
    settingsMenuMetaLoading = false;
  }
}

function handleSettingsMenuOpenSettings(close: () => void) {
  close();
  emit("openSettings");
}

function handleSettingsMenuOpenAppearance(close: () => void) {
  close();
  void openConfigTab("appearance");
}

function handleSettingsMenuOpenUsage(close: () => void) {
  close();
  void openConfigTab("welcome");
}

function handleSettingsMenuOpenAbout(close: () => void) {
  close();
  void openConfigTab("about");
}

const { ideBridgeFileTagsEnabled, setIdeBridgeFileTagsEnabled } = useChatComposerAppearance();
const {
  assistantBubbleBackgroundEnabled,
  chatTimeDisplayMode,
  markdownLayout,
  setAssistantBubbleBackgroundEnabled,
  setChatTimeDisplayMode,
  setChatMarkdownLayout,
} = useChatMessageAppearance();
/** 「界面缩放」就是全局字体大小设置的第二个入口，改这里等于改设置页那一项。 */
const { webviewZoomPercent, setWebviewZoomPercent } = useWebviewZoom();
const webviewZoomOptions = computed<Array<{ value: WebviewZoomPercent; label: string }>>(() =>
  WEBVIEW_ZOOM_PERCENT_OPTIONS.map((percent) => ({ value: percent, label: `${percent}%` })),
);
const markdownLayoutOptions = computed<Array<{ value: ChatMarkdownLayout; label: string }>>(() => [
  { value: "compact", label: t("appearance.markdownLayoutCompact") },
  { value: "comfortable", label: t("appearance.markdownLayoutComfortable") },
  { value: "relaxed", label: t("appearance.markdownLayoutRelaxed") },
]);
const { fileReaderLineWrapEnabled, setFileReaderLineWrapEnabled } = useFileReaderAppearance();

const conversationGrouping = ref<ConversationSectionGrouping>(readConversationGroupingPreference());
/** 综合分组走双行富卡片，项目与智能体走单行 */
const isSimpleConversationRows = computed(() => conversationGrouping.value !== "mixed");
/** 综合 / 智能体分组下，运行中的会话也要保持双行；异常状态则在所有分组下都双行 */
const streamingSummaryRow = computed(() => conversationGrouping.value !== "project");
/** 智能体分组依据：置顶会话留在所属智能体分组内并排最前 */
const isPersonaGrouping = computed(() => conversationGrouping.value === "agent");

const conversationGroupingLabel = computed(() => {
  switch (conversationGrouping.value) {
    case "mixed": return t("chat.groupingByMixed");
    case "project": return t("chat.groupingByWorkspace");
    case "agent": return t("chat.groupingByPersona");
  }
});

const RECENT_TIME_FILTER_KEY = "easy-call.chat.recent-time-filter.v1";
const recentTimeFilterOpen = ref(false);
const recentTimeFilterHours = ref<number>(readRecentTimeFilterPreference());
const RECENT_TIME_FILTER_HOUR_OPTIONS = [12, 24, 48, 72] as const;
const recentTimeFilterOptions = computed(() =>
  RECENT_TIME_FILTER_HOUR_OPTIONS.map((value) => ({
    value,
    label: t("chat.recentWithinHours", { count: value }),
  })),
);
const currentRecentTimeLabel = computed(() => {
  const found = recentTimeFilterOptions.value.find((o) => o.value === recentTimeFilterHours.value);
  return found ? found.label : t("chat.recentWithinHours", { count: 24 });
});

function readRecentTimeFilterPreference(): number {
  if (typeof window === "undefined") return 24;
  try {
    const val = window.localStorage.getItem(RECENT_TIME_FILTER_KEY);
    const n = Number(val);
    if ([12, 24, 48, 72].includes(n)) return n;
  } catch {}
  return 24;
}

function selectRecentTimeFilter(hours: number, close?: () => void) {
  recentTimeFilterHours.value = hours;
  try {
    window.localStorage.setItem(RECENT_TIME_FILTER_KEY, String(hours));
  } catch {}
  // 切换时间窗口时重置“加载更多”，避免旧计数与新过滤结果不匹配。
  // 两个 tab 的记账各归各的键，窗口变了就一起清零，免得切回来还是旧数。
  let resetCounts = setRecentLoadMoreCount(conversationSectionLoadMoreCounts.value, "local", 0);
  resetCounts = setRecentLoadMoreCount(resetCounts, "contact", 0);
  conversationSectionLoadMoreCounts.value = resetCounts;
  scheduleConversationListScrollbarUpdate();
  close?.();
}

const RECENT_SUPER_COLLAPSED_KEY = "easy-call.chat.sidebar.recent-super-collapsed";
const CATEGORY_SUPER_COLLAPSED_KEY = "easy-call.chat.sidebar.category-super-collapsed";

function readSuperSectionCollapsed(key: string, defaultValue = false): boolean {
  if (typeof window === "undefined") return defaultValue;
  try {
    const val = window.localStorage.getItem(key);
    if (val !== null) return val === "true";
  } catch {}
  return defaultValue;
}

const isRecentSuperSectionCollapsed = ref(readSuperSectionCollapsed(RECENT_SUPER_COLLAPSED_KEY, false));
const isCategorySuperSectionCollapsed = ref(readSuperSectionCollapsed(CATEGORY_SUPER_COLLAPSED_KEY, false));

const recentSuperCollapsed = computed(() => isRecentSuperSectionCollapsed.value);
const categorySuperCollapsed = computed(() => isCategorySuperSectionCollapsed.value);

function writeSuperSectionCollapsed(key: string, collapsed: boolean) {
  try {
    window.localStorage.setItem(key, String(collapsed));
  } catch {}
}

function toggleRecentSuperSection() {
  isRecentSuperSectionCollapsed.value = !isRecentSuperSectionCollapsed.value;
  writeSuperSectionCollapsed(RECENT_SUPER_COLLAPSED_KEY, isRecentSuperSectionCollapsed.value);
  scheduleConversationListScrollbarUpdate();
}

function toggleCategorySuperSection() {
  isCategorySuperSectionCollapsed.value = !isCategorySuperSectionCollapsed.value;
  writeSuperSectionCollapsed(CATEGORY_SUPER_COLLAPSED_KEY, isCategorySuperSectionCollapsed.value);
  scheduleConversationListScrollbarUpdate();
}

const batchArchiveCardOpen = ref(false);

function handleBatchArchiveOpenChange(open: boolean) {
  if (!open) closeBatchArchiveCard();
}

const batchArchiveDays = ref<number | undefined>(30);
const batchArchiveKeepOnePerWorkspace = ref(true);
const batchArchiveSelectedModelId = ref("");
const batchArchiveSelectedConversationIds = ref<Set<string>>(new Set());
const batchArchiveSubmitting = ref(false);
const conversationFloatingScrollRef = ref<InstanceType<typeof ChatConversationFloatingScroll> | null>(null);
const collapsedConversationSectionKeys = ref<Record<string, boolean>>({});
const conversationSectionOrders = ref<ConversationSectionOrderState>({ local: [], contact: [] });
const draggingConversationSectionKey = ref("");
const dragOverConversationSectionKey = ref("");
const dragOverConversationSectionPlacement = ref<"before" | "after">("before");
const savingConversationSectionOrder = ref(false);
const conversationSectionLoadMoreCounts = ref<Record<string, number>>({});
const conversationSectionResetTimers = new Map<ConversationSidebarTab, ReturnType<typeof setTimeout>>();
const conversationTabTransitionName = ref("conversation-tab-slide-left");
const activeConversationTab = computed({
  get: (): ConversationSidebarTab => {
    if (props.activeTab === "contact" || props.activeTab === "timer") return props.activeTab;
    return "local";
  },
  set: (value: ConversationSidebarTab) => emit("update:activeTab", value),
});
const conversationTabOptions = computed<Array<{ value: ConversationSidebarTab; label: string }>>(() => [
  { value: "local", label: t("chat.localConversationTab") },
  { value: "contact", label: t("chat.contactConversationTab") },
  { value: "timer", label: t("chat.timerConversationTab") },
]);
const { conversationStatusById, markConversationRead } = usePipelineStatus({
  activeConversationId: computed(() => String(props.activeConversationId || "").trim()),
});

const conversationPreviewCache = computed(() => new Map(
  props.items.map((item) => [String(item.conversationId || "").trim(), Array.isArray(item.previewMessages) ? item.previewMessages : []]),
));

const allRecentCandidateItems = computed<ChatConversationOverviewItem[]>(() => {
  const tab = activeConversationTab.value;
  if (tab !== "local" && tab !== "contact") return [];
  // 正常会话只取时间窗口内；未读 / 报错 / 待答 / 待审批 / 执行中等异常会话无视窗口保留
  return recentCandidateItemsForTab(props.items, tab, {
    activeConversationId: props.activeConversationId,
    activeHours: recentTimeFilterHours.value,
    pipelineStatusById: conversationStatusById.value,
    pendingApprovalConversationIds: props.pendingApprovalConversationIds,
  });
});

/** 白名单内、不过时间窗口：决定「最近」区块要不要渲染（窗口内为空时区块也照常显示） */
const recentWhitelistItems = computed<ChatConversationOverviewItem[]>(() => {
  const tab = activeConversationTab.value;
  if (tab !== "local" && tab !== "contact") return [];
  return recentWhitelistItemsForTab(props.items, tab, props.activeConversationId);
});

const recentExpansionCandidateItems = computed(() => {
  const tab = activeConversationTab.value;
  if (tab !== "local" && tab !== "contact") return [];
  return recentCandidateItemsForTab(props.items, tab, { activeConversationId: props.activeConversationId });
});

// 当前会话及需关注的会话不参与折叠，避免旧会话的异常状态被分页隐藏。
const recentInitialItems = computed(() =>
  allRecentCandidateItems.value.filter((item, index) => {
    const id = item.conversationId;
    return index < CONVERSATION_SECTION_MIN_VISIBLE
      || id === props.activeConversationId
      || conversationNeedsRecentAttention(
        item,
        props.activeConversationId,
        conversationStatusById.value[id],
        props.pendingApprovalConversationIds?.has(id),
      );
  }),
);
const recentFoldableItems = computed(() => {
  const initialIds = new Set(recentInitialItems.value.map((item) => item.conversationId));
  return recentExpansionCandidateItems.value.filter((item) => !initialIds.has(item.conversationId));
});
const recentExtraCount = computed(() =>
  recentLoadMoreCount(conversationSectionLoadMoreCounts.value, activeConversationTab.value),
);
const recentExpandedCount = computed(() => Math.min(recentExtraCount.value, recentFoldableItems.value.length));
const recentHiddenCount = computed(() => recentFoldableItems.value.length - recentExpandedCount.value);
const recentLoadMoreStep = computed(() => Math.min(RECENT_CONVERSATION_LOAD_MORE_STEP, recentHiddenCount.value));
const recentVisibleItems = computed(() => {
  const hiddenIds = new Set(recentFoldableItems.value.slice(recentExpandedCount.value).map((item) => item.conversationId));
  return recentExpansionCandidateItems.value.filter((item) => !hiddenIds.has(item.conversationId));
});

function loadMoreRecentConversations() {
  const tab = activeConversationTab.value;
  const current = recentLoadMoreCount(conversationSectionLoadMoreCounts.value, tab);
  conversationSectionLoadMoreCounts.value = setRecentLoadMoreCount(
    conversationSectionLoadMoreCounts.value,
    tab,
    current + recentLoadMoreStep.value,
  );
  scheduleConversationListScrollbarUpdate();
}

function collapseRecentConversations() {
  conversationSectionLoadMoreCounts.value = setRecentLoadMoreCount(
    conversationSectionLoadMoreCounts.value,
    activeConversationTab.value,
    0,
  );
  scheduleConversationListScrollbarUpdate();
}

const rawRecentSections = computed<ConversationSection[]>(() => {
  const tab = activeConversationTab.value;
  // 「最近」超级区块两个 tab 共用：只有候选 kind 与桶标题按 tab 走
  if (tab !== "local" && tab !== "contact") return [];
  const isContact = tab === "contact";
  return buildRecentConversationSections(recentVisibleItems.value, {
    includeKinds: RECENT_CANDIDATE_KINDS[tab],
    titles: {
      recent: t("chat.recentConversations"),
      pinned: t("chat.systemNotifications"),
      other: t("chat.otherConversations"),
      // 远程会话没有工作区路径，全部落进同一个桶；那唯一的桶标题就是「最近会话」，
      // 不能沿用本地的「默认工作区」文案。
      defaultWorkspace: isContact ? t("chat.recentConversations") : t("chat.defaultWorkspace"),
      currentProject: t("chat.currentProject"),
      unknownPersona: t("chat.unknownPersona"),
    },
    locale: locale.value,
    currentWorkspaceRootPath: isContact ? undefined : props.currentWorkspaceRootPath,
    activeConversationId: props.activeConversationId,
    grouping: conversationGrouping.value,
    personaNameMap: props.personaNameMap,
  });
});

const rawCategorySections = computed<ConversationSection[]>(() => {
  if (activeConversationTab.value !== "local") return [];
  const sections = buildCategoryConversationSections(props.items, {
    titles: {
      recent: t("chat.recentConversations"),
      pinned: t("chat.systemNotifications"),
      other: t("chat.otherConversations"),
      defaultWorkspace: t("chat.defaultWorkspace"),
      currentProject: t("chat.currentProject"),
      unknownPersona: t("chat.unknownPersona"),
    },
    locale: locale.value,
    grouping: conversationGrouping.value,
    personaNameMap: props.personaNameMap,
  });
  return applyConversationSectionOrder(sections, conversationSectionOrders.value.local).sections;
});

const rawContactSections = computed<ConversationSection[]>(() => {
  if (activeConversationTab.value !== "contact") return [];
  const savedOrder = conversationSectionOrders.value.contact;
  const imItems = props.items.filter((item) => String(item.kind || "").trim() === "remote_im_contact");
  const acpItems = props.items.filter((item) => String(item.kind || "").trim() === "acp_session");
  const imSections = applyConversationSectionOrder(
    buildRemoteConversationSections(imItems, {
      fallbackTitle: t("chat.otherConversations"),
      locale: locale.value,
      pinnedFirst: true,
    }),
    savedOrder,
  ).sections;
  const acpSections = applyConversationSectionOrder(
    buildAcpConversationSections(acpItems, {
      fallbackTitle: t("chat.acpUnknownWorkspace"),
      locale: locale.value,
      pinnedFirst: true,
    }),
    savedOrder,
  ).sections;
  // 顶层固定两段：IM 渠道在前、ACP 工作目录在后；段内顺序各自沿用用户拖动结果。
  // 「最近」不在这里拼——它是超级区块，由 rawRecentSections 供两个 tab 共用。
  return [...imSections, ...acpSections];
});

// 批量归档的可选模型与选择器同一份来源：嵌套配置按文本口径摊平
const batchArchiveApiConfigs = computed(() => buildSelectionApiConfigs(props.apiProviders, "text"));

const batchArchiveModelOptions = computed<Array<{ id: string }>>(() =>
  batchArchiveApiConfigs.value
    .map((item) => ({ id: String(item.id || "").trim() }))
    .filter((item) => !!item.id),
);

const batchArchiveCandidateConversations = computed(() => {
  const thresholdDays = Math.max(1, Math.round(Number(batchArchiveDays.value || 0)));
  const now = Date.now();
  const oldLocalConversations = props.items
    .filter((item) => {
      if (!isLocalConversation(item) || item.isSystemNotificationConversation) return false;
      const updatedAt = Date.parse(String(item.updatedAt || item.lastMessageAt || "").trim());
      if (!Number.isFinite(updatedAt)) return false;
      const ageDays = Math.floor((now - updatedAt) / 86_400_000);
      return ageDays >= thresholdDays;
    });
  if (!batchArchiveKeepOnePerWorkspace.value) {
    return sortBatchArchiveCandidates(oldLocalConversations);
  }
  const preservedConversationIds = new Set<string>();
  const newestByWorkspace = new Map<string, ChatConversationOverviewItem>();
  for (const item of oldLocalConversations) {
    const workspaceKey = conversationWorkspaceKey(item);
    const current = newestByWorkspace.get(workspaceKey);
    if (!current || conversationTimeValue(item) > conversationTimeValue(current)) {
      newestByWorkspace.set(workspaceKey, item);
    }
  }
  for (const item of newestByWorkspace.values()) {
    preservedConversationIds.add(String(item.conversationId || "").trim());
  }
  return sortBatchArchiveCandidates(oldLocalConversations.filter((item) =>
    !preservedConversationIds.has(String(item.conversationId || "").trim()),
  ));
});

const batchArchiveSelectedCandidateIds = computed(() => {
  const selectedIds = batchArchiveSelectedConversationIds.value;
  return batchArchiveCandidateConversations.value
    .map(batchArchiveConversationId)
    .filter((id) => !!id && selectedIds.has(id));
});

const batchArchiveStartDisabled = computed(() =>
  batchArchiveSubmitting.value
  || batchArchiveSelectedCandidateIds.value.length === 0
  || !String(batchArchiveSelectedModelId.value || "").trim(),
);

watch(
  () => [props.toolReviewApiConfigId, batchArchiveModelOptions.value.map((item) => item.id).join("|")] as const,
  () => {
    const quickModelId = String(props.toolReviewApiConfigId || "").trim();
    const optionIds = batchArchiveModelOptions.value.map((item) => item.id);
    if (quickModelId && optionIds.includes(quickModelId)) {
      batchArchiveSelectedModelId.value = quickModelId;
      return;
    }
    if (!optionIds.includes(batchArchiveSelectedModelId.value)) {
      batchArchiveSelectedModelId.value = optionIds[0] || "";
    }
  },
  { immediate: true },
);

watch(
  () => batchArchiveCandidateConversations.value.map((item) => String(item.conversationId || "").trim()).filter(Boolean),
  (candidateIds) => {
    const candidateSet = new Set(candidateIds);
    const next = new Set<string>();
    for (const id of batchArchiveSelectedConversationIds.value) {
      if (candidateSet.has(id)) next.add(id);
    }
    batchArchiveSelectedConversationIds.value = next;
  },
  { immediate: true },
);

const displayedRecentSections = computed<DisplayConversationSection[]>(() => {
  const isLocal = activeConversationTab.value === "local";
  return rawRecentSections.value
    .map((s) => buildDisplayedConversationSection(s, { buildBranches: isLocal }));
});

const displayedCategorySections = computed<DisplayConversationSection[]>(() => rawCategorySections.value
  .map((s) => buildDisplayedConversationSection(s, { buildBranches: true })));

const displayedContactSections = computed<DisplayConversationSection[]>(() => rawContactSections.value
  .map((s) => buildDisplayedConversationSection(s, {})));

/** 区块是否渲染：该 tab 有会话就渲染 */
const recentBlockVisible = computed(() => {
  if (activeConversationTab.value !== "local" && activeConversationTab.value !== "contact") return false;
  return recentWhitelistItems.value.length > 0;
});

/** 窗口内一条都没有：区块留着，列表位置换成一行空态文案 */
const recentEmptyWithinWindowVisible = computed(() =>
  recentBlockVisible.value
  && displayedRecentSections.value.length === 0,
);

/** 联系人页顶层层级标题：IM 渠道段 / ACP 工作目录段。同一组只在首行输出一次。 */
function contactSectionGroupLabel(section: DisplayConversationSection, index: number): string {
  const group = section.group;
  if (!group) return "";
  const previousGroup = index > 0 ? displayedContactSections.value[index - 1]?.group : undefined;
  if (previousGroup === group) return "";
  return group === "acp" ? t("chat.acpConversations") : t("chat.imConversations");
}

const allConversationSections = computed<ConversationSection[]>(() => {
  if (activeConversationTab.value === "contact") return rawContactSections.value;
  return [...rawRecentSections.value, ...rawCategorySections.value];
});

/** 系统通知会话不再作为可折叠分组，改为右下角操作栏的铃铛图标按钮。
 *  直接取原始会话列表，不依赖当前标签的分组结果——远程标签下不会生成 pinned 分组。 */
const systemNotificationItems = computed(() =>
  props.items.filter((item) => item.isSystemNotificationConversation),
);

function isActiveSystemNotificationConversation(item: ChatConversationOverviewItem): boolean {
  const itemId = String(item.conversationId || "").trim();
  return !!itemId && itemId === String(props.activeConversationId || "").trim();
}

watch(
  () => props.activeConversationId,
  (conversationId) => markConversationRead(conversationId),
  { immediate: true },
);

watch(
  () => activeConversationTab.value,
  (nextValue, previousValue) => {
    if (previousValue && previousValue !== nextValue) {
      scheduleConversationSectionReset(previousValue);
    }
    clearConversationSectionResetTimer(nextValue);
    if (!previousValue || nextValue === previousValue) return;
    conversationTabTransitionName.value = conversationTabOrder(nextValue) > conversationTabOrder(previousValue)
      ? "conversation-tab-slide-left"
      : "conversation-tab-slide-right";
  },
);

onMounted(() => {
  void loadConversationSectionOrders();
});

onBeforeUnmount(() => {
  clearConversationSectionResetTimer("local");
  clearConversationSectionResetTimer("contact");
  clearConversationSectionResetTimer("timer");
});

async function loadConversationSectionOrders() {
  try {
    const result = await invokeTauri<ConversationSectionOrderState>("conversation.sectionOrders.get");
    conversationSectionOrders.value = {
      local: Array.isArray(result?.local) ? result.local.map((item) => String(item || "").trim()).filter(Boolean) : [],
      contact: Array.isArray(result?.contact) ? result.contact.map((item) => String(item || "").trim()).filter(Boolean) : [],
    };
  } catch (error) {
    console.warn("[会话分组排序] 读取失败", { error });
  }
}

async function persistConversationSectionOrder(tab: "local" | "contact", orderedKeys: string[]) {
  savingConversationSectionOrder.value = true;
  try {
    const result = await invokeTauri<{ orderedKeys?: string[] }>("conversation.sectionOrders.save", {
      input: {
        tab,
        orderedKeys,
      },
    });
    conversationSectionOrders.value = {
      ...conversationSectionOrders.value,
      [tab]: Array.isArray(result?.orderedKeys)
        ? result.orderedKeys.map((item) => String(item || "").trim()).filter(Boolean)
        : orderedKeys,
    };
  } catch (error) {
    console.warn("[会话分组排序] 保存失败", { tab, error });
  } finally {
    savingConversationSectionOrder.value = false;
  }
}

function isConversationSectionDraggable(section: ConversationSection): boolean {
  if (section.key.startsWith("recent:")) return false;
  return section.key !== "pinned"
    && section.key !== RECENT_CONVERSATION_SECTION_KEY
    && section.key !== CURRENT_PROJECT_SECTION_KEY;
}

function handleConversationSectionDragStart(section: ConversationSection, event: DragEvent) {
  handleConversationSectionDragEnd();
  if (!isConversationSectionDraggable(section)) {
    event.preventDefault();
    event.stopPropagation();
    return;
  }
  draggingConversationSectionKey.value = section.key;
  if (event.dataTransfer) {
    event.dataTransfer.effectAllowed = "move";
    event.dataTransfer.setData("text/plain", section.key);
    const currentTarget = event.currentTarget;
    if (currentTarget instanceof HTMLElement) {
      event.dataTransfer.setDragImage(currentTarget, 16, 16);
    }
  }
}

function handleConversationSectionDragOver(section: ConversationSection, event: DragEvent) {
  if (!draggingConversationSectionKey.value || !isConversationSectionDraggable(section)) return;
  event.preventDefault();
  const currentTarget = event.currentTarget;
  if (currentTarget instanceof HTMLElement) {
    const rect = currentTarget.getBoundingClientRect();
    const offsetY = event.clientY - rect.top;
    dragOverConversationSectionPlacement.value = offsetY >= rect.height / 2 ? "after" : "before";
    dragOverConversationSectionKey.value = section.key;
  }
  if (event.dataTransfer) {
    event.dataTransfer.dropEffect = "move";
  }
}

function handleConversationSectionDragEnd() {
  draggingConversationSectionKey.value = "";
  dragOverConversationSectionKey.value = "";
  dragOverConversationSectionPlacement.value = "before";
}

function handleConversationSectionDrop(section: ConversationSection, event: DragEvent) {
  const draggingKey = String(draggingConversationSectionKey.value || "").trim();
  if (!draggingKey || draggingKey === section.key || !isConversationSectionDraggable(section)) {
    handleConversationSectionDragEnd();
    return;
  }
  event.preventDefault();
  const tab = activeConversationTab.value === "contact" ? "contact" : "local";
  const sourceSections = tab === "contact" ? rawContactSections.value : rawCategorySections.value;
  const draggableKeys = sourceSections
    .filter((item) => isConversationSectionDraggable(item))
    .map((item) => item.key);
  const fromIndex = draggableKeys.indexOf(draggingKey);
  const rawToIndex = draggableKeys.indexOf(section.key);
  const dropPlacement = dragOverConversationSectionKey.value === section.key
    ? dragOverConversationSectionPlacement.value
    : "before";
  const toIndex = dropPlacement === "after" ? rawToIndex + 1 : rawToIndex;
  if (fromIndex < 0 || toIndex < 0) {
    handleConversationSectionDragEnd();
    return;
  }
  const nextDraggableKeys = [...draggableKeys];
  const [moved] = nextDraggableKeys.splice(fromIndex, 1);
  const adjustedToIndex = fromIndex < toIndex ? toIndex - 1 : toIndex;
  nextDraggableKeys.splice(adjustedToIndex, 0, moved);
  handleConversationSectionDragEnd();
  const currentSavedOrder = conversationSectionOrders.value[tab] || [];
  const orderUnchanged = nextDraggableKeys.length === currentSavedOrder.length
    && nextDraggableKeys.every((key, index) => key === currentSavedOrder[index]);
  if (orderUnchanged) return;
  conversationSectionOrders.value = {
    ...conversationSectionOrders.value,
    [tab]: nextDraggableKeys,
  };
  void persistConversationSectionOrder(tab, nextDraggableKeys);
}

function conversationSectionDragIndicator(section: ConversationSection): "before" | "after" | null {
  if (dragOverConversationSectionKey.value !== section.key) return null;
  return dragOverConversationSectionPlacement.value;
}

function defaultVisibleConversationCount(section: ConversationSection): number {
  const items = Array.isArray(section.items) ? section.items : [];
  if (items.length <= CONVERSATION_SECTION_MIN_VISIBLE) return items.length;
  if (section.key === "pinned") return items.length;
  if (section.key.startsWith("recent:") || section.key === RECENT_CONVERSATION_SECTION_KEY) {
    // 最近已在分组前分页，此处二次截断会隐藏展开的条目。
    return items.length;
  }
  const thresholdMs = Date.now() - CONVERSATION_SECTION_UNUSED_DAYS * 24 * 60 * 60 * 1000;
  const recentCount = items.reduce((count, item) => (
    conversationLastUsedMs(item) >= thresholdMs ? count + 1 : count
  ), 0);
  const activeConversationId = String(props.activeConversationId || "").trim();
  const activeIndex = activeConversationId
    ? items.findIndex((item) => String(item.conversationId || "").trim() === activeConversationId)
    : -1;
  return Math.min(
    items.length,
    Math.max(CONVERSATION_SECTION_MIN_VISIBLE, recentCount, activeIndex >= 0 ? activeIndex + 1 : 0),
  );
}

function conversationSectionLoadMoreKey(
  sectionKey: string,
  tab: ConversationSidebarTab = activeConversationTab.value,
): string {
  return `${tab}:${sectionKey}`;
}

/** 加载更多行的前导占位：与所在分组的会话行使用同一套兜底宽度，保证文字左缘对齐 */
const conversationSectionLeadStyle = computed(() => {
  const fallback = isSimpleConversationRows.value ? "1rem" : "2.5rem";
  return { width: `max(var(--pai-section-lead, ${fallback}), ${fallback})` };
});

/** 置顶用箭头；最近子分组与工作区分组用文件夹；其余默认文件夹 */
function conversationSectionIcon(section: ConversationSection): "chevron" | "folder" {
  if (activeConversationTab.value === "contact") return "chevron";
  return section.key === "pinned" || section.key === RECENT_CONVERSATION_SECTION_KEY ? "chevron" : "folder";
}

/** 人格分组折叠头显示人格头像；其余分组仍用文件夹图标 */
function conversationSectionAvatarUrl(section: ConversationSection): string | undefined {
  const personaId = String(section.personaId || "").trim();
  if (!personaId) return undefined;
  return String(props.personaAvatarUrlMap?.[personaId] || "").trim() || undefined;
}

/** 分支折叠默认收起：集合里存的是「用户主动展开过」的会话 id */
const expandedBranchIds = ref<Set<string>>(new Set());

/** 当前打开会话的祖先链：这条被切进来时必须看得见，所以它的祖先一律算展开 */
/** 当前打开会话的祖先链：切到深层会话时并进展开集合，用户之后仍可手动收起 */
const activeBranchAncestorIds = computed(() =>
  activeBranchAncestorIdsOf(
    [...displayedRecentSections.value, ...displayedCategorySections.value].map((section) => section.branchRows || []),
    props.activeConversationId,
  ),
);

watch(
  activeBranchAncestorIds,
  (ids) => {
    if (ids.size === 0) return;
    const next = new Set(expandedBranchIds.value);
    let changed = false;
    for (const id of ids) {
      if (!next.has(id)) {
        next.add(id);
        changed = true;
      }
    }
    if (!changed) return;
    expandedBranchIds.value = next;
    scheduleConversationListScrollbarUpdate();
  },
  { immediate: true },
);

function isBranchCollapsed(conversationId: string): boolean {
  return !expandedBranchIds.value.has(String(conversationId || "").trim());
}

function toggleBranchCollapse(conversationId: string) {
  const id = String(conversationId || "").trim();
  if (!id) return;
  const next = new Set(expandedBranchIds.value);
  if (next.has(id)) {
    next.delete(id);
  } else {
    next.add(id);
  }
  expandedBranchIds.value = next;
  scheduleConversationListScrollbarUpdate();
}

/** 该会话此刻是否在等工具审批 */
function hasPendingApproval(item: ChatConversationOverviewItem): boolean {
  const id = String(item.conversationId || "").trim();
  return !!id && props.pendingApprovalConversationIds?.has(id) === true;
}

function shouldShowRowAvatar(rows: ConversationBranchRow[], index: number): boolean {
  if (conversationGrouping.value === "agent") return false;
  const current = rows[index];
  if (!current || current.depth > 0) return false;
  const currentAgentId = String(current.item.agentId || "").trim();
  for (let i = index - 1; i >= 0; i--) {
    if (rows[i].depth === 0) {
      return String(rows[i].item.agentId || "").trim() !== currentAgentId;
    }
  }
  return true;
}

/** 分支行全量渲染，收起交给高度动画，不再从 DOM 里裁剪 */
function branchRowsOf(section: DisplayConversationSection): ConversationBranchRow[] {
  return section.branchRows || [];
}

function branchRowShellKey(sectionKey: string, row: ConversationBranchRow): string {
  return `${sectionKey}::${String(row.item.conversationId || "").trim()}`;
}

/** 折叠改成动画后子树仍留在 DOM，这里按祖先链算出「因祖先收起而收起」的行 */
const collapsedBranchRows = computed(() => {
  const collapsed = new Set<string>();
  for (const section of [...displayedRecentSections.value, ...displayedCategorySections.value]) {
    const rows = section.branchRows || [];
    for (const index of hiddenBranchRowIndexes(rows, isBranchCollapsed)) {
      collapsed.add(branchRowShellKey(section.key, rows[index]));
    }
  }
  return collapsed;
});

function isBranchRowCollapsed(sectionKey: string, row: ConversationBranchRow): boolean {
  return collapsedBranchRows.value.has(branchRowShellKey(sectionKey, row));
}

function buildDisplayedConversationSection(
  section: ConversationSection,
  options?: { buildBranches?: boolean },
): DisplayConversationSection {
  const items = Array.isArray(section.items) ? section.items : [];
  const stateKey = conversationSectionLoadMoreKey(section.key);
  const baseVisibleCount = defaultVisibleConversationCount(section);
  const extraVisibleCount = Math.max(0, Number(conversationSectionLoadMoreCounts.value[stateKey] || 0));
  const visibleCount = Math.min(items.length, baseVisibleCount + extraVisibleCount);
  const sliced = items.slice(0, visibleCount);

  const branchRows = options?.buildBranches ? flattenConversationBranchItems(sliced) : undefined;
  return {
    ...section,
    visibleItems: sliced,
    branchRows,
    visibleCount: visibleCount,
    hiddenItemCount: Math.max(0, items.length - visibleCount),
    totalItemCount: items.length,
  };
}

function loadMoreConversationsInSection(sectionKey: string) {
  const key = String(sectionKey || "").trim();
  if (!key) return;
  const stateKey = conversationSectionLoadMoreKey(key);
  conversationSectionLoadMoreCounts.value = {
    ...conversationSectionLoadMoreCounts.value,
    [stateKey]: Math.max(0, Number(conversationSectionLoadMoreCounts.value[stateKey] || 0)) + CONVERSATION_SECTION_LOAD_MORE_STEP,
  };
  scheduleConversationListScrollbarUpdate();
}

function conversationSectionHasExtraItems(sectionKey: string): boolean {
  const stateKey = conversationSectionLoadMoreKey(String(sectionKey || "").trim());
  return Number(conversationSectionLoadMoreCounts.value[stateKey] || 0) > 0;
}

function collapseConversationSection(sectionKey: string) {
  const key = String(sectionKey || "").trim();
  if (!key || !conversationSectionHasExtraItems(key)) return;
  const stateKey = conversationSectionLoadMoreKey(key);
  conversationSectionLoadMoreCounts.value = {
    ...conversationSectionLoadMoreCounts.value,
    [stateKey]: 0,
  };
  scheduleConversationListScrollbarUpdate();
}

function clearConversationSectionResetTimer(tab: ConversationSidebarTab) {
  const timer = conversationSectionResetTimers.get(tab);
  if (!timer) return;
  clearTimeout(timer);
  conversationSectionResetTimers.delete(tab);
}

function resetConversationSectionLoadMore(tab: ConversationSidebarTab) {
  if (tab === "timer") return;
  const prefix = `${tab}:`;
  conversationSectionLoadMoreCounts.value = Object.fromEntries(
    Object.entries(conversationSectionLoadMoreCounts.value)
      .filter(([stateKey, value]) => !stateKey.startsWith(prefix) || !(Number(value) > 0)),
  );
  scheduleConversationListScrollbarUpdate();
}

function scheduleConversationSectionReset(tab: ConversationSidebarTab) {
  if (tab === "timer") return;
  clearConversationSectionResetTimer(tab);
  conversationSectionResetTimers.set(tab, setTimeout(() => {
    conversationSectionResetTimers.delete(tab);
    if (activeConversationTab.value === tab) return;
    resetConversationSectionLoadMore(tab);
  }, CONVERSATION_SECTION_RESET_DELAY_MS));
}

watch(conversationGrouping, (grouping) => {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(CONVERSATION_GROUPING_STORAGE_KEY, grouping);
  } catch {
    // 存储不可用（如隐私模式）时仅内存生效
  }
});

function isConversationSectionCollapsed(key: string): boolean {
  const collapsed = collapsedConversationSectionKeys.value[key];
  if (collapsed !== undefined) return collapsed;
  if (key.startsWith("recent:")) return false;
  if (key === CURRENT_PROJECT_SECTION_KEY) return false;
  return true;
}

function toggleConversationSection(key: string) {
  const nextCollapsed = !isConversationSectionCollapsed(key);
  collapsedConversationSectionKeys.value = {
    ...collapsedConversationSectionKeys.value,
    [key]: nextCollapsed,
  };
  if (nextCollapsed) {
    const stateKey = conversationSectionLoadMoreKey(key);
    if (Number(conversationSectionLoadMoreCounts.value[stateKey] || 0) > 0) {
      // 折叠分组时清掉「加载更多」展开量，重新展开后回到默认可见数量。
      conversationSectionLoadMoreCounts.value = {
        ...conversationSectionLoadMoreCounts.value,
        [stateKey]: 0,
      };
    }
  }
  scheduleConversationListScrollbarUpdate();
}

function expandConversationSection(key: string) {
  if (!key || !isConversationSectionCollapsed(key)) return;
  collapsedConversationSectionKeys.value = {
    ...collapsedConversationSectionKeys.value,
    [key]: false,
  };
  scheduleConversationListScrollbarUpdate();
}

const conversationSectionElements = new Map<string, HTMLElement>();

function setConversationSectionElement(key: string, element: unknown) {
  const root = element instanceof HTMLElement
    ? element
    : (element as { $el?: HTMLElement | null } | null)?.$el ?? null;
  if (root) conversationSectionElements.set(key, root);
  else conversationSectionElements.delete(key);
}

function revealConversationSection(item: ChatConversationOverviewItem) {
  const conversationId = String(item.conversationId || "").trim();
  if (!conversationId) return;
  const section = rawCategorySections.value.find((entry) =>
    entry.items.some((candidate) => String(candidate.conversationId || "").trim() === conversationId),
  );
  if (!section) return;
  const wasCollapsed = isConversationSectionCollapsed(section.key);
  expandConversationSection(section.key);
  if (isCategorySuperSectionCollapsed.value) {
    isCategorySuperSectionCollapsed.value = false;
    writeSuperSectionCollapsed(CATEGORY_SUPER_COLLAPSED_KEY, false);
  }
  const element = conversationSectionElements.get(section.key);
  window.setTimeout(() => {
    if (element) conversationFloatingScrollRef.value?.scrollToElement(element);
  }, wasCollapsed ? 220 : 0);
}

function collapseAllConversationSections() {
  collapsedConversationSectionKeys.value = allConversationSections.value.reduce((next, section) => {
    next[section.key] = true;
    return next;
  }, { ...collapsedConversationSectionKeys.value } as Record<string, boolean>);
  const tabPrefix = `${activeConversationTab.value}:`;
  conversationSectionLoadMoreCounts.value = Object.fromEntries(
    Object.entries(conversationSectionLoadMoreCounts.value)
      .filter(([stateKey, value]) => !stateKey.startsWith(tabPrefix) || !(Number(value) > 0)),
  );
  scheduleConversationListScrollbarUpdate();
}

function conversationTabOrder(value: ConversationSidebarTab): number {
  if (value === "timer") return 2;
  if (value === "contact") return 1;
  return 0;
}

function scheduleConversationListScrollbarUpdate() {
  void nextTick(() => {
    requestAnimationFrame(() => conversationFloatingScrollRef.value?.updateThumb());
  });
}

function handleConversationTabTransitionSettled() {
  scheduleConversationListScrollbarUpdate();
}

function createConversationFromSidebar() {
  window.dispatchEvent(new CustomEvent("easy-call:open-draft-conversation"));
}

function selectSystemNotificationConversation(item: ChatConversationOverviewItem) {
  const conversationId = String(item.conversationId || "").trim();
  if (!conversationId) return;
  emit("select", {
    conversationId,
    kind: item.kind,
    remoteContactId: String(item.remoteContactId || "").trim() || undefined,
  });
}

function createConversationInSection(section: ConversationSection) {
  // 新建入口统一打开会话草稿；从文件夹分节新建时把该文件夹作为草稿工作区
  window.dispatchEvent(new CustomEvent("easy-call:open-draft-conversation", {
    detail: {
      workspaceRootPath: String(section.workspaceRootPath || "").trim() || undefined,
    },
  }));
}

function isLocalConversation(item: ChatConversationOverviewItem): boolean {
  return item.kind !== "remote_im_contact" && item.kind !== "acp_session";
}

function conversationDisplayTitle(item: ChatConversationOverviewItem): string {
  return resolveConversationDisplayTitle(item, {
    locale: locale.value,
    untitledLabel: t("chat.untitledConversation"),
    draftLabel: t("chat.draftRecipientDefaultTitle"),
    systemNotificationLabel: t("chat.systemPersona"),
  });
}

function isRecentConversationSection(sectionKey: string): boolean {
  return sectionKey === RECENT_CONVERSATION_SECTION_KEY;
}

function openBatchArchiveCard() {
  batchArchiveCardOpen.value = true;
  selectAllBatchArchiveCandidates();
}

function closeBatchArchiveCard() {
  if (batchArchiveSubmitting.value) return;
  batchArchiveCardOpen.value = false;
}

function batchArchiveConversationId(item: ChatConversationOverviewItem): string {
  return String(item.conversationId || "").trim();
}

function isBatchArchiveConversationSelected(item: ChatConversationOverviewItem): boolean {
  const id = batchArchiveConversationId(item);
  return !!id && batchArchiveSelectedConversationIds.value.has(id);
}

function toggleBatchArchiveConversation(item: ChatConversationOverviewItem, checked: boolean) {
  const id = batchArchiveConversationId(item);
  if (!id) return;
  const next = new Set(batchArchiveSelectedConversationIds.value);
  if (checked) {
    next.add(id);
  } else {
    next.delete(id);
  }
  batchArchiveSelectedConversationIds.value = next;
}

function selectAllBatchArchiveCandidates() {
  batchArchiveSelectedConversationIds.value = new Set(
    batchArchiveCandidateConversations.value
      .map(batchArchiveConversationId)
      .filter(Boolean),
  );
}

function clearBatchArchiveSelection() {
  batchArchiveSelectedConversationIds.value = new Set();
}

async function submitBatchArchive() {
  const conversationIds = batchArchiveSelectedCandidateIds.value;
  const reflectionApiConfigId = String(batchArchiveSelectedModelId.value || "").trim();
  if (conversationIds.length === 0 || !reflectionApiConfigId || batchArchiveSubmitting.value) return;
  batchArchiveSubmitting.value = true;
  try {
    const payload = { conversationIds, reflectionApiConfigId };
    const result = await invokeTauri<BatchArchiveConversationsOutput>("conversation.batchArchive", payload, 30_000);
    batchArchiveSelectedConversationIds.value = new Set();
    batchArchiveCardOpen.value = false;
    emit("batchArchiveCompleted", {
      archivedConversationIds: Array.isArray(result.acceptedConversationIds) ? result.acceptedConversationIds : [],
      activeConversationId: String(result.activeConversationId || "").trim() || undefined,
    });
    if (Array.isArray(result.skipped) && result.skipped.length > 0) {
      console.warn("[批量归档] 部分会话跳过", result.skipped);
    }
  } catch (error) {
    console.warn("[批量归档] 提交失败", error);
  } finally {
    batchArchiveSubmitting.value = false;
  }
}

function conversationAgeDays(item: ChatConversationOverviewItem): number {
  const updatedAt = conversationTimeValue(item);
  if (!Number.isFinite(updatedAt)) return 0;
  return Math.max(0, Math.floor((Date.now() - updatedAt) / 86_400_000));
}

function conversationTimeValue(item: ChatConversationOverviewItem): number {
  return Date.parse(String(item.updatedAt || item.lastMessageAt || "").trim()) || 0;
}

function sortBatchArchiveCandidates(items: ChatConversationOverviewItem[]): ChatConversationOverviewItem[] {
  return [...items].sort((left, right) => conversationTimeValue(left) - conversationTimeValue(right));
}

function conversationWorkspaceKey(item: ChatConversationOverviewItem): string {
  const rootPath = String(item.workspaceRootPath || "").trim();
  if (rootPath) return rootPath.toLocaleLowerCase();
  return `label:${conversationWorkspaceLabel(item).toLocaleLowerCase()}`;
}

function conversationWorkspaceLabel(item: ChatConversationOverviewItem): string {
  return String(item.workspaceLabel || workspaceNameFromPath(String(item.workspaceRootPath || "").trim()) || t("chat.defaultWorkspace")).trim();
}

function formatConversationTime(value?: string): string {
  return formatConversationListTime(value, locale.value);
}

</script>

<style scoped>
.settings-appearance-pop-enter-active {
  transform-origin: left bottom;
  transition:
    opacity var(--pai-duration-fast) var(--pai-ease-out),
    transform var(--pai-duration-fast) var(--pai-ease-out);
}
.settings-appearance-pop-leave-active {
  transform-origin: left bottom;
  transition:
    opacity var(--pai-duration-instant) var(--pai-ease-in),
    transform var(--pai-duration-instant) var(--pai-ease-in);
}
.settings-appearance-pop-enter-from,
.settings-appearance-pop-leave-to {
  opacity: 0;
  transform: translate3d(calc(var(--pai-pop-offset) * -1), 0, 0) scale(var(--pai-pop-scale));
}

@media (prefers-reduced-motion: reduce) {
  .settings-appearance-pop-enter-active,
  .settings-appearance-pop-leave-active {
    transition: none;
  }
}

.sidebar-tabs > .tab {
  --tab-p: 0.625rem;
}

.sidebar-tabs > .tab::before {
  width: 24px;
  height: 2px;
  left: 50%;
  bottom: 2px;
  transform: translateX(-50%);
  border-top: 0;
  border-radius: 999px;
}

.sidebar-tabs > .tab.tab-active::before {
  border-top: 0;
}

.conversation-section-heading :deep(.conversation-heading-action) {
  opacity: 0;
  pointer-events: none;
  transition: opacity 150ms ease;
}

.conversation-section-heading:hover :deep(.conversation-heading-action),
.conversation-section-heading:focus-within :deep(.conversation-heading-action),
.conversation-section-heading:has([aria-expanded="true"]) :deep(.conversation-heading-action) {
  opacity: 1;
  pointer-events: auto;
}

@media (hover: none) {
  .conversation-section-heading :deep(.conversation-heading-action) {
    opacity: 1;
    pointer-events: auto;
  }
}

/* 悬停或键盘聚焦「更多最近会话」时，把上方「最近」标题变深，标明它展开的是最近区块 */
.super-section:has(.recent-expand-more:hover) .recent-super-toggle,
.super-section:has(.recent-expand-more:focus-visible) .recent-super-toggle {
  color: var(--color-base-content);
}

/* 分支子树收起/展开走 grid 行轨道过渡，与 CollapsibleGroup 同款：快速连点只改目标值，
   浏览器从当前计算值接着过渡，不会吞点击也不会留中间态 */
.conv-branch-shell {
  display: grid;
  grid-template-rows: 1fr;
  grid-template-columns: minmax(0, 1fr);
  min-width: 0;
  transition: grid-template-rows 180ms cubic-bezier(0.22, 1, 0.36, 1);
}

.conv-branch-shell.is-collapsed {
  grid-template-rows: 0fr;
}

.conv-branch-shell-inner {
  min-height: 0;
  min-width: 0;
  overflow: clip;
  visibility: visible;
  transition: visibility 180ms;
}

.conv-branch-shell.is-collapsed .conv-branch-shell-inner {
  visibility: hidden;
}

@media (prefers-reduced-motion: reduce) {
  .conv-branch-shell {
    transition: none;
  }
}

.conversation-tab-panel {
  min-height: 100%;
}

.conversation-time-container {
  container-type: inline-size;
}

@container (max-width: 229px) {
  .conversation-time-label {
    display: none;
  }
}

.conversation-tab-slide-left-enter-active,
.conversation-tab-slide-left-leave-active,
.conversation-tab-slide-right-enter-active,
.conversation-tab-slide-right-leave-active {
  transition:
    opacity 200ms ease,
    transform 200ms cubic-bezier(0.22, 1, 0.36, 1);
}

.conversation-tab-slide-left-enter-from,
.conversation-tab-slide-right-leave-to {
  opacity: 0;
  transform: translateX(12px);
}

.conversation-tab-slide-left-leave-to,
.conversation-tab-slide-right-enter-from {
  opacity: 0;
  transform: translateX(-12px);
}

.super-section-shell {
  display: grid;
  grid-template-rows: 1fr;
  grid-template-columns: minmax(0, 1fr);
  min-width: 0;
  transition: grid-template-rows 180ms cubic-bezier(0.22, 1, 0.36, 1);
}

.super-section-shell.is-collapsed {
  grid-template-rows: 0fr;
}

.super-section-inner {
  min-height: 0;
  min-width: 0;
  overflow: clip;
  visibility: visible;
  transition: visibility 180ms;
}

.super-section-shell.is-collapsed .super-section-inner {
  visibility: hidden;
}

@media (prefers-reduced-motion: reduce) {
  .super-section-shell {
    transition: none;
  }
}

/* 外观二级面板只有 320px，六个缩放档位要在一行里放下：收紧分段项左右内边距 */
.settings-menu-appearance-panel :deep([data-pai-segment-item]) {
  padding-left: 0.25rem;
  padding-right: 0.25rem;
}
</style>
