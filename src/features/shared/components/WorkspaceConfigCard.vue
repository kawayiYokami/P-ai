<template>
  <div
    class="flex w-full flex-col transition-opacity"
    :class="[compact ? 'gap-2' : 'gap-2', busy ? 'pointer-events-none opacity-60' : '']"
    :aria-busy="busy ? 'true' : undefined"
  >
    <!-- 紧凑模式下内置权限分段器置顶、无外框等宽 -->
    <div
      v-if="compact && !hideAccessRow"
      class="grid w-full grid-flow-col auto-cols-fr rounded-lg bg-base-content/6 p-0.5"
    >
      <button
        v-for="accessOption in accessOptions"
        :key="accessOption"
        type="button"
        class="flex h-7.5 items-center justify-center rounded-md px-3.5 text-xs font-medium leading-none transition-colors"
        :class="access === accessOption
          ? 'bg-base-100 text-base-content shadow-xs'
          : 'text-base-content/55 hover:text-base-content'"
        @click="emit('update:access', accessOption)"
      >
        {{ t(`config.tools.workspaceAccess${ACCESS_LABEL_KEY[accessOption]}`) }}
      </button>
    </div>

    <!-- 会话工作区选择器：目录 / 工作树 / 分支同一容器，用发丝线分段，整条按内容自适应宽度 -->
    <div
      class="flex w-full"
      :class="compact ? 'items-center gap-1 pt-2 border-t border-base-content/8' : 'justify-center'"
    >
      <div
        class="flex max-w-full items-stretch overflow-hidden max-[640px]:h-auto max-[640px]:w-full max-[640px]:flex-col"
        :class="compact
          ? 'h-8 min-w-0 flex-1 bg-transparent'
          : 'h-9 rounded-field border border-base-content/10 bg-base-100'"
        role="group"
        :aria-label="t('chat.workspaceSelectorLabel')"
      >
      <PaiDropdown v-model="mainDropdownOpen" :disabled="busy || creatingProject" :teleport="dropdownTeleport" :teleport-to="dropdownTeleportTo" :match-trigger-width="false" :root-class="compact ? 'flex h-full min-w-0 shrink-0 items-center max-[640px]:h-auto max-[640px]:w-full' : 'flex h-full min-w-[10rem] items-center max-[640px]:h-auto max-[640px]:w-full max-[640px]:min-w-0'" panel-class="flex w-64 max-h-[calc(100dvh-2rem)] flex-col">
        <template #trigger="{ toggle, open }">
          <div
            class="flex h-full min-w-0 flex-1 items-center gap-1 max-[640px]:h-auto max-[640px]:w-full max-[640px]:py-1 max-[640px]:pr-2"
            :class="compact ? 'rounded-lg px-2 transition-colors hover:bg-base-content/6' : 'pl-3.5 pr-1'"
          >
            <AppIcon name="folder-open" class="h-4 w-4 shrink-0 text-base-content/45" />
            <button
              type="button"
              class="min-w-0 flex-1 cursor-pointer text-left text-xs font-medium text-base-content outline-none"
              :disabled="busy || creatingProject"
              @click="toggle"
            >
              <span class="block truncate max-[640px]:max-w-none" :class="[compact ? 'max-w-[10rem]' : 'max-w-[min(60vw,18rem)]', (displayMainName || isAssistantSpaceSelected) ? '' : 'text-base-content/45']">
                {{ isAssistantSpaceSelected ? t("chat.workspacePickerNoProject") : (displayMainName || t("chat.draftWorkspacePlaceholder")) }}
              </span>
            </button>
            <AppIcon name="chevron-down"
              class="pointer-events-none h-3 w-3 shrink-0 text-base-content/45 transition-transform"
              :class="open ? 'rotate-180' : ''"
            />
            <PaiDirectoryPicker
              v-if="localFileSystemAvailable"
              class="shrink-0"
              :model-value="mainPath"
              :placeholder="t('chat.draftWorkspacePlaceholder')"
              @select="onMainDirectoryPicked"
            >
              <template #trigger="{ open: pickerOpen }">
                <button
                  type="button"
                  class="btn btn-ghost btn-circle shrink-0 text-base-content/55"
                  :class="[compact ? 'btn-xs h-6 w-6 min-h-6' : 'btn-md', { 'bg-base-200': pickerOpen }]"
                  :title="t('common.browse')"
                >
                  <AppIcon name="folder-search" :class="compact ? 'h-3.5 w-3.5' : 'h-4 w-4'" />
                </button>
              </template>
            </PaiDirectoryPicker>
          </div>
        </template>
        <template #default="{ close }">
          <form v-if="showNewProject" class="flex shrink-0 flex-col gap-2 p-3" @submit.prevent="confirmNewProject">
            <div class="text-xs font-medium">{{ t("chat.workspaceProjectNew") }}</div>
            <input
              ref="newProjectInput"
              v-model="newProjectName"
              type="text"
              class="input input-bordered input-sm w-full"
              :placeholder="t('chat.workspaceProjectName')"
              :aria-label="t('chat.workspaceProjectName')"
              :disabled="creatingProject"
              @keydown.esc.stop.prevent="cancelNewProject"
            />
            <div class="text-xs text-base-content/55">{{ t("chat.workspaceProjectLocation") }}</div>
            <div v-if="newProjectError" class="text-xs text-error" role="alert">{{ newProjectError }}</div>
            <div class="flex justify-end gap-2">
              <button type="button" class="btn btn-sm btn-ghost" :disabled="creatingProject" @click="cancelNewProject">
                {{ t("common.cancel") }}
              </button>
              <button type="submit" class="btn btn-sm btn-primary" :disabled="creatingProject || !newProjectName.trim()">
                {{ t(creatingProject ? "chat.workspaceProjectCreating" : "chat.workspaceProjectCreate") }}
              </button>
            </div>
          </form>
          <template v-else>
          <div class="shrink-0 border-b border-base-300/70 p-1.5">
            <label class="flex items-center gap-1.5 rounded-field bg-base-200/60 px-2 py-1.5">
              <AppIcon name="search" class="h-3 w-3 shrink-0 text-base-content/40" />
              <input
                v-model="mainOptionQuery"
                type="text"
                class="min-w-0 flex-1 bg-transparent text-xs text-base-content outline-none placeholder:text-base-content/40"
                :placeholder="t('chat.workspacePickerSearch')"
              />
            </label>
          </div>
          <OverlayScrollArea scroller-class="h-full overscroll-contain" class="h-60 min-h-0 shrink overflow-hidden p-1">
            <button
              v-for="option in filteredMainWorkspaceOptions"
              :key="option.path"
              type="button"
              class="flex w-full items-center gap-1.5 rounded-field px-2.5 py-2 text-left text-xs transition-colors"
              :class="isSamePath(option.path, mainPath)
                ? 'bg-base-200 font-medium'
                : 'hover:bg-base-300/70'"
              :title="option.path"
              @click="handleMainSelect(option.path, close)"
            >
              <span class="min-w-0 flex-1 truncate">{{ option.name }}</span>
              <AppIcon name="check"
                v-if="isSamePath(option.path, mainPath)"
                class="h-3 w-3 shrink-0 text-primary"
              />
            </button>
            <div v-if="filteredMainWorkspaceOptions.length === 0" class="px-2.5 py-2 text-xs text-base-content/45">
              {{ t("chat.workspacePickerNoMatch") }}
            </div>
          </OverlayScrollArea>
          <!-- 「不关联项目」固定在最底下：选中即回到助理空间，不再占用项目列表一行 -->
          <div class="shrink-0 border-t border-base-300/70 p-1">
            <PaiDirectoryPicker
              v-if="localFileSystemAvailable"
              class="block w-full"
              :model-value="mainPath"
              :placeholder="t('chat.draftWorkspacePlaceholder')"
              @select="(path) => { onMainDirectoryPicked(path); close(); }"
            >
              <template #trigger>
                <button
                  type="button"
                  class="flex w-full items-center gap-1.5 rounded-field px-2.5 py-2 text-left text-xs transition-colors hover:bg-base-300/70"
                >
                  <AppIcon name="folder-search" class="h-4 w-4 shrink-0 text-base-content/45" />
                  <span>{{ t("common.browse") }}</span>
                </button>
              </template>
            </PaiDirectoryPicker>
            <button type="button" class="flex w-full items-center gap-1.5 rounded-field px-2.5 py-2 text-left text-xs transition-colors hover:bg-base-300/70" @click="openNewProject">
              <AppIcon name="folder-plus" class="h-4 w-4 shrink-0 text-base-content/45" />
              <span>{{ t("chat.workspaceProjectNew") }}</span>
            </button>
            <button
              type="button"
              class="flex w-full items-center gap-1.5 rounded-field px-2.5 py-2 text-left text-xs transition-colors"
              :class="isAssistantSpaceSelected ? 'bg-base-200 font-medium' : 'hover:bg-base-300/70'"
              @click="handleMainSelect('', close)"
            >
              <AppIcon name="home" class="h-4 w-4 shrink-0 text-base-content/45" />
              <span class="min-w-0 flex-1 truncate">{{ t("chat.workspacePickerNoProject") }}</span>
              <AppIcon name="check"
                v-if="isAssistantSpaceSelected"
                class="h-3 w-3 shrink-0 text-primary"
              />
            </button>
          </div>
          </template>
        </template>
      </PaiDropdown>

      <!-- 目录与工作树之间的分段线：非 git 目录时整块不渲染 -->
      <div
        v-if="showGitFeatures && gitRootAvailable"
        class="my-auto w-px shrink-0 max-[640px]:my-0 max-[640px]:h-px max-[640px]:w-full"
        :class="compact ? 'mx-0.5 h-3.5 bg-base-content/10' : 'h-4 bg-base-content/15'"
        aria-hidden="true"
      />

      <!-- 工作树与分支：非 git 目录或远程联系人会话整块不渲染；窄屏改为竖排。
           横排时这一组吃剩余宽度，由分支名称截断让位，给左侧项目名保留最小可见宽度。 -->
      <div
        v-if="showGitFeatures && gitRootAvailable"
        class="flex h-full min-w-0 items-stretch max-[640px]:h-auto max-[640px]:w-full max-[640px]:flex-col"
      >
        <!-- 左段：工作树下拉 -->
        <PaiDropdown
          v-model="worktreeDropdownOpen"
          :disabled="worktreeEntries.length === 0 && !selectedWorktreePath"
          :teleport="dropdownTeleport"
          :teleport-to="dropdownTeleportTo"
          :match-trigger-width="false"
          root-class="h-full shrink-0 flex items-center max-[640px]:h-auto max-[640px]:w-full"
          panel-class="w-max max-w-[calc(100vw_-_1.5rem)]"
        >
          <template #trigger="{ toggle, open }">
            <button
              type="button"
              class="flex h-full items-center gap-1.5 transition-colors disabled:cursor-not-allowed disabled:opacity-60 max-[640px]:h-auto max-[640px]:w-full max-[640px]:py-2"
              :class="compact ? 'rounded-lg px-2 hover:bg-base-content/6' : 'px-3 hover:bg-base-200/60'"
              :disabled="worktreeEntries.length === 0 && !selectedWorktreePath"
              :title="t('chat.workspaceWorktreeLabel') + ': ' + (displayWorktreeName || t('chat.workspaceWorktreePlaceholder'))"
              @click="toggle"
            >
              <AppIcon name="git-fork" class="h-3.5 w-3.5 shrink-0 text-base-content/45" />
              <span v-if="!compact" class="shrink-0 text-xs font-medium text-base-content/45 select-none">
                {{ t("chat.workspaceWorktreeLabel") }}
              </span>
              <span class="max-w-[100px] truncate text-xs font-medium max-[640px]:max-w-none max-[640px]:min-w-0 max-[640px]:flex-1 max-[640px]:text-left" :class="displayWorktreeName ? (compact ? 'text-base-content/75' : 'text-base-content') : 'text-base-content/45'">
                {{ displayWorktreeName || t("chat.workspaceWorktreePlaceholder") }}
              </span>
              <AppIcon name="chevron-down"
                class="pointer-events-none h-3 w-3 shrink-0 text-base-content/40 transition-transform"
                :class="open ? 'rotate-180' : ''"
              />
            </button>
          </template>
          <template #default="{ close }">
            <OverlayScrollArea scroller-class="max-h-60 overscroll-contain" class="p-1">
              <button
                v-for="entry in worktreeEntries"
                :key="entry.path"
                type="button"
                class="flex w-full items-center gap-1.5 rounded-field px-2.5 py-2 text-left text-xs transition-colors"
                :class="isWorktreeEntrySelected(entry)
                  ? 'bg-base-200 font-medium'
                  : 'hover:bg-base-300/70'"
                :title="entry.path"
                @click="handleWorktreeSelect(entry, close)"
              >
                <span class="min-w-0 flex-1 truncate">
                  {{ entry.isMain ? t("chat.worktreeMain") : entry.name }}
                  <span v-if="entry.branch" class="opacity-50">· {{ entry.branch }}</span>
                  <span v-else-if="entry.detached" class="opacity-50">· (detached)</span>
                </span>
                <AppIcon name="check"
                  v-if="isWorktreeEntrySelected(entry)"
                  class="h-3 w-3 shrink-0 text-primary"
                />
              </button>
            </OverlayScrollArea>
            <div class="border-t border-base-300/70 p-1">
              <button
                type="button"
                class="flex w-full items-center gap-1.5 rounded-field px-2.5 py-2 text-left text-xs transition-colors hover:bg-base-300/70"
                @click="handleNewWorktree(close)"
              >
                <AppIcon name="folder-plus" class="h-4 w-4 shrink-0 opacity-60" />
                <span class="min-w-0 flex-1 truncate">{{ t("chat.worktreeNew") }}</span>
              </button>
            </div>
          </template>
        </PaiDropdown>

        <!-- 中间细分割线 -->
        <div
          class="my-auto w-px shrink-0 max-[640px]:my-0 max-[640px]:h-px max-[640px]:w-full"
          :class="compact ? 'mx-0.5 h-3.5 bg-base-content/10' : 'h-4 bg-base-content/15'"
        />

        <!-- 右段：分支下拉 -->
        <PaiDropdown
          v-model="branchDropdownOpen"
          :disabled="branchSwitchLocked || (branchEntries.length === 0 && !selectedBranch && !isCurrentHeadDetached)"
          :teleport="dropdownTeleport"
          :teleport-to="dropdownTeleportTo"
          :match-trigger-width="false"
          root-class="h-full min-w-0 flex-1 flex items-center max-[640px]:h-auto max-[640px]:w-full"
          panel-class="w-max max-w-[calc(100vw_-_1.5rem)]"
        >
          <template #trigger="{ toggle, open }">
            <button
              type="button"
              class="flex h-full min-w-0 flex-1 items-center gap-1.5 transition-colors disabled:cursor-not-allowed disabled:opacity-60 max-[640px]:h-auto max-[640px]:w-full max-[640px]:py-2"
              :class="compact ? 'rounded-lg px-2 hover:bg-base-content/6' : 'px-3 hover:bg-base-200/60'"
              :disabled="branchSwitchLocked || (branchEntries.length === 0 && !selectedBranch && !isCurrentHeadDetached)"
              :title="t('chat.workspaceBranchLabel') + ': ' + (displayBranchName || t('chat.workspaceBranchPlaceholder'))"
              @click="toggle"
            >
              <AppIcon name="git-branch" class="h-3.5 w-3.5 shrink-0 text-base-content/45" />
              <span v-if="!compact" class="shrink-0 text-xs font-medium text-base-content/45 select-none">
                {{ t("chat.workspaceBranchLabel") }}
              </span>
              <span class="min-w-0 flex-1 max-w-[140px] truncate text-xs font-medium max-[640px]:max-w-none" :class="displayBranchName ? (isCurrentHeadDetached ? 'text-warning font-semibold' : 'text-base-content') : 'text-base-content/45'">
                {{ displayBranchName || (branchLoading ? t("common.loading") : t("chat.workspaceBranchPlaceholder")) }}
              </span>
              <AppIcon name="chevron-down"
                class="pointer-events-none h-3 w-3 shrink-0 text-base-content/40 transition-transform"
                :class="open ? 'rotate-180' : ''"
              />
            </button>
          </template>
          <template #default="{ close }">
            <OverlayScrollArea scroller-class="max-h-48 overscroll-contain" class="p-1">
              <GitTree
                v-if="branchTreeNodes.length > 0"
                :nodes="branchTreeNodes"
                default-expanded
                :default-collapsed-keys="['header:remote']"
                @row-click="(row) => onBranchRowClick(row, close)"
              >
                <template #row="{ row }">
                  <template v-if="row.node.data.kind === 'header'">
                    <span class="min-w-0 truncate font-medium opacity-60">{{ row.node.data.text }}</span>
                  </template>
                  <template v-else-if="row.node.data.kind === 'folder'">
                    <AppIcon name="folder" class="h-3 w-3 shrink-0 opacity-60" />
                    <span class="min-w-0 flex-1 truncate font-medium opacity-70">{{ row.node.data.name }}</span>
                  </template>
                  <template v-else>
                    <AppIcon name="git-branch"
                      class="h-3 w-3 shrink-0"
                      :class="row.node.data.isCurrent ? 'text-primary' : 'opacity-60'"
                    />
                    <span class="min-w-0 flex-1 truncate" :class="row.node.data.disabled ? 'opacity-40' : ''">
                      {{ row.node.data.label }}
                    </span>
                    <span
                      v-if="row.node.data.disabled"
                      class="shrink-0 text-xs opacity-50"
                      :title="row.node.data.worktreePath"
                    >
                      {{ t("chat.branchOccupied") }}
                    </span>
                    <span v-else-if="row.node.data.timeText" class="shrink-0 text-xs opacity-50">
                      {{ row.node.data.timeText }}
                    </span>
                    <AppIcon name="check" v-if="row.node.data.isSelected" class="h-3 w-3 shrink-0 text-primary" />
                  </template>
                </template>
              </GitTree>
              <div v-else class="px-2 py-2 text-xs opacity-50">{{ t("gitPanel.noBranches") }}</div>
            </OverlayScrollArea>
          </template>
        </PaiDropdown>
      </div>
      </div>
      <PaiDirectoryPicker
        v-if="compact && !hideAddWorkspace && localFileSystemAvailable"
        class="ml-auto shrink-0"
        :model-value="mainPath"
        :placeholder="t('chat.draftWorkspacePlaceholder')"
        @select="onSecondaryDirectoryPicked"
      >
        <template #trigger>
          <button
            type="button"
            class="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg text-base-content/55 transition-colors hover:bg-base-content/6 hover:text-base-content"
            :title="t('chat.addOtherProject')"
            :aria-label="t('chat.addOtherProject')"
          >
            <AppIcon name="plus" class="h-4 w-4 shrink-0" />
          </button>
        </template>
      </PaiDirectoryPicker>
    </div>

    <!-- 权限 + 额外目录胶囊 + 添加目录：compact 且无额外目录时整行省略 -->
    <div
      v-if="!compact || secondaryPaths.length > 0"
      class="flex w-full flex-wrap items-center gap-2"
      :class="compact ? 'justify-start' : 'justify-center'"
    >
      <div
        v-if="!compact && !hideAccessRow"
        class="flex shrink-0 items-center rounded-selector border border-base-content/10 bg-base-content/5 p-0.5"
      >
        <button
          v-for="accessOption in accessOptions"
          :key="accessOption"
          type="button"
          class="rounded-selector px-3.5 py-2 text-xs font-medium leading-none transition-colors"
          :class="access === accessOption
            ? 'bg-base-100 text-base-content'
            : 'text-base-content/55 hover:text-base-content'"
          @click="emit('update:access', accessOption)"
        >
          {{ t(`config.tools.workspaceAccess${ACCESS_LABEL_KEY[accessOption]}`) }}
        </button>
      </div>

      <!-- 额外目录胶囊 + 提及其他项目：同排，少数同行，放不下自动折到下一行居中 -->
      <!-- 高度与左侧权限分段器一致（34px = 边框 2 + 内边距 4 + 按钮 28） -->
      <div class="flex flex-wrap items-center justify-center gap-1.5">
        <div
          v-for="secPath in secondaryPaths"
          :key="secPath"
          class="group flex h-[34px] max-w-full items-center gap-1 rounded-full border border-base-300 bg-base-100 px-3 text-xs"
          :title="secPath"
        >
          <AppIcon name="folder-open" class="h-3 w-3 shrink-0 text-base-content/45" />
          <span class="max-w-[10rem] truncate font-medium text-base-content">{{ secondaryDisplayName(secPath) }}</span>
          <button
            type="button"
            class="btn btn-ghost btn-xs btn-circle h-6 w-6 min-h-6 px-0 text-base-content/40 hover:text-error"
            :title="t('common.delete')"
            @click="emit('removeSecondary', secPath)"
          >
            <AppIcon name="close" class="h-3 w-3" />
          </button>
        </div>
        <PaiDirectoryPicker
          v-if="!compact && !hideAddWorkspace && localFileSystemAvailable"
          class="shrink-0"
          :model-value="mainPath"
          :placeholder="t('chat.draftWorkspacePlaceholder')"
          @select="onSecondaryDirectoryPicked"
        >
          <template #trigger>
            <button
              type="button"
              class="flex h-[34px] shrink-0 items-center gap-1 rounded-full border border-dashed border-base-300 bg-base-100 px-3 text-xs font-medium text-base-content/55 transition-colors hover:border-primary/40 hover:bg-primary/10 hover:text-primary"
              :title="t('chat.addOtherProject')"
            >
              <AppIcon name="folder-plus" class="h-3 w-3 shrink-0 opacity-70" />
              <span>{{ t("chat.addOtherProject") }}</span>
            </button>
          </template>
        </PaiDirectoryPicker>
      </div>
    </div>

    <div v-if="gitCheckMessage" class="w-full text-center text-xs leading-tight text-error">
      {{ gitCheckMessage }}
    </div>
    <div v-else-if="checkoutError" class="w-full text-center text-xs leading-tight text-error">
      {{ checkoutError }}
    </div>
    <div v-else-if="branchSwitchLocked" class="w-full text-center text-xs leading-tight text-warning">
      {{ branchLockedReason }}
    </div>

    <!-- 新建工作树子弹窗：基分支 + 名称，确认后立即 git worktree add 并选中新树 -->
    <Teleport :to="dropdownTeleportTo" :disabled="!dropdownTeleport">
      <dialog
        class="modal z-[1100]"
        :class="{ 'modal-open': newWorktreeOpen }"
        :open="newWorktreeOpen"
        @close="newWorktreeOpen = false"
        @cancel.prevent="newWorktreeOpen = false"
        @keydown.esc.prevent="newWorktreeOpen = false"
      >
        <div class="modal-box w-full max-w-md border border-base-content/10 bg-base-100 shadow-2xl">
          <h3 class="text-sm font-semibold">{{ t("chat.worktreeNewTitle") }}</h3>
          <div class="mt-3 flex flex-col gap-3">
            <div class="join w-full" role="radiogroup">
              <button
                type="button"
                role="radio"
                class="join-item btn btn-md flex-1"
                :class="newWorktreeMode === 'base' ? 'btn-primary' : 'bg-base-200 border-base-300'"
                :aria-checked="newWorktreeMode === 'base'"
                @click="onNewWorktreeModeChange('base')"
              >
                {{ t("chat.worktreeNewBase") }}
              </button>
              <button
                type="button"
                role="radio"
                class="join-item btn btn-md flex-1"
                :class="newWorktreeMode === 'target' ? 'btn-primary' : 'bg-base-200 border-base-300'"
                :aria-checked="newWorktreeMode === 'target'"
                @click="onNewWorktreeModeChange('target')"
              >
                {{ t("chat.worktreeNewTarget") }}
              </button>
            </div>
            <div class="flex flex-col gap-1">
              <span class="text-xs text-base-content/60">{{ t(newWorktreeBranchLabelKey) }}</span>
              <PaiDropdown
                v-model="newWorktreeBaseOpen"
                :teleport="dropdownTeleport"
                :teleport-to="dropdownTeleportTo"
                root-class="w-full"
                panel-class="w-full"
              >
                <template #trigger="{ toggle }">
                  <button
                    type="button"
                    class="btn btn-md w-full justify-between font-normal"
                    @click="toggle"
                  >
                    <span class="min-w-0 truncate">{{ newWorktreeBase || "—" }}</span>
                    <AppIcon name="chevron-down" class="size-3 shrink-0 opacity-50" />
                  </button>
                </template>
                <template #default>
                  <OverlayScrollArea class="p-1" scroller-class="max-h-64 overscroll-contain">
                    <GitBranchPicker
                      :repo-root="newWorktreeRepoRoot"
                      mode="select"
                      :show-remote="false"
                      :disable-occupied="newWorktreeMode === 'target'"
                      :selected="newWorktreeBase"
                      @select="onNewWorktreeBaseSelect"
                      @error="(message) => (newWorktreeError = message)"
                    />
                  </OverlayScrollArea>
                </template>
              </PaiDropdown>
            </div>
            <label class="flex flex-col gap-1">
              <span class="text-xs text-base-content/60">{{ t("chat.worktreeNewName") }}</span>
              <input
                ref="newWorktreeInputRef"
                v-model="newWorktreeName"
                type="text"
                class="input input-bordered input-sm w-full"
                :placeholder="t(newWorktreeNamePlaceholderKey)"
                @keydown.enter.prevent="confirmNewWorktree"
              />
              <span v-if="newWorktreeName.trim()" class="text-xs text-base-content/40 font-mono truncate block">
                .pai/.worktree/{{ newWorktreeName.trim() }}
              </span>
            </label>
            <div v-if="newWorktreeError" class="rounded-field bg-error/10 px-3 py-2 text-xs text-error">
              {{ newWorktreeError }}
            </div>
          </div>
          <div class="mt-4 flex justify-end gap-2">
            <button class="btn btn-md btn-ghost" type="button" :disabled="newWorktreeBusy" @click="newWorktreeOpen = false">
              {{ t("common.cancel") }}
            </button>
            <button class="btn btn-md btn-primary" type="button" :disabled="newWorktreeBusy" @click="confirmNewWorktree">
              {{ newWorktreeBusy ? t("common.saving") : t("common.confirm") }}
            </button>
          </div>
        </div>
        <form method="dialog" class="modal-backdrop">
          <button @click.prevent="newWorktreeOpen = false">close</button>
        </form>
      </dialog>
    </Teleport>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "./AppIcon.vue";
