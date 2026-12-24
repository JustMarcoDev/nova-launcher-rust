//! Crear, editar, duplicar, borrar y exportar instancias.
use crate::bail;
use crate::cargadores::CARGADORES;
use crate::datos::{self, Huella};
use crate::descargas::Opc;
use crate::error::{Error, Result};
use crate::{candado, perfiles, red, sistema, version_ok, Core};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub const SUBCARPETAS: [&str; 5] = ["mods", "saves", "resourcepacks", "shaderpacks", "screenshots"];
/// Lo que no se lleva una exportación.
const FUERA: [&str; 8] = ["logs", "crash-reports", "screenshots", ".fabric", ".mixin.out", ".nova-pack.json", "nova-instance.json", "command_history.txt"];

fn corto(v: &Value, n: usize) -> String {
    v.as_str().unwrap_or("").trim().chars().filter(|c| !c.is_control() || *c == '\n').take(n).collect()
}
fn es_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit())
}
fn icono(v: &Value) -> String {
    v.as_str().unwrap_or("").chars().filter(|c| c.is_ascii_alphanumeric() || "_-".contains(*c)).take(20).collect()
}

/// Lo que se acepta de la interfaz (o de un archivo importado) para una instancia; lo demás se ignora.
pub fn limpiar(q: &Value) -> Map<String, Value> {
    let mut p = Map::new();
    for (k, v) in q.as_object().into_iter().flatten() {
        let x = match k.as_str() {
            "name" => match corto(v, 40) {
                n if n.is_empty() => continue,
                n => json!(n),
            },
            "icon" => json!(icono(v)),
            "color" => json!(v.as_str().filter(|c| es_color(c)).unwrap_or("")),
            "ram" => json!(v.as_f64().filter(|r| *r > 0.0).map_or(0, |r| r.round().clamp(1.0, 64.0) as u64)),
            "javaPath" => json!(corto(v, 400)),
            "loaderVersion" => match corto(v, 60) {
                x if x.is_empty() || version_ok(&x) => json!(x),
                _ => continue,
            },
            "gpu" => json!(if v == "high" { "high" } else { "" }),
            "jvmPreset" => json!(v.as_str().filter(|x| ["rendimiento", "tirones"].contains(x)).unwrap_or("")),
            "noNova" => json!(*v == true),
            "bkFreq" => json!(v.as_str().filter(|x| ["daily", "3d", "weekly"].contains(x)).unwrap_or("")),
            "bkMax" => json!(v.as_u64().unwrap_or(5).clamp(1, 50)),
            "note" => json!(corto(v, 600)),
            "tags" => {
                let l: Vec<String> = match v {
                    Value::Array(a) => a.iter().map(|x| corto(x, 200)).collect(),
                    x => x.as_str().unwrap_or("").split(',').map(String::from).collect(),
                };
                let mut o: Vec<String> = vec![];
                for t in l {
                    let t: String = t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(24).collect();
                    if !t.is_empty() && !o.contains(&t) {
                        o.push(t);
                    }
                }
                o.truncate(8);
                json!(o)
            }
            _ => continue,
        };
        p.insert(k.clone(), x);
    }
    p
}

impl Core {
    pub fn listar_instancias(&self) -> Value {
        let c = self.cfg();
        json!(self.instancias().into_iter().filter(|i| perfiles::visible(i, &self.perfil, &c)).map(|i| self.con_favorita(i, &c)).collect::<Vec<_>>())
    }
    fn con_favorita(&self, mut i: Value, cfg: &Value) -> Value {
        i["fav"] = json!(cfg["favInst"].as_array().is_some_and(|a| a.contains(&i["id"])));
        i
    }

