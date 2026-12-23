// Puente entre la interfaz y Rust. Todo pasa por un solo comando, «ipc», que valida cada petición en crates/nova-core/src/ipc.rs.
(()=>{
  const T=window.__TAURI__;if(!T)return;
  const canales={
    cfg:"cfg:get",set:"cfg:set",versions:"versions",play:"play",http:"http",mod:"mod:install",pack:"pack",packVersions:"pack:versions",
    errLog:"err:log",errFolder:"err:folder",errText:"err:text",logOpen:"log:open",logsFolder:"logs:folder",
    insts:"inst:list",saveInst:"inst:save",delInst:"inst:del",instDup:"inst:dup",instExport:"inst:export",instImport:"inst:import",instOptimize:"inst:optimize",ramRec:"ram:rec",loaderVersions:"loader:versions",
    sys:"sys",ver:"ver",win:"win",zoom:"zoom",open:"open",folder:"folder",notices:"notices",shortcut:"shortcut:create",restart:"app:restart",reset:"app:reset",cacheClear:"cache:clear",diskUsage:"disk:usage",
    modSearch:"mods:search",modsList:"mods:list",modsPrecheck:"mods:precheck",modsCheck:"mods:check",modsToggle:"mods:toggle",modsRemove:"mods:remove",modsUpdate:"mods:update",modsAdd:"mods:add",modsHas:"mods:has",modsProjects:"mods:projects",modsBundle:"mods:bundle",
    login:"acc:login",accAddOffline:"acc:addOffline",accSwitch:"acc:switch",accRemove:"acc:remove",
    clip:"clip:text",saveText:"text:save",settingsExport:"settings:export",settingsImport:"settings:import",importScan:"import:scan",importRun:"import:run",
    worldLast:"world:last",diag:"diag:run",ayudaGet:"ayuda:get",
    perfilesList:"perfiles:list",perfilesSelect:"perfiles:select",perfilesAdd:"perfiles:add",perfilesEdit:"perfiles:edit",perfilesPin:"perfiles:pin",perfilesDel:"perfiles:del",perfilesHide:"perfiles:hide",
    dqState:"dq:state",dqPause:"dq:pause",dqCancel:"dq:cancel",dqLimit:"dq:limit",prepRun:"prep:run",cleanScan:"clean:scan",cleanRun:"clean:run",
    dropInspect:"drop:inspect",dropInstall:"drop:install"
  };
  // Rust rechaza con el texto del error; la interfaz espera un Error
  const pide=(canal,dato)=>T.core.invoke("ipc",{canal,dato:dato===undefined?null:dato}).catch(e=>{throw e instanceof Error?e:new Error(String(e))});
  const api={
    instUpdate:(id,patch)=>pide("inst:update",{id,patch}),
    instOpen:(id,sub)=>pide("inst:open",{id,sub}),
    // el orden de llegada se conserva: hay un único aviso de Tauri con todos los canales
    on:(canal,f)=>{(oyentes[canal]=oyentes[canal]||[]).push(f)}
  },oyentes={};
  for(const k in canales)api[k]=d=>pide(canales[k],d);
  T.event.listen("nova",e=>{const[canal,dato]=e.payload;for(const f of oyentes[canal]||[])try{f(dato)}catch(x){console.error(canal,x)}});
  window.api=Object.freeze(api);
  // Es una aplicación, no una página: sin menú del navegador (salvo para copiar y pegar) y sin recargas por accidente
  addEventListener("contextmenu",e=>{if(!e.target.closest("input,textarea,.cov,pre"))e.preventDefault()});
  addEventListener("keydown",e=>{if(e.key==="F5"||e.ctrlKey&&["r","p","f","g","j","u"].includes(e.key.toLowerCase()))e.preventDefault()});
})();
