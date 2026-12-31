<template>
  <DialogRoot :open="true" @update:open="onOpenChange">
    <DialogPortal>
      <DialogOverlay class="fixed inset-0 z-[9000] bg-black/35" />
      <DialogContent class="fixed left-1/2 top-1/2 z-[9001] w-[min(42rem,94vw)] -translate-x-1/2 -translate-y-1/2 rounded-box bg-base-100 text-base-content shadow-xl" :aria-describedby="undefined">
        <header class="flex items-center gap-2 border-b border-base-content/10 px-4 py-3">
          <DialogTitle class="min-w-0 truncate font-semibold" :title="name">{{ name }}</DialogTitle>
          <span class="badge badge-sm badge-ghost shrink-0">{{ sceneLabel }}</span>
          <DialogClose class="btn btn-ghost btn-sm btn-square ml-auto" :aria-label="t('common.close')"><span class="text-xl">×</span></DialogClose>
        </header>
        <OverlayScrollArea scroller-class="max-h-[calc(90dvh-4rem)]">
          <slot />
        </OverlayScrollArea>
      </DialogContent>
    </DialogPortal>
  </DialogRoot>
</template>

<script setup lang="ts">
import { DialogClose, DialogContent, DialogOverlay, DialogPortal, DialogRoot, DialogTitle } from "reka-ui";
import { useI18n } from "vue-i18n";
import OverlayScrollArea from "../../../../shared/components/OverlayScrollArea.vue";

defineProps<{ name: string; sceneLabel: string }>();
const emit = defineEmits<{ close: [] }>();
const { t } = useI18n();
function onOpenChange(open: boolean) {
  if (!open) emit("close");
}
</script>