    /// Crea una instancia con datos que vienen de fuera, ya comprobados aquí.
    pub fn nueva_instancia(&self, o: &Value) -> Result<Value> {
        let mc = o["mc"].as_str().unwrap_or("");
        let ld = o["ld"].as_str().unwrap_or("Vanilla");
        if !version_ok(mc) || (ld != "Vanilla" && !CARGADORES.contains(&ld)) {
            bail!("Versión no válida");
        }
        let mut m = limpiar(o);
        if !m.contains_key("name") {
            m.insert("name".into(), json!(if ld == "Vanilla" { mc.to_string() } else { format!("{ld} {mc}") }));
        }
        m.insert("mc".into(), json!(mc));
        m.insert("ld".into(), json!(ld));
        let t = o["type"].as_str().filter(|t| ["release", "snapshot", "old_beta", "old_alpha"].contains(t)).unwrap_or("release");
        m.insert("type".into(), json!(t));
        if o["custom"] == true {
            m.insert("custom".into(), json!(true));
        }
        let i = self.agregar_instancia(m)?;
        std::fs::create_dir_all(self.dir_ins(i["id"].as_str().unwrap_or("x")))?;
        Ok(i)
    }
    pub fn guardar_instancia(&self, o: &Value) -> Result<Value> {
        let i = self.nueva_instancia(o)?;
        let id = i["id"].as_str().unwrap_or("").to_string();
        if o["copyControls"] == true {
            let _ = self.copiar_controles(&i);
        }
        // si falla (sin conexión), se vuelve a intentar al jugar
        let _ = self.asegurar_fabric_api(&i);
        self.instancia(&id)
    }
    pub fn borrar_instancia(&self, id: &str) -> Result<()> {
        self.instancia(id)?;
        if self.abierta(id) {
            bail!("Cierra Minecraft antes de borrar la instancia");
        }
        // primero la carpeta: si algo está bloqueado, la instancia sigue en la lista y se puede volver a intentar
        datos::borrar(&self.dir_ins(id))?;
        self.cambiar_instancias(|l| {
            l.retain(|i| i["id"] != id);
            Ok(())
        })
    }
    pub fn editar_instancia(&self, id: &str, q: &Value) -> Result<Value> {
        let i = self.actualizar_instancia(id, limpiar(q))?;
        let mut c = self.cfg();
        if let Some(f) = q["fav"].as_bool() {
            c = self.cambiar_cfg(|c| {
                let mut a = c["favInst"].as_array().cloned().unwrap_or_default();
                a.retain(|x| x != id);
                if f {
                    a.push(json!(id));
                }
                c["favInst"] = json!(a);
                Ok(())
            })?;
        }
        Ok(self.con_favorita(i, &c))
    }
    pub fn duplicar_instancia(&self, id: &str, mundos: bool) -> Result<Value> {
        let s = self.instancia(id)?;
        self.estado("Duplicando instancia…");
        let mut m = s.as_object().cloned().unwrap_or_default();
        m.insert("name".into(), json!(format!("{} (copia)", s["name"].as_str().unwrap_or("")).chars().take(40).collect::<String>()));
        m.insert("playMs".into(), json!(0));
        m.insert("lastPlayed".into(), json!(0));
        let n = self.agregar_instancia(m)?;
        let nid = n["id"].as_str().unwrap_or("").to_string();
        let r = datos::copiar_carpeta(&self.dir_ins(id), &self.dir_ins(&nid), &|r| mundos || (r != "saves" && !r.starts_with("saves/")));
        self.estado("");
        if let Err(e) = r {
            let _ = self.borrar_instancia(&nid);
            return Err(e);
        }
        Ok(n)
    }

    /// Mods activos de una instancia (nombres de archivo en minúsculas).
    pub fn jars(&self, id: &str) -> Vec<String> {
        datos::nombres(&self.dir_ins(id).join("mods")).into_iter().map(|f| f.to_lowercase()).filter(|f| f.ends_with(".jar")).collect()
    }
    pub fn ram_rec(&self, id: &str) -> Result<Value> {
        let i = self.instancia(id)?;
        let (n, tot) = (self.jars(id).len(), sistema::ram_total_gb());
        let rec = sistema::ram_recomendada(n, tot);
        let act = i["ram"].as_u64().filter(|r| *r > 0).or(self.cfg()["ram"].as_u64()).unwrap_or(4);
        Ok(json!({"mods": n, "rec": rec, "total": tot, "verdict": sistema::veredicto_ram(act, rec)}))
    }

