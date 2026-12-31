<template>
  <fieldset class="grid min-w-0 gap-6" :disabled="savingConfig">
    <ConfigGroup :title="t('config.redaction.title')">
      <template #actions>
        <button class="btn btn-primary" :disabled="!configDirty || savingConfig || previews.includes(null)" @click="saveConfigAction()">
          {{ t(savingConfig ? 'common.saving' : 'common.save') }}
        </button>
      </template>
      <div class="divide-y divide-base-300/60 text-sm">
        <div class="py-3">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <span>{{ t('config.redaction.scope') }}</span>
            <button type="button" class="btn btn-sm btn-soft" :aria-expanded="showExamples" @click="showExamples = !showExamples">
              {{ t(showExamples ? 'config.redaction.hide' : 'config.redaction.show') }}
            </button>
          </div>
          <details class="mt-1 text-xs leading-relaxed text-base-content/65">
            <summary class="cursor-pointer hover:text-base-content">{{ t('config.redaction.more') }}</summary>
            {{ t('config.redaction.limits') }}
          </details>
          <p v-if="showExamples" class="mt-2 text-xs text-base-content/65">{{ t('config.redaction.example') }}</p>
        </div>
        <section v-for="(ids, group) in redactionGroups" :key="group" class="py-3">
          <h4 class="mb-1 text-xs text-base-content/65">{{ t(`config.redaction.${group}`) }}</h4>
          <div class="divide-y divide-base-300/60">
            <label v-for="id in ids" :key="id" class="grid min-h-12 min-w-0 cursor-pointer grid-cols-[minmax(0,1fr)_auto] items-center gap-3 py-2">
              <span class="flex min-w-0 items-center gap-3 overflow-hidden whitespace-nowrap">
                <span class="shrink-0">{{ t(`config.redaction.${id}`) }}</span>
                <span v-if="showExamples" class="flex min-w-0 flex-1 items-center gap-2 font-mono text-xs text-base-content/65">
                  <span class="max-w-[40%] truncate" :title="examples[id][0]">{{ examples[id][0] }}</span>
                  <span>→</span>
                  <span class="min-w-0 flex-1 truncate text-base-content" :title="redactionExample(examples[id][1]) ?? undefined">{{ redactionExample(examples[id][1]) }}</span>
                </span>
              </span>
              <input v-model="rules.builtins" :aria-label="t(`config.redaction.${id}`)" type="checkbox" class="toggle toggle-primary toggle-sm shrink-0" :value="id" />
            </label>
          </div>
        </section>
      </div>
      <section class="border-t border-base-300/60 py-3 text-sm">
        <div class="flex items-center justify-between gap-2">
          <h4 class="text-xs text-base-content/65">{{ t('config.redaction.custom') }}</h4>
          <button class="btn btn-sm btn-soft" @click="addRule">{{ t('config.redaction.add') }}</button>
        </div>
        <p class="py-3 text-xs leading-relaxed text-base-content/65">{{ t(rules.custom.length ? 'config.redaction.hint' : 'config.redaction.empty') }}</p>
        <p v-if="rules.custom.length" class="pb-3 text-xs leading-relaxed">{{ t('config.redaction.visible') }}</p>
        <div v-for="(rule, i) in rules.custom" :key="i" class="grid min-w-0 grid-cols-[auto_auto_minmax(0,1fr)_minmax(0,0.7fr)_minmax(0,1fr)_auto] items-center gap-1.5 whitespace-nowrap border-t border-base-300/60 py-3 text-sm">
          <label class="flex shrink-0 items-center gap-2">
            <span class="sr-only">#{{ i + 1 }}</span>
            <input v-model="rule.enabled" type="checkbox" class="toggle toggle-primary toggle-sm" :aria-label="t('config.redaction.enable', { n: i + 1 })" />
          </label>
          <select v-model="rule.kind" class="select select-sm w-auto" :aria-label="t('config.redaction.kind', { n: i + 1 })">
            <option value="literal">{{ t('config.redaction.literal') }}</option>
            <option value="regex">{{ t('config.redaction.regex') }}</option>
          </select>
          <input ref="patterns" v-model="rule.pattern" class="input input-sm w-full min-w-0 font-mono" autocomplete="off" spellcheck="false"
            :aria-label="t('config.redaction.pattern', { n: i + 1 })" :placeholder="t(`config.redaction.${rule.kind}`)" />
          <input v-model="rule.label" class="input input-sm w-full min-w-0" autocomplete="off" spellcheck="false"
            :aria-label="t('config.redaction.label', { n: i + 1 })" :placeholder="t('config.redaction.optionalLabel')"
            :aria-invalid="!previews[i]" :aria-describedby="`redaction-preview-${i}`" />
          <div :id="`redaction-preview-${i}`" class="min-w-0 truncate text-xs"
            :title="previews[i] ?? t('config.redaction.invalidLabel')">
            <code v-if="previews[i]">{{ previews[i] }}</code>
            <span v-else class="text-error" role="alert">{{ t('config.redaction.invalidLabel') }}</span>
          </div>
          <button class="btn btn-sm btn-ghost shrink-0 text-error" @click="rules.custom.splice(i, 1)">{{ t('common.delete') }}</button>
        </div>
      </section>
    </ConfigGroup>
  </fieldset>
</template>

<script setup lang="ts">
import { computed, nextTick, ref } from "vue";
import { useI18n } from "vue-i18n";
import ConfigGroup from "../../components/ConfigGroup.vue";
import { redactionExample, redactionGroups, type RedactionConfig } from "../../types/redaction";

const props = defineProps<{
  rules: RedactionConfig;
  savingConfig: boolean;
  configDirty: boolean;
  saveConfigAction: () => Promise<boolean> | boolean;
}>();
const { t } = useI18n();
const showExamples = ref(false);
const previews = computed(() => props.rules.custom.map(rule => redactionExample(rule.label)));
// 仅使用虚构样本，不读取会话或用户设置中的真实内容。
const examples: Record<string, [string, string]> = {
  apiKey: ['sk-example0123', 'API_KEY'],
  token: ['Bearer demo_token', 'TOKEN'],
  privateKey: ['-----BEGIN PRIVATE KEY-----…', 'PRIVATE_KEY'],
  password: ['password=demo', 'PASSWORD'],
  email: ['lin@example.com', 'EMAIL'],
  phone: ['138 0000 0000', 'PHONE'],
  idCard: ['11000019900101000X', 'ID_CARD'],
  bankCard: ['4242 4242 4242 4242', 'BANK_CARD'],
  home: ['C:\\Users\\Lin', 'HOME_DIR'],
  ip: ['192.0.2.42', 'IP'],
  mac: ['02:00:00:00:00:01', 'MAC'],
};
const patterns = ref<HTMLInputElement[]>([]);
async function addRule() {
  props.rules.custom.push({ enabled: false, kind: "literal", pattern: "", label: "" });
  await nextTick();
  patterns.value[patterns.value.length - 1]?.focus();
}
</script>