import PaiDropdown from "./PaiDropdown.vue";
import OverlayScrollArea from "./OverlayScrollArea.vue";
import PaiDirectoryPicker from "./PaiDirectoryPicker.vue";
import GitBranchPicker from "../../file-reader/components/GitBranchPicker.vue";
import GitTree, { type GitTreeFlatRow, type GitTreeNode } from "../../file-reader/components/GitTree.vue";
import { buildBranchTree, sortBranchesForDisplay, type BranchTreeNode } from "../../file-reader/git-branch-order";
import { formatRecentRelativeTime } from "../utils/relative-time";
import type { ShellWorkspaceAccess, ShellWorkMode } from "../../../types/app";
import {
  getTransportCapabilities,
  createWorkspaceProject,
  WorkspaceProjectCreationError,
  gitPanelBranchList,
  gitPanelCheckout,
  gitPanelCheckoutCheck,
  gitPanelHeadState,
  gitPanelWorktrees,
  gitPanelWorktreeAdd,
  type GitPanelBranchEntry,
  type GitPanelWorktreeEntry,
} from "../../../services/tauri-api";
import {
  defaultWorkspaceNameFromPath,
  isAssistantSpacePath,
  normalizeWorkspacePathKey,
  stripExtendedPathPrefix,
} from "../../../utils/shell-workspaces";

