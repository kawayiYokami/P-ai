<template>
  <div v-if="snapshot" class="relative pointer-events-auto">
    <button
      type="button"
      class="btn btn-sm h-9 min-h-9 gap-2 rounded-full border border-base-300 bg-base-100/95 px-3 shadow-lg backdrop-blur-md hover:bg-base-100"
      :title="dashboardTitle"
      @click="expanded = !expanded"
    >
      <span class="relative flex size-2.5">
        <span class="absolute inline-flex size-full rounded-full" :class="presencePulseClass"></span>
        <span class="relative inline-flex size-2.5 rounded-full" :class="presenceDotClass"></span>
      </span>
      <span class="text-xs font-medium">{{ presenceText }}</span>
      <span v-if="busyPrimaryKind" class="inline-flex shrink-0 items-center gap-1 text-xs font-medium text-warning">
        <span class="loading loading-spinner loading-xs" aria-hidden="true"></span>
        <span class="whitespace-nowrap">{{ busyPrimaryText }}</span>
        <span v-if="busyExtraCount > 0" class="text-micro font-semibold tabular-nums text-warning/80">+{{ busyExtraCount }}</span>
      </span>
      <span class="h-4 w-px bg-base-300"></span>
      <AppIcon name="battery-charging" class="size-4" :class="energyClass" aria-hidden="true" />
      <span class="text-xs font-semibold tabular-nums" :class="energyClass">{{ compactEnergyText }}</span>
      <template v-if="inspectionText">
        <span class="h-4 w-px bg-base-300"></span>
        <AppIcon name="clock" class="size-3.5 text-base-content/55" aria-hidden="true" />
        <span class="text-xs tabular-nums text-base-content/70">巡检中 · {{ inspectionText }}</span>
      </template>
    </button>

    <Transition name="remote-energy-card">
      <section
        v-if="expanded"
        class="absolute bottom-full left-1/2 z-30 mb-2 w-64 -translate-x-1/2 rounded-box border border-base-300 bg-base-100/95 p-3 shadow-xl backdrop-blur-md"
      >
        <div class="flex items-center justify-between gap-3">
          <span class="text-xs font-semibold">远程会话能量</span>
          <span class="inline-flex items-center gap-1.5 text-xs" :class="presenceClass">
            <span class="size-1.5 rounded-full" :class="presenceDotClass"></span>
            {{ presenceText }}
          </span>
        </div>
        <div class="mt-3 flex items-end justify-between gap-3">
          <span class="text-2xl font-semibold tracking-tight tabular-nums" :class="energyClass">{{ energyText }}</span>
          <span class="pb-1 text-xs text-base-content/55 tabular-nums">/ {{ maximumEnergyText }}</span>
        </div>
        <div class="mt-2 h-2 overflow-hidden rounded-full bg-base-300/80">
          <div
            class="h-full rounded-full transition-[width] duration-300"
            :class="energyFillClass"
            :style="{ width: `${energyFillPercent}%` }"
          ></div>
        </div>
        <div class="mt-3 flex items-center justify-between gap-3 text-xs text-base-content/60">
          <span>恢复速率</span>
          <span class="tabular-nums">{{ recoveryText }}</span>
        </div>
        <div v-if="lastPresenceText" class="mt-1 flex items-center justify-between gap-3 text-xs text-base-content/60">
          <span>最近在场</span>
          <span class="tabular-nums">{{ lastPresenceText }}</span>
        </div>
        <div v-if="busyCardText" class="mt-1 flex items-center justify-between gap-3 text-xs text-base-content/60">
          <span class="shrink-0">进行中</span>
          <span class="min-w-0 text-right text-warning">{{ busyCardText }}</span>
        </div>
        <div v-if="inspectionText" class="mt-1 flex items-center justify-between gap-3 text-xs text-base-content/60">
          <span>下次巡检</span>
          <span class="tabular-nums">{{ inspectionDetailText }}</span>
        </div>
      </section>
    </Transition>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import AppIcon from "../../shared/components/AppIcon.vue";
import type { RemoteImContactDashboardSnapshot } from "../../../types/app";

const props = defineProps<{
  snapshot: RemoteImContactDashboardSnapshot | null;
}>();

