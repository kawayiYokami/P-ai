<template>
  <TabsRoot
    :model-value="anchor === null ? 'conversation' : 'history'"
    class="flex min-h-0 flex-col"
    @update:model-value="selectTrack"
  >
    <div class="flex shrink-0 flex-wrap items-center gap-x-4 px-4">
      <TabsList class="flex h-9 items-stretch gap-4 text-sm">
        <TabsTrigger
          v-for="key in tracks" :key="key" :value="key"
          class="cursor-pointer border-b-2 border-transparent text-base-content/60 hover:text-base-content data-[state=active]:border-primary data-[state=active]:font-medium data-[state=active]:text-base-content"
        >{{ t(`chat.qqTrack.${key}`) }}</TabsTrigger>
      </TabsList>
      <span v-if="anchor !== null || guild" class="py-1 text-xs text-base-content/70">
        {{ t(anchor !== null ? 'chat.qqTrack.readOnly' : 'chat.qqTrack.local') }}
      </span>
    </div>
    <TabsContent value="history" class="flex min-h-0 flex-1 flex-col">
      <PaiQqHistoryPage v-if="anchor !== null" :key="contactId" :contact-id="contactId" :anchor="anchor" />
    </TabsContent>
  </TabsRoot>
</template>

<script setup lang="ts">
import { TabsContent, TabsList, TabsRoot, TabsTrigger } from "reka-ui";
import { useI18n } from "vue-i18n";
import PaiQqHistoryPage from "./PaiQqHistoryPage.vue";

const { t } = useI18n();
const tracks = ["conversation", "history"] as const;
const props = defineProps<{ contactId: string; anchor: string | null; guild: boolean }>();
const emit = defineEmits<{ "update:anchor": [anchor: string | null] }>();
function selectTrack(track: string | number) {
  if (track === "conversation") emit("update:anchor", null);
  else if (props.anchor === null) emit("update:anchor", "");
}
</script>