type WorkspaceOption = {
  id: string;
  name: string;
  path: string;
  access: ShellWorkspaceAccess;
};

const ACCESS_LABEL_KEY: Record<ShellWorkspaceAccess, string> = {
  approval: "Approval",
  read_only: "ReadOnly",
  full_access: "FullAccess",
};

const props = withDefaults(defineProps<{
  mainPath: string;
  secondaryPaths?: string[];
  access: ShellWorkspaceAccess;
  /** 可选权限档：本地会话给审计/完全，远程会话给只读/完全 */
  accessOptions?: ShellWorkspaceAccess[];
  /** 隐藏卡片内置的权限分段器（悬浮条工作区面板的权限由胶囊左段三档接管） */
  hideAccessRow?: boolean;
  /** 紧凑双行模式：去除工作区条外框，把「提及其他项目」收进同一工具行 */
  compact?: boolean;
  workMode?: ShellWorkMode;
  selectedBranch?: string;
  /** 当前选中的工作树路径（主树=仓库根/空串）；空串表示跟随主工作树 */
  selectedWorktreePath?: string;
  availableWorkspaces?: WorkspaceOption[];
  hideAddWorkspace?: boolean;
  dropdownTeleport?: boolean;
  dropdownTeleportTo?: string;
  /** 检出分支后同步「本会话工作分支」记录 */
  syncWorkspaceBranch?: (workspacePath: string) => Promise<void>;
  gitRootCheck?: (path: string) => Promise<boolean>;
  /** 远程联系人会话没有本地仓库可切：不渲染工作树/分支选择器，也不发起 git 查询 */
  showGitFeatures?: boolean;
  /** 保存中：回执到达前锁定交互，避免连续操作叠加 */
  busy?: boolean;
}>(), {
  secondaryPaths: () => [],
  accessOptions: () => ["approval", "full_access"],
  hideAccessRow: false,
  compact: false,
  workMode: "directory",
  selectedBranch: "",
  selectedWorktreePath: "",
  availableWorkspaces: () => [],
  hideAddWorkspace: false,
  dropdownTeleport: true,
  dropdownTeleportTo: "body",
  showGitFeatures: true,
  busy: false,
});

