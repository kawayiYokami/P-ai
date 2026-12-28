<template>
  <div class="h-screen w-full bg-base-200">
    <UserProfileTab
      :persona="persona"
      :persona-dirty="dirty"
      :persona-saving="false"
      :avatar-saving="false"
      avatar-error=""
      @open-avatar-editor="noop"
      @save-personas="saveDraft"
      @reset-personas="resetDraft"
      @back="noop"
    />
  </div>
</template>

<script setup lang="ts">
import { computed, reactive, ref } from "vue";
import type { PersonaProfile } from "../../../types/app";
import UserProfileTab from "../views/config-tabs/UserProfileTab.vue";

const DEFAULT_NAME = "红豆";
const DEFAULT_PROMPT = "我是你的朋友哦。平时喜欢折腾工具和写代码，聊天时直接说重点就行。";

const persona = reactive<PersonaProfile>({
  id: "user-persona",
  name: DEFAULT_NAME,
  systemPrompt: DEFAULT_PROMPT,
  isBuiltInUser: true,
  createdAt: "2026-09-16T00:00:00Z",
  updatedAt: "2026-09-16T00:00:00Z",
});

const savedSnapshot = ref({ name: DEFAULT_NAME, systemPrompt: DEFAULT_PROMPT });

const dirty = computed(() =>
  persona.name !== savedSnapshot.value.name
  || persona.systemPrompt !== savedSnapshot.value.systemPrompt,
);

function resetDraft() {
  persona.name = savedSnapshot.value.name;
  persona.systemPrompt = savedSnapshot.value.systemPrompt;
}

function saveDraft() {
  savedSnapshot.value = { name: persona.name, systemPrompt: persona.systemPrompt };
}

function noop() {}
</script>
