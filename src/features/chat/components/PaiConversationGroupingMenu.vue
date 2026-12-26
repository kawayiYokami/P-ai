<template>
  <DropdownMenuRoot :modal="false">
    <DropdownMenuTrigger as-child>
      <button
        type="button"
        class="conversation-heading-action btn btn-ghost btn-md btn-square shrink-0 text-base-content/60 hover:text-base-content"
        :title="t('chat.conversationGroupingMode')"
        :aria-label="t('chat.conversationGroupingMode')"
      >
        <AppIcon name="list-tree" class="h-4 w-4" />
      </button>
    </DropdownMenuTrigger>
    <DropdownMenuPortal>
      <DropdownMenuContent
        align="end"
        :side-offset="6"
        :data-theme="teleportTheme"
        class="z-[1300] w-40 rounded-box border border-base-300 bg-base-100 p-1 text-base-content shadow-xl"
      >
        <DropdownMenuRadioGroup :model-value="modelValue" @update:model-value="selectGrouping" class="menu menu-sm w-full p-0">
          <DropdownMenuRadioItem
            v-for="option in options"
            :key="option.value"
            :value="option.value"
            class="flex cursor-pointer items-center gap-2 rounded-field px-3 py-2 text-sm outline-none data-[highlighted]:bg-base-200"
          >
            <AppIcon :name="option.icon" class="h-3.5 w-3.5 shrink-0" />
            <span class="min-w-0 flex-1">{{ option.label }}</span>
            <DropdownMenuItemIndicator>
              <AppIcon name="check" class="h-3.5 w-3.5 text-primary" />
            </DropdownMenuItemIndicator>
          </DropdownMenuRadioItem>
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenuPortal>
  </DropdownMenuRoot>
</template>

<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import {
  DropdownMenuContent,
  DropdownMenuItemIndicator,
  DropdownMenuPortal,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuRoot,
  DropdownMenuTrigger,
} from "reka-ui";
import { useTeleportTheme } from "../../../themes/use-teleport-theme";
import AppIcon from "../../shared/components/AppIcon.vue";
import type { AppIconName } from "../../shared/icons/icon-map";
import type { ConversationSectionGrouping } from "../utils/conversation-sections";

defineProps<{ modelValue: ConversationSectionGrouping }>();
const emit = defineEmits<{ (e: "update:modelValue", value: ConversationSectionGrouping): void }>();
const { t } = useI18n();
const teleportTheme = useTeleportTheme();
const options = computed<Array<{ value: ConversationSectionGrouping; label: string; icon: AppIconName }>>(() => [
  { value: "mixed", label: t("chat.groupingByMixed"), icon: "layout-grid" },
  { value: "project", label: t("chat.groupingByWorkspace"), icon: "folder" },
  { value: "agent", label: t("chat.groupingByPersona"), icon: "user-round" },
]);

function selectGrouping(value: unknown) {
  const option = options.value.find((item) => item.value === value);
  if (option) emit("update:modelValue", option.value);
}
</script>