const emit = defineEmits<{
  (e: "update:mainPath", value: string): void;
  (e: "update:access", value: ShellWorkspaceAccess): void;
  (e: "update:workMode", value: ShellWorkMode): void;
  (e: "update:branch", value: string): void;
  /** 选中某个已有工作树（主树或链接树）：调用方据此绑定工作树目录 */
  (e: "update:worktreePath", payload: { worktreePath: string; branch: string; isMain: boolean }): void;
  (e: "addSecondary", path: string): void;
  (e: "removeSecondary", path: string): void;
}>();

const { t } = useI18n();

const localFileSystemAvailable = getTransportCapabilities().localFileSystem;
const mainDropdownOpen = ref(false);
const worktreeDropdownOpen = ref(false);
const branchDropdownOpen = ref(false);

const gitRootAvailable = ref(false);
const gitCheckMessage = ref("");
const checkoutError = ref("");
const branchLoading = ref(false);
const rebaseInProgress = ref(false);
const worktreeEntries = ref<GitPanelWorktreeEntry[]>([]);
const branchEntries = ref<GitPanelBranchEntry[]>([]);
const worktreeBranchMap = ref<Record<string, string>>({});

function isSamePath(a?: string, b?: string): boolean {
  const normA = normalizeWorkspacePathKey(a);
  const normB = normalizeWorkspacePathKey(b);
  if (!normA || !normB) return false;
  return normA === normB;
}