    /// Fabric API: casi todos los mods de Fabric la piden. Se pone una sola vez por instancia; si alguien la borra, no vuelve sola.
    pub fn asegurar_fabric_api(&self, i: &Value) -> Result<bool> {
        if i["ld"] != "Fabric" || i["custom"] == true || i["fapi"] == true {
            return Ok(false);
        }
        let id = i["id"].as_str().unwrap_or("");
        let listo = || self.actualizar_instancia(id, Map::from_iter([("fapi".to_string(), json!(true))]));
        if self.jars(id).iter().any(|f| f.starts_with("fabric-api")) {
            listo()?;
            return Ok(false);
        }
        let mc = i["mc"].as_str().unwrap_or("");
        let v = self.red.json(&format!("https://api.modrinth.com/v2/project/P7dR8mSH/version?game_versions={}&loaders={}", red::lista_url(&[mc]), red::lista_url(&["fabric"])))?;
        if !v[0].is_object() {
            listo()?;
            return Ok(false);
        }
        self.bajar_version(&v[0], &self.dir_ins(id).join("mods"))?;
        listo()?;
        Ok(true)
    }
    /// Baja el archivo principal de una versión de Modrinth a una carpeta y devuelve su nombre.
    pub fn bajar_version(&self, v: &Value, dir: &Path) -> Result<String> {
        let f = archivo_principal(v).ok_or_else(|| Error::new("La versión no tiene ningún archivo para descargar"))?;
        let (u, n) = (f["url"].as_str().unwrap_or(""), datos::nombre_archivo(f["filename"].as_str().unwrap_or(""))?);
        red::descarga_permitida(u)?;
        self.bajar(u, &dir.join(&n), Opc::con(Huella::de_json(&f["hashes"])))?;
        Ok(n)
    }

    // ---- «Usar mis controles» ----
    fn copiar_controles(&self, ins: &Value) -> Result<()> {
        let op = |i: &Value| self.dir_ins(i["id"].as_str().unwrap_or("")).join("options.txt");
        let Some(de) = self.instancias().into_iter().filter(|i| i["id"] != ins["id"] && i["lastPlayed"].as_u64().unwrap_or(0) > 0 && op(i).is_file()).max_by_key(|i| i["lastPlayed"].as_u64()) else { return Ok(()) };
        let t = mezclar_controles(&std::fs::read_to_string(op(&de))?, std::fs::read_to_string(op(ins)).ok().as_deref(), ins["mc"].as_str().unwrap_or(""));
        if let Some(t) = t {
            std::fs::write(op(ins), t)?;
        }
        Ok(())
    }

