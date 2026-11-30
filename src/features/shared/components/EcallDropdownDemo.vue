<template>
  <div class="flex flex-col p-4">
    <h4 class="text-sm font-semibold">触发位置（面板必须留在视口内）</h4>
    <p class="mt-1 text-xs text-base-content/60">
      触发器被推到底部：空间不够时面板要自己翻到上面并缩到可用高度，绝不超出视口；列表超长时在面板内部滚动。
      内联那个是常开的静态形态，用来对照 teleport 版本的定位。
    </p>

    <!-- 把触发器压到页面底部，让「下方没有空间」这件事在截图里真的成立 -->
    <div class="h-[50vh]"></div>

    <div class="flex flex-wrap items-center gap-2">
      <EcallDropdown
        v-model="open.bottom"
        teleport
        placement="auto"
        :match-trigger-width="false"
        panel-class="w-56"
      >
        <template #trigger="{ toggle }">
          <button type="button" class="btn btn-sm" @click="toggle">底部·auto</button>
        </template>
        <template #default="{ close }">
          <ul class="menu menu-sm w-full p-1">
            <li v-for="item in shortList" :key="item">
              <button type="button" @click="close(); lastPick = item">{{ item }}</button>
            </li>
          </ul>
        </template>
      </EcallDropdown>

      <EcallDropdown
        v-model="open.corner"
        teleport
        placement="auto"
        :match-trigger-width="false"
        panel-class="w-[420px]"
      >
        <template #trigger="{ toggle }">
          <button type="button" class="btn btn-sm" @click="toggle">宽面板·auto</button>
        </template>
        <template #default="{ close }">
          <ul class="menu menu-sm w-full p-1">
            <li v-for="item in shortList" :key="item">
              <button type="button" @click="close(); lastPick = item">{{ item }}</button>
            </li>
          </ul>
        </template>
      </EcallDropdown>

      <EcallDropdown
        v-model="open.top"
        teleport
        placement="top"
        :match-trigger-width="false"
        panel-class="w-56"
      >
        <template #trigger="{ toggle }">
          <button type="button" class="btn btn-sm" @click="toggle">顶部·top</button>
        </template>
        <template #default="{ close }">
          <ul class="menu menu-sm w-full p-1">
            <li v-for="item in shortList" :key="item">
              <button type="button" @click="close(); lastPick = item">{{ item }}</button>
            </li>
          </ul>
        </template>
      </EcallDropdown>

      <EcallDropdown
        v-model="open.long"
        teleport
        placement="auto"
        :match-trigger-width="false"
        panel-class="w-56"
      >
        <template #trigger="{ toggle }">
          <button type="button" class="btn btn-sm" @click="toggle">长列表（40 条）</button>
        </template>
        <template #default="{ close }">
          <OverlayScrollArea class="max-h-[inherit]" scroller-class="max-h-[inherit]">
            <ul class="menu menu-sm w-full p-1">
              <li v-for="item in longList" :key="item">
                <button type="button" @click="close(); lastPick = item">{{ item }}</button>
              </li>
            </ul>
          </OverlayScrollArea>
        </template>
      </EcallDropdown>

      <EcallDropdown :model-value="true" panel-class="w-52">
        <template #trigger>
          <span class="btn btn-sm btn-ghost">内联（不 teleport）</span>
        </template>
        <template #default>
          <ul class="menu menu-sm w-full p-1">
            <li v-for="item in shortList" :key="item">
              <button type="button">{{ item }}</button>
            </li>
          </ul>
        </template>
      </EcallDropdown>
    </div>

    <p class="mt-2 text-xs text-base-content/50">最近选中：{{ lastPick || '（还没选）' }}</p>
    <p class="mt-1 text-xs text-base-content/50">
      喂的数据：短列表 4 条、长列表 40 条；选中回写停在本地，不写库。
    </p>
  </div>
</template>

<script setup lang="ts">
import { reactive, ref } from "vue";
import EcallDropdown from "./EcallDropdown.vue";
import OverlayScrollArea from "./OverlayScrollArea.vue";

const open = reactive({ bottom: false, corner: false, top: false, long: false });
const lastPick = ref("");

const shortList = ["自动", "模型 A", "模型 B", "模型 C（名字很长很长那种）"];
const longList = Array.from({ length: 40 }, (_, index) => `候选 ${index + 1}`);
</script>