/** 分支操作的目标目录：选中的工作树（未选或为主树时回退到主目录） */
const effectiveTargetWorktreePath = computed(() => {
  const selected = stripExtendedPathPrefix(String(props.selectedWorktreePath || "").trim());
  const main = stripExtendedPathPrefix(String(props.mainPath || "").trim());
  if (selected && !isSamePath(selected, main)) {
    return selected;
  }
  return main;
});

/** 当前工作树是否处于 detached HEAD（游离 HEAD）状态 */
const isCurrentHeadDetached = computed(() => {
  const target = effectiveTargetWorktreePath.value;
  if (!target || worktreeEntries.value.length === 0) return false;
  const entry = worktreeEntries.value.find((e) => isSamePath(e.path, target));
  if (entry) {
    return Boolean(entry.detached);
  }
  return branchEntries.value.length > 0 && !branchEntries.value.some((b) => b.isCurrent);
});

/** 当前分支名称展示：游离 HEAD 明确标出 (detached) */
const displayBranchName = computed(() => {
  if (isCurrentHeadDetached.value) {
    return "(detached)";
  }
  return String(props.selectedBranch || "").trim();
});

/** 工作树下拉触发器显示：主树显示「主工作树」，链接树显示目录名 */
const displayWorktreeName = computed(() => {
  const selected = stripExtendedPathPrefix(String(props.selectedWorktreePath || "").trim());
  const main = stripExtendedPathPrefix(String(props.mainPath || "").trim());
  const entries = worktreeEntries.value || [];
  if (entries.length === 0) return "";
  
  if (!selected || isSamePath(selected, main)) {
    const mainEntry = entries.find((e) => e.isMain || isSamePath(e.path, main));
    return mainEntry?.isMain ? t("chat.worktreeMain") : (mainEntry?.name || t("chat.worktreeMain"));
  }
  
  const entry = entries.find((item) => isSamePath(item.path, selected));
  if (entry) {
    return entry.isMain ? t("chat.worktreeMain") : entry.name;
  }
  return defaultWorkspaceNameFromPath(selected) || selected;
});

