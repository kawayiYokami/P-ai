import "./skin.css";
import {ref,watch} from "vue";
const key="pai.herta.mode", motion="pai.herta.motion";
function read(k:string){try{return localStorage.getItem(k)}catch{return null}}
const root=document.documentElement;
function readMode(){const value=read(key);return value==="night"||value==="day"?value:"off"}
export const mode=ref<string>(readMode()), still=ref(read(motion)==="quiet");
const system=matchMedia("(prefers-reduced-motion: reduce)");
const quiet=()=>system.matches||still.value||mode.value==="off";
function apply(){
 if(mode.value==="off")delete root.dataset.herta;
 else root.dataset.herta=mode.value==="day"?"day":"night";
 root.toggleAttribute("data-herta-quiet",mode.value!=="off" && quiet());
 if(quiet())document.querySelectorAll(".herta-flare").forEach(el=>el.remove());
}
watch([mode,still],()=>{apply();try{localStorage.setItem(key,mode.value);localStorage.setItem(motion,still.value?"quiet":"normal")}catch{ /* restricted storage */ }});
window.addEventListener("storage",e=>{if(!e.key||e.key===key)mode.value=readMode();if(!e.key||e.key===motion)still.value=read(motion)==="quiet"});
// 只接收实际明暗，自动档和跨窗口同步都不回写原生设置。
window.addEventListener("pai:theme-applied", event => {
 const active = (event as CustomEvent<unknown>).detail;
 if (mode.value === "off" || (active !== "dark" && active !== "light")) return;
 mode.value = active === "dark" ? "night" : "day";
});
system.addEventListener("change",apply);apply();
const selector="button,.btn,summary,.menu a,[role=button],[role=tab],[role=menuitem]";
function control(e:Event){const el=e.target instanceof Element?e.target.closest<HTMLElement>(selector):null;
 return el&&!el.closest(":disabled,[aria-disabled=true],.btn-disabled,[inert],.modal-backdrop,.drawer-overlay,[data-herta-skip]")?el:null}
document.addEventListener("pointermove",e=>{if(quiet()||e.pointerType!=="mouse")return;const el=control(e);if(!el?.matches(".btn"))return;const r=el.getBoundingClientRect();el.style.setProperty("--hx",`${Math.round(e.clientX-r.left)}px`);el.style.setProperty("--hy",`${Math.round(e.clientY-r.top)}px`)},{passive:true});
document.addEventListener("click",e=>{
 if(quiet()||!e.isTrusted||e.button!==0)return;const el=control(e);if(!el||el.closest(".btn-error,.btn-warning,.text-error,[data-herta-key],.modal-action,[data-herta-review]"))return;
 const r=el.getBoundingClientRect(),strong=el.matches(".btn-primary,.herta-send,.btn-success");
 const parent=el.closest("dialog[open]")??document.body;
 if(parent.querySelectorAll(":scope > .herta-flare").length>=4)return;
 const fx=document.createElement("span");fx.className="herta-flare";fx.setAttribute("aria-hidden","true");
 fx.style.left=(e.detail?e.clientX:r.left+r.width/2)+"px";fx.style.top=(e.detail?e.clientY:r.top+r.height/2)+"px";
 const n=strong?7:3;for(let i=0;i<n;i++){const star=document.createElement("i");const a=i*2*Math.PI/n-.7;const len=(strong?31:15)+6*(i%2);star.style.setProperty("--dx",`${Math.cos(a)*len}px`);star.style.setProperty("--dy",`${Math.sin(a)*len}px`);fx.append(star)}
 parent.append(fx);setTimeout(()=>fx.remove(),520);
},{capture:true,passive:true});
import "./depth.css";
import "./workspaces.css";
