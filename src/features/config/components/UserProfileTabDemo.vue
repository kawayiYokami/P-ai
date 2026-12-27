<template>
  <div class="h-screen w-full bg-base-200">
    <UserProfileTab
      :persona="persona"
      :persona-dirty="dirty"
      :persona-saving="false"
      :avatar-saving="false"
      avatar-error=""
      @open-avatar-editor="noop"
      @save-personas="noop"
      @reset-personas="noop"
      @back="noop"
    />
  </div>
</template>

<script setup lang="ts">
import { reactive, ref } from "vue";
import type { PersonaProfile } from "../../../types/app";
import UserProfileTab from "../views/config-tabs/UserProfileTab.vue";

const dirty = ref(false);

const persona = reactive<PersonaProfile>({
  id: "user-persona",
  name: "红豆",
  systemPrompt: "我是红豆。希望助理说话直接、先给结论；平时主要在写代码和折腾自己的工具。\n\n回答尽量短，不要用 emoji。",
  isBuiltInUser: true,
  createdAt: "2026-09-16T00:00:00Z",
  updatedAt: "2026-09-16T00:00:00Z",
});

function noop() {
  dirty.value = !dirty.value;
}
</script>