function isWorktreeEntrySelected(entry: GitPanelWorktreeEntry): boolean {
  const selected = stripExtendedPathPrefix(String(props.selectedWorktreePath || "").trim());
  const main = stripExtendedPathPrefix(String(props.mainPath || "").trim());
  if (!selected || isSamePath(selected, main)) {
    return entry.isMain || isSamePath(entry.path, main);
  }
  return isSamePath(entry.path, selected);
}

function handleWorktreeSelect(entry: GitPanelWorktreeEntry, close: () => void) {
  if (props.busy) return;
  close();
  checkoutError.value = "";
  const isMain = Boolean(entry.isMain || isSamePath(entry.path, props.mainPath));
  const worktreePath = isMain ? "" : entry.path;
  const workMode: ShellWorkMode = isMain ? "directory" : "worktree";
  const branch = String(entry.branch || "").trim();

  emit("update:worktreePath", {
    worktreePath: entry.path,
    branch,
    isMain,
  });
  emit("update:workMode", workMode);
  if (branch) {
    emit("update:branch", branch);
  } else {
    emit("update:branch", "");
  }
  void nextTick(() => {
    void loadBranches(entry.path);
  });
}

const displayMainName = computed(() => {
  const path = stripExtendedPathPrefix(String(props.mainPath || "").trim());
  if (!path) return "";
  const found = props.availableWorkspaces.find((opt) => isSamePath(opt.path, path));
  if (found) return found.name;
  return defaultWorkspaceNameFromPath(path) || path;
});

/** 项目下拉的搜索词：每次打开都清空，免得上次的过滤条件留在框里 */
const mainOptionQuery = ref("");

/** 项目候选：助理空间不算项目，它由下拉底部的「不关联项目」这一档承担 */
const projectWorkspaceOptions = computed(() =>
  props.availableWorkspaces.filter((option) => !isAssistantSpacePath(option.path)),
);

const filteredMainWorkspaceOptions = computed(() => {
  const query = mainOptionQuery.value.trim().toLowerCase();
  if (!query) return projectWorkspaceOptions.value;
  return projectWorkspaceOptions.value.filter((option) => {
    return String(option.name || "").toLowerCase().includes(query)
      || String(option.path || "").toLowerCase().includes(query);
  });
});

/** 主目录为空或等于助理空间时：下拉与触发器都按「不关联项目」显示 */
const isAssistantSpaceSelected = computed(() =>
  isAssistantSpacePath(props.mainPath) || !String(props.mainPath || "").trim(),
);

/** 分支锁定原因非空时，分支下拉整体禁用并显示原因 */
const branchSwitchLocked = computed(() => Boolean(String(branchLockedReason.value || "").trim()));
const branchLockedReason = computed(() => (rebaseInProgress.value ? t("chat.workspaceBranchRebasing") : ""));

function secondaryDisplayName(path: string): string {
  const normalized = stripExtendedPathPrefix(String(path || "").trim());
  const found = props.availableWorkspaces.find((opt) => isSamePath(opt.path, normalized));
  if (found) return found.name;
  return defaultWorkspaceNameFromPath(normalized) || normalized;
}

function handleMainSelect(path: string, close: () => void) {
  if (props.busy) return;
  close();
  void nextTick(() => emit("update:mainPath", path));
}

const showNewProject = ref(false);
const newProjectName = ref("");
const newProjectError = ref("");
const creatingProject = ref(false);
const newProjectInput = ref<HTMLInputElement | null>(null);

function openNewProject() {
  if (props.busy || creatingProject.value) return;
  newProjectName.value = "";
  newProjectError.value = "";
  showNewProject.value = true;
  void nextTick(() => newProjectInput.value?.focus());
}

function cancelNewProject() {
  if (creatingProject.value) return;
  showNewProject.value = false;
  newProjectName.value = "";
  newProjectError.value = "";
}

function closeMainDropdown() {
  mainDropdownOpen.value = false;
}

async function confirmNewProject() {
  const name = newProjectName.value.trim();
  if (props.busy || creatingProject.value || !name) return;
  creatingProject.value = true;
  newProjectError.value = "";
  try {
    const project = await createWorkspaceProject(name);
    showNewProject.value = false;
    handleMainSelect(project.path, closeMainDropdown);
  } catch (error) {
    if (error instanceof WorkspaceProjectCreationError) {
      const keys = {
        invalidName: "chat.workspaceProjectInvalidName",
        alreadyExists: "chat.workspaceProjectAlreadyExists",
        unavailable: "chat.workspaceProjectUnavailable",
        internal: "chat.workspaceProjectFailed",
      } as const;
      newProjectError.value = t(keys[error.kind]);
    } else {
      newProjectError.value = t("chat.workspaceProjectFailed");
    }
    console.warn("[工作区] 新建项目失败", error);
  } finally {
    creatingProject.value = false;
  }
}

watch(mainDropdownOpen, (open) => {
  if (!open) {
    showNewProject.value = false;
    newProjectName.value = "";
    newProjectError.value = "";
  }
});

// ========== Git 状态加载与切换 ==========

async function refreshRebaseState(path: string) {
  const normalized = stripExtendedPathPrefix(String(path || "").trim());
  if (!normalized) {
    rebaseInProgress.value = false;
    return;
  }
  try {
    const state = await gitPanelHeadState(normalized);
    rebaseInProgress.value = Boolean(state?.rebaseInProgress);
  } catch {
    rebaseInProgress.value = false;
  }
}

async function loadWorktrees(repoRoot: string) {
  const normalized = stripExtendedPathPrefix(String(repoRoot || "").trim());
  if (!normalized) {
    worktreeEntries.value = [];
    worktreeBranchMap.value = {};
    return;
  }
  try {
    const result = await gitPanelWorktrees(normalized, normalized);
    const entries = result.worktrees || [];
    worktreeEntries.value = entries;
    const map: Record<string, string> = {};
    for (const entry of entries) {
      // 主树占用的分支同样算占用，避免在链接工作树内切成主树当前分支引发冲突
      const branch = String(entry.branch || "").trim().toLowerCase();
      const worktreePath = String(entry.path || "").trim();
      if (!branch || !worktreePath) continue;
      map[branch] = worktreePath;
    }
    worktreeBranchMap.value = map;
  } catch (error) {
    console.warn("[工作区] 获取工作树列表失败:", { path: normalized, error });
    worktreeEntries.value = [];
    worktreeBranchMap.value = {};
  }
}

