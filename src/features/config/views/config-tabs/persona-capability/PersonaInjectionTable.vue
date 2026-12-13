<template>
  <div class="space-y-3 min-w-0 max-w-full">
    <!-- 提示词顺序分组卡片 -->
    <ConfigCard :title="t('config.persona.injection.title')" flush class="shadow-xs min-w-0 max-w-full">
      <div class="divide-y divide-base-200/60">
        <!-- 首段固定：系统准则（可关闭，关闭后该人格不再注入全局准则） -->
      <div class="flex items-center gap-3 px-4 py-3 bg-base-200/20 min-w-0 max-w-full overflow-hidden">
        <span class="flex h-6 w-6 shrink-0 items-center justify-center rounded-selector bg-base-200 text-xs font-bold text-base-content/60">
          1
        </span>
        <div class="min-w-0 flex-1 overflow-hidden">
          <div class="flex items-center gap-2 min-w-0">
            <span class="truncate text-sm font-medium text-base-content">{{ t("config.persona.injection.systemRules") }}</span>
            <span class="badge badge-ghost badge-xs gap-1 text-base-content/60 shrink-0">
              <AppIcon name="lock" class="h-3 w-3" />
              {{ t("config.persona.injection.locked") }}
            </span>
          </div>
          <div class="mt-0.5 block truncate text-xs text-base-content/50 max-w-full">{{ t("config.persona.injection.systemRulesHint") }}</div>
        </div>
        <input
          type="checkbox"
          class="toggle toggle-xs toggle-primary shrink-0"
          :checked="systemRulesEnabled"
          :title="t('config.persona.injection.systemRulesToggle', { name: personaName })"
          @change="onSystemRulesToggle"
        />
      </div>

        <!-- 固定：人格设定 -->
      <div class="flex items-center gap-3 px-4 py-3 bg-base-200/20 min-w-0 max-w-full overflow-hidden">
        <span class="flex h-6 w-6 shrink-0 items-center justify-center rounded-selector bg-base-200 text-xs font-bold text-base-content/60">
          2
        </span>
        <div class="min-w-0 flex-1 overflow-hidden">
          <div class="flex items-center gap-2 min-w-0">
            <span class="truncate text-sm font-medium text-base-content">{{ t("config.persona.injection.settings") }}</span>
            <span class="badge badge-ghost badge-xs gap-1 text-base-content/60 shrink-0">
              <AppIcon name="lock" class="h-3 w-3" />
              {{ t("config.persona.injection.locked") }}
            </span>
          </div>
          <div class="mt-0.5 block truncate text-xs text-base-content/50 max-w-full">{{ promptSummary }}</div>
        </div>
      </div>

      <!-- 随身技能列表：按注入顺序排列 -->
      <div
        v-for="(name, index) in residentNames"
        :key="name"
        class="flex items-center gap-3 px-4 py-3 transition hover:bg-base-200/30 min-w-0 max-w-full overflow-hidden"
      >
        <span class="flex h-6 w-6 shrink-0 items-center justify-center rounded-selector bg-base-200 text-xs font-bold text-base-content/60">
          {{ index + 3 }}
        </span>
        <div class="min-w-0 flex-1 overflow-hidden">
          <div class="truncate text-sm font-medium text-base-content max-w-full">{{ name }}</div>
          <div v-if="descriptionOf(name)" class="mt-0.5 block truncate text-xs text-base-content/50 max-w-full">
            {{ descriptionOf(name) }}
          </div>
        </div>
        <!-- 操作按钮（移动与移除） -->
        <div class="flex shrink-0 items-center gap-1">
          <button
            type="button"
            class="btn btn-ghost btn-circle btn-xs h-8 w-8 px-0 text-base-content/75 hover:text-base-content"
            :disabled="index === 0"
            :title="t('config.persona.injection.moveUp')"
            @click="move(index, -1)"
          >
            <AppIcon name="arrow-up" class="h-4 w-4" />
          </button>
          <button
            type="button"
            class="btn btn-ghost btn-circle btn-xs h-8 w-8 px-0 text-base-content/75 hover:text-base-content"
            :disabled="index === residentNames.length - 1"
            :title="t('config.persona.injection.moveDown')"
            @click="move(index, 1)"
          >
            <AppIcon name="arrow-down" class="h-4 w-4" />
          </button>
          <button
            type="button"
            class="btn btn-ghost btn-circle btn-xs h-8 w-8 px-0 text-error hover:text-error hover:bg-error/10"
            :title="t('config.persona.injection.remove')"
            @click="remove(name)"
          >
            <AppIcon name="close" class="h-4 w-4" />
          </button>
        </div>
      </div>

      <!-- 空状态（无随身技能时） -->
      <div v-if="residentNames.length === 0" class="px-4 py-4 text-center text-xs text-base-content/50">
        {{ t("config.persona.injection.empty") }}
      </div>

      <!-- 添加随身技能行 -->
      <div class="bg-base-200/10">
        <button
          v-if="!picking"
          type="button"
          class="flex w-full items-center justify-center gap-1.5 py-3 text-xs font-medium text-primary hover:bg-primary/5 transition"
          @click="picking = true"
        >
          <AppIcon name="plus" class="h-4 w-4" />
          <span>{{ t("config.persona.injection.add") }}</span>
        </button>

        <!-- 选取器 -->
        <div v-else class="p-3 space-y-2">
          <div class="relative">
            <input
              v-model="query"
              type="text"
              class="input input-bordered input-sm h-9 w-full pl-8 pr-8 text-xs"
              :placeholder="t('config.persona.injection.addPlaceholder')"
              autofocus
            />
            <AppIcon name="search" class="absolute left-2.5 top-2.5 h-4 w-4 text-base-content/45 pointer-events-none" />
            <button
              v-if="query"
              type="button"
              class="btn btn-ghost btn-xs btn-circle absolute right-1.5 top-1.5 h-6 w-6 min-h-6 px-0"
              @click="query = ''"
            >
              ✕
            </button>
          </div>

          <div class="max-h-52 overflow-y-auto rounded-box border border-base-300 bg-base-100 divide-y divide-base-200/60">
            <button
              v-for="skill in candidates"
              :key="skill.name"
              type="button"
              class="flex w-full items-center justify-between gap-2 px-3.5 py-2.5 text-left hover:bg-base-200/50 transition"
              @click="append(skill.name)"
            >
              <div class="min-w-0 flex-1">
                <span class="block truncate text-xs font-medium text-base-content">{{ skill.name }}</span>
                <span v-if="skill.description" class="block truncate text-caption text-base-content/50">
                  {{ skill.description }}
                </span>
              </div>
              <AppIcon name="plus" class="h-4 w-4 shrink-0 text-primary" />
            </button>
            <div v-if="candidates.length === 0" class="px-4 py-5 text-center text-xs text-base-content/50">
              {{ t("config.persona.injection.noCandidate") }}
            </div>
          </div>

          <div class="flex justify-end pt-1">
            <button type="button" class="btn btn-ghost btn-xs text-xs" @click="cancelPicking">
              {{ t("common.cancel") }}
            </button>
          </div>
        </div>
      </div>
      </div>
    </ConfigCard>

    <!-- 底部微提示 -->
    <p class="px-1 text-xs text-base-content/45 leading-normal">
      {{ t("config.persona.injection.hint") }}
    </p>

    <!-- 关闭系统准则警告 -->
    <dialog ref="systemRulesDialog" class="modal">
      <div class="modal-box max-w-sm">
        <h3 class="text-sm font-semibold mb-2 text-warning flex items-center gap-2">
          <AppIcon name="circle-alert" class="h-4 w-4" />
          {{ t("config.persona.injection.systemRulesDisableTitle") }}
        </h3>
        <p class="text-sm text-base-content/80">
          {{ t("config.persona.injection.systemRulesDisableMessage") }}
        </p>
        <div class="modal-action">
          <button class="btn btn-sm min-h-[2.25rem]" type="button" @click="cancelDisableSystemRules">
            {{ t("common.cancel") }}
          </button>
          <button class="btn btn-sm min-h-[2.25rem] btn-warning" type="button" @click="confirmDisableSystemRules">
            {{ t("config.persona.injection.systemRulesDisableConfirm") }}
          </button>
        </div>
      </div>
      <form method="dialog" class="modal-backdrop">
        <button @click.prevent="cancelDisableSystemRules">close</button>
      </form>
    </dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../../shared/components/AppIcon.vue";