    // ---- Exportar ----
    pub fn exportar_instancia(&self, id: &str, tipo: &str, mundos: bool) -> Result<Value> {
        let i = self.instancia(id)?;
        let n = datos::nombre_seguro(i["name"].as_str().unwrap_or(""), "instancia");
        let (ext, que) = if tipo == "mrpack" { ("mrpack", "Modpack de Modrinth") } else { ("zip", "Instancia de Nova Launcher (ZIP)") };
        let Some(dest) = self.host.elegir_destino("Exportar instancia", &format!("{n}.{ext}"), que, ext) else { return Ok(json!({"canceled": true})) };
        self.estado("Exportando instancia…");
        let r = if ext == "zip" { self.exportar_zip(&i, &dest, mundos) } else { self.exportar_mrpack(&i, &dest, mundos) };
        self.estado("");
        r
    }
    pub fn exportar_zip(&self, i: &Value, dest: &Path, mundos: bool) -> Result<Value> {
        let dir = self.dir_ins(i["id"].as_str().unwrap_or(""));
        let mut m = json!({"format": 1, "app": env!("CARGO_PKG_VERSION")});
        for k in ["name", "mc", "ld", "loaderVersion", "type", "icon", "color", "ram"] {
            m[k] = i[k].clone();
        }
        let meta = dir.join("nova-instance.json");
        std::fs::create_dir_all(&dir)?;
        std::fs::write(&meta, serde_json::to_vec_pretty(&m)?)?;
        let r = datos::comprimir(dest, &dir, &|r| {
            let p = r.split('/').next().unwrap_or("");
            r == "nova-instance.json" || (!FUERA.contains(&p) && (mundos || p != "saves") && !r.ends_with(".part") && !r.ends_with(".part.meta"))
        });
        let _ = std::fs::remove_file(&meta);
        r?;
        Ok(json!({"ok": true, "file": dest.to_string_lossy()}))
    }
    pub fn exportar_mrpack(&self, i: &Value, dest: &Path, mundos: bool) -> Result<Value> {
        let dir = self.dir_ins(i["id"].as_str().unwrap_or(""));
        let tmp = self.temporal()?;
        let mods = self.dir_ins(i["id"].as_str().unwrap_or("")).join("mods");
        let mut jars = vec![];
        for f in datos::nombres(&mods).into_iter().filter(|f| f.to_lowercase().ends_with(".jar")) {
            let p = mods.join(&f);
            jars.push((f, datos::huella_archivo::<sha1::Sha1>(&p)?, datos::huella_archivo::<sha2::Sha512>(&p)?, datos::tamano(&p)));
        }
        let hs: Vec<&str> = jars.iter().map(|x| x.1.as_str()).collect();
        // sin conexión, los mods van dentro del archivo en lugar de como enlace
        let conocidos = if hs.is_empty() { Value::Null } else { self.red.post("https://api.modrinth.com/v2/version_files", &json!({"hashes": hs, "algorithm": "sha1"})).unwrap_or(Value::Null) };
        let (mut files, mut propios) = (vec![], vec![]);
        for (f, h1, h5, tam) in &jars {
            match conocidos[h1]["files"].as_array().into_iter().flatten().find(|x| x["hashes"]["sha1"] == *h1) {
                Some(x) => files.push(json!({"path": format!("mods/{f}"), "hashes": {"sha1": h1, "sha512": h5}, "env": {"client": "required", "server": "required"}, "downloads": [x["url"]], "fileSize": tam})),
                None => propios.push(format!("mods/{f}")),
            }
        }
        let o = tmp.0.join("overrides");
        datos::copiar_carpeta(&dir, &o, &|r| {
            let p = r.split('/').next().unwrap_or("");
            !FUERA.contains(&p) && !p.starts_with('.') && (mundos || p != "saves") && (p != "mods" || r == "mods" || propios.iter().any(|x| x == r))
        })?;
        let mut dep = json!({"minecraft": i["mc"]});
        let ld = i["ld"].as_str().unwrap_or("Vanilla");
        if ld != "Vanilla" {
            let v = match i["loaderVersion"].as_str().filter(|v| !v.is_empty()) {
                Some(v) => v.to_string(),
                None => self.lista_cargador(ld, i["mc"].as_str().unwrap_or(""))?.iter().find(|x| x["stable"] == true).and_then(|x| x["v"].as_str().map(String::from)).ok_or_else(|| Error::new(format!("No se pudo saber la versión de {ld}")))?,
            };
            dep[match ld { "Fabric" => "fabric-loader", "Forge" => "forge", _ => "neoforge" }] = json!(v);
        }
        let ix = json!({"formatVersion": 1, "game": "minecraft", "versionId": "1.0.0", "name": i["name"], "summary": "Exportado desde Nova Launcher Rust", "files": files, "dependencies": dep});
        std::fs::write(tmp.0.join("modrinth.index.json"), serde_json::to_vec_pretty(&ix)?)?;
        datos::comprimir(dest, &tmp.0, &|_| true)?;
        Ok(json!({"ok": true, "file": dest.to_string_lossy(), "linked": files.len(), "own": propios.len()}))
    }
    /// Carpeta temporal que se borra sola.
    pub fn temporal(&self) -> Result<Temporal> {
        let d = self.root.join("cache").join("tmp").join(self.id_nuevo());
        std::fs::create_dir_all(&d)?;
        Ok(Temporal(d))
    }

    /// Último mundo jugado, para el botón «Continuar» (solo versiones que saben abrir un mundo directamente).
    pub fn ultimo_mundo(&self) -> Value {
        let c = self.cfg();
        let mut mejor = (0, Value::Null);
        for i in self.instancias().iter().filter(|i| perfiles::visible(i, &self.perfil, &c) && crate::juego::quick_play_mc(i["mc"].as_str().unwrap_or(""))) {
            let s = self.dir_ins(i["id"].as_str().unwrap_or("")).join("saves");
            for d in datos::carpetas(&s) {
                let t = datos::mtime_ms(&s.join(&d).join("level.dat"));
                if t > mejor.0 {
                    mejor = (t, json!({"inst": i["id"], "name": d, "date": t, "instName": i["name"], "mc": i["mc"], "ld": i["ld"].as_str().unwrap_or("Vanilla")}));
                }
            }
        }
        mejor.1
    }

