// Arranque: se ejecuta el último, cuando ya existe todo lo demás
// Eventos
if(A){A.on("nav",p=>{try{show(p)}catch{}});A.on("acc:switched",r=>{try{applyAccs(r);accAnim()}catch{}});A.on("status",t=>{$("st").textContent=t;if(busyBtn&&t)busyBtn.textContent=t.replace(/^Modpack: /,"").slice(0,24)});A.on("crash",showCrash);A.on("progress",p=>{$("pb").style.width=p&&p.total?Math.round(p.task/p.total*100)+"%":"0"});
A.on("running",n=>{RUN=!!n;if(n&&cfg.conOpen!==false){try{show("con")}catch{}}gameMode(!!n);if(!n){loadI();}dirty=40;const r=$("rn");r.classList.toggle("on",!!n);r.querySelector("span").textContent=n?"1 instancia en ejecución":"0 instancias en ejecución"});
A.on("log",t=>{conAdd(t)});}
(async()=>{if(A){cfg={...cfg,...await A.cfg()};langSync(cfg.lang,true);V=[];vsrc="carga";A.versions().then(r=>{V=r.v||r;vsrc=r.src||"mojang"},()=>{vsrc="error"}).then(()=>{rpK="";try{rp()}catch{}rv()});const[sy,ve]=await Promise.all([A.sys(),A.ver()].map(p=>p.catch(()=>{})));if(sy)SYS=sy;if(ve)VER=ve;if(cfg.last)sel=cfg.last;if(cfg.lowRam&&!cfg.lowDone)await sv({...ECO,lowRam:true,lowDone:true})}await ramInit();if(A)loadLoaders();fillCfg();acc();rv();await loadI();head();news();setTimeout(startup212,window.__skipIntro?900:Math.max(500,5300-performance.now()))})();
if(A)setTimeout(()=>prepSoon(),9000);