let branchSeq = 0;
async function loadBranches(targetPath: string) {
  const seq = ++branchSeq;
  const normalized = stripExtendedPathPrefix(String(targetPath || "").trim());
  if (!normalized) {
    branchEntries.value = [];
    checkoutError.value = "";
    return;
  }
  branchLoading.value = true;
  await refreshRebaseState(normalized);
  try {
    const entries = await gitPanelBranchList(normalized);
    if (seq !== branchSeq) return;
    branchEntries.value = entries;
    const current = entries.find((e) => e.isCurrent)?.name;
    const currentName = String(current || "").trim();
    if (currentName) {
      if (currentName.toLowerCase() !== String(props.selectedBranch || "").trim().toLowerCase()) {
        emit("update:branch", currentName);
      }
    } else if (entries.some((e) => e.isCurrent === false)) {
      // 游离 HEAD：没有 current 分支，清空选中分支名避免残留旧分支
      if (String(props.selectedBranch || "").trim()) {
        emit("update:branch", "");
      }
    }
  } catch (error) {
    if (seq !== branchSeq) return;
    branchEntries.value = [];
    console.warn("[工作区] 加载分支失败:", { path: normalized, error });
  } finally {
    if (seq === branchSeq) branchLoading.value = false;
  }
}

let gitCheckSeq = 0;
async function runGitRootCheck(main: string) {
  const seq = ++gitCheckSeq;
  const normalized = stripExtendedPathPrefix(String(main || "").trim());
  if (!normalized || !props.showGitFeatures) {
    gitRootAvailable.value = false;
    gitCheckMessage.value = "";
    checkoutError.value = "";
    worktreeEntries.value = [];
    branchEntries.value = [];
    worktreeBranchMap.value = {};
    return;
  }
  checkoutError.value = "";
  let available = false;
  try {
    if (props.gitRootCheck) {
      available = await props.gitRootCheck(normalized);
    } else {
      const entries = await gitPanelBranchList(normalized);
      available = entries.length > 0;
    }
  } catch {
    available = false;
  }
  if (seq !== gitCheckSeq) return;
  gitRootAvailable.value = available;
  if (available) {
    await loadWorktrees(normalized);
    await loadBranches(effectiveTargetWorktreePath.value);
  } else {
    worktreeEntries.value = [];
    branchEntries.value = [];
    worktreeBranchMap.value = {};
  }
}

// ========== 分支树节点构建 ==========

type BranchRowData =
  | { kind: "header"; text: string }
  | { kind: "folder"; name: string }
  | {
      kind: "branch";
      name: string;
      label: string;
      isCurrent: boolean;
      timeText: string;
      worktreePath: string;
      disabled: boolean;
      isSelected: boolean;
    };

function occupiedWorktreePathOf(branchName: string): string {
  const map = worktreeBranchMap.value || {};
  const occupied = String(map[String(branchName || "").trim().toLowerCase()] || "");
  if (!occupied) return "";
  // 当前生效的目标工作树检出该分支是正常状态，不算占用
  const currentTarget = effectiveTargetWorktreePath.value;
  if (isSamePath(occupied, currentTarget)) return "";
  return occupied;
}

function toGitTreeNodes(
  nodes: BranchTreeNode<GitPanelBranchEntry>[],
  scope: "local" | "remote",
  nowMs: number,
): GitTreeNode<BranchRowData>[] {
  const selected = String(props.selectedBranch || "").trim().toLowerCase();
  return nodes.map((node) => {
    if (node.kind === "branch") {
      const entry = node.branch;
      const occupiedPath = occupiedWorktreePathOf(entry.name);
      return {
        key: `${scope}:${entry.name}`,
        title: entry.name,
        interactive: !occupiedPath,
        data: {
          kind: "branch" as const,
          name: entry.name,
          label: node.label,
          isCurrent: Boolean(entry.isCurrent),
          timeText: formatRecentRelativeTime(entry.committerDate, nowMs, t),
          worktreePath: occupiedPath,
          disabled: Boolean(occupiedPath),
          isSelected: entry.name.trim().toLowerCase() === selected,
        },
      };
    }
    return {
      key: `folder:${scope}:${node.path}`,
      interactive: false,
      data: { kind: "folder" as const, name: node.name },
      children: toGitTreeNodes(node.children, scope, nowMs),
    };
  });
}

const branchTreeNodes = computed<GitTreeNode<BranchRowData>[]>(() => {
  const entries = branchEntries.value || [];
  if (entries.length === 0) return [];
  const nowMs = Date.now();
  const roots: GitTreeNode<BranchRowData>[] = [];
  const local = entries.filter((entry) => !entry.isRemote);
  const remote = entries.filter((entry) => entry.isRemote);
  if (local.length > 0) {
    roots.push({
      key: "header:local",
      interactive: false,
      data: { kind: "header", text: t("gitPanel.localBranches") },
      children: toGitTreeNodes(buildBranchTree(sortBranchesForDisplay(local)), "local", nowMs),
    });
  }
  if (remote.length > 0) {
    roots.push({
      key: "header:remote",
      interactive: false,
      data: { kind: "header", text: t("gitPanel.remoteBranches") },
      children: toGitTreeNodes(buildBranchTree(sortBranchesForDisplay(remote)), "remote", nowMs),
    });
  }
  return roots;
});

async function onBranchRowClick(row: GitTreeFlatRow<BranchRowData>, close: () => void) {
  if (props.busy) return;
  const data = row.node.data;
  if (data.kind !== "branch" || data.disabled) return;
  close();
  const normalized = String(data.name || "").trim();
  if (!normalized) return;
  if (normalized.toLowerCase() === String(props.selectedBranch || "").trim().toLowerCase()) return;

  const target = effectiveTargetWorktreePath.value;
  if (!gitRootAvailable.value || !target) {
    emit("update:branch", normalized);
    return;
  }

  branchLoading.value = true;
  checkoutError.value = "";
  try {
    const check = await gitPanelCheckoutCheck(target, normalized);
    const dirtyPaths: string[] = (check as unknown as { dirtyPaths: string[] }).dirtyPaths || [];
    if (Array.isArray(dirtyPaths) && dirtyPaths.length > 0) {
      const preview = dirtyPaths.slice(0, 3).join(", ");
      const more = dirtyPaths.length > 3 ? t("chat.workspaceBranchDirtyMore", { count: dirtyPaths.length - 3 }) : "";
      const detail = preview ? t("chat.workspaceBranchDirtyDetail", { preview, more }) : "";
      checkoutError.value = t("chat.workspaceBranchDirtyBlocked", { detail });
      return;
    }
    const result = await gitPanelCheckout(target, normalized);
    if (result.exitCode !== 0) {
      const message = (result.stderr || result.stdout || "").trim() || "切换分支失败";
      checkoutError.value = t("chat.workspaceBranchCheckoutFailed", { message });
      return;
    }
    // 会话内自己切的分支：按目标目录同步记录
    await props.syncWorkspaceBranch?.(target);
    emit("update:branch", normalized);
    // 重新获取分支列表与工作树列表
    await loadBranches(target);
    await loadWorktrees(props.mainPath);
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    checkoutError.value = t("chat.workspaceBranchCheckFailed", { message });
  } finally {
    branchLoading.value = false;
  }
}

// ========== 新建工作树子弹窗 ==========