    pub fn optimizar_instancia(&self, id: &str) -> Result<Value> {
        let i = self.instancia(id)?;
        if self.abierta(id) {
            bail!("Cierra Minecraft antes de optimizar la instancia");
        }
        let ld = i["ld"].as_str().unwrap_or("Vanilla");
        let llano = |s: &str| s.chars().filter(char::is_ascii_alphanumeric).collect::<String>();
        let hay: Vec<String> = self.jars(id).iter().map(|f| llano(f)).collect();
        let (ya, faltan): (Vec<_>, Vec<_>) = crate::optimizar::mods_para(ld, i["mc"].as_str().unwrap_or("")).into_iter().partition(|m| hay.iter().any(|f| f.contains(m.1)));
        let faltan: Vec<String> = faltan.iter().map(|m| m.0.to_string()).collect();
        let fallos = if faltan.is_empty() { vec![] } else { self.instalar_proyectos(&i, &faltan)? };
        let f = self.dir_ins(id).join("options.txt");
        let mut cambios = vec![];
        let t = std::fs::read_to_string(&f);
        if let Ok(t) = &t {
            let (n, c) = crate::optimizar::ajustar(t);
            if !c.is_empty() {
                let copia = self.dir_ins(id).join("options.nova-antes.txt");
                if !copia.exists() {
                    std::fs::copy(&f, copia)?;
                }
                std::fs::write(&f, n)?;
            }
            cambios = c;
        }
        Ok(json!({"ok": true, "ld": ld, "installed": faltan.iter().filter(|x| !fallos.contains(x)).collect::<Vec<_>>(), "skipped": ya.iter().map(|m| m.0).collect::<Vec<_>>(), "failed": fallos, "changes": cambios, "noOptions": t.is_err()}))
    }

    pub fn visibles_ocultas(&self, id: &str, ocultar: bool) -> Result<()> {
        self.instancia(id)?;
        self.cambiar_cfg(|c| {
            let mut a = c["hiddenInst"].as_array().cloned().unwrap_or_default();
            a.retain(|x| x != id);
            if ocultar {
                a.push(json!(id));
            }
            c["hiddenInst"] = json!(a);
            Ok(())
        })?;
        Ok(())
    }
    pub fn olvidar_preparadas(&self) {
        candado(&self.preparadas).clear();
    }
}

pub struct Temporal(pub PathBuf);
impl Drop for Temporal {
    fn drop(&mut self) {
        let _ = datos::borrar(&self.0);
    }
}

pub fn archivo_principal(v: &Value) -> Option<&Value> {
    let f = v["files"].as_array()?;
    f.iter().find(|x| x["primary"] == true).or(f.first())
}

