//! Única puerta entre la interfaz y el núcleo: `atender(canal, dato)`. Los nombres de canal son los del Nova Launcher original.
use crate::bail;
use crate::error::{Error, Result};
use crate::juego::Pedido;
use crate::{candado, cuentas, datos, diagnostico, errores, importar, instancias, java, perfiles, red, sistema, Core, Ventana};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;

/// Ajustes que la interfaz no puede escribir con `cfg:set`: tienen su propio canal, con sus comprobaciones.
const RESERVADOS: [&str; 11] = ["skinSel", "logroFavs", "accounts", "activeAccount", "username", "ms", "gpuSet", "hiddenInst", "hideOthers", "favInst", "_first"];
/// Lo que se puede pedir con el selector de perfiles abierto.
const SIN_PERFIL: [&str; 9] = ["ver", "sys", "win", "zoom", "perfiles:list", "perfiles:select", "cfg:get", "dq:state", "upd:get"];

fn t<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
fn servidor(v: &Value) -> Option<String> {
    let h = v["host"].as_str().filter(|h| !h.is_empty() && h.len() < 256 && h.chars().all(|c| c.is_alphanumeric() || ".-_:[]".contains(c)))?;
    let p = v["port"].as_u64().or(v["port"].as_str().and_then(|x| x.parse().ok())).filter(|p| (1..65536).contains(p) && *p != 25565);
    Some(p.map_or(h.to_string(), |p| format!("{h}:{p}")))
}