const newWorktreeOpen = ref(false);
const newWorktreeInputRef = ref<HTMLInputElement | null>(null);
/** 分支语义：base=从基分支派生新分支；target=直接检出已有分支 */
const newWorktreeMode = ref<"base" | "target">("base");
const newWorktreeName = ref("");
const newWorktreeBase = ref("");
const newWorktreeBaseOpen = ref(false);
const newWorktreeBusy = ref(false);
const newWorktreeError = ref("");

/** 同一时间只允许一个下拉展开：主目录 / 工作树 / 分支 / 新建工作树的基分支互相关闭对方 */
watch([mainDropdownOpen, worktreeDropdownOpen, branchDropdownOpen, newWorktreeBaseOpen], () => {
  const openOne = mainDropdownOpen.value
    ? mainDropdownOpen
    : worktreeDropdownOpen.value
      ? worktreeDropdownOpen
      : branchDropdownOpen.value
        ? branchDropdownOpen
        : newWorktreeBaseOpen.value
          ? newWorktreeBaseOpen
          : null;
  if (!openOne) return;
  if (openOne === mainDropdownOpen && mainOptionQuery.value) mainOptionQuery.value = "";
  for (const target of [mainDropdownOpen, worktreeDropdownOpen, branchDropdownOpen, newWorktreeBaseOpen]) {
    if (target !== openOne && target.value) target.value = false;
  }
}, { flush: "sync" });

const newWorktreeBranchLabelKey = computed(() =>
  newWorktreeMode.value === "target" ? "chat.worktreeNewTarget" : "chat.worktreeNewBase",
);
const newWorktreeNamePlaceholderKey = computed(() =>
  newWorktreeMode.value === "target" ? "chat.worktreeNewNamePlaceholderTarget" : "chat.worktreeNewNamePlaceholder",
);

/** 基分支候选来自主仓库：即使当前处于工作树，也要回主树取分支列表 */
const newWorktreeRepoRoot = computed(() =>
  resolveMainRepoRoot(stripExtendedPathPrefix(String(props.mainPath || "").trim())),
);

function onNewWorktreeModeChange(mode: "base" | "target") {
  if (newWorktreeMode.value === mode) return;
  newWorktreeMode.value = mode;
  // 两种模式下分支的语义不同（基点 vs 检出目标），清掉旧选中避免误用
  newWorktreeBase.value = "";
  newWorktreeError.value = "";
}

function onNewWorktreeBaseSelect(name: string) {
  newWorktreeBase.value = name;
  newWorktreeBaseOpen.value = false;
  // 目标分支模式下工作树名称只作目录名，默认取分支名免去重复输入
  if (newWorktreeMode.value === "target" && !String(newWorktreeName.value || "").trim()) {
    newWorktreeName.value = name;
  }
}

function handleNewWorktree(close: () => void) {
  close();
  newWorktreeMode.value = "base";
  newWorktreeName.value = "";
  newWorktreeBase.value = String(props.selectedBranch || "").trim() || (branchEntries.value.find((b) => !b.isRemote)?.name || "");
  newWorktreeError.value = "";
  newWorktreeOpen.value = true;
  void nextTick(() => {
    newWorktreeInputRef.value?.focus();
  });
}

function resolveMainRepoRoot(path: string): string {
  const normalized = stripExtendedPathPrefix(String(path || "").trim()).replace(/[\\/]+$/, "");
  if (!normalized) return "";
  const lower = normalized.replace(/\\/g, "/").toLowerCase();
  for (const marker of ["/.pai/.worktree/", "/.pai/worktree/"]) {
    const idx = lower.indexOf(marker);
    if (idx !== -1) {
      return normalized.slice(0, idx);
    }
  }
  return normalized;
}

function newWorktreeTargetPath(name: string): string {
  const rawMain = stripExtendedPathPrefix(String(props.mainPath || "").trim());
  const main = resolveMainRepoRoot(rawMain);
  if (!main) return "";
  const sep = main.includes("\\") ? "\\" : "/";
  const suffix = String(name || "").trim();
  return `${main}${sep}.pai${sep}.worktree${sep}${suffix}`;
}

async function confirmNewWorktree() {
  if (props.busy) return;
  const name = String(newWorktreeName.value || "").trim();
  const base = String(newWorktreeBase.value || "").trim();
  const isTarget = newWorktreeMode.value === "target";
  if (!name || !base) {
    newWorktreeError.value = t(isTarget ? "chat.worktreeNewMissingTarget" : "chat.worktreeNewMissing");
    return;
  }
  const repoRoot = newWorktreeRepoRoot.value;
  const path = newWorktreeTargetPath(name);
  if (!repoRoot || !path) {
    newWorktreeError.value = t("chat.worktreeNewFailed", { message: "无法推导工作树路径" });
    return;
  }
  newWorktreeBusy.value = true;
  newWorktreeError.value = "";
  try {
    const result = await gitPanelWorktreeAdd({
      repoRoot,
      path,
      // 目标分支模式下不再派生新分支，name 仅作目录名，branch 留空
      branch: isTarget ? "" : name,
      baseBranch: base,
      checkoutExisting: isTarget,
    });
    newWorktreeOpen.value = false;
    await loadWorktrees(repoRoot);
    emit("update:worktreePath", {
      worktreePath: result.path,
      branch: result.branch,
      isMain: false,
    });
    emit("update:workMode", "worktree");
    emit("update:branch", result.branch);
    void loadBranches(result.path);
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    newWorktreeError.value = t("chat.worktreeNewFailed", { message });
  } finally {
    newWorktreeBusy.value = false;
  }
}

// ========== 目录选择 ==========

function onMainDirectoryPicked(pickedPath: string) {
  if (props.busy) return;
  const path = stripExtendedPathPrefix(String(pickedPath || "").trim());
  if (!path) return;
  handleMainSelect(path, () => {});
}

function onSecondaryDirectoryPicked(pickedPath: string) {
  const path = stripExtendedPathPrefix(String(pickedPath || "").trim());
  if (!path) return;
  emit("addSecondary", path);
}

// ========== 监听 ==========

watch(
  () => props.mainPath,
  (next) => {
    mainDropdownOpen.value = false;
    worktreeDropdownOpen.value = false;
    branchDropdownOpen.value = false;
    void runGitRootCheck(next);
  },
  { immediate: true },
);

watch(
  () => props.showGitFeatures,
  () => {
    void runGitRootCheck(props.mainPath);
  },
);

watch(
  () => effectiveTargetWorktreePath.value,
  (nextTarget, prevTarget) => {
    worktreeDropdownOpen.value = false;
    if (props.showGitFeatures && gitRootAvailable.value && nextTarget && !isSamePath(nextTarget, prevTarget)) {
      void loadBranches(nextTarget);
    }
  },
);

watch(
  () => props.selectedBranch,
  () => {
    branchDropdownOpen.value = false;
  },
);
</script>