/// Número de la versión menor (1.N) para saber qué formato de options.txt usa; las nuevas cuentan como muy altas.
fn menor(mc: &str) -> u32 {
    let n = |s: &str| s.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(99);
    match mc.strip_prefix("1.") {
        Some(r) => n(r),
        None if mc.contains('w') => if n(mc) >= 18 { 13 } else { 12 },
        None => 99,
    }
}
fn leer_opciones(t: &str) -> Vec<(String, String)> {
    t.lines().filter_map(|l| l.split_once(':')).filter(|x| !x.0.is_empty()).map(|(k, v)| (k.to_string(), v.to_string())).collect()
}
/// Pasa teclas y ajustes personales de un options.txt a otro. `None` si no hay nada que copiar.
fn mezclar_controles(de: &str, a: Option<&str>, mc: &str) -> Option<String> {
    let src = leer_opciones(de);
    let m = menor(mc);
    // antes de 1.13 las teclas eran números; después, «key.keyboard.w». Mezclarlas las rompería
    let con_numeros = src.iter().any(|(k, v)| k.starts_with("key_") && v.parse::<i32>().is_ok());
    let mut out: Vec<(String, String)> = vec![];
    for (k, v) in &src {
        let mut v = v.clone();
        let ok = match k.as_str() {
            _ if k.starts_with("key_") => con_numeros == (m < 13),
            // antes de 1.14 el campo de visión iba de 0 a 1
            "fov" => (v.parse::<f64>().unwrap_or(0.0) <= 1.5) == (m < 14),
            "lang" => {
                v = v.to_lowercase();
                if m < 11 {
                    if let Some((x, y)) = v.clone().split_once('_') {
                        v = format!("{x}_{}", y.to_uppercase());
                    }
                }
                true
            }
            "mouseSensitivity" | "guiScale" | "autoJump" | "toggleCrouch" | "toggleSprint" => true,
            _ => k.starts_with("soundCategory_"),
        };
        if ok {
            out.push((k.clone(), v));
        }
    }
    if out.is_empty() {
        return None;
    }
    let mut fin = a.map(leer_opciones).unwrap_or_default();
    if a.is_none() && m >= 13 {
        // con la versión de datos de origen el juego convierte bien los valores
        fin.extend(src.iter().find(|x| x.0 == "version").cloned());
    }
    for (k, v) in out {
        match fin.iter_mut().find(|x| x.0 == k) {
            Some(x) => x.1 = v,
            None => fin.push((k, v)),
        }
    }
    Some(fin.iter().map(|(k, v)| format!("{k}:{v}\n")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::core;

    #[test]
    fn ciclo_de_vida() {
        let (d, c) = core();
        assert!(c.nueva_instancia(&json!({"mc": "../x"})).is_err());
        assert!(c.nueva_instancia(&json!({"mc": "1.21", "ld": "Quilt"})).is_err());
        let i = c.nueva_instancia(&json!({"mc": "1.21.1", "ld": "Vanilla", "id": "../../malo", "owner": "otro"})).unwrap();
        let id = i["id"].as_str().unwrap();
        assert!(!id.contains('.') && i["owner"] == "principal" && i["name"] == "1.21.1");
        let dir = c.dir_ins(id);
        std::fs::create_dir_all(dir.join("saves/m")).unwrap();
        std::fs::write(dir.join("saves/m/level.dat"), "x").unwrap();
        std::fs::write(dir.join("options.txt"), "a:1").unwrap();
        assert_eq!(c.ultimo_mundo()["name"], "m");
        let e = c.editar_instancia(id, &json!({"name": "Nueva", "ram": 99, "tags": "a, b,a", "fav": true, "playMs": 5, "color": "rojo"})).unwrap();
        assert_eq!((&e["name"], &e["ram"], &e["fav"], &e["color"]), (&json!("Nueva"), &json!(64), &json!(true), &json!("")));
        assert_eq!(e["tags"], json!(["a", "b"]));
        assert!(e.get("playMs").is_none(), "la interfaz no puede cambiar lo que no le toca");
        let n = c.duplicar_instancia(id, false).unwrap();
        let nd = c.dir_ins(n["id"].as_str().unwrap());
        assert!(nd.join("options.txt").exists() && !nd.join("saves").exists());

        let z = d.path().join("e.zip");
        c.exportar_zip(&e, &z, true).unwrap();
        assert!(!dir.join("nova-instance.json").exists());
        let r = c.importar_archivo(&z).unwrap();
        let x = c.dir_ins(r["ins"]["id"].as_str().unwrap());
        assert!(x.join("saves/m/level.dat").exists() && !x.join("nova-instance.json").exists());
        assert_eq!(r["ins"]["name"], "Nueva");
        c.borrar_instancia(id).unwrap();
        assert!(!dir.exists() && c.instancia(id).is_err());
        assert_eq!(c.instancias().len(), 2);
    }
    #[test]
    fn controles() {
        let o = "version:3955\nkey_key.jump:key.keyboard.x\nfov:0.5\nrenderDistance:32\nlang:es_es\n";
        let t = mezclar_controles(o, None, "1.21").unwrap();
        assert!(t.starts_with("version:3955\n") && t.contains("key.keyboard.x") && !t.contains("renderDistance") && !t.contains("fov"));
        let t = mezclar_controles(o, Some("renderDistance:8\nlang:en_us\n"), "1.8.9").unwrap();
        assert_eq!(t, "renderDistance:8\nlang:es_ES\nfov:0.5\n");
    }
}
