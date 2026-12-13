<script setup lang="ts">
import {mode,still} from "./index";
import hat from "./hat83.png";
import wand from "./key83.png";
import { useI18n } from "vue-i18n";
const { t } = useI18n();
const modes = ["night", "day", "off"] as const;
const emit = defineEmits<{ (event: "setThemeMode", mode: "dark" | "light"): void }>();
function selectMode(id: (typeof modes)[number][0]) {
 mode.value = id;
 if (id !== "off") emit("setThemeMode", id === "night" ? "dark" : "light");
}
function ignite(e:MouseEvent){const el=e.currentTarget as HTMLElement;
 if(document.documentElement.hasAttribute("data-herta-quiet"))return;
 el.querySelectorAll("i,b").forEach((part,i)=>{part.getAnimations().forEach(a=>a.cancel());part.animate(i===3?[{opacity:0,transform:"scaleX(0)"},{opacity:1,transform:"scaleX(1)"},{opacity:0}]:[{opacity:0},{opacity:1},{opacity:0}],{duration:460,delay:[0,95,190,325,595][i]})})}
</script>
<template>
<section class="herta-controls" :aria-label="t('herta.title')">
 <div class="herta-brand"><img :src="hat" alt=""/><div><strong>{{ t("herta.title") }}</strong><small>THE HERTA　/　83</small></div>
 <button type="button" data-herta-key :aria-label="t('herta.light')" :title="t('herta.light')" @click="ignite"><img :src="wand" alt=""/><i/><i/><i/><b/><i/></button></div>
 <div class="herta-choice"><button type="button" v-for="id in modes" :key="id" class="btn btn-sm" :aria-pressed="mode===id" :class="mode===id?`btn-primary`:``" @click="selectMode(id)">{{ t(`herta.${id}`) }}</button></div>
 <label class="flex cursor-pointer items-center gap-2 text-sm"><input v-model="still" type="checkbox" class="toggle toggle-sm toggle-primary"/>{{ t("herta.reduce") }}</label>
 <p v-if="mode!==`off`" class="text-xs opacity-75">{{ t("herta.hint") }}</p>
</section>
</template>