const expanded = ref(false);
const isPresent = computed(() => props.snapshot?.presence === "present");
const presenceText = computed(() => isPresent.value ? "在场" : "离场");
const presenceClass = computed(() => isPresent.value ? "text-success" : "text-base-content/45");
const presenceDotClass = computed(() => isPresent.value ? "bg-success" : "bg-base-content/45");
const presencePulseClass = computed(() => isPresent.value ? "animate-ping bg-success/35" : "bg-transparent");
const energy = computed(() => finiteNumber(props.snapshot?.energy));
const maximumEnergy = computed(() => Math.max(0, finiteNumber(props.snapshot?.maximumEnergy)));
const energyFillPercent = computed(() => {
  if (maximumEnergy.value <= 0) return 0;
  return Math.max(0, Math.min(100, energy.value / maximumEnergy.value * 100));
});
const energyClass = computed(() => energy.value > 0 ? "text-info" : "text-error");
const energyFillClass = computed(() => energy.value > 0 ? "bg-info" : "bg-error");
const energyText = computed(() => formatNumber(energy.value));
const maximumEnergyText = computed(() => formatNumber(maximumEnergy.value));
const compactEnergyText = computed(() => `${energyText.value}/${maximumEnergyText.value}`);
const recoveryText = computed(() => `+${formatNumber(finiteNumber(props.snapshot?.energyRecoveryPerSecond))} / 秒`);
const lastPresenceText = computed(() => formatDate(props.snapshot?.lastPresenceAt));
const inspectionRemainingSeconds = computed(() => {
  const raw = props.snapshot?.nextInspectionRemainingSeconds;
  // 后端没有排期时下发 null；Number(null) 是 0，不先挡掉会显示成 0s
  if (raw === null || raw === undefined) return null;
  const seconds = Number(raw);
  return Number.isFinite(seconds) && seconds >= 0 ? Math.ceil(seconds) : null;
});
/** 胶囊里只放秒数：面板窄，类型留给展开卡。 */
const inspectionText = computed(() =>
  inspectionRemainingSeconds.value === null ? "" : `${inspectionRemainingSeconds.value}s`,
);
const inspectionKindText = computed(() => {
  const raw = props.snapshot?.nextInspectionKind;
  return raw === null || raw === undefined ? "" : String(raw).trim();
});
const inspectionDetailText = computed(() =>
  inspectionKindText.value ? `${inspectionKindText.value} · ${inspectionText.value}` : inspectionText.value,
);

type BusyKind = "expertReply" | "inspection";

/** 展示优先级：胶囊只显示第一个，展开卡按这个顺序列全部。 */
const BUSY_KIND_ORDER: readonly BusyKind[] = ["expertReply", "inspection"];
const BUSY_SHORT_TEXT: Record<BusyKind, string> = { expertReply: "应答中", inspection: "秘书调度中" };
const BUSY_DETAIL_TEXT: Record<BusyKind, string> = {
  expertReply: "专家会话应答中",
  inspection: "秘书判断调度中",
};

/** 后端字段可能缺失，也可能带未知取值；只保留认识的类型并按固定顺序归一。 */
const busyKinds = computed<BusyKind[]>(() => {
  const raw = props.snapshot?.busyKinds;
  if (!Array.isArray(raw)) return [];
  return BUSY_KIND_ORDER.filter((kind) => raw.includes(kind));
});
const busyPrimaryKind = computed<BusyKind | null>(() => busyKinds.value[0] ?? null);
const busyPrimaryText = computed(() => (busyPrimaryKind.value ? BUSY_SHORT_TEXT[busyPrimaryKind.value] : ""));
const busyExtraCount = computed(() => Math.max(0, busyKinds.value.length - 1));
const busySummaryText = computed(() => busyKinds.value.map((kind) => BUSY_SHORT_TEXT[kind]).join("、"));
const busyCardText = computed(() => busyKinds.value.map((kind) => BUSY_DETAIL_TEXT[kind]).join(" · "));
const dashboardTitle = computed(() => {
  const base = `${presenceText.value}，能量 ${compactEnergyText.value}`;
  return busyPrimaryKind.value ? `${base}，${busySummaryText.value}` : base;
});

function finiteNumber(value: unknown) {
  const number = Number(value);
  return Number.isFinite(number) ? number : 0;
}

function formatNumber(value: number) {
  return Number.isInteger(value) ? String(value) : value.toFixed(1);
}

function formatDate(value: string | undefined) {
  if (!value) return "";
  const date = new Date(value);
  if (!Number.isFinite(date.getTime())) return "";
  return new Intl.DateTimeFormat(undefined, {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  }).format(date);
}
</script>

<style scoped>
.remote-energy-card-enter-active,
.remote-energy-card-leave-active {
  transition: opacity 140ms ease, transform 140ms ease;
}

.remote-energy-card-enter-from,
.remote-energy-card-leave-to {
  opacity: 0;
  transform: translate(-50%, 4px);
}
</style>