import ConfigCard from "../../../components/ConfigCard.vue";
import type { PersonaProfile, SkillSummaryItem } from "../../../../../types/app";

const props = defineProps<{
  persona: PersonaProfile;
  skills: SkillSummaryItem[];
}>();

const { t } = useI18n();

const picking = ref(false);
const query = ref("");

const residentNames = computed(() =>
  (props.persona?.residentSkillNames || [])
    .map((item) => String(item || "").trim())
    .filter(Boolean),
);

// 文案里不写死「该人格」，统一显示当前人格名。
const personaName = computed(() => String(props.persona?.name || "").trim());

const promptSummary = computed(() => {
  const raw = String(props.persona?.systemPrompt || "").replace(/\s+/g, " ").trim();
  return raw || t("config.persona.injection.promptEmpty");
});

function descriptionOf(name: string): string {
  const skill = props.skills.find((item) => String(item.name || "").trim() === name);
  return String(skill?.description || "").trim();
}

const candidates = computed(() => {
  const mounted = new Set(residentNames.value);
  const keyword = query.value.trim().toLowerCase();
  return props.skills.filter((skill) => {
    const name = String(skill.name || "").trim();
    if (!name || mounted.has(name)) return false;
    // 托管技能由系统按会话角色注入，不参与人格勾选。
    if (skill.managed) return false;
    if (!keyword) return true;
    return (
      name.toLowerCase().includes(keyword) ||
      String(skill.description || "").toLowerCase().includes(keyword)
    );
  });
});

function setNames(names: string[]) {
  props.persona.residentSkillNames = names;
}

function move(index: number, delta: number) {
  const names = [...residentNames.value];
  const target = index + delta;
  if (target < 0 || target >= names.length) return;
  const [item] = names.splice(index, 1);
  names.splice(target, 0, item);
  setNames(names);
}

function remove(name: string) {
  setNames(residentNames.value.filter((item) => item !== name));
}

function append(name: string) {
  const trimmed = String(name || "").trim();
  if (!trimmed || residentNames.value.includes(trimmed)) return;
  setNames([...residentNames.value, trimmed]);
  cancelPicking();
}

function cancelPicking() {
  picking.value = false;
  query.value = "";
}

const systemRulesEnabled = computed(() => props.persona?.includeSystemRules !== false);
const systemRulesDialog = ref<HTMLDialogElement | null>(null);

function onSystemRulesToggle(event: Event) {
  const target = event.target as HTMLInputElement;
  if (target.checked) {
    props.persona.includeSystemRules = true;
    return;
  }
  // 关闭准则会让该人格失去基础行为约束，先弹警告，确认后才落值。
  target.checked = true;
  systemRulesDialog.value?.showModal();
}

function confirmDisableSystemRules() {
  props.persona.includeSystemRules = false;
  systemRulesDialog.value?.close();
}

function cancelDisableSystemRules() {
  systemRulesDialog.value?.close();
}
</script>