pub fn atender(c: &Arc<Core>, canal: &str, a: &Value) -> Result<Value> {
    let r = resolver(c, canal, a)?;
    c.apuntar_accion(canal, a, &r);
    Ok(r)
}
fn resolver(c: &Arc<Core>, canal: &str, a: &Value) -> Result<Value> {
    if c.bloqueado.load(SeqCst) && !SIN_PERFIL.contains(&canal) {
        bail!("Elige un perfil para empezar");
    }
    let id = a.as_str().unwrap_or_else(|| t(a, "id"));
    let ok = json!(true);
    Ok(match canal {
        // ---- ajustes y ventana ----
        "ver" => json!(env!("CARGO_PKG_VERSION")),
        "sys" => json!({"total": sistema::ram_total_gb()}),
        "cfg:get" => c.cfg_publica(),
        "cfg:set" => {
            let o = a.as_object().ok_or_else(|| Error::new("Ajustes no válidos"))?;
            c.cambiar_cfg(|x| {
                for (k, v) in o.iter().filter(|(k, _)| !RESERVADOS.contains(&k.as_str())) {
                    x[k] = v.clone();
                }
                Ok(())
            })?;
            if o.contains_key("discord") {
                c.arrancar_discord();
            }
            if o.contains_key("streamer") || o.contains_key("streamerPort") {
                c.arrancar_streamer();
            }
            if o.contains_key("accounts") || o.contains_key("activeAccount") {
                c.escribir_cuentas();
            }
            ok
        }
        "win" => {
            c.host.ventana(match a.as_str() { Some("min") => Ventana::Minimizar, Some("max") => Ventana::Maximizar, _ => Ventana::Cerrar });
            ok
        }
        "zoom" => {
            c.host.zoom(a.as_f64().unwrap_or(1.0).clamp(0.7, 1.6));
            ok
        }
        "open" => {
            let u = url::Url::parse(a.as_str().unwrap_or("")).ok().filter(|u| u.scheme() == "https" || u.scheme() == "http").ok_or_else(|| Error::new("Enlace no válido"))?;
            c.host.abrir_enlace(u.as_str())?;
            ok
        }
        "folder" => c.abrir_dir(&c.root)?,
        "logs:folder" => c.abrir_dir(&c.dir_logs())?,
        "err:folder" => c.abrir_dir(&c.dir_errores())?,
        "log:open" => {
            c.host.mostrar_archivo(&c.dentro(Path::new(a.as_str().unwrap_or("")), &c.root)?)?;
            ok
        }
        "err:text" => json!(c.leer_informe(a.as_str().unwrap_or(""))?),
        "err:log" => {
            let k = |k: &str, n: usize| t(a, k).chars().take(n).collect::<String>();
            json!(c.informe(&k("kind", 30), &Error::new(k("message", 600)), &k("step", 80), &[("Qué se intentaba", &k("what", 200)), ("Dirección", &k("url", 300)), ("Detalle", &k("stack", 2000))]))
        }
        "clip:text" => {
            c.host.copiar_texto(a.as_str().unwrap_or(""))?;
            ok
        }
        "text:save" => match c.host.elegir_destino("Guardar", &datos::nombre_seguro(t(a, "name"), "registro.txt"), "Texto", "txt") {
            Some(f) => {
                std::fs::write(&f, t(a, "text"))?;
                json!({"ok": true, "file": f.to_string_lossy()})
            }
            None => json!({"canceled": true}),
        },
        "settings:export" => match c.host.elegir_destino("Guardar mis ajustes", "nova-ajustes.json", "Ajustes de Nova Launcher", "json") {
            Some(f) => {
                let mut o = a.clone();
                if let Some(m) = o.as_object_mut() {
                    m.retain(|k, _| !RESERVADOS.contains(&k.as_str()));
                }
                std::fs::write(&f, serde_json::to_vec_pretty(&json!({"app": "nova-launcher", "version": env!("CARGO_PKG_VERSION"), "settings": o}))?)?;
                json!({"ok": true, "file": f.to_string_lossy()})
            }
            None => json!({"canceled": true}),
        },
        "settings:import" => match c.elegir_uno("Cargar mis ajustes", "Ajustes de Nova Launcher", &["json"]) {
            Some(f) => {
                let j: Value = serde_json::from_slice(&std::fs::read(f)?).map_err(|_| Error::new("El archivo no es válido"))?;
                if j["app"] != "nova-launcher" || !j["settings"].is_object() {
                    bail!("Este archivo no es de Nova Launcher");
                }
                json!({"settings": j["settings"]})
            }
            None => json!({"canceled": true}),
        },
        "notices" => json!(include_str!("../../../AVISOS-DE-TERCEROS.txt")),
        "shortcut:create" => json!(c.host.acceso_directo()?),
        "app:restart" => {
            if c.alguna_abierta() {
                return Ok(json!({"ok": false, "why": "running"}));
            }
            perfiles::escribir_paso(&c.root, &c.perfil)?;
            c.host.reiniciar(vec![format!("--perfil={}", c.perfil)]);
            json!({"ok": true})
        }
        "app:reset" => {
            c.restablecer()?;
            json!({"ok": true})
        }
        "cache:clear" => {
            for d in ["img", "net", "modcheck.json"] {
                datos::borrar(&c.root.join("cache").join(d))?;
            }
            ok
        }
        "disk:usage" => json!(datos::tamano(&c.root)),

        // ---- perfiles ----
        "perfiles:list" => c.ver_perfiles(),
        "perfiles:select" => {
            c.comprobar_pin(id, t(a, "pin"))?;
            if id == c.perfil {
                c.bloqueado.store(false, SeqCst);
                return Ok(json!({"ok": true, "same": true}));
            }
            if c.alguna_abierta() {
                bail!("Cierra Minecraft antes de cambiar de perfil");
            }
            perfiles::escribir_paso(&c.root, id)?;
            c.host.reiniciar(vec![format!("--perfil={id}")]);
            json!({"ok": true, "relaunch": true})
        }
        "perfiles:add" => {
            perfiles::agregar(&c.root, t(a, "name"), t(a, "color"), &c.cfg())?;
            c.ver_perfiles()
        }
        "perfiles:edit" => {
            perfiles::editar(&c.root, id, a["name"].as_str(), a["color"].as_str())?;
            c.ver_perfiles()
        }
        "perfiles:pin" => {
            // para cambiar o quitar un PIN hace falta el actual
            c.comprobar_pin(id, t(a, "old"))?;
            perfiles::poner_pin(&c.root, id, t(a, "pin"))?;
            c.ver_perfiles()
        }
        "perfiles:del" => {
            if id == c.perfil {
                bail!("Cambia a otro perfil para poder borrar este");
            }
            c.comprobar_pin(id, t(a, "pin"))?;
            perfiles::eliminar(&c.root, id)?;
            c.ver_perfiles()
        }
        "perfiles:hide" => {
            let hay = c.instancias();
            let l: Vec<&Value> = a["hiddenInst"].as_array().into_iter().flatten().filter(|x| hay.iter().any(|i| i["id"] == **x)).collect();
            c.cambiar_cfg(|x| {
                x["hideOthers"] = json!(a["hideOthers"] == true);
                x["hiddenInst"] = json!(l);
                Ok(())
            })?;
            c.ver_perfiles()
        }

        // ---- cuentas ----
        "acc:login" => match c.iniciar_sesion() {
            Ok(v) => v,
            Err(e) => json!({"error": e.msg}),
        },
        "acc:addOffline" => cuentas::agregar_offline(c, a.as_str().unwrap_or(""))?,
        "acc:switch" => cuentas::cambiar(c, id)?,
        "acc:remove" => cuentas::quitar(c, id)?,

        // ---- instancias ----
        "inst:list" => c.listar_instancias(),
        "inst:save" => c.guardar_instancia(a)?,
        "inst:del" => {
            c.borrar_instancia(id)?;
            Value::Null
        }
        "inst:update" => c.editar_instancia(id, &a["patch"])?,
        "inst:dup" => c.duplicar_instancia(id, a["worlds"] != false)?,
        "inst:open" => {
            c.instancia(id)?;
            let mut d = c.dir_ins(id);
            if let Some(s) = instancias::SUBCARPETAS.iter().find(|s| **s == t(a, "sub")) {
                d.push(s);
            }
            c.abrir_dir(&d)?
        }
        "inst:export" => c.exportar_instancia(id, t(a, "kind"), a["worlds"] == true)?,
        "inst:import" => match c.elegir_uno("Importar instancia o modpack", "Instancia o modpack", &["zip", "mrpack"]) {
            Some(f) => {
                let r = c.importar_archivo(&f);
                c.progreso(0, 0);
                r?
            }
            None => json!({"canceled": true}),
        },
        "inst:optimize" => c.optimizar_instancia(id)?,
        "ram:rec" => c.ram_rec(id)?,
        "world:last" => c.ultimo_mundo(),
        "import:scan" => json!(importar::buscar_aqui()),
        "import:run" => c.importar(&importar::buscar_aqui(), a.as_str().unwrap_or(""))?,

        // ---- juego ----
        "versions" => json!({"v": c.lista_versiones()?, "src": "mojang"}),
        "loader:versions" => json!(c.lista_cargador(t(a, "ld"), t(a, "mc"))?.into_iter().take(80).collect::<Vec<_>>()),
        "play" => c.jugar(Pedido { id: id.into(), mundo: a["world"].as_str().filter(|w| !w.is_empty()).map(Into::into), servidor: servidor(&a["server"]), servidor_nombre: t(&a["server"], "name").chars().take(60).collect(), seguro: a["safe"] == true, ..Default::default() }),
        "prep:run" => c.preparar_antes(a),
        "diag:run" => c.diagnostico(id),
        "ayuda:get" => errores::ayuda(),

        // ---- mods ----
        "http" => {
            red::permitida(t(a, "url"))?;
            c.red.json(t(a, "url"))?
        }
        "mods:search" => c.buscar_mods(t(a, "url"), a["fresh"] == true)?,
        "mod:install" => {
            c.instalar_archivo(a)?;
            ok
        }
        "pack:versions" => c.versiones_pack(id)?,
        "pack" => c.instalar_pack(id, t(a, "vid"))?,
        "mods:list" => c.mods_json(id)?,
        "mods:check" => c.buscar_actualizaciones(id, &a["hashes"])?,
        "mods:projects" => c.proyectos_instalados(id, t(a, "dir"))?,
        "mods:toggle" => json!(c.alternar_mod(id, t(a, "file"))?),
        "mods:remove" => {
            c.quitar_mod(id, t(a, "file"))?;
            ok
        }
        "mods:update" => json!(c.actualizar_mod(a)?),
        "mods:add" => json!(c.anadir_mods(id)?),
        "mods:has" => c.tiene_mods(id, &a["names"])?,
        "mods:bundle" => c.instalar_lista(id, &a["slugs"])?,
        "mods:precheck" => c.revisar_mods(id)?,
        "drop:inspect" => c.mirar_soltados(a),
        "drop:install" => {
            let r = c.instalar_soltado(t(a, "path"), t(a, "kind"), t(a, "inst"));
            c.progreso(0, 0);
            r?
        }

        // ---- mundos, copias y servidores ----
        "worlds:all" => c.mundos(),
        "worlds:list" => c.mundos_de(id)?,
        "worlds:open" => {
            c.abrir_mundo(id, t(a, "world"))?;
            ok
        }
        "worlds:trash" => {
            c.tirar_mundo(id, t(a, "world"))?;
            ok
        }
        "worlds:copy" => json!(c.copiar_mundo(id, t(a, "world"), t(a, "to"))?),
        "worlds:backup" => json!({"file": c.copia_de_mundo(id, t(a, "world"))?.to_string_lossy()}),
        "worlds:import" => {
            let l = c.host.elegir_archivos("Importar mapa", true, "Mapa (.zip)", &["zip"]);
            if l.is_empty() { json!({"canceled": true}) } else { c.importar_mapas(&l, id)? }
        }
        "bk:list" => json!(c.copias(id)),
        "bk:create" => c.copia_manual(id)?,
        "bk:restore" => {
            c.restaurar_copia(id, t(a, "file"))?;
            ok
        }
        "bk:del" => {
            c.borrar_copia(id, t(a, "file"))?;
            ok
        }
        "bk:open" => {
            c.abrir_copias(id)?;
            ok
        }
        "srv:list" => crate::servidores::POPULARES.iter().map(|p| json!({"name": p.nombre, "host": p.host, "desc": p.texto, "mc": p.mc, "tags": p.tipos})).collect(),
        "srv:status" => c.estado_servidores(a),

        // ---- capturas, estadísticas, logros y perfil ----
        "shots:list" => c.capturas(id),
        "shots:tag" => {
            c.marcar_captura(id, t(a, "file"), a["fav"].as_bool(), a.get("tags"))?;
            ok
        }
        "shots:do" => {
            c.con_captura(id, t(a, "file"), t(a, "what"))?;
            ok
        }
        "stats:get" => c.estadisticas(),
        "logros:get" => c.ver_logros(),
        "logros:seen" => {
            c.logros_vistos();
            ok
        }
        "perfil:get" => c.ver_perfil(),
        "perfil:fav" => {
            c.logros_favoritos(a)?;
            c.ver_perfil()
        }

        // ---- skins ----
        "skin:list" => c.ver_skins(),
        "skin:save" => match c.elegir_uno("Elegir skin", "Skin (.png)", &["png"]) {
            Some(f) => {
                let n = Some(t(a, "name").to_string()).filter(|n| !n.is_empty()).or_else(|| f.file_stem().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default();
                c.guardar_skin(&f, &n, &a["model"])?
            }
            None => json!({"canceled": true}),
        },
        "skin:rename" => {
            c.editar_skin(id, Some(t(a, "name")), None, None)?;
            ok
        }
        "skin:model" => {
            c.editar_skin(id, None, Some(&a["model"]), None)?;
            ok
        }
        "skin:replace" => match c.elegir_uno("Elegir skin", "Skin (.png)", &["png"]) {
            Some(f) => {
                c.editar_skin(id, None, None, Some(&f))?;
                ok
            }
            None => json!({"canceled": true}),
        },
        "skin:del" => {
            c.borrar_skin(id)?;
            ok
        }
        "skin:use" => c.usar_skin(id)?,
        "skin:unset" => {
            c.quitar_skin()?;
            ok
        }
        "skin:folder" => {
            c.abrir_skins()?;
            ok
        }
        "skin:current" => c.skin_actual()?,
        "cape:set" => {
            c.poner_capa(id)?;
            ok
        }

        // ---- modpacks por enlace ----
        "share:make" => c.compartir_pack(id)?,
        "pack:pending" => json!(candado(&c.enlace).take()),
        "pack:pick" => c.elegir_uno("Elegir modpack", "Modpack (.mrpack) o instancia de Nova (.zip)", &["mrpack", "zip"]).map_or(json!({"canceled": true}), |f| json!({"file": f.to_string_lossy()})),
        "pack:preview" => c.mirar_pack(a)?,
        "pack:install" => {
            let r = c.instalar_compartido(a);
            c.progreso(0, 0);
            r?
        }

        // ---- menú de Nova, prueba de rendimiento y extras ----
        "nmenu:get" => c.ver_menu(),
        "nmenu:set" => {
            c.poner_menu(a)?;
            ok
        }
        "nmenu:addbg" => json!({"added": c.elegir_fondos(None)?}),
        "nmenu:bg" => c.fondo_del_menu().map_or(Value::Null, |p| json!(p.to_string_lossy())),
        "cfg:remote" => c.remota(),
        "bench:info" => c.ver_banco(id)?,
        "bench:run" => c.probar_rendimiento(id)?,
        "bench:apply" => c.aplicar_banco(id, a["t"].as_u64())?,
        "bench:clear" => {
            c.borrar_banco(id)?;
            ok
        }
        "discord:get" => c.ver_discord(),
        "streamer:get" => c.ver_streamer(),
        "clips:why" => json!(c.clips_por_que()),
        "upd:get" => c.ver_actualizacion(),
        "upd:check" => c.buscar_version(),
        "upd:install" => {
            c.instalar_version()?;
            ok
        }
        "app:uninstall" => {
            c.desinstalar(a.as_str().unwrap_or(""))?;
            ok
        }
        "cf:search" => c.buscar_curseforge(a)?,
        "cf:files" => c.archivos_curseforge(a)?,

        // ---- descargas y limpieza ----
        "dq:state" => c.dq.estado(),
        "dq:pause" => {
            let v = c.dq.pausar(a.as_bool());
            c.host.emitir("dq", c.dq.estado());
            json!(v)
        }
        "dq:cancel" => {
            c.dq.cancelar();
            c.host.emitir("dq", c.dq.estado());
            ok
        }
        "dq:limit" => {
            let v = c.dq.limite(a.as_f64().or(a.as_str().and_then(|x| x.parse().ok())).unwrap_or(0.0));
            c.cambiar_cfg(|x| {
                x["dlLimit"] = json!(v);
                Ok(())
            })?;
            json!(v)
        }
        "clean:scan" => c.mirar_limpieza(),
        "clean:run" => c.limpiar_restos(a)?,
        _ => bail!("Esta función todavía no está en la versión de Rust ({canal})"),
    })
}

impl Core {
    fn abrir_dir(&self, d: &Path) -> Result<Value> {
        std::fs::create_dir_all(d)?;
        self.host.abrir_carpeta(d)?;
        Ok(json!(""))
    }
    fn elegir_uno(&self, titulo: &str, tipo: &str, ext: &[&str]) -> Option<PathBuf> {
        self.host.elegir_archivos(titulo, false, tipo, ext).into_iter().next()
    }
    /// Ajustes para la interfaz: sin sesiones ni datos internos.
    fn cfg_publica(&self) -> Value {
        let mut c = self.cfg();
        let p = cuentas::publicas(&c);
        c["accounts"] = p["accounts"].clone();
        c["activeAccount"] = p["active"].clone();
        c["lowRam"] = json!(c["lowRam"].as_bool().unwrap_or(sistema::ram_total_gb() <= 8));
        c["_first"] = json!(self.primera_vez && c["setupDone"] != true);
        if let Some(o) = c.as_object_mut() {
            o.remove("ms");
            o.remove("gpuSet");
        }
        c
    }

    fn ver_perfiles(&self) -> Value {
        let (l, c) = (perfiles::cargar(&self.root), self.cfg());
        let abierto = !self.bloqueado.load(SeqCst);
        json!({
            "me": self.perfil, "locked": !abierto, "hideOthers": c["hideOthers"] == true, "hiddenInst": c["hiddenInst"].as_array().cloned().unwrap_or_default(),
            "list": l.list.iter().map(|p| json!({"id": p.id, "name": p.nombre, "color": p.color, "pin": p.pin.is_some()})).collect::<Vec<_>>(),
            "insts": if abierto { self.instancias().iter().filter(|i| i["hidden"] != true).map(|i| json!({"id": i["id"], "name": i["name"], "owner": t(i, "owner")})).collect() } else { vec![] },
        })
    }
    /// Tras 3 fallos seguidos hay que esperar, cada vez más.
    fn comprobar_pin(&self, id: &str, pin: &str) -> Result<()> {
        let l = perfiles::cargar(&self.root);
        let p = l.list.iter().find(|p| p.id == id).ok_or_else(|| Error::new("Perfil no encontrado"))?;
        let Some(g) = &p.pin else { return Ok(()) };
        let mut m = candado(&self.fallos_pin);
        let f = m.entry(id.into()).or_default();
        let ahora = datos::ahora_ms();
        if ahora < f.1 {
            bail!("Demasiados intentos: espera {} s", (f.1 - ahora).div_ceil(1000));
        }
        if perfiles::pin_vale(g, pin) {
            m.remove(id);
            return Ok(());
        }
        f.0 += 1;
        if f.0 >= 3 {
            f.1 = ahora + 5000 * u64::from(f.0 - 2).pow(2);
        }
        bail!("PIN incorrecto")
    }

    /// Ajustes de fábrica: borra lo que crea el launcher en su carpeta (nada más) y se reinicia. Conserva las cuentas de Microsoft.
    fn restablecer(&self) -> Result<()> {
        if self.alguna_abierta() {
            bail!("Cierra Minecraft antes de restablecer el launcher");
        }
        self.borrar_datos(true)?;
        self.host.reiniciar(vec![]);
        Ok(())
    }
    pub(crate) fn borrar_datos(&self, conservar: bool) -> Result<()> {
        let cfg = self.cfg();
        let ms: Vec<Value> = cuentas::estado(&cfg).0.into_iter().filter(|x| x["type"] == "microsoft").collect();
        // lista cerrada: si alguien eligió como carpeta de datos una con otras cosas dentro, no se tocan
        for n in ["instances", "instances.json", "instances.json.bak", "versions", "libraries", "assets", "java", "cache", "logs", "errores", "perfiles", "perfiles.json", "perfiles.json.bak", "launcher_profiles.json", "nova", "backups", "bench.json", "bench.json.bak", "worlds-cache.json", "worlds-cache.json.bak"] {
            datos::borrar(&self.root.join(n))?;
        }
        if let Some(x) = ms.first().filter(|_| conservar) {
            datos::guardar_json(&perfiles::carpeta(&self.root, perfiles::PRINCIPAL).join("config.json"), &json!({"accounts": ms, "activeAccount": x["id"], "username": x["name"], "setupDone": true}))?;
        }
        Ok(())
    }

    fn diagnostico(&self, id: &str) -> Value {
        let cfg = self.cfg();
        let todas = self.instancias();
        let ins = todas.iter().find(|i| i["id"] == id).or(todas.first());
        let mut l: Vec<Value> = vec![];
        let mut add = |n: &str, t: &str, d: String| l.push(json!({"level": n, "t": t, "d": d}));
        if self.red.en_linea(true) {
            add("ok", "Conexión con Mojang", "Los servidores de Mojang responden.".into());
        } else {
            add("warn", "Sin conexión", "No se alcanzan los servidores de Mojang. Podrás jugar si ya descargaste esa versión; con una cuenta Microsoft se juega en modo offline.".into());
        }
        let (tot, libre) = (sistema::ram_total_gb() as f64, (sistema::memoria().1 as f64 / 1073741824.0 * 10.0).round() / 10.0);
        let ram = ins.and_then(|i| i["ram"].as_f64()).filter(|r| *r > 0.0).or(cfg["ram"].as_f64()).unwrap_or(4.0);
        if ram > tot {
            add("bad", "RAM asignada mayor que la de tu PC", format!("Tienes {tot} GB y el juego pide {ram} GB. Bájala en Opciones de la instancia o Ajustes → Juego."));
        } else if ram > tot * 0.75 {
            add("warn", "RAM asignada muy alta", format!("Usas {ram} de {tot} GB: el PC puede ir lento. Lo recomendado es la mitad."));
        } else if ram < 2.0 {
            add("warn", "Poca RAM para Minecraft", format!("Con {ram} GB puede ir muy justo. Prueba con 3–4 GB."));
        } else if ram > libre + 1.0 {
            add("warn", "Poca memoria libre ahora mismo", format!("El juego pide {ram} GB y ahora quedan {libre} GB libres. Cierra otros programas."));
        } else {
            add("ok", "Memoria RAM", format!("{ram} GB para el juego, {tot} GB en total ({libre} GB libres)."));
        }
        let jp = ins.map(|i| t(i, "javaPath")).filter(|x| !x.is_empty()).unwrap_or(t(&cfg, "javaPath"));
        if jp.is_empty() {
            let mut v: Vec<u32> = datos::carpetas(&self.root.join("java")).iter().filter_map(|x| x.parse().ok()).collect();
            v.sort();
            add("ok", "Java automático", if v.is_empty() { "Se descargará la primera vez que juegues.".into() } else { format!("Instalado: Java {}.", v.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")) });
        } else if java::version_de(Path::new(jp)) > 0 {
            add("ok", "Java personalizado", jp.into());
        } else {
            add("bad", "No existe el Java indicado", format!("La ruta «{jp}» no existe. Vacía el campo para usar el Java automático."));
        }
        if let Some(b) = sistema::disco_libre(&self.root) {
            let gb = b as f64 / 1073741824.0;
            let (n, x) = if gb < 2.0 { ("bad", "Casi sin espacio en disco") } else if gb < 5.0 { ("warn", "Poco espacio en disco") } else { ("ok", "Espacio en disco") };
            add(n, x, format!("Quedan {gb:.1} GB libres donde se guarda el launcher."));
        }
        let act = cuentas::estado(&cfg).1;
        let ms = act["type"] == "microsoft";
        add("ok", &format!("Cuenta: {}", t(&act, "name")), if ms { "Cuenta de Microsoft." } else { "Cuenta offline: no podrás entrar en servidores con verificación de cuenta (online-mode)." }.into());
        let mut gpu = None;
        if let Some(i) = ins {
            let (n, jars, ld) = (t(i, "name"), self.jars(t(i, "id")), i["ld"].as_str().unwrap_or("Vanilla"));
            if ld == "Vanilla" && !jars.is_empty() {
                add("warn", "Mods en una instancia Vanilla", format!("Hay {} mods pero la instancia es Vanilla: no se cargarán. Cámbiala a Fabric, Forge o NeoForge.", jars.len()));
            } else if ld == "Fabric" && !jars.is_empty() && !jars.iter().any(|f| f.contains("fabric-api")) {
                add("warn", "Falta Fabric API", "Casi todos los mods de Fabric la necesitan. Instálala desde Mods.".into());
            } else {
                add("ok", "Mods", if jars.is_empty() { format!("Sin mods en «{n}».") } else { format!("{} mods en «{n}».", jars.len()) });
            }
            let g = sistema::graficas();
            if i["gpu"] == "high" {
                add("ok", "Tarjeta gráfica potente", "Windows usará la tarjeta dedicada para Java en esta instancia.".into());
            } else if let (true, Some(d)) = (g.iter().any(|x| x.integrada), g.iter().find(|x| !x.integrada)) {
                gpu = Some(json!({"level": "warn", "t": "El juego puede usar la gráfica integrada", "help": "gpu", "act": {"k": "gpu", "inst": i["id"], "label": "Usar gráfica dedicada"},
                    "d": format!("Tu PC tiene dos gráficas ({}) y Windows suele elegir la integrada para Java. Con la dedicada ({}) irá bastante más fluido.", g.iter().map(|x| x.nombre.as_str()).collect::<Vec<_>>().join(" y "), d.nombre)}));
            }
        }
        l.extend(gpu);
        let mut log = Value::Null;
        let mut fl: Vec<String> = datos::nombres(&self.dir_logs()).into_iter().filter(|f| f.ends_with(".log")).collect();
        fl.sort();
        if let Some(f) = fl.pop() {
            let p = self.dir_logs().join(&f);
            let x = String::from_utf8_lossy(&std::fs::read(&p).unwrap_or_default()).into_owned();
            let ls: Vec<String> = x.lines().map(String::from).collect();
            let d = diagnostico::diagnosticar(&ls[ls.len().saturating_sub(600)..], None);
            log = json!({"file": p.to_string_lossy(), "name": f});
            if d["id"] == "unknown" {
                l.push(json!({"level": "ok", "t": "Última partida", "d": "No se ven errores conocidos en el registro."}));
            } else {
                l.push(json!({"level": "bad", "t": format!("Última partida: {}", t(&d, "t")), "d": d["d"], "help": errores::ayuda_de(t(&d, "id"))}));
                log["cause"] = d;
            }
        }
        for x in l.iter_mut().filter(|x| x["level"] != "ok" && x["help"].is_null()) {
            let s = t(x, "t").to_lowercase();
            let h = [("gráfic", "gpu"), ("java", "java"), ("ram", "ram"), ("memoria", "ram"), ("conexión", "red"), ("fabric api", "mod"), ("mods en", "mod")].iter().find(|y| s.contains(y.0));
            if let Some(h) = h {
                x["help"] = json!(h.1);
            }
        }
        let texto = l.iter().map(|x| format!("[{}] {}: {}", t(x, "level").to_uppercase(), t(x, "t"), t(x, "d"))).collect::<Vec<_>>().join("\n");
        json!({"name": ins.map(|i| t(i, "name")).unwrap_or(""), "checks": l, "log": log, "text": errores::sin_usuario(&texto)})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::{core, Mudo};

    #[test]
    fn la_interfaz_no_ve_ni_cambia_cuentas_a_mano() {
        let (_d, c) = core();
        let x = |k: &str, v: Value| atender(&c, k, &v);
        x("cfg:set", json!({"ram": 6, "accounts": [{"id": "x", "type": "microsoft", "name": "Malo", "token": "t"}], "gpuSet": ["a"]})).unwrap();
        let v = x("cfg:get", Value::Null).unwrap();
        assert_eq!((&v["ram"], &v["accounts"][0]["name"]), (&json!(6), &json!("Jugador")));
        assert!(v.get("gpuSet").is_none());
        assert!(x("http", json!({"url": "https://malo.net/"})).is_err());
        assert!(x("open", json!("file:///C:/Windows/System32/calc.exe")).is_err());
        assert!(x("log:open", json!("C:/Windows/win.ini")).is_err());
        assert!(x("no:existe", Value::Null).is_err());
    }
    #[test]
    fn perfil_con_pin() {
        let (d, c) = core();
        atender(&c, "perfiles:pin", &json!({"id": "principal", "pin": "1234"})).unwrap();
        assert!(atender(&c, "perfiles:pin", &json!({"id": "principal", "pin": "", "old": "0000"})).is_err());
        let c = Core::abrir(d.path().join("datos"), &[], Arc::new(Mudo::default())).unwrap();
        assert!(atender(&c, "inst:list", &Value::Null).is_err(), "bloqueado hasta el PIN");
        let pin = |p: &str| atender(&c, "perfiles:select", &json!({"id": "principal", "pin": p}));
        for _ in 0..3 {
            assert_eq!(pin("0000").unwrap_err().msg, "PIN incorrecto");
        }
        assert!(pin("1234").unwrap_err().msg.contains("espera"));
        candado(&c.fallos_pin).clear();
        pin("1234").unwrap();
        assert!(atender(&c, "inst:list", &Value::Null).is_ok());
    }
    #[test]
    fn restablecer_solo_borra_lo_suyo() {
        let (_d, c) = core();
        c.nueva_instancia(&json!({"mc": "1.21"})).unwrap();
        let ajeno = c.root.join("mis-fotos");
        std::fs::create_dir_all(&ajeno).unwrap();
        atender(&c, "app:reset", &Value::Null).unwrap();
        assert!(ajeno.exists() && !c.root.join("instances").exists() && !c.root.join("instances.json").exists());
    }
    #[test]
    fn direcciones_de_servidor() {
        assert_eq!(servidor(&json!({"host": "mc.net", "port": 25565})).unwrap(), "mc.net");
        assert_eq!(servidor(&json!({"host": "mc.net", "port": "123"})).unwrap(), "mc.net:123");
        assert!(servidor(&json!({"host": "--demo x"})).is_none());
    }
}
