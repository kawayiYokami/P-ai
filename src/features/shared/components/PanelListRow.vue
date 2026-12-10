<template>
  <!--
    共用列表行：头像 + 名字 + 右侧可选区。
    溢出标签面板与队员弹层共用同一档尺寸，不再各调各的。
    头像由调用方通过 avatar 插槽给；文件标签给文件图标即可。
  -->
  <component
    :is="interactive ? 'button' : 'div'"
    type="button"
    class="group/panel-list-row relative flex w-full min-w-0 cursor-pointer select-none items-center gap-1.5 rounded px-2 py-1 text-left transition-colors"
    :class="[
      active ? 'bg-base-200 ring-1 ring-base-content/15' : 'hover:bg-base-200',
      disabled ? 'pointer-events-none opacity-45' : '',
    ]"
    :data-panel-list-row="label"
    :title="title"
    @click="emit('select')"
    @contextmenu="emit('contextmenu', $event)"
    @keydown.enter.prevent="emit('select')"
    @keydown.space.prevent="emit('select')"
  >
    <slot name="avatar" />
    <span
      class="min-w-0 flex-1 truncate text-sm leading-snug"
      :class="active ? 'text-base-content' : 'text-base-content/85'"
      :title="label"
    >{{ label }}</span>
    <slot name="trailing" />
  </component>
</template>

<script setup lang="ts">
withDefaults(defineProps<{
  label: string;
  title?: string;
  active?: boolean;
  disabled?: boolean;
  interactive?: boolean;
}>(), {
  title: "",
  active: false,
  disabled: false,
  interactive: true,
});

const emit = defineEmits<{
  (e: "select"): void;
  (e: "contextmenu", event: MouseEvent): void;
}>();
</script>
