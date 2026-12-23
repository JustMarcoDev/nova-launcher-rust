// Shaders, importar de otros launchers, restablecer, aviso legal y ajustes en un archivo
// --- Shaders: que funcionen siempre ---
function shaderGate(i){return new Promise(async res=>{
const mc=(i&&i.mc)||sel.mc;
let has={};const ld=(i&&i.ld)||"Vanilla",ok=ld==="Fabric"||ld==="NeoForge"||ld==="Forge";
try{if(ok&&i)has=await A.modsHas({id:i.id,names:["iris","oculus","optifine"]})}catch{}
if(has.iris||has.oculus||has.optifine)return res(i);
const slugs=ld==="Forge"?["oculus","embeddium"]:["iris","sodium"],nmS=ld==="Forge"?"Oculus y Embeddium":"Iris y Sodium";
pickRes=res;const d=modal(hdr(i,"Los shaders necesitan Iris","Esta instancia ("+esc(ld)+" "+esc(mc)+") no lo tiene instalado")+`<p class="sub" style="margin-bottom:14px">Sin Iris (o Oculus en Forge) Minecraft ignora los shaders. Elige cómo prepararlo:</p><div class="shc">${ok?`<button class="btn pr" data-o="in">Instalar ${nmS} en «${esc(i.name)}»</button>`:""}<button class="btn pr" data-o="nw">Crear una instancia Fabric ${esc(mc)} preparada para shaders</button><button class="btn" data-o="sk">Instalar solo el shader (no se verá sin Iris)</button></div><div class="aer" id="shm"></div><div class="acts"><button class="btn" data-x>Cancelar</button></div>`);
d.querySelector(".shc").onclick=async e=>{const b=e.target.closest("button[data-o]");if(!b)return;const o=b.dataset.o,all=d.querySelectorAll(".shc button"),L0=b.textContent;
if(o==="sk"){pickRes=null;closeModal();return res(i)}
all.forEach(x=>x.disabled=true);b.textContent="Instalando…";
try{let t=i,sl=slugs;if(o==="nw"){t=await A.saveInst({name:"Shaders "+mc,mc:mc,ld:"Fabric",type:"release",custom:true});sl=["iris","sodium"]}
const r=await A.modsBundle({id:t.id,slugs:sl});if(r.failed&&r.failed.includes(sl[0]))throw new Error("No hay una versión de "+sl[0]+" para Minecraft "+mc+" con ese cargador");
await loadI();pickRes=null;closeModal();flash((r.failed&&r.failed.length?"Instalado con avisos (falló "+r.failed.join(", ")+")":"Listo ✓ Iris y Sodium instalados")+(o==="nw"?" en la instancia nueva":""));res(I.find(x=>x.id===t.id)||t)}
catch(x){$("shm").textContent=em(x);all.forEach(z=>z.disabled=false);b.textContent=L0}}})}
// --- Importar desde otros launchers ---
async function openImport(){const api=A||DA;
modal(hdr(null,"Importar desde otro launcher","Minecraft oficial, CurseForge, Prism y MultiMC")+`<p class="sub" style="margin-bottom:12px">Se copian mundos, mods, configuración, texturas, shaders y capturas a una instancia nueva. Lo original no se toca.</p><div id="iml" style="display:flex;flex-direction:column;gap:7px"><div class="emp">Buscando instancias…</div></div><div class="acts"><button class="btn" data-x>Cerrar</button></div>`);
let L=[];try{L=await api.importScan()}catch(e){flash(em(e))}if(!$("iml"))return;
$("iml").innerHTML=L.length?L.map((x,k)=>`<div class="mr"><div class="ico">${IC("folder")}</div><div class="nm"><b>${esc(x.name)}</b><small>${esc(x.label)} · ${esc(x.ld)} ${esc(x.mc||"?")} · ${x.worlds} mundos · ${x.mods} mods${x.unsupported?" · "+esc(x.unsupported):""}</small></div><button class="btn sm pr" data-k="${k}" ${x.unsupported?"disabled":""}>Importar</button></div>`).join(""):'<div class="emp">No se encontró nada en las carpetas habituales de otros launchers.</div>';
$("iml").onclick=async e=>{const b=e.target.closest("button[data-k]");if(!b)return;const x=L[+b.dataset.k];b.disabled=true;b.textContent="Importando…";try{await api.importRun(x.dir);if(A)await loadI();b.textContent="Importada ✓";flash("Instancia importada: "+x.name)}catch(er){b.disabled=false;b.textContent="Reintentar";flash(em(er))}}}
// --- Restablecer y aviso legal ---
function openFactory(){
modal(hdr(null,trad("Restablecer el launcher"),trad("Volverá a estar como la primera vez"))+`<div class="wn">${trad("Se borrarán instancias, mundos, mods, perfiles y ajustes, y el launcher se reiniciará. Las cuentas de Microsoft se conservan.")}<br><b>${trad("Esto no se puede deshacer.")}</b></div><div class="acts"><button class="btn" data-x>${trad("Cancelar")}</button><button class="btn dg" id="fcq">${trad("Restablecer todo")}</button></div>`);
$("fcq").onclick=async e=>{if(!A||!A.reset){flash(trad("Solo en la app instalada"));return}e.target.disabled=true;try{await A.reset();localStorage.clear()}catch(x){e.target.disabled=false;flash(em(x))}}}
async function openLegal(){
modal(`<h3>${trad("Aviso legal")}</h3><div class="legal">Nova Launcher Rust es un proyecto de <b>JustMarcoDev</b>, dirigido por <b>Astrion Studio</b>.<br>No tiene ninguna relación con Mojang Studios ni con Microsoft: no está afiliado, aprobado ni patrocinado por ellos. Minecraft es una marca registrada de Mojang Studios.</div><details class="lgd"><summary>${trad("Licencias de terceros")}</summary><pre class="lgx" id="lgt"></pre></details><div class="acts"><button class="btn" id="lga" data-x>${trad("Aceptar")}</button></div>`,"sm");
const x=$("mdl").querySelector(".mx");if(x)x.remove();
$("lga").focus();
$("mdl").querySelector("details").addEventListener("toggle",async function(){const t=$("lgt");if(!this.open||!t||t.textContent)return;let v="";try{v=A&&A.notices?await A.notices():""}catch{}t.textContent=v||trad("Solo en la app instalada")},{once:true})}
// --- Ajustes en un archivo ---
const SXK=()=>SC.filter(s=>["apar","ui","acc"].includes(s.id)).flatMap(s=>s.rows).filter(r=>r.k);
function pickJson(){return new Promise(res=>{const i=document.createElement("input");i.type="file";i.accept=".json";i.onchange=async()=>{const f=i.files[0];if(!f)return res({canceled:true});try{const j=JSON.parse(await f.text());if(!j||j.app!=="nova-launcher"||!j.settings)throw 0;res({settings:j.settings})}catch{res({error:1})}};i.click()})}
async function sxExport(){const o={};SXK().forEach(r=>{if(cfg[r.k]!==undefined)o[r.k]=cfg[r.k]});
try{if(A){const r=await A.settingsExport(o);if(!r.canceled)flash("Ajustes guardados ✓")}else{const b=new Blob([JSON.stringify({app:"nova-launcher",version:VER,settings:o},null,1)],{type:"application/json"}),a=document.createElement("a");a.href=URL.createObjectURL(b);a.download="nova-ajustes.json";a.click();flash("Ajustes guardados ✓")}}catch(e){flash(em(e))}}
function sxClean(src){const out={};for(const r of SXK()){const v=src[r.k];if(v===undefined||out[r.k]!==undefined)continue;
if(r.type==="bool"){if(typeof v==="boolean")out[r.k]=v}
else if(r.type==="range"){if(typeof v==="number"&&isFinite(v))out[r.k]=Math.min(r.max,Math.max(r.min,v))}
else if(r.type==="chips"||r.type==="select"||r.type==="sw"){if((typeof v==="string"||typeof v==="number")&&Object.keys(r.o).includes(String(v)))out[r.k]=/^-?\d+$/.test(String(v))&&r.type==="chips"?+v:String(v)}
else if(r.type==="color"){if(typeof v==="string"&&/^#[0-9a-f]{6}$/i.test(v))out[r.k]=v.toLowerCase()}
else if(r.type==="text"){if(typeof v==="string")out[r.k]=v.replace(/[^\w \-.]/g,"").slice(0,60)}}return out}
async function sxImport(){let r;try{r=A?await A.settingsImport():await pickJson()}catch(e){flash(em(e));return}if(r.canceled)return;if(r.error||!r.settings){flash("El archivo no es válido");return}
const o=sxClean(r.settings),n=Object.keys(o).length;if(!n){flash("El archivo no trae ajustes que se puedan cargar");return}await sv(o);applyAp();buildSet();head();flash(n+" ajustes cargados ✓")}
